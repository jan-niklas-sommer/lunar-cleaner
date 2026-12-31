"""Single sculpted flame for the E226 burner in the rotating loading portrait."""
from math import cos, hypot, sin, tau


def flame(m, nozzle, impact):
    """Emit a closed, faceted jet in the player's local coordinates (metres)."""
    delta = tuple(b-a for a, b in zip(nozzle, impact))
    length = hypot(*delta)
    dx, dy, dz = (x/length for x in delta)
    flat = hypot(dx, dz)
    side = (-dz/flat, 0., dx/flat) if flat else (1., 0., 0.)
    # cross(direction, side) gives the second axis of a right-handed ring.
    rise = (dy*side[2], dz*side[0]-dx*side[2], -dy*side[0])
    count = 10

    def ring(t, radius, bend):
        center = tuple(a+t*d+bend*u for a, d, u in zip(nozzle, delta, rise))
        points = []
        for i in range(count):
            angle = tau*i/count
            r = radius*(1 + .085*sin(3*angle + t*tau))
            points.append(tuple(c+r*(cos(angle)*s+sin(angle)*u)
                                for c, s, u in zip(center, side, rise)))
        return points

    # Start just inside the 64 mm nozzle lip. The narrow throat and curling
    # tip keep the hot jet distinct from the barrel in a small silhouette.
    prev = ring(-.004/length, .036, 0.)
    base = tuple(a-.004*d/length for a, d in zip(nozzle, delta))
    for i in range(count):
        m.tri(base, prev[i], prev[i-1], 'ffed9c')
    for t, radius, bend, color in (
        (.13, .057,  .000, 'fff3a1'),
        (.29, .064, -.010, 'ffdc45'),
        (.49, .104,  .006, 'ffaf20'),
        (.64, .090,  .018, 'ff8516'),
        (.76, .053,  .004, 'ff5c0e'),
        (.87, .060, -.014, 'ff7910'),
    ):
        cur = ring(t, radius, bend)
        for i in range(count):
            m.tri(prev[i-1], prev[i], cur[i], color)
            m.tri(prev[i-1], cur[i], cur[i-1], color)
        prev = cur
    for i in range(count):
        m.tri(prev[i-1], prev[i], impact, 'ff460c')
