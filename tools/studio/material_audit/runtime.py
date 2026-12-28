"""Verify native mesh instances and GPU uploads against the two E259 routes."""
import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path

from global_trace import catalog, check_trace
from texture_contract import ROOT, bindings, check_errors, check_maps, records, stage, stone_maps

EVIDENCE = ROOT / 'docs/abnahme/global-materials'
INVENTORY = ROOT / 'docs/abnahme/E259/materials.tsv'
LINEAR = 'Rgba8Unorm'
SRGB = 'Rgba8UnormSrgb'


def gpu_contract(log, expected, local):
    """Check all uploads, including a possible *first* upload with mip zero only."""
    full = {p: (SRGB if usage == 'Color' else LINEAR, n, n, 1, n.bit_length())
            for p, (n, usage) in expected.items()}
    full['brushes'] = (LINEAR, 512, 512, 10, 10)
    if local:
        full['macro'] = (SRGB, 2048, 2048, 1, 12)
        for fx in ('dampf', 'schmelzspritzer'):
            full[f'forest/claude/effekte/{fx}.png'] = (SRGB, 1024, 1024, 1, 1)
    else:
        full['habitat'] = (LINEAR, 1024, 1024, 1, 1)
    uploaded = Counter()
    for path, fmt, x, y, layers, levels in records(
            log, 'GPU_TEXTURE', r'GPU_TEXTURE (\S+) (\S+) (\d+) (\d+) (\d+) (\d+)'):
        path = path.replace('\\', '/')
        actual = (fmt, int(x), int(y), int(layers), int(levels))
        if full.get(path) != actual:
            raise ValueError(f'Unexpected GPU texture {path}: {actual}, expected {full.get(path)}')
        uploaded[path] += 1
    missing = full.keys() - uploaded.keys()
    if missing:
        raise ValueError(f'Missing GPU textures: {sorted(missing)}')
    return uploaded


def mesh_contract(log, expected):
    def collect(event):
        return {(path.replace('\\', '/'), int(m), int(p)) for path, m, p in records(
            log, event, rf'{event} (\S+\.glb)#Mesh(\d+)/Primitive(\d+)')}

    spawned, visible = collect('GLB_MESH'), collect('GLB_CANDIDATE')
    if not expected or spawned != expected:
        raise ValueError(f'GLB primitive mismatch: missing={sorted(expected-spawned)[:3]} '
                         f'extra={sorted(spawned-expected)[:3]}')
    if not visible or visible - spawned:
        raise ValueError('Empty or unknown camera candidates')
    return Counter(t[0] for t in spawned), Counter(t[0] for t in visible)


def verify(log, inventory, local):
    check_errors(log)
    if local:
        paths = {p.replace('\\', '/') for p, in records(
            log, 'FOREST_MATERIAL_MODEL', r'FOREST_MATERIAL_MODEL path=(\S+)')}
        traced = {p for p, group in inventory.items() if group[0]['status'] == 'trace'}
        if paths != traced or 'FOREST_PREVIEW_WORLD_READY' not in log.splitlines():
            raise ValueError('Local proof does not match the recorded layout')
    else:
        known, pairs = catalog()
        paths = set(check_trace(log, known, pairs))
        if known != paths:
            raise ValueError(f'Missing global proof: {sorted(known - paths)}')

    primitives = set()
    expected = stone_maps()
    for path in sorted(paths):
        source = inventory[path][0]['GLB']
        blob = (ROOT / source).read_bytes()
        files = {source, *stage.glb_dependencies(blob, source)}
        doc = stage.glb_document(blob, source)
        for i, mesh in enumerate(doc['meshes']):
            for j, prim in enumerate(mesh['primitives']):
                primitives.add((path, i, j))
                material = doc['materials'][prim['material']] if 'material' in prim else {}
                for _, target, size, kind in bindings(doc, material, source, files):
                    expected[target] = (size, kind)

    check_maps(log, expected)
    uploads = gpu_contract(log, expected, local)
    spawned, visible = mesh_contract(log, primitives)
    print('local' if local else 'globe', f'models={len(paths)} spawned={sum(spawned.values())} '
          f'candidates={sum(visible.values())} PBR={len(expected)} GPU={len(uploads)} '
          f'GPU_with_reloads={sum(uploads.values())}')
    return spawned, visible


def report(local, globe, out):
    groups = defaultdict(list)
    with INVENTORY.open(encoding='utf8') as f:
        for row in csv.DictReader(f, delimiter='\t'):
            groups[stage.runtime_path(row['GLB'])].append(row)
    a, b = verify(local, groups, True)
    c, d = verify(globe, groups, False)
    paths = a.keys() | c.keys()
    print('union', len(paths), 'GLBs', sum(max(a[p], c[p]) for p in paths), 'primitives',
          dict(Counter(r['source'] for p in paths for r in groups[p])))
    with out.open('w', encoding='utf8', newline='') as f:
        writer = csv.writer(f, delimiter='\t', lineterminator='\n')
        writer.writerow(['GLB', 'runtime', 'groups', 'local_meshes', 'local_candidates',
                         'globe_meshes', 'globe_candidates'])
        for path, rows in sorted(groups.items()):
            writer.writerow([rows[0]['GLB'], path, len(rows), a[path], b[path], c[path], d[path]])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--local', type=Path, default=EVIDENCE/'local.log.txt')
    parser.add_argument('--globe', type=Path, default=EVIDENCE/'globe.log.txt')
    parser.add_argument('--out', type=Path, default=EVIDENCE/'presence.tsv')
    args = parser.parse_args()
    report(args.local.read_text(encoding='utf-8-sig'), args.globe.read_text(encoding='utf-8-sig'), args.out)
