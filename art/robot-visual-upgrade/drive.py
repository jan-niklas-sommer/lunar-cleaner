"""Paired closed belts, through axles, driven hubs and isolated sprung deck."""

import math

from forge import TAU, X, Y, Z, add, bearing, cast, cross, mul, norm


def loop(m, side):
    m.section = f"Laufband {side:+}"
    # All rings use the same path topology, including at the wheel tangencies.
    # Inside radius is measured at the chord, not the vertex, even on LOD2.
    x = 0.369 * side
    cy, half, outer = 0.17, 0.31, 0.17
    segments = m.q(18, 12, 8)
    inner = 0.1335 / math.cos(math.pi / (2 * (segments + 1)))
    ax = bearing(side)

    def sample(index, width, radius):
        end, k = divmod(index, segments + 1)
        theta = math.pi * (k + 0.5) / (segments + 1) if radius < 0.15 else math.pi * k / segments
        sign = 1 if end == 0 else -1
        normal = (0, -sign * math.cos(theta), sign * math.sin(theta))
        p = cast((x + width * side, cy, half * sign), normal, radius)
        return p, normal

    # shoulder goes around the entire belt. Only the outside roll uses the
    # scroll map. The cut faces stay visible even in narrow tyre side views.
    sections = [
        (-0.096, outer, "tread", 1, 0),
        (0.096, outer, "sole", 0.6, 0.8),
        (0.107, 0.159, "rubber", 0, 1),
        (0.107, inner + 0.004, "seal", -0.65, 0.76),
        (0.102, inner, "sole", -1, 0),
        (-0.102, inner, "seal", -0.65, -0.76),
        (-0.107, inner + 0.004, "rubber", 0, -1),
        (-0.107, 0.159, "sole", 0.65, -0.76),
    ]
    n = 2 * (segments + 1)
    m.parts.append((m.cur, "Track", []))
    for k, (a, r, color, out, along) in enumerate(sections):
        b, t = sections[(k + 1) % len(sections)][:2]
        for j in range(n):
            next_index = (j + 1) % n
            a0, n0 = sample(j, a, r)
            a1, n1 = sample(next_index, a, r)
            b0 = sample(j, b, t)[0]
            b1 = sample(next_index, b, t)[0]
            qa = norm(add(mul(n0, out), mul(ax, along)))
            qb = norm(add(mul(n1, out), mul(ax, along)))
            m.quad(color, (a0, a1, b1, b0), (qa, qb, qb, qa))


def wheel(m, side, index, large):
    z = (index - 1) * 0.31
    ax = bearing(side)
    c = (0, 0.17, z)
    at = lambda d: cast(c, ax, d)
    m.use("Ground")
    m.section = f"Radlager {side:+} / {index + 1}"
    # Fixed tubular axle from the undertray to the hub bearing. No moving
    # end cap is pasted to the sidewall of a solid block.
    m.disk("iron", at(0.191), ax, 0.034, 0.157, 0.004, 16)
    m.band("steel", at(0.222), ax, 0.032, 0.059, 0.038, 0.006, 18)
    m.anchor(f"WheelSpin_{side}_{index}", at(0.52))
    m.spun(
        "seal",
        c,
        ax,
        [
            (0.033, 0.272),
            (0.108, 0.272),
            (0.1335, 0.286),
            (0.1335, 0.427),
            (0.124, 0.455),
            (0.09, 0.455),
            (0.09, 0.440),
            (0.033, 0.440),
        ],
        28 if m.lod < 2 else 36,
    )
    m.section = f"Radnabe {side:+} / {index + 1}"
    # A single spun bowl from its inner bore to the rolled outer rim.
    m.spun(
        "sea" if large else "cream",
        c,
        ax,
        [
            (0.027, 0.331),
            (0.065, 0.331),
            (0.07, 0.428),
            (0.104, 0.428),
            (0.117, 0.451),
            (0.117, 0.463),
            (0.109, 0.474),
            (0.098, 0.474),
            (0.084, 0.455),
            (0.057, 0.451),
            (0.04, 0.468),
            (0.027, 0.468),
        ],
        28,
        48,
    )
    m.disk("spruce" if not large else "cream", at(0.342), ax, 0.037, 0.142, 0.006, 18)
    m.disk("honey" if not large else "copper", at(0.476), ax, 0.023, 0.017, 0.004, 6)
    if m.lod < 2:
        # A visible index on each drive dog makes rotation legible even
        # when the observer can no longer resolve the engraved fasteners.
        for i in range(3 if not large else 4):
            q = TAU * i / (3 if not large else 4)
            radial = (0, math.cos(q), math.sin(q))
            tangent = cross(ax, radial)
            m.case(
                "poppy" if not large else "sun",
                cast(at(0.459), radial, 0.07),
                (0.028, 0.017, 0.016),
                0.003,
                0.007,
                axes=(radial, tangent, ax),
                fine=True,
            )
        if not m.lod:
            m.disk("iron", cast(at(0.49), Y, 0.005), ax, 0.006, 0.004, 0.001, 6)


