"""Deterministic authoring-time resvg export. The game loads PNGs, not Python.
Usage: python tools/svg_export.py --family foundation [--check]
Dependency: python -m pip install resvg-py==0.6.0 in a tooling venv.
"""
from argparse import ArgumentParser
from importlib.metadata import version
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1] / "assets" / "ui" / "svg"
TIERS = (16, 24, 48, 96)
NAME = re.compile(r"[a-z0-9][a-z0-9_-]*\Z")


def render(source, size):
    import resvg_py
    raw = source.read_text(encoding="utf-8-sig")
    svg = ET.fromstring(raw)
    if svg.tag != "{http://www.w3.org/2000/svg}svg" or not svg.get("viewBox"):
        raise ValueError(f"{source}: SVG viewBox required")
    # Keep exports hermetic: no fonts, web references or embedded bitmaps.
    for el in svg.iter():
        if el.tag.rsplit("}", 1)[-1] in ("text", "image", "script", "foreignObject"):
            raise ValueError(f"{source}: text/image/script/foreignObject not allowed")
        for key, value in el.attrib.items():
            if key.rsplit("}", 1)[-1] == "href" and not value.startswith("#"):
                raise ValueError(f"{source}: external href")
    return resvg_py.svg_to_bytes(svg_string=raw, width=size, height=size,
                                 skip_system_fonts=True, dpi=96)


def main():
    parser = ArgumentParser(__doc__)
    parser.add_argument("--family", required=True, help="directory under assets/ui/svg")
    parser.add_argument("--check", action="store_true", help="compare without writing")
    parser.add_argument("--expect", nargs="*", default=[], help="required public IDs")
    args = parser.parse_args()
    if not NAME.fullmatch(args.family):
        parser.error("invalid family")
    if version("resvg-py") != "0.6.0":
        parser.error("use pinned resvg-py==0.6.0")
    family = ROOT / args.family
    files = sorted(family.glob("*.svg"))
    names = {p.stem for p in files}
    if not files or set(args.expect) - names:
        parser.error(f"no sources / missing IDs: {sorted(set(args.expect)-names)}")
    out = family / "raster"
    if not args.check:
        out.mkdir(exist_ok=True)
    total = 0
    stale = []
    for path in files:
        if not NAME.fullmatch(path.stem):
            parser.error(f"invalid source ID: {path.name}")
        for px in TIERS:
            small = family / "optical16" / path.name
            data = render(small if px == 16 and small.is_file() else path, px)
            dest = out / f"{path.stem}-{px}.png"
            if args.check:
                if not dest.is_file() or dest.read_bytes() != data:
                    stale.append(dest.name)
            elif not dest.is_file() or dest.read_bytes() != data:
                dest.write_bytes(data)
            total += len(data)
    if stale:
        print("stale/missing: " + ", ".join(stale), file=sys.stderr)
        return 1
    print(f"{len(files)} masters x {TIERS}, {total} encoded bytes, {'verified' if args.check else 'exported'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
