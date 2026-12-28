"""E272 front fittings, E282 transport and E283 attachments in meshkit coordinates (metres, +Y up, -Z forward)."""
import devices
from meshkit import Z, rect

FWD = (0, 0, -1)
SIDES = (-1, 1)


def bezel(m, mat, center, r, inside, deep, segments=32):
    b = min((r-inside)*.35, deep*.32)
    m.lathe(mat, [(inside, .001), (r-b, 0), (r, b), (r, deep-b),
                  (r-b, deep), (inside+b, deep), (inside, deep-b), (inside, .001)],
            center, FWD, segments, 52)


def plate(m, mat, x, y, face, w, h, depth, corner):
    m.extr(mat, rect(x-w/2, y-h/2, x+w/2, y+h/2, corner, 5),
           -face-depth, -face, W=FWD, bevel=min(.01, depth*.3), seg=2)


def truck(m, parent):
    # The single fixed lens sits between the original towing eyes. The
    # low oval casting fits entirely within the bumper's moulded face.
    y = 1.045
    plate(m, "Dark", 0, y, -3.237, .521, .251, .054, .112)
    plate(m, "Tank", 0, y, -3.249, .469, .216, .034, .097)
    for s in SIDES:
        m.disc("Copper", (s*.181, y, -3.239), FWD, .034, .029, .008, 16)
        m.disc("Cream", (s*.181, y, -3.263), FWD, .019, .011, .004, 6)
    # Deep, dark recess leaves a visible bore around the small warm core.
    bezel(m, "Copper", (0, y, -3.233), .132, .093, .073, 36)
    m.lathe("Dark", [(0, 0), (.103, 0), (.099, .053), (.082, .053),
                     (.076, .044), (.064, .023), (.049, .016), (0, .016)],
            (0, y, -3.244), FWD, 36, 48)
    m.lathe("Amber", [(0, 0), (.057, 0), (.057, .013), (.043, .018), (0, .02)],
            (0, y, -3.252), FWD, 28, 54)
    m.node("Jacket_Steam", parent)
    # Wrap the retained reservoir in a quilted enamel steam jacket, between
    # existing straps. The dome, valve, deck supports and sight gauge stay.
    for a, b in ((1.057, 1.272), (1.812, 2.031)):
        m.lathe("Tank", [(.594, a), (.616, a+.018), (.624, a+.044),
                         (.624, b-.044), (.616, b-.018), (.594, b)], (0, 2.5, 0), Z, 44, 58)
        for z0 in (a+.047, b-.047):
            m.lathe("Copper", [(.618, -.021), (.635, -.013), (.635, .013), (.618, .021)],
                    (0, 2.5, z0), Z, 44, 46)


def hover(m, parent):
    # The single sea-green lens is captured in the raised rub rail above
    # the air cushion. The outer lip uses the same enamel as the roof fans.
    y = .59
    plate(m, "Trim", 0, y, -3.838, .548, .247, .069, .118)
    for s in SIDES:
        m.disc("Copper", (s*.222, y, -3.819), FWD, .036, .037, .008, 18)
        m.disc("Cream", (s*.222, y, -3.85), FWD, .018, .013, .004, 6)
    m.disc("Trim", (0, y, -3.776), FWD, .174, .077, .019, 40)
    bezel(m, "Accent", (0, y, -3.806), .183, .143, .095, 40)
    bezel(m, "Cream", (0, y, -3.84), .151, .119, .066, 40)
    m.lathe("Dark", [(0, 0), (.133, 0), (.127, .05), (.117, .05),
                     (.101, .034), (.079, .02), (0, .019)],
            (0, y, -3.846), FWD, 40, 54)
    m.lathe("SeaGlass", [(0, 0), (.076, 0), (.075, .017), (.061, .022), (0, .024)],
            (0, y, -3.855), FWD, 36, 58)
    # The forward feed is clamped to the deck as it turns into the collar.
    m.box("Trim", (0, .799, -3.545), (.156, .082, .116), .027)
    m.lathe("Steel", [(.022, -.024), (.043, -.017), (.043, .017), (.022, .024)],
            (0, .84, -3.51), Z, 14, 45)


# Mesh attachment coordinates only. Effect size, range, pricing and performance
# belong to the game configuration and never drive geometry scaling here.
FLEET = {
    "gelaendewagen": None,
    "buschflugzeug": None,
    "unimog": (truck, (0, 1.045, -3.31), devices.steam),
    "hovercraft": (hover, (0, .59, -3.91), devices.vortices),
}


def mount(name, m, mats):
    # Retain driver and camera transforms, move the helper to the other seat.
    sx, sy, sz = m.nodes["Seat_Driver"]["at"]
    m.nodes["Seat_Helper"]["at"] = (-sx, sy, sz)
    legacy = ("Nozzle", "Effect", "NozzlePivot")
    if FLEET[name] is None:
        for key in legacy:
            assert not m.nodes.pop(key)["prims"]
            m.order.remove(key)
        return
    draw, front, device = FLEET[name]
    mats.update(Copper=("C27A4E", .60, .38), Honey=("FFB458", .14, .26, dict(glow=.28)),
                SeaGlass=("57D8CA", .24, .24, dict(glow=.25)))
    parent = "Joint_Chassis" if "Joint_Chassis" in m.nodes else "Ground"
    m.node("Front_Heat", parent)
    draw(m, parent)
    device(m, parent)
    m.node("Heat_Front", "Ground", front)
    for key in legacy:
        m.nodes[key]["at"] = front
