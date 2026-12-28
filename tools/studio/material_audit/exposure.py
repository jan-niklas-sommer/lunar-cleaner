"""Geometric triage for the native E259 inventory. No source GLB is rewritten."""
import argparse
import csv
from pathlib import Path
import struct
from collections import defaultdict

import numpy as np

from audit import ROOT, OUT, stage, values
from global_trace import catalog, check_trace


def matrix(node):
    if 'matrix' in node:
        return np.reshape(node['matrix'], (4, 4), order='F')
    x, y, z, w = node.get('rotation', [0., 0., 0., 1.])
    m = np.eye(4)
    m[:3, :3] = np.array([
        [1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)],
        [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)],
        [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]]) * node.get('scale', [1., 1., 1.])
    m[:3, 3] = node.get('translation', [0., 0., 0.])
    return m


def triangles(doc, binary):
    def visit(node_index, parent):
        node = doc['nodes'][node_index]
        transform = parent @ matrix(node)
        for child in node.get('children', []):
            yield from visit(child, transform)
        if 'mesh' not in node:
            return
        # The glove and sleeve skins use bind-space coordinates, not node TRS.
        if 'skin' in node:
            transform = np.eye(4)
        for i, prim in enumerate(doc['meshes'][node['mesh']]['primitives']):
            attrs = prim['attributes']
            points = values(doc, binary, attrs['POSITION']) @ transform[:3, :3].T + transform[:3, 3]
            ix = (values(doc, binary, prim['indices']) if 'indices' in prim
                  else np.arange(len(points))).reshape(-1, 3)
            tri = points[ix]
            x, y = tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]
            area = np.linalg.norm(np.cross(x, y), axis=1)
            material = doc['materials'][prim['material']]
            if 'baseColorTexture' in material.get('pbrMetallicRoughness', {}):
                uv = values(doc, binary, attrs['TEXCOORD_0'])[ix].astype(float)
                a, b = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]
                det = abs(a[:, 0]*b[:, 1] - a[:, 1]*b[:, 0])
                def dot(v, w):
                    return (v*w).sum(axis=1)
                trace = dot(x, x)*dot(b, b) + dot(y, y)*dot(a, a) - 2*dot(x, y)*dot(a, b)
                pick = trace > 4.25*det*area
            else:
                pick = np.ones(len(area), dtype=bool)
            yield (node_index, i, material['name'], tri, area/2, pick & (area > 1e-10))

    for root in doc['scenes'][doc.get('scene', 0)]['nodes']:
        yield from visit(root, np.eye(4))


def first_hit(tri, look, size=384):
    """Orthographic visibility, two-sided opaque triangles, pixel centers."""
    direction = np.array(look) / np.linalg.norm(look)
    side = np.cross(direction, [0., 1., 0.])
    side /= np.linalg.norm(side)
    projected = tri @ np.array([side, np.cross(side, direction), direction]).T
    xy = projected[:, :, :2]
    xy -= xy.min(axis=(0, 1))
    xy *= (size-1)/xy.max()
    low = np.ceil(xy.min(axis=1)).astype(int)
    extent = np.floor(xy.max(axis=1)).astype(int) + 1 - low
    depth = np.full(size**2, -np.inf)
    owner = np.full(size**2, -1, int)
    for start in range(0, len(tri), 128):
        span = extent[start:start+128]
        count = span.prod(axis=1)
        ix = np.repeat(np.arange(start, start+len(span)), count)
        offset = np.arange(len(ix)) - np.repeat(count.cumsum() - count, count)
        x = low[ix, 0] + offset % extent[ix, 0]
        y = low[ix, 1] + offset // extent[ix, 0]
        a, b, c = projected[ix].transpose(1, 2, 0)
        u, v, w = b - a
        q, r, s = c - a
        den = u*r - q*v
        dx, dy = x - a[0], y - a[1]
        with np.errstate(divide='ignore', invalid='ignore'):
            m, n = (r*dx - q*dy)/den, (u*dy - v*dx)/den
            keep = (m >= 0) & (n >= 0) & (m+n <= 1) & (abs(den) > 1e-10)
            z = (a[2] + m*w + n*s)[keep]
        pixel = (x+y*size)[keep]
        np.maximum.at(depth, pixel, z)
        visible = depth[pixel] == z
        owner[pixel[visible]] = ix[keep][visible]
    return np.bincount(owner[owner >= 0], minlength=len(tri))


