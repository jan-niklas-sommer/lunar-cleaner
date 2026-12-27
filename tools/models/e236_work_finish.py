"""Finish two measured E236 visual defects in derived work-vehicle GLBs only.

Run lod_e226.py unimog hovercraft raumschiff first; --check is read-only.
No external packages, authored files, simulation values or anchor nodes are changed.
"""
import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
import struct
from lod_e226 import ROOT, check, geometry, load, read

TARGET = ROOT / "assets/models/e226"
BUDGET = (45000, 12000, 3000)


def tire():
    # Keep Claude's rubber profile width and rim engagement (art/unimog/build.py,
    # wheel()). At >132 m the 32 individual tread blocks become one smooth
    # rolling band. The rim, hub and their original mesh/materials stay intact.
    profile = [(-.152, .394), (-.190, .5615), (-.114, .70),
               (.114, .70), (.190, .5615), (.152, .394)]
    pos, norm, ix = [], [], []
    sides = 16
    for (x0, r0), (x1, r1) in zip(profile, profile[1:]):
        start = len(pos)
        dx, dr = x1-x0, r1-r0
        length = math.hypot(dx, dr)
        for i in range(sides):
            phi = math.tau*i/sides
            c, s = math.cos(phi), math.sin(phi)
            for x, r in ((x0, r0), (x1, r1)):
                pos.append((x, r*c, r*s))
                norm.append((-dr/length, dx*c/length, dx*s/length))
        for i in range(sides):
            a, b = start+2*i, start+2*((i+1) % sides)
            ix.extend((a, b, b+1, a, b+1, a+1))
    return pos, norm, [(i,) for i in ix]


def remove_spoke_endcaps(src, p):
    # The author starts each of eight rear guard spokes at the same origin.
    # Per pair of opposite spokes their axial caps face each other INSIDE
    # the joint. Delete both buried faces only, never a free/external end.
    ps = read(src, p["attributes"]["POSITION"])
    ix = [i for i, in read(src, p["indices"])]
    grouped = defaultdict(list)
    for k in range(0, len(ix), 3):
        pts = [ps[i] for i in ix[k:k+3]]
        if all(math.dist(a, (0, 2.12, 3.615)) < .016 for a in pts):
            bucket = tuple(sorted(tuple(round(c, 6) for c in a) for a in pts))
            grouped[bucket].append((k, geometry(*pts)))
    skip = set()
    for pair in grouped.values():
        if len(pair) != 2:
            continue
        (a, na), (b, nb) = pair
        if sum(x*y for x,y in zip(na,nb)) < -.99999*math.hypot(*na)*math.hypot(*nb):
            skip.update((a, b))
    return [(v,) for i,v in enumerate(ix) if i-i%3 not in skip], len(skip)


def repack(src, streams):
    d, buf = src
    out = bytearray()
    for i, a in enumerate(d["accessors"]):
        view = d["bufferViews"][a["bufferView"]]
        old = view["byteOffset"]
        if i not in streams:
            content = buf[old:old+view["byteLength"]]
        else:
            values = streams[i]
            assert values
            v3 = a["type"] == "VEC3"
            fmt = "<3f" if v3 else "<I"
            content = b"".join(struct.pack(fmt, *v) for v in values)
            a["count"] = len(values)
            if v3:
                a["min"], a["max"] = list(map(min, zip(*values))), list(map(max, zip(*values)))
        view["byteOffset"], view["byteLength"] = len(out), len(content)
        out.extend(content)
    d["buffers"][0]["byteLength"] = len(out)
    header = json.dumps(d, separators=(",", ":"), allow_nan=False).encode()
    header += b" "*(-len(header) % 4)
    return struct.pack("<4sIII4s", b"glTF", 2, 28+len(header)+len(out), len(header), b"JSON") + header + struct.pack("<I4s",len(out),b"BIN\0") + out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--out", type=Path, default=TARGET)
    args = parser.parse_args()
    for name in ("unimog", "hovercraft"):
        original = load(ROOT/"art"/name/(name+".glb"))
        for l in (range(2,3) if name == "unimog" else range(3)):
            path = args.out/f"{name}_lod{l}.glb"
            src = load(path)
            d = src[0]
            replacements = {}
            n = removed = 0
            for mesh in d["meshes"]:
                for p in mesh["primitives"]:
                    material = d["materials"][p["material"]]["name"]
                    if name == "unimog" and mesh["name"].startswith("Surface_Joint_Wheel_") and material == "Rubber":
                        parts = tire()
                        ids = (p["attributes"]["POSITION"], p["attributes"]["NORMAL"], p["indices"])
                        if args.check:
                            for i, part in zip(ids,parts):
                                actual = read(src,i)
                                if len(actual)!=len(part) or any(math.dist(a,b)>1e-6 for a,b in zip(actual,part)):
                                    raise ValueError(f"{path}: wrong far tire profile")
                        else:
                            replacements.update(zip(ids,parts))
                        n += 1
                    if name == "hovercraft" and mesh["name"] == "Ground" and material == "Trim":
                        indices,k = remove_spoke_endcaps(src, p)
                        if k:
                            replacements[p["indices"]] = indices
                            removed += k
                        n += 1
            if n != (4 if name == "unimog" else 1):
                raise ValueError(f"Unexpected primitive count: {n} in {path}")
            if args.check and removed:
                raise ValueError(f"{path}: {removed} internal counterfaces still present")
            if replacements and not args.check:
                output = repack(src, replacements)
                if output != path.read_bytes():
                    path.write_bytes(output)
            check(original,path,BUDGET[l])
            print(f"{path.name}: wheel profiles {n if name=='unimog' else 0}, removed buried guard faces {removed}")


if __name__ == "__main__":
    main()
