"""Original field workers: a small seed pod and a broad service tender."""

from forge import F, X, Y, Z, add, bearing, cast, rect


def porcelain(m, rings, colors):
    """Continuous radiused pressing, including returns underneath and roof."""
    profiles = []
    for y, a, b, z, radius in rings:
        profiles.append([(u, y, v + z) for u, v in rect(-a, -b, a, b, radius, m.q(7, 4, 3))])
    m.loft(lambda k, i: colors[k], profiles, crease=58)


def expression(m, large):
    m.section = "Sichtfenster"
    # A recessed port with a thick rolled ceramic lip, two real shutters and
    # a small curved fixed smile. The entire window is sprung with its body.
    z = (0.04 / m.unit) - 0.393
    y = 0.509 if not large else 0.501
    span = (0.431, 0.158) if not large else (0.500, 0.150)
    hw, hh = span
    c = (0, y, z)
    bezel = "cream" if not large else "blue"
    m.panel(bezel, c, span, 0.071, -0.082, 0.011, b=0.007, border=0.018)
    m.panel("ink", c, (hw - 0.032, hh - 0.032), 0.055, -0.074, 0.013, b=0.004)
    m.panel("glass", c, (hw - 0.050, hh - 0.051), 0.047, 0.008, 0.017, b=0.003)
    for side, label in ((-1, "L"), (1, "R")):
        x = side * (0.089 if not large else 0.113)
        if m.lod < 2:
            m.case(
                "sea" if large else "wax",
                (side * (hw / 2 - 0.078), y - 0.015, z - 0.017),
                (0.031, 0.011, 0.006),
                0.002,
                0.005,
                fine=True,
            )
        eye = (x, y + 0.005, z - 0.017)
        m.anchor("Blink_" + label, eye, "BodySpring")
        m.case(
            "pupil",
            eye,
            (0.026 if not large else 0.041, 0.052 if not large else 0.035, 0.010),
            0.003,
            0.012,
            fine=True,
        )
        m.use("BodySpring")
    if m.lod < 2:
        m.pipe(
            "pupil",
            [(u, y - 0.012 + 0.009 * (u / 0.023) ** 2, z - 0.018) for u in (-0.023, -0.015, 0, 0.015, 0.023)],
            0.0036,
            0,
            8,
        )

    m.section = "Statusleiste"
    # The six legacy status nodes keep their exact neutral transforms. Light
    # lenses are seated on the lower window lip and on the rear charge strip.
    for sign in (-1, 1):
        marker_z = 0.04 / m.unit + sign * 0.393
        panel_y = 0.429 if sign == -1 else 0.5
        a = (0, panel_y, marker_z)
        height = 0.04 if sign == -1 else 0.091
        axis = (0, 0, sign)
        m.panel(
            "ink",
            a,
            (0.249 if sign == -1 else 0.306, height),
            height * 0.445,
            -0.071,
            0.009,
            axes=(X, Y, axis),
            b=0.004,
        )
        if sign == 1:
            m.panel("sea", a, (0.315, 0.102), 0.039, -0.085, 0.002, axes=(X, Y, axis), b=0.003, border=0.009)
        for k in range(3):
            x = (k - 1) * 0.086
            m.anchor(f"Signal_{sign}_{k}", (x, 0.5, marker_z), "BodySpring", f"Status signal_{k}")
            if sign < 0:
                m.case(
                    "status", (x, panel_y, marker_z - 0.009), (0.049, 0.016, 0.009), 0.0022, 0.0061, fine=True
                )
            else:
                m.case("status", (x, panel_y, marker_z + 0.009), (0.043, 0.047, 0.013), 0.004, 0.011, fine=True)
            m.use("BodySpring")


