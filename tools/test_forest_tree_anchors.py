#!/usr/bin/env python3
"""E281 reproducible contact audit of approved original tree geometry (stdlib only).

Reads actual tracked art/vegetation GLB meshes, not a bounding box or a Claude
replacement. Candidate anchors are selected on measured downward canopy contact.
"""
from __future__ import annotations

import hashlib
import json
import math
import re
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "art" / "vegetation"
RUST = ROOT / "src" / "forest_planet" / "preview_layout.rs"
SHARED = ROOT / "src" / "forest_planet" / "vegetation_icicle_anchors.rs"
GLOBAL = ROOT / "src" / "forest_planet" / "global_vegetation_icicles.rs"
# Original target positions are preserved as search preferences, NOT geometry.
OLD = {
    "conifers/pine_a": (0.24, [(1.56, 0.998, 0.496), (-1.005, 1.046, 1.251), (-0.578, 0.961, -1.511)]),
    "conifers/pine_b": (0.31, [(1.832, 1.524, 0.321), (-0.961, 1.695, 1.491), (-1.036, 1.549, -1.428)]),
    "conifers/pine_sparse": (0.24, [(1.556, 1.027, 0.217), (-1.11, 1.11, 1.131), (-0.549, 1.039, -1.59)]),
    "trees/birch_a": (0.22, [(1.041, 2.927, -0.017), (-1.128, 2.437, 0.648), (-0.68, 2.577, -0.514)]),
    "trees/birch_b": (0.27, [(1.732, 3.161, 0.705), (-1.791, 2.983, 1.051), (0.239, 3.705, -1.834)]),
    "trees/broadleaf_canopy": (0.38, [(2.691, 2.584, 0.676), (-1.665, 2.751, 1.713), (-0.07, 3.062, -2.504)]),
    "trees/dead_tree": (0.31, []),
}
# The actual Rust cone is Cone::new(.060,1), transverse scale .65,
# and root translation embeds the open base by .03 m.
BASE_RADIUS = .060 * .65
EMBED = .03
MAX_PENETRATION = .055
MIN_HANG_HEIGHT = .50
RING_SAMPLES = 12
CELL = .12
# Body/collision scale from existing Rust; check hard woody root/trunk at
# nonsteppable heights before branching, not the soft canopy footprint.
TRUNK_Y_MIN = .20 / 1.50
TRUNK_Y_MAX = 1.74 / .90  # tallest standing envelope in model space at minimum tree scale


def expected_hash(stem: str, lod: int) -> str:
    group, key = stem.split("/")
    manifest = json.loads((ART / group / "manifest.json").read_text(encoding="utf-8"))
    if group == "conifers":
        return next(v["sha256"] for v in manifest["models"] if v["key"] == key and v["lod"] == lod)
    model = next(v for v in manifest["models"] if v["id"] == key)
    return next(v["sha256"] for v in model["lods"] if v["lod"] == lod)


def identity(node: dict) -> bool:
    return (node.get("translation", [0, 0, 0]) == [0, 0, 0]
            and node.get("rotation", [0, 0, 0, 1]) == [0, 0, 0, 1]
            and node.get("scale", [1, 1, 1]) == [1, 1, 1]
            and node.get("matrix", [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]) == [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1])


def glb_triangles(stem: str, lod: int):
    path = ART / (stem + f"_lod{lod}.glb")
    data = path.read_bytes()
    assert hashlib.sha256(data).hexdigest() == expected_hash(stem, lod), path
    magic, version, length = struct.unpack_from("<4sII", data)
    assert (magic, version, length) == (b"glTF", 2, len(data)), path
    n, tag = struct.unpack_from("<I4s", data, 12)
    assert tag == b"JSON"
    doc = json.loads(data[20:20+n])
    bn, btag = struct.unpack_from("<I4s", data, 20+n)
    assert btag == b"BIN\0"
    buf = data[28+n:28+n+bn]
    assert len(doc["nodes"]) == 2 and doc["nodes"][0]["name"] == "Ground"
    assert all(identity(node) for node in doc["nodes"]), "unsupported asset transform"
    assert doc["nodes"][0]["children"] == [1] and doc["nodes"][1]["mesh"] == 0
    assert len(doc["meshes"]) == 1
    def read(accessor):
        a = doc["accessors"][accessor]
        v = doc["bufferViews"][a["bufferView"]]
        assert v["buffer"] == 0 and "sparse" not in a
        fmt = {5126: "f", 5123: "H", 5125: "I", 5121: "B"}[a["componentType"]]
        count = {"VEC3": 3, "SCALAR": 1}[a["type"]]
        layout = struct.Struct("<" + fmt * count)
        off = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        stride = v.get("byteStride", layout.size)
        return [layout.unpack_from(buf, off + i * stride) for i in range(a["count"])]
    out = []
    for primitive in doc["meshes"][0]["primitives"]:
        assert primitive.get("mode", 4) == 4
        material = doc["materials"][primitive["material"]]["name"]
        verts = read(primitive["attributes"]["POSITION"])
        indices = [p[0] for p in read(primitive["indices"])]
        assert len(indices) % 3 == 0 and all(i < len(verts) for i in indices)
        for k in range(0, len(indices), 3):
            tri = tuple(verts[indices[k+i]] for i in range(3))
            assert all(math.isfinite(x) for v in tri for x in v)
            out.append((material, tri))
    return out


