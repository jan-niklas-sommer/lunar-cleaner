"""Waldplanet snow melters. Metres, +Y up, -Z forward.

Ground carries the fixed plumbing. The two joints and their outlet children
use local coordinates so the same transforms drive animated meshes and FX.
"""
from math import cos, sin, tau

from meshkit import X, Y, Z, fillet, rect

SIDES = (-1, 1)
FWD = (0, 0, -1)
DOWN = (0, -1, 0)
ZERO = (0, 0, 0)


def roof_union(m, y, z, deck, livery):
    # The lower casting remains still, including both outer pipe glands.
    # A bronze journal and a narrower centre post pass through the split.
    origin = (0, y, z)
    m.extr("Trim", rect(-.47, -.409, .47, .409, .197, 7), deck-.022, deck+.068,
           (0, 0, z), X, Z, Y, bevel=.033)
    for s in SIDES:
        for t in SIDES:
            m.disc("Steel", (s*.342, deck+.054, z+t*.285), Y, .041, .039, .006, 6)
    m.lathe(livery, [(0, deck-y+.044), (.357, deck-y+.044), (.382, deck-y+.084),
                     (.372, -.107), (.337, -.063), (.300, -.044), (0, -.044)], origin, Y, 44, 58)
    m.disc("Copper", (0, y-.071, z), Y, .346, .058, .015, 40)
    m.disc("Dark", (0, y-.033, z), Y, .287, .086, .009, 40)
    m.node("Joint_HeatYaw", "Ground", origin)
    m.lathe("Cream", [(0, .009), (.331, .009), (.353, .027), (.353, .063),
                      (.339, .078), (.297, .087), (0, .087)], ZERO, Y, 44, 55)
    m.disc("Trim", (0, .071, 0), Y, .308, .079, .026, 36)
    # A clocking mark makes yaw legible against the stationary flange.
    m.box("Accent", (0, .046, -.345), (.083, .056, .031), .009)


