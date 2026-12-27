"""Compact *native* E178 evidence; no synthesized in-between frames or retiming."""
from pathlib import Path
import argparse
import shutil
from PIL import Image, ImageDraw


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("native", type=Path)
    p.add_argument("destination", type=Path)
    p.add_argument("--before", type=Path, help="optional earlier native review for the R1/R2 same-view comparison")
    a = p.parse_args()
    route = sorted(a.native.glob("route-*.png"))
    steps = [int(x.stem.split("-")[1]) for x in route]
    expected = sorted(set(range(0, 390, 5)) | {74, 131, 179, 209, 389})
    if steps != expected:
        raise SystemExit(f"native sequence incomplete: {steps}")
    stills = {
        "baseline.png": "baseline.png",
        "route-070.png": "walk.png",
        "route-115.png": "sprint.png",
        "route-150.png": "air.png",
        "route-190.png": "land.png",
        "route-320.png": "drive.png",
        "melt-before.png": "melt-before.png",
        "melt-after.png": "melt-after.png",
        "tread-detail.png": "tread-detail.png",
    }
    for path in route + [a.native / q for q in stills]:
        with Image.open(path) as im:
            if im.size != (1200, 760):
                raise SystemExit(f"unexpected image dimensions: {path} {im.size}")
            im.verify()
    a.destination.mkdir(parents=True, exist_ok=False)
    for source, target in stills.items():
        output = a.destination / Path(target).with_suffix(".webp")
        with Image.open(a.native/source) as im:
            pixels = im.convert("RGB")
            pixels.save(output, lossless=True, method=5)
            with Image.open(output) as decoded:
                if decoded.convert("RGB").tobytes() != pixels.tobytes():
                    raise SystemExit(f"lossless proof failed: {output}")
    shutil.copyfile(a.native / "route-report.txt", a.destination / "route-report.txt")
    frames = []
    for path in route:
        with Image.open(path) as im:
            frames.append(im.convert("RGB").resize((850, 538), Image.Resampling.LANCZOS))
    # Time each native image against the exact sampled 30-Hz virtual route.
    durations = [round(y * 1000 / 30) - round(x * 1000 / 30) for x, y in zip(steps, steps[1:] + [390])]
    frames[0].save(a.destination / "route.webp", save_all=True, append_images=frames[1:], duration=durations, loop=0, quality=80, method=5)
    overview = [
        ("walk.png", "WALK - planted boots"),
        ("sprint.png", "SPRINT - wider strides"),
        ("air.png", "FLIGHT - open crevasse, no prints"),
        ("land.png", "LANDED - prints resume"),
        ("drive.png", "TURN - four contact traces"),
        ("tread-detail.png", "PROFILE - shoulder and chevrons"),
        ("melt-before.png", "BEFORE - same camera"),
        ("melt-after.png", "AFTER - only changed support erased"),
    ]
    canvas = Image.new("RGB", (1536, 550), (19, 34, 44))
    draw = ImageDraw.Draw(canvas)
    for i, (name, label) in enumerate(overview):
        x = (i % 4) * 384
        y = (i // 4) * 275
        with Image.open(a.destination / Path(name).with_suffix(".webp")) as im:
            canvas.paste(im.convert("RGB").resize((368, 233), Image.Resampling.LANCZOS), (x + 8, y + 8))
        draw.text((x + 8, y + 249), label, fill=(217, 240, 249))
    canvas.save(a.destination / "review-sheet.webp", quality=90)
    if a.before:
        comp=Image.new("RGB",(1200,790),(19,34,44)); d=ImageDraw.Draw(comp)
        for row,name in enumerate(("route-070.png","tread-detail.png")):
            for col,folder in enumerate((a.before,a.native)):
                with Image.open(folder/name) as im:
                    comp.paste(im.convert("RGB").resize((600,380),Image.Resampling.LANCZOS),(col*600,row*395+15))
                d.text((col*600+8,row*395+1),f"{'R1 rejected look' if col==0 else 'R2 refined'} / {name}",fill=(217,240,249))
        comp.save(a.destination/"look-comparison.webp",quality=90)
    print(f"{len(route)} native movement frames, {sum(durations)} ms, {len(stills)} full-size stills")

if __name__ == "__main__":
    main()
