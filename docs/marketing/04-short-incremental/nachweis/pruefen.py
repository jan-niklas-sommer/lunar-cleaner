"""Verify E313's paid Solo receipts against the frozen, approved media package.

Python 3.11+, standard library only. Never starts the game or reads a live slot.
All exported fields are selected explicitly. No log text or machine path is copied.
"""
from argparse import ArgumentParser
import csv
from dataclasses import dataclass, replace
from decimal import Decimal as D
import hashlib
from io import StringIO
import json
from pathlib import Path
import re
import struct
import sys


HERE = Path(__file__).resolve().parent
REVISION = "cb18269055c43aba87b0616dcf756e516700c02a"
BANK = "da33b72ba7e00ceddd5c7ee4c069920e11a13885ef19d2b70b04445ffed258bd"
BINARIES = {
    "bots": "87e962dab628769437685b3bd973b84f2adb4826b9b03b6f4cd6724625de74e4",
    "hofbau": "2d0c24d50c6a44a23a2a5b849d764a1c3484528d274fa4201d30646709d61c29",
}
BASE = tuple("eisern"+i for i in ("02", "03", "07", "08", "09", "10", "11", "12", "13", "14b"))
PURCHASE_END = ("eisern15", "eisern16")
WALLET = ("eisern17",)
# Order follows the frozen save chain. Two branches start from the same
# confirmed flamethrower purchase, each with a separate receipt frontier.
VILLAGE = {
    "angerdorf01": ("dorfplatz7", 347),
    "angerdorf01b": ("dorfplatz7b", 431),
    "angerdorf01c": ("dorfplatz7c", 433),
    "angerdorf02": ("dorfanger7", 355),
    "angerdorf03": ("dorfrand7", 371),
    "angerdorf02b": ("dorfanger7b", 441),
    "angerdorf03b": ("dorfrand7b", 441),
}
VILLAGE_CAMERA = "116c659c7a561dbaaafe94126875a027bf4aeee4e82f56e4b6bb8a5cc7714059"
# Audit expectations from assets/balancing.toml at REVISION. These are never game inputs.
TOOLS = (
    ("atem", "Atem", D("0.01")),
    ("feuerstock", "Feuerstein und Stahl", D("0.30")),
    ("feuerzeug", "Feuerzeug", D("2.40")),
    ("sturmfeuerzeug", "Sturmfeuerzeug", D("9.00")),
    ("bunsenbrenner", "Bunsenbrenner", D("27.00")),
    ("unkrautbrenner", "Unkrautbrenner", D("75.00")),
    ("doppel_unkrautbrenner", "Doppelter Unkrautbrenner", D("225.00")),
    ("flammenwerfer", "Flammenwerfer", D("500.00")),
)
START_CREDIT = D("0.01")
RATE = D("1")
HEX = re.compile(r"[a-f0-9]{64}")
BILL = re.compile(r"BILL (\d+) (\d+) 0 Some\((\d+)\) (\d+\.\d{10}) (\d+\.\d{10}) (\d+\.\d{10})")
PROFILE = {"FIELDBOOK": 1, "FIELDBOOK_EXTENDED": 1, "FIELDBOOK_CONFIGURED_HEAT": 1,
           "FIELDBOOK_INDUSTRY": 1, "SESSION_NETWORK_SCOPE": "local", "VISUAL_PROFILE": "high"}


class Invalid(ValueError):
    """Report only a known check identifier, never raw metadata or paths."""


def need(ok, label):
    if not ok:
        raise Invalid(label)


def near(actual, expected, label, tol="0.000000006"):
    a, b = D(actual), D(expected)
    need(a.is_finite() and b.is_finite() and abs(a-b) <= D(tol), label)


def sha(path):
    need(path.is_file() and not path.is_symlink(), "missing or linked archive input")
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8"), parse_float=D)


def frame_name(i):
    return f"f-{i:07d}.png"


def source_link(meta, previous, prior_hash):
    need(meta["resumed"] == previous and meta["source_sha256"] == prior_hash, "save chain")
    need(meta["director"]["CONTINUE"] == int(previous is not None), "continue flag")
    saved = meta["checkpoint_sha256"]
    need(HEX.fullmatch(saved or "") and saved != prior_hash, "unchanged or missing save")
    return saved


