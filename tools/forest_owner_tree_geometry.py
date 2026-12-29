#!/usr/bin/env python3
"""E281: offline measurements of the pinned, owner-approved HD tree bank.

Reads exact Git blobs, never the mutable runtime files. A manifest icicle point
is only a search preference. Reuses E281's sampled disk/wood-clearance checks;
this produces diagnostic JSON, not runtime tables or a gameplay acceptance.
The old art/vegetation audit remains unchanged. No writes except stdout.
"""
from __future__ import annotations

import argparse
import hashlib
import heapq
import json
import math
from pathlib import Path
import struct
import subprocess

from forest_owner_tree_bank import (
    OWNER_TREE_COMMIT, OWNER_TREE_SOURCE, OWNER_TREE_RUNTIME, OWNER_TREE_STEMS,
    TreeAsset,
)
from test_forest_tree_anchors import (
    RayIndex, support_at, woody_components, slab_points, radial, identity, f32,
    TRUNK_Y_MIN, TRUNK_Y_MAX, MIN_HANG_HEIGHT,
)

ROOT = Path(__file__).resolve().parents[1]
# The shared legacy predicate recognizes needle_* as foliage. These synthetic
# labels are assigned solely from the HD scene-node ancestry, not its materials.
FOLIAGE = "needle_owner"
WOOD = "wood_owner"
RADIUS_CHOICES = (.039, .030, .020, .010)
EMBED_CHOICES = (.030, .020, .012, .008)
MAX_DOWNWARD_CANDIDATES = 24
MAX_SEARCH_OFFSET = .60


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git_blob(path):
    spec = f"{OWNER_TREE_COMMIT}:{path}"
    oid = subprocess.check_output(["git", "rev-parse", spec], cwd=ROOT, text=True).strip()
    data = subprocess.check_output(["git", "cat-file", "blob", oid], cwd=ROOT)
    require(len(oid) in (40, 64), f"Invalid Git OID: {spec}")
    digest = hashlib.new("sha1" if len(oid) == 40 else "sha256")
    digest.update(f"blob {len(data)}\0".encode("ascii"))
    digest.update(data)
    require(digest.hexdigest() == oid, f"Pinned Git payload mismatch: {path}")
    return data, oid


def unpack_glb(data):
    require(len(data) >= 28, "Truncated GLB")
    magic, version, size, n, typ = struct.unpack_from("<4sIIII", data)
    require((magic, version, size, typ) == (b"glTF", 2, len(data), 0x4e4f534a),
            "Invalid GLB header")
    require(20 + n + 8 <= len(data), "Truncated GLB JSON")
    doc = json.loads(data[20:20+n])
    bn, btag = struct.unpack_from("<I4s", data, 20+n)
    require(btag == b"BIN\0" and 28+n+bn == len(data), "Invalid GLB BIN chunk")
    buf = data[28+n:28+n+bn]
    require(len(doc["buffers"]) == 1 and "uri" not in doc["buffers"][0]
            and 0 <= doc["buffers"][0]["byteLength"] <= len(buf),
            "Expected one embedded geometry buffer")
    return doc, buf


