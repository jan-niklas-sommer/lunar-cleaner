"""Audit the staged forest art. Python 3.11+, NumPy. Optional FOREST_PROOF stdout."""
import csv

import math
from pathlib import Path
import re
import struct
import sys
from collections import Counter, defaultdict

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
import forest_preview_assets as stage

OUT = ROOT / "docs/abnahme/E259"


def layout_paths():
    src = (ROOT / 'src/forest_planet/preview_layout.rs').read_text(encoding='utf8')
    paths = set()

    def add(stem, lod, pair=True):
        for suffix in ('', '_frost') if pair else ('',):
            paths.add(f'forest/claude/{stem}{suffix}_lod{lod}.glb')

    for i, stem in enumerate(re.findall(r'model: "([^"]+)"', src)):
        add(stem, int(i > 4), i != 0)
    for stem in re.findall(r'\("((?:supply|robots)/[^"]+)"', src):
        add('infrastructure/' + stem, 1, False)
    details = src.split('let details:')[1].split('];')[0]
    for stem, x in re.findall(r'\("([^"]+)", ([-.\d]+)', details):
        add('villages/details/' + stem, int(float(x) > 40))
    for stem in ('steg', 'ruderboot'):
        add('villages/details/' + stem, 0)
    nature = set(re.findall(r'"((?:conifers|trees|fungi|groundcover|rocks-deadwood|shrub-flower)/[^"]+)"', src))
    for stem in nature:
        for lod in range(3):
            paths.add(f'forest/nature/{stem}_lod{lod}.glb')
    return paths


def values(doc, binary, index):
    a = doc['accessors'][index]
    v = doc['bufferViews'][a['bufferView']]
    dtype = np.dtype({5121:'u1', 5123:'<u2', 5125:'<u4', 5126:'<f4'}[a['componentType']])
    width = {'VEC3':3, 'VEC2':2, 'SCALAR':1}[a['type']]
    start = v.get('byteOffset', 0) + a.get('byteOffset', 0)
    return np.ndarray((a['count'], width), dtype, binary, start,
                      (v.get('byteStride', width*dtype.itemsize), dtype.itemsize))


def metrics(doc, binary, prim):
    attrs = prim['attributes']
    pos = values(doc, binary, attrs['POSITION'])
    ix = values(doc, binary, prim['indices']).reshape(-1, 3) if 'indices' in prim else np.arange(len(pos)).reshape(-1, 3)
    if 'TEXCOORD_0' not in attrs:
        return np.array([len(ix), 0, 0, 0, 0, 0], float)
    def edges(v):
        a,b,c = v[ix].astype(float).transpose(1,0,2)
        return b-a,c-a
    x,y = edges(pos)
    u,v = edges(values(doc, binary, attrs['TEXCOORD_0']))
    def dot(i,j):
        return np.einsum('ij,ij->i', i,j)
    area = np.linalg.norm(np.cross(x,y), axis=1)
    uv = np.abs(u[:,0]*v[:,1]-u[:,1]*v[:,0])
    valid = area > 1e-10
    # Trace(J^T J) / |det J| = aspect + 1/aspect, independent of UV rotation.
    trace = dot(x,x)*dot(v,v)+dot(y,y)*dot(u,u)-2*dot(x,y)*dot(u,v)
    stretched = trace > 4.25*uv*area
    return np.array([len(ix), len(ix), area[valid].sum(), uv[valid].sum(),
                     area[valid & stretched].sum(), area[valid & (uv < 1e-12)].sum()])


