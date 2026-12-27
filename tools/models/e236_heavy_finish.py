"""Finish the E236 far-view paint geometry after lod_e226.py; never writes art/.

Run after the standard export: python -B tools/models/e236_heavy_finish.py
Pass --check to verify only, or --out DIR for a separate reproduction export.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import tempfile

from lod_e226 import ROOT, load, read

FILE = "flammenwerfer_lod2.glb"
RAW_SHA = "edf0038a6284b2db05794478abf116a2e6ea3f7a73b7ca306fd5104087219e9c"
DONE_SHA = "02a09610b1a2bc33360c5c1825ed8fe81c1eefec12200d6a305b49878d4eef1c"


def finish(path):
    doc, binary = load(path)
    # The unmodified export has two Cream triangles completely covered by
    # Yellow triangles on the +X face of Ground. Measured overlap equals
    # each whole triangle: 3.9859264 and 2.0427366 cm². Drop just their six
    # indices (not their vertices), keeping every other face and joint intact.
    mesh, = (m for m in doc["meshes"] if m["name"] == "Ground")
    prim, = (p for p in mesh["primitives"] if doc["materials"][p["material"]]["name"] == "Cream")
    accessor = doc["accessors"][prim["indices"]]
    view = doc["bufferViews"][accessor["bufferView"]]
    vals = [i for i, in read((doc, binary), prim["indices"])]
    if vals[90:93] != [30, 31, 32] or vals[108:111] != [42, 43, 32]:
        raise ValueError("Unexpected Ground/Cream triangle order; check the new export")
    start = view["byteOffset"]
    end = start + view["byteLength"]
    indices = vals[:90] + vals[93:108] + vals[111:]
    result = binary[:start] + struct.pack(f"<{len(indices)}I", *indices) + binary[end:]
    for v in doc["bufferViews"]:
        if v["byteOffset"] >= end:
            v["byteOffset"] -= 24
    view["byteLength"] -= 24
    accessor["count"] -= 6
    doc["buffers"][0]["byteLength"] = len(result)
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    header += b" " * (-len(header) % 4)
    return (struct.pack("<4sIII4s", b"glTF", 2, 28 + len(header) + len(result), len(header), b"JSON")
            + header + struct.pack("<I4s", len(result), b"BIN\0") + result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "assets/models/e226")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    path = (args.out / FILE).resolve()
    if path.is_relative_to((ROOT / "art").resolve()):
        raise SystemExit("Never modify source art")
    current = hashlib.sha256(path.read_bytes()).hexdigest()
    if current == DONE_SHA:
        print(f"{FILE}: verified; the two covered triangles are absent")
        return
    if current != RAW_SHA or args.check:
        raise SystemExit(f"{FILE}: unexpected or unfinished input {current}; verify the source export")
    data = finish(path)
    if hashlib.sha256(data).hexdigest() != DONE_SHA:
        raise SystemExit("Unexpected result; target untouched")
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        tmp = Path(stream.name)
        stream.write(data)
    try:
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)
    print(f"{FILE}: removed exactly two covered far-view paint faces")


if __name__ == "__main__":
    main()
