"""Join filtered E263 full-route evidence to the static E259 material groups.

Evidence is per run, not per pose. The filtered records identify neither light
nor pixel visibility. The two filenames must come from separate native runs.
"""
import argparse
from collections import Counter
import csv
import math
from pathlib import Path
import re

import tool_groups
from texture_contract import ROOT, check_errors

PROOF = ROOT / 'docs/abnahme/global-materials'
OUT = ROOT / 'docs/abnahme/E259/tool-runtime.tsv'
LIGHTS = ('day', 'dusk')
# runtime.rs::IDS and review.rs::capture. Breath has no GLB.
GAMEPLAY = ('atem', 'feuerstock', 'feuerzeug', 'sturmfeuerzeug', 'bunsenbrenner',
            'unkrautbrenner', 'doppel_unkrautbrenner', 'flammenwerfer',
            'grosser_flammenwerfer', 'lava_gun')
POSES = ('lavawerfer', 'plasmapistole', 'plasmagewehr', 'plasmawerfer')
TICKS = (4, 7, 9, 12, 15, 19, 22, 24, 28, 32, 36, 41, 46)
# E263 draws every tool effect as a mesh, so no effect flipbook is uploaded.
AUX = {
    'reticle Rgba8UnormSrgb 52 52 1 1',
    'anonymous_r8 R8Unorm 1024 1024 1 1',
}
NUMBER = r'-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?'
VIEW = re.compile(
    rf'VFX_VIEW (\w+) (\d+) aim=(Idle|Free|Exposed|Contact\(Vec3\({NUMBER}, {NUMBER}, {NUMBER}\)\)) '
    rf'active=(\d+) outlets=(\d+) opacity=({NUMBER}) revision=(\d+) area=({NUMBER}) balance=({NUMBER})')
DONE = re.compile(rf'VFX_DONE area=({NUMBER}) balance=({NUMBER}) revision=(\d+)')
# Known non-candidates are still reported as missing. Any new loss is a regression.
GAPS = {'models/e226/sturmfeuerzeug_lod0.glb#Mesh0/Primitive12',
        # Brass buckle on the right cuff, just below the regular view.
        'models/player/hand_r.glb#Mesh0/Primitive2'}


def check_views(views, done):
    expected = [(name, tick) for name in GAMEPLAY + POSES for tick in TICKS]
    actual = [(m[1], int(m[2])) for m in views]
    if actual != expected:
        raise ValueError(f'Wrong VFX_VIEW order or count {len(actual)}/{len(expected)}: '
                         f'missing={Counter(expected)-Counter(actual)} extra={Counter(actual)-Counter(expected)}')
    last = (0., 0., 0)
    active_tools, contacts = set(), set()
    for m in views:
        name, tick, aim, active, outlets, opacity, rev, area, balance = m.groups()
        state = (float(area), float(balance), int(rev))
        if (not all(map(math.isfinite, state)) or not 0 <= float(opacity) <= 1
                or any(x < y for x, y in zip(state, last))
                or int(outlets) != (2 if name == 'doppel_unkrautbrenner' else 1)):
            raise ValueError(f'Invalid VFX_VIEW values for {name} {tick}')
        if name in POSES and (state != last or aim != 'Idle'):
            raise ValueError(f'Gameplay change during pose-only sample {name} {tick}')
        if int(active):
            active_tools.add(name)
        if aim.startswith('Contact'):
            contacts.add(name)
        last = state
    if active_tools != set(GAMEPLAY + POSES) or contacts != set(GAMEPLAY):
        raise ValueError('Missing active visual or gameplay contact')
    if (not done or int(done[3]) != last[2] or last[2] <= 0
            or not all(math.isclose(float(done[i+1]), last[i], rel_tol=0, abs_tol=1e-9)
                       for i in range(2))):
        raise ValueError('VFX_DONE missing or inconsistent with the final pose')


def check_run(log, labels):
    check_errors(log)
    spawned, candidates, uploads = set(), set(), set()
    views = []
    done = None
    for line in log.splitlines():
        if done:
            raise ValueError('Unexpected data after VFX_DONE')
        tag, _, value = line.partition(' ')
        if tag in ('GLB_MESH', 'GLB_CANDIDATE'):
            label = value.replace('\\', '/')
            if label not in labels:
                raise ValueError(f'Unknown {tag} {label}')
            (spawned if tag == 'GLB_MESH' else candidates).add(label)
        elif tag == 'GPU_AUX':
            if value not in AUX:
                raise ValueError(f'Unexpected GPU_AUX {value}')
            uploads.add(value)
        elif match := VIEW.fullmatch(line):
            views.append(match)
        elif match := DONE.fullmatch(line):
            done = match
        else:
            raise ValueError(f'Malformed tool proof record: {line[:160]}')
    check_views(views, done)
    if AUX - uploads:
        raise ValueError(f'Missing GPU_AUX {sorted(AUX - uploads)}')
    if labels - spawned:
        raise ValueError(f'Missing GLB_MESH {sorted(labels - spawned)}')
    if labels - candidates - GAPS:
        raise ValueError(f'New missing GLB_CANDIDATE {sorted(labels - candidates - GAPS)}')
    return spawned, candidates


