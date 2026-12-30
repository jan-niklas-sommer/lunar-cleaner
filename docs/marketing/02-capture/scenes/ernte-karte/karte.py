"""Static seed-42 shot map. Reads only the two neighboring camera control tables."""
from argparse import ArgumentParser
from math import acos, cos, dist, hypot, sin, sqrt
from pathlib import Path
from xml.etree import ElementTree as ET

BASE = Path(__file__).resolve().parent
MASK = 2**64 - 1
R = 2000.0


def mix(x):
    x = ((x ^ (x >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    x = ((x ^ (x >> 27)) * 0x94D049BB133111EB) & MASK
    return x ^ (x >> 31)


def random01(x):
    return (mix(x) >> 11) / 2**53


def unit(a):
    s = hypot(*a)
    return tuple(i/s for i in a)


def dot(a, b):
    return sum(i*j for i, j in zip(a, b))


def tangent(a, b):
    return unit(tuple(i - dot(a, b)*j for i, j in zip(a, b)))


def toward(a, b, d):
    return unit(tuple(i*cos(d/R) + j*sin(d/R) for i, j in zip(a, tangent(b, a))))


def node(i):
    # ForestLayout::Grid::new. Roads may cross between cube charts.
    assert 0 <= i < 6*56**2
    key = mix(42 ^ i ^ 0x4C41594F5554)
    u = i % 56 + 0.5 + (random01(key) - 0.5) * 0.62
    v = i // 56 % 56 + 0.5 + (random01(key ^ 0x91CF) - 0.5) * 0.62
    a, b = u / 28 - 1, v / 28 - 1
    return unit(((1, a, b), (-1, a, b), (a, 1, b), (a, -1, b), (a, b, 1),
                 (a, b, -1))[i // 56**2])


HOME, NEXT = node(353), node(297)
START = toward(HOME, NEXT, 10)
Z = tangent(HOME, START)
X = tuple(Z[(i+1) % 3]*START[(i+2) % 3] - Z[(i+2) % 3]*START[(i+1) % 3]
          for i in range(3))


def plane(q):
    return R*dot(q, X), R*dot(q, Z)


def vertex(u, v):
    return plane(unit((1, u/28 - 1, v/28 - 1)))


def chunk(i):
    u, v = i % 56, i // 56
    return [vertex(u+x, v+z) for x, z in ((0, 0), (1, 0), (1, 1), (0, 1))]


def triangle(i, index):
    # Interior only. Outer transition strips use a different mesh order.
    assert 0 <= index < 1800
    a = 1 + (index // 2) % 30
    b = 1 + index // 60
    q = [(0, 0), (1, 0), (0, 1)] if index % 2 == 0 else [(1, 0), (1, 1), (0, 1)]
    return [vertex(i % 56 + (a+x)/32, i // 56 + (b+y)/32) for x, y in q]


def incircle(tri):
    sides = [dist(tri[(i+1) % 3], tri[(i+2) % 3]) for i in range(3)]
    p = sum(sides)
    x, z = (sum(a*w for a, w in zip(axis, sides))/p for axis in zip(*tri))
    a, b, c = sides
    s = p/2
    return (x, z), sqrt((s-a)*(s-b)*(s-c)/s)


def strokes(name, step):
    # Nominal player path for zero-yaw cues in level walking conditions.
    rows = []
    for line in (BASE.parent/name/"controls.tsv").read_text(encoding="utf-8").splitlines():
        if line.partition("#")[0].strip():
            rows.append(tuple(map(float, line.partition("#")[0].split())))
    x, z, segments = 0, 0, []
    for (t, f, r, yaw, pitch, heat, sprint), following in zip(rows, rows[1:]):
        assert yaw == sprint == 0 and hypot(f, r) <= 1 and following[0] > t
        m = (following[0] - t) * step
        end = x + m*r, z + m*f
        if heat:
            segments.append(((x, z), end))
        x, z = end
    return segments


def path(points, project):
    return " ".join("%.2f,%.2f" % project(*p) for p in points)


def render():
    tri = triangle(297, 1283)
    center, radius = incircle(tri)
    assert abs(R * acos(dot(HOME, NEXT)) - 37.743719) < .00001
    assert dist(center, (5.062619, -18.715220)) < .00001 and abs(radius-.4) < .0001
    assert dist(plane(HOME), (0, 10)) < .0001
    assert dist(plane(NEXT), (0, -27.743)) < .001
    out = []
    add = out.append
    add('<svg xmlns="http://www.w3.org/2000/svg" width="1360" height="960" viewBox="0 0 1360 960">')
    add('<title>Feldkarte am ersten Dorf, Seed 42</title>')
    add('<desc>Interne Lagezeichnung mit zwei geplanten Fahrwegen und einer Detailaufnahme. '
        'Die Flächen sind keine Spiel- oder Umsatzbelege.</desc>')
    add('<defs><clipPath id="main"><rect x="44" y="115" width="656" height="740" rx="8"/>'
        '</clipPath><clipPath id="detail"><rect x="744" y="166" width="572" height="338" rx="8"/>'
        '</clipPath></defs>')
    add('<style>text{font-family:Segoe UI,Arial,sans-serif;fill:#143445;font-size:17px}'
        '.title{font-size:32px;font-weight:700}.head{font-size:21px;font-weight:700}'
        '.small{font-size:14px}.key{font-size:15px;font-weight:700}.muted{fill:#4c6571}</style>')

    def label(x, y, message, css=""):
        add(f'<text x="{x:.2f}" y="{y:.2f}" class="{css}">{message}</text>')

    def point(q, color, size=5, project=None):
        x, z = (project or view)(*q)
        add(f'<circle cx="{x:.2f}" cy="{z:.2f}" r="{size:.2f}" fill="{color}"/>')

    def polygon(q, fill, stroke, project):
        add(f'<polygon points="{path(q, project)}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>')

    def view(x, z):
        return 371 + x*8.6, 567 - z*8.6

    def close(x, z):
        return 1027 + (x-4.9)*204, 338 - (z+18.74)*204

    add('<rect width="1360" height="960" fill="#fcfcfa"/>')
    label(44, 52, "Feldkarte am ersten Dorf", "title")
    label(45, 84, "ForestSurfaceV1   /   Seed 42   /   Start auf der Dorfstraße   /   Interne Aufnahmeplanung", "muted")
    add('<g clip-path="url(#main)"><rect x="44" y="115" width="656" height="740" fill="#edf2f2"/>')
    for num, color in [(297, "#e1ecf2"), (353, "#fff3da")]:
        polygon(chunk(num), color, "#647d89", view)
    for x in range(-30, 40, 10):
        u, v = view(x, 0)
        add(f'<path d="M{u:.1f} 115 V855" stroke="#324758" opacity=".14"/>')
        label(u-10, 844, str(x), "small muted")
    for z in range(-20, 51, 10):
        u, v = view(0, z)
        add(f'<path d="M44 {v:.1f} H700" stroke="#324758" opacity=".14"/>')
        label(51, v-4, str(z), "small muted")
    label(80, 148, "+Z zum Dorf", "key")
    label(614, 843, "+X rechts", "key")
    label(133, 382, "353", "head")
    label(307, 773, "297", "head")
    add(f'<polyline points="{path([plane(HOME), plane(NEXT)], view)}" fill="none" stroke="#809599" '
        'stroke-width="6" stroke-dasharray="8 5"/>')
    for name, step, paint in [("ernte-tal", .7, "#2c8278"), ("ernte-hain", .3, "#4261ac")]:
        for seg in strokes(name, step):
            add(f'<polyline points="{path(seg, view)}" fill="none" stroke="{paint}" stroke-width="1.4"/>')
    for i in (212, 213, 214, 215):
        polygon(triangle(353, i), "#c34b53", "#c34b53", view)
    point(plane(HOME), "#153648", 4)
    point((0, 0), "#153648", 5)
    label(292, 557, "Start", "key")
    label(278, 489, "Dorf", "key")
    point(center, "#d66423", 7)
    label(431, 734, "Keim", "key")
    # Measured support origins from CAMERA HUT, plus two observed job candidates.
    for q, title, offset in [((-9.637,-5.756), "Schuppen", -87), ((6.024,24.082), "Förster", 12),
                             ((-9.836,12.839), "Kräuter", -76), ((15.631,16.824), "Fischer", 12)]:
        u, v = view(*q)
        point(q, "#805939", 5)
        label(u+offset, v+5, title, "small")
    for q in [(2.71549,45.01103), (-2.31678,40.70991)]:
        point(q, "#7b4c8d", 6)
    label(414, 191, "Auftragsprüfung", "key")
    add('</g>')
    label(744, 139, "297   /   Dreieck 1283", "head")
    add('<g clip-path="url(#detail)"><rect x="744" y="166" width="572" height="338" fill="#f3f5f5"/>')
    for j in (1220,1221,1222,1223,1280,1281,1282,1284,1285,1342,1343,1344,1345):
        polygon(triangle(297, j), "#e8eff2", "#b4cbd2", close)
    polygon(tri, "#fce8ce", "#a56832", close)
    point(center, "#f7ba82", radius*204, close)
    point(center, "#9a420e", 4, close)
    label(771, 199, "X +5,063 m    Z −18,715 m", "key")
    label(771, 483, "Inkreis 40 cm   /   Maßstab 204 px pro Meter", "small")
    add('</g>')
    label(744, 554, "Weg und Messpunkte", "head")
    for i, (color, detail) in enumerate((
        ("#4261ac", "Hain · geplanter Weg mit Sturmfeuerzeug"),
        ("#2c8278", "Tal · alternative Strecke mit Bunsenbrenner"),
        ("#c34b53", "Dreiecke 212 bis 215 des abgebrochenen Laufs"),
        ("#7b4c8d", "Zwei bei der Ortsprüfung vermessene Positionen"),
        ("#805939", "Gebäudeursprung aus der Kameramessung"),
        ("#d66423", "Keim · Ziel der ersten Wärmeberührung in 297"))):
        y = 597 + i*37
        add(f'<circle cx="752" cy="{y-6}" r="6" fill="{color}"/>')
        label(773, y, detail)
    label(744, 826, "Beide Wege überlappen sich. Getrennte Spielstände verwenden.", "small muted")
    label(744, 849, "Jede Auszahlung und jeder Auftrag brauchen den eigenen Spielbeleg.", "small muted")
    label(44, 899, "Rasterweite 10 m  ·  Körperradius 2.000 m  ·  Rechtsachse aus der anfänglichen Blickrichtung", "muted")
    label(44, 928, "Schematische Projektion. Gelände, Gehblockaden und Schneekonturen prüft die Spielaufnahme.", "small muted")
    add('</svg>')
    svg = "\n".join(out) + "\n"
    ET.fromstring(svg)
    return svg


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--render", action="store_true", help="Write the adjacent technical diagram.")
    target = BASE / "felder.svg"
    if parser.parse_args().render:
        target.write_text(render(), encoding="utf-8", newline="\n")
    else:
        if target.read_text(encoding="utf-8") != render():
            raise SystemExit("Map differs from measured basis or control tables")
        print("Checked axes, road, target, cue files and field map.")