def small_hatch(m):
    m.section = "Blattklappe"
    # Hinged, leaf-shaped air scoop on a rubber gasket. Two differently sized
    # blades meet at the central rib. A visible intake opens toward the rear.
    m.case("scarlet", (0, 0.603, 0.048), (0.328, 0.385, 0.034), 0.013, 0.115, axes=(X, Z, Y))
    m.case("cream", (0, 0.619, 0.048), (0.295, 0.35, 0.028), 0.012, 0.102, axes=(X, Z, Y))
    m.case("spruce", (0, 0.631, 0.048), (0.188, 0.244, 0.017), 0.006, 0.076, axes=(X, Z, Y))
    base = (0, 0.636, 0.052)
    for side in (-1, 1):
        s = 1 if side == 1 else 0.82
        origin = cast(base, X, side * 0.008)
        m.outline(
            "lagoon" if side == 1 else "sea",
            [
                (0, -0.076, 0.009),
                (0.049 * s, -0.056, 0.027),
                (0.079 * s, -0.013, 0.026),
                (0.068 * s, 0.079 * s, 0.008),
                (0.021, 0.052 * s, 0.026),
                (0, 0.006, 0.014),
            ],
            -0.003,
            0.022,
            origin,
            (bearing(side), Z, Y),
            b=0.007,
        )
        if not m.lod:
            m.pipe(
                "tide",
                [
                    add(origin, (side * u * s, 0.021, z * s))
                    for u, z in ((0.012, -0.038), (0.039, 0.011), (0.05, 0.044))
                ],
                0.003,
                0.01,
                8,
            )
    for sign in (-1, 1):
        m.disk("honey", (sign * 0.123, 0.618, 0.051), Y, 0.013, 0.018, 0.002, 6)
    if m.lod < 2:
        m.pipe(
            "steel",
            [(-0.059, 0.629, 0.189), (-0.059, 0.651, 0.189), (0.059, 0.651, 0.189), (0.059, 0.629, 0.189)],
            0.006,
            0.025,
        )


def side_canister(m, side):
    m.section = "Druckflasche"
    # Sunken tank saddles share the sprung skin. There is air below the tank
    # and above the thin outer mudguard even at combined pitch and roll.
    ax = bearing(side)
    c = (0.336 * side, 0.478, 0.060)
    m.spun(
        "lagoon",
        c,
        Z,
        [
            (0, -0.187),
            (0.031, -0.184),
            (0.059, -0.165),
            (0.069, -0.143),
            (0.072, -0.10),
            (0.072, 0.115),
            (0.066, 0.142),
            (0.050, 0.166),
            (0.021, 0.177),
            (0, 0.178),
        ],
        24,
        60,
    )
    for z in (-0.048, 0.158):
        m.case(
            "scarlet", (side * 0.278, 0.463, z), (0.105, 0.092, 0.047), 0.013, 0.027, axes=(ax, Y, Z), fine=True
        )
        m.band("spruce", (side * 0.336, 0.478, z - 0.015), Z, 0.070, 0.078, 0.030, 0.003, 24)
        if m.lod < 2:
            m.disk("honey", (side * 0.408, 0.478, z), ax, 0.012, 0.012, 0.002, 8)
    m.disk("ink", (0.336 * side, 0.478, -0.116), F, 0.039, 0.037, 0.007, 18)
    m.disk("honey", (0.336 * side, 0.478, -0.143), F, 0.027, 0.019, 0.005, 12)
    m.disk("lamp", (0.336 * side, 0.478, -0.159), F, 0.018, 0.009, 0.003, 18)
    m.disk("iron", (0.336 * side, 0.478, 0.229), Z, 0.024, 0.021, 0.005, 16)
    m.pipe(
        "spruce",
        [(0.336 * side, 0.478, 0.247), (0.336 * side, 0.478, 0.302), (0.191 * side, 0.478, 0.302)],
        0.011,
        0.048,
        12,
    )
    m.disk("honey", (0.193 * side, 0.478, 0.302), ax, 0.022, 0.05, 0.004, 10)


