"""Abstände und Schnittpunkte auf der exportierten Dreiecksgeometrie.

Koordinaten in Metern des kleinen Modells. Die größere Ausführung wird
vor der Prüfung mit ihrem Einheitenfaktor in diesen Raum überführt.
"""

from itertools import combinations

import numpy as np
from mathutils.bvhtree import BVHTree


def dot(a, b):
    return np.einsum("...i,...i->...", a, b)


class Surface:
    """Dreiecksliste mit trägem BVH und unveränderten Dreiecksnummern."""

    def __init__(self, tri):
        self.tri = tri
        self.lo = tri.min(axis=(0, 1))
        self.hi = tri.max(axis=(0, 1))
        self._tree = None

    @property
    def tree(self):
        if self._tree is None:
            self._tree = BVHTree.FromPolygons(
                self.tri.reshape(-1, 3).tolist(),
                np.arange(self.tri.size // 3).reshape(-1, 3).tolist(),
                all_triangles=True,
            )
        return self._tree

    def near(self, other, gap=0):
        return (self.lo - gap <= other.hi).all() and (other.lo - gap <= self.hi).all()

    def attached(self, other, gap=0.00015):
        if not self.near(other, gap):
            return False
        if self.tree.overlap(other.tree):
            return True
        # BVH.overlap übersieht koplanare Kontaktflächen. Zusätzlich in
        # beiden Richtungen die echten Eckpunkte gegen die Gegenfläche.
        for a, b in ((self, other), (other, self)):
            p = a.tri.reshape(-1, 3)
            p = p[((p >= b.lo - gap) & (p <= b.hi + gap)).all(1)]
            for q in p:
                if b.tree.find_nearest(q, gap)[0] is not None:
                    return True
        return False

    def crossings(self, other):
        """Echte Durchtritte statt bloßer BVH-Paare. Berührung ist erlaubt."""
        if not self.near(other):
            return np.empty((0, 3))
        pairs = self.tree.overlap(other.tree)
        if not pairs:
            return np.empty((0, 3))
        ia, ib = np.array(pairs, dtype=int).T
        a, b = self.tri[ia], other.tri[ib]
        return np.concatenate([pierce(a, b), pierce(b, a)])


def pierce(a, b):
    # Möller-Trumbore für alle drei gerichteten Kanten der überlappenden
    # Dreiecke. Endpunkte sowie reine Kantenberührungen ausnehmen.
    d = np.roll(a, -1, axis=1) - a
    u, v = (b[:, 1:] - b[:, :1]).transpose(1, 0, 2)
    s = a - b[:, :1]
    p, q = np.cross(d, v[:, None]), np.cross(s, u[:, None])
    det = dot(u[:, None], p)
    det[np.abs(det) < 1e-16] = np.nan
    x, y, t = dot(s, p) / det, dot(d, q) / det, dot(v[:, None], q) / det
    eps = 1e-6
    hits = (x > eps) & (y > eps) & (x + y < 1 - eps) & (t > eps) & (t < 1 - eps)
    # Am tangentialen Kontakt (z.B. Rolle mit Band) können sich gerundete
    # float32-Punkte um einige Nanometer überdecken. Ein Durchtritt muss
    # auf beiden Seiten mindestens 0,2 µm senkrecht zur Fläche erreichen.
    area = np.linalg.norm(np.cross(u, v), axis=1)
    hits &= np.minimum(t, 1 - t) * abs(det) > 2e-7 * area[:, None]
    return a[hits] + t[hits, None] * d[hits]


def topology(tri):
    """UV- und Materialgrenzen geometrisch verschweißen, Inseln bestimmen."""
    _, ix = np.unique(np.rint(tri.reshape(-1, 3) * 1e6).astype(np.int64), axis=0, return_inverse=True)
    faces = ix.astype(np.int64, copy=False).reshape(-1, 3)
    count = int(ix.max()) + 1
    a, b = faces.ravel(), np.roll(faces, -1, axis=1).ravel()
    code, multiplicity = np.unique(a * count + b, return_counts=True)
    unmatched = np.setdiff1d(code, (code % count) * count + code // count)
    parent = np.arange(count)
    while True:
        root = parent[faces].min(1)
        new = parent.copy()
        np.minimum.at(new, a, root.repeat(3))
        new = new[new]
        if np.array_equal(new, parent):
            break
        parent = new
    _, groups = np.unique(root, return_inverse=True)
    groups = groups.ravel()
    vol = dot(tri[:, 0], np.cross(tri[:, 1], tri[:, 2])) / 6
    return groups, {
        "unmatched_edges": len(unmatched),
        "repeated_halfedges": int((multiplicity > 1).sum()),
        "inverted_or_flat_islands": int((np.bincount(groups, vol) <= 0).sum()),
        "duplicate_triangles": len(tri) - len(np.unique(np.sort(faces), axis=0)),
    }


def disconnected(islands):
    """Kontaktgraph inklusive über mehrere Kleinteile abgestützter Aufbauten."""
    parent = list(range(len(islands)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for a, b in combinations(range(len(islands)), 2):
        i, j = root(a), root(b)
        if i != j and islands[a].attached(islands[b]):
            parent[j] = i
    groups = {}
    for i, island in enumerate(islands):
        groups.setdefault(root(i), []).append(island)
    clusters = sorted(groups.values(), key=lambda g: sum(len(m.tri) for m in g))
    return clusters[:-1]


def overlap_2d(a, b):
    """Fläche der Schnittmenge zweier parallel projizierter Dreiecke."""
    poly = list(a)
    for start, end in zip(b, b[[1, 2, 0]]):
        if not poly:
            return 0
        e = end - start
        n = np.array([-e[1], e[0]])
        out = []
        p = poly[-1]
        x = (p - start) @ n
        for q in poly:
            y = (q - start) @ n
            if (x < 0) != (y < 0):
                out.append(p + (q - p) * (x / (x - y)))
            if y >= 0:
                out.append(q)
            p, x = q, y
        poly = out
    return abs(sum(p[0] * q[1] - p[1] * q[0] for p, q in zip(poly, poly[1:] + poly[:1]))) * 0.5


def parallel_faces(tri, island_id, tolerance=0.0001, area=5e-8):
    """Gleichgerichtete nahezu koplanare Flächen desselben oder verschiedener Bauteile.

    Der erste Durchgang prüft alle Inselpaare mit überlappenden Hüllen.
    Danach folgen Dreiecksboxen, Normale, Ebenenabstand und wirkliche
    Schnittfläche. Auch gleiche Materialien werden geprüft.
    """
    normals = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    lo, hi = tri.min(1), tri.max(1)
    parts = [np.flatnonzero(island_id == k) for k in np.unique(island_id)]
    low, high = np.array([lo[i].min(0) for i in parts]), np.array([hi[i].max(0) for i in parts])
    for i, indices in enumerate(parts):
        neighbors = np.flatnonzero(((low <= high[i] + tolerance) & (high >= low[i] - tolerance)).all(1))
        for j in neighbors[neighbors >= i]:
            left = np.maximum(low[i], low[j]) - tolerance
            right = np.minimum(high[i], high[j]) + tolerance

            def possible(ids, upper=right, lower=left):
                return ids[((lo[ids] <= upper) & (hi[ids] >= lower)).all(1)]

            a, b = possible(indices), possible(parts[j])
            if not len(b):
                continue
            batch = max(1, 150000 // len(b))
            for offset in range(0, len(a), batch):
                c = a[offset : offset + batch]
                x, y = np.where(
                    ((lo[c, None] <= hi[b] + tolerance) & (hi[c, None] >= lo[b] - tolerance)).all(axis=2)
                )
                x, y = c[x], b[y]
                if i == j:
                    unique = x < y
                    x, y = x[unique], y[unique]
                aligned = dot(normals[x], normals[y]) > 0.99995
                x, y = x[aligned], y[aligned]
                near = np.abs(dot(tri[y] - tri[x, :1], normals[x, None])).max(1) < tolerance
                x, y = x[near], y[near]
                if i == j:
                    # Nachbarflächen mit gemeinsamen Stützpunkten aus
                    # dieser Näherungsprüfung ausnehmen. Exakte Duplikate
                    # prüft topology separat.
                    shared = np.any(np.all(tri[x, :, None] == tri[y, None], axis=3), axis=(1, 2))
                    x, y = x[~shared], y[~shared]
                for m, n in zip(x, y):
                    k = np.argmax(abs(normals[m]))
                    axes = [(k + 1) % 3, (k + 2) % 3]
                    if normals[m, k] < 0:
                        axes.reverse()
                    overlap = overlap_2d(tri[m][:, axes], tri[n][:, axes]) / abs(normals[m, k])
                    if overlap > area:
                        yield m, n, overlap
