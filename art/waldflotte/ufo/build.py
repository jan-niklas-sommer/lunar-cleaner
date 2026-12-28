"""E274 • Sonnenwende. Original mesh in metres, +Y up, -Z forward.

Run with python -B art/waldflotte/ufo/build.py from the project root.
The model is authored as continuous turned surfaces with inlaid colour zones.
All attachment points live directly in the vehicle coordinate system.
"""
from math import cos, sin, pi, tau
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "art"))
from meshkit import Model, X, Y, add, dot, norm, mul, fillet

DEST = ROOT / "assets/models/waldflotte/ufo"
ANCHORS = {
    "Heat_Down": (0, 0, 0),
    "Seat_Driver": (-.56, 2.08, 0),
    "Seat_Helper": (.56, 2.08, 0),
    "Camera": (-.56, 2.86, -.16),
    "Joint_Halo": (0, .27, 0),
}

# Ceramic enamel, oiled saddle leather, brushed metal and opal glass.
# Emissive factors stay within the glTF core range without extensions.
PALETTE = {
    "Paint":     ("439C99", .10, .32),
    "Sea":       ("24676F", .16, .33),
    "Cream":     ("FFE7BA", .04, .37),
    "Accent":    ("EB6942", .06, .34),
    "Cabin":     ("4F6165", .04, .75),
    "Trim":      ("28333E", .24, .45),
    "Rubber":    ("182431", .0, .74),
    "Brass":     ("E7A357", .55, .34),
    "Copper":    ("B9633B", .48, .39),
    "Seat":      ("AD5436", .0, .78),
    "Piping":    ("EEA262", .0, .70),
    "Lamp":      ("FFE6A5", .02, .22, dict(glow=.95)),
    "Amber":     ("FF8D38", .03, .27, dict(glow=.63)),
    "Aqua":      ("85F4E6", .07, .19, dict(glow=.85)),
    "Heat_Lens": ("FFD991", .12, .17, dict(glow=.49)),
    "Glass":     ("67C3D0", .09, .09, dict(alpha=.29)),
}


def radial(a):
    return sin(a), 0, -cos(a)


def tangent(a):
    return cos(a), 0, sin(a)


def polar(a, r, h):
    return sin(a)*r, h, -cos(a)*r


