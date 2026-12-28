"""Waldplanet snow melters. Metres, Y up, -Z forward, fixed to the body."""
from math import cos, sin, tau

from meshkit import X, Y, Z, fillet, norm, rect

SIDES = (-1, 1)
FWD = (0, 0, -1)
DOWN = (0, -1, 0)


def steam(m, parent):
    # A two-cheek cradle rises out of the clear strip at the front of the
    # flatbed. The broad enamel bell clears the roof even at the bottom lip.
    m.node("Aux_SteamBell", parent)
    cy = 4.08
    hub = (0, cy, 0)
    m.box("Trim", (0, 1.86, .245), (1.36, .17, .409), .046)
    m.box("Paint", (0, 1.982, .244), (1.13, .13, .35), .036)
    for s in SIDES:
        side = (s, 0, 0)
        base = (0, 0, 0)
        for z in (.124, .354):
            m.disc("Steel", (s*.61, 1.929, z), Y, .041, .04, .005, 6)
        pillar = [(.067, 1.97), (.409, 1.97), (.382, 3.20), (.29, 3.44),
                  (.065, 3.39), (.038, 3.15)]
        m.extr("Tank", fillet(pillar, .065), .256, .456, base, Z, Y, side, bevel=.036)
        m.box("Cream", (s*.358, 2.98, .222), (.215, .126, .375), .031)
        m.tube("Copper", [(s*.405, 2.11, .26), (s*.509, 2.18, .26),
                          (s*.509, 2.78, .26), (s*.405, 2.84, .26)], .036, 12, .07)
        m.tube("Trim", [(s*.47, 2.41, .26), (s*.516, 2.41, .26)], .061, 12)
        # Rounded forks with exposed trunnions and a matching safety stripe.
        cheek = [(.013, 3.25), (.397, 3.25), (.333, 4.085),
                 (.251, 4.256), (.041, 4.239), (-.064, 4.095), (-.05, 3.88)]
        m.extr("Paint", fillet(cheek, .077), .315, .505, base, Z, Y, side, bevel=.032)
        m.extr("Accent", fillet([(.026, 3.43), (.347, 3.49), (.337, 3.666),
                                 (.022, 3.607)], .026), .494, .521, base, Z, Y, side, bevel=.009)
        center = (s*.224, cy, .139)
        m.disc("Trim", center, side, .197, .328, .026, 32)
        m.disc("Copper", (s*.542, cy, .139), side, .15, .043, .014, 32)
        m.disc("Cream", (s*.574, cy, .139), side, .099, .035, .013, 24)
        m.disc("Accent", (s*.601, cy, .139), side, .057, .025, .009, 6)
    m.box("Trim", (0, 3.295, .214), (.886, .142, .329), .042)
    # Continuous return loop from the top of the original boiler, terminating
    # inside the vessel and the warm head. Clear of the original handwheel.
    m.lathe("Trim", [(0, 0), (.185, 0), (.185, .088), (.149, .126),
                    (.142, .219), (.115, .238), (0, .238)], (0, 3.034, .802), Y, 28, 54)
    m.tube("Copper", [(0, 3.21, .802), (0, cy, .802), (0, cy, .343)], .119, 22, .304)
    for h in (3.275, 3.614):
        m.disc("Cream", (0, h, .802), Y, .148, .084, .017, 24)
    m.lathe("Tank", [(0, .485), (.19, .485), (.276, .426), (.323, .292),
                     (.324, .013), (.261, -.146), (.211, -.242), (0, -.242)], hub, Z, 40, 60)
    m.disc("Trim", (0, cy, -.112), FWD, .245, .5, .033, 32)
    for z in (.369, -.184, -.318, -.452):
        m.lathe("Copper", [(.191, -.043), (.281, -.036), (.295, -.017),
                           (.295, .017), (.281, .036), (.191, .043)], (0, cy, z), Z, 32, 54)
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
        m.tube("Lamp", [(j*.087+x, cy+y, -.915) for x, y in
                        ((-.012, -.099), (.015, -.045), (-.015, .034), (.012, .099))],
               .016, 8, .03)
    m.node("Heat_Aux", "Ground", (0, 4.08, -1.05))


