"""Lokale E311-Prüfung. Keine Netzaufrufe und keine Änderungen an den Spielquellen."""
from __future__ import annotations

import argparse
import collections
import csv
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import posixpath
import re
import struct
import subprocess
import tomllib

from zuordnung import GRUPPEN, SICHTUNG

HIER = Path(__file__).resolve().parent
W = "546b4eb0593f4ee735841e65fee639b0b3eb05a2"
R = "cb18269055c43aba87b0616dcf756e516700c02a"
H = "0f0f728d541ad001b0a14cc68d0cc58eb628e73f"
BANK = {
    "wald": (W, "1473b75d03c9d85d50d945910c918cde19454b0ed9c8dda6c33eca9382046def"),
    "bots": (R, "da33b72ba7e00ceddd5c7ee4c069920e11a13885ef19d2b70b04445ffed258bd"),
    "home": (W, "c608299155391be5fb94851fb85940db7d1e677d7fddae04ee6c097a10cf3770"),
    "v19": (W, "0a6a24b2edb3d0ffc860ec2120198bb5e2a2d8f87c7e24e70e19c2ab71b0c8eb"),
}


def muss(ok, where):
    if not ok:
        raise ValueError(str(where))


def sha(b):
    return hashlib.sha256(b).hexdigest()


def blob(b):
    return hashlib.sha1(f"blob {len(b)}\0".encode() + b).hexdigest()


