"""Generate and validate E226 GLBs using Python 3.11+ and Node 22+.

python tools/models/lod_e226.py gelaendewagen feuerstock feuerzeug
python tools/models/lod_e226.py --check gelaendewagen
Only reads meshkit's tightly packed, translation-only art format.
"""
import argparse
import copy
import hashlib
import io
import json
import math
from pathlib import Path
import struct
import subprocess
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
ART = ROOT / "art"
# Arseny Kapoulkine, MIT. Build dependency only; no library in exported files.
URL = "https://registry.npmjs.org/meshoptimizer/-/meshoptimizer-1.0.1.tgz"
SHA = "b924093d1a961f10652ac28f02a927af250f2c1be5ef8555db4ef7688af31cad"


def optimizer():
    cache = Path(tempfile.gettempdir()) / f"meshoptimizer-{SHA}.tgz"
    data = cache.read_bytes() if cache.exists() else urllib.request.urlopen(URL, timeout=30).read()
    if hashlib.sha256(data).hexdigest() != SHA:
        raise ValueError(f"Bad meshoptimizer SHA256: {cache}")
    if not cache.exists():
        cache.write_bytes(data)
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        return archive.extractfile("package/meshopt_simplifier.js").read()


# Collapse across normal splits but preserve material seams. Process all
# materials of a joint together (e.g. the flint's continuous two-tone skin).
# A shared absolute error gives tiny details less budget than the silhouette.
SIMPLIFY = """
import {MeshoptSimplifier as s} from './optimizer.mjs';
import fs from 'node:fs';
await s.ready;
const b = fs.readFileSync(process.argv[2]), n = b.readUInt32LE(12);
const doc = JSON.parse(b.subarray(20,20+n));
function read(i) {
    const a = doc.accessors[i], v = doc.bufferViews[a.bufferView];
    const Type = a.type == 'SCALAR' ? Uint32Array : Float32Array;
    return new Type(b.buffer,b.byteOffset+n+28+v.byteOffset,v.byteLength/4);
}
const groups = doc.meshes.map(({primitives}) => {
    const pos = [], norm = [], idx = [], owner = [], start = [], seen = new Map(), protect = [];
    primitives.forEach((p,k) => {
        start.push(owner.length);
        for (const i of read(p.indices)) idx.push(i+start[k]);
        const ps = read(p.attributes.POSITION);
        for (let j=0;j<ps.length;j+=3) {
            const key = ps.subarray(j,j+3).join(',');
            const old = seen.get(key);
            if (old !== undefined && owner[old] !== k)
                protect[old] = protect[owner.length] = 2;
            seen.set(key,owner.length);
            owner.push(k);
        }
        for (const v of ps) pos.push(v);
        for (const v of read(p.attributes.NORMAL)) norm.push(v);
    });
    const I = new Uint32Array(idx), P = new Float32Array(pos), N = new Float32Array(norm);
    const locks = new Uint8Array(owner.length);
    locks.set(protect);
    const weight = s.getScale(P,3)*.008;
    return (error) => {
        let [out] = s.simplifyWithAttributes(I,P,3,N,3,[weight,weight,weight],locks,
            Math.min(12,I.length),error,['ErrorAbsolute','Permissive','Prune']);
        if (!out.length) [out] = s.simplifyWithAttributes(I,P,3,N,3,[weight,weight,weight],locks,
            Math.min(24,I.length),error,['ErrorAbsolute','Permissive']);
        const parts = primitives.map(()=>[]);
        for (let j=0;j<out.length;j+=3) {
            const k = owner[out[j]];
            for (let t=j;t<j+3;t++) {
                if (owner[out[t]] !== k) throw Error('material seam');
                parts[k].push(out[t]-start[k]);
            }
        }
        return parts;
    };
});
for (const budget of process.argv.slice(3).map(Number)) {
    let lo = 0, hi = 1, best;
    for (let step=0;step<18;step++) {
        const mid = (lo+hi)/2, result = groups.map(fn=>fn(mid));
        const count = result.flat().reduce((n,a)=>n+a.length/3,0);
        if (count > budget) lo = mid;
        else { hi = mid; best = result; }
    }
    if (!best) throw Error('budget unreachable');
    fs.writeFileSync(String(budget),JSON.stringify(best));
}
"""


