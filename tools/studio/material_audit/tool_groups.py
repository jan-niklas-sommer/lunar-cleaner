"""Audit Scene(0) for the factor-only E226 tools and player gloves.

One row per used GLB material index. Each label suffix belongs to exactly one
row per file. No GPU or visibility claim is inferred from this static audit.
"""
import argparse
from collections import defaultdict
import csv
import math
from pathlib import Path
import struct

from runtime import scene_meshes
from texture_contract import ROOT, stage

OUT = ROOT / 'docs/abnahme/E259/tool-groups.tsv'
BILATERAL = {'feuerstock', 'doppel_unkrautbrenner', 'flammenwerfer',
             'grosser_flammenwerfer', 'lava_gun', 'lavawerfer', 'plasmagewehr', 'plasmawerfer'}
FINGERS = {f'Joint_Finger_{i}{tip}' for i in range(1, 5) for tip in ('', '_Tip')}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def vector(values):
    return ','.join(format(v, '.9g') for v in values)


def rig(doc, source):
    """Match mount.rs including the left emitter, strike, dial and four fingertip pairs."""
    meshes = scene_meshes(doc, source)
    model = Path(source).stem.removesuffix('_lod0')
    hand = model in ('hand_l', 'hand_r')
    if hand:
        required = {'Grip_' + model[-1].upper()} | FINGERS
    else:
        required = {'Grip_R', 'Effect', 'Nozzle', 'NozzlePivot'}
        if model in BILATERAL:
            required.add('Grip_L')
        if model == 'doppel_unkrautbrenner':
            required.update(('Effect_L', 'Nozzle_L'))
        if model == 'feuerstock':
            required.add('Joint_Strike')
        if model == 'feuerzeug':
            required.add('Joint_Dial')

    anchors, owners, active = {}, {}, set()
    pending = [(i, (0., 0., 0.)) for i in doc['scenes'][0]['nodes']]
    while pending:
        i, parent = pending.pop()
        active.add(i)
        node = doc['nodes'][i]
        name = node.get('name', '')
        offset = node.get('translation', (0., 0., 0.))
        require(len(offset) == 3 and all(map(math.isfinite, offset)), f'Bad translation at node {i}')
        # Only the hand articulation rotates. Its joint labels suffice here.
        require('matrix' not in node and 'scale' not in node and
                ('rotation' not in node or hand and name.startswith('Joint_')),
                f'Unexpected rig transform at {name}')
        if 'rotation' in node:
            q = node['rotation']
            require(len(q) == 4 and abs(sum(v*v for v in q)-1) < 1e-5, f'Invalid rotation {name}')
        point = tuple(a + b for a, b in zip(parent, offset))
        pending.extend((child, point) for child in node.get('children', []))
        if name.startswith(('Grip_', 'Effect', 'Nozzle', 'Joint_')):
            require(name not in anchors, f'Duplicate anchor {name}')
            anchors[name] = point
        if 'mesh' in node:
            require(node['mesh'] not in owners, 'Unexpected mesh instance sharing')
            owners[node['mesh']] = i
    require(not required - anchors.keys(), f'Missing anchors {sorted(required - anchors.keys())}')
    if hand:
        require({n for n in anchors if n.startswith('Joint_Finger_')} == FINGERS, 'Finger set')
        bindings = doc.get('skins', [])
        require(len(bindings) == 4 and len({j for skin in bindings for j in skin['joints']}) == 8,
                'Expected four distinct finger tip bindings')
    else:
        require(anchors['Nozzle'] == anchors['NozzlePivot'] == anchors['Effect'], 'Detached emitter')
        require(anchors['Effect'] != anchors['Grip_R'], 'Collapsed emitter')
        if model == 'doppel_unkrautbrenner':
            require(anchors['Effect_L'] == anchors['Nozzle_L'] != anchors['Effect'], 'Left emitter')
    summary = '|'.join(k if k.startswith('Joint_') else f'{k}={vector(v)}'
                       for k, v in sorted(anchors.items()))
    return [(i, owners[i]) for i in meshes], active, summary


def accessor(doc, data, index, shape, component, fmt):
    """Validate packed accessors in this export, failing on a changed data layout."""
    require(0 <= index < len(doc['accessors']), 'Invalid accessor index')
    a = doc['accessors'][index]
    require((a['type'], a['componentType']) == (shape, component) and
            'sparse' not in a and not a.get('normalized'), f'Bad accessor {index}')
    require(0 <= a['bufferView'] < len(doc['bufferViews']), 'Invalid buffer view index')
    view = doc['bufferViews'][a['bufferView']]
    size = struct.calcsize(fmt)
    offset = a.get('byteOffset', 0)
    base = view.get('byteOffset', 0)
    end = offset + a['count'] * size
    require(view['buffer'] == 0 and view.get('byteStride', size) == size and
            base >= 0 and 0 <= offset < end <= view['byteLength'] <= len(data) - base,
            f'Out of bounds accessor {index}')
    return data[base + offset:base + end]


