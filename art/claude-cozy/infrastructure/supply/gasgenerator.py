"""Original stationary Forest gas-to-electric generator (one runtime GLB).
Only this model is generated. Units metres, +Y up, -Z front. The actual
game owns fuel, charge, sunlight and activity; there is no baked animation
or always-on emission and no external images/brands.

python -B art/claude-cozy/infrastructure/supply/gasgenerator.py
"""
from pathlib import Path
import sys
HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
sys.path.insert(0, str(HERE.parent))
from cozykit import Cozy, export, rect, ring, schraube, X, Y, Z

OUT = REPO / "assets/models/supply/gasgenerator.glb"
FRONT = (0, 0, -1)


def model():
    m = Cozy(0)
    m.node("Ground")
    # Real continuous skid under the cabinet and separate connector islands.
    # Deliberately small buried foot (-0.03m), never a floating prop.
    m.node("Generator skid", "Ground")
    for z in (-.64, .64):
        m.box("Trim", (0, .085, z), (3.99, .23, .29), bevel=.055)
        m.box("Steel", (0, .187, z), (3.76, .07, .19), bevel=.018)
        for x in (-1.78, -.83, .83, 1.78):
            schraube(m, (x, .225, z), Y, .026, .012)
    for x in (-1.66, -.70, .70, 1.56):
        m.box("Trim", (x, .10, 0), (.23, .23, 1.38), bevel=.045)

    # Insulated machine body, with formed rounded enclosure and protected
    # service panel. Named group is the real occupied cabinet envelope.
    m.node("Generator cabinet", "Ground")
    for x in (-.72, .72):
        for z in (-.57, .57):
            m.box("Rubber", (x, .27, z), (.31, .12, .29), bevel=.032)
    m.box("TankDeep", (0, .406, 0), (2.31, .25, 1.52), bevel=.075)
    m.box("Cream", (0, 1.075, 0), (2.17, 1.29, 1.46), bevel=.13, seg=5, cs=5)
    # A shaped weather hood, not a second floating rectangle: its return
    # covers the seam and drains out past the side panels.
    m.extr("Tank", rect(-1.145, -.795, 1.145, .795, .21, 8),
           1.66, 1.83, (0, 0, 0), X, Z, Y, bevel=.062, seg=4)
    m.extr("TankDeep", rect(-1.11, -.758, 1.11, .758, .19, 7),
           1.62, 1.688, (0, 0, 0), X, Z, Y, bevel=.022, seg=3)
    # Side reinforcement ribs seated into enamel, with service fasteners.
    for sign in (-1, 1):
        for z in (-.55, .55):
            m.box("Tank", (sign*1.065, .98, z), (.093, 1.02, .16), bevel=.035)
        for z in (-.53, .53):
            schraube(m, (sign*1.118, .61, z), (sign, 0, 0), .023, .013)
            schraube(m, (sign*1.118, 1.38, z), (sign, 0, 0), .023, .013)
    # Recessed radiator aperture: real ring with hole, dark recessed back,
    # separated physical louvers; no painted black fake grate overlap.
    m.node("Generator cooling frame", "Generator cabinet")
    cx = -.49
    m.box("Dark", (cx, 1.10, -.748), (.79, .84, .047), bevel=.045)
    m.extr("TankDeep", rect(-.473, -.50, .473, .50, .105, 7),
           .728, .808, (cx, 1.10, 0), X, Y, FRONT,
           [rect(-.381, -.414, .381, .414, .072, 6)], .019, 3)
    for i in range(10):
        y = .775 + i*.073
        m.box("Steel", (cx, y, -.787), (.724, .036, .032), bevel=.010)
    for x in (cx-.424, cx+.424):
        for y in (.70, 1.50):
            schraube(m, (x, y, -.819), FRONT, .021, .010)
    # Service console recessed into the same front. Static pigment only;
    # dynamic indicator materials belong to the actual gas/power owner.
    m.node("Generator control face", "Generator cabinet")
    cx = .475
    m.box("Shade", (cx, 1.095, -.736), (.82, 1.03, .062), bevel=.071)
    m.extr("Trim", rect(-.34, -.21, .34, .21, .065, 7),
           .755, .824, (cx, 1.395, 0), X, Y, FRONT,
           [rect(-.282, -.155, .282, .155, .043, 6)], .017, 3)
    m.box("Screen", (cx, 1.395, -.788), (.563, .308, .023), bevel=.036)
    m.node("Generator status face", "Generator control face")
    for i in range(4):
        m.box("Tank", (.308 + i*.11, 1.397, -.803), (.075, .095, .012), bevel=.008)
    m.node("Generator instruments", "Generator control face")
    # Actual framed service dial/selector, shape and scale readable in-game.
    for x, radius in ((.30, .11), (.64, .077)):
        ring(m, "Steel", (x, 1.006, -.769), FRONT, radius*.70, radius, .055, 26)
        m.disc("Dark", (x, 1.006, -.790), FRONT, radius*.70, .027, .004, 24)
        m.box("Mustard", (x, 1.025, -.827), (.032, radius*.76, .028), bevel=.007)
    m.box("TankDeep", (.48, .707, -.783), (.41, .105, .062), bevel=.021)
    for x in (.345, .615):
        m.box("Steel", (x, .707, -.823), (.065, .066, .025), bevel=.015)

    # Real rear exhaust hardware: formed inlet flange at the roof,
    # bent pipe and open rim. No smoke, light or fake animated output.
    m.node("Generator exhaust", "Generator cabinet")
    ring(m, "Steel", (.59, 1.815, .43), Y, .086, .17, .06, 28)
    m.tube("Steel", [(.59, 1.86, .43), (.59, 1.99, .43),
                    (.67, 2.10, .49), (.67, 2.25, .49)], .091, 16, bend=.035)
    ring(m, "Trim", (.67, 2.23, .49), Y, .064, .116, .095, 28)
    ring(m, "Steel", (.67, 2.312, .49), Y, .061, .128, .035, 28)
    m.disc("Dark", (.67, 2.248, .49), Y, .061, .011, .002, 20)
    m.node("Effect", "Generator exhaust", (.67, 2.347, .49))

    # Real circular gas manifold with visible lower radial connection.
    # Native loader measures this single named ancestor's actual triangles;
    # the existing pipes meet it at y=0.42, not the high gauge or cabinet.
    gx, gz = -1.68, .15
    m.node("Gas manifold footing", "Ground")
    m.lathe("Trim", [(0, -.025), (.43, -.025), (.49, .015), (.49, .17),
                     (.45, .205), (0, .205)], (gx, 0, gz), Y, 32)
    m.tube("Steel", [(gx, .17, gz), (gx, .31, gz)], .24, 20)
    m.node("Gas inlet manifold", "Ground")
    m.lathe("Steel", [(0, .28), (.41, .28), (.44, .31), (.44, .342),
                      (.434, .346), (.434, .371), (.44, .375), (.44, .49),
                      (.41, .52), (0, .52)], (gx, 0, gz), Y, 36)
    # Actual radial groove and rubber gasket; the visible surface sits
    # inside the outer steel perimeter without a coplanar duplicate face.
    m.lathe("TankDeep", [(.432, .346), (.439, .35), (.439, .367),
                         (.432, .371), (.432, .346)], (gx, 0, gz), Y, 36)
    m.node("GasInlet", "Gas inlet manifold", (gx, .42, gz))
    m.node("Gas inlet valve", "Ground")
    m.tube("TankDeep", [(gx, .51, gz), (gx, .70, gz)], .19, 20)
    ring(m, "Brass", (gx, .68, gz), Y, .058, .23, .06, 26)
    m.tube("Trim", [(gx, .72, gz), (gx, .81, gz)], .068, 14)
    ring(m, "Mustard", (gx, .80, gz), Y, .145, .193, .041, 28)
    m.box("Mustard", (gx, .817, gz), (.29, .029, .046), bevel=.008)
    m.box("Mustard", (gx, .817, gz), (.046, .029, .29), bevel=.008)
    # Inlet actually joins the cabinet through a protected short pipe.
    # This internal side is NOT a valid external approach corridor.
    m.node("Contained manifold feed", "Ground")
    m.tube("TankDeep", [(-1.30, .42, gz), (-1.04, .42, gz)], .105, 20)
    ring(m, "Brass", (-1.29, .42, gz), X, .102, .153, .055, 24)
    ring(m, "Steel", (-1.17, .42, gz), X, .102, .142, .052, 24)

    # Separate low, actual electrical outlet near the outward right edge.
    # Existing grounded cable uses this physical boot's measured perimeter,
    # then slopes outward onto the actual sampled clear ground.
    px, pz = 1.56, -.10
    m.node("Power outlet support", "Ground")
    m.box("Trim", (px, .075, pz), (.53, .18, .49), bevel=.055)
    m.box("TankDeep", (px-.05, .245, pz), (.47, .28, .38), bevel=.064)
    m.tube("Rubber", [(1.06, .48, pz), (1.24, .48, pz),
                     (1.39, .32, pz), (1.45, .245, pz)], .061, 14, bend=.035)
    m.node("Power outlet boot", "Ground")
    m.box("Rubber", (px, .087, pz), (.55, .144, .43), bevel=.033)
    m.node("PowerOutlet", "Power outlet boot", (px+.275, .075, pz))
    m.node("Power outlet protection", "Ground")
    m.box("Tank", (px, .246, pz), (.54, .086, .44), bevel=.036)
    for x in (px-.17, px+.17):
        schraube(m, (x, .292, pz), Y, .023, .010)
    return m


if __name__ == "__main__":
    # Original shared deterministic PBR exporter, no rendering, textures
    # synthesis, tests, unrelated models, or generated preview images.
    export(model(), str(OUT), gen="original-cozy-gas-generator")