def steam(m, parent):
    # The visible riser lands on the original reservoir ahead of its first
    # strap. The low return has room to pass under the rotating carrier.
    m.node("Feed_Steam", parent)
    m.lathe("Trim", [(0, 0), (.153, 0), (.158, .068), (.123, .118),
                     (.092, .127), (0, .127)], (0, 3.025, .81), Y, 28, 54)
    m.tube("Copper", [(0, 3.115, .81), (0, 3.292, .81), (0, 3.292, .286),
                      (0, 3.155, -.26), (0, 3.155, -.911)], .077, 18, .133)
    for z, h in ((.538, 3.292), (-.407, 3.155)):
        m.disc("Tank", (0, h, z-.066), Z, .102, .132, .02, 24)
        m.disc("Cream", (0, h, z-.025), Z, .106, .05, .01, 24)
    m.box("Trim", (0, 3.053, -.528), (.208, .109, .084), .021)
    m.disc("Trim", (0, 3.155, -.774), Z, .114, .098, .017, 24)
    roof_union(m, 3.27, -1.15, 3.005, "Tank")

    # Rotating fork. A cutaway at the front of the crossbar clears the
    # bell as it dips. Its kingpins share the pitch axis through the head.
    m.box("Tank", (0, .196, 0), (.974, .161, .255), .052)
    for s in SIDES:
        side = (s, 0, 0)
        cheek = [(-.117, .144), (.133, .144), (.247, .35), (.205, .809),
                 (.177, 1.226), (.111, 1.321), (-.069, 1.333),
                 (-.158, 1.244), (-.119, .721), (-.07, .414)]
        m.extr("Paint", fillet(cheek, .069, 5), .352, .522, ZERO, Z, Y, side, bevel=.036)
        for y, mat in ((.455, "Accent"), (.617, "Cream")):
            m.extr(mat, fillet([(-.05, y), (.215, y+.072), (.209, y+.166),
                                (-.064, y+.094)], .023, 5),
                   .509, .539, ZERO, Z, Y, side, bevel=.008)
        # Rigid branch within the yoke feeding the coaxial trunnion.
        m.tube("Copper", [(s*.221, .137, .114), (s*.437, .215, .22),
                          (s*.437, .984, .239), (s*.437, 1.18, .145)], .044, 12, .103)
        m.disc("Trim", (s*.296, 1.18, 0), side, .194, .272, .026, 32)
        m.disc("Copper", (s*.557, 1.18, 0), side, .151, .048, .014, 32)
        m.disc("Cream", (s*.597, 1.18, 0), side, .102, .036, .013, 24)
        m.disc("Accent", (s*.625, 1.18, 0), side, .061, .031, .009, 6)

    m.node("Joint_HeatPitch", "Joint_HeatYaw", (0, 1.18, 0))
    # Offset from the pivot to the forward edge of the original bell.
    m.node("Aux_SteamBell", "Joint_HeatPitch", (0, 0, .119))
    hub = ZERO
    m.disc("Trim", (0, 0, .467), Z, .203, .055, .019, 28)
    m.disc("Copper", (0, 0, .511), Z, .152, .038, .014, 28)
    m.disc("Honey", (0, 0, .541), Z, .096, .022, .011, 24)
    m.lathe("Tank", [(0, .485), (.19, .485), (.276, .426), (.323, .292),
                     (.324, .013), (.261, -.146), (.211, -.242), (0, -.242)], hub, Z, 40, 60)
    m.disc("Trim", (0, 0, -.112), FWD, .245, .5, .033, 32)
    for z in (.369, -.184, -.318, -.452):
        m.lathe("Copper", [(.191, -.043), (.281, -.036), (.295, -.017),
                           (.295, .017), (.281, .036), (.191, .043)], (0, 0, z), Z, 32, 54)
    m.lathe("Accent", [(0, .48), (.256, .48), (.273, .52), (.30, .65),
                       (.406, .814), (.473, .865), (.495, .96), (.453, 1.01),
                       (.412, 1.01), (.296, .748), (0, .731)], hub, FWD, 44, 58)
    m.lathe("Cream", [(.292, .623), (.325, .646), (.392, .74), (.369, .769)],
            hub, FWD, 40, 59)
    m.lathe("Copper", [(.423, .838), (.49, .85), (.512, .89), (.512, .981),
                       (.489, 1.028), (.418, 1.031), (.382, 1.003), (.372, .894),
                       (.423, .838)], hub, FWD, 44, 53)
    m.lathe("Dark", [(.401, 1.013), (.362, 1.016), (.29, .916), (.192, .846),
                     (0, .846)], hub, FWD, 40, 62)
    m.lathe("Honey", [(.426, 1.008), (.429, 1.037), (.404, 1.044),
                      (.374, 1.038), (.368, 1.006)], hub, FWD, 40, 54)
    m.lathe("Amber", [(0, .84), (.208, .84), (.211, .882), (.189, .902),
                      (.148, .91), (0, .917)], hub, FWD, 32, 57)
    for j in (-1, 0, 1):
        m.tube("Lamp", [(j*.087+x, y, -.915) for x, y in
                        ((-.012, -.099), (.015, -.045), (-.015, .034), (.012, .099))],
               .016, 8, .03)
    m.node("Heat_Aux", "Joint_HeatPitch", (0, 0, -.928))


