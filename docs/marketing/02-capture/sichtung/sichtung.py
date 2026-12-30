"""Lokale Filmsichtung. Liest vorhandene Projekte und schreibt genau eine HTML-Datei."""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import math
import os
from pathlib import Path
import re
from urllib.parse import quote

HERE = Path(__file__).resolve().parent
FPS = 30
# Entspricht den Titelgrenzen in ../post/titel.py, in nativen Bildkoordinaten.
PORTRAIT = (66, 269, 902, 1248)
LANDSCAPE = (96, 54, 1824, 1026)
LANGS = ("de", "en", "clean")
CLOCK = r"(\d{2,}):(\d{2}):(\d{2})[,.](\d{3})"


def require(ok, message):
    if not ok:
        raise ValueError(str(message))


def document(file):
    return json.loads(file.read_text("utf-8-sig"), parse_constant=lambda c: None)


def digest(file):
    with file.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read_srt(data):
    def frame(parts):
        h, m, s, ms = map(int, parts)
        require(m < 60 and s < 60, "Ungültiger SRT-Zeitstempel")
        return (h * 3600 + m * 60 + s) * FPS + round(ms * FPS / 1000)
    result = []
    for part in re.split(r"\n[ \t]*\n+", data.replace("\r\n", "\n").strip()):
        if not part.strip():
            continue
        lines = part.splitlines()
        require(len(lines) >= 3 and lines[0].strip().isdigit(), "SRT-Aufbau")
        m = re.fullmatch(CLOCK + r"\s*-->\s*" + CLOCK, lines[1].strip())
        require(m is not None, "SRT-Zeitstempel")
        start, end = frame(m.groups()[:4]), frame(m.groups()[4:])
        require(start < end, "SRT-Zeiten")
        result.append([start, end, "\n".join(lines[2:]).strip()])
    return result


def group_id(name, shape):
    # Verschiedene Seitenverhältnisse bleiben eigene Einstellungen desselben Motivs.
    parts = re.split(r"[-_]", name)
    letter = ""
    if parts and parts[-1] in ("a", "b"):
        letter = parts.pop().upper()
    if parts and parts[-1] in (("hoch", "vertical", "portrait", "9x16") if shape == "9:16"
                               else ("quer", "horizontal", "landscape", "16x9")):
        parts.pop()
    if not letter and parts and parts[-1] in ("a", "b"):
        letter = parts.pop().upper()
    return "-".join(parts) or name, letter


def quality(folder, name, frames, editions):
    f = folder / "pruefung" / (name + "-gleichlauf.json")
    if not f.is_file():
        return {"state": "missing"}
    try:
        summary = document(f)
        findings = summary["findings"]
        versions = summary["versions"]
        require(type(findings) is list and type(versions) is dict, f.name)
        present = sorted(versions)
        match = summary["frames"] == frames and present == sorted(editions)
        sync = summary["byte_identical_sound"] is True
        rates, notes = {}, set()
        for code in editions:
            if code not in versions:
                continue
            row = versions[code]
            require(type(row["review"]) is list, f.name)
            notes.update(str(r)[:85] for r in row["review"])
            rates[code] = [v if isinstance(v, (int, float)) and math.isfinite(v) else None
                           for v in (row.get("lufs"), row.get("tp"))]
        state = ("mismatch" if not match else "flags" if findings or not sync else
                 "review" if notes else "checked")
        return dict(state=state, audio=sync, count=len(findings), notes=sorted(notes), rates=rates)
    except (OSError, KeyError, TypeError, ValueError):
        return {"state": "invalid"}


def projects(root):
    # Aus Rohbildern und Rendercaches entsteht kein Abspieleintrag.
    for folder, dirs, _ in os.walk(root, followlinks=False):
        here = Path(folder)
        dirs[:] = sorted(d for d in dirs if d not in {"raw", ".git", "banken", "node_modules"}
                         and not (here / d).is_symlink())
        if here.name == "projekte":
            for child in dirs:
                f = here / child / "export.json"
                if f.is_file():
                    yield f
            dirs[:] = []


def card_title(cut):
    # Die letzte kurze Kapitelzeile liefert auch für neue Filmnamen die passende Übersetzung.
    for event in reversed(cut.get("text", [])):
        titles = [" ".join(s.replace("|", " ").split()) for s in event[3:5]]
        if len(titles) == 2 and all(0 < len(s) <= 48 for s in titles):
            return titles
    return []


