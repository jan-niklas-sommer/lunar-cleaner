"""Shape language and export helpers. Author in the glTF frame, in units of hull width.

Surfaces with the same finish share one draw per moving group. Paint is stored
as linear vertex tint, except for the repeating flexible track and the lamps.
"""

import math
import sys
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
ASSETS = REPO / "assets/models/bots"
sys.path.insert(0, str(REPO / "art"))
from meshkit import Model, X, Y, Z, add, cross, dot, fillet, mul, norm, rect, sub

__all__ = [
    "ASSETS",
    "FINISH",
    "FINISHES",
    "REPO",
    "TAU",
    "F",
    "Shell",
    "X",
    "Y",
    "Z",
    "add",
    "bearing",
    "cast",
    "cross",
    "dot",
    "mul",
    "norm",
    "rect",
    "rgba",
    "sub",
]

F = (0, 0, -1)
ZERO = (0, 0, 0)
TAU = math.tau
# Warm field enamel, blue violet recesses, copper ceramics and clear sea-glass optics.
# The contrasting shades are pigments on the same finish.
PIGMENTS = {
    "poppy": "E85D44",
    "scarlet": "AF3935",
    "wax": "FF9470",
    "brick": "92333A",
    "pumpkin": "F1A331",
    "ochre": "BD612A",
    "sun": "FFD468",
    "cider": "DF782F",
    "cream": "FFF0CD",
    "clay": "DDA878",
    "ivory": "FFF5D9",
    "biscuit": "E5CF9D",
    "lagoon": "43BFB1",
    "sea": "228A8F",
    "spruce": "295C68",
    "tide": "82DACE",
    "ink": "1B283B",
    "bilge": "233752",
    "blue": "304D64",
    "slate": "496C80",
    "rubber": "202536",
    "seal": "373950",
    "sole": "212738",
    "copper": "D07948",
    "bronze": "98472F",
    "rose": "F1A771",
    "honey": "F4B543",
    "steel": "9DB9C0",
    "pearl": "DAE2D9",
    "iron": "556679",
    "glass": "12364C",
    "window": "173049",
    "core": "FF9738",
    "coal": "942D23",
    "pupil": "A6FFEF",
    "shine": "FFFAE3",
    "lamp": "FFE09A",
    "status": "FFFFFF",
    "stem": "347572",
    "bud": "87CB76",
    "leaf": "5EBA72",
}
FINISHES = {
    # name -> metallic, roughness, constant emission
    "Enamel": (0.03, 0.44, None),
    "Hardware": (0.52, 0.33, None),
    "Elastomer": (0, 0.85, None),
    "Optics": (0.12, 0.23, None),
    "Ceramic": (0.12, 0.41, (0.66, 0.137, 0.025)),
    "Lenses": (0, 0.28, (0.55, 0.44, 0.23)),
    "Eyes": (0, 0.25, (0.37, 0.88, 0.75)),
    "Status": (0, 0.34, (0.24, 0.65, 0.49)),
    "Tread": (0, 0.84, None),
}
FINISH = {
    **dict.fromkeys(("copper", "bronze", "rose", "honey", "steel", "pearl", "iron"), "Hardware"),
    **dict.fromkeys(("rubber", "seal", "sole"), "Elastomer"),
    **dict.fromkeys(("glass", "window"), "Optics"),
    "lamp": "Lenses",
    "pupil": "Eyes",
    "shine": "Eyes",
    "status": "Status",
    "core": "Ceramic",
    "tread": "Tread",
}


def rgba(pigment, point, normal):
    if pigment in ("status", "tread"):
        return (255, 255, 255, 255)
    x, y, z = point
    # Soft value separation across the casting, like a painted overcast sky.
    # No baked directional shadow on the moving parts.
    v = min(1.0, max(0.0, y * 1.65))
    t = 0.81 + 0.16 * v + 0.065 * normal[1] + 0.025 * math.cos(8 * x + 3 * z)
    rgb = srgb(pigment)
    if pigment in ("pupil", "shine", "core", "lamp"):
        t = 1.0
    return tuple(round(min(255, max(0, c * 255 * t))) for c in rgb) + (255,)


@lru_cache(None)
def srgb(pigment):
    return tuple(
        ((v / 255.0 + 0.055) / 1.055) ** 2.4 if v > 10 else v / 3294.6 for v in bytes.fromhex(PIGMENTS[pigment])
    )


def cast(base, axis, distance):
    return add(base, mul(axis, distance))


def bearing(side):
    return (side, 0, 0)


