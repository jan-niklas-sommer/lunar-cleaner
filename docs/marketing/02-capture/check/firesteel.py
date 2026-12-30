"""Verify the separate V12 workbench take from the private archive, offline.

python -B firesteel.py <02-capture/raw> zwei12 [--frame HOST_FRAME] [--out NEW.json]
This checks recorded events and exact sampled source files, never pixel visibility.
"""
import argparse
import csv
import hashlib
import io
import json
import re
import struct
import sys
from collections import Counter, defaultdict
from decimal import Decimal as D
from pathlib import Path

CUES = "earn1 earn2 earn3 earn4 earn5 earn6 settle workbench strike meet pull_back doorway sidestep window".split()
SHOP = "WORKBENCH REVIEW ORDER PURCHASE".split()
STILLS = ("doorway", "window")
TOL = D("0.00000002")
BILL = re.compile(r"BILL (\d+) (\d+) ([01]) Some\(([01])\) (\d+\.\d+) (\d+\.\d+) (\d+\.\d+)")


class Missing(ValueError):
    """Fixed diagnostic only. Never echo log text, paths or private identifiers."""


def need(test, message):
    if not test:
        raise Missing(message)


def only(rows):
    need(len(rows) == 1, "missing or repeated event")
    return rows[0]


def close(a, b):
    return abs(D(a) - D(b)) <= TOL


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def fields(tokens):
    d = dict(x.split("=", 1) for x in tokens)
    need(len(d) == len(tokens), "duplicate event field")
    return d


def split(lines, role):
    events, bills, records = defaultdict(list), [], {}
    for line in lines:
        if line.startswith("BILL "):
            m = BILL.fullmatch(line)
            need(m and role == "host", "unexpected receipt")
            at, seq, actor, tool, delta, paid, credit = m.groups()
            bills.append((int(at), int(seq), int(actor), int(tool), D(delta), D(paid), D(credit)))
        elif line.startswith("CAMERA RECORD "):
            row = line.split()[2:]
            need(role == "host" and len(row) == 15 and int(row[0]) not in records, "unexpected account")
            records[int(row[0])] = row
        elif line.startswith("CAMERA MARK "):
            events["MARK"].append(fields(line.split()[2:]))
        elif line.startswith("CAMERA SLATE "):
            events["SLATE"].append(int(line.split()[2]))
        elif line.startswith("DUO "):
            _, name, *tokens = line.split()
            need(name in SHOP or name in {"PROFILE", "PLAN", "START", "END", "TAKE", "CHECK", "RIG"},
                 "unknown or blocked cue")
            row = fields(tokens)
            need(role == "host" if name in SHOP else row["role"] == role, "incorrect role")
            events[name].append(row)
    return events, bills, records


def side(lines, role, frames):
    e, bills, records = split(lines, role)
    profile, plan, mark = (only(e[k]) for k in ("PROFILE", "PLAN", "MARK"))
    need(profile["profile"] == "V12" and profile["wallet"] == "host_only"
         and mark["keys"] == mark["acts"] == "0", "wrong profile or camera")
    need(plan["model"] == "villages/haeuser/huette_fischer", "not the fishing hut")
    need([r["cue"] for r in e["TAKE"]] == CUES, "incomplete cue sequence")
    times = {r["cue"]: int(r["clock"]) for r in e["TAKE"]}
    times["final"] = int(only(e["END"])["clock"])
    ordered = list(times.values())
    start = int(only(e["START"])["clock"])
    need(start == times["strike"] and abs(only(e["SLATE"]) - start) <= 1
         and all(x < y for x, y in zip(ordered, ordered[1:])), "bad cue timing")
    reads = e["CHECK"]
    need(reads and all(r["world"] == reads[0]["world"] and
         (r["wallet"] == "host_only") == (role == "guest") and
         all(re.fullmatch("[0-9a-f]{16}", r[k]) for k in ("mask", "world")) for r in reads),
         "world or wallet mismatch")
    need(all(int(x["clock"]) <= int(y["clock"]) and int(x["seq"]) <= int(y["seq"])
             and D(x["area_m2"]) <= D(y["area_m2"]) for x, y in zip(reads, reads[1:])),
         "non-monotone observations")
    state = {cue: only([r for r in reads if r["cue"] == cue]) for cue in ("earned", "final")}
    need(int(state["earned"]["clock"]) == times["workbench"] and
         int(state["final"]["clock"]) == times["final"], "wrong state timing")
    rigs = {(int(r["clock"]), r["cue"]): r for r in e["RIG"]}
    need(len(rigs) == len(e["RIG"]) and (role == "host" or not rigs), "bad glove witness")
    witnesses = {}
    for cue, stop in zip(STILLS, ("sidestep", "final")):
        found = []
        for r in reads:
            at = int(r["clock"])
            if r["cue"] != cue or at not in frames:
                continue
            need(times[cue] <= at < times[stop], "out-of-order porch read")
            rig = rigs.get((at, cue), {})
            if role == "host" and (rig.get("item") != "feuerstock" or rig.get("mounted_with_gloves") != "true"):
                continue
            if (r["parka"] == "true" and abs(D(r["bearing_deg"])) < 24 and D("1") < D(r["gap_m"]) < 8
                    and all(r[k] == state["final"][k] for k in ("area_m2", "mask", "seq"))):
                found.append(at)
        need(found, "no exact archived porch sample with required model reads")
        witnesses[cue] = found
    return dict(events=e, bills=bills, records=records, times=times, state=state, witnesses=witnesses,
                plan=[plan["model"], plan["slot"], mark["seed"], mark["radius"]])