def pip(m):
    m.section = "Kabine"
    m.anchor("BodySpring", (0, 0.39, 0.04))
    porcelain(
        m,
        [
            (0.352, 0.165, 0.214, 0.033, 0.08),
            (0.360, 0.207, 0.28, 0.033, 0.095),
            (0.391, 0.230, 0.337, 0.033, 0.128),
            (0.410, 0.242, 0.347, 0.033, 0.13),
            (0.429, 0.246, 0.352, 0.033, 0.136),
            (0.436, 0.248, 0.353, 0.033, 0.136),
            (0.506, 0.255, 0.356, 0.033, 0.135),
            (0.550, 0.246, 0.341, 0.033, 0.139),
            (0.587, 0.221, 0.313, 0.033, 0.149),
            (0.608, 0.17, 0.252, 0.033, 0.115),
            (0.610, 0.143, 0.21, 0.033, 0.095),
        ],
        ["ink", "spruce", "cream", "cream", "scarlet", "poppy", "poppy", "poppy", "poppy", "poppy"],
    )
    expression(m, False)
    small_hatch(m)
    side_canister(m, -1)

    m.section = "Lüftung"
    # The starboard service grille and tied leather pocket balance the
    # pressure bottle. The two sides have different functional silhouettes.
    m.panel(
        "scarlet",
        (0.239, 0.494, -0.051),
        (0.202, 0.118),
        0.045,
        -0.063,
        0.029,
        axes=(Z, Y, X),
        b=0.005,
        border=0.017,
    )
    m.panel("ink", (0.237, 0.494, -0.051), (0.172, 0.090), 0.031, -0.05, 0.026, axes=(Z, Y, X), b=0.005)
    for j in range(4):
        m.case(
            "wax",
            (0.265, 0.494, -0.108 + 0.038 * j),
            (0.022, 0.067, 0.012),
            0.004,
            0.01,
            axes=(Z, Y, X),
            fine=True,
        )
    m.section = "Werkzeugtasche"
    m.case("brick", (0.261, 0.476, 0.159), (0.061, 0.144, 0.23), 0.02, 0.024, axes=(X, Y, Z))
    m.case("ochre", (0.308, 0.476, 0.159), (0.103, 0.134, 0.192), 0.016, 0.031, axes=(X, Y, Z))
    m.case("pumpkin", (0.318, 0.513, 0.159), (0.2, 0.076, 0.109), 0.015, 0.026, axes=(Z, Y, X))
    m.case("bronze", (0.373, 0.492, 0.159), (0.044, 0.094, 0.014), 0.004, 0.012, axes=(Z, Y, X), fine=True)
    m.disk("honey", (0.376, 0.476, 0.159), X, 0.012, 0.012, 0.002, 10)
    for side in (-1, 1):
        ax = bearing(side)
        m.section = "Gehäuseverschluss"
        m.disk("scarlet", (0.215 * side, 0.515, -0.215), ax, 0.043, 0.039, 0.006, 24)
        m.disk("honey", (0.244 * side, 0.515, -0.215), ax, 0.031, 0.019, 0.003, 20)
        m.disk("cream", (0.259 * side, 0.515, -0.215), ax, 0.021, 0.009, 0.002, 18)
        if m.lod < 2:
            m.panel(
                "cream",
                (0.184 * side, 0.482, 0.368),
                (0.051, 0.07),
                0.022,
                -0.051,
                0.02,
                axes=(X, Y, Z),
                b=0.006,
            )
            m.disk("core", (0.184 * side, 0.482, 0.382), Z, 0.013, 0.013, 0.003, 14)
    m.use("Ground")