def verify_build(root, machine, meta):
    need(machine in BINARIES and meta["executable_sha256"] == BINARIES[machine], "binary")
    need(meta["assets"] == "bots" and meta["manifest_sha256"] == BANK, "asset bank")
    need(all(meta["profile"].get(k) == v for k, v in PROFILE.items()), "Solo profile")
    build = root / "build" / machine
    frozen = read(build / "film-build.json")
    need(frozen == meta["build"] and frozen["revision"] == REVISION, "build record")
    need(frozen["compatibility"] and not frozen["original_build"], "capture build type")
    for rel, expected in frozen["director"].items():
        need(re.fullmatch(r"examples/campaign/(?:[a-z_]+/)*[a-z_]+\.rs", rel), "director path")
        need(sha(build / rel) == expected, "director source")


def images(folder, meta, index):
    d = meta["director"]
    need(sha(folder / "frames.csv") == index["frames_sha256"], "frame manifest")
    with (folder / "frames.csv").open("r", encoding="utf-8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    frames = [int(row["frame"]) for row in rows]
    need(0 < len(frames) == meta["frames"] == index["images"], "image count")
    need(index["first"] == frame_name(frames[0]) and index["last"] == frame_name(frames[-1]), "frame range")
    need(d["EVERY"] >= 1 and frames[0] == -(-d["FIRST"]//d["EVERY"])*d["EVERY"]
         and frames[-1] <= d["LAST"], "requested range")
    need(frames == list(range(frames[0], frames[-1]+1, d["EVERY"])) and frames[0] % d["EVERY"] == 0,
         "unexpected gap in recorded cadence")
    need({p.name for p in folder.glob("f-*.png")} == {frame_name(n) for n in frames}, "frame files")
    size = 0
    for frame, row in zip(frames, rows):
        path = folder / frame_name(frame)
        need(path.stat().st_size == int(row["bytes"]), f"image length at {frame}")
        with path.open("rb") as f:
            header = f.read(24)
            need(header[:8] == b"\x89PNG\r\n\x1a\n"
                 and struct.unpack(">II", header[16:]) == (d["WIDTH"], d["HEIGHT"]), f"PNG at {frame}")
            f.seek(0)
            need(hashlib.file_digest(f, "sha256").hexdigest() == row["sha256"], f"image digest at {frame}")
        size += int(row["bytes"])
    return frames, size


@dataclass
class Ledger:
    area: D = D(0)
    credited: D = D(0)
    paid: D = TOOLS[0][2]
    sequence: int = 0
    tool: int = 0
    ticks: int = 0
    sim: D = D(0)
    fps: int = 0

    @property
    def balance(self):
        return START_CREDIT + self.area*RATE - self.paid

    def add(self, line):
        match = BILL.fullmatch(line)
        need(match, "invalid paid event")
        clock, seq, tool, delta, total, earned = match.groups()
        need(int(seq) == self.sequence+1 and int(tool) == self.tool, "receipt sequence or tool")
        delta, total, earned = map(D, (delta, total, earned))
        need(delta > 0 and total > self.area and earned > 0, "new area")
        near(earned, delta*RATE, "credit", "0.0000000001")
        near(earned, (total-self.area)*RATE, "balance increase", "0.00000000015")
        # Each total, previous total and delta is independently rounded to ten decimals.
        near(self.area+delta, total, "cumulative area", "0.00000000015")
        self.sequence += 1
        self.area = total
        self.credited += earned
        return int(clock)

    def verify_state(self, row, pending=None):
        need(int(row["source"]) == self.sequence, "state sequence")
        near(row["m2"], self.area, "state area")
        price = D(0)
        if int(row["tool"]) != self.tool:
            need(pending and pending["ordered"] and int(row["tool"]) == self.tool+1,
                 "unconfirmed equipment change")
            price = pending["price"]
            need(row.get("page") == "Pause", "purchase transition")
        near(row["spent"], self.paid+price, "state debit")
        near(row["balance"], self.balance-price, "state balance")

    def buy(self, row, pending):
        need(pending and pending["ordered"] and int(row["index"]) == self.tool+1, "purchase index")
        name, _, price = TOOLS[self.tool+1]
        need(row["id"] == name and D(row["paid"]) == price and self.balance >= price, "purchase price")
        need(row["owned"] == row["selected"] == "true", "owned and selected")
        need(int(row["source"]) == self.sequence, "purchase sequence")
        near(row["area_before"], self.area, "area before purchase")
        near(row["area_after"], self.area, "area after purchase")
        near(row["before"], self.balance, "pre-purchase balance")
        near(row["after"], self.balance-price, "post-purchase balance")
        near(row["spent"], self.paid+price, "purchase debit")
        self.paid += price
        self.tool += 1


def fields(line):
    pairs = re.findall(r"(?:^|\s)([a-z0-9_]+)=([^\s]+)", line)
    need(len(dict(pairs)) == len(pairs), "duplicate event field")
    return dict(pairs)


THRESHOLDS = (1503, 3003, 3603)


def saved_targets(rows):
    """Distinguish a crossed balance from a confirmed, reloadable checkpoint."""
    goals = tuple(r["target"] for r in rows)
    need(goals in ((), (1503,), (1503, 3003), (1503, 3603), THRESHOLDS),
         "saved wallet target sequence")
    reached = tuple(c["goal"] for r in rows for c in r["crossings"])
    expected = tuple(g for g in THRESHOLDS if goals and g <= goals[-1])
    need(reached == expected, "missing or repeated threshold receipt")
    for row in rows:
        need(row["crossings"] and row["crossings"][-1]["goal"] == row["target"],
             "wallet target reached outside intended take")
    return goals


def examine(lines, d, state):
    fps = int(d["FPS"])
    need(fps in (5, 8, 30) and d["MODE"] == "earn", "recording cadence")
    need(lines and lines[0].startswith("CAMERA MARK "), "camera start")
    marker = fields(lines[0])
    need(marker["seed"] == "42" and D(marker["radius"]) == 2000, "world")
    mark = int(marker["clock"])
    begin_clock = mark + int(d.get("APPROACH", 0))
    before = state.area
    initial = state.sequence
    equipped = state.tool
    previous_clock = mark
    first = start = hold = pending = purchase = None
    bills = []
    details = []
    crossings = []
    for line in lines[1:]:
        need(not hold, "event after hold")
        if line.startswith("BILL "):
            need(not pending and not purchase, "unexpected work during purchase")
            prior = state.balance
            clock = state.add(line)
            if state.tool == 7:
                delta, _, earned = line.split()[-3:]
                details.append((state.sequence, clock, delta, earned, state.area, prior, state.balance))
                for goal in THRESHOLDS:
                    if prior < goal <= state.balance:
                        crossings.append(dict(goal=goal, clock=clock, sequence=state.sequence,
                                              before=prior, after=state.balance, area=state.area))
            bills.append(clock)
        else:
            need(line.startswith("EARN "), "unexpected event")
            tag = line.split()[1]
            row = fields(line)
            clock = begin_clock if tag == "BEGIN" else int(row["clock"])
            if tag == "BEGIN":
                need(start is None and row["mode"] == "earn" and int(row["limit"]) == int(d["BUY_LIMIT"]),
                     "work start")
                state.verify_state(row)
                start = row
            else:
                need(start, "missing work start")
            if tag == "STATE":
                if first is None:
                    need(clock == begin_clock and row["frame"] == start["frame"], "first state")
                    first = row
                state.verify_state(row, pending)
            elif tag == "ROAD":
                need(int(row["tool"]) == state.tool, "road tool")
                near(row["area"], state.area, "road area")
                near(row["funds"], state.balance, "road balance")
            elif tag == "OPEN":
                need(not pending and not purchase and state.tool+1 < len(TOOLS), "purchase start")
                name, _, price = TOOLS[state.tool+1]
                need(row["next"] == name, "offered tool")
                near(row["balance"], state.balance, "opening balance")
                near(row["area"], state.area, "opening area")
                pending = dict(name=name, price=price, opened=clock, review=None, ordered=None)
            elif tag in ("REVIEW", "ORDER"):
                need(pending and pending["name"] == row["id"] and D(row["price"]) == pending["price"],
                     "shop price")
                near(row["balance"], state.balance, "shop balance")
                if tag == "REVIEW":
                    need(not pending["review"] and pending["opened"] <= clock, "review order")
                    pending["review"] = clock
                else:
                    need(pending["review"] and pending["review"] < clock and not pending["ordered"], "order")
                    pending["ordered"] = clock
            elif tag == "PURCHASE":
                need(pending and pending["ordered"] and pending["ordered"] < clock and not purchase,
                     "unmatched purchase")
                state.buy(row, pending)
                purchase = dict(**pending, confirmation=clock, sim=D(row["sim"]), ticks=int(row["frame"]),
                                before=D(row["before"]), after=D(row["after"]), source=state.sequence)
                pending = None
            elif tag == "HOLD":
                need(not pending and state.tool == int(start["limit"]) and state.balance >= D(start["target"]),
                     "target not met")
                state.verify_state(row)
                hold = row
            elif tag != "BEGIN":
                raise Invalid("unsupported event")
            if tag != "BEGIN":
                need(first, "time without first state")
                if "frame" in row:
                    need(int(row["frame"])-int(first["frame"]) == clock-begin_clock, "world ticks")
                if "sim" in row:
                    tolerance = {"ROAD": "0.000502", "OPEN": "0.000007"}.get(tag, "0.000002")
                    near(row["sim"], D(first["sim"])+D(clock-begin_clock)/fps, "world seconds", tolerance)
        need(previous_clock <= clock <= int(d["MAX"]), "capture clock")
        previous_clock = clock

    need(hold and first and start, "incomplete event sequence")
    ticks = int(hold["frame"])
    sim = D(hold["sim"])
    capture_ticks = int(hold["clock"])-mark
    active = D(capture_ticks)/fps
    gap_ticks = ticks-state.ticks-capture_ticks
    need(gap_ticks >= 0 and (state.fps or gap_ticks == 0), "negative or unexplained prior ticks")
    carry = D(gap_ticks)/(state.fps or fps)
    near(sim-state.sim, active+carry, "handoff time", "0.000002")
    state.ticks, state.sim, state.fps = ticks, sim, fps
    need(abs(state.credited-state.area*RATE) <= D("0.00000000005")*(1+state.sequence),
         "sum of earned credit")
    return dict(equipped=equipped, target=D(start["target"]), count=state.sequence-initial, sequence=state.sequence,
                gain=state.area-before, area=state.area, paid=state.paid, balance=state.balance,
                purchase=purchase, tool=state.tool, mark=mark, active=active, capture_ticks=capture_ticks,
                gap_ticks=gap_ticks, carry=carry, ticks=ticks, sim=sim, hold=int(hold["clock"]),
                first_bill=min(bills) if bills else None, last_bill=max(bills) if bills else None,
                billing_ticks=len(set(bills)), fps=fps, crossings=crossings, details=details)



def village_setup(slug, meta, marker, rail):
    recipe, duration = VILLAGE[slug]
    d, request = meta["director"], meta["request"]
    need(request["recipe"] == recipe and request["save_hold"] is True, "village recipe or save")
    need(d["HUD"] == "off" and d["FPS"] == 5 and int(d["APPROACH"]) == duration
         and int(d["BUY_LIMIT"]) == 7 and D(d["EARN_TARGET"]) == 0, "village capture settings")
    need((d["WIDTH"], d["HEIGHT"], d["EVERY"]) == (960, 540, 10)
         and int(d.get("FOLLOW", 0)) == 0 and int(marker["keys"]) == 1
         and rail == VILLAGE_CAMERA, "village frame of reference")
    need(int(marker["acts"]) > 0, "village input sequence")


def verify_take(root, slug, ledger, previous, prior_hash):
    folder = root / "raw" / slug
    meta, index = read(folder / "take.json"), read(folder / "index.json")
    need(meta["take"] == slug == index["take"] and meta["internal"] is True
         and not meta["extra"] and meta["returncode"] == 0, "capture metadata")
    need(meta["wall_s"] > 0 and meta["director"]["HUD"] == ("off" if slug in VILLAGE else "on"),
         "timing or HUD")
    need(index["source_sha256"] == sha(folder / "take.json"), "take digest")
    verify_build(root, index["build"], meta)
    saved = source_link(meta, previous, prior_hash)
    checkpoint = root / "solo" / slug / "world.forest-globe-compact-extended-checkpoint"
    need(sha(checkpoint) == saved, "archived film checkpoint")
    event_file = folder / "ereignisse.txt"
    lines = event_file.read_text(encoding="utf-8").splitlines()
    need(index["event_lines"] == len(lines), "event count")
    row = examine(lines, meta["director"], ledger)
    if row["crossings"]:
        need(row["target"] == D(meta["director"]["EARN_TARGET"]), "declared wallet target")
    control_file = folder / "controls.tsv"
    marker = fields(lines[0])
    rail = ""
    if slug in VILLAGE:
        rail = sha(folder / "rail.tsv")
        village_setup(slug, meta, marker, rail)
    used = int(marker["acts"])
    controls = ""
    if used:
        controls = sha(control_file)
        actual = sum(bool(v.partition("#")[0].strip()) for v in control_file.read_text(encoding="utf-8").splitlines())
        need(used == actual, "input count")
    else:
        need(not control_file.exists(), "unexpected input file")
    frames, size = images(folder, meta, index)
    return dict(**row, slug=slug, images=frames, size=size, machine=index["build"],
                source=meta["source_sha256"] or "", checkpoint=saved, take=index["source_sha256"],
                frame_manifest=index["frames_sha256"], event_file=sha(event_file),
                index=sha(folder / "index.json"), controls=controls, rail=rail, wall=meta["wall_s"])


def verify(root, extra=PURCHASE_END, targets=()):
    need(sha(root / "banken/bots/asset-manifest.json") == BANK, "archived asset manifest")
    need(extra and len(targets) <= len(THRESHOLDS), "supply stage 7 before the targets")
    ordered = BASE + tuple(extra)
    names = ordered + tuple(targets)
    need(all(re.fullmatch(r"eisern[0-9]+[a-z]?", n) for n in names)
         and len(names) == len(set(names)), "invalid or repeated take name")
    state, rows = Ledger(), []
    for pos, slug in enumerate(names):
        prior = rows[-1] if rows else dict(slug=None, checkpoint=None)
        try:
            row = verify_take(root, slug, state, prior["slug"], prior["checkpoint"])
            if pos < len(BASE):
                need(row["tool"] == (1, 2, 2, 3, 3, 4, 4, 5, 5, 6)[pos], "different tool progression")
                need(row["machine"] == ("bots" if pos < 2 else "hofbau"), "wrong capture adapter")
            elif pos < len(ordered):
                need(row["tool"] == (7 if pos == len(ordered)-1 else 6), "stage 7 continuation")
            else:
                need(row["tool"] == row["equipped"] == 7 and not row["purchase"]
                     and row["machine"] == "hofbau" and row["gain"] > 0
                     and row["balance"] >= row["target"], "stage 7 wallet target")
            rows.append(row)
        except Invalid as error:
            raise Invalid(f"{slug} / {error}") from None
        except (OSError, ValueError, ArithmeticError, KeyError, TypeError, IndexError, struct.error):
            raise Invalid(f"{slug} / unreadable or malformed archive entry") from None
    saved_targets(rows[len(ordered):])
    return rows, state


def continuation(root, prefix, previous, village=False):
    """Verify one archived branch without mutating its parent ledger."""
    need(tuple(row["slug"] for row in prefix) == BASE + PURCHASE_END
         and previous.tool == 7 and previous.sequence == 7828, "branch origin")
    rows, state = prefix.copy(), replace(previous)
    names = tuple(VILLAGE) if village else WALLET
    for slug in names:
        old = rows[-1]
        try:
            row = verify_take(root, slug, state, old["slug"], old["checkpoint"])
            need(row["machine"] == "hofbau" and row["tool"] == row["equipped"] == 7
                 and not row["purchase"] and row["paid"] == old["paid"] and row["gain"] > 0
                 and row["balance"] - old["balance"] == row["gain"] * RATE, "branch balance")
            if village:
                need(row["target"] == 0 and not row["crossings"]
                     and row["capture_ticks"] == VILLAGE[slug][1], "village stop")
            rows.append(row)
        except Invalid as error:
            raise Invalid(f"{slug} / {error}") from None
        except (OSError, ValueError, ArithmeticError, KeyError, TypeError, IndexError, struct.error):
            raise Invalid(f"{slug} / unreadable or malformed archive entry") from None
    if village:
        need(state.sequence == 8916 and state.area == D("1383.7643797271"), "village final receipt")
    else:
        need(saved_targets(rows[len(prefix):]) == (1503,), "first saved wallet")
    return rows, state


def table(head, rows):
    buf = StringIO()
    out = csv.writer(buf, lineterminator="\n")
    out.writerow(head.split())
    out.writerows(rows)
    return buf.getvalue()


def de(v, digits=6):
    return f"{v:.{digits}f}".replace(".", ",")


def image_ref(frames, clock):
    if clock in frames:
        return str(clock)
    prev = max((i for i in frames if i < clock), default=None)
    after = min((i for i in frames if i > clock), default=None)
    return f"{prev} / {after}" if prev and after else "außerhalb"


def report(rows, state, relative=""):
    purchases = [(r, r["purchase"]) for r in rows if r["purchase"]]
    name = lambda i: TOOLS[i][1]
    wall = sum(r["wall"] for r in rows)
    active = sum(r["active"] for r in rows)
    gap = sum(r["carry"] for r in rows)
    ticks = sum(r["capture_ticks"] for r in rows)
    billing = sum(r["billing_ticks"] for r in rows)
    pictures = sum(len(r["images"]) for r in rows)
    lines = [
        f"# Vom Atem bis zum {name(state.tool)}", "",
        f"Die Prüfung verbindet {len(rows)} Aufnahmen über {len(rows)-1} Wiederaufnahmen. "
        f"{state.sequence} Flächenbuchungen auf {billing} verschiedenen Aufnahmetakten "
        f"belegen {de(state.area, 10)} m² neue Fläche. "
        f"Nach {len(purchases)} bezahlten Aufrüstungen verbleiben **{de(state.balance, 8)} Spielgeld**.", "",
        "## Am Feldbuch", "",
        "| Aufnahme | Werkzeug | Davor | Preis | Danach | Auftrag | Besitz bestätigt | Spielsekunde | Bildbeleg |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    for r, p in purchases:
        lines.append(f"| {r['slug']} | {name(r['tool'])} | {de(p['before'],8)} | {de(p['price'],2)} | "
                     f"{de(p['after'],8)} | {p['ordered']} | {p['confirmation']} | {de(p['sim'])} | "
                     f"{image_ref(r['images'], p['confirmation'])} |")
    lines += [
        "", "Auftrag und Bestätigung sind Dateibildnummern der jeweiligen Aufnahme. "
        "Zwei Nummern in der letzten Spalte begrenzen eine Lücke zwischen Stichproben. "
        "Dort belegt die Quittung den Zeitpunkt. Eine einzelne Nummer verweist auf das tatsächlich vorhandene PNG.", "",
        "## Neu aufgetaute Fläche", "",
        "| Aufnahme | Eingesetztes Werkzeug | Belegnummern | Erste bis letzte Buchung im Take | Neu in m² | Gesamt in m² | Guthaben am Halt |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for r in rows:
        seq = f"{r['sequence']-r['count']+1}–{r['sequence']}" if r["count"] else "—"
        timing = f"{r['first_bill']}–{r['last_bill']}" if r["count"] else "—"
        used = name(r["equipped"]) if r["count"] else "Nur Kauf"
        lines.append(f"| {r['slug']} | {used} | {seq} | {timing} | {de(r['gain'])} | "
                     f"{de(r['area'])} | {de(r['balance'],8)} |")
    lines += [
        "", f"Die Summe der auf zehn Stellen protokollierten Einzelgutschriften beträgt {de(state.credited,10)}. "
        f"Für den Kontostand gilt der kumulierte Flächenwert aus der letzten Buchung. "
        f"Startgeld {de(START_CREDIT,2)} plus {de(state.area,10)} Flächenertrag abzüglich "
        f"{de(state.paid,2)} Gesamtausgaben einschließlich des ersten Atems ergeben {de(state.balance,10)}.", "",
        "## Welche Uhr läuft?", "",
        "| Aufnahme | Takte/s | Bilder | Takte bis Halt | Übertrag in s | Spielsekunde am Halt | Laufzeit in s |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for r in rows:
        lines.append(f"| {r['slug']} | {r['fps']} | {len(r['images'])} | {r['capture_ticks']} | "
                     f"{de(r['carry'])} | {de(r['sim'])} | {de(r['wall'],3)} |")
    lines += [
        "", f"Die bestätigte Weltzeit am letzten Halt beträgt **{de(state.sim)} s**. "
        f"Sie umfasst {ticks} Takte zwischen Startmarke und Halt mit {de(active)} s "
        f"sowie {state.ticks-ticks} zusätzliche Welttakte mit {de(gap)} s zwischen den Abschnitten. "
        f"Insgesamt sind {state.ticks} Welttakte bestätigt.", "",
        f"Die gemessene Prozesslaufzeit aller Aufnahmen beträgt **{de(wall,3)} s**. "
        f"Die {pictures} geprüften Bilder umfassen vollständige Folgen und einzelne Stichproben. "
        f"Die unterschiedlichen Zeitskalen und die Grenzen der Auswertung erklärt die [Prüfanleitung]({relative}README.md).", "",
        "[Tabellarische Einzelwerte](salden.csv) · [Prüfsummen und Verkettung](pruefsummen.csv) · "
        f"[English fact sheet]({relative}FACT-CHECK.md)", "",
    ]
    sums = table(
        "take capture_build app_fps images mark hold world_ticks world_seconds fixed_steps fixed_seconds carry_steps "
        "carry_seconds process_seconds receipt_count receipt_steps first_bill last_bill final_sequence new_m2 total_m2 "
        "selected_tool total_spent balance order_clock owned_clock owned_world_seconds payment",
        ([r["slug"], r["machine"], r["fps"], len(r["images"]), r["mark"], r["hold"], r["ticks"],
          r["sim"], r["capture_ticks"], f"{r['active']:.6f}", r["gap_ticks"], f"{r['carry']:.6f}",
          r["wall"], r["count"], r["billing_ticks"], r["first_bill"], r["last_bill"], r["sequence"],
          f"{r['gain']:.10f}", f"{r['area']:.10f}", TOOLS[r["tool"]][0], r["paid"], f"{r['balance']:.10f}",
          p.get("ordered"), p.get("confirmation"), p.get("sim"), p.get("price")]
         for r in rows for p in (r["purchase"] or {},)))
    digest = table(
        "take revision executable_sha256 bank_sha256 take_sha256 index_sha256 events_sha256 frames_csv_sha256 "
        "controls_sha256 source_save_sha256 checkpoint_sha256 checked_png_bytes",
        ([r["slug"], REVISION, BINARIES[r["machine"]], BANK, r["take"], r["index"], r["event_file"],
          r["frame_manifest"], r["controls"], r["source"], r["checkpoint"], r["size"]] for r in rows))
    files = {"salden.csv": sums, "pruefsummen.csv": digest}
    branch = [r for r in rows if r["details"]]
    if branch:
        fork = rows[-len(branch)-1]
        village = branch[0]["slug"] in VILLAGE
        title = "Dorfplatz, Anger und Dorfrand" if village else "Guthaben nach dem Werkzeugkauf"
        count = "eine weitere Aufnahme" if len(branch) == 1 else f"{len(branch)} weitere Aufnahmen"
        lines[0] = "# " + title
        lines[2:2] = [
            f"Dieser Zweig beginnt nach dem Werkzeugkauf in **{fork['slug']}** mit "
            f"{de(fork['area'],10)} m² und {de(fork['balance'],10)} Spielgeld. "
            f"Er umfasst {count}, {sum(r['count'] for r in branch)} "
            f"Gutschriften und **{de(state.area-fork['area'],10)} m²** zusätzliche Fläche. "
            "Die Ausgaben bleiben unverändert. Die beiden Fortsetzungen desselben Speicherstands "
            "sind getrennte Spielverläufe.", "",
            f"Zwischen den Halten liegen {state.ticks-fork['ticks']} bestätigte Welttakte "
            f"und {de(state.sim-fork['sim'])} s Spielzeit. Davon entfallen "
            f"{de(sum(r['active'] for r in branch))} s auf die gemessenen Abschnitte "
            f"und {de(sum(r['carry'] for r in branch))} s auf die Übergänge. "
            f"Die zusätzliche Prozesslaufzeit beträgt {de(sum(r['wall'] for r in branch),3)} s. "
            f"Für diese Fortsetzung sind {sum(len(r['images']) for r in branch)} Bilder geprüft.", "",
            "[Einzelgutschriften der Fortsetzung](buchungen.csv)", "",
        ]
        files["buchungen.csv"] = table(
            "take receipt app_frame seconds_since_marker delta_m2 credit total_m2 balance_before balance_after",
            ([r["slug"], seq, clock, f"{D(clock-r['mark'])/r['fps']:.6f}", delta, earned,
              f"{area:.10f}", f"{before:.10f}", f"{after:.10f}"]
             for r in branch for seq, clock, delta, earned, area, before, after in r["details"]))
        if village:
            lines += [
                "## Sichtbarer Dorfzweig", "",
                "Alle sieben Fortsetzungen benutzen dieselbe feste Kamera und den bezahlten "
                "Flammenwerfer. Die Buchungen messen die gesamte neu aufgetaute Fläche des jeweiligen "
                "Durchgangs. Sie geben keinen Flächenanteil des Dorfes oder einzelner Bildbereiche an. "
                "Die Stichproben zeigen alle zehn Aufnahmetakte ein Bild. "
                "Die Zuordnung der Eingaben und Kameradaten steht im [Dorfprotokoll](dorf.csv).", "",
            ]
            files["dorf.csv"] = table(
                "take parent recipe approach_steps controls_sha256 rail_sha256 mark hold first_png last_png "
                "first_receipt last_receipt opening_balance closing_balance",
                ([r["slug"], old["slug"], VILLAGE[r["slug"]][0], r["capture_ticks"], r["controls"],
                  r["rail"], r["mark"], r["hold"], r["images"][0], r["images"][-1],
                  old["sequence"]+1, r["sequence"], f"{old['balance']:.10f}", f"{r['balance']:.10f}"]
                 for old, r in zip([fork]+branch[:-1], branch, strict=True)))
    crossings = [(r, c) for r in rows for c in r["crossings"]]
    if crossings:
        lines += [
            "## Erstmals erreichtes Guthaben", "",
            "| Schwelle | Aufnahme | App-Takt | Beleg | Davor | Danach | Bilder | Speicherziel des Takes |",
            "| ---: | --- | ---: | ---: | ---: | ---: | --- | ---: |",
        ]
        for r, c in crossings:
            lines.append(f"| {c['goal']} | {r['slug']} | {c['clock']} | {c['sequence']} | "
                         f"{de(c['before'],10)} | {de(c['after'],10)} | "
                         f"{image_ref(r['images'], c['clock'])} | {int(r['target'])} |")
        lines += [
            "", "Die Belegnummer bezeichnet die erste Buchung, die das jeweilige Guthaben erreicht oder "
            "überschreitet. Weitere Buchungen im selben Takt können den Betrag noch erhöhen. "
            "Pro Aufnahme gibt es genau einen hier geprüften Speicherstand am Ende. "
            "Eine niedrigere Schwelle im selben Take ist nur als Durchgang belegt. "
            "Die Bildspalte zeigt den genauen Bildtakt oder die umgebenden Stichproben.", "",
            "[Schwellen und Speicherziele](schwellen.csv)", "",
        ]
        files["schwellen.csv"] = table(
            "threshold take app_frame receipt balance_before balance_after cumulative_m2 save_target final_balance",
            ([c["goal"], r["slug"], c["clock"], c["sequence"], f"{c['before']:.10f}",
              f"{c['after']:.10f}", f"{c['area']:.10f}", int(r["target"]), f"{r['balance']:.10f}"]
             for r, c in crossings))
    return {"kette.md": "\n".join(lines), **files}


def publish(rows, state, target_dir, write):
    need(target_dir.resolve().is_relative_to(HERE), "linked target directory")
    if write:
        target_dir.mkdir(parents=True, exist_ok=True)
    for entry, content in report(rows, state, "../../" if target_dir != HERE else "").items():
        target = target_dir / entry
        need(not target.is_symlink(), "linked result file")
        if write:
            target.write_bytes(content.encode("utf-8"))
        else:
            need(target.is_file() and target.read_text(encoding="utf-8") == content, f"out of date / {entry}")
    print(f"E313 OK | {rows[-1]['slug']} | {len(rows)} takes | {sum(len(r['images']) for r in rows)} PNG | "
          f"{state.sequence} receipts | {state.tool} upgrades | {state.area:.10f} m2 | {state.balance:.10f} balance")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="Frozen 02-capture directory")
    parser.add_argument("--stufe7", nargs="+", metavar="TAKE",
                        help="Additional stage 6 earning takes followed by a confirmed purchase of stage 7")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--ziele", nargs="+", metavar="TAKE",
                      help="Saved stage 7 targets, 1503 followed by 3003 and/or 3603")
    mode.add_argument("--dorf", action="store_true", help="Only the recorded village branch after eisern16")
    parser.add_argument("--schreiben", action="store_true", help="Write tables here after all checks pass")
    args = parser.parse_args()
    need(not (args.dorf and args.stufe7), "village starts from the original eisern16")
    rows, state = verify(args.archive, args.stufe7 or PURCHASE_END, args.ziele or ())
    if args.ziele:
        target_dir = HERE / "anschluss" / str(int(rows[-1]["target"]))
        publish(rows, state, target_dir, args.schreiben)
    elif args.stufe7:
        publish(rows, state, HERE, args.schreiben)
    else:
        # Both independently restored careers must validate before writing.
        village = continuation(args.archive, rows, state, village=True)
        if not args.dorf:
            wallet = continuation(args.archive, rows, state)
            publish(rows, state, HERE, args.schreiben)
            publish(*wallet, HERE / "anschluss/1503", args.schreiben)
        publish(*village, HERE / "anschluss/dorf", args.schreiben)


if __name__ == "__main__":
    try:
        main()
    except Invalid as error:
        print(f"E313 STOP | {error}", file=sys.stderr)
        raise SystemExit(1)
    except (OSError, ValueError, ArithmeticError, KeyError, IndexError, TypeError):
        print("E313 STOP | incomplete or unreadable archive", file=sys.stderr)
        raise SystemExit(1)
