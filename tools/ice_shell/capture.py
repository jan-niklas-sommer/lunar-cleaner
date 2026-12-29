"""Reproduce the native ice comparison in fresh, disposable Solo sessions.

Run from the checkout with the staged forest assets and the matching native
forest_planet_global_play binary. No existing profile, checkpoint or network
role is inherited. A benchmark pair uses the very same executable and camera
route. Keep other GPU workloads and builds off the machine during timing.
"""

import argparse
import hashlib
import os
from pathlib import Path
import subprocess


def run(args, name, *, bench=None, thaw=None, frames=False):
    target = args.out / name
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("FOREST_")}
    env.update(FOREST_ASSET_ROOT=str(args.assets), FOREST_SANDBOX="1",
               FOREST_VISUAL_PROFILE=args.profile, FOREST_VISUAL_MOOD=args.mood,
               FOREST_ICE_REVIEW=str(target), RUST_LOG="info,wgpu=warn,naga=warn")
    if bench:
        env["FOREST_ICE_BENCH"] = bench
    if thaw:
        env["FOREST_ICE_THAW"] = thaw
    if frames:
        env["FOREST_ICE_FRAMES"] = "1"
    log = target.with_suffix(".log")
    print(f"{args.profile} {args.mood} {target}", flush=True)
    with log.open("xb") as stream:
        result = subprocess.run([args.exe], env=env, stdout=stream, stderr=subprocess.STDOUT)
    text = log.read_text(encoding="utf-8", errors="replace")
    if (result.returncode or "ICE_REVIEW_DONE" not in text or " ERROR " in text
            or "ICE_SHELL:" in text or "Duplicate render target for screenshot" in text):
        raise RuntimeError(f"Native review failed, check {log}")
    photos = [line.split()[1] for line in text.splitlines() if line.startswith("ICE_PHOTO ")]
    expected_photos = {"pilot": 22, "trio": 15, "dolly": 1}.get(args.route, 11)
    if len(set(photos)) != expected_photos or not all((target / f"{p}.png").is_file() for p in photos):
        raise RuntimeError(f"Incomplete photo route in {target}")
    if bench and not (target / "bench.csv").is_file():
        raise RuntimeError(f"Missing measurements in {target}")
    if args.route == "dolly":
        travel = sorted(target.glob("dolly-*.png"))
        if len(travel) != 151 or len({hashlib.sha256(p.read_bytes()).digest() for p in travel}) < 140:
            raise RuntimeError(f"Incomplete or static camera sequence in {target}")
    if thaw:
        edits = (["hollow-part", "hollow-clear"] if thaw == "trio" else
                 [f"{subject}-{phase}" for subject in ("bark", "rock", "facade")
                  for phase in ("spot", "part", "clear")])
        missing = [f"{key}-{i:03}.png" for key in edits for i in range(25)
                   if frames and not (target / f"{key}-{i:03}.png").is_file()]
        if text.count("ICE_REPORT ") != len(edits) or missing:
            raise RuntimeError(f"Incomplete melt series in {target}, missing {missing[:5]}")
        if thaw == "all" and ("ICE_WALL_ADJACENT accepted=1" not in text
                             or text.count("ICE_WALL far=") != 5
                             or len(list(target.glob("wall-*.png"))) != 5
                             or "ICE_REVISIT pine-revisit" not in text):
            raise RuntimeError(f"Missing wall or revisit proof in {target}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("route", choices=("gallery", "pilot", "trio", "dolly", "bench"))
    parser.add_argument("--assets", required=True, type=Path, help="Verified staged forest asset directory")
    parser.add_argument("--exe", required=True, type=Path, help="Native forest_planet_global_play binary")
    parser.add_argument("--out", required=True, type=Path, help="New directory for only this route")
    parser.add_argument("--profile", choices=("low", "balanced", "high"), default="high")
    parser.add_argument("--mood", choices=("clear-ice-day", "apricot-evening", "snow-front", "polar-night"),
                        default="clear-ice-day")
    args = parser.parse_args()
    args.assets = args.assets.resolve(strict=True)
    args.exe = args.exe.resolve(strict=True)
    args.out = args.out.resolve()
    if not args.exe.is_file() or not (args.assets / "forest_preview/ice_shell.wesl").is_file():
        parser.error("Use a native executable and its matching staged assets including ice_shell.wesl")
    args.out.mkdir(parents=True, exist_ok=False)
    if args.route == "bench":
        for mode in ("off", "on"):
            run(args, mode, bench=mode)
    elif args.route == "gallery":
        run(args, "gallery")
    else:
        run(args, args.route, thaw={"pilot": "all", "trio": "trio"}.get(args.route), frames=True)


if __name__ == "__main__":
    main()
