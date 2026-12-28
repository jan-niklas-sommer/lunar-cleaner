"""Compare four E263 native proof runs and assemble uncropped motion sheets.

python -B tools/tool_vfx/gallery.py --day ../v263full --dusk ../v263night \
    --low ../v263low --off ../v263base --out ../gallery
"""
import argparse
import hashlib
from pathlib import Path
import re

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
SOURCE = (ROOT / "src/forest_planet/preview_economy.rs").read_text(encoding="utf-8")
TOOLS = re.findall(r'\("([a-z_]+)",\s*"([^"]+)"\)', SOURCE.split("const CATALOG:", 1)[1].split("];", 1)[0])
TICKS = (4, 7, 9, 12, 15, 19, 22, 24, 28, 32, 36, 41, 46)
# review.rs advances one slot every 48 ticks, including the wrap to tick 4.
MS = [round((t-TICKS[0])*1000/30) for t in (*TICKS, TICKS[0]+48)]
DURATIONS = [b-a for a, b in zip(MS, MS[1:])]
PROFILES = {"day": "Tag", "dusk": "Dämmerung", "low": "Low mit reduzierter Bewegung"}
FIELDS = ("area", "revision", "balance")
STYLE = (0, 2, 8, 9, 13)
INK, TEXT, PLAY, POSE = "#122434", "#f3f5f8", "#84e5cc", "#ffcb89"
BOLD = ImageFont.truetype(ROOT / "assets/fonts/FiraSans-Bold.ttf", 17)
SMALL = ImageFont.truetype(ROOT / "assets/fonts/FiraSans-Regular.ttf", 15)
W, H, GAP, BAR = 384, 240, 12, 34


def filename(index, tick):
    return f"{index:02}-{TOOLS[index][0]}-{tick:02}.png"


def read_run(folder):
    expected = {filename(i, t) for i in range(len(TOOLS)) for t in TICKS}
    actual = {p.name for p in folder.glob("*.png")}
    if expected != actual:
        raise ValueError(f"{folder}: missing {expected-actual}, extra {actual-expected}")
    views = {}
    log = folder.with_name(folder.name+".log")
    for line in log.read_text(encoding="utf-8-sig").splitlines():
        if line.startswith("VFX_VIEW "):
            _, tool, tick, _ = line.split(maxsplit=3)
            key = (tool, int(tick))
        elif line.startswith("VFX_DONE "):
            key = ("VFX_DONE", 0)
        else:
            continue
        fields = dict(re.findall(r"(area|revision|balance)=(-?\d+(?:\.\d+)?)\b", line))
        if fields.keys() != set(FIELDS) or key in views:
            raise ValueError(f"{log}: missing fields or duplicate record: {line}")
        views[key] = fields
    keys = {(tool, t) for tool, _ in TOOLS for t in TICKS} | {("VFX_DONE", 0)}
    if keys != views.keys():
        raise ValueError(f"{log}: unexpected/missing records {keys ^ views.keys()}")
    frost = (folder / "frost.bin").read_bytes()
    if not frost:
        raise ValueError(f"{folder}: empty frost.bin")
    return views, hashlib.sha256(frost).hexdigest()


def validate(folders):
    baseline, frost = read_run(folders["day"])
    errors = []
    for profile in ("dusk", "low", "off"):
        records, digest = read_run(folders[profile])
        if digest != frost:
            errors.append(f"{profile} frost.bin {digest} != day {frost}")
        for (tool, tick), expected in baseline.items():
            for field in FIELDS:
                value = records[tool, tick][field]
                if value != expected[field]:
                    errors.append(f"{profile} {tool} tick={tick} {field}={value} != day {expected[field]}")
    if errors:
        raise ValueError("\n".join(errors))
    print("All runs agree:", baseline["VFX_DONE", 0], "frost.bin SHA256", frost, flush=True)
    return baseline, frost


def tile(canvas, folder, index, tick, x, y):
    with Image.open(folder / filename(index, tick)) as shot:
        if shot.width*H != shot.height*W:
            raise ValueError(f"Unexpected aspect ratio: {shot.filename}")
        canvas.paste(shot.convert("RGB").resize((W, H), Image.Resampling.LANCZOS), (x, y))


def label(draw, i, x, y, width):
    color = PLAY if i < 10 else POSE
    draw.text((x, y), f"{i+1:02}", color, BOLD)
    draw.text((x+33, y), TOOLS[i][1], TEXT, BOLD)
    draw.text((x+width, y), "SPIEL" if i < 10 else "POSE", color, SMALL, anchor="ra")


def grid(folder, title, tick):
    canvas = Image.new("RGB", (3*(W+GAP)+GAP, 5*(H+BAR+GAP)+GAP), INK)
    draw = ImageDraw.Draw(canvas)
    for i in range(14):
        x, y = GAP+(i%3)*(W+GAP), GAP+(i//3)*(H+BAR+GAP)
        label(draw, i, x, y+5, W)
        tile(canvas, folder, i, tick, x, y+BAR)
    x += W+GAP
    for j, (line, color) in enumerate((
        (f"Waldplanet   /   {title}", TEXT),
        (f"Tick {tick:02}    ·    30 Hz    ·    13 Aufnahmen", TEXT),
        ("01 – 10    Spiel mit Werkzeugsteuerung", PLAY),
        ("11 – 14    Modellpose ohne Spielaktion", POSE),
    )):
        draw.text((x+16, y+55+j*40), line, color, BOLD if not j else SMALL)
    return canvas


def comparison(folders, tick):
    canvas = Image.new("RGB", (2*W+3*GAP, BAR+5*(H+BAR+GAP)+GAP), INK)
    draw = ImageDraw.Draw(canvas)
    draw.text((GAP, GAP), "Ohne Werkzeug-VFX", TEXT, BOLD)
    draw.text((W+2*GAP, GAP), "Tag mit Werkzeug-VFX", PLAY, BOLD)
    draw.text((canvas.width-GAP, GAP), f"Tick {tick:02}", TEXT, SMALL, anchor="ra")
    for j, i in enumerate(STYLE):
        y = GAP+BAR+j*(H+BAR+GAP)
        label(draw, i, GAP, y+5, canvas.width-2*GAP)
        for k, profile in enumerate(("off", "day")):
            tile(canvas, folders[profile], i, tick, GAP+k*(W+GAP), y+BAR)
    return canvas


def save(path, frames):
    frames[0].save(path, save_all=True, append_images=frames[1:], loop=0,
                   duration=DURATIONS, quality=90, method=4)
    with Image.open(path) as result:
        if result.n_frames != len(TICKS):
            raise ValueError(f"{path}: missing animation frames")
    print(path, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in (*PROFILES, "off", "out"):
        parser.add_argument("--"+name, type=Path, required=True)
    folders = vars(parser.parse_args())
    out = folders.pop("out")
    records, digest = validate(folders)
    out.mkdir(parents=True, exist_ok=True)
    for profile, title in PROFILES.items():
        save(out / f"{profile}.webp", [grid(folders[profile], title, t) for t in TICKS])
    save(out / "comparison.webp", [comparison(folders, t) for t in TICKS])
    with (out / "gameplay.tsv").open("w", encoding="utf-8", newline="") as stream:
        print("tool", "tick", *FIELDS, "final_frost_sha256", sep="\t", file=stream)
        for (tool, tick), values in records.items():
            print(tool, tick, *(values[f] for f in FIELDS), digest if tool == "VFX_DONE" else "-", sep="\t", file=stream)


if __name__ == "__main__":
    main()