def account(host, frames):
    e, t = host["events"], host["times"]
    opening, review, order, receipt = [only(e[key]) for key in SHOP]
    moments = [int(x["clock"]) for x in (opening, review, order, receipt)]
    timing = [t["workbench"], *moments, t["strike"]]
    need(all(a < b for a, b in zip(timing, timing[1:])), "purchase timing")
    need(all(x["item"] == "feuerstock" for x in (opening, review, order, receipt))
         and review["title_visible"] == review["price_visible"] == order["catalog_visible"] == "true"
         and receipt["owned"] == receipt["selected"] == "true" and receipt["index"] == "1",
         "missing catalog, ownership or selection evidence")
    cost = D(opening["cost"])
    need(cost > 0 and all(close(cost, x) for x in (review["cost"], receipt["cost"], receipt["debit"]))
         and close(D(receipt["before"]) - D(receipt["balance"]), cost), "unconfirmed debit")
    earned, final = (host["state"][k] for k in ("earned", "final"))
    need(close(opening["balance"], earned["wallet"]) and close(receipt["before"], earned["wallet"])
         and close(opening["area_m2"], earned["area_m2"]) and close(receipt["area_m2"], earned["area_m2"])
         and receipt["source"] == earned["seq"], "workbench not settled")
    count, area, credit, previous, last = Counter(), D(0), D(0), 0, 0
    for at, seq, actor, tool, delta, paid, euros in host["bills"]:
        need(at >= last and seq > previous and delta > 0 and euros > 0, "receipt order or amount")
        previous, last = seq, at
        if tool == 0:
            need(t["earn1"] <= at < t["workbench"] and seq <= int(earned["seq"]), "breath outside earning")
        else:
            need(t["strike"] <= at < t["meet"] and actor == 0 and int(earned["seq"]) < seq <= int(final["seq"]),
                 "unexpected strike")
            if not count[0, 1]:
                need(close(area, earned["area_m2"]) and close(credit, earned["wallet"]), "missing earnings")
        count[actor, tool] += 1
        area += delta
        credit += euros
        need(close(area, paid), "missing or conflicting paid surface")
    need(count[0, 0] and count[1, 0] and count[0, 1], "missing player or strike receipt")
    need(close(area, final["area_m2"]) and close(credit - cost, final["wallet"]), "unbalanced account")
    held = sorted(i for i in frames if moments[1] < i < moments[2])
    need(held, "catalog interval has no archived frame")
    menu = held[len(held) // 2]
    # The initial breath is already paid for on a new world. Compare net
    # additional spending to that actual starting ledger, never assume zero.
    initial = [D(row[10]) for at, row in host["records"].items()
               if at < t["earn1"] and row[6:8] == ["0", "atem"] and D(row[8]) == D(row[9]) == 0]
    need(initial and min(initial) == max(initial) and initial[0] >= 0, "missing fresh account")
    for at in [menu, *sum(host["witnesses"].values(), [])]:
        row = host["records"].get(at)
        state = earned if at == menu else final
        need(row and row[2:6] == ["true", "true", "false", "false"] and row[11] == "false"
             and row[6] == state["seq"] and row[7] == ("atem" if at == menu else "feuerstock")
             and close(row[8], state["area_m2"]) and close(row[9], state["wallet"])
             and close(D(row[10]) - initial[0], 0 if at == menu else cost), "missing matching camera account")
    return dict(catalog_frame=menu, purchase_frame=moments[3], cost_eur=float(cost),
                positive_breaths=[count[0, 0], count[1, 0]], positive_host_strikes=count[0, 1],
                earned_eur=float(earned["wallet"]), final_eur=float(final["wallet"]))


def paired(host, guest):
    need(host["plan"] == guest["plan"], "different scene or plan")
    for cue in ("earned", "final"):
        a, b = [v["state"][cue] for v in (host, guest)]
        need(all(a[k] == b[k] for k in ("world", "mask", "seq", "area_m2"))
             and a["dir"] == b["peer"] and a["peer"] == b["dir"], "unmatched shared state or poses")
    a, b = (host["state"][cue] for cue in ("earned", "final"))
    need(a["mask"] != b["mask"] and D(a["area_m2"]) < D(b["area_m2"]), "no shared frost change")
    # The two app clocks run independently. Compare the observed positions
    # directly at each stationary cue. Their frame numbers need not coincide.
    views = {}
    for cue in STILLS:
        def witnesses(v):
            return [r for r in v["events"]["CHECK"] if r["cue"] == cue and
                    int(r["clock"]) in v["witnesses"][cue]]
        hs, gs = witnesses(host), witnesses(guest)
        need(all(h["dir"] == g["peer"] and h["peer"] == g["dir"] and h["gap_m"] == g["gap_m"]
                 for h in hs for g in gs), "unmatched still positions")
        views[cue] = dict(gap_m=float(hs[0]["gap_m"]), source_sequence=int(hs[0]["seq"]),
                          host_after_slate=[int(r["clock"])-only(host["events"]["SLATE"]) for r in hs],
                          guest_after_slate=[int(r["clock"])-only(guest["events"]["SLATE"]) for r in gs])
    return views


def load(folder, role):
    meta, table, log = [(folder / name).read_bytes() for name in ("take.json", "frames.csv", "ereignisse.txt")]
    data, index = json.loads(meta), json.loads((folder / "index.json").read_bytes())
    lines = log.decode().splitlines()
    need(sha(meta) == index["source_sha256"] and sha(table) == index["frames_sha256"]
         and data["take"] == index["take"] == folder.name and len(lines) == index["event_lines"], "archive mismatch")
    d, p = data["director"], data["profile"]
    need(data["internal"] is True and data["returncode"] == 0 and data["assets"] == "wald" and not data["extra"]
         and not data["request"]["recipe"] and not data["resumed"] and not d["CONTINUE"] and d["MODE"] == role
         and d["DUO_FIRESTEEL"] == d["ON_SLATE"] == "1" and d["HUD"] == "off" and p["FIELDBOOK_COMPACT_NETWORK"] == 1
         and p["SESSION_NETWORK_SCOPE"] == "local" and d["FPS"] == 30 and d["WIDTH"] >= 1920
         and d["WIDTH"] * 9 == d["HEIGHT"] * 16, "unexpected capture mode")
    rows = list(csv.DictReader(io.StringIO(table.decode())))
    frames = {int(r["frame"]): r for r in rows}
    keys = list(frames)
    need(keys and len(keys) == len(rows) == data["frames"] == index["images"] and
         d["FIRST"] <= keys[0] <= keys[-1] <= d["LAST"] and d["EVERY"] > 0 and
         all(y - x == d["EVERY"] for x, y in zip(keys, keys[1:])), "frame sequence")
    result = side(lines, role, frames)
    samples = sum(result["witnesses"].values(), [])
    if role == "host":
        result["account"] = account(result, frames)
        samples.append(result["account"]["catalog_frame"])
    sources = {}
    for n in sorted(samples):
        path = folder / f"f-{n:07d}.png"
        need(path.is_file() and not path.is_symlink(), "missing sampled source")
        raw, row = path.read_bytes(), frames[n]
        need(len(raw) == int(row["bytes"]) and sha(raw) == row["sha256"] and raw.startswith(b"\x89PNG\r\n\x1a\n")
             and raw.endswith(b"IEND\xaeB\x60\x82") and struct.unpack(">II", raw[16:24]) == (d["WIDTH"], d["HEIGHT"]),
             "sampled PNG header or digest")
        sources[n] = row["sha256"]
    result["sources"] = sources
    result["plan"].extend([d["WIDTH"], d["HEIGHT"], data["executable_sha256"], data["manifest_sha256"]])
    result["events_sha256"] = sha(log)
    return result


def check(root, take, frame=None):
    need(re.fullmatch("[a-z0-9][a-z0-9_-]{0,49}", take), "invalid take name")
    pair = {role: load(root / f"{take}-{role}", role) for role in ("host", "guest")}
    h = pair["host"]
    views = paired(h, pair["guest"])
    need(frame is None or frame in sum(h["witnesses"].values(), []), "no exact model reads for requested frame")
    report = dict(schema=1, take=take, profile="V12", requested_host_frame=frame, account=h["account"],
                  matching_positions=views,
                  confirmed_m2={k: float(v["area_m2"]) for k, v in h["state"].items()},
                  sequence={k: int(v["seq"]) for k, v in h["state"].items()},
                  scope="Logged scene nodes and account, sampled archived PNG headers and hashes. "
                        "No pixel judgment, listening test or publication approval.")
    for role, result in pair.items():
        report[role] = dict(cue_samples=result["witnesses"], sampled_png_sha256=result["sources"],
                            events_sha256=result["events_sha256"])
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("take")
    parser.add_argument("--frame", type=int)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    try:
        text = json.dumps(check(args.raw, args.take, args.frame), indent=2, allow_nan=False) + "\n"
        if args.out:
            with args.out.open("x", encoding="utf-8", newline="\n") as f:
                f.write(text)
        else:
            print(text, end="")
    except (OSError, ValueError, KeyError, TypeError, IndexError, ArithmeticError, struct.error) as error:
        print("INCOMPLETE", str(error) if isinstance(error, Missing) else type(error).__name__, file=sys.stderr)
        sys.exit(1)