def geometry_triangles(doc, buf):
    """Parse only the measured Ground/Holz/Laub subtree and exact f32 positions.

    Unknown transforms or hierarchy are rejected rather than measuring the
    wrong coordinate frame. Empty Laub (dead wood) is legitimate.
    """
    nodes = doc["nodes"]
    roots = doc["scenes"][doc.get("scene", 0)]["nodes"]
    require(len(roots) == 1 and nodes[roots[0]]["name"] == "Ground",
            "Expected single Ground root")
    root = roots[0]
    require(identity(nodes[root]) and "mesh" not in nodes[root], "Invalid Ground")
    branches = nodes[root].get("children", [])
    require(len(branches) == 2 and {nodes[n]["name"] for n in branches} == {"Holz", "Laub"},
            "Expected exact Holz and Laub branches")

    def read(accessor, kind):
        a = doc["accessors"][accessor]
        v = doc["bufferViews"][a["bufferView"]]
        allowed = {5126: "f"} if kind == "VEC3" else {5123: "H", 5125: "I", 5121: "B"}
        require(a["type"] == kind and a["componentType"] in allowed
                and v["buffer"] == 0 and "sparse" not in a and not a.get("normalized"),
                "Unsupported geometry accessor")
        layout = struct.Struct("<" + allowed[a["componentType"]] * (3 if kind == "VEC3" else 1))
        count = a["count"]
        start = v.get("byteOffset", 0)
        end = start + v["byteLength"]
        off = start + a.get("byteOffset", 0)
        stride = v.get("byteStride", layout.size)
        require(count > 0 and 0 <= start <= off <= end <= len(buf)
                and stride >= layout.size and off + (count-1)*stride + layout.size <= end,
                "Invalid geometry buffer range")
        return [layout.unpack_from(buf, off + i*stride) for i in range(count)]

    result = []
    visited = {root}
    meshes_seen = set()

    def visit(i, label):
        require(i not in visited, "Repeated/cyclic tree node")
        visited.add(i)
        node = nodes[i]
        require(identity(node) and "skin" not in node, "Unsupported node transform or skin")
        if "mesh" in node:
            mesh = node["mesh"]
            require(mesh not in meshes_seen, "Repeated tree mesh")
            meshes_seen.add(mesh)
            for primitive in doc["meshes"][mesh]["primitives"]:
                require(primitive.get("mode", 4) == 4 and not primitive.get("targets"),
                        "Unsupported triangle primitive")
                verts = read(primitive["attributes"]["POSITION"], "VEC3")
                require(all(math.isfinite(x) for v in verts for x in v), "Nonfinite tree vertex")
                ids = [p[0] for p in read(primitive["indices"], "SCALAR")] if "indices" in primitive else list(range(len(verts)))
                require(len(ids) % 3 == 0 and all(0 <= i < len(verts) for i in ids),
                        "Invalid tree indices")
                for k in range(0, len(ids), 3):
                    result.append((label, tuple(verts[ids[k+j]] for j in range(3))))
        for child in node.get("children", []):
            visit(child, label)

    for i in branches:
        visit(i, FOLIAGE if nodes[i]["name"] == "Laub" else WOOD)
    require(len(visited) == len(nodes) and len(meshes_seen) == len(doc["meshes"]),
            "Unexpected unvisited geometry")
    return result


def trunk_diagnostic(triangles):
    """Measure candidate physical radius, not layout spacing or final collider.

    HD trunk/root meshes may start below Ground and need not have an origin
    vertex. Find a connected woody shell enclosing the origin at ground level.
    No unproved radius is returned if the shell cannot be identified uniquely.
    """
    roots = []
    for group in woody_components(triangles):
        lo = min(p[1] for tri in group for p in tri)
        hi = max(p[1] for tri in group for p in tri)
        if not lo < 0 < hi:
            continue
        index = RayIndex([(WOOD, tri) for tri in group], woody=True)
        if index.inside(index.crossings(0., 0.), 0.):
            roots.append(group)
    if len(roots) != 1:
        return {"status": "unsupported_root_shell", "root_shell_count": len(roots)}
    primary = roots[0]
    points = [p for tri in primary for p in slab_points(tri, TRUNK_Y_MIN, TRUNK_Y_MAX)]
    points += [p for label, tri in triangles if label == WOOD
               for p in slab_points(tri, TRUNK_Y_MIN, .20/.90)]
    if not points:
        return {"status": "unsupported_collision_slab"}
    raw = max(map(radial, points))
    return {"status": "candidate_radius_measured", "raw_radius_m": raw,
            "candidate_radius_m": math.ceil(raw*100-1e-9)/100.}


def candidate_xz(triangles, preference):
    """Small deterministic grid plus bounded nearest downward face centroids."""
    x0, _, z0 = preference
    offset = [(i, j) for i in range(-2, 3) for j in range(-2, 3)]
    grid = [(x0+i*.035, z0+j*.035) for i, j in sorted(offset, key=lambda p: (p[0]**2+p[1]**2, p))]

    def face_candidates():
        for label, tri in triangles:
            if label != FOLIAGE:
                continue
            a, b, c = tri
            d = (b[2]-c[2])*(a[0]-c[0]) + (c[0]-b[0])*(a[2]-c[2])
            x, y, z = (sum(p[k] for p in tri)/3 for k in range(3))
            dist = (x-x0)**2 + (z-z0)**2
            if d > 1e-12 and y >= MIN_HANG_HEIGHT and dist <= MAX_SEARCH_OFFSET**2:
                yield dist, x, z

    faces = heapq.nsmallest(MAX_DOWNWARD_CANDIDATES, face_candidates())
    # Preserve the priority of the author's vicinity but never trust its Y.
    seen = set()
    for x, z in grid + [(x, z) for _, x, z in faces]:
        p = (round(x, 4), round(z, 4))
        if p not in seen:
            seen.add(p)
            yield p


def check_slot(index, wood, base, radius):
    # Check after the same f32 cone transverse scaling used by Rust.
    x, y, z = map(f32, base)
    r = f32(f32(.060) * f32(f32(radius)/f32(.060)))
    if .90*(y-.45)-.025 <= 0.:
        return None
    fit = support_at([index], x, y, z, [wood], r, embed=0.)
    return list(fit) if fit is not None else None