def foliage(material):
    if material.startswith("needle_"):
        return True
    if material.startswith("birch_"):
        return material.split("_")[1] in {"deep", "gold", "leaf", "mid", "light"}
    if material.startswith("oak_"):
        return material in {"oak_deep", "oak_gold", "oak_leaf", "oak_light", "oak_mid"}
    return False


def radial(v):
    return math.hypot(v[0], v[2])


def slab_points(tri, lo, hi):
    """Vertices of the triangle clipped by horizontal bounds; maximum convex radial norm is at a vertex."""
    points = [v for v in tri if lo <= v[1] <= hi]
    for a, b in zip(tri, tri[1:] + tri[:1]):
        for y in (lo, hi):
            if min(a[1],b[1]) < y < max(a[1],b[1]):
                t = (y-a[1])/(b[1]-a[1]); points.append((a[0]+t*(b[0]-a[0]),y,a[2]+t*(b[2]-a[2])))
    return points


def woody_components(triangles):
    """Connected geometric shells across material seams (identical original vertices)."""
    tris = [tri for mat, tri in triangles if not foliage(mat)]
    parent = list(range(len(tris)))
    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]; i = parent[i]
        return i
    seen = {}
    for i,tri in enumerate(tris):
        for p in tri:
            key=tuple(round(q,6) for q in p)
            if key in seen:
                a,b=root(i),root(seen[key]); parent[max(a,b)]=min(a,b)
            else:
                seen[key]=i
    groups={}
    for i,tri in enumerate(tris):groups.setdefault(root(i),[]).append(tri)
    return list(groups.values())


def trunk_radius(triangles):
    components=woody_components(triangles)
    rooted=[g for g in components if any(abs(p[1])<=.005 and radial(p)<=1e-5 for tri in g for p in tri)]
    assert len(rooted)==1, "expected one woody shell at the actual Ground origin"
    primary=rooted[0]
    # The trunk's main continuous shell is tested over the full body span.
    # Also include rooted stand-off/buttress pieces wherever they penetrate
    # the nonsteppable lower envelope. A high side branch is not a full-height
    # circular trunk blocker; its actual native scene meshes handle contact.
    points=[p for tri in primary for p in slab_points(tri,TRUNK_Y_MIN,TRUNK_Y_MAX)]
    points += [p for mat,tri in triangles if not foliage(mat) for p in slab_points(tri,TRUNK_Y_MIN,.20/.90)]
    assert points
    return max(map(radial,points))


class RayIndex:
    """Exact barycentric vertical rays against foliage triangles, indexed by XZ bins."""
    def __init__(self, triangles, woody=False):
        self.triangles = []
        self.cells = {}
        for mat, tri in triangles:
            if foliage(mat) == woody:
                continue
            a,b,c = tri
            denom = (b[2]-c[2])*(a[0]-c[0])+(c[0]-b[0])*(a[2]-c[2])
            if abs(denom) < 1e-12:
                continue
            index = len(self.triangles)
            self.triangles.append((tri, denom))
            for i in range(math.floor(min(v[0] for v in tri)/CELL), math.floor(max(v[0] for v in tri)/CELL)+1):
                for j in range(math.floor(min(v[2] for v in tri)/CELL), math.floor(max(v[2] for v in tri)/CELL)+1):
                    self.cells.setdefault((i,j),[]).append(index)
    def crossings(self, x, z):
        out=[]
        for i in self.cells.get((math.floor(x/CELL),math.floor(z/CELL)),()):
            (a,b,c),d=self.triangles[i]
            u=((b[2]-c[2])*(x-c[0])+(c[0]-b[0])*(z-c[2]))/d
            v=((c[2]-a[2])*(x-c[0])+(a[0]-c[0])*(z-c[2]))/d
            w=1-u-v
            if min(u,v,w)>=-1e-8:
                out.append((u*a[1]+v*b[1]+w*c[1],1 if d>0 else -1))
        return sorted(out)
    def heights(self,x,z):
        return [y for y,_ in self.crossings(x,z)]
    def inside(self,crossings,y):
        # Upward ray enters at a downward-facing triangle and exits at an
        # upward-facing triangle. Deduplicate same-edge coincidences.
        groups=[]
        for h,sign in crossings:
            if h>=y:break
            if groups and abs(h-groups[-1][0])<1e-6:groups[-1][1].add(sign)
            else:groups.append((h,{sign}))
        return sum(sum(signs) for _,signs in groups)>0


