"""Generate native cameras for all selected plant families from NATURE_SITE records."""
import argparse
from collections import defaultdict
import json
import math
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def layout_obstacles(src):
    """Conservative bounds in metres, read only from the actual layout."""
    for body in re.findall(r'Building\s*\{([^{}]*model:\s*"[^{}]+)\}', src):
        fields = dict(re.findall(r"\b(x|z|xmin|xmax|zmin|zmax):\s*([-\d.]+),", body))
        if len(fields) != 6:
            raise ValueError(f"Unknown building bounds: {body}")
        x, z, xmin, xmax, zmin, zmax = (float(fields[k]) for k in
                                          ("x", "z", "xmin", "xmax", "zmin", "zmax"))
        yield x, z, math.hypot(max(abs(xmin), abs(xmax)), max(abs(zmin), abs(zmax)))


def plan(log, manifest, buildings=()):
    sites = defaultdict(list)
    obstacles = []
    for row in sorted(log.splitlines()):
        if not row.startswith("NATURE_SITE "):
            continue
        _, stem, tree, x, y, z, scale = row.split()
        height, radius, _ = manifest[stem]["hoehe_radius_fuss"][0]
        x, z, size = map(float, (x, z, scale))
        sites[stem].append((size, x, z, tree == "true", height, radius))
        if height * size > 0.6:
            obstacles.append((x, z, radius * size, height * size))
    if sites.keys() != manifest.keys():
        raise ValueError(f"Unmatched plant sites {sites.keys() ^ manifest.keys()}")
    for i, (stem, members) in enumerate(sorted(sites.items())):
        # Prefer open sightlines away from the edge. The proximity score
        # does not detect all occlusion by terrain, props or buildings.
        # The renderer still chooses the LOD of each placed instance.
        def options():
            for size, x, z, tree, height, radius in sorted(members, reverse=True)[:10]:
                if abs(x) > 126 or abs(z) > 126:
                    continue
                height *= size
                radius *= size
                close = max(1.70*height, 3.05*radius, 1.22*size)
                # The selector uses full three-dimensional distance divided by
                # scale. Leave headroom for the eye and the change in terrain.
                if not tree:
                    close = min(close, 5.45*size)
                distances = (close, (22 if tree else 13)*size, (54 if tree else 31)*size)
                nearby = [(a-x, b-z, r, h) for a,b,r,h in obstacles
                          if 0.01 < math.hypot(a-x, b-z) < distances[-1]+4]
                for step in range(16):
                    angle = step*math.pi/8
                    dx, dz = math.sin(angle), math.cos(angle)
                    ex, ez = x+dx*distances[-1], z+dz*distances[-1]
                    if max(abs(ex), abs(ez)) > 136:
                        continue
                    cost = -size + max(abs(x), abs(z))*0.003
                    for a, b, r in buildings:
                        t = min(distances[-1], max(0, dx*(a-x) + dz*(b-z)))
                        gap = math.hypot(a-x-dx*t, b-z-dz*t) - r
                        cost += max(0, 0.6-gap)*20
                    for a,b,r,h in nearby:
                        t = dx*a + dz*b
                        side = abs(dx*b - dz*a)
                        if t > 0 and h > height*0.28 and side < r+0.9:
                            cost += (r+0.9-side) * (8 if t <= close+1 else 1 if t <= distances[1] else 0.13)
                    yield cost, x, z, height, dx, dz, distances

        _, x, z, h, dx, dz, distances = min(options())
        for level in (2, 1, 0):
            r = distances[level]
            aim = h*0.48
            eye = min(1.72, aim+0.42*r) if level == 0 else min(2.4, r*0.36)
            values = [x+dx*r, eye, z+dz*r, x, aim, z]
            yield (f"family-{i:02}-{level} 1 day {stem} {level} "
                   + " ".join(f"{v:.5f}" for v in values) + " 0 0")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("log", type=Path)
    p.add_argument("route", type=Path)
    p.add_argument("out", type=Path)
    a = p.parse_args()
    models = ROOT / "art/claude-cozy/nature/manifest.json"
    layout = (ROOT / "src/forest_planet/preview_layout.rs").read_text(encoding="utf8")
    buildings = list(layout_obstacles(layout))
    if not buildings:
        raise ValueError("Missing village bounds")
    lines = plan(a.log.read_text(encoding="utf-8-sig"),
                 json.loads(models.read_text(encoding="utf8"))["modelle"], buildings)
    with a.out.open("w", encoding="utf8", newline="") as out:
        print(a.route.read_text(encoding="utf-8-sig").strip(), *lines, sep="\n", file=out)
