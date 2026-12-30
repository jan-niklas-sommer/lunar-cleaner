"""Lightweight independent GLB integrity check for the E331 resident delivery.

Uses the Python standard library only. Does not replace skinned motion/contact
and native quality review in bewohnerpruefung.py and E331/E339.
"""
import hashlib
import json
import math
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parent
COMPONENTS = {5120: 'b', 5121: 'B', 5122: 'h', 5123: 'H', 5125: 'I', 5126: 'f'}
COLS = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def load(rec):
    path = ROOT / rec['datei']
    blob = path.read_bytes()
    require(struct.unpack_from('<4sII', blob) == (b'glTF', 2, len(blob)), path)
    require(hashlib.sha256(blob).hexdigest() == rec['sha256'], f'{path}: manifest hash')
    require(len(blob) == rec['bytes'], f'{path}: manifest size')
    length, kind = struct.unpack_from('<I4s', blob, 12)
    require(kind == b'JSON', f'{path}: JSON chunk')
    doc = json.loads(blob[20:20+length])
    length_bin, kind = struct.unpack_from('<I4s', blob, 20+length)
    require(kind == b'BIN\0' and 28+length+length_bin == len(blob), f'{path}: BIN chunk')
    binary = memoryview(blob)[28+length:]
    require(all('uri' not in x for x in doc.get('buffers', [])), f'{path}: external buffer')
    require(all('uri' not in x and 'bufferView' in x for x in doc.get('images', [])), f'{path}: external image')
    return doc, binary, len(blob)


def accessor(doc, binary, index):
    a = doc['accessors'][index]
    view = doc['bufferViews'][a['bufferView']]
    fmt = struct.Struct('<' + COMPONENTS[a['componentType']] * COLS[a['type']])
    stride = view.get('byteStride', fmt.size)
    off = view.get('byteOffset', 0) + a.get('byteOffset', 0)
    end = off + (a['count'] - 1) * stride + fmt.size
    require(end <= min(len(binary), view.get('byteOffset', 0) + view['byteLength']), f'accessor {index}: outside view')
    return (fmt.unpack_from(binary, off + j * stride) for j in range(a['count']))


def check():
    manifest = json.loads((ROOT / 'bewohner.json').read_text(encoding='utf-8'))
    require(set(manifest['modelle']) == {'holzhacker', 'anglerin', 'koechin', 'nachbar'}, 'four actual residents required')
    base, n, clips, total = None, 0, 0, 0
    for model, entry in tuple(manifest['modelle'].items()) + tuple(manifest['requisiten'].items()):
        lod_counts = []
        for rec in entry['lod']:
            d, binary, size = load(rec)
            n += 1
            total += size
            read = lambda index: accessor(d, binary, index)
            prim = [q for mm in d['meshes'] for q in mm['primitives']]
            tris = sum(d['accessors'][q['indices']]['count'] // 3 for q in prim)
            require(tris == rec['dreiecke'], f'{model}: triangle count')
            lod_counts.append(tris)
            require(all(math.isfinite(x) for q in prim for row in read(q['attributes']['POSITION']) for x in row), f'{model}: invalid position')
            if 'clips' in entry:
                skin = d['skins'][0]
                j = len(skin['joints'])
                require(j == rec['gelenke'] == 51, f'{model}: joint count')
                require(d['accessors'][skin['inverseBindMatrices']]['count'] == j, f'{model}: bind count')
                names = tuple(d['nodes'][x]['name'] for x in skin['joints'])
                if base is None:
                    base = names
                require(names == base, f'{model}: joint order differs')
                require({'Griff_R', 'Griff_L'} <= {x.get('name') for x in d['nodes']}, f'{model}: grip node missing')
                require({x['name'] for x in d['animations']} == set(entry['clips']), f'{model}: clips differ')
                clips += len(d['animations'])
                for q in prim:
                    at = q['attributes']
                    require(all(0 <= x < j for row in read(at['JOINTS_0']) for x in row), f'{model}: invalid skin joint')
                    require(all(all(math.isfinite(x) and x >= 0 for x in row) and abs(sum(row)-1) <= 1e-4 for row in read(at['WEIGHTS_0'])), f'{model}: invalid skin weights')
                for a in d['animations']:
                    ends = []
                    for sampler in a['samplers']:
                        ts = [row[0] for row in read(sampler['input'])]
                        require(all(math.isfinite(x) for x in ts) and all(x < y for x, y in zip(ts, ts[1:])), f'{model}/{a["name"]}: invalid timestamps')
                        require(all(math.isfinite(x) for row in read(sampler['output']) for x in row), f'{model}/{a["name"]}: invalid sample')
                        ends.append(ts[-1])
                    require(abs(max(ends)-entry['clips'][a['name']]['sekunden']) <= 1e-3, f'{model}/{a["name"]}: duration')
            print(f'{rec["datei"]}: {tris} triangles; {len(d.get("animations", []))} clips; {len(d.get("images", []))} embedded images; hash/length/structure valid')
        require(all(a > b for a, b in zip(lod_counts, lod_counts[1:])), f'{model}: non-reducing LOD count')
    print(f'PASS: {n} GLBs, {clips} actual animation sets, {total} bytes. Shared 51 joints across all 12 residents; manifest/LOD closure verified.')


if __name__ == '__main__':
    check()