def boiler(m):
    """Transverse accumulator on deep double saddles, with a manifold at each end."""
    m.section = "Wärmespeicher"
    c = (0, 0.489, 0.171)
    m.spun(
        "lagoon",
        c,
        X,
        [
            (0, -0.331),
            (0.044, -0.326),
            (0.079, -0.311),
            (0.098, -0.284),
            (0.109, -0.245),
            (0.110, 0.245),
            (0.098, 0.284),
            (0.079, 0.311),
            (0.044, 0.326),
            (0, 0.331),
        ],
        32,
        60,
    )
    m.section = "Kesselsattel"
    # A saddle follows the underside of the cylinder, holding both straps
    # at an even height rather than burying the tank in a box.
    for side in (-1, 1):
        a = bearing(side)
        m.outline(
            "blue",
            [
                (-0.126, -0.106, 0.02),
                (0.126, -0.106, 0.02),
                (0.114, -0.037, 0.018),
                (0.079, -0.069, 0.01),
                (0.052, -0.091, 0.011),
                (0.000, -0.097, 0.01),
                (-0.052, -0.091, 0.011),
                (-0.079, -0.069, 0.01),
                (-0.114, -0.037, 0.018),
            ],
            0.146,
            0.204,
            c,
            (Z, Y, a),
            b=0.0025,
        )
        m.band("spruce", cast(c, a, 0.154), a, 0.108, 0.118, 0.043, 0.004, 28)
        m.band("cream", cast(c, a, 0.162), a, 0.116, 0.121, 0.023, 0.002, 28)
        m.disk("iron", cast(c, a, 0.313), a, 0.048, 0.036, 0.004, 20)
        m.disk("honey", cast(c, a, 0.34), a, 0.035, 0.019, 0.004, 8)
        m.disk("sea", cast(c, a, 0.352), a, 0.022, 0.023, 0.003, 16)
        m.pipe(
            "copper",
            [
                (side * 0.362, 0.489, 0.171),
                (side * 0.404, 0.489, 0.171),
                (side * 0.404, 0.427, 0.121),
                (side * 0.404, 0.427, -0.154),
                (side * 0.335, 0.427, -0.154),
            ],
            0.014,
            0.055,
            12,
        )
        m.disk("iron", (side * 0.283, 0.427, -0.154), a, 0.034, 0.054, 0.006, 16)
        m.disk("honey", (side * 0.326, 0.427, -0.154), a, 0.023, 0.024, 0.004, 8)
        if m.lod < 2:
            for z in (-0.085, 0.06):
                m.band("steel", (side * 0.404, 0.427, z), Z, 0.013, 0.018, 0.021, 0.002, 12)
    m.section = "Füllstutzen"
    # Flush filler cap, hand grip and embossed heat guide on the tank.
    m.disk("spruce", (0, 0.592, 0.171), Y, 0.046, 0.014, 0.002, 20)
    m.disk("copper", (0, 0.601, 0.171), Y, 0.035, 0.010, 0.002, 12)
    m.case("poppy", (0, 0.611, 0.171), (0.063, 0.014, 0.017), 0.004, 0.005, axes=(X, Y, Z), fine=True)
    if m.lod < 2:
        for i in (-1, 1):
            m.band("tide", cast(c, X, 0.072 * i - 0.006), X, 0.109, 0.111, 0.012, 0, 28)


def rear_tender(m):
    m.section = "Heckverkleidung"
    m.case("pumpkin", (0, 0.474, 0.329), (0.531, 0.158, 0.122), 0.028, 0.051)
    m.case("ochre", (0, 0.432, 0.374), (0.535, 0.091, 0.051), 0.014, 0.031)
    m.case("cream", (0, 0.420, 0.395), (0.529, 0.047, 0.030), 0.011, 0.020)
    for side in (-1, 1):
        x = side * 0.213
        m.panel("blue", (x, 0.495, 0.364), (0.079, 0.091), 0.031, 0.0, 0.035, axes=(X, Y, Z), b=0.005)
        m.panel("core", (x, 0.495, 0.393), (0.051, 0.062), 0.024, 0.0, 0.015, axes=(X, Y, Z), b=0.005)
        m.panel(
            "ink",
            (side * 0.266, 0.471, 0.314),
            (0.082, 0.111),
            0.023,
            -0.026,
            0.018,
            axes=(Z, Y, bearing(side)),
            b=0.005,
        )
        for j in range(3):
            m.case(
                "slate",
                (side * 0.284, 0.445 + j * 0.025, 0.314),
                (0.065, 0.012, 0.013),
                0.003,
                0.005,
                axes=(Z, Y, bearing(side)),
                fine=True,
            )


