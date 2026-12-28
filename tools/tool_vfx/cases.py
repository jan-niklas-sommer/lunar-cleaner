"""Verify E263 occlusion and assemble the extra native proof views (Pillow)."""
import argparse
from pathlib import Path
import re

from PIL import Image, ImageChops, ImageDraw

from gallery import BOLD, GAP, H, INK, PLAY, POSE, TEXT, TICKS, TOOLS, W, filename, tile


def trace(folder):
    log = Path(str(folder) + ".log").read_text(encoding="utf-8-sig")
    err = Path(str(folder) + ".err").read_text(encoding="utf-8-sig")
    if "VFX_DONE" not in log or re.search(r"\bERROR\b|panicked at", err):
        raise ValueError(f"{folder} failed or incomplete")
    return log, err


def motion(path, cells, columns, ticks=TICKS, durations=None):
    rows = (len(cells)+columns-1)//columns
    pictures = []
    for t in ticks:
        page = Image.new("RGB", (columns*(W+GAP)+GAP, rows*(H+46)+GAP), INK)
        draw = ImageDraw.Draw(page)
        for k, (title, folder, i) in enumerate(cells):
            x, y = GAP+(k%columns)*(W+GAP), GAP+(k//columns)*(H+46)
            before = path.stem == "wechsel" and t >= 44
            if before:
                i -= 1
            color = PLAY if path.stem != "wechsel" or before else POSE
            draw.text((x, y+5), title, color, BOLD)
            tile(page, folder, i, t, x, y+34)
        pictures.append(page)
    if durations is None:
        times = [round(t*1000/30) for t in (*ticks, ticks[0]+48)]
        durations = [b-a for a, b in zip(times, times[1:])]
    pictures[0].save(path, save_all=True, append_images=pictures[1:], loop=0,
                     duration=durations, quality=89, method=4)


def check_depth(on, off, out):
    for run in (on, off):
        log, err = trace(run)
        if "FOREST_MELT_CUE" in err or "VFX_DONE area=0.000000000000" not in log:
            raise ValueError("A pose generated a sound or thaw")
    if (on / "frost.bin").read_bytes() != (off / "frost.bin").read_bytes():
        raise ValueError("Depth sample mutated frost")
    page = Image.new("RGB", (1330, 1060), INK)
    draw = ImageDraw.Draw(page)
    for x, label in ((16, "Originalmündung"), (580, "Vor dem Pfosten"),
                     (830, "Hinter dem Pfosten"), (1080, "In Blickrichtung")):
        draw.text((x, 14), label, PLAY, BOLD)
    with (out / "tiefe.tsv").open("w", encoding="utf-8", newline="") as stream:
        print("tool", "tick", "rgb_different_in_center_200px", "max_channel_delta", sep="\t", file=stream)
        for i in range(10, 14):
            y = 52 + (i-10)*250
            draw.text((16, y), TOOLS[i][1]+"   /   Modellpose", POSE, BOLD)
            for t, x in ((9, 16), (19, 580), (24, 830), (28, 830), (32, 1080)):
                with Image.open(on / filename(i, t)) as a, Image.open(off / filename(i, t)) as b:
                    if a.size != b.size or a.size != (1440, 900):
                        raise ValueError("Use native 1440 × 900 proofs")
                    if t == 9:
                        page.paste(a.crop((425, 410, 1250, 710)).resize((550, 200), Image.Resampling.LANCZOS),
                                   (x, y+29))
                        continue
                    box = (620, 350, 820, 550)
                    region = a.crop(box).convert("RGB")
                    diff = ImageChops.difference(region, b.crop(box).convert("RGB"))
                    delta = max(v for _, v in diff.getextrema())
                    count = sum(rgb != (0, 0, 0) for rgb in diff.get_flattened_data())
                    print(TOOLS[i][0], t, count, delta, sep="\t", file=stream)
                    if (t in (24, 28)) != (count == 0):
                        raise ValueError(f"Unexpected depth result at {i=} {t=}")
                    if t != 28:
                        page.paste(region, (x, y+29))
    page.save(out / "tiefe.webp", lossless=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("wall", "shore", "shade", "slope", "switch", "depth", "off", "out"):
        parser.add_argument("--"+name, type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    check_depth(args.depth, args.off, args.out)
    wall, err = trace(args.wall)
    if "FOREST_MELT_CUE" in err or "VFX_DONE area=0.000000000000" not in wall:
        raise ValueError("Wall registered a hit")
    ids = (0, 2, 6, 8, 9)
    for i in ids[2:]:
        if not re.search(f"VFX_VIEW {TOOLS[i][0]} 19 aim=Blocked active=[1-9]", wall):
            raise ValueError("Expected a deflected jet at the blocked wall")
    for run in (args.shade, args.shore, args.slope, args.switch):
        trace(run)
    motion(args.out / "schatten.webp", [(TOOLS[i][1], args.shade, i) for i in range(4)], 2)
    motion(args.out / "umgebung.webp", [
        (f"{scene}   /   {TOOLS[i][1]}", folder, i) for i in ids
        for scene, folder in (("Hang", args.slope), ("Ufer", args.shore), ("Hütte", args.wall))
    ], 3)
    motion(args.out / "wechsel.webp", [
        (f"{i:02} → {i+1:02}   /   {TOOLS[i][1]}", args.switch, i) for i in range(1, 10)
    ], 3, (44, 46, 47, 0, 1, 2, 3, 4, 7), [240, 120, 120, 120, 120, 120, 120, 120, 360])


if __name__ == "__main__":
    main()
