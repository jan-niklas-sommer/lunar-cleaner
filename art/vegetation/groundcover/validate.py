#!/usr/bin/env python3
"""Validate emitted GLB geometry independently of the authoring mesh helper."""
from collections import Counter
from pathlib import Path
import hashlib
import json
import math
import struct

HERE = Path(__file__).resolve().parent
EPS = 2e-6


def require(condition, message):
    if not condition:
        raise ValueError(message)


def close(a, b):
    return abs(a - b) <= EPS


def validate(row):
    path = HERE / row['path']
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == row['sha256'], 'hash mismatch')
    require(struct.unpack_from('<4sII', raw) == (b'glTF', 2, len(raw)), 'bad GLB header')
    size, tag = struct.unpack_from('<I4s', raw, 12)
    require(tag == b'JSON', 'bad JSON chunk')
    doc = json.loads(raw[20:20+size])
    off = 20+size
    n, tag = struct.unpack_from('<I4s', raw, off)
    require(tag == b'BIN\0' and off+8+n == len(raw), 'bad BIN chunk')
    data = raw[off+8:]
    roots = doc['scenes'][doc.get('scene', 0)]['nodes']
    require(len(roots) == 1, 'root count')
    ground = doc['nodes'][roots[0]]
    require(ground['name'] == 'Ground' and ground.get('translation', [0,0,0]) == [0,0,0], 'anchor')
    for node in doc['nodes']:
        require(node.get('translation', [0,0,0]) == [0,0,0] and not any(k in node for k in ('rotation','scale','matrix')), 'unexpected transform')

    def read(index):
        a = doc['accessors'][index]
        v = doc['bufferViews'][a['bufferView']]
        start = v.get('byteOffset', 0) + a.get('byteOffset', 0)
        fmt = {5126:'<3f', 5125:'<I'}[a['componentType']]
        length = struct.calcsize(fmt)
        stride = v.get('byteStride', length)
        require(start+(a['count']-1)*stride+length <= len(data), 'buffer overflow')
        return [struct.unpack_from(fmt, data, start+i*stride) for i in range(a['count'])]

    pts = []
    faces = set()
    edges = Counter()
    mats = set()
    for mesh in doc['meshes']:
        for p in mesh['primitives']:
            require(p.get('mode',4) == 4, 'triangle mode')
            v = read(p['attributes']['POSITION'])
            normals = read(p['attributes']['NORMAL'])
            idx = [x[0] for x in read(p['indices'])]
            pts.extend(v)
            mats.add(doc['materials'][p['material']]['name'])
            require(len(idx)%3 == 0 and len(v)==len(normals) and all(0<=i<len(v) for i in idx), 'index array')
            require(all(math.isfinite(x) for q in v+normals for x in q), 'nonfinite geometry')
            require(all(abs(math.sqrt(sum(x*x for x in q))-1) < 1e-4 for q in normals), 'nonunit normals')
            for i in range(0,len(idx),3):
                tri = tuple(tuple(round(x,7) for x in v[j]) for j in idx[i:i+3])
                require(len(set(tri))==3,'collapsed triangle')
                a,b,c = tri
                u = tuple(b[k]-a[k] for k in range(3)); w = tuple(c[k]-a[k] for k in range(3))
                cross = (u[1]*w[2]-u[2]*w[1],u[2]*w[0]-u[0]*w[2],u[0]*w[1]-u[1]*w[0])
                require(sum(x*x for x in cross)>1e-22,'zero area')
                key = tuple(sorted(tri))
                require(key not in faces,'duplicate triangle')
                faces.add(key)
                for x,y in ((a,b),(b,c),(c,a)):
                    edges[x,y] += 1
    require(all(v==1 and edges[y,x]==1 for (x,y),v in edges.items()), 'nonmanifold or inconsistent edge winding')
    require(len(faces)==row['triangles'], 'triangle count mismatch')
    require(sorted(mats)==row['materials'], 'material mismatch')
    mn = [min(x[k] for x in pts) for k in range(3)]
    mx = [max(x[k] for x in pts) for k in range(3)]
    radius=max(math.hypot(x[0],x[2]) for x in pts)
    require(all(close(a,b) for a,b in zip(mn,row['bounds_min_m'])) and all(close(a,b) for a,b in zip(mx,row['bounds_max_m'])), 'bounds mismatch')
    require(close(mx[1],row['height_m']) and close(radius,row['footprint_radius_m']), 'height/radius mismatch')
    require(mn[1]<=EPS and mx[1]>0, 'ground contact')
    print(f"PASS {row['path']}: {len(faces)} triangles, {len(edges)//2} welded edges")


def main():
    manifest=json.loads((HERE/'manifest.json').read_text())
    for model in manifest['models']:
        lods=model['lods']
        require([x['lod'] for x in lods]==[0,1,2],'LOD sequence')
        require(lods[0]['triangles']>lods[1]['triangles']>lods[2]['triangles'],'LOD reductions')
        for row in lods:
            for field in ('height_m','footprint_radius_m'):
                require(close(row[field],lods[0][field]),'LOD scale change')
            require(close(row['bounds_min_m'][1],lods[0]['bounds_min_m'][1]),'LOD root change')
            validate(row)
    print(f"PASS {len(manifest['models'])} candidates, {sum(len(m['lods']) for m in manifest['models'])} GLBs")


if __name__ == '__main__':
    main()