def support_at(indices,x,y,z,wood_indices=None, radius=BASE_RADIUS,embed=EMBED):
    """Base disk is sampled at center and two rings. All sampled points must
    contact the actual canopy and no cone point below the bounded embed."""
    base=y+embed; low=base-MAX_PENETRATION; hi=base-.001
    if y<MIN_HANG_HEIGHT:return None
    max_pen=0.; min_pen=math.inf
    samples=[(x,z)]+[(x+r*math.cos(2*math.pi*i/RING_SAMPLES),z+r*math.sin(2*math.pi*i/RING_SAMPLES)) for r in (radius/2,radius) for i in range(RING_SAMPLES)]
    for lod,idx in enumerate(indices):
        for a,b in samples:
            crossings=idx.crossings(a,b);h=[v for v,_ in crossings]
            if not h or h[0]<low-1e-8 or h[0]>hi+1e-8 or h[-1]<base+.001 or not idx.inside(crossings,base):return None
            # Conservative cylinder includes the entire taper of the longest
            # cone. No woody face in this sampled hanging volume below embed.
            if wood_indices:
                woody=wood_indices[lod]; wh=woody.crossings(a,b)
                if any(base-.45<=v<low for v,_ in wh) or woody.inside(wh,base-.45+1e-5) or woody.inside(wh,low-1e-5):return None
            max_pen=max(max_pen,base-h[0]);min_pen=min(min_pen,base-h[0])
    return min_pen,max_pen


def choose_anchor(indices,old,used,wood_indices=None,radius=BASE_RADIUS,embed=EMBED):
    x0,y0,z0=old;rad=math.hypot(x0,z0)
    # Deterministic centimetre grid, nearest prior xz preference and same
    # outer sector, but actual LOD0 underside determines y. Search within
    # the original root footprint, not an arbitrary rotated scene point.
    candidates=[]
    extent=math.ceil((rad+1.0)/.035)
    for i in range(-extent,extent+1):
        x=round(i*.035,3)
        for j in range(-extent,extent+1):
            z=round(j*.035,3)
            rr=math.hypot(x,z)
            if rr<.40*rad or x*x0+z*z0 < .65*rad*rr:continue
            if any(math.hypot(x-a[0],z-a[2])<.28 for a in used):continue
            candidates.append(((x-x0)**2+(z-z0)**2,x,z))
    candidates.sort()
    for _,x,z in candidates:
        h=indices[0].heights(x,z)
        if not h:continue
        y=round(h[0],4)
        fit=support_at(indices,x,y,z,wood_indices,radius,embed)
        if fit:return (x,round(y+embed,4),z,radius),fit
    return None


def f32(value):
    return struct.unpack("<f",struct.pack("<f",value))[0]


def parse_runtime():
    text=RUST.read_text(encoding="utf-8")
    shared=SHARED.read_text(encoding="utf-8")
    glob=GLOBAL.read_text(encoding="utf-8")
    table=shared.split("const TREES:",1)[1].split("\n];",1)[0]
    result={}
    for stem,r,lod0,anchors in re.findall(r'\(\s*"([^"\n]+)",\s*([0-9.]+),\s*(true|false),\s*&\[(.*?)\],?\s*\)',table,re.S):
        rows=[tuple(float(t.strip()) for t in entry.split(",") if t.strip()) for entry in re.findall(r'\[([^\[\]]*)\]',anchors)]
        assert all(len(row)==4 for row in rows),stem
        result[stem]=(float(r),lod0=="true",rows)
    assert list(result)==list(OLD),f"Runtime species changed: {result.keys()}"
    # Guard the data-to-real-cone contract and independent parent visibility;
    # local frost still controls its original child anchor.
    for code in ('#[path = "vegetation_icicle_anchors.rs"]','use tree_ice::TREES;',"Cone::new(tree_ice::ICE_CONE_RADIUS_M, 1.0)","Transform::from_xyz(a[0], a[1], a[2])","tree_ice::hanging_transform(Vec3::ZERO, a[3], length, 1.)","ChildOf(ice_support)","With<nature_lod::SnowDerived>","!support.lod0_only || tree.active.0 == 0",".before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)"):
        assert code in text,code
    for code in ("ICE_CONE_RADIUS_M: f32 = 0.060", "ICE_LENGTH_MIN_M: f32 = 0.22", "ICE_LENGTH_SPAN_M: f32 = 0.23", "base - Vec3::Y * h * 0.5", "radius / ICE_CONE_RADIUS_M", "Color::srgb(0.67, 0.85, 0.94)"):
        assert code in shared,code
    assert 'const TREES:' not in text and 'const TREES:' not in glob,"duplicate runtime table"
    for code in ('#[path = "vegetation_icicle_anchors.rs"]','anchors::TREES.iter()',"anchors::hanging_transform(","anchors::ICE_CONE_RADIUS_M", "VegetationFrostAttachment", "SnowCoverageMode::Opaque"):
        assert code in glob,code
    return result


