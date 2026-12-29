"""Two-axis overhead heater: stationary supply, yaw union, fork, trunnion, bell.

The fork hangs from the gantry so the clear sector below the barrel can face
the snow. The hose follows yaw as one piece and terminates on the stationary
side of the tilt journal. Neither hose needs to stretch or pass through a cap.
"""

import math

from forge import TAU, F, X, Y, Z, add, bearing, cast, cross


def gantry(m, large):
    m.use("Ground")
    m.section = "Querträger"
    # The box beam has two swept goosenecks. They stay below the sprung
    # shell and end above the rotating shoulder, not behind the barrel.
    beam = 0.747 if large else 0.326
    for side in (-1, 1):
        x = side * (0.182 if large else 0.133)
        m.outline(
            "blue",
            [
                (-0.320, 0.217, 0.024),
                (-0.443, 0.254, 0.026),
                (-0.545, 0.359, 0.032),
                (-0.610, 0.386, 0.017),
                (-0.606, 0.422, 0.014),
                (-0.509, 0.402, 0.026),
                (-0.412, 0.324, 0.02),
                (-0.32, 0.314, 0.022),
            ],
            -0.039,
            0.039,
            (x, 0, 0),
            (Z, Y, X),
            b=0.009,
        )
        m.outline(
            "lagoon" if large else "pumpkin",
            [
                (-0.385, 0.261, 0.009),
                (-0.445, 0.282, 0.012),
                (-0.531, 0.375, 0.010),
                (-0.488, 0.359, 0.009),
                (-0.425, 0.308, 0.010),
                (-0.385, 0.307, 0.009),
            ],
            0.033,
            0.046,
            (x, 0, 0),
            (Z, Y, bearing(side)),
            b=0.003,
        )
        if m.lod < 2:
            m.disk("steel", (x + side * 0.036, 0.29, -0.405), bearing(side), 0.011, 0.014, 0.002, 8)
    m.case(
        "sea" if large else "poppy",
        (0, 0.413, -0.612),
        (beam - 0.057, 0.114, 0.048),
        0.009,
        0.015,
        axes=(X, Z, Y),
    )
    for side in (-1, 1):
        m.case(
            "cream",
            (side * (beam / 2 - 0.019), 0.413, -0.612),
            (0.047, 0.127, 0.060),
            0.009,
            0.013,
            axes=(X, Z, Y),
            fine=True,
        )
    m.section = "Druckleitung"
    # Fixed high-pressure line. First ferrule seats in the solid chassis,
    # second in the upper beam. The rotary joint is entirely below the beam.
    for sign in (-1, 1) if large else (-1,):
        x = 0.070 * sign
        m.disk("iron", (x, 0.265, -0.338), F, 0.028, 0.046, 0.006, 16)
        m.disk("honey", (x, 0.265, -0.371), F, 0.021, 0.027, 0.003, 6)
        m.pipe(
            "copper",
            [(x, 0.265, -0.393), (x, 0.265, -0.449), (x, 0.413, -0.512), (x, 0.413, -0.552)],
            0.011,
            0.062,
            12,
        )
        m.disk("steel", (x, 0.413, -0.562), Z, 0.019, 0.028, 0.004, 12)
        if m.lod < 2:
            m.band("spruce", (x, 0.265, -0.392), F, 0.010, 0.015, 0.013, 0.002, 14)
            m.band("spruce", (x, 0.413, -0.54), Z, 0.010, 0.015, 0.012, 0.002, 14)
    m.section = "Verteiler"
    # Recessed manifold identification, distinct from the sprung status lamps.
    if large:
        for i in (-1, 1):
            m.panel("spruce", (i * 0.133, 0.414, -0.665), (0.104, 0.035), 0.015, 0, 0.013, b=0.003)
            if m.lod < 2:
                for j in (-1, 0, 1):
                    m.case(
                        "sun",
                        (i * 0.133 + j * 0.022, 0.414, -0.678),
                        (0.012, 0.020, 0.006),
                        0.002,
                        0.005,
                        fine=True,
                    )
    else:
        m.panel("scarlet", (0, 0.413, -0.662), (0.095, 0.035), 0.016, 0, 0.016, b=0.003)
        for i in (-1, 0, 1):
            m.disk("cream", (i * 0.022, 0.413, -0.675), F, 0.006, 0.006, 0.001, 10)