def geometry(doc, data, prim, node, active):
    attrs = prim['attributes']
    skin = node.get('skin')
    expected = {'POSITION', 'NORMAL'}
    if skin is not None:
        expected.update(('JOINTS_0', 'WEIGHTS_0'))
    require(set(attrs) == expected, f'Review changed vertex attributes {sorted(attrs)}')
    require(prim.get('mode', 4) == 4, 'Expected indexed triangles')
    pos = accessor(doc, data, attrs['POSITION'], 'VEC3', 5126, '<3f')
    normals = accessor(doc, data, attrs['NORMAL'], 'VEC3', 5126, '<3f')
    require(len(pos) == len(normals) and all(map(math.isfinite, pos.cast('f'))), 'Bad positions')
    require(all(0.99 < x*x + y*y + z*z < 1.01 for x, y, z in struct.iter_unpack('<3f', normals)),
            'Non-unit normal')
    indices = accessor(doc, data, prim['indices'], 'SCALAR', 5125, '<I')
    count = len(pos) // 12
    require(len(indices) % 12 == 0 and max(indices.cast('I')) < count, 'Bad triangle indices')
    if skin is not None:
        require(0 <= skin < len(doc['skins']), 'Invalid skin')
        binding = doc['skins'][skin]
        joints = binding['joints']
        require(len(set(joints)) == len(joints) == 2 and set(joints) <= active, 'Bad joint pair')
        base, tip = (doc['nodes'][i]['name'] for i in joints)
        require(base in FINGERS and tip == base + '_Tip', 'Mismatched finger tip')
        matrices = accessor(doc, data, binding['inverseBindMatrices'], 'MAT4', 5126, '<16f')
        require(len(matrices) == 128 and all(map(math.isfinite, matrices.cast('f'))), 'Bad bind pose')
        ids = accessor(doc, data, attrs['JOINTS_0'], 'VEC4', 5123, '<4H')
        weights = accessor(doc, data, attrs['WEIGHTS_0'], 'VEC4', 5126, '<4f')
        require(len(ids) == count*8 and max(ids.cast('H')) < 2, 'Invalid joint indices')
        require(len(weights) == count*16 and all(min(w) >= 0 and abs(sum(w)-1) < 1e-5
                for w in struct.iter_unpack('<4f', weights)), 'Bad skin weights')
    return len(indices) // 12


def groups(source, doc, data):
    # A new image, including a bufferView or data URI, must never be reported
    # as a factor-only material. Re-audit UVs, formats and roles on any change.
    require(not doc.get('images') and not doc.get('textures') and not doc.get('extensionsUsed'),
            'Review new images, texture roles or extensions')
    meshes, active, anchors = rig(doc, source)
    uses = defaultdict(list)
    skins = set()
    for i, owner in meshes:
        node = doc['nodes'][owner]
        if 'skin' in node:
            skins.add(node['skin'])
        parts = doc['meshes'][i]['primitives']
        require(parts, f'Empty Mesh{i}')
        for j, prim in enumerate(parts):
            label = f'#Mesh{i}/Primitive{j}'
            mid = prim.get('material', -1)
            require(0 <= mid < len(doc['materials']), f'Invalid material on {label}')
            triangles = geometry(doc, data, prim, node, active)
            uses[mid].append((label, owner, triangles))
    require(skins == set(range(len(doc.get('skins', [])))), 'Unbound skin')
    count = sum(map(len, uses.values()))
    for mid, parts in sorted(uses.items()):
        m = doc['materials'][mid]
        pbr = m['pbrMetallicRoughness']
        require(not any(k.endswith('Texture') for k in (*m, *pbr)) and 'extensions' not in m,
                f'Unexpected map binding or extension on {mid}')
        rgba = pbr.get('baseColorFactor', [1]*4)
        rough, metal = pbr.get('roughnessFactor', 1), pbr.get('metallicFactor', 1)
        emission = m.get('emissiveFactor', [0]*3)
        alpha = m.get('alphaMode', 'OPAQUE')
        require(len(rgba) == 4 and len(emission) == 3 and alpha in ('OPAQUE', 'BLEND') and
                all(0 <= v <= 1 for v in (*rgba, rough, metal, *emission)), f'Bad factors on {mid}')
        owners = [doc['nodes'][n] for _, n, _ in parts]
        yield dict(GLB=source, runtime=stage.runtime_path(source), mesh_count=len(meshes),
                   primitive_count=count, material_index=mid, material=m['name'],
                   labels='|'.join(t[0] for t in parts),
                   nodes='|'.join(f"{n}={doc['nodes'][n]['name']}" for _, n, _ in parts),
                   group_primitives=len(parts), triangles=sum(t[2] for t in parts),
                   skinned_primitives=sum('skin' in n for n in owners),
                   source='factor', RGBA=vector(rgba), rough=rough, metallic=metal,
                   emissive=vector(emission), alpha=alpha, double_sided=int(m.get('doubleSided', False)),
                   maps='-', images=0, UVtriangles=0, tangent=0, px_m='-', stretch4_pct='-',
                   flat_pct='-', anchors_m=anchors)


def rows():
    files = sorted(s for s in stage.TOOL_ASSETS if s.endswith('.glb'))
    require(len(files) == 15, 'Review changed TOOL_ASSETS')
    for source in files:
        blob = (ROOT / source).read_bytes()
        doc = stage.glb_document(blob, source)
        start = 20 + struct.unpack_from('<I', blob, 12)[0]
        size, kind = struct.unpack_from('<I4s', blob, start)
        require(kind == b'BIN\0' and start + 8 + size == len(blob) and
                len(doc['buffers']) == 1 and 'uri' not in doc['buffers'][0] and
                0 <= size - doc['buffers'][0]['byteLength'] < 4, f'Invalid binary chunk {source}')
        try:
            yield from groups(source, doc, memoryview(blob)[start+8:start+8+doc['buffers'][0]['byteLength']])
        except (ValueError, KeyError, IndexError) as error:
            raise ValueError(f'{source}: {error}') from error


def primitive_labels():
    return {row['runtime'] + suffix for row in rows() for suffix in row['labels'].split('|')}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, default=OUT)
    result = list(rows())
    with parser.parse_args().out.open('w', encoding='utf8', newline='') as out:
        writer = csv.DictWriter(out, fieldnames=list(result[0]), delimiter='\t', lineterminator='\n')
        writer.writeheader()
        writer.writerows(result)
    print(f"tool groups={len(result)} primitives={sum(row['group_primitives'] for row in result)}")