def material(doc, m, source, files):
    p = m.get('pbrMetallicRoughness', {})
    maps = {}
    resolution = None
    for role, key, suffix in [('C','baseColorTexture','basecolor'),('N','normalTexture','normal'),
                              ('AO','occlusionTexture','orm'),('MR','metallicRoughnessTexture','orm'),
                              ('E','emissiveTexture','emissive')]:
        info = p.get(key, m.get(key))
        if not info:
            continue
        if info.get('texCoord', 0) != 0:
            raise ValueError(f'Additional UV channel: {source}')
        texture = doc['textures'][info['index']]
        uri = doc['images'][texture['source']]['uri']
        path = (ROOT / source).parent.joinpath(uri).resolve().relative_to(ROOT).as_posix()
        if path not in files or not path.endswith(('_basecolor.png','_emissive.png') if role=='E' else '_'+suffix+'.png'):
            raise ValueError(f'{role}: {source} {path}')
        with (ROOT / path).open('rb') as f:
            w,h = struct.unpack_from('>II', f.read(24),16)
        if w != h or w not in (512,1024):
            raise ValueError(f'No mip preparation: {path}')
        maps[role] = f'{Path(uri).stem}@{w}'
        if role == 'C':
            resolution = w
    return (m.get('name','-'), ','.join(k+'='+v for k,v in maps.items()) or '-',
            ','.join(map(str,p.get('baseColorFactor',[1]*4))), p.get('roughnessFactor',1),
            p.get('metallicFactor',1), m.get('alphaMode','OPAQUE'),
            ','.join(map(str,m.get('emissiveFactor',[0]*3)))), resolution


def main():
    files = {f.relative_to(ROOT).as_posix() for prefix in stage.ROOTS for f in (ROOT / prefix).rglob('*')
             if f.is_file() and stage.selected(f.relative_to(ROOT).as_posix())}
    available = {stage.runtime_path(s):s for s in files if s.endswith('.glb')}
    candidates = layout_paths()
    actual = set()
    if len(sys.argv)>1:
        actual = set(re.findall(r'FOREST_MATERIAL_MODEL path=(\S+)',Path(sys.argv[1]).read_text(encoding='utf8', errors='replace')))
        if not actual or actual - candidates:
            raise ValueError(f'Check native trace {actual - candidates}')
    if candidates - available.keys():
        raise ValueError(candidates - available.keys())
    print('Layout',len(candidates),'pack',len(available),'trace',len(actual))
    rows = []
    for path,source in sorted(available.items()):
        blob = (ROOT/source).read_bytes()
        doc = stage.glb_document(blob,source)
        if set(stage.glb_dependencies(blob,source)) - files:
            raise ValueError(source)
        binary = memoryview(blob)[28+struct.unpack_from('<I',blob,12)[0]:]
        groups = defaultdict(lambda:np.zeros(6))
        for mesh in doc['meshes']:
            for prim in mesh['primitives']:
                groups[(prim.get('material'), 'COLOR_0' in prim['attributes'], 'TANGENT' in prim['attributes'])] += metrics(doc,binary,prim)
        status = 'trace' if path in actual else 'layout' if path in candidates else 'reserve'
        for (mid,colors,tangent),(n,tex,a,b,stretch,flat) in groups.items():
            m = doc['materials'][mid] if mid is not None else {}
            fields,res = material(doc,m,source,files)
            if fields[1]!='-' and tex!=n:
                raise ValueError(f'Missing UV {source}')
            source_type = 'maps' if fields[1]!='-' else 'vertex' if colors else 'factor'
            rows.append((source, status, *fields, source_type, int(n), int(tex), int(tangent),
                         round(res*math.sqrt(b/a),1) if res and a else '-',
                         round(100*stretch/a,2) if a else '-',round(100*flat/a,2) if a else '-'))
    print(Counter((r[1],r[9]) for r in rows))
    OUT.mkdir(parents=True, exist_ok=True)
    with (OUT/'materials.tsv').open('w', encoding='utf8', newline='') as f:
        writer=csv.writer(f, delimiter='\t', lineterminator='\n')
        writer.writerow('GLB status material maps RGBA rough metallic alpha emissive source triangles UVtriangles tangent px/m stretch4_pct flat_pct'.split())
        writer.writerows(rows)


if __name__ == '__main__':
    main()