def prism(m, parent):
    # The belly has a shallow curved fairing; only its compact optical drum
    # swings. The bridge and four staggered shoe pads stay on the fuselage.
    z = -1.605
    m.node("Feed_Belly", parent)
    bow = [(-.56, .752), (-.465, .786), (.465, .786), (.56, .752),
           (.472, .695), (.21, .684), (-.21, .684), (-.472, .695)]
    m.extr("Paint", fillet(bow, .031, 5), z-.228, z+.254, bevel=.023)
    for s in SIDES:
        side = (s, 0, 0)
        brace = [(.37, .702), (.483, .757), (.556, .834),
                 (.612, .813), (.579, .726), (.507, .684)]
        for dz in (-.136, .14):
            m.extr("Copper", fillet([(s*x, y) for x, y in brace], .018, 4),
                   z+dz-.029, z+dz+.029, bevel=.009)
        m.box("Accent", (s*.464, .724, z), (.108, .088, .453), .037)
        m.disc("Steel", (s*.504, .735, z), side, .032, .027, .006, 8)
    m.disc("Trim", (0, .711, z), DOWN, .224, .035, .012, 36)
    m.disc("Copper", (0, .682, z), DOWN, .202, .023, .009, 32)
    m.disc("Dark", (0, .673, z), DOWN, .138, .046, .008, 32)
    m.node("Joint_HeatYaw", "Ground", (0, .655, z))
    m.disc("Cream", (0, -.006, 0), DOWN, .187, .031, .011, 32)
    m.extr("Paint", rect(-.344, -.084, .344, .084, .056, 5), -.056, -.016,
           ZERO, X, Z, Y, bevel=.014)
    for s in SIDES:
        side = (s, 0, 0)
        shoe = [(-.075, -.027), (.066, -.027), (.102, -.165),
                (.064, -.262), (-.026, -.281), (-.108, -.204)]
        m.extr("Accent", fillet(shoe, .037, 5), .282, .348, ZERO, Z, Y, side, bevel=.019)
        m.disc("Trim", (s*.232, -.195, 0), side, .089, .129, .013, 26)
        m.disc("Cream", (s*.354, -.195, 0), side, .067, .022, .007, 24)
        m.disc("Aurora", (s*.37, -.195, 0), side, .047, .026, .016, 20)
        m.tube("Copper", [(s*.299, -.037, .04), (s*.305, -.091, .102),
                          (s*.305, -.159, .097)], .013, 10, .032)

    m.node("Joint_HeatPitch", "Joint_HeatYaw", (0, -.195, 0))
    m.node("Aux_BellyPrism", "Joint_HeatPitch")

    def course(w, d, h):
        return [(w*cos(tau*i/16), h, d*sin(tau*i/16)) for i in range(16)]

    m.loft("Trim", [course(.156, .063, .088), course(.239, .102, .062),
                    course(.268, .111, .012), course(.261, .116, -.045)], 48)
    m.loft("Cream", [course(.249, .115, -.026), course(.265, .13, -.05),
                     course(.257, .13, -.079), course(.23, .113, -.085)], 51)
    tones = ("Aurora", "Ice", "Screen", "Aurora")
    m.loft(lambda k, i: tones[(i+2*k) % len(tones)],
           [course(.234, .111, -.071), course(.224, .107, -.117),
            course(.183, .087, -.147), course(.084, .043, -.165)], 8)
    for s in SIDES:
        m.tube("Copper", [(s*.129, -.054, -.109), (s*.157, -.11, -.081),
                          (s*.185, -.139, -.04), (s*.189, -.145, .025),
                          (s*.145, -.096, .084), (s*.125, -.055, .112)],
               .011, 8, .03)
    m.node("Heat_Aux", "Joint_HeatPitch", (0, -.168, 0))