def load(path):
    data = path.read_bytes()
    size, = struct.unpack_from("<I", data, 12)
    return json.loads(data[20:20+size]), data[28+size:]


def read(source, index):
    doc, data = source
    a = doc["accessors"][index]
    v = doc["bufferViews"][a["bufferView"]]
    fmt = {("VEC3", 5126): "<3f", ("SCALAR", 5125): "<I"}[a["type"], a["componentType"]]
    begin = v["byteOffset"]
    values = list(struct.iter_unpack(fmt, data[begin:begin+v["byteLength"]]))
    if len(values) != a["count"]:
        raise ValueError("Invalid accessor")
    return values


def geometry(a, b, c):
    x, y, z = (u-v for u, v in zip(b, a))
    i, j, k = (u-v for u, v in zip(c, a))
    return y*k-z*j, z*i-x*k, x*j-y*i


def encode(source, groups):
    doc, binary = copy.deepcopy(source[0]), bytearray()
    doc["accessors"], doc["bufferViews"] = [], []

    def put(values, index=False):
        data = b"".join(struct.pack("<I" if index else "<3f", *v) for v in values)
        view = len(doc["bufferViews"])
        doc["bufferViews"].append(dict(buffer=0, byteOffset=len(binary), byteLength=len(data),
                                       target=34963 if index else 34962))
        binary.extend(data)
        a = dict(bufferView=view, count=len(values), componentType=5125 if index else 5126,
                 type="SCALAR" if index else "VEC3")
        if not index:
            a.update(min=list(map(min, zip(*values))), max=list(map(max, zip(*values))))
        doc["accessors"].append(a)
        return view

    for mesh, parts in zip(doc["meshes"], groups, strict=True):
        kept = []
        # A collapsed thin shell can leave two coincident, opposite
        # triangles. Drop the pair instead of opening a one-sided flap.
        from collections import Counter
        counts = Counter()
        for p, indices in zip(mesh["primitives"], parts, strict=True):
            ps = read(source, p["attributes"]["POSITION"])
            for t in range(0, len(indices), 3):
                counts[tuple(sorted(ps[i] for i in indices[t:t+3]))] += 1
        for p, indices in zip(mesh["primitives"], parts, strict=True):
            ps, ns = (read(source, p["attributes"][k]) for k in ("POSITION", "NORMAL"))
            vertices, faces = {}, []
            for t in range(0, len(indices), 3):
                tri = indices[t:t+3]
                points = [ps[i] for i in tri]
                key = tuple(sorted(points))
                g = geometry(*points)
                if counts[key] > 1 or math.hypot(*g) == 0:
                    continue
                for i in tri:
                    normal = ns[i]
                    if sum(x*y for x,y in zip(normal,g)) <= 0:
                        normal = tuple(x/math.hypot(*g) for x in g)
                    faces.append((vertices.setdefault((ps[i], normal), len(vertices)),))
            if faces:
                pos, normals = zip(*vertices)
                p["attributes"] = dict(POSITION=put(pos), NORMAL=put(normals))
                p["indices"] = put(faces, True)
                kept.append(p)
        if not kept:
            raise ValueError(f"Empty mesh {mesh['name']}")
        mesh["primitives"] = kept
    doc["buffers"][0]["byteLength"] = len(binary)
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
    header += b" "*(-len(header) % 4)
    return (struct.pack("<4sIII4s", b"glTF", 2, 28+len(header)+len(binary), len(header), b"JSON")
            + header + struct.pack("<I4s", len(binary), b"BIN\0") + binary)

def check(source, path, budget):
    doc, data = load(path)
    for k in ("nodes", "materials", "scenes"):
        if source[0][k] != doc[k]:
            raise ValueError(f"{path}: changed {k}")
    count = draws = 0
    for mesh in doc["meshes"]:
        seen = set()
        for p in mesh["primitives"]:
            draws += 1
            ps, ns = (read((doc, data), p["attributes"][k]) for k in ("POSITION", "NORMAL"))
            idx = [i for i, in read((doc, data), p["indices"])]
            for j in range(0, len(idx), 3):
                tri = idx[j:j+3]
                key = tuple(sorted(ps[i] for i in tri))
                g = geometry(*(ps[i] for i in tri))
                if key in seen or not all(sum(x*y for x,y in zip(ns[i], g)) > 0 for i in tri):
                    raise ValueError(f"{path}: duplicate or invalid face in {mesh['name']}")
                seen.add(key)
                count += 1
    print(f"{path.name}: {count}/{budget} tris, {draws} primitives")
    if count > budget:
        raise ValueError("Exceeded triangle budget")



