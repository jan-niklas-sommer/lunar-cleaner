"""Bake the visual snow drape for each unmodified Cozy discovery model.

These are GLB-local upper envelopes in metres, not terrain, frost quantities,
proxies for the recovery test or save data. Reuse E200's real vertex reader.
Run from the repo root with Python + Pillow. No Blender, GPU or file downloads.
"""
from __future__ import annotations

import argparse
import hashlib
import heapq
import json
import math
from pathlib import Path
import struct
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "assets/studio/discoveries"))
import verify_models as original  # noqa: E402

SIDE = 97  # visual tessellation only
OUT = ROOT / "assets/museum/caps"
ART = ROOT / "art/claude-cozy/discoveries"


def triangles(name):
    raw = (ART / f"{name}_lod0.glb").read_bytes()
    size = struct.unpack_from("<I", raw, 12)[0]
    gltf = json.loads(raw[20:20 + size])
    buf = raw[28 + size:]
    roots = gltf["scenes"][gltf["scene"]]["nodes"]
    assert len(roots) == 1
    root = gltf["nodes"][roots[0]]
    assert root["name"] == "Ground" and original.matrix(root) == original.I
    for image in gltf["images"]:
        path = (ART / image["uri"]).resolve()
        assert path.parent == ART.parent / "texturen" and path.is_file(), path

    def visit(i, parent, bed=False):
        node = gltf["nodes"][i]
        matrix = original.matmul(parent, original.matrix(node))
        bed = bed or node.get("name") == "Untergrund"
        if "mesh" in node:
            for prim in gltf["meshes"][node["mesh"]]["primitives"]:
                points = [
                    original.transformed(matrix, p)
                    for p in original.accession(gltf, buf, prim["attributes"]["POSITION"])
                ]
                ids = original.accession(gltf, buf, prim["indices"])
                for j in range(0, len(ids), 3):
                    yield bed, [points[n] for n, in ids[j:j + 3]]
        for child in node.get("children", []):
            yield from visit(child, matrix, bed)

    yield from visit(gltf["scenes"][gltf["scene"]]["nodes"][0], original.I)


def maximum_surface(faces, reach):
    """Conservative upper hull for the four corners of each crossed texel."""
    stride = 2 * reach / (SIDE - 1)
    heights = [0.] * SIDE**2
    bedrock = heights.copy()
    for bed, face in faces:
        x = [(p[0] + reach) / stride for p in face]
        z = [(p[2] + reach) / stride for p in face]
        height = max(p[1] for p in face)
        # Test the triangle against a square of one grid step on each
        # side of the vertex. Thus every cell touched by a face gets all
        # four corners protected, without the boxy outline of a face AABB.
        axes = []
        if max(x) - min(x) > 1. or max(z) - min(z) > 1.:
            for n in range(3):
                a, b = z[n] - z[n-1], x[n-1] - x[n]
                support = abs(a) + abs(b)
                s = [a * u + b * v for u, v in zip(x, z)]
                axes.append((a, b, min(s) - support, max(s) + support))
        for j in range(math.floor(min(z)), math.ceil(max(z)) + 1):
            for i in range(math.floor(min(x)), math.ceil(max(x)) + 1):
                if any(not low <= a * i + b * j <= high for a, b, low, high in axes):
                    continue
                k = j * SIDE + i
                heights[k] = max(heights[k], height)
                if bed:
                    bedrock[k] = max(bedrock[k], height)
    return heights, bedrock


def drape(hull, reach):
    # Spread a soft support from the eaves, then smooth the imprint. The
    # mathematical envelope always wins at the very top of thin details.
    heights = hull.copy()
    todo = [(-h, i) for i, h in enumerate(heights) if h > 0]
    heapq.heapify(todo)
    while todo:
        neg, k = heapq.heappop(todo)
        if heights[k] > -neg:
            continue
        x, y = k % SIDE, k // SIDE
        for dx, dy in ((1, 0), (0, 1), (-1, 0), (0, -1), (-1, -1), (1, 1), (1, -1), (-1, 1)):
            if not (0 < x + dx < SIDE - 1 and 0 < y + dy < SIDE - 1):
                continue
            j = k + dx + dy * SIDE
            h = -neg - math.hypot(dx, dy) * 2 * reach / (SIDE - 1)
            if h > heights[j]:
                heights[j] = h
                heapq.heappush(todo, (-h, j))
    for _ in range(10):
        prev = heights.copy()
        for y in range(1, SIDE - 1):
            for x in range(1, SIDE - 1):
                k = y * SIDE + x
                heights[k] = max(hull[k], (4 * prev[k] + prev[k - 1] + prev[k + 1]
                                           + prev[k + SIDE] + prev[k - SIDE]) / 8.)
    assert all(heights[i] >= h for i, h in enumerate(hull))
    return heights


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    src = ART / "manifest.json"
    manifest = json.loads(src.read_text(encoding="utf-8"))
    cfg = tomllib.loads((ROOT / "assets/balancing.toml").read_text(encoding="utf-8"))
    specs = {r["family"].lower(): r for r in cfg["expedition"]["discovery"]["family"]}
    if not args.check:
        OUT.mkdir(exist_ok=True, parents=True)
    assert set(manifest["modelle"]) == set(original.FAMILIES)
    for name in original.FAMILIES:
        row = manifest["modelle"][name]
        assert not row["fehler"] and not row["z_fighting"] and not row["schwebend"], name
        for filename, meta in row["dateien"].items():
            data = (ART / filename).read_bytes()
            if hashlib.sha256(data).hexdigest() != meta["sha256"]:
                raise ValueError(f"stale Cozy model/mask: {filename}")
        spec = specs[name.replace("_", "")]
        radius, height = spec["footprint_radius_m"], spec["model_height_m"]
        if [radius, height] != row["erlaubte_huelle_m"]:
            raise ValueError(f"expedition.discovery.family.{name} differs from Cozy/E200 contract")
        reach = radius + height
        full, bed = maximum_surface(triangles(name), reach)
        # The slab left on site keeps snow on its unthawed edges. Little
        # endian millimetres rounded up, then the stationary substrate grid.
        data = struct.pack("<4sHdd", b"DRP2", SIDE, radius, height)
        for envelope in (full, bed):
            top = drape(envelope, reach)
            data += struct.pack(f"<{SIDE**2}H", *(math.ceil(h * 1000.) for h in top))
        path = OUT / (name + ".bin")
        if args.check:
            if data != path.read_bytes():
                raise ValueError(f"stale drape: {path}")
        else:
            path.write_bytes(data)
        print(name, row["dreiecke"][0], "triangles,", len(data), "bytes")


if __name__ == "__main__":
    main()
