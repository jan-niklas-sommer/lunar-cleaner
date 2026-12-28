"""Original E272 fittings in meshkit coordinates (metres, +Y up, -Z forward)."""
from math import cos, sin, tau

from meshkit import X, Y, Z, add, fillet, norm, rect

FWD = (0, 0, -1)
SIDES = (-1, 1)


def ribbon(m, material, half, height, depth, return_corner=False):
    """Sweep a softly folded strip from one cheek to the other.

    Stations are (x, y, z) on the face. The return is embedded in the shell.
    A station can taper locally by adding a fourth (scale) component.
    """
    rings = []
    for x, y, z, *taper in [(-x, *rest) for x, *rest in half[:0:-1]] + half:
        h = height * (taper[0] if taper else 1) / 2
        b = min(.012, h * .55, depth * .36)
        section = [(h-b, 0), (h, b), (h, depth-b), (h-b, depth),
                   (-h+b, depth), (-h, depth-b), (-h, b), (-h+b, 0)]
        # Fold the terminal cap into the side of the bumper. Only its leading
        # edge touches the extremal plane, never two coincident end faces.
        fold = .18 * (1 if x > 0 else -1) if return_corner and abs(x) == half[-1][0] else 0
        rings.append([(x-fold*v, y+u, z+v) for u, v in section])
    m.loft(material, rings, 48)


def bezel(m, mat, center, r, inside, deep, segments=32):
    b = min((r-inside)*.35, deep*.32)
    m.lathe(mat, [(inside, .001), (r-b, 0), (r, b), (r, deep-b),
                  (r-b, deep), (inside+b, deep), (inside, deep-b), (inside, .001)],
            center, FWD, segments, 52)


def plate(m, mat, x, y, face, w, h, depth, corner):
    m.extr(mat, rect(x-w/2, y-h/2, x+w/2, y+h/2, corner, 5),
           -face-depth, -face, W=FWD, bevel=min(.01, depth*.3), seg=2)


def road(m, truck):
    # Both original bumpers are wrap-around mouldings with sloping corners.
    # This warm edge replaces their front inserts, not the structural bumper.
    width, cy, z, h, end = ((1.22, 1.045, -3.25, .234, -3.01) if truck else
                           (1.06, .68, -2.50, .186, -2.28))
    shoulder = width - (.18 if truck else .16)
    path = [(0, cy, z+.012), (shoulder-.04, cy, z+.012),
            (shoulder, cy, z+.019), (width-.054, cy, z+.102, .94),
            (width-.018, cy, z+.139, .83), (width-.004, cy, end-.034, .77),
            (width, cy, end, .59)]
    ribbon(m, "Steel", path, h, .066, return_corner=True)
    ribbon(m, "Dark", [(x, y, a-.008, *t) for x, y, a, *t in path[:-1]], h-.029, .042)
    for s in SIDES:
        # Rounded return runs to within one centimetre of the edge guard.
        accent = [(x, y+s*(h/2-.037), a-.019, *t) for x, y, a, *t in path[:-2]]
        ribbon(m, "Honey", accent, .022, .025)
        m.disc("Steel", (s*(shoulder-.04), cy, z+.024), FWD, .024, .031, .005, 8)
        m.disc("Dark", (s*(shoulder-.04), cy, z-.004), FWD, .009, .007, .002, 6)
    return cy, z


def rover(m, parent):
    cy, z = road(m, False)
    # The clay-coloured housings repeat the height of the old tow eyes.
    for s in SIDES:
        for i in range(5):
            x = s*(.355+i*.091)
            m.box("Copper", (x, cy, z+.002), (.056, .089, .022), .008,
                  U=norm((1, -.32*s, 0)), V=norm((.32*s, 1, 0)))
            m.box("Amber", (x, cy, z-.009), (.023, .074, .008), .003,
                  U=norm((1, -.32*s, 0)), V=norm((.32*s, 1, 0)))
    m.node("Aux_TwinLens", parent)
    plate(m, "Trim", 0, cy, z-.025, .571, .211, .071, .095)
    for s in SIDES:
        x = s*.148
        bezel(m, "Copper", (x, cy, z-.007), .109, .080, .044)
        bezel(m, "Cream", (x, cy, z-.025), .082, .068, .024)
        m.lathe("Honey", [(0, 0), (.073, 0), (.073, .021), (.059, .030),
                          (.029, .037), (0, .039)], (x, cy, z-.018), FWD, 28, 62)
        # Three small highlights are moulded as a single crescent on each lens.
        m.tube("Lamp", [(x+.05*cos(t), cy+.05*sin(t), z-.051)
                        for t in (1.64, 1.89, 2.14, 2.39, 2.64)], .007, 6)
    m.disc("Copper", (0, cy, z-.016), FWD, .034, .035, .006, 12)
    m.disc("Amber", (0, cy, z-.049), FWD, .022, .011, .004, 12)