class Shell(Model):
    def __init__(self, lod, unit, editable=False):
        super().__init__()
        self.lod = lod
        self.unit = unit
        self.origins = {}
        self.labels = {}
        self.section = ""
        self.editable = editable
        self.anchor("Ground")

    def tri(self, mat, ps, ns):
        # The authoring export keeps each individual pressing editable. The
        # game export merges by finish only within a single moving assembly.
        if not self.editable:
            return super().tri(mat, ps, ns)
        parent = self.cur
        key = f"{len(self.parts):03d}  {self.section} · {self.parts[-1][1]}"
        if key not in self.nodes:
            self.anchor(key, self.origins[parent], parent)
        self.use(key)
        super().tri(mat, ps, ns)
        self.use(parent)

    def anchor(self, key, at=ZERO, parent="Ground", name=None):
        """Specify the visible bind pose in one frame, never eyeball local pivots."""
        if key == "Ground":
            parent = None
        assert key not in self.nodes
        self.origins[key] = at
        self.labels[key] = name or key
        super().node(key, parent, sub(at, self.origins.get(parent, ZERO)))

    def q(self, high, medium, low):
        return (high, medium, low)[self.lod]

    def count(self, n):
        if n <= 6:
            return n
        return (n, max(8, round(n * 0.55 / 2) * 2), max(6, round(n * 0.34 / 2) * 2))[self.lod]

    def outline(self, color, points, d0, d1, origin=ZERO, axes=(X, Y, Z), b=0.004, holes=()):
        """Machined section, with a circular/rounded corner at every specified vertex."""
        poly = fillet(points, seg=self.q(4, 2, 1))
        self.extr(color, poly, d0, d1, origin, *axes, holes=holes, bevel=b, seg=self.q(2, 1, 1), crease=50)

    def case(self, color, c, size, b, r=None, axes=(X, Y, Z), fine=False):
        radius = b * 1.28 if r is None else r
        cs = self.q(2, 1, 1) if fine else self.q(4, 3, 2)
        seg = 1 if fine else self.q(2, 1, 1)
        if self.lod == 2 or (fine and self.lod == 1):
            b = 0
        self.box(color, c, size, b, radius, *axes, seg=seg, cs=cs)

    def spun(self, color, c, axis, profile, n=24, crease=48):
        """Turn a radial section. Hollow sections close around the bore."""
        if profile[0][0] and profile[-1][0] and profile[0] != profile[-1]:
            profile = list(profile) + [profile[0]]
        self.lathe(color, profile, c, axis, self.count(n), crease)

    def disk(self, color, c, axis, r, h, b=0, n=20):
        if b and self.lod == 0:
            b = min(h * 0.65, b)
            profile = [(0, 0), (r, 0), (r, h - b), (r - b, h), (0, h)]
        else:
            profile = [(0, 0), (r, 0), (r, h), (0, h)]
        self.spun(color, c, axis, profile, n, 58)

    def band(self, color, c, axis, ri, ro, h, b=0, n=24):
        b = min(b, (ro - ri) * 0.43, h * 0.38)
        if b and self.lod == 0:
            self.spun(color, c, axis, [(ri, 0), (ro - b, 0), (ro, b), (ro, h - b), (ro - b, h), (ri, h)], n, 60)
        else:
            self.spun(color, c, axis, [(ri, 0), (ro, 0), (ro, h), (ri, h)], n, 45)

    def pipe(self, color, path, r, roundness=0.02, n=10):
        """Constant-radius supply tube, tangent continuity through its corner fillets."""
        pts = [path[0]]
        for a, corner, c in zip(path, path[1:], path[2:]):
            da, dc = sub(a, corner), sub(c, corner)
            t = min(roundness, math.dist(a, corner) * 0.48, math.dist(c, corner) * 0.48)
            if t == 0:
                pts.append(corner)
                continue
            start = cast(corner, norm(da), t)
            stop = cast(corner, norm(dc), t)
            count = self.q(5, 3, 2)
            for i in range(count + 1):
                u = i / count
                pts.append(add(add(mul(start, (1 - u) ** 2), mul(corner, 2 * u * (1 - u))), mul(stop, u * u)))
        pts.append(path[-1])
        self.tube(color, pts, r, self.count(n))

    def panel(self, color, c, span, r, d0, d1, axes=(X, Y, F), b=0.002, border=0):
        """Window frame with an actual through opening and layered gasket."""
        a, h = span[0] / 2, span[1] / 2
        n = self.q(5, 3, 2)
        if self.lod == 2:
            b = 0
        holes = []
        if border:
            a0, h0 = a - border, h - border
            holes.append(rect(-a0, -h0, a0, h0, max(0.002, r - border), n))
        self.extr(
            color,
            rect(-a, -h, a, h, r, n),
            d0,
            d1,
            c,
            *axes,
            holes=holes,
            bevel=b,
            seg=self.q(2, 1, 1),
            crease=56,
        )