def item(root, page, export):
    directory = export.parent
    package = directory.parents[1]
    require(package.resolve().is_relative_to(root), "Projekt außerhalb der Medienablage")
    meta = document(export)
    cut = document(directory / "schnitt.json")
    name = cut["name"]
    require(name == directory.name and re.fullmatch(r"[a-z0-9][a-z0-9_-]*", name), directory.name)
    rel = package.relative_to(root)
    require(rel.parts, name)
    study = ("homebase-study" in rel.parts or name.startswith("wohnstudie-")
             or cut.get("internal_only") == "complete_internal")
    internal = bool(cut.get("internal_only")) or "internal" in rel.parts
    section = "study" if study else "other" if internal else "films"
    w, h = cut["size"]
    require((w, h) in ((1080, 1920), (1920, 1080)), "Unerwartete Filmgröße")
    shape = "9:16" if h > w else "16:9"
    safe = PORTRAIT if h > w else LANDSCAPE
    stem, letter = group_id(name, shape)
    frames, cuts = 0, []
    for i, scene in enumerate(cut["cuts"]):
        take, first, length, *_ = scene
        require(type(length) is int and length > 0 and type(first) is int and first >= 0, name)
        require(re.fullmatch(r"[a-z0-9][a-z0-9_-]*", take), name)
        pair = cut.get("splits", {}).get(str(i)) or cut.get("comparisons", {}).get(str(i))
        if pair:
            require(re.fullmatch(r"[a-z0-9][a-z0-9_-]*", pair[0]), name)
        cuts.append([frames, frames + length, take, pair[0] if pair else ""])
        frames += length
    require(frames > 0 and frames == cut.get("frames", frames), "Schnittlänge")
    lineage = directory / "lineage.json"
    if lineage.is_file():
        record = document(lineage)
        require(record["frames"] == frames and record["timeline_fps"] == FPS, "Zeitbasis")
    warning, editions = [], {}
    for j, lang in enumerate(LANGS):
        file = package / "intern" / f"{name}-{lang}.mp4"
        row = meta["videos"].get(file.name)
        if not row:
            continue
        if not file.is_file() or file.is_symlink() or not file.resolve().is_relative_to(root):
            warning.append(["missing", lang])
            continue
        if file.stat().st_size != row["bytes"] or row["bytes"] <= 0 or digest(file) != row["sha256"]:
            warning.append(["hash", lang])
            continue
        url = quote(file.relative_to(page.parent).as_posix(), safe="/-_.")
        edition = {"path": url, "sha": row["sha256"], "bytes": row["bytes"]}
        if lang != "clean":
            cues = [[event[0], event[1], event[3 + j].replace("|", "\n").strip()]
                    for event in cut.get("text", []) if event[3 + j].strip()]
            require(all(0 <= start < end <= frames for start, end, text in cues), "Titelzeiten")
            sub = file.with_suffix(".srt")
            edition.update(cues=cues, srt=False)
            try:
                require(sub.resolve().is_relative_to(root) and not sub.is_symlink(), sub.name)
                subtitles = read_srt(sub.read_text("utf-8-sig"))
                if subtitles != cues:
                    warning.append(["captions", lang])
                else:
                    edition.update(cues=subtitles, srt=True)
            except (OSError, ValueError):
                if cues:
                    warning.append(["srt", lang])
        editions[lang] = edition
    require(editions, f"{name} ohne verifizierte MP4-Datei")
    qa = quality(package, name, frames, editions)
    if qa["state"] != "missing":
        qa["path"] = (rel / "pruefung" / (name + "-gleichlauf.json")).as_posix()
    return dict(name=name, package=rel.parts[0], group=rel.as_posix() + "/" + stem, stem=stem,
                section=section, shape=shape, letter=letter, width=w, height=h, safe=safe,
                frames=frames, fps=FPS, cuts=cuts, qa=qa, versions=editions, warnings=warning,
                compressed=bool(cut.get("time_compression")), card=card_title(cut))


def inventory(root, page):
    root, page = root.resolve(), page.resolve()
    require(root.is_dir(), root)
    require(page.suffix.lower() == ".html" and page.parent in (root, root.parent), page.name)
    movies = []
    occupied = set()
    for export in projects(root):
        try:
            film = item(root, page, export)
        except (OSError, KeyError, TypeError, ValueError, IndexError) as e:
            raise ValueError(f"{export.relative_to(root)} – {e}") from e
        slot = (film["section"], film["group"], film["shape"], film["letter"])
        require(slot not in occupied, f"Doppelte Schnittkennung {slot}")
        occupied.add(slot)
        movies.append(film)
    require(movies, "Noch keine Filmexporte in der Medienablage")
    # Für A/B und beide Formate bleibt die gemeinsame Kartenüberschrift stabil.
    headers = {}
    for entry in movies:
        entry["card"] = headers.setdefault(entry["group"], entry["card"])
    movies.sort(key=lambda t: (t["section"] != "films", t["package"], t["group"],
                               t["shape"] != "9:16", t["letter"]))
    return movies


def render(movies):
    def local(name):
        return (HERE / name).read_text("utf8").strip()
    def policy(text):
        return "sha256-" + base64.b64encode(hashlib.sha256(text.encode()).digest()).decode()
    data = json.dumps(movies, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
    data = data.replace("<", r"\u003c").replace(">", r"\u003e").replace("&", r"\u0026")
    page = local("rahmen.html")
    css, js = local("sichtung.css"), local("sichtung.js")
    for marker, value in (("CSS_HASH", policy(css)), ("JS_HASH", policy(js)),
                          ("CSS", css), ("JS", js), ("FILMS", data)):
        token = "@@" + marker + "@@"
        require(page.count(token) == 1, token)
        page = page.replace(token, value)
    return (page + "\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True, help="Medienordner Eisplanet-Intern")
    parser.add_argument("--ausgabe", type=Path, required=True, help="HTML im Medienordner oder direkt darüber")
    parser.add_argument("--pruefen", action="store_true", help="Bestehende Datei ohne Schreiben vergleichen")
    args = parser.parse_args()
    movies = inventory(args.root, args.ausgabe)
    page = render(movies)
    if args.pruefen:
        require(args.ausgabe.read_bytes() == page, "Sichtungsseite weicht ab")
    else:
        args.ausgabe.write_bytes(page)
    for film in movies:
        print(film["name"], film["shape"], film["section"], film["qa"]["state"],
              ",".join(film["versions"]), *film["warnings"])
    print(len(movies), "Schnitte,", sum(len(f["versions"]) for f in movies),
          "MP4,", len(page), "Bytes, SHA-256", hashlib.sha256(page).hexdigest())


if __name__ == "__main__":
    main()