def plane(m, parent):
    # A short, upswept cradle ahead of the steerable nose strut. At z=-2.85
    # the parent cowl section has a half-width of .52 m (not the wingspan).
    arc = [(0, .880, -2.94), (.18, .880, -2.938), (.33, .90, -2.918),
           (.44, .927, -2.896, 1.17), (.49, .908, -2.875, 1.12),
           (.52, .880, -2.85, .67)]
    ribbon(m, "Paint", arc, .126, .188)
    ribbon(m, "Trim", [(x, y-.011, z-.009, *t) for x, y, z, *t in arc[:-1]], .097, .037)
    glass = arc[:-2] + [(.476, .913, -2.881, 1.10)]
    ribbon(m, "Aurora", [(x, y-.006, z-.016, *t) for x, y, z, *t in glass], .043, .025)
    for s in SIDES:
        # Raised shoulders hug the curved cowl and tie the two tips into it.
        m.extr("Paint", fillet([(s*.30, .882), (s*.50, .868), (s*.51, 1.07),
                               (s*.43, 1.125), (s*.34, 1.04)], .029, 5),
               2.69, 2.858, W=FWD, bevel=.016)
        m.disc("Cream", (s*.43, .943, -2.883), FWD, .041, .04, .006, 16)
        m.disc("Copper", (s*.43, .943, -2.92), FWD, .022, .009, .002, 8)
    m.node("Aux_Aurora", parent)
    # Offset, opalescent facets inside a blue enamel frame. The prism is
    # captured by two warm-metal end shoes and clear of the propeller plane.
    frame = [(-.244, .88), (-.18, .909), (.18, .909), (.244, .88),
             (.155, .752), (0, .699), (-.155, .752)]
    m.extr("Trim", fillet(frame, .024), 2.715, 2.928, W=FWD, bevel=.012)
    crystal = [(-.200, .855), (.200, .855), (.129, .769), (0, .722), (-.129, .769)]
    fore = [(x, y, -2.935) for x, y in crystal]
    ridge = [(x*.65, y*.60+.315, -2.957) for x, y in crystal]
    m.loft(lambda k, i: ("Aurora", "Screen", "Ice", "Aurora", "Screen")[i],
           [[(x, y, -2.90) for x, y in crystal], fore, ridge], 8)
    for s in SIDES:
        m.tube("Copper", [(s*.233, .923, -2.927), (s*.228, .851, -2.954),
                          (s*.159, .758, -2.941), (s*.159, .762, -2.794)], .015, 10, .032)


def truck(m, parent):
    cy, z = road(m, True)
    # Low, rounded heat exchangers in the restored original bumper.
    for s in SIDES:
        plate(m, "Tank", s*.623, cy, z-.012, .592, .149, .037, .058)
        for k in range(6):
            x = s*(.403+k*.087)
            plate(m, "Dark", x, cy, z-.021, .055, .113, .024, .025)
            plate(m, "Honey", x, cy, z-.027, .026, .082, .013, .012)
    m.node("Aux_Steam", parent)
    plate(m, "Copper", 0, cy, z-.033, .582, .255, .075, .093)
    plate(m, "Trim", 0, cy, z-.041, .536, .211, .04, .076)
    for j in (-1, 0, 1):
        m.tube("Cream", [(j*.112+x, cy+y, z-.041) for x, y in
                         ((-.015, -.069), (.008, -.04), (.013, -.02),
                          (-.013, .022), (-.008, .041), (.015, .068))], .013, 8, .017)
    for s in SIDES:
        m.disc("Accent", (s*.215, cy, z-.027), FWD, .03, .025, .004, 12)
    # Wrap the retained reservoir in a quilted enamel steam jacket, between
    # existing straps. The dome, valve, deck supports and sight gauge stay.
    for a, b in ((1.057, 1.272), (1.812, 2.031)):
        m.lathe("Tank", [(.594, a), (.616, a+.018), (.624, a+.044),
                         (.624, b-.044), (.616, b-.018), (.594, b)], (0, 2.5, 0), Z, 44, 58)
        for z0 in (a+.047, b-.047):
            m.lathe("Copper", [(.618, -.021), (.635, -.013), (.635, .013), (.618, .021)],
                    (0, 2.5, z0), Z, 44, 46)


