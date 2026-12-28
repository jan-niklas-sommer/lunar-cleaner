"""Join GLOBAL_MODEL scene requests to E259's material rows, without mixing preview statuses."""
import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path
import re

from texture_contract import ROOT, bindings, check_errors, check_maps, records, stage, stone_maps


def catalog():
    """Global E244 places only authored village pairs and a subset of approved nature."""
    data = (ROOT / 'src/forest_planet/preview_building_data.rs').read_text(encoding='utf8')
    preview = (ROOT / 'examples/forest_planet_global_play.rs').read_text(encoding='utf8')
    buildings = set(re.findall(r'model: "(villages/[^"]+)"', data))
    stems = set(re.findall(r'"((?:conifers|trees|fungi|groundcover|rocks-deadwood|shrub-flower)/[^"]+)"', preview))
    if not buildings or not stems:
        raise ValueError('Missing global placement catalog')
    pairs = {f'forest/claude/{stem}_lod0.glb': f'forest/claude/{stem}_frost_lod0.glb'
             for stem in buildings}
    nature = {f'forest/claude/nature/{stem}_lod{lod}.glb' for stem in stems for lod in range(3)}
    return set(pairs) | set(pairs.values()) | nature, pairs


def check_trace(log, paths, pairs):
    check_errors(log)
    requests = Counter(path.replace('\\', '/') for path, in records(
        log, 'GLOBAL_MODEL', r'GLOBAL_MODEL (\S+)'))
    completed = list(records(log, 'GLOBAL_MATERIAL_DONE', r'GLOBAL_MATERIAL_DONE(?: models=(\d+))?'))
    if completed:
        if len(completed) != 1 or log.rfind('GLOBAL_MATERIAL_DONE') < max(
                log.rfind('GLOBAL_MODEL'), log.rfind('PREPARED')):
            raise ValueError('Missing or out-of-order completion record')
        count = completed[0][0]
        if count is not None and int(count) != sum(requests.values()):
            raise ValueError('Wrong number of scene requests')
    else:
        start = re.search(r'^E244_GLOBAL_NATIVE_START active=[1-9]\d* buildings=\d+ camera_dir=.+$', log, re.M)
        walk = re.search(r'^E244_GLOBAL_NATIVE_WALK distance_m=([0-9.]+) active=[1-9]\d* staged=\d+ camera_dir=.+\)$', log, re.M)
        if not (start and walk and start.start() < walk.start() and float(walk[1]) > 5):
            raise ValueError('No complete global proof')
    if not requests or requests.keys() - paths:
        raise ValueError(f'Empty or unknown GLOBAL_MODEL paths: {sorted(requests.keys() - paths)}')
    for dry, snow in sorted(pairs.items()):
        if requests[dry] != requests[snow]:
            raise ValueError(f'Unequal scene requests for {dry} and {snow}')
    return requests


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    paths, pairs = catalog()
    log = args.log.read_text(encoding='utf-8-sig')
    requests = check_trace(log, paths, pairs)
    expected = stone_maps()
    groups = defaultdict(list)
    with (ROOT / 'docs/abnahme/E259/materials.tsv').open(encoding='utf8') as inventory:
        reader = csv.DictReader(inventory, delimiter='\t')
        fields = [k for k in reader.fieldnames if k != 'status']
        for row in reader:
            path = stage.runtime_path(row['GLB'])
            if path in paths:
                groups[path].append(row)
    if paths - groups.keys():
        raise ValueError(f'Missing from E259: {sorted(paths - groups.keys())}')
    rows = []
    kinds = Counter()
    for path in sorted(paths):
        source = groups[path][0]['GLB']
        blob = (ROOT / source).read_bytes()
        files = {source, *stage.glb_dependencies(blob, source)}
        for asset in files:
            if not stage.selected(asset) or not (ROOT / asset).is_file():
                raise ValueError(f'Missing or excluded asset: {asset}')
        doc = stage.glb_document(blob, source)
        referenced = set()
        for mesh in doc['meshes']:
            for prim in mesh['primitives']:
                material = doc['materials'][prim['material']] if 'material' in prim else {}
                slots = []
                for key, target, side, kind in bindings(doc, material, source, files):
                    slots.append(f'{key}={Path(target).stem}@{side}')
                    if requests[path]:
                        expected[target] = (side, kind)
                referenced.add((material.get('name', '-'), ','.join(slots) or '-'))
        if referenced != {(row['material'], row['maps']) for row in groups[path]}:
            raise ValueError(f'Material names changed, regenerate E259 inventory: {source}')
        for row in groups[path]:
            if row['source'] == 'maps' and (row['tangent'] != '1' or row['UVtriangles'] != row['triangles']):
                raise ValueError(f'Incomplete mapped material {path}: {row["material"]}')
            if requests[path]:
                kinds[row['source']] += 1
            rows.append([path, requests[path], int(path[-5]), *(row[k] for k in fields)])
    prepared = check_maps(log, expected)
    with args.out.open('w', encoding='utf8', newline='') as output:
        writer = csv.writer(output, delimiter='\t', lineterminator='\n')
        writer.writerow(['runtime', 'requests', 'LOD', *fields])
        writer.writerows(rows)
    print(f'GLOBAL_MATERIALS requests={sum(requests.values())} paths={len(requests)}/{len(paths)} '
          f'prepared={prepared} rows={len(rows)} requested_groups={dict(kinds)}')


if __name__ == '__main__':
    main()
