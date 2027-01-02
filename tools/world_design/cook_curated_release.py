"""Run offline only, on acceptance/release machine for its native OS/arch.

Default output is a staging directory OUTSIDE the game and build checkout.
Cook --coverage start (bounded spawn) or --coverage all (stream one cell at a
time; allow plenty of offline disk/time). No compiler or GPU from game startup.
"""
import argparse
from pathlib import Path
import subprocess
import sys
import tomllib

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--coverage", choices=["start", "all"], default="start")
    parser.add_argument("--cooker", type=Path, required=True, help="already-built native forest_worldpack_release executable")
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    pins=[]
    for size in ["small","medium","large"]:
        subprocess.run([str(args.cooker.resolve()), str((args.repo/"assets").resolve()), size,
                        str(args.out.resolve()), args.coverage],check=True)
        matches=list(args.out.glob(f"*-{size}.pin.toml"))
        if len(matches)!=1: raise RuntimeError(f"ambiguous {size} pin in staging")
        pin=tomllib.loads(matches[0].read_text("utf-8"))
        if pin["size"]!=size: raise RuntimeError("foreign size")
        pins.append(pin)
    lines=["version = 1", ""]
    for pin in pins:
        lines.append("[[pins]]")
        for field in ("size","os","arch","digest"):
            value=pin[field]
            if not all(c.isascii() and (c.isalnum() or c in "_-") for c in value): raise ValueError(field)
            lines.append(f'{field} = "{value}"')
        lines.append("")
    with (args.out/"worldpack-release.toml").open("x", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))
    print("Review and publish staged *.region and *.plan as assets/world_design/packs/.")
    print("Review worldpack-release.toml separately, merge desired platform pins into assets/world_design/worldpack-release.toml and rebuild the candidate.")
if __name__=="__main__":
    main()