def vortices(m, parent):
    # Twin deck tanks feed a common stationary roof collector. Both hard
    # lines wrap around the rear corners of the cabin, clear of the hatch.
    m.node("Feed_Tidal", parent)
    for s in SIDES:
        x = s*1.47
        m.disc("Trim", (x, 1.752, .51), Y, .119, .117, .026, 28)
        m.disc("Cream", (x, 1.848, .51), Y, .096, .071, .014, 24)
        m.tube("Copper", [(x, 1.865, .51), (x, 2.295, .51), (x, 2.295, -.225),
                          (s*.767, 2.295, -.516), (s*.456, 2.696, -.562),
                          (s*.456, 2.696, -1.237), (s*.178, 2.696, -1.51)],
               .065, 16, .167)
        m.disc("Tank", (x, 2.295, .082), Z, .091, .138, .019, 24)
        m.disc("Cream", (x, 2.295, .12), Z, .095, .052, .012, 24)
        m.box("Trim", (s*.456, 2.596, -.787), (.183, .134, .082), .025)
        m.disc("Trim", (s*.456, 2.696, -.829), Z, .084, .085, .011, 22)
        m.disc("Trim", (s*.456, 2.696, -1.202), Z, .084, .082, .01, 22)
        m.box("Trim", (s*.456, 2.593, -1.162), (.18, .122, .078), .017)
    roof_union(m, 2.85, -1.65, 2.555, "Paint")

    # Narrow pedestal in the centre gap. The drum turns on an unbroken
    # transverse axle, so both intakes keep the same tilt in every pose.
    column = [(-.151, .099), (.189, .099), (.228, .24), (.121, .738),
              (.158, 1.092), (.134, 1.209), (-.036, 1.244),
              (-.143, 1.156), (-.116, .739), (-.193, .323)]
    m.extr("Paint", fillet(column, .063, 5), -.14, .14, ZERO, Z, Y, X, bevel=.036)
    m.box("Cream", (0, .477, .014), (.294, .105, .369), .025)
    m.box("Accent", (0, .626, .006), (.291, .098, .309), .023)
    m.tube("Copper", [(0, .179, .138), (0, .311, .276), (0, .872, .236),
                      (0, 1.118, .097)], .055, 14, .104)
    for s in SIDES:
        m.disc("Trim", (s*.098, 1.12, 0), (s, 0, 0), .167, .089, .018, 24)
        m.disc("Copper", (s*.171, 1.12, 0), (s, 0, 0), .142, .032, .009, 24)
    m.disc("Trim", (0, 1.12, -.101), FWD, .119, .066, .017, 28)
    m.disc("SeaGlass", (0, 1.12, -.151), FWD, .074, .036, .015, 20)

    m.node("Joint_HeatPitch", "Joint_HeatYaw", (0, 1.12, 0))
    m.disc("Trim", (-.832, 0, 0), X, .102, 1.664, .014, 28)
    for s in SIDES:
        side = (s, 0, 0)
        m.disc("Cream", (s*.211, 0, 0), side, .129, .165, .019, 24)
        m.disc("Trim", (s*.852, 0, 0), side, .154, .122, .02, 26)
        m.disc("Copper", (s*.966, 0, 0), side, .107, .042, .015, 22)
        m.disc("Cream", (s*.994, 0, 0), side, .062, .038, .01, 6)

    # Offset from impeller faces to the pitch spindle. Both ducts are one
    # assembly, including their handed vanes and the warm axial caps.
    m.node("Aux_TidalFans", "Joint_HeatPitch", (0, 0, -.37))
    for s in SIDES:
        x = s*.61
        hub = (x, 0, 0)
        m.lathe("Paint", [(0, .693), (.113, .693), (.21, .654), (.283, .557),
                          (.335, .358), (.365, -.057), (.394, -.19), (.385, -.24),
                          (0, -.227)], hub, Z, 36, 57)
        m.lathe("Cream", [(.323, .36), (.345, .349), (.355, .217), (.34, .204)],
                hub, Z, 32, 54)
        m.lathe("Tank", [(.256, .58), (.294, .528), (.32, .437), (.309, .42)],
                hub, Z, 32, 51)
        # An exterior intake glint lets the device read from the chase view.
        m.lathe("SeaGlass", [(.13, .663), (.159, .686), (.196, .668), (.204, .64)],
                hub, Z, 32, 51)
        m.lathe("Accent", [(.336, -.068), (.39, -.098), (.404, -.142),
                           (.425, -.248), (.418, -.296), (.38, -.333), (.328, -.335),
                           (.294, -.31), (.291, -.182), (.336, -.068)], hub, Z, 40, 55)
        m.lathe("Cream", [(.394, -.154), (.417, -.165), (.43, -.235), (.408, -.248)],
                hub, Z, 40, 49)
        m.lathe("Dark", [(.306, -.32), (.281, -.32), (.251, -.249), (0, -.239)],
                hub, Z, 36, 55)
        m.lathe("SeaGlass", [(.374, -.316), (.371, -.342), (.334, -.353),
                             (.306, -.342), (.304, -.309)], hub, Z, 40, 51)
        for i in range(8):
            a = tau*i/8
            radial, vane = (cos(a), sin(a), 0), (-s*sin(a), s*cos(a), 0)
            leaf = [(.04, -.019), (.149, -.025), (.233, .014), (.263, .07),
                    (.221, .117), (.155, .068), (.095, .03), (.045, .023)]
            m.extr("Tank" if i % 2 else "SeaGlass", fillet(leaf, .013, 3),
                   .233, .299, hub, radial, vane, FWD, bevel=.011, seg=2)
        m.disc("Copper", (x, 0, -.235), FWD, .112, .073, .021, 24)
        m.lathe("SeaGlass", [(0, .296), (.082, .296), (.075, .326), (.053, .342),
                             (0, .352)], hub, FWD, 24, 55)
    m.node("Heat_Aux", "Joint_HeatPitch", (0, 0, -.73))
    m.node("Heat_Aux_L", "Joint_HeatPitch", (-.61, 0, -.73))
    m.node("Heat_Aux_R", "Joint_HeatPitch", (.61, 0, -.73))