def measure_slots(triangles, preferences):
    """At most three stable slot IDs; an unproved slot is explicitly unsupported."""
    index, wood = RayIndex(triangles), RayIndex(triangles, woody=True)
    slots = []
    for slot in range(3):
        row = {"slot": slot, "status": "unsupported_no_canopy_disk"}
        if not index.triangles:
            row["status"] = "unsupported_no_canopy"
        elif slot >= len(preferences):
            row["status"] = "unsupported_no_author_preference"
        else:
            for x, z in candidate_xz(triangles, preferences[slot]):
                if any(math.hypot(x-s["base_xyz_m"][0], z-s["base_xyz_m"][2]) < .28
                       for s in slots if s["status"] == "supported"):
                    continue
                heights = index.heights(x, z)
                if not heights or heights[0] < MIN_HANG_HEIGHT:
                    continue
                for radius in RADIUS_CHOICES:
                    for embed in EMBED_CHOICES:
                        base = (x, round(heights[0]+embed, 4), z)
                        fit = check_slot(index, wood, base, radius)
                        if fit is not None:
                            row.update(status="supported", base_xyz_m=list(base),
                                       radius_m=radius, sampled_embed_range_m=fit)
                            break
                    if row["status"] == "supported":
                        break
                if row["status"] == "supported":
                    break
        slots.append(row)
    return slots


def verify_fixed_slots(triangles, slots):
    """Keep immutable LOD0 bases: reject an unsupported LOD, never move its slot."""
    index, wood = RayIndex(triangles), RayIndex(triangles, woody=True)
    rows = []
    for slot in slots:
        row = {"slot": slot["slot"], "status": "unsupported_lod0_slot"}
        if slot["status"] == "supported":
            fit = check_slot(index, wood, slot["base_xyz_m"], slot["radius_m"])
            row["status"] = "unsupported_same_base_at_lod"
            if fit is not None:
                row.update(status="supported", base_xyz_m=slot["base_xyz_m"],
                           radius_m=slot["radius_m"], sampled_embed_range_m=fit)
        rows.append(row)
    return rows


def measure_family(stem, record):
    rows = []
    prefs = record.get("eiszapfen", {}).get("lod0", [])
    require(len(prefs) <= 3 and all(len(p)==3 and all(math.isfinite(v) for v in p) for p in prefs),
            f"Invalid author search preferences: {stem}")
    for lod in range(3):
        file = f"{stem}_lod{lod}.glb"
        source = OWNER_TREE_SOURCE + file
        data, oid = git_blob(source)
        meta = TreeAsset(source, OWNER_TREE_COMMIT, OWNER_TREE_RUNTIME + file, oid).manifest_record(data)
        require(record["dateien"][file]["sha256"] == meta["sha256"],
                f"Pinned author manifest SHA differs: {file}")
        triangles = geometry_triangles(*unpack_glb(data))
        count = sum(label == FOLIAGE for label, _ in triangles)
        slots = measure_slots(triangles, prefs) if lod == 0 else verify_fixed_slots(triangles, rows[0]["slots"])
        rows.append(dict(meta, lod=lod, canopy_triangles=count, wood_triangles=len(triangles)-count,
                         trunk_diagnostic=trunk_diagnostic(triangles), slots=slots))
    trunks = [r["trunk_diagnostic"] for r in rows]
    collision = {"status": "unsupported_one_or_more_lods"}
    if all(t["status"] == "candidate_radius_measured" for t in trunks):
        collision = {"status": "candidate_radius_measured",
                     "candidate_radius_m": max(t["candidate_radius_m"] for t in trunks)}
    return {"lods": rows, "collision_diagnostic": collision}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--family", choices=OWNER_TREE_STEMS, action="append",
                        help="Measure only these families (default: all 13)")
    args = parser.parse_args()
    selected = tuple(k for k in OWNER_TREE_STEMS if not args.family or k in args.family)
    manifest, oid = git_blob(OWNER_TREE_SOURCE + "manifest.json")
    records = json.loads(manifest)["modelle"]
    out = {"schema": "E281.owner-tree-geometry.v1", "source_commit": OWNER_TREE_COMMIT,
           "author_manifest_git_blob": oid, "complete_inventory": len(selected) == len(OWNER_TREE_STEMS),
           "scope": "sampled static geometry diagnostics; not runtime collision, contact authority or native acceptance",
           "families": {k: measure_family(k, records[k]) for k in selected}}
    print(json.dumps(out, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