def dump(data):
    return (json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n").encode()


def tabelle(rows):
    f = io.StringIO(newline="")
    out = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
    out.writeheader()
    out.writerows(rows)
    return f.getvalue().encode()


def pfad(base, rel):
    p = PurePosixPath(rel)
    muss(not p.is_absolute() and ".." not in p.parts and ":" not in rel and "\\" not in rel, rel)
    r = base / p
    muss(r.resolve().is_relative_to(base.resolve()), rel)
    return r


def git(basis, *args, data=b""):
    env = dict(os.environ, GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0", GIT_OPTIONAL_LOCKS="0")
    return subprocess.run(
        ["git", "-C", str(basis / "capture"), *args],
        env=env, input=data, check=True, stdout=subprocess.PIPE,
    ).stdout


def gitbaum(basis, pin):
    tree = git(basis, "ls-tree", "-r", "-z", "--format=%(objectname) %(path)", pin,
               "art", "assets", "src", "docs", "tools", "examples")
    return {entry[41:].decode(): entry[:40].decode() for entry in tree.split(b"\0") if entry}


def gruppe(src):
    for name, (prefix, *_rest) in GRUPPEN.items():
        if src.startswith(prefix):
            return name
    raise ValueError("Fehlende Quellfamilie " + src)


def glb(b, rel):
    magic, version, size, n, typ = struct.unpack_from("<4sIII4s", b)
    muss((magic, version, size, typ) == (b"glTF", 2, len(b), b"JSON"), rel)
    g = json.loads(b[20:20+n])
    images = []
    for node in g.get("images", []) + g.get("buffers", []):
        u = node.get("uri", "")
        if u and not u.startswith("data:"):
            muss(not u.startswith("/") and ":" not in u and "\\" not in u, u)
            images.append(posixpath.normpath(posixpath.join(posixpath.dirname(rel), u)))
    return g, images


def auswertung(basis, out, trees):
    ledger, links, analyse = [], [], {}
    stats, lauf = {}, {}
    for bank, (pin, digest) in BANK.items():
        m = (basis / bank / "forest/asset-manifest.json").read_bytes()
        muss(sha(m) == digest, bank)
        muss(m == (out.parent / "banken" / bank / "asset-manifest.json").read_bytes(), bank)
        doc = json.loads(m)
        muss(doc["source_commit"] == pin, bank)
        if bank == "v19":
            muss(doc["tree_source_commit"] == H, bank)
        rows = doc["files"]
        alle = {v["path"]: v for v in rows.values()}
        muss(len(rows) == len(alle), bank)
        lauf[bank] = {rel: (v["sha256"], v["bytes"]) for rel, v in alle.items()}
        cnt, deps, fonds = collections.Counter(), [], collections.Counter()
        for key, row in sorted(rows.items()):
            rel = row["path"]
            src, rev = row.get("source_path", key), row.get("source_commit", pin)
            name = gruppe(src)
            muss(rev == (H if bank == "v19" and (src.startswith("art/claude-cozy/nature/") or
                                               rel.startswith("forest/texturen/")) else pin), src)
            b = (basis / bank / rel).read_bytes()
            muss(len(b) == row["bytes"] and sha(b) == row["sha256"], rel)
            muss(blob(b) == row["git_blob"] == trees[rev][src], (bank, rev, src))
            cnt[name] += 1
            fonds[rev] += 1
            ledger.append(dict(bank=bank, gruppe=name, laufzeit=rel, quelle=src, commit=rev,
                               git_blob=row["git_blob"], sha256=row["sha256"], bytes=len(b)))
            if rel.endswith(".glb"):
                g, bilder = glb(b, rel)
                for image in bilder:
                    muss(image in alle, f"{bank} {rel} → {image}")
                    deps.append(image)
                    links.append(dict(bank=bank, modell=rel, extern=image, sha256=alle[image]["sha256"]))
                if bank == "home" and name in {"katze", "heim", "dorfhaus"}:
                    nodes = [n.get("name", "") for n in g["nodes"]]
                    analyse[rel] = dict(
                        sha256=row["sha256"], knoten=len(nodes),
                        clips=[a.get("name", "") for a in g.get("animations", [])],
                        ausgewaehlte_knoten=[n for n in nodes if re.match(
                            r"^(Kaminfeuer|Haustuer|Katze|Koerbchen|Huette)", n, re.I)],
                        bilder=sorted(set(bilder)),
                    )
            if rel == "balancing.toml" and bank != "home":
                t = tomllib.loads(b.decode())["waldflotte"]["tiers"][0]
                muss((t["id"], t["device"], t["price"]) == ("g_klasse", "Transport", 3600), t["id"])
        muss(sum(r["bytes"] for r in rows.values()) == doc["total_bytes"], bank)
        muss((len(deps), len(set(deps))) == (doc["external_dependencies"], doc["unique_dependencies"]), bank)
        stats[bank] = dict(
            manifest_sha256=digest, commit=pin, dateien=len(rows), bytes=doc["total_bytes"],
            nach_commit=dict(sorted(fonds.items())), nach_gruppe=dict(sorted(cnt.items())),
            natur=doc["nature_sources"], glb_verweise=len(deps), glb_zieldateien=len(set(deps)),
        )
        print(bank, len(rows), "Dateien vollständig geprüft.", flush=True)
    diff = []
    ref = lauf["wald"]
    for bank in ("bots", "home", "v19"):
        dort = lauf[bank]
        gleich = 0
        for rel in sorted(ref.keys() | dort.keys()):
            if ref.get(rel) == dort.get(rel):
                gleich += 1
                continue
            typ = "fehlt" if rel not in dort else "zusätzlich" if rel not in ref else "andere Bytes"
            diff.append(dict(bank=bank, laufzeit=rel, abweichung=typ,
                             sha_wald=ref.get(rel, [""])[0], sha_bank=dort.get(rel, [""])[0]))
        stats[bank]["gegen_wald"] = {"gleich": gleich, **collections.Counter(
            x["abweichung"] for x in diff if x["bank"] == bank)}
    k = analyse["forest/claude/tiere/katze_lod0.glb"]
    haus = analyse["forest/claude/infrastructure/base/models/homebase_lod0.glb"]
    muss(k["clips"] == ["Gehen", "Stehen", "Sitzen", "Putzen", "Schlafen"], k)
    muss(haus["clips"] == ["Leben", "Fortschritt"] and haus["knoten"] == 333, haus)
    muss(len([p for p in analyse if "villages/haeuser/" in p]) == 36, "Dorfhäuser")
    return stats, {
        "dateien.csv": tabelle(ledger), "abweichungen.csv": tabelle(diff),
        "bildverweise.csv": tabelle(links), "haus-und-katze.json": dump(analyse),
    }


def auszug(src, text):
    """Nummerierte Originalzeilen. Die vollständigen Dokumente bleiben im Spiel-Checkout."""
    lines = text.splitlines()
    if src.endswith(".toml"):
        first = lines.index("[[waldflotte.tiers]]")
        return {str(i + 1): lines[i] for i in range(first, first + 5)}
    if src.endswith("License.txt"):
        return {}
    if src.endswith(".json"):
        pattern = r'"(license|authoring|original_art)"\s*:'
    elif src.endswith(".rs"):
        pattern = (r"models/(player/(?:host|guest)\.glb|bots/|e226/\{id\}|waldflotte/)|front/gelaendewagen|"
                   r"FiraSans-|studio/cozy/|forest/claude/(?:tiere|infrastructure/base/|effekte/kaminfeuer|villages/)|"
                   r"articulated models|original GLB|ModelSet::load|base/models/homebase_lod0|"
                   r"const (?:HOUSE|CAT|BASKET|FIRE_ATLAS):")
    elif src.endswith(".wesl"):
        pattern = r"^//"
    elif src.endswith(".py"):
        pattern = r"meshkit|gelaendewagen|resvg|SVG master|source\.glob"
    elif src.endswith("E286-tree-provenance.md"):
        pattern = r"Eigentümerentscheidung|18:23|0f0f728d|13 Baumfamilien|Bildabhängigkeiten"
    else:
        pattern = (r"eigen(e|e[nr])? |keine.*(daten|quelle|grafik|plattform|material|textur|bild|lizenz|"
                   r"download|fremd|marke|dritt)|keinerlei|vollständig durch|Projektrechte|Autor|Urheber|"
                   r"Rechte/Weitergabe|Nutzungs|Projektbedingungen|Lizenz|Weitergabe|Stimmungsreferenz|"
                   r"Proportionsreferenz|Herkunft|prozedural|CC0-1\.0|OFL|Open Font|Projektfonts|bevy_feathers|"
                   r"Original(e|er)? |generiert ausschließlich|ursprüngliche|source and generated|external art|"
                   r"original procedural|external model|fieldbook|Fremd|selbst|Fira Sans|Umgebungs|"
                   r"Ursprung.+Sitz|Katalogbilder|Kaminfeuer|Hauskatze|Gehen.+Putzen|Einzelquellen|"
                   r"^(?:# |\| [0-9]+[–0-9]* \|)|^Alle PNGs")
    chosen = {str(i): s for i, s in enumerate(lines, 1)
              if s.strip() and re.search(pattern, s, re.I) and not re.search(
                  r"[A-Z]:[\\/]|\\Users\\|\.forest-join|(?:\b\d{1,3}\.){3}\d{1,3}\b", s)}
    if not chosen:
        chosen = {str(i): s for i, s in enumerate(lines[:5], 1) if s.strip()}
    return chosen


def quellen(basis, trees, out):
    # Pro Text genau eine Kopie je unterschiedlichem Blob, auch wenn zwei Pins darauf zeigen.
    docs = collections.defaultdict(set)
    for name, (_, _, _, paths) in GRUPPEN.items():
        for path in paths:
            docs[path].add(name)
    refs = {}
    for path in sorted(docs):
        pins = [W]
        if path in trees[R]:
            pins.append(R)
        if path in ("art/claude-cozy/nature/README.md", "art/claude-cozy/texturen/README.md"):
            pins.append(H)
        for pin in pins:
            key = path, trees[pin][path]
            refs.setdefault(key, []).append(pin)
    gitdata = git(basis, "cat-file", "--batch",
                  data="".join(sha1 + "\n" for _, sha1 in refs).encode())
    stream = io.BytesIO(gitdata)
    records, result = [], {}
    for (path, sha1), pins in refs.items():
        h, typ, size = stream.readline().decode().strip().split()
        content = stream.read(int(size))
        muss(h == sha1 == blob(content) and typ == "blob" and stream.read(1) == b"\n", path)
        rec = dict(quelle=path, git_blob=h, sha256=sha(content), gueltig_an=pins,
                   gruppen=sorted(docs[path]), zeilen=auszug(path, content.decode("utf-8-sig")))
        if path.startswith("assets/fonts/"):
            rec["original"] = "lizenz/" + Path(path).name
            result[rec["original"]] = content
            font_doc = (out.parent / "fonts" / Path(path).name).read_bytes()
            muss(content.replace(b"\r\n", b"\n") == font_doc.replace(b"\r\n", b"\n"), path)
            rec["fonts_sha256"] = sha(font_doc)
        if path.startswith("art/vegetation/") and path.endswith("manifest.json"):
            d = json.loads(content)
            for gruppenname in docs[path]:
                if GRUPPEN[gruppenname][2] == "CC0-1.0":
                    muss(d.get("license") == "CC0-1.0", path)
        records.append(rec)
    muss(not stream.read(), "Zusätzliche Daten im Git-Strom")
    result["textbelege.json"] = dump(records)
    return result, len(docs)


def sichtung(out):
    seen = []
    for take, frame, bank, groups, label, what in SICHTUNG:
        raw = out.parent / "raw" / take
        src, index = raw / "take.json", raw / "index.json"
        facts = json.loads(src.read_bytes())
        idx = json.loads(index.read_bytes())
        pin, digest = BANK[bank]
        muss(facts["take"] == idx["take"] == take and facts["internal"] and facts["returncode"] == 0, take)
        muss(sha(src.read_bytes()) == idx["source_sha256"], take)
        muss(facts["manifest_sha256"] == digest and facts["assets"] == bank, take)
        muss(facts["build"]["revision"] == pin and facts["build"]["original_build"] is False, take)
        muss(facts["build"]["compatibility"] is True, take)
        muss((facts.get("extra") or []) == (["--gesamtprobe"] if bank == "home" else []), take)
        md = facts["director"]
        path = raw / f"f-{frame:07d}.png"
        f = path.read_bytes()
        table = (raw / "frames.csv").read_bytes()
        muss(sha(table) == idx["frames_sha256"], take)
        rows = [r for r in csv.DictReader(io.StringIO(table.decode())) if int(r["frame"]) == frame]
        muss(len(rows) == 1 and int(rows[0]["bytes"]) == len(f) and rows[0]["sha256"] == sha(f), path)
        muss(f[:8] == b"\x89PNG\r\n\x1a\n", path)
        w, h = struct.unpack_from(">II", f, 16)
        muss((w, h) == (md["WIDTH"], md["HEIGHT"]) and bool(facts["frames"]), path)
        muss(all(g in GRUPPEN for g in groups.split()), groups)
        events = raw / "ereignisse.txt"
        text = events.read_text("utf8") if events.is_file() else ""
        seed = re.search(r"^CAMERA MARK clock=\d+ seed=(\d+) ", text, re.M)
        diff = ""
        if take.startswith("zwei"):
            hit = re.search(r"^DUO START role=(host|guest) clock=(\d+)", text, re.M)
            muss(hit and hit[1] == md["MODE"], take)
            diff = frame - int(hit[2])
            muss(diff >= 0 or (diff == -1 and label == "Referenz"), take)
        if bank == "home":
            muss(md["MODE"] in {"catwash", "catfire"} and md["HUD"] == "off", take)
        if "feldbuch" in groups or "hud" in groups:
            muss(md["HUD"] == "on", take)
        if take in {"atem01", "eisern08"}:
            needle = "feuerstock" if take == "atem01" else "sturmfeuerzeug"
            muss(re.search(r"^EARN PURCHASE .* id=" + needle + " ", text, re.M), take)
        if take == "dach03":
            for k in (248, 263):
                muss(re.search(fr"^TRAUFE HIT {k} .*site=BuildingShell .*changed=true", text, re.M), take)
        if take == "ast04":
            muss(re.search(r"^TRAUFE HIT 295 .*site=VegetationSnow .*changed=true", text, re.M), take)
        seen.append(dict(take=take, frame=frame, bezug=label, bank=bank, gruppen=groups, befund=what,
                         quelle=path.relative_to(out.parent).as_posix(), sha256=sha(f),
                         breite=w, hoehe=h, modus=md["MODE"], fps=md["FPS"], hud=md["HUD"],
                         profil=facts["profile"]["VISUAL_PROFILE"], seed=seed[1] if seed else "",
                         ab_duo_start=diff, build=pin, exe_sha256=facts["executable_sha256"],
                         take_sha256=idx["source_sha256"], manifest_sha256=digest))
    return seen


def motivdaten(basis):
    # Nur die für die Zuordnung erforderlichen lokalen Weltkoordinaten.
    result = {}
    for take in ["giebel02", "dach03"]:
        lines = (basis / "logs" / (take + ".log")).read_text("utf8", errors="replace").splitlines()
        huts, target = {}, None
        for line in lines:
            if line.startswith("CAMERA HUT "):
                _, _, obj, x, _y, z, *_ = line.split()
                muss(re.fullmatch("villages/[a-z_]+/[a-z_]+", obj), obj)
                huts[obj] = (float(x), float(z))
            if take == "giebel02" and line.startswith("LAKE ARRIVE ridge "):
                x, _y, z = line.split("target_xyz=")[1].split()[0].split(",")
                target = float(x), float(z)
            if take == "dach03" and line.startswith("TRAUFE HIT 248 "):
                x, _y, z = line.split("hit=")[1].split()[0].split(",")
                target = float(x), float(z)
        muss(huts and target, take)
        d = {name: round(((target[0] - x)**2 + (target[1] - z)**2)**.5, 4)
             for name, (x, z) in sorted(huts.items())}
        result[take] = dict(marke="LAKE ARRIVE ridge" if take == "giebel02" else "TRAUFE HIT 248",
                            ziel_xz_m=target, objekte_xz_m=dict(sorted(huts.items())), abstand_xz_m=d,
                            naechstes_objekt=min(d, key=d.get))
    muss(result["giebel02"]["naechstes_objekt"].endswith("/huette_fischer"), "Kameraziel")
    muss(result["dach03"]["naechstes_objekt"].endswith("/schuppen"), "Kontakt")
    return result


def familientabelle(stats, seen):
    result = []
    for key, (_paths, desc, status, references) in GRUPPEN.items():
        subjects = sorted({s["take"] for s in seen if key in s["gruppen"].split()})
        counts = {b: stats[b]["nach_gruppe"].get(key, 0) for b in BANK}
        muss(any(counts.values()), key)
        result.append(dict(
            gruppe=key, herkunft_laut_projekt=desc, lokaler_vermerk=status, **counts,
            bildbeispiel=" ".join(subjects) or "ohne Sichtzuordnung",
            belegpfade=" | ".join(references) or "siehe getrennte Tabelle",
        ))
    return tabelle(result)


def kern(basis, out):
    trees = {pin: gitbaum(basis, pin) for pin in (W, R, H)}
    docs, n = quellen(basis, trees, out)
    seen = sichtung(out)
    stats, files = auswertung(basis, out, trees)
    files.update(docs)
    files["motive.csv"] = tabelle(seen)
    files["gruppen.csv"] = familientabelle(stats, seen)
    files["befund.json"] = dump(dict(
        ticket="E311", geltung="Interne Vorabprüfung der Spielbildquellen",
        oeffentliche_freigabe=False, werbeausgaben=False, einzelasset_weitergabe=False,
        banken=stats, bildbeispiele=len(seen), takes=sorted({x["take"] for x in seen}),
        gruppen=len(GRUPPEN), belegpfade=n, textfassungen=len(json.loads(docs["textbelege.json"])),
        gebaeude=motivdaten(basis),
    ))
    for p in ("pruefen.py", "zuordnung.py", "README.md"):
        files[p] = (HIER / p).read_bytes().replace(b"\r\n", b"\n")
    files["manifest.json"] = dump(dict(
        ticket="E311", pfad="02-capture/herkunft", beleg="befund.json",
        status="nur intern", bildbeispiele=len(seen), freigabe=False,
        dateien={p: dict(bytes=len(data), sha256=sha(data)) for p, data in sorted(files.items())},
    ))
    return files


def paket(out):
    index = json.loads((out / "manifest.json").read_bytes())
    for name, info in index["dateien"].items():
        b = pfad(out, name).read_bytes()
        muss(sha(b) == info["sha256"] and len(b) == info["bytes"], name)
    seen = sichtung(out)
    muss((out / "motive.csv").read_bytes() == tabelle(seen), "Sichtung")
    sources = json.loads((out / "textbelege.json").read_bytes())
    for doc in sources:
        if "original" in doc:
            p = pfad(out, doc["original"])
            muss(sha(p.read_bytes()) == doc["sha256"], p)
            muss(sha((out.parent / "fonts" / p.name).read_bytes()) == doc["fonts_sha256"], p)
    ledger = list(csv.DictReader(io.StringIO((out / "dateien.csv").read_text("utf8"))))
    N = 0
    for bank, (pin, digest) in BANK.items():
        data = (out.parent / "banken" / bank / "asset-manifest.json").read_bytes()
        muss(sha(data) == digest, bank)
        doc = json.loads(data)
        muss(doc["source_commit"] == pin, bank)
        part = {r["laufzeit"]: r for r in ledger if r["bank"] == bank}
        N += len(part)
        muss(len(part) == len(doc["files"]), bank)
        for key, original in doc["files"].items():
            entry = part[original["path"]]
            rev, path = original.get("source_commit", pin), original.get("source_path", key)
            muss(entry["quelle"] == path and entry["commit"] == rev and entry["gruppe"] == gruppe(path), key)
            muss(all(entry[k] == str(original[k]) for k in ("bytes", "git_blob", "sha256")), key)
            if path.startswith("assets/fonts/"):
                muss(sha((out.parent / original["path"]).read_bytes()) == entry["sha256"], key)
    muss(N == len(ledger), "Mehrfache oder fremde Einträge")
    print(f"Transport geprüft. {len(index['dateien'])} Dateien, {N} Bankeinträge, {len(seen)} Sichtbeispiele.")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--basis", type=Path, help="Arbeitsordner mit capture, wald, bots, home, v19 und logs")
    p.add_argument("--export", type=Path, help="Externer Ordner 02-capture/herkunft")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--erstellen", action="store_true", help="Beide Ordner aus dem Quellprojekt aktualisieren")
    g.add_argument("--pruefen", action="store_true", help="Vollabgleich ohne Schreiben")
    g.add_argument("--paket", action="store_true", help="Transportkontrolle ohne Git und ohne GLB-Banken")
    args = p.parse_args()
    if args.paket:
        paket((args.export or HIER).resolve())
        return
    if not args.basis:
        p.error("--basis ist für den Vollabgleich erforderlich")
    basis = args.basis.resolve()
    out = (args.export or basis / "Eisplanet-Intern/02-capture/herkunft").resolve()
    muss((out.name, out.parent.name) == ("herkunft", "02-capture"), out)
    muss((HIER.name, HIER.parent.name) == ("herkunft", "02-capture"), HIER)
    files = kern(basis, out)
    for name, data in files.items():
        dirs = (out, HIER) if name in {"befund.json", "motive.csv", "gruppen.csv", "manifest.json"} else (out,)
        for folder in dict.fromkeys(dirs):
            path = pfad(folder, name)
            if args.erstellen:
                path.parent.mkdir(parents=True, exist_ok=True)
                if not path.exists() or path.read_bytes() != data:
                    path.write_bytes(data)
            content = path.read_bytes()
            if folder == HIER and folder != out:
                content = content.replace(b"\r\n", b"\n")
            muss(content == data, path)
    paket(out)
    print("Index", sha(files["manifest.json"]))


if __name__ == "__main__":
    main()