def fork(m, c, suffix, large):
    m.use("Ground")
    at = lambda x, y, z: add(c, (x, y, z))
    m.section = f"Drehkranz {suffix[-1:] or 1}"
    # Fixed bearing block with an actual inner bore.
    m.band("ink", at(0, 0.134, 0), Y, 0.030, 0.049, 0.023, 0.003)
    m.band("honey", at(0, 0.133, 0), Y, 0.031, 0.042, 0.007, 0.0015)
    m.anchor("NozzleYaw" + suffix, c)
    m.spun(
        "iron",
        c,
        Y,
        [
            (0, 0.106),
            (0.015, 0.106),
            (0.015, 0.117),
            (0.0295, 0.117),
            (0.0295, 0.15),
            (0.028, 0.152),
            (0, 0.152),
        ],
        24,
    )
    m.band("copper", at(0, 0.114, 0), Y, 0.029, 0.041, 0.013, 0.002)
    m.section = f"Lagergabel {suffix[-1:] or 1}"
    # Continuous arch, no coplanar plate across the halves.
    m.outline(
        "pumpkin" if large else "cream",
        [
            (-0.089, -0.005, 0.014),
            (-0.064, -0.005, 0.011),
            (-0.064, 0.060, 0.021),
            (-0.044, 0.088, 0.015),
            (0.044, 0.088, 0.015),
            (0.064, 0.060, 0.021),
            (0.064, -0.005, 0.011),
            (0.089, -0.005, 0.014),
            (0.089, 0.075, 0.025),
            (0.054, 0.116, 0.023),
            (-0.054, 0.116, 0.023),
            (-0.089, 0.075, 0.025),
        ],
        -0.022,
        0.022,
        c,
        b=0.004,
    )
    for s in (-1, 1):
        axis = bearing(s)
        m.band("spruce", at(s * 0.061, 0, 0), axis, 0.016, 0.034, 0.033, 0.004, 24)
        m.band("honey", at(s * 0.092, 0, 0), axis, 0.0158, 0.026, 0.008, 0.0018, 20)
        if s == -1:
            # Solid cap on the blind end. Only the shaft spins under it.
            m.disk("iron", at(-0.096, 0, 0), axis, 0.018, 0.012, 0.003, 12)
            if m.lod < 2:
                m.disk("pearl", at(-0.104, 0, 0), axis, 0.009, 0.006, 0.001, 6)
        else:
            m.disk("copper", at(0.095, 0, 0), axis, 0.016, 0.011, 0.002, 12)
    m.section = f"Schlauch {suffix[-1:] or 1}"
    # Free-standing hose with cylindrical compression fittings on both ends.
    # A yoke-mounted feed loop remains on the outside of the moving cheek.
    m.disk("honey", at(0.038, 0.101, 0.016), Z, 0.012, 0.018, 0.002, 8)
    m.pipe(
        "rubber",
        [
            at(0.099, 0, 0),
            at(0.118, 0, 0),
            at(0.118, 0.05, 0.034),
            at(0.095, 0.101, 0.049),
            at(0.038, 0.101, 0.049),
            at(0.038, 0.101, 0.030),
        ],
        0.006,
        0.035,
        10,
    )
    if m.lod < 2:
        m.band("rose", at(0.104, 0, 0), X, 0.007, 0.011, 0.006, 0.001, 12)
        m.band("rose", at(0.038, 0.101, 0.031), Z, 0.007, 0.010, 0.006, 0.001, 12)