def prism(m, parent):
    # Belly instrument between the steerable nose gear and luggage fairing.
    # An inverted, cut lens sits proud of the two thin, swept mounting shoes.
    m.node("Aux_BellyPrism", parent)
    z = -1.68
    center = (0, 0, z)
    m.extr("Trim", rect(-.46, -.28, .46, .39, .142, 6), .648, .778,
           center, X, Z, Y, bevel=.033)
    bow = [(-.739, .721), (-.56, .779), (.56, .779), (.739, .721),
           (.669, .604), (.42, .555), (-.42, .555), (-.669, .604)]
    m.extr("Paint", fillet(bow, .058, 5), -1.978, -1.352, bevel=.041)
    m.extr("Cream", rect(-.635, -.305, .635, .335, .176, 6), .565, .624,
           center, X, Z, Y, bevel=.018)
    # Varied refraction across three courses of glass; the keel is the actual
    # low point of the device, directly under the optical axis.
    def course(w, d, h):
        return [(w*cos(tau*i/12), h, z+d*sin(tau*i/12)) for i in range(12)]
    tones = ("Aurora", "Ice", "Screen", "Aurora")
    m.loft(lambda k, i: tones[(i+2*k) % len(tones)],
           [course(.575, .29, .60), course(.548, .271, .508),
            course(.347, .186, .465), course(.116, .079, .441)], 8)
    for s in SIDES:
        side = (s, 0, 0)
        # Wingtip shoes pinch the cradle and follow the upward curve of the
        # lower fuselage, leaving the footstep, doors and cargo hatch free.
        brace = [(.408, .733), (.535, .822), (.604, .899),
                 (.682, .883), (.75, .691), (.59, .653)]
        for dz in (-.185, .197):
            m.extr("Copper", fillet([(s*x, y) for x, y in brace], .032, 5),
                   z+dz-.047, z+dz+.047, bevel=.013)
        shoe = [(-2.024, .67), (-1.928, .806), (-1.735, .834),
                (-1.351, .738), (-1.171, .681), (-1.35, .563),
                (-1.795, .49), (-1.942, .527)]
        m.extr("Accent", fillet(shoe, .076, 5), .579, .803,
               (0, 0, 0), Z, Y, side, bevel=.047)
        inlay = [(-1.966, .656), (-1.879, .763), (-1.68, .767),
                 (-1.293, .67), (-1.75, .536), (-1.898, .567)]
        m.extr("Trim", fillet(inlay, .06, 5), .782, .826,
               (0, 0, 0), Z, Y, side, bevel=.016)
        m.disc("Cream", (s*.807, .655, -1.802), side, .124, .041, .016, 24)
        m.disc("Aurora", (s*.836, .655, -1.802), side, .087, .035, .021, 20)
        for k in range(3):
            m.box("Ice", (s*.826, .656+k*.006, -1.60+k*.072),
                  (.021, .112-k*.021, .031), .008, V=norm((0, 1, -.256)), W=norm((0, .256, 1)))
        # Braided edge guard follows the jewel facets up into the mounting shoe.
        m.tube("Copper", [(s*.339, .63, -1.927), (s*.393, .564, -1.896),
                          (s*.477, .493, -1.78), (s*.499, .49, -1.655),
                          (s*.423, .549, -1.484), (s*.338, .623, -1.443)],
               .021, 10, .061)
    m.node("Heat_Aux", "Ground", (0, .44, -1.68))


def vortices(m, parent):
    # Twin ducted rotors follow the existing deck tanks. Each has a rolled
    # inlet, a crown of handed curved vanes and a return line to its own tank.
    m.node("Aux_TidalFans", parent)
    for s in SIDES:
        x = s*1.57
        hub = (x, 2.25, 0)
        # Match the saddle to the existing tank's circular cross-section.
        contour = [(s*1.47+.432*sin(t), 1.36+.432*cos(t))
                   for t in (i*.81/10 for i in range(-10, 11))]
        contour += [(s*1.47+.289, 1.846), (s*1.47+.205, 2.044),
                    (s*1.47-.205, 2.044), (s*1.47-.289, 1.846)]
        for z in (.131, .491):
            m.extr("Trim", fillet(contour, .021, 3), z-.062, z+.062, bevel=.014)
            m.disc("Copper", (s*1.721, 1.824, z), (s, 0, 0), .053, .063, .011, 16)
            m.disc("Cream", (s*1.771, 1.824, z), (s, 0, 0), .027, .025, .006, 6)
        m.box("Accent", (x, 1.931, .294), (.446, .154, .69), .063)
        m.tube("Copper", [(x, 2.25, .519), (x, 2.25, .87), (s*1.47, 1.937, .87),
                          (s*1.47, 1.735, .87)], .071, 16, .15)
        m.disc("Trim", (s*1.47, 1.759, .87), Y, .101, .12, .019, 24)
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
        m.disc("Copper", (x, 2.25, -.235), FWD, .112, .073, .021, 24)
        m.lathe("SeaGlass", [(0, .296), (.082, .296), (.075, .326), (.053, .342),
                             (0, .352)], hub, FWD, 24, 55)
        m.node("Heat_Aux_" + ("L" if s < 0 else "R"), "Ground", (x, 2.25, -.36))
        m.use("Aux_TidalFans")
    # Shared midpoint for tracking only. Particle origins use the two satellites.
    m.node("Heat_Aux", "Ground", (0, 2.25, -.36))