def tender(m):
    # The big machine spreads its mass sideways into two glazed shoulders.
    # Its raised roof and service cylinder read independently from a distance.
    m.section = "Kabine"
    m.anchor("BodySpring", (0, 0.39, 0.04))
    m.case("ink", (0, 0.373, 0.025), (0.409, 0.471, 0.041), 0.015, 0.071, axes=(X, Z, Y))
    m.case("blue", (0, 0.394, 0.033), (0.428, 0.708, 0.039), 0.013, 0.09, axes=(X, Z, Y))
    porcelain(
        m,
        [
            (0.388, 0.235, 0.148, -0.154, 0.063),
            (0.397, 0.284, 0.181, -0.154, 0.068),
            (0.430, 0.298, 0.186, -0.154, 0.073),
            (0.452, 0.304, 0.191, -0.154, 0.076),
            (0.507, 0.300, 0.190, -0.154, 0.08),
            (0.557, 0.275, 0.174, -0.154, 0.066),
            (0.575, 0.231, 0.159, -0.154, 0.055),
        ],
        ["blue", "ochre", "cream", "pumpkin", "pumpkin", "sun"],
    )
    m.case("ochre", (0, 0.558, -0.158), (0.623, 0.427, 0.044), 0.015, 0.072, axes=(X, Z, Y))
    m.case("pumpkin", (0, 0.575, -0.158), (0.627, 0.432, 0.043), 0.016, 0.071, axes=(X, Z, Y))
    m.case("cream", (0, 0.588, -0.160), (0.385, 0.280, 0.030), 0.012, 0.075, axes=(X, Z, Y))
    m.section = "Kühlrippen"
    # Centre spine with three heat vents, visible from the high game camera.
    m.case("spruce", (0, 0.600, -0.160), (0.243, 0.220, 0.015), 0.006, 0.052, axes=(X, Z, Y))
    for j in range(-1, 2):
        m.case(
            "sea", (0, 0.608, -0.160 + j * 0.05), (0.18, 0.028, 0.016), 0.005, 0.011, axes=(X, Z, Y), fine=True
        )
    for s in (-1, 1):
        a = bearing(s)
        m.section = "Scheinwerfer"
        # Glazed shoulder lamps with their own deep cup and curved back.
        p = (s * 0.291, 0.492, -0.278)
        m.spun(
            "pumpkin",
            p,
            F,
            [
                (0, -0.119),
                (0.029, -0.112),
                (0.046, -0.091),
                (0.052, -0.048),
                (0.052, 0.060),
                (0.047, 0.075),
                (0, 0.075),
            ],
            22,
        )
        m.band("spruce", cast(p, F, 0.057), F, 0.031, 0.048, 0.025, 0.004, 20)
        m.spun(
            "lamp",
            p,
            F,
            [(0, 0.073), (0.035, 0.073), (0.035, 0.080), (0.029, 0.086), (0.013, 0.091), (0, 0.092)],
            20,
            60,
        )
        m.section = "Handlauf"
        # Folded handles act as visible handholds on the charge deck.
        x = 0.248 * s
        m.pipe(
            "blue",
            [(x, 0.583, -0.238), (x, 0.607, -0.238), (x, 0.607, -0.088), (x, 0.583, -0.088)],
            0.007,
            0.019,
            10,
        )
        m.case("cream", (x, 0.607, -0.163), (0.025, 0.020, 0.096), 0.005, 0.008, fine=True)
        for z in (-0.246, -0.078):
            m.disk("iron", (x, 0.59, z), Y, 0.016, 0.010, 0.002, 12)
        m.panel(
            "ink", (s * 0.290, 0.494, -0.062), (0.161, 0.075), 0.027, -0.023, 0.024, axes=(Z, Y, a), b=0.007
        )
        for k in (-1, 0, 1):
            m.case(
                "sun",
                (s * 0.313, 0.493, -0.061 + k * 0.042),
                (0.019, 0.051, 0.016),
                0.003,
                0.008,
                axes=(Z, Y, a),
                fine=True,
            )
    boiler(m)
    rear_tender(m)
    expression(m, True)
    m.use("Ground")