def carriage(m, large):
    m.section = "Unterwanne"
    # Closed, radiused keel with a lower bumper and concave side saddles.
    m.case("bilge", (0, 0.197, 0.012), (0.448, 0.753, 0.222), 0.048, 0.09, axes=(X, Z, Y))
    m.case("spruce", (0, 0.14, 0.012), (0.413, 0.765, 0.092), 0.03, 0.065, axes=(X, Z, Y))
    m.case("ink", (0, 0.111, 0), (0.318, 0.705, 0.063), 0.02, 0.06, axes=(X, Z, Y))
    m.case("blue", (0, 0.303, 0.018), (0.493, 0.791, 0.069), 0.024, 0.077, axes=(X, Z, Y))
    m.section = "Federaufnahme"
    # Compliance is confined to this deep overlapping socket.
    m.case("rubber", (0, 0.343, 0.04), (0.376, 0.426, 0.074), 0.008, 0.076, axes=(X, Z, Y))
    m.case("slate", (0, 0.336, 0.04), (0.385, 0.445, 0.024), 0.007, 0.071, axes=(X, Z, Y))
    for side in (-1, 1):
        m.use("Ground")
        loop(m, side)
        for i in range(3):
            wheel(m, side, i, large)
        m.use("Ground")
        m.section = f"Kotflügel {side:+}"
        # Bridge the two open ends of the thin wing to structural webbing.
        for z in (-0.232, 0.24):
            m.case(
                "blue", (side * 0.247, 0.314, z), (0.024, 0.114, 0.095), 0.01, 0.012, axes=(X, Z, Y), fine=True
            )
        x = 0.361 * side
        # Rolled lips turn down at both ends, hugging the belt with a
        # minimum 6 mm vertical running gap along its straight section.
        top = (
            [(0.391, 0.356, 0.021), (0.343, 0.364, 0.023), (-0.351, 0.364, 0.023), (-0.397, 0.355, 0.019)]
            if large
            else [(0.391, 0.373, 0.021), (0.343, 0.380, 0.023), (-0.351, 0.380, 0.023), (-0.397, 0.370, 0.019)]
        )
        m.outline(
            "lagoon" if large else "scarlet",
            [
                (-0.451, 0.294, 0.014),
                (-0.415, 0.321, 0.015),
                (-0.343, 0.346, 0.019),
                (0.338, 0.346, 0.022),
                (0.419, 0.322, 0.016),
                (0.450, 0.295, 0.015),
                (0.448, 0.337, 0.017),
                *top,
                (-0.451, 0.333, 0.018),
            ],
            -0.131,
            0.131,
            (x, 0, 0),
            (Z, Y, X),
            b=0.006 if large else 0.009,
        )
        # Through-fastened, pale running-light sockets on the rolled ends.
        for sign in (-1, 1):
            o = (x, 0.335, 0.428 * sign)
            outward = (0, 0, sign)
            m.case("ink", o, (0.120, 0.031, 0.045), 0.006, 0.014, axes=(X, Y, outward), fine=True)
            m.case(
                "lamp" if sign < 0 else "core",
                cast(o, outward, 0.020),
                (0.085, 0.019, 0.012),
                0.003,
                0.008,
                axes=(X, Y, outward),
                fine=True,
            )
        if large:
            m.case(
                "sea",
                (side * 0.414, 0.364, 0.038),
                (0.128, 0.681, 0.019),
                0.007,
                0.064,
                axes=(X, Z, Y),
                fine=True,
            )
        if not m.lod:
            for z in (-0.28, 0.27):
                m.disk("honey", (side * 0.462, 0.370 if large else 0.378, z), Y, 0.009, 0.006, 0.0015, 6)
    m.section = "Servicebuchse"
    # Recessed rear service socket with a captive rubber bung.
    m.panel("ink", (0, 0.205, 0.379), (0.295, 0.109), 0.041, 0, 0.035, axes=(X, Y, Z), b=0.006)
    m.panel("iron", (0, 0.205, 0.400), (0.195, 0.071), 0.028, 0, 0.021, axes=(X, Y, Z), b=0.004)
    m.panel("lagoon", (0, 0.205, 0.411), (0.156, 0.044), 0.019, 0, 0.016, axes=(X, Y, Z), b=0.003)
    if m.lod < 2:
        for i in range(-1, 2):
            m.disk("spruce", (i * 0.043, 0.205, 0.423), Z, 0.011, 0.007, 0.0015, 12)
    return m
