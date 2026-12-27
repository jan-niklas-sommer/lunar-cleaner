"""Offline authoring tool. Edit SVG masters, regenerate 2x PNGs."""
from pathlib import Path
import xml.etree.ElementTree as ET
import resvg_py
from PIL import Image
from io import BytesIO

source = Path(__file__).resolve().parent
for src in sorted(source.glob("*.svg")):
    svg = src.read_text(encoding="utf-8")
    root = ET.fromstring(svg)
    w, h = (int(root.attrib[k]) * 2 for k in ("width", "height"))
    data = resvg_py.svg_to_bytes(svg_string=svg, width=w, height=h, dpi=96, skip_system_fonts=True)
    im = Image.open(BytesIO(data)).convert("RGBA")
    assert im.size == (w, h) and im.getchannel("A").getextrema() == (0, 255)
    dest = source.parent / (src.stem + ".png")
    if not dest.exists() or dest.read_bytes() != data: dest.write_bytes(data)
    print(f"{dest.name}: {w}x{h}, {len(data)} B")