def check_inspection(text, labels):
    """Keep the wider field of view out of both gameplay columns."""
    header = 'GLB_INSPECTION tool_review vertical_fov_deg=96'
    lines = text.splitlines()
    if lines.count(header) != 1:
        raise ValueError('Missing or ambiguous GLB_INSPECTION field of view')
    lines.remove(header)
    _, candidates = check_run('\n'.join(lines) + '\n', labels)
    if labels - candidates:
        raise ValueError(f'Inspection missed {sorted(labels - candidates)}')
    return candidates


def material_index():
    with tool_groups.OUT.open(encoding='utf8') as stream:
        groups = list(csv.DictReader(stream, delimiter='\t'))
    if groups != [{k: str(v) for k, v in r.items()} for r in tool_groups.rows()]:
        raise ValueError('Stale tool-groups.tsv')
    index = {}
    for group in groups:
        for suffix, node in zip(group['labels'].split('|'), group['nodes'].split('|'), strict=True):
            label = group['runtime'] + suffix
            if label in index:
                raise ValueError(f'Duplicate material binding {label}')
            index[label] = (group, node)
    if index.keys() != tool_groups.primitive_labels():
        raise ValueError('Material group labels differ from the original scenes')
    return index


def category(path):
    if path.startswith('models/player/'):
        return 'shared_hand'
    name = Path(path).stem.removesuffix('_lod0')
    if name not in GAMEPLAY + POSES:
        raise ValueError(f'Unknown tool {path}')
    return 'pose_only' if name in POSES else 'gameplay'


def signature(group):
    # Equivalent authored factors elsewhere do NOT count toward this GLB's coverage.
    return tuple(group[k] for k in ('material', 'RGBA', 'rough', 'metallic',
                                    'emissive', 'alpha', 'double_sided'))


def coverage(index, runs):
    for label, (group, node) in sorted(index.items()):
        row = {k: group[k] for k in ('GLB', 'runtime', 'material_index', 'material', 'group_primitives')}
        row.update(label=label, node=node, category=category(group['runtime']))
        for mode, (spawned, candidates) in runs.items():
            peers = sorted(group['runtime'] + suffix for suffix in group['labels'].split('|')
                           if group['runtime'] + suffix in candidates)
            row[mode + '_spawned'] = int(label in spawned)
            row[mode + '_candidate'] = int(label in candidates)
            row[mode + '_group_candidates'] = len(peers)
            if label in candidates:
                reason, refs = 'candidate', []
            elif peers:
                reason, refs = 'same_group_only', peers
            else:
                reason = 'no_group_candidate'
                refs = sorted(other for other in candidates
                              if index[other][0]['runtime'] != group['runtime']
                              and signature(index[other][0]) == signature(group))
            row[mode + '_coverage'] = reason
            row[mode + '_related_candidates'] = '|'.join(refs) or '-'
        yield row


def report(proof_dir, out):
    index = material_index()
    runs = {}
    for mode in LIGHTS:
        path = proof_dir / f'tools-{mode}.txt'
        try:
            spawned, candidates = check_run(path.read_text(encoding='utf-8-sig'), index.keys())
        except ValueError as error:
            raise ValueError(f'{path}: {error}') from error
        runs[mode] = spawned, candidates
        counts = Counter((index[k][0]['runtime'], index[k][0]['material_index']) for k in candidates)
        print(mode, 'views=182', f'spawned={len(spawned)} candidates={len(candidates)}',
              f'groups_with_candidate={len(counts)} missing={sorted(spawned-candidates)}')
    wide = check_inspection((proof_dir / 'tools-wide.txt').read_text(encoding='utf-8-sig'),
                            index.keys())
    print(f'Inspection only: 96 degrees, candidates={len(wide)}')
    rows = [dict(row, inspection_96_candidate=1) for row in coverage(index, runs)]
    with out.open('w', encoding='utf8', newline='') as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]), delimiter='\t', lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--proof-dir', type=Path, default=PROOF)
    parser.add_argument('--out', type=Path, default=OUT)
    args = parser.parse_args()
    report(args.proof_dir, args.out)
