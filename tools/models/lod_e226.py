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
import {basename} from 'node:path';
import fs from 'node:fs';
await s.ready;
const b = fs.readFileSync(process.argv[2]), n = b.readUInt32LE(12);
const doc = JSON.parse(b.subarray(20,20+n));
function read(i) {
    const a = doc.accessors[i], v = doc.bufferViews[a.bufferView];
    const Type = a.type == 'SCALAR' ? Uint32Array : Float32Array;
    return new Type(b.buffer,b.byteOffset+n+28+v.byteOffset,v.byteLength/4);
}
const rover = basename(process.argv[2]) === 'gelaendewagen.glb';
function roverDetails(name, primitives, owner, seen, I, P) {
    // Reserve extreme corners of long structural members. Without this a
    // roof rack can collapse to a line before its cargo gets simplified.
    const parent = owner.map((_,i)=>i);
    function root(i) {
        while (parent[i] !== i) {parent[i] = parent[parent[i]]; i = parent[i];}
        return i;
    }
    for (let i=0;i<P.length;i+=3)
        parent[i/3] = seen.get(P.subarray(i,i+3).join(','));
    for (let i=0;i<I.length;i+=3) {
        parent[root(I[i])] = root(I[i+1]);
        parent[root(I[i+2])] = root(I[i+1]);
    }
    const shells = new Map();
    for (let i=0;i<owner.length;i++) {
        const r = root(i);
        if (!shells.has(r)) shells.set(r,[]);
        shells.get(r).push(i);
    }
    const corners = [], detail = new Set(), distant = new Set();
    for (const shell of shells.values()) {
        const axes = [0,1,2].map(a=>shell.map(i=>P[3*i+a]));
        const extent = axes.map(axis=>axis.reduce((a,b)=>Math.max(a,b))-axis.reduce((a,b)=>Math.min(a,b)));
        const size = Math.max(...extent);
        const low = axes.map(axis=>axis.reduce((a,b)=>Math.min(a,b)));
        if (name==='Joint_Chassis') {
            // Cull whole shells: can handles and lids; in the far view also
            // interior fittings, ladder hardware and small lamp inserts.
            if (low[1] > 2.77) detail.add(root(shell[0]));
            if ((low[0]>.55 && low[1]>1.4 && low[2]>1.8) ||
                (low[1]>2.52 && low[2]<-.3 && size<.2) ||
                ['Cabin','Seat'].includes(doc.materials[primitives[owner[shell[0]]].material].name) ||
                low[1]>.8 && low[1]<2 && Math.max(...axes[1])<2 && low[2]>-.7 && Math.max(...axes[2])<2.1 && extent[0]<1.7 && low[0]>-.8 && Math.max(...axes[0])<.8)
                distant.add(root(shell[0]));
        }
        if (name.startsWith('Joint_Wheel') && size>.85) {
            for (const sign of [-1,1]) {
                const bottom = shell.filter(i=>P[i*3]*sign>=0).sort((a,b)=>P[a*3+1]-P[b*3+1]);
                corners.push([Infinity,bottom.slice(0,1)]);
            }
        }
        // Mounts of spare, roof lights, rack, headrests and antenna.
        const support = name==='Joint_Chassis' && (
            (Math.abs(extent[0]-.30)<.001 && low[2]>2.16) ||
            (low[1]>2.54 && extent[0]>1) ||
            (Math.abs(extent[1]-.20)<.001 && extent[0]<.05) ||
            (Math.abs(extent[1]-.12)<.02 && extent[0]<.025) ||
            (extent[1]>1.4 && extent[0]<.045) ||
            (low[1]>2.42 && size>1.8)
        );
        if (support && shell.length<=60) corners.push([Infinity,shell]);
        if (support && size>1.8) {
            for (const z of [-.28,-.02,.58,1.18,1.62,1.86]) for (const x of [-.77,.77]) {
                const d=i=>(P[3*i]-x)**2+(P[3*i+2]-z)**2;
                corners.push([Infinity,shell.toSorted((a,b)=>d(a)-d(b)).slice(0,3)]);
            }
        }
        if (!support && Math.min(...extent) > size*.45) continue;
        const keep = [];
        for (let d=0;d<8;d++) {
            const sign = [0,1,2].map(a=>((d>>a)&1?1:-1)/(extent[a] || 1));
            const dot = i=>sign[0]*P[3*i]+sign[1]*P[3*i+1]+sign[2]*P[3*i+2];
            keep.push(shell.reduce((a,b)=>dot(a)>dot(b)?a:b));
        }
        corners.push([support?Infinity:size,keep]);
    }
    return {corners, detail, distant, root};
}
// Preserve continuous tubes where an edge collapse would erase the
// moving joint. Sample the source rings of meshkit.Model.tube directly.
function tubes(indices, n, length, stride, sides) {
    const out = [], pitch = 6*n*length;
    if (indices.length%pitch) throw Error('unexpected tube layout');
    for (let base=0;base<indices.length;base+=pitch) {
        const ring = (row,k)=>indices[base + 6*(n*Math.max(row-1,0) + Math.floor(k*n/sides)) + (row?5:0)];
        for (let k=0;k<sides;k++) {
            const l=(k+1)%sides;
            for (let i=0;i<length-1;i+=stride) {
                const j=Math.min(i+stride,length-1);
                out.push(ring(i,k),ring(i,l),ring(j,l),ring(i,k),ring(j,l),ring(j,k));
            }
        }
        // Reuse the split, flat normals on the cap rims.
        for (const end of [0,1]) {
            const cap = base+pitch-6*n+3*n*end;
            const edge = k=>indices[cap+3*Math.floor(k*n/sides)+(end?1:2)];
            for (let k=1;k+1<sides;k++)
                out.push(edge(0),edge(end?k:k+1),edge(end?k+1:k));
        }
    }
    return [out];
}
const groups = doc.meshes.map(({name,primitives}) => {
    const pos = [], norm = [], idx = [], owner = [], start = [], seen = new Map(), protect = [];
    primitives.forEach((p,k) => {
        start.push(owner.length);
        const ps = read(p.attributes.POSITION);
        const indices = read(p.indices);
        // The lighter trim is an annulus. Its loft has two inward-facing
        // cap fans buried inside the casing. Reverse only those source faces.
        const trim = basename(process.argv[2]) === 'feuerzeug.glb' &&
                     doc.materials[p.material].name === 'Brass';
        for (let j=0;j<indices.length;j+=3) {
            const tri = indices.subarray(j,j+3);
            if (trim && tri.some(i=>Math.hypot(ps[3*i],ps[3*i+2]) < 1e-6 &&
                [-.0446,-.0412].some(y=>Math.abs(ps[3*i+1]-y)<1e-6))) {
                idx.push(tri[0]+start[k],tri[2]+start[k],tri[1]+start[k]);
                continue;
            }
            for (const i of tri) idx.push(i+start[k]);
        }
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
    const partsToKeep = rover && roverDetails(name, primitives, owner, seen, I, P);
    const flags = ['ErrorAbsolute','Permissive'];
    if (!rover) flags.push('Prune');
    const weight = s.getScale(P,3)*.008;
    return (error, budget) => {
        if (name==='Joint_Spring')
            return tubes(I,8,111, budget===15000?2:budget===4000?3:5, budget===15000?6:3);
        if (name==='Joint_Arcs' && basename(process.argv[2])==='plasmawerfer.glb')
            return tubes(I,6,9, budget===15000?1:budget===4000?4:8, budget===15000?6:3);
        if (rover) {
            locks.fill(0);
            locks.set(protect);
            for (const [size,keep] of partsToKeep.corners)
                if (size>error*4) for (const i of keep) locks[i] |= 1;
        }
        let [out] = s.simplifyWithAttributes(I,P,3,N,3,[weight,weight,weight],locks,
            Math.min(12,I.length),error,flags);
        // Tiny joints may collapse to nothing or to two coincident,
        // opposite triangles that the exporter must discard together.
        if (!rover && out.length<36) [out] = s.simplifyWithAttributes(I,P,3,N,3,[weight,weight,weight],locks,
            Math.min(36,I.length),error,['ErrorAbsolute','Permissive']);
        const parts = primitives.map(()=>[]);
        for (let j=0;j<out.length;j+=3) {
            if (rover) {
                const {root, detail, distant} = partsToKeep;
                const shell = root(out[j]);
                if ((budget<=12000 && detail.has(shell)) || (budget===3000 && distant.has(shell))) continue;
            }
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
        const mid = (lo+hi)/2, result = groups.map(fn=>fn(mid,budget));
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


def encode(source, groups, far_rover=False):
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
            if far_rover and mesh["name"].startswith("Joint_Wheel"):
                # Merge tread and carcass at the original 0.48 m rolling radius.
                for i, (x, y, z) in enumerate(ps):
                    radius = math.hypot(y, z)
                    if .43 < radius < .45:
                        ps[i] = (x, y*.48/radius, z*.48/radius)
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
        # Bevy names primitive children after the mesh. Joint_* must only
        # match the parent node, or suspension and spin run twice.
        if mesh["name"].startswith("Joint_"):
            mesh["name"] = "Surface_" + mesh["name"]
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
        if mesh["name"].startswith("Joint_"):
            raise ValueError(f"{path}: mesh shadows joint {mesh['name']}")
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
                    parts = json.loads((work / str(budget)).read_bytes())
                    target.write_bytes(encode(source, parts, model == "gelaendewagen" and level == 2))
                check(source, target, budget)
                if args.audit:
                    audit(load(target), gap)


if __name__ == "__main__":
    main()
