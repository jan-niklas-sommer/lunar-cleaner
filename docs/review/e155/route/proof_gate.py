"""E155: run the real local menu -> first earned tool -> gate drive at two viewport sizes.

Requires Python 3.10+ and Pillow. Never points at the user's usual game profile.
A viewable sequence is not a pass by itself; receipts, driving and framing must concur.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

from PIL import Image, ImageChops


REQUIRED = (
    "normal fresh round via native Solo action",
    "native route reached actual open ice",
    "normal first upgrade affordable",
    "first tool purchase confirmed from normal income",
    "REVIEW E155 gate approach reached via actual walking",
    "REVIEW E155 genuine first tool receipt=",
    "REVIEW E155 authoritative car purchase",
    "REVIEW E155 actual vehicle entry confirmed",
    "real_model=true fine_terrain=true camera_dwell=true",
    "REVIEW E155 gate drive confirmed",
    "gate_in_view=true native_chase=true",
    "complete=true",
    "affordable=true bought=true",
)
FORBIDDEN = (
    "panicked at", "AssetLoaderError", "Failed to load asset", "Path not found",
    "UI review timed out", "REVIEW E155 route failed",
)
SHOTS = ("01-menu.png", "02-tool-purchase.png", "03-car-entered.png", "capture.png")


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as src:
        for chunk in iter(lambda: src.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def isolated_environment(dest, pixels, dpi):
    profile = dest / "userdata"
    profile.mkdir()
    (profile / "E155-ISOLATED-REVIEW").write_text("E155 native isolated route\n", encoding="utf-8")
    (dest / "sequence").mkdir()
    specials = {"EISPLANET_START", "EISPLANET_DEMO", "EISPLANET_MACHINE_VIEW",
                "EISPLANET_VOLUME", "EISPLANET_WEAR", "EISPLANET_WEAR_PERF"}
    env = {k: v for k, v in os.environ.items()
           if not k.startswith("EISPLANET_REVIEW_") and k not in specials}
    w, h = pixels
    env.update(
        LOCALAPPDATA=str(profile), XDG_DATA_HOME=str(profile), RUST_LOG="info",
        EISPLANET_REVIEW_CASE="first-minute", EISPLANET_REVIEW_PNG=str(dest / "capture.png"),
        EISPLANET_REVIEW_FRAMES="6000", EISPLANET_REVIEW_SIZE=f"{round(w/dpi)}x{round(h/dpi)}",
        EISPLANET_REVIEW_E155_GATE="1", EISPLANET_REVIEW_SEQUENCE=str(dest / "sequence"),
    )
    return env


def validate(dest, pixels):
    log = (dest / "native.log").read_text(encoding="utf-8", errors="replace")
    missing = [s for s in REQUIRED if s not in log]
    problems = [s for s in FORBIDDEN if s in log]
    if missing or problems:
        raise ValueError(f"{dest}: missing={missing}, errors={problems}. See native.log")
    marks = [log.index(s) for s in REQUIRED]
    if marks != sorted(marks):
        raise ValueError(f"{dest}: evidence out of sequence")
    for name in SHOTS:
        with Image.open(dest / name) as img:
            if img.size != pixels:
                raise ValueError(f"{name}: {img.size}, expected {pixels}")
            rgb = img.convert("RGB")
            flat = Image.new("RGB", rgb.size, rgb.getpixel((0, 0)))
            if ImageChops.difference(rgb, flat).getbbox() is None:
                raise ValueError(f"{name}: blank")
    frames = sorted((dest / "sequence").glob("frame-*.png"))
    if len(frames) < 3 or len({digest(p) for p in (frames[0], frames[len(frames)//2], frames[-1])}) != 3:
        raise ValueError(f"{dest}: missing or repeated native driving frames")
    lines = [line for line in log.splitlines() if "REVIEW E155" in line or
             ("REVIEW:" in line and any(k in line for k in ("normal sequence", "first tool purchase", "case=")))]
    return dict(pixels=pixels, drive_frames=len(frames),
                first_last_drive=(frames[0].name, frames[-1].name), native=lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--cwd", type=Path, required=True, help="Checkout containing the actual runtime assets")
    parser.add_argument("--out", type=Path, required=True, help="New directory for all raw captures and logs")
    parser.add_argument("--dpi", type=float, default=1.5, help="Effective Windows DPI scale")
    parser.add_argument("--one-size", choices=("720", "ultrawide"))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--verify-existing", action="store_true", help="Read-only verification; no recreation")
    a = parser.parse_args()
    exe, cwd, out = a.exe.resolve(strict=True), a.cwd.resolve(strict=True), a.out.resolve()
    if not (cwd / "assets" / "balancing.toml").is_file() or a.dpi <= 0:
        parser.error("Expected actual checkout assets and positive DPI")
    sizes = [(1280, 720), (2520, 1080)]
    if a.one_size:
        sizes = [sizes[0 if a.one_size == "720" else 1]]
    sha = digest(exe)
    if a.verify_existing:
        existing = json.loads((out / "summary.json").read_text(encoding="utf-8"))
        for size in sizes:
            dest = out / f"{size[0]}x{size[1]}"
            receipt = next(v for v in existing if v["pixels"] == list(size))
            current = validate(dest, size)
            if (receipt["exe_sha256"] != sha or receipt["drive_frames"] != current["drive_frames"]
                    or list(current["first_last_drive"]) != receipt["first_last_drive"]):
                raise ValueError(f"{dest}: capture provenance does not match")
            print(f"{dest.name}: verified {current['drive_frames']} native frames")
        return
    if out.exists():
        parser.error(f"New proof directory required: {out}")
    if a.dry_run:
        print(f"Dry run, no writes/launch: {exe} SHA256={sha}, {cwd}, {out}, {sizes}")
        return
    rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=cwd, text=True).strip()
    out.mkdir(parents=True)
    result = []
    for pixels in sizes:
        dest = out / f"{pixels[0]}x{pixels[1]}"
        dest.mkdir()
        env = isolated_environment(dest, pixels, a.dpi)
        start = time.monotonic()
        with (dest / "native.log").open("wb") as sink:
            proc = subprocess.run([str(exe)], cwd=cwd, env=env, stdout=sink,
                                  stderr=subprocess.STDOUT, timeout=170)
        if proc.returncode:
            raise RuntimeError(f"{dest}: game returned {proc.returncode}; see native.log")
        row = validate(dest, pixels)
        row.update(exe_sha256=sha, checkout_revision=rev, wall_s=round(time.monotonic()-start, 3))
        result.append(row)
        (out / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        print(f"{dest.name}: native route passed; inspect milestones and driving frames", flush=True)


if __name__ == "__main__":
    main()