def hover(m, parent):
    # Follow the forward quarter of the original rounded bow, leaving both
    # fenders and the entire air cushion clear. The corners are not straight.
    z, cy = -3.86, .59
    path = [(0, cy, z+.014), (1.15, cy, z+.014)]
    for j in range(1, 12):
        t = .922*j/11
        path.append((1.15+1.396*sin(t), cy, -2.45-1.396*cos(t)))
    path.append((2.30, cy, -3.26, .8))
    ribbon(m, "Trim", path, .202, .13)
    for s in SIDES:
        ribbon(m, "Copper", [(x, y+.067*s, a-.007) for x, y, a, *_ in path[:-1]], .029, .031)
    ribbon(m, "SeaGlass", [(x, y, a-.014) for x, y, a, *_ in path[:-1]], .060, .043)
    for s in SIDES:
        for i in range(4):
            x = (.412 + .220*i)*s
            m.box("Cream", (x, cy, z+.008), (.043, .138, .042), .010,
                  U=norm((1, -.29*s, 0)), V=norm((.29*s, 1, 0)))
        for t in (.23, .48, .73):
            axis = (s*sin(t), 0, -cos(t))
            base = add((s*1.15, cy, -2.45), (s*1.386*sin(t), 0, -1.386*cos(t)))
            m.disc("Copper", base, axis, .056, .048, .012, 16)
            m.disc("Cream", add(base, tuple(.030*v for v in axis)), axis, .037, .028, .007, 16)
    m.node("Aux_ThermalRing", parent)
    m.disc("Dark", (0, cy, -3.762), FWD, .192, .105, .02, 32)
    bezel(m, "Accent", (0, cy, -3.787), .196, .151, .099, 40)
    bezel(m, "Cream", (0, cy, -3.822), .159, .136, .068, 40)
    for i in range(9):
        t = tau*i/9
        radial, tangent = (cos(t), sin(t), 0), (-sin(t), cos(t), 0)
        blade = [(.034, -.007), (.101, .028), (.126, .039), (.129, .002), (.078, -.011)]
        m.extr("SeaGlass" if i % 3 else "Screen", fillet(blade, .005, 3),
               3.858, 3.882, (0, cy, 0), radial, tangent, FWD, bevel=.004)
    m.disc("Copper", (0, cy, -3.858), FWD, .061, .031, .006, 24)
    m.disc("SeaGlass", (0, cy, -3.885), FWD, .042, .015, .008, 24)
    # The forward feed is clamped to the deck as it turns into the collar.
    m.box("Trim", (0, .799, -3.545), (.156, .082, .116), .027)
    m.lathe("Steel", [(.022, -.024), (.043, -.017), (.043, .017), (.022, .024)],
            (0, .84, -3.51), Z, 14, 45)


# Mesh attachment coordinates only. Effect size, range, pricing and performance
# belong to the game configuration and never drive geometry scaling here.
FLEET = {
    "gelaendewagen": (rover, (1.06, .68, -2.28), -2.50, (0, .68, -2.56)),
    "buschflugzeug": (plane, (.52, .88, -2.85), -2.94, (0, .76, -2.94)),
    "unimog": (truck, (1.22, 1.045, -3.01), -3.25, (0, 1.045, -3.30)),
    "hovercraft": (hover, (2.30, .59, -3.26), -3.86, (0, .59, -3.90)),
}


def mount(name, m, mats):
    draw, (x, y, z), front, aux = FLEET[name]
    mats.update(Copper=("C27A4E", .60, .38), Honey=("FFB458", .14, .26, dict(glow=.28)),
                Aurora=("79EDC2", .1, .17, dict(glow=.28)), Ice=("BDDBFF", .1, .24, dict(glow=.23)),
                SeaGlass=("57D8CA", .24, .24, dict(glow=.25)))
    parent = "Joint_Chassis" if "Joint_Chassis" in m.nodes else "Ground"
    m.node("Front_Heat", parent)
    draw(m, parent)
    for side, sign in zip(("L", "R"), SIDES):
        m.node("Heat_Front_" + side, parent, (sign*x, y, z))
    m.node("Heat_Front", parent, (0, y, front))
    m.node("Heat_Aux", parent, aux)
    for legacy in ("Nozzle", "Effect", "NozzlePivot"):
        m.nodes[legacy]["at"] = (0, y, front)
    # In the authoring files both seats point at the driver. Place the helper
    # on the matching visible seat, retaining camera and driver transforms.
    sx, sy, sz = m.nodes["Seat_Driver"]["at"]
    m.nodes["Seat_Helper"]["at"] = (-sx, sy, sz)
