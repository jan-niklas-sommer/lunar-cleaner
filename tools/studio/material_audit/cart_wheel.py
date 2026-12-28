"""Read-only E259 handcart UV audit. Run with Python + NumPy, redirect stdout as TSV.

Default: area-weighted groups. --triangles: one row per triangle, same units.
Indices are zero based in the original GLB. The V axis is the painted grain
direction in texturen/malen.py. Angles ignore sign (parallel and antiparallel).
"""
import argparse
import csv
from itertools import groupby
import struct
import sys

import numpy as np

from audit import ROOT, bindings, stage, values


def classify(material, p):
    """Dimensions from villages/details.py::handkarren, in model meters."""
    x = abs(p[:, 0])
    radius = np.linalg.norm(p[:, 1:] - [.40, 0.], axis=1)
    if material == 'Tank':
        if np.ptp(p[:, 0]) < 1e-5 and np.ptp(p[:, 2]) > .5:
            return 'box_long'
        if np.ptp(p[:, 2]) < 1e-5 and np.ptp(p[:, 0]) > .4:
            return 'box_cross'
        return 'box_edges'
    if material == 'Holz2':
        # The hub extends ±70 mm along X, the spoke radius is only 20 mm.
        if (abs(x - .60) > .06).all():
            return 'hub_end' if np.ptp(x) < 1e-5 else 'hub_barrel'
        return 'spoke_barrel' if np.ptp(radius) > .2 else 'spoke_end'
    if material == 'Wood':
        if x.min() < .50:
            return None  # Deck and handle.
        prefix, inner, outer = 'rim', .31, .39
    elif material == 'Trim':
        if radius.max() < .05:
            return None  # Axle.
        prefix, inner, outer = 'tire', .385, .405
    else:
        return None
    if not (x.min() > .5 and radius.min() >= inner-1e-5 and radius.max() <= outer+1e-5):
        raise ValueError(f'Unexpected {material} geometry')
    if np.ptp(x) < 1e-5:
        return prefix + ('_side_out' if x.mean() > .6 else '_side_in')
    if np.ptp(radius) < 1e-5:
        return prefix + ('_outer' if np.isclose(radius.mean(), outer) else '_inner')
    return prefix + '_bevel'


def reference(part, p):
    """Radial spokes, tangential rim, axle or box plank. None for mixed bevels/caps."""
    if part.startswith(('rim_', 'tire_')):
        yz = p[:, 1:] - [.4, 0.]
        # Use the segment center, not the offset triangle centroid.
        unit = np.unique(np.round(yz / np.linalg.norm(yz, axis=1)[:, None], 5), axis=0)
        y, z = unit.mean(axis=0)
        return 'circumference', np.array([0., -z, y])
    if part == 'spoke_barrel':
        yz = p[:, 1:] - [.4, 0.]
        # Snap the long edge to the nearest of the eight authored spoke axes.
        a, b = max(((0, 1), (1, 2), (2, 0)), key=lambda ab:
                   abs(np.linalg.norm(yz[ab[0]]) - np.linalg.norm(yz[ab[1]])))
        angle = np.arctan2(*(yz[a] - yz[b])[::-1])
        axis = np.rint(angle/(np.pi/4))*(np.pi/4)
        return 'spoke', np.array([0., np.cos(axis), np.sin(axis)])
    if part in ('hub_barrel', 'box_cross'):
        return 'X', np.array([1., 0., 0.])
    if part == 'box_long':
        return 'Z', np.array([0., 0., 1.])
    return '-', None


def measure(p, uv, width):
    """Singular values of the map from the triangle plane to texel coordinates."""
    edges = p[1:] - p[0]
    area = np.linalg.norm(np.cross(*edges))/2
    meters = np.linalg.solve((uv[1:] - uv[0])*width, edges)
    high, low = np.linalg.svd(meters, compute_uv=False)
    if not (area > 0 and low > 0):
        raise ValueError('Degenerate handcart triangle')
    return area, 1/high, 1/low, meters[1]/np.linalg.norm(meters[1])


def triangles(lod):
    source = f'art/claude-cozy/villages/details/handkarren_lod{lod}.glb'
    raw = (ROOT / source).read_bytes()
    doc = stage.glb_document(raw, source)
    root = doc['nodes'][0]
    if (root.get('mesh') != 0 or root.get('translation') != [0, 0, 0]
            or {'scale', 'matrix', 'rotation'} & root.keys() or len(doc['meshes']) != 1):
        raise ValueError('Recheck handcart frame and scale')
    files = set(stage.glb_dependencies(raw, source))
    binary = memoryview(raw)[28+struct.unpack_from('<I', raw, 12)[0]:]
    for prim, obj in enumerate(doc['meshes'][0]['primitives']):
        material = doc['materials'][obj['material']]
        name = material['name']
        if name not in ('Wood', 'Holz2', 'Tank', 'Trim'):
            continue
        _, path, width, _ = next(slot for slot in bindings(doc, material, source, files) if slot[0] == 'C')
        indices = values(doc, binary, obj['indices']).reshape(-1, 3)
        p, uv = [values(doc, binary, obj['attributes'][key]).astype(float)[indices]
                 for key in ('POSITION', 'TEXCOORD_0')]
        for index, (points, tex) in enumerate(zip(p, uv)):
            part = classify(name, points)
            if not part:
                continue
            area, low, high, v = measure(points, tex, width)
            label, axis = reference(part, points)
            angle = None if axis is None else np.degrees(np.arccos(
                np.clip(abs(v @ axis)/np.linalg.norm(axis), 0., 1.)))
            key = (lod, prim, name, part, path.split('/')[-1], width, label)
            yield key, (index, area, low, high, *abs(v), angle)


def ranges(indices):
    result = []
    for _, run in groupby(enumerate(indices), lambda pair: pair[1]-pair[0]):
        ids = [v for i, v in run]
        result.append(str(ids[0]) if len(ids) == 1 else f'{ids[0]}-{ids[-1]}')
    return ','.join(result)


def rows(lod, detail=False):
    for key, group in groupby(sorted(triangles(lod)), key=lambda item: item[0]):
        data = [item[1] for item in group]
        for subset in ([[v] for v in data] if detail else [data]):
            ids = ranges([r[0] for r in subset])
            area, low, high, x, y, z, angle = np.array(subset, dtype=float).T[1:]
            ratio = high / low
            mean = lambda v: np.average(v, weights=area)
            metrics = [np.sqrt(mean(low*high)), low.min(), high.max(), ratio.min(), ratio.max(),
                       100*mean(ratio > 4), mean(x), mean(y), mean(z), mean(angle)]
            yield [*key, ids, len(subset), round(area.sum(), 7),
                   *(round(v, 4) if np.isfinite(v) else '-' for v in metrics)]


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--triangles', action='store_true')
    args = parser.parse_args()
    out = csv.writer(sys.stdout, delimiter='\t', lineterminator='\n')
    out.writerow('lod prim material part albedo size_px axis triangles count m2 px_m min_px_m max_px_m min_ratio max_ratio over4_area_pct mean_abs_Vx mean_abs_Vy mean_abs_Vz mean_angle_deg'.split())
    for level in (0, 1):
        out.writerows(rows(level, args.triangles))