class Saucer(Model):
    def __init__(self, lod):
        super().__init__()
        self.lod = lod
        self.n = (144, 72, 48)[lod]
        self.node("Ground")
        for name, pos in ANCHORS.items():
            self.node(name, "Ground", pos)
        self.use("Ground")

    def turn(self, profile, segments=None, crease=.70):
        """One skin, ordered from bottom to top along its meridian.

        Each row carries the coating for the interval to the next row.
        Adjacent colours share their exact boundary and tangent.
        """
        steps = segments or self.n
        self.parts.append((self.cur, "Profile", []))
        ring = [radial(tau*i/steps) for i in range(steps)]
        ns = [norm((b[1]-a[1], a[0]-b[0], 0)) for a, b in zip(profile, profile[1:])]
        offset = self.nodes[self.cur]["at"][1]

        def vertex(row, normal, direction):
            radius, h = row[:2]
            point = add(mul(direction, radius), (0, h-offset, 0))
            normal = add(mul(direction, normal[0]), (0, normal[1], 0))
            return point, normal

        for k, (a, b) in enumerate(zip(profile, profile[1:])):
            n = ns[k]
            left = ns[k-1] if k else n
            right = ns[k+1] if k+1 < len(ns) else n
            na = norm(add(n, left)) if dot(n, left) > crease else n
            nb = norm(add(n, right)) if dot(n, right) > crease else n
            if a[0] == 0:
                na = (0, -1, 0)
            if b[0] == 0:
                nb = (0, 1, 0)
            for i, d in enumerate(ring):
                e = ring[(i+1) % steps]
                mat = a[2]((i+.5)/steps) if callable(a[2]) else a[2]
                quad = (vertex(a, na, d), vertex(a, na, e),
                        vertex(b, nb, e), vertex(b, nb, d))
                self.quad(mat, *zip(*quad))

    def hull(self):
        def petals(t):
            # Twelve alternating inlaid sun rays, directional coral bow + aft gangway.
            sector = int(12*t+.5) % 12
            if sector == 0:
                return "Accent"
            if sector == 6:
                return "Sea"
            return "Paint" if sector % 2 else "Sea"

        def lining(t):
            return "Copper" if int(12*t+.5) % 12 == 0 else "Brass"

        def flutes(t):
            return "Sea" if (12*t+.25) % 1 < .5 else "Trim"

        # From the pole of the lens through the bearing recess, lower dish and
        # edge bead all the way up to the open cockpit and the recessed floor.
        profile = [
            (0, 0, "Heat_Lens"), (.36, .012, "Heat_Lens"), (.68, .045, "Lamp"),
            (.735, .055, "Heat_Lens"), (.94, .096, "Heat_Lens"),
            (1.13, .149, "Amber"), (1.20, .174, "Copper"),
            (1.23, .144, "Brass"), (1.29, .115, "Brass"),
            (1.355, .115, "Copper"), (1.403, .144, "Trim"),
            (1.42, .20, "Rubber"), (1.42, .50, "Rubber"),
            (2.19, .50, "Rubber"), (2.19, .235, "Trim"),
            (2.23, .20, "Brass"), (2.29, .20, "Copper"),
            (2.34, .24, "Sea"), (2.38, .32, "Sea"),
            (2.50, .368, "Cream"), (2.72, .392, "Cream"),
            (3.17, .448, "Paint"), (3.29, .468, "Sea"),
            (3.34, .49, flutes), (3.37, .557, flutes),
            (3.78, .64, "Sea"), (3.82, .602, "Brass"),
            (3.86, .60, "Cream"), (4.38, .696, "Cream"),
            (4.76, .788, "Paint"), (4.94, .85, "Sea"),
            (5.075, .913, "Sea"), (5.157, .982, "Brass"),
            (5.186, 1.028, "Brass"), (5.186, 1.066, "Copper"),
            (5.155, 1.095, "Trim"), (5.06, 1.111, "Trim"),
            (5.03, 1.14, "Rubber"), (5.03, 1.374, "Trim"),
            (5.065, 1.401, "Trim"), (5.161, 1.416, "Brass"),
            (5.20, 1.448, "Cream"), (5.20, 1.49, "Cream"),
            (5.155, 1.555, "Cream"), (5.045, 1.613, "Cream"),
            (4.875, 1.66, "Paint"), (4.68, 1.697, "Sea"),
            (4.635, 1.695, "Sea"), (4.61, 1.672, "Brass"),
            (4.51, 1.690, "Paint"), (4.47, 1.741, petals),
            (2.76, 2.036, petals), (2.654, 2.041, lining),
            (2.57, 2.055, "Cream"), (2.48, 2.115, "Cream"),
            (2.37, 2.15, "Cream"), (2.25, 2.15, "Copper"),
            (2.19, 2.137, "Brass"), (2.152, 2.103, "Rubber"),
            (2.111, 2.094, "Rubber"), (2.06, 2.098, "Cabin"),
            (1.98, 2.035, "Cabin"), (1.88, 1.74, "Cabin"),
            (1.78, 1.64, "Rubber"), (1.69, 1.62, "Cabin"), (0, 1.62),
        ]
        if self.lod == 2:
            profile = [row for i, row in enumerate(profile)
                       if i not in (1, 4, 7, 8, 15, 17, 20, 22, 24, 27,
                                    29, 31, 33, 36, 39, 43, 45, 47, 48, 54, 57, 61)]
        self.turn(profile)

    def halo(self):
        self.use("Joint_Halo")

        def rotor(t):
            # Three longer amber guides between the opal vanes break symmetry.
            s = (t*12) % 1
            if s > .76:
                return "Trim"
            return "Amber" if int(t*12) % 4 == 0 else "Aqua"

        self.turn([
            (1.46, .38, "Trim"), (1.46, .23, "Copper"), (1.49, .19, "Brass"),
            (1.58, .168, "Trim"), (1.62, .18, rotor), (1.70, .219, rotor),
            (1.94, .219, rotor), (2.02, .177, "Trim"), (2.08, .177, "Copper"),
            (2.145, .226, "Trim"), (2.15, .38, "Trim"), (2.06, .38, "Rubber"),
            (2.06, .49, "Rubber"), (1.55, .49, "Rubber"), (1.55, .38, "Trim"),
            (1.46, .38),
        ], segments=(96, 48, 48)[self.lod])
        self.use("Ground")

    def canopy(self):
        # The pane stops inside the lower rubber rebate and upper brass ferrule.
        slices = (20, 12, 7)[self.lod]
        arc = [(pi/2-.117)*j/slices for j in range(slices+1)]
        self.turn([(2.085*cos(a), 2.068+1.605*sin(a), "Glass") for a in arc],
                  segments=(96, 48, 48)[self.lod])
        self.turn([
            (0, 3.602, "Trim"), (.265, 3.602, "Trim"), (.296, 3.619, "Rubber"),
            (.31, 3.654, "Brass"), (.288, 3.696, "Brass"),
            (.221, 3.718, "Amber"), (.13, 3.735, "Lamp"), (0, 3.74),
        ], segments=(36, 24, 12)[self.lod])
        # Panoramic forward field. Two broad side ribs and the rear spine
        # carry the top cap. The feet nest inside the gasket.
        for a in (pi*.55, pi, pi*1.45):
            path = [polar(a, 2.086*cos(q), 2.068+1.605*sin(q)) for q in arc]
            self.tube("Brass", path, .039, n=(10, 7, 5)[self.lod])

    def pod(self, centre, u, v, axis, rx, ry, light):
        """Convex glass in a rolled, elliptic ceramic ferrule."""
        ring_count = (20, 10, 8)[self.lod]
        contour = [(-.055, .96), (.014, 1), (.05, .91),
                   (.05, .81), (.072, .74), (.096, .53), (.11, .26)]
        coating = ["Trim", "Brass", "Brass", "Trim", light, light]
        if self.lod == 2:
            contour = [contour[j] for j in (0, 2, 4, 6)]
            coating = ["Trim", "Brass", light]
        ell = [add(mul(u, rx*cos(tau*i/ring_count)), mul(v, ry*sin(tau*i/ring_count)))
               for i in range(ring_count)]
        rings = [[add(centre, add(mul(axis, d), mul(q, r))) for q in ell]
                 for d, r in contour]
        self.loft(lambda k, i: coating[k], rings, crease=58)

    def perimeter(self):
        # Fixed perimeter lights sit below the outer lip in the recessed belt.
        for i in range(24):
            a = tau*i/24
            if self.lod == 2 and i%2:
                continue
            lamp = "Lamp" if i%2 == 0 else "Aqua"
            if min(i, 24-i) <= 1:
                lamp = "Lamp"
            if abs(i-12) <= 1:
                lamp = "Amber"
            self.pod(polar(a, 5.025, 1.255), tangent(a), Y, radial(a),
                     .335 if i%2 == 0 else .154, .128 if i%2 == 0 else .084, lamp)
        # Recessed navigation pears above the rim, seated normal to the deck.
        for i in range(12):
            if i == 6:
                continue
            a = tau*i/12
            v = norm(add(radial(a), (0, -.1725, 0)))
            axis = norm(add(Y, mul(radial(a), .1725)))
            self.pod(polar(a, 4.002, 1.818), tangent(a), v, axis, .317, .286,
                     "Lamp" if i%2 or i == 0 else "Aqua")


    def ornament(self):
        # Embossed guide star on the bow. Its bezel is seated in the red enamel.
        across = norm((0, .1725, 1))
        up = norm((0, 1, -.1725))
        for x, scale in ((0, .349), (-.516, .122), (.516, .122)):
            if x and self.lod == 2:
                continue
            origin = (x, 1.95, -3.256)
            silhouette = [(0, 1), (.265, .258), (1, 0), (.265, -.258),
                          (0, -1), (-.265, -.258), (-1, 0), (-.265, .258)]
            for size, base, height, mat in ((1, -.043, .033, "Copper"), (.82, .02, .055, "Lamp")):
                star = fillet([(a*size*scale, b*size*scale) for a, b in silhouette],
                              .046*scale, seg=2 if self.lod == 0 else 1)
                self.extr(mat, star, base, height, origin, X, across, up,
                          bevel=.033*scale, seg=1)

        # Air intake grilles on the four darker sectors. The three slots
        # taper towards the canopy, leaving the central entry path clear.
        if self.lod == 2:
            return
        for sign in (-1, 1):
            for a in (sign*pi/3, sign*2*pi/3):
                outward = norm(add(radial(a), (0, -.1725, 0)))
                axis = norm(add(Y, mul(radial(a), .1725)))
                for j, width in enumerate((.59, .78, .97)):
                    r = 3.005+.18*j
                    origin = polar(a, r, 2.036-(r-2.76)*.1725)
                    self.box("Trim", origin, (width, .096, .046), .018, r=.041,
                             U=tangent(a), V=outward, W=axis, cs=2, seg=1)
                    if self.lod == 0:
                        self.box("Paint", add(origin, add(mul(outward, -.029), mul(axis, .024))),
                                 (width-.082, .045, .031), .012, r=.021,
                                 U=tangent(a), V=outward, W=axis, cs=2, seg=1)

        # Vented brass retainers join the two underside shells. The contact
        # radius follows the lower dish. The optical cavity stays unobstructed.
        if self.lod == 1:
            return
        for i in range(12):
            a = tau*i/12
            outward = norm(add(radial(a), (0, .185, 0)))
            axis = norm(add(mul(Y, -1), mul(radial(a), .185)))
            at = polar(a, 4.12, .65)
            self.box("Brass", at, (.41, .399, .084), .038, r=.086,
                     U=tangent(a), V=outward, W=axis, cs=2, seg=1)
            self.box("Trim", add(at, mul(axis, .046)), (.322, .305, .052), .024, r=.077,
                     U=tangent(a), V=outward, W=axis, cs=2, seg=1)
            for x in (-.074, .074):
                self.box("Amber", add(at, add(mul(axis, .070), mul(tangent(a), x))),
                         (.055, .185, .031), .012, r=.026, U=tangent(a), V=outward,
                         W=axis, cs=1, seg=1)

    def boarding(self):
        # Aft running boards are set into the slope of the shell. Four sockets
        # retain two bent handrails. Their tangential feet never pierce the glass.
        up = norm((0, 1, .1725))
        along = norm((0, -.1725, 1))

        def step(x, z, offset=0):
            return add((x, 2.036-(z-2.76)*.1725, z), mul(up, offset))

        for z in (2.91, 3.27, 3.63, 3.99, 4.29):
            self.box("Trim", step(0, z), (.84, .07, .19), .026, r=.033,
                     V=up, W=along, seg=1, cs=1)
            if self.lod == 0:
                self.box("Brass", step(0, z+.052, .037), (.68, .022, .027),
                         .008, r=.01, V=up, W=along, seg=1, cs=1)
        for hand in (-1, 1):
            x = hand*.543
            for z in (2.84, 4.17):
                self.disc("Copper", step(x, z, -.05), up, .115, .127, .025, 12)
            path = [step(x, 2.84, .055), step(x, 2.84, .357),
                    step(x, 3.63, .357), step(x, 4.17, .245), step(x, 4.17, .055)]
            self.tube("Brass", path, .044, (10, 7, 5)[self.lod], bend=.17)
        if self.lod < 2:
            # Front hinge barrel and two lugs, rear latch with a recessed grip.
            for hand in (-1, 1):
                x = .64*hand
                self.box("Copper", (x, 2.14, -2.046), (.122, .16, .263), .034,
                         U=tangent(.31*hand), W=radial(.31*hand), seg=1, cs=2)
                self.disc("Brass", (x-.104, 2.186, -2.019), X, .075, .208, .017, 16)
            self.box("Trim", (0, 2.14, 2.235), (.53, .105, .31), .044, seg=1)
            self.box("Accent", (0, 2.21, 2.212), (.35, .092, .215), .033, seg=1)

    def chairs(self):
        for x in (-.56, .56):
            # Keep the two seat silhouettes behind the glass even at distance.
            if self.lod == 2:
                self.box("Trim", (x, 1.775, .025), (.309, .342, .282), .031, cs=1, seg=1)
                self.box("Seat", (x, 1.984, -.064), (.675, .192, .61), .066, cs=1, seg=1)
                self.box("Cream", (x, 2.343, .31), (.66, .79, .205), .075,
                         r=.146, V=norm((0, 1, .129)), W=norm((0, -.129, 1)), cs=1, seg=1)
                continue
            # Swivel pedestal, underside pan, separate squab and backrest.
            self.disc("Trim", (x, 1.60, .01), Y, .276, .105, .027, 20)
            self.disc("Copper", (x, 1.68, .01), Y, .147, .264, .026, 16)
            fine = self.lod == 0
            detail = dict(seg=2 if fine else 1, cs=3 if fine else 1)
            self.box("Trim", (x, 1.908, -.04), (.66, .119, .625), .05, **detail)
            self.box("Seat", (x, 2.009, -.064), (.675, .142, .61), .052, r=.061, **detail)
            lean, back = norm((0, 1, .129)), norm((0, -.129, 1))
            self.box("Seat", (x, 2.343, .298), (.66, .79, .176), .075,
                     r=.146, V=lean, W=back, **detail)
            self.box("Cream", (x, 2.343, .381), (.643, .765, .102), .044,
                     r=.133, V=lean, W=back, **detail)
            if not fine:
                continue
            for h in (-1, 1):
                self.disc("Brass", (x+.136*h, 2.691, .36), lean, .025, .139, .009, 10)
                self.box("Trim", (x+.361*h, 2.076, .116), (.068, .318, .113), .023,
                         V=lean, W=back, seg=1, cs=2)
                self.box("Seat", (x+.361*h, 2.246, -.048), (.094, .086, .52), .037,
                         seg=1, cs=2)
            self.box("Seat", (x, 2.871, .385), (.48, .207, .168), .073,
                     V=lean, W=back, **detail)
            for y in (2.23, 2.362, 2.494):
                self.box("Piping", (x, y, .21+(y-2.343)*.129), (.469, .024, .023),
                         .009, V=lean, W=back, seg=1, cs=1)
            self.box("Copper", (x, 2.357, .434), (.469, .265, .053), .021,
                     r=.058, V=lean, W=back, seg=1, cs=2)
            self.box("Brass", (x, 2.451, .479), (.419, .032, .027), .012,
                     V=lean, W=back, seg=1, cs=1)

    def instruments(self):
        v, toward = norm((0, 1, -.53)), norm((0, .53, 1))
        panel = (0, 2.256, -.95)

        def at(x, y, h):
            return add((x, panel[1], panel[2]), add(mul(v, y), mul(toward, h)))

        for x in (-.94, .94):
            self.box("Trim", (x, 1.904, -.997), (.154, .62, .225), .046, seg=1)
        self.box("Cream", panel, (2.379, .534, .296), .106, r=.152,
                 V=v, W=toward, seg=2)
        self.box("Trim", at(0, 0, .147), (2.24, .425, .078), .037, r=.117,
                 V=v, W=toward, seg=1)
        if self.lod == 2:
            return

        # Raised analogue bezels with ivory pointers and tiny luminous indices.
        for x, angle in ((-.81, .39), (-.44, -.72), (.81, 1.08)):
            self.disc("Brass", at(x, .031, .172), toward, .148, .044, .014, 24)
            self.disc("Rubber", at(x, .031, .203), toward, .125, .026, .009, 24)
            if self.lod == 0:
                for i in range(-4, 5):
                    a = .508*i
                    self.disc("Aqua" if i < 3 else "Amber",
                              at(x+.099*sin(a), .031+.099*cos(a), .222),
                              toward, .011, .016, .004, 7)
                sweep = add(mul(X, sin(angle)), mul(v, cos(angle)))
                self.tube("Cream", [at(x, .031, .234),
                          add(at(x, .031, .234), mul(sweep, .081))], .009, 8)
                self.disc("Accent", at(x, .031, .223), toward, .025, .027, .008, 10)

        self.box("Sea", at(.145, .031, .187), (.587, .276, .038), .015,
                 r=.046, V=v, W=toward, seg=1)
        for i, size in enumerate((.21, .29, .385)):
            self.box("Aqua" if i else "Amber", at(-.057+size*.5, -.029+.061*i, .207),
                     (size, .029, .021), .008, V=v, W=toward, seg=1, cs=1)
        for i in range(5):
            self.disc("Amber" if i%2 else "Paint", at(.531, -.123+i*.063, .173),
                      toward, .024, .044, .009, 10)

        # Yoke on its own column in front of the driver, below the sight line.
        stem, bank = norm((0, .19, 1)), norm((0, 1, -.19))
        root = at(-.56, -.153, .136)
        self.disc("Rubber", root, stem, .077, .251, .018, 18)
        hub = add(root, mul(stem, .244))
        for sign in (-1, 1):
            outer = add(hub, (sign*.242, 0, 0))
            self.tube("Trim", [hub, add(outer, mul(bank, -.04)),
                      add(outer, mul(bank, .154))], .033, 10, bend=.105)
            self.disc("Copper", add(outer, mul(bank, .047)), bank, .044, .136, .016, 12)
            self.disc("Amber", add(outer, mul(bank, .174)), bank, .025, .022, .008, 10)
        self.disc("Cream", hub, stem, .089, .052, .014, 20)
        self.disc("Accent", add(hub, mul(stem, .043)), stem, .048, .022, .009, 16)

    def kettle(self):
        # Insulated flask, fitted cup holder and handle on the centre bridge.
        self.box("Cabin", (0, 1.89, -.118), (.245, .56, .699), .051, seg=1)
        self.disc("Rubber", (0, 2.149, -.28), Y, .103, .096, .013, 22)
        self.lathe("Accent", [(0, 0), (.077, 0), (.077, .217), (.07, .237),
                   (.054, .251), (.054, .26), (0, .26)], (0, 2.222, -.28), Y, 20)
        self.disc("Cream", (0, 2.473, -.28), Y, .064, .055, .013, 20)
        self.tube("Brass", [(0, 2.269, -.216), (0, 2.272, -.149),
                  (0, 2.41, -.149), (0, 2.413, -.216)], .013, 8, bend=.045)

    def build(self):
        self.hull()
        self.halo()
        self.canopy()
        self.perimeter()
        self.boarding()
        self.ornament()
        self.chairs()
        self.instruments()
        if self.lod == 0:
            self.kettle()
        return self


if __name__ == "__main__":
    DEST.mkdir(parents=True, exist_ok=True)
    for level in range(3):
        model = Saucer(level).build()
        target = DEST / f"ufo_lod{level}.glb"
        model.save(target, PALETTE)
        print(target.name, model.tris(), "triangles", target.stat().st_size, "bytes")