def audit(source, tolerance):
    """Report topology clues, including intentional openings and separate tools.

    A gap between component boxes proves separation. Overlapping boxes do
    not prove contact. Inspect seams and motion in Bevy before acceptance.
    """
    from collections import Counter
    doc, _ = source
    offsets = {}

    def walk(i, parent):
        node = doc["nodes"][i]
        here = tuple(x+y for x, y in zip(parent, node["translation"]))
        if "mesh" in node:
            offsets[node["mesh"]] = here
        for child in node.get("children", []):
            walk(child, here)

    for i in doc["scenes"][doc["scene"]]["nodes"]:
        walk(i, (0, 0, 0))

    parents = {}

    def root(x):
        parents.setdefault(x, x)
        while parents[x] != x:
            parents[x] = parents[parents[x]]
            x = parents[x]
        return x

    directed = Counter()
    faces = set()
    duplicates = 0
    for i, mesh in enumerate(doc["meshes"]):
        for p in mesh["primitives"]:
            positions = [tuple(round(x+y, 6) for x, y in zip(v, offsets[i]))
                         for v in read(source, p["attributes"]["POSITION"])]
            indices = read(source, p["indices"])
            for j in range(0, len(indices), 3):
                tri = [positions[k] for k, in indices[j:j+3]]
                key = tuple(sorted(tri))
                duplicates += key in faces
                faces.add(key)
                for a, b in zip(tri, tri[1:]+tri[:1]):
                    directed[a, b] += 1
                    parents[root(a)] = root(b)

    boundary = sum(math.dist(a, b) for a, b in directed
                   if directed[a, b] == 1 and (b, a) not in directed)
    winding = sum(n > 1 and (b, a) not in directed for (a, b), n in directed.items())
    points = {}
    for q in parents:
        points.setdefault(root(q), []).append(q)
    boxes = [(k, [(min(axis), max(axis)) for axis in zip(*group)])
             for k, group in points.items()]
    for i, (k, box) in enumerate(boxes):
        for other, bounds in boxes[:i]:
            if all(a <= d+tolerance and c <= b+tolerance
                   for (a, b), (c, d) in zip(box, bounds)):
                parents[root(k)] = root(other)
    groups = len({root(k) for k in points})
    print(f"  boundary {boundary:.4f} m, winding suspects {winding}, "
          f"overlaid triangles {duplicates}, disjoint box groups {groups}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", nargs="+", choices=sorted(p.stem for p in ART.rglob("*.glb")))
    parser.add_argument("--out", type=Path, default=ROOT / "assets/models/e226")
    parser.add_argument("--check", action="store_true", help="Only validate existing files")
    parser.add_argument("--audit", action="store_true", help="Compare topology indicators to art")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        if not args.check:
            args.out.mkdir(parents=True, exist_ok=True)
            (work / "optimizer.mjs").write_bytes(optimizer())
            (work / "reduce.mjs").write_text(SIMPLIFY, encoding="utf-8")
        for model in args.models:
            path, = ART.rglob(model+".glb")
            source = load(path)
            limits = (15000, 4000, 1000) if "werkzeuge" in path.parts else (45000, 12000, 3000)
            gap = .0008 if "werkzeuge" in path.parts else .008
            if args.audit:
                print(path.name)
                audit(source, gap)
            if not args.check:
                subprocess.run(["node", "reduce.mjs", path, *map(str, limits)], cwd=tmp, check=True)
            for level, budget in enumerate(limits):
                target = args.out / f"{model}_lod{level}.glb"
                if not args.check:
                    target.write_bytes(encode(source, json.loads((work / str(budget)).read_bytes())))
                check(source, target, budget)
                if args.audit:
                    audit(load(target), gap)


if __name__ == "__main__":
    main()
