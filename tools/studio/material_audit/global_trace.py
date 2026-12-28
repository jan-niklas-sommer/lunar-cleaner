"""Join GLOBAL_MODEL scene requests to E259's material rows, without mixing preview statuses."""
import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools'))
import forest_preview_assets as stage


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
    nature = {f'forest/nature/{stem}_lod{lod}.glb' for stem in stems for lod in range(3)}
    return set(pairs) | set(pairs.values()) | nature, pairs


def check_trace(log, paths, pairs):
    requests = Counter(re.findall(r'\bGLOBAL_MODEL\s+(\S+)', log))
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
    requests = check_trace(args.log.read_text(encoding='utf8'), paths, pairs)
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
        for asset in [source, *stage.glb_dependencies(blob, source)]:
            if not stage.selected(asset) or not (ROOT / asset).is_file():
                raise ValueError(f'Missing or excluded asset: {asset}')
        doc = stage.glb_document(blob, source)
        referenced = {doc['materials'][prim['material']].get('name', '-') if 'material' in prim else '-'
                      for mesh in doc['meshes'] for prim in mesh['primitives']}
        if referenced != {row['material'] for row in groups[path]}:
            raise ValueError(f'Material names changed, regenerate E259 inventory: {source}')
        for row in groups[path]:
            if row['source'] == 'maps' and (row['tangent'] != '1' or row['UVtriangles'] != row['triangles']):
                raise ValueError(f'Incomplete mapped material {path}: {row["material"]}')
            if requests[path]:
                kinds[row['source']] += 1
            rows.append([path, requests[path], int(path[-5]), *(row[k] for k in fields)])
    with args.out.open('w', encoding='utf8', newline='') as output:
        writer = csv.writer(output, delimiter='\t', lineterminator='\n')
        writer.writerow(['runtime', 'requests', 'LOD', *fields])
        writer.writerows(rows)
    print(f'GLOBAL_MATERIALS requests={sum(requests.values())} paths={len(requests)}/{len(paths)} '
          f'rows={len(rows)} requested_groups={dict(kinds)}')


if __name__ == '__main__':
    main()
