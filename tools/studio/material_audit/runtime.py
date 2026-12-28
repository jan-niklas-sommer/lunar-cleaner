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


def describe(keys):
    """Keep every affected LOD and mesh in the diagnostic, including split foliage."""
    by_mesh = defaultdict(list)
    for path, mesh, prim in sorted(keys):
        by_mesh[path, mesh].append(prim)
    return ', '.join(f'{path}#Mesh{mesh}/Primitive{indices}'
                     for (path, mesh), indices in by_mesh.items())


def mesh_contract(log, expected):
    def collect(event):
        return {(path.replace('\\', '/'), int(m), int(p)) for path, m, p in records(
            log, event, rf'{event} (\S+\.glb)#Mesh(\d+)/Primitive(\d+)')}

    spawned, visible = collect('GLB_MESH'), collect('GLB_CANDIDATE')
    if not expected:
        raise ValueError('Empty primitive inventory')
    errors = []
    for label, keys in (
        ('Missing GLB_MESH', expected - spawned),
        ('Unexpected GLB_MESH', spawned - expected),
        ('Missing GLB_CANDIDATE for instantiated primitives', spawned - visible),
        ('GLB_CANDIDATE without GLB_MESH', visible - spawned),
    ):
        if keys:
            errors.append(f'{label} ({len(keys)}): {describe(keys)}')
    if errors:
        raise ValueError('\n'.join(errors))
    return Counter(t[0] for t in spawned), Counter(t[0] for t in visible)


def scene_meshes(doc, source):
    """Both examples load Scene(0). Mesh labels index meshes, not nodes."""
    pending = list(doc['scenes'][0]['nodes'])
    seen = set()
    meshes = set()
    while pending:
        node = pending.pop()
        if not 0 <= node < len(doc['nodes']) or node in seen:
            raise ValueError(f'Invalid scene node {node} in {source}')
        seen.add(node)
        entry = doc['nodes'][node]
        pending.extend(entry.get('children', []))
        if 'mesh' in entry:
            meshes.add(entry['mesh'])
    # The inventory counts all mesh definitions. Do not silently include detached art.
    defined = set(range(len(doc['meshes'])))
    if not meshes or meshes != defined:
        raise ValueError(f'Scene 0 mesh mismatch in {source}: detached={sorted(defined-meshes)} '
                         f'unknown={sorted(meshes-defined)}')
    return sorted(meshes)


def primitive_inventory(doc, source, files, rows, expected):
    """Match material/attribute groups independently of the number of scene nodes."""
    groups = {}
    primitives = set()
    for i in scene_meshes(doc, source):
        for j, prim in enumerate(doc['meshes'][i]['primitives']):
            primitives.add((i, j))
            attrs = prim['attributes']
            mid = prim.get('material')
            if mid is not None and not 0 <= mid < len(doc.get('materials', [])):
                raise ValueError(f'Invalid material {mid} in {source}#Mesh{i}/Primitive{j}')
            material = doc['materials'][mid] if mid is not None else {}
            slots = []
            for key, target, size, kind in bindings(doc, material, source, files):
                slots.append(f'{key}={Path(target).stem}@{size}')
                if expected.setdefault(target, (size, kind)) != (size, kind):
                    raise ValueError(f'Conflicting texture bindings: {target} in {source}')
            color, tangent = 'COLOR_0' in attrs, 'TANGENT' in attrs
            if slots and (not tangent or 'TEXCOORD_0' not in attrs):
                raise ValueError(f'Incomplete mapped primitive {source}#Mesh{i}/Primitive{j}')
            kind = 'maps' if slots else 'vertex' if color else 'factor'
            groups[mid, color, tangent] = (material.get('name', '-'), ','.join(slots) or '-',
                                           kind, str(int(tangent)))
    recorded = Counter((r['material'], r['maps'], r['source'], r['tangent']) for r in rows)
    actual = Counter(groups.values())
    if recorded != actual:
        raise ValueError(f'Stale material groups for {source}: missing={actual-recorded} '
                         f'extra={recorded-actual}')
    return primitives


def plant_contract(log, inventory, spawned):
    """Match shots to the specific placed plant, not just another copy of that species."""
    expected = {p for p, rows in inventory.items() if p.startswith('forest/claude/nature/')
                and rows[0]['status'] != 'reserve'}
    seen, names = set(), set()
    for name, path, total, candidates in records(
            log, 'NATURE_FRAME',
            r'NATURE_FRAME (family-\d+-[012]) (\S+\.glb) total=(\d+) candidates=(\d+)'):
        path = path.replace('\\', '/')
        if (path in seen or name in names or path not in expected
                or not path.endswith('_lod' + name[-1] + '.glb')
                or int(total) == 0 or int(total) != spawned[path] or total != candidates):
            raise ValueError(f'Plant instance mismatch {name} {path}, {candidates}/{total}')
        seen.add(path)
        names.add(name)
    if not expected or seen != expected:
        raise ValueError(f'Missing nature witnesses: {sorted(expected - seen)}')
    return len(seen)


def verify(log, inventory, local):
    check_errors(log)
    if local:
        paths = {p.replace('\\', '/') for p, in records(
            log, 'FOREST_MATERIAL_MODEL', r'FOREST_MATERIAL_MODEL path=(\S+)')}
        traced = {p for p, group in inventory.items() if group[0]['status'] == 'trace'}
        if 'FOREST_PREVIEW_WORLD_READY' not in log.splitlines():
            raise ValueError('Missing FOREST_PREVIEW_WORLD_READY')
        if not paths or paths != traced:
            raise ValueError(f'Local trace mismatch: missing={sorted(traced-paths)} '
                             f'extra={sorted(paths-traced)}')
    else:
        known, pairs = catalog()
        paths = set(check_trace(log, known, pairs))
        if known != paths:
            raise ValueError(f'Missing global proof: {sorted(known - paths)}')

    if paths - inventory.keys():
        raise ValueError(f'Missing inventory paths: {sorted(paths - inventory.keys())}')
    primitives = set()
    expected = stone_maps()
    for path in sorted(paths):
        source = inventory[path][0]['GLB']
        blob = (ROOT / source).read_bytes()
        files = {source, *stage.glb_dependencies(blob, source)}
        doc = stage.glb_document(blob, source)
        indices = primitive_inventory(doc, source, files, inventory[path], expected)
        primitives.update((path, i, j) for i, j in indices)

    # Report independent gaps together so one camera rerun can address them all.
    errors = []
    try:
        check_maps(log, expected)
    except ValueError as exc:
        errors.append(str(exc))
    try:
        uploads = gpu_contract(log, expected, local)
    except ValueError as exc:
        errors.append(str(exc))
    try:
        spawned, visible = mesh_contract(log, primitives)
    except ValueError as exc:
        errors.append(str(exc))
    if errors:
        route = 'local' if local else 'globe'
        raise ValueError(f'{route} material proof failed:\n' + '\n'.join(errors))
    print('local' if local else 'globe', f'models={len(paths)} spawned={sum(spawned.values())} '
          f'candidates={sum(visible.values())} PBR={len(expected)} GPU={len(uploads)} '
          f'GPU_with_reloads={sum(uploads.values())}')
    if local:
        print('placed plant witnesses', plant_contract(log, inventory, spawned))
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