def burner(m, x, suffix, large):
    c = (x, 0.24, -0.63)
    fork(m, c, suffix, large)
    m.anchor("NozzlePivot" + suffix, c, "NozzleYaw" + suffix)
    m.section = f"Kippachse {suffix[-1:] or 1}"
    # The stepped axle is captive in the two rotary seals. The annular
    # flange behind the front bell is deliberately clear of both cheeks.
    m.disk("steel", add(c, (-0.093, 0, 0)), X, 0.0155, 0.186, 0, 18)
    p = lambda d: cast(c, F, d)
    m.spun(
        "poppy" if large else "sea",
        c,
        F,
        [
            (0, -0.061),
            (0.03, -0.061),
            (0.043, -0.055),
            (0.052, -0.037),
            (0.055, -0.02),
            (0.055, 0.034),
            (0.049, 0.046),
            (0.044, 0.051),
            (0, 0.051),
        ],
        24,
        60,
    )
    m.disk("ink", p(-0.059), Z, 0.032, 0.006, 0.001, 18)
    if m.lod != 2:
        m.disk("honey", p(-0.063), Z, 0.015, 0.004, 0.001, 8)
    m.band("ink", p(0.03), F, 0.048, 0.057, 0.015, 0.002, 24)
    m.spun(
        "iron",
        c,
        F,
        [(0.024, 0.044), (0.045, 0.044), (0.047, 0.054), (0.037, 0.067), (0.037, 0.087), (0.024, 0.087)],
        22,
    )
    if m.lod < 2:
        for d in (0.057, 0.069):
            m.band("rose", p(d), F, 0.036, 0.046, 0.006, 0.001, 22)
    m.section = f"Mündung {suffix[-1:] or 1}"
    # One continuous turned bell with genuine thickness, rolled rim and
    # recessed ceramic throat. Keep the two outside lips inside the yoke gap.
    if large:
        # A broad, insulated heat exchanger with an exposed ceramic liner.
        # The twin rolled bands protect its throat from ice spalls.
        m.spun(
            "copper",
            c,
            F,
            [
                (0.021, 0.080),
                (0.037, 0.080),
                (0.047, 0.088),
                (0.054, 0.104),
                (0.061, 0.112),
                (0.064, 0.136),
                (0.063, 0.155),
                (0.058, 0.165),
                (0.045, 0.165),
                (0.041, 0.161),
                (0.041, 0.150),
                (0.033, 0.117),
                (0.021, 0.104),
            ],
            28,
            52,
        )
        m.band("spruce", p(0.107), F, 0.054, 0.068, 0.036, 0.004, 24)
        m.band("cream", p(0.113), F, 0.066, 0.071, 0.016, 0.002, 24)
        m.band("honey", p(0.147), F, 0.061, 0.068, 0.009, 0.002, 24)
    else:
        m.spun(
            "copper",
            c,
            F,
            [
                (0.021, 0.080),
                (0.037, 0.080),
                (0.041, 0.086),
                (0.042, 0.100),
                (0.055, 0.132),
                (0.059, 0.144),
                (0.059, 0.157),
                (0.054, 0.165),
                (0.045, 0.165),
                (0.041, 0.161),
                (0.041, 0.150),
                (0.036, 0.131),
                (0.025, 0.107),
                (0.021, 0.104),
            ],
            28,
            48,
        )
        m.band("ink", p(0.134), F, 0.054, 0.061, 0.014, 0.0025, 28)
        m.band("honey", p(0.149), F, 0.057, 0.061, 0.006, 0.001, 28)
    m.section = f"Heizkeramik {suffix[-1:] or 1}"
    m.disk("coal", p(0.085), F, 0.025, 0.02, 0.002, 24)
    m.band("core", p(0.105 - 0.003), F, 0.013, 0.023, 0.009, 0.0015, 24)
    m.disk("iron", p(0.102), F, 0.012, 0.011, 0.002, 16)
    if m.lod < 2:
        for i in range(6):
            a = i * TAU / 6
            r = (math.sin(a), math.cos(a), 0)
            m.case(
                "bronze",
                cast(p(0.113), r, 0.019),
                (0.005, 0.017, 0.007),
                0.00055,
                0.0017,
                axes=(cross(r, F), r, F),
                fine=True,
            )
    m.anchor("Nozzle" + suffix, p(0.23), "NozzlePivot" + suffix)
    m.anchor("HeatOutlet" + suffix, p(0.165), "NozzlePivot" + suffix)