def derive(stem,old,indices,wood):
    used=[];lod0_only=False
    for xyz in old:
        a=choose_anchor(indices,xyz,used,wood)
        if a is None:
            lod0_only=True
            a=choose_anchor(indices[:1],xyz,used,wood[:1])
            if a is None:
                for radius in (.039,.030,.025,.020,.015,.010):
                    for embed in (.020,.012,.008,.004):
                        a=choose_anchor(indices[:1],xyz,used,wood[:1],radius,embed)
                        if a is not None:break
                    if a is not None:break
        assert a is not None,f"No supported topology for {stem} {xyz}; do not invent an anchor"
        used.append(a[0])
    return lod0_only,used


def main():
    runtime=parse_runtime()
    old_misses=old_disk_failures=anchor_count=all_lod_count=lod0_count=0
    max_embed=0.; min_ground_clearance=math.inf
    for stem,(old_r,old) in OLD.items():
        meshes=[glb_triangles(stem,n) for n in range(3)]
        measured=[trunk_radius(m) for m in meshes]
        expected_radius=math.ceil(max(measured)*100-1e-9)/100.
        indices=[RayIndex(m) for m in meshes];wood=[RayIndex(m,woody=True) for m in meshes]
        expected_lod0,expected_anchors=derive(stem,old,indices,wood)
        r,lod0,anchors=runtime[stem]
        assert (r,lod0,anchors)==(expected_radius,expected_lod0,expected_anchors),(stem,r,lod0,anchors,expected_radius,expected_lod0,expected_anchors)
        for x,y,z in old:
            if not indices[0].heights(x,z):old_misses+=1
            if support_at(indices[:1],x,y,z,wood[:1]) is None:old_disk_failures+=1
        for anchor in anchors:
            x,base,z,rad=map(f32,anchor)
            # Runtime cone radius multiplication (float32) and exact stored
            # base position, not derived y+an arbitrary embed.
            rad=f32(f32(.060)*f32(rad/f32(.060)))
            use_indices=indices[:1] if lod0 else indices
            use_wood=wood[:1] if lod0 else wood
            result=support_at(use_indices,x,base,z,use_wood,rad,embed=0.)
            assert result is not None,(stem,anchor,"runtime f32 disk contact failed")
            min_pen,pen=result;max_embed=max(max_embed,pen)
            min_ground_clearance=min(min_ground_clearance,.90*(base-.45)-.025)
            assert min_pen>=.001-1e-7 and pen<=MAX_PENETRATION+1e-7
            if lod0:lod0_count+=1
            else:all_lod_count+=1
            anchor_count+=1
        print(f"{stem}: trunk radius old={old_r:.2f} measured={max(measured):.5f} runtime={r:.2f} "
              f"anchors={len(anchors)} supported_lods={'0' if lod0 else '0/1/2'}",flush=True)
    assert anchor_count==18 and all_lod_count==9 and lod0_count==9
    assert old_misses==10 and min_ground_clearance>0.
    print(f"E281_APPROVED_TREE_ANCHORS species={len(runtime)} source_glbs={len(runtime)*3} "
          f"anchors={anchor_count} all_lod={all_lod_count} lod0_only={lod0_count} "
          f"old_center_misses={old_misses} old_disk_failures={old_disk_failures} "
          f"max_embed_m={max_embed:.6f} min_ground_clearance_m={min_ground_clearance:.6f} "
          f"manifest_hashes=true runtime_table_exact=true no_sampled_wood_clip=true")

if __name__ == "__main__":
    main()
