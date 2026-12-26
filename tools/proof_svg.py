"""Capture the native menu; never interacts with another program or a real save.
python tools/proof_svg.py --exe /path/to/eisplanet[.exe] --out /new/path [--baseline]
"""
import argparse
import json
import os
import re
from pathlib import Path
import struct
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("--settled", action="store_true", help="longer menu capture, 1080p large tiers and normal in-game shop")
    parser.add_argument("--dpi", type=float, default=1.0, help="physical / logical desktop scaling, e.g. 1.5")
    parser.add_argument("--cwd", type=Path, default=ROOT, help="checkout supplying the native assets")
    parser.add_argument("--profiles", type=Path, help="optional parent for disposable player profiles")
    args = parser.parse_args()
    exe, out = args.exe.resolve(strict=True), args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    prefix = "before" if args.baseline else "after"
    cases = [(1280, 720, None), (2520, 1080, None)]
    if not args.baseline:
        cases += [(1280, 720, tier) for tier in (16, 24, 48, 96)]
    if args.settled:
        prefix += "-settled"
        cases = [(1280,720,None)] if args.baseline else [(1280,720,None),(1920,1080,48),(1920,1080,96),(1920,1080,"shop")]
    results = []
    if args.profiles:
        args.profiles.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="eisplanet-svg-profile-", dir=args.profiles) as profile:
        for w, h, tier in cases:
            name = f"{prefix}-{w}x{h}-{tier or 'player'}"
            image = out / (name + ".png")
            if image.exists():
                raise SystemExit(f"Refusing to overwrite an existing capture: {image}")
            env = {k:v for k,v in os.environ.items() if not k.startswith("EISPLANET_REVIEW_")}
            # No real player save, preference, tunnel, input injection, or PID targeting.
            env.update(LOCALAPPDATA=profile, XDG_DATA_HOME=profile, RUST_LOG="info",
                       EISPLANET_REVIEW_PNG=str(image), EISPLANET_REVIEW_CASE=("focus-tab" if not tier and w > 1280 else "menu-e145"),
                       EISPLANET_REVIEW_FRAMES="130", EISPLANET_REVIEW_SIZE=f"{int(w/args.dpi+0.5)}x{int(h/args.dpi+0.5)}")
            if isinstance(tier, int):
                env["EISPLANET_REVIEW_ICON_PX"] = str(tier)
            if tier == "shop":
                env["EISPLANET_REVIEW_CASE"] = "shop"
            if args.settled:
                env["EISPLANET_REVIEW_FRAMES"] = "520"
            # Screenshot is requested in Bevy, using native layout and asset loading.
            # Hidden Windows console; render target remains an actual game window.
            begin=time.monotonic()
            proc=subprocess.run([str(exe)]+(["--solo"] if tier == "shop" else []),cwd=args.cwd,env=env,capture_output=True,timeout=140)
            wall=time.monotonic()-begin
            lines=(proc.stdout+b"\n"+proc.stderr).decode("utf-8","replace").splitlines()
            relevant=[line for line in lines if "E145_ICON_READY" in line or "REVIEW: case=" in line]
            errors=[line for line in lines if "panicked at" in line or "AssetLoaderError" in line or "Path not found" in line]
            if proc.returncode or not image.exists() or errors:
                raise RuntimeError(f"{name}: exit {proc.returncode}, png={image.exists()}, errors={errors}. {lines[-12:]}")
            dimensions=struct.unpack(">II",image.read_bytes()[16:24])
            if abs(dimensions[0]-w)>1 or dimensions[1]!=h or (isinstance(tier, int) and not any("E145_ICON_READY" in line for line in relevant)):
                raise RuntimeError(f"{name}: invalid dimensions/readiness {dimensions}, {relevant}")
            if isinstance(tier, int):
                # Refuse a 24-logical/36-physical frame mislabeled as a 24px test.
                ready=next(line for line in relevant if "E145_ICON_READY" in line)
                for key in ("rime", "pilot-torch", "kiln-bot"):
                    pat=rf'\("{key}", Vec2\(([\d.]+), ([\d.]+)\), (\d+), UVec2\((\d+), (\d+)\)\)'
                    dims=re.search(pat,ready)
                    if not dims or any(abs(float(v)-tier)>0.01 for v in dims.groups()):
                        raise RuntimeError(f"{name}: {key} has wrong display or raster dimensions: {ready}")
            results.append(dict(id=name,size=dimensions,launch_to_auto_exit_s=round(wall,4),log=relevant))
            print(name,wall,relevant,flush=True)
    (out/f"{prefix}-measurements.json").write_text(json.dumps(results,indent=2),encoding="utf-8")

if __name__=="__main__":
    main()