def select_targets(rows, global_requests=None):
    """Default: local trace. With a global trace: only additional requested GLBs.

    The two reports are disjoint by runtime path. The selection threshold
    applies to material groups, not to an entire model or all of its LODs.
    """
    targets = defaultdict(dict)
    seen = set()
    local = set()
    for row in rows:
        path = stage.runtime_path(row['GLB'])
        seen.add(path)
        if row['status'] == 'trace':
            local.add(path)
        if global_requests is None:
            if row['status'] != 'trace':
                continue
        elif row['status'] == 'trace' or path not in global_requests:
            continue
        if '/robots/' in row['GLB'] and row['source'] == 'factor':
            targets[row['GLB']][row['material']] = 'factor'
        elif row['source'] == 'maps' and float(row['stretch4_pct']) > 3:
            targets[row['GLB']][row['material']] = 'UV>4'
    if not local:
        raise ValueError('No local trace. Run audit.py with a native model log first.')
    if global_requests is not None:
        missing = set(global_requests) - seen
        if missing:
            raise ValueError(f'Global paths missing from material inventory: {sorted(missing)}')
    return targets


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--global-log', type=Path, help=(
        'Write exposure-global.tsv for global requests absent from the local trace. '
        'Read together with exposure.tsv. Validate all uploads separately with global_trace.py.'))
    args = parser.parse_args()
    requests = None
    if args.global_log:
        requests = check_trace(args.global_log.read_text(encoding='utf-8-sig'), *catalog())
    with (OUT/'materials.tsv').open(encoding='utf8') as f:
        targets = select_targets(csv.DictReader(f, delimiter='\t'), requests)
    output = OUT / ('exposure-global.tsv' if requests is not None else 'exposure.tsv')
    angles = [(0, .35, -1), (1, .35, 0), (0, .35, 1), (-1, .35, 0), (.1, 1, -.1)]
    with output.open('w', encoding='utf8', newline='') as f:
        out = csv.writer(f, delimiter='\t', lineterminator='\n')
        out.writerow('GLB material selection triangles m2 max_cm2 min_xyz_m max_xyz_m front_px right_px back_px left_px top_px max_pct node/primitive/triangle'.split())
        for path, groups in targets.items():
            raw = (ROOT/path).read_bytes()
            doc = stage.glb_document(raw, path)
            binary = memoryview(raw)[28+struct.unpack_from('<I', raw, 12)[0]:]
            parts = list(triangles(doc, binary))
            tri = np.concatenate([p[3] for p in parts])
            counts = np.stack([first_hit(tri, v) for v in angles])
            for name, mode in groups.items():
                mask = np.concatenate([p[5] & (p[2] == name) for p in parts])
                faces = tri[mask]
                area = np.concatenate([p[4] for p in parts])[mask]
                visible = counts[:, mask].sum(axis=1)
                largest = max((a[j], f'{node}/{prim}/{j}') for node, prim, mat, _, a, sel in parts
                              if mat == name for j in np.flatnonzero(sel))
                bounds = [','.join(f'{v:.3f}' for v in fn(faces, axis=(0, 1))) for fn in (np.min, np.max)]
                out.writerow([path, name, mode, len(area), round(area.sum(), 6),
                              round(largest[0]*10000, 3), *bounds, *visible,
                              round(100*(visible/counts.sum(axis=1)).max(), 4), largest[1]])


if __name__ == '__main__':
    main()
