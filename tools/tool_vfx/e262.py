"""Original E262 artwork for Eisplanet. Straight alpha, sRGB, no external art. CC0-1.0."""
from math import cos, sin, tau, pi
from PIL import Image, ImageDraw, ImageFilter

S = 3
SIZE = 256 * S, 128 * S


def render(id, phase):
    """Paint one looping frame. Only dispatch lava_splash on confirmed contact."""
    t = tau * phase
    layer = Image.new("RGBA", SIZE)
    draw = ImageDraw.Draw(layer)

    def shape(points, color):
        draw.polygon([(round(x*S), round(y*S)) for x, y in points], color)

    def oval(x, y, a, b, color, angle=0, wobble=0):
        def point(u):
            scale = 1 + wobble * (sin(3*u+t) + .5*cos(5*u-t))
            dx, dy = a*cos(u)*scale, b*sin(u)*scale
            return x + dx*cos(angle) - dy*sin(angle), y + dy*cos(angle) + dx*sin(angle)
        shape([point(i*tau/80) for i in range(80)], color)

    def ribbon(start, end, path, width, color):
        edge = [[], []]
        for i in range(101):
            u = i/100
            x = start + (end-start)*u
            y, w = path(u), width(u)
            edge[0].append((x, y-w))
            edge[1].append((x, y+w))
        shape(edge[0] + edge[1][::-1], color)

    def molten(x, y, r, angle=0):
        for dx, dy, a, b, c in [
            (0, 0, 1.12, 1, "#782035"), (0, -.06, 1, .84, "#d33225"),
            (.08, -.13, .86, .71, "#ff6d1b"), (.14, -.18, .64, .5, "#ffc633"),
            (.22, -.26, .38, .29, "#fff6af")]:
            oval(x+r*dx, y+r*dy, a*r, b*r, c, angle, .08)

    if id == "lava_splash":
        # Surface contact lies at tile centre. Back-curling arcs break into beads.
        for i, velocity in enumerate([-83, -49, -19, 17, 47, 82]):
            u = (phase + i*.34) % 1
            r = (4 + i % 3)*sin(pi*u)
            height = 50 - abs(velocity)*.32
            molten(128 + velocity*u, 65 - 4*height*u*(1-u), r, u*pi)
    elif id in ("lava_gun", "lavawerfer"):
        big = id == "lavawerfer"
        for i in range(8):
            u = (phase + i*.375) % 1
            sign = (-1)**i
            x = 186 - 168*u
            y = 64 + sign*(19 + (i*7)%29)*sin(pi*u) + 8*u
            molten(x, y, (3+i%5)*sin(pi*u))
        if not big:
            # The direct tool drips in four heavy knots. Each droplet
            # advances by one position per loop, leaving clear air between
            # the last streaks instead of forming a continuous bright rod.
            def stream(x):
                u = (x-10)/218
                return 64 + (10 + 7*sin(t - 8*u))*sin(pi*u)
            molten(13, 64, 6 + 1.2*sin(t))
            for i in range(4):
                u = (phase + i) / 4
                x = 10 + u*218
                growth = sin(pi*u)**.43
                r = (8 + 5*u)*growth
                tail = max(8, x - 34*growth)
                for k, c in enumerate(("#922032", "#ec3a1c", "#ff931f", "#ffda50")):
                    ribbon(tail, x, lambda f: stream(tail+(x-tail)*f),
                           lambda f: r*(1-k*.24)*f**1.4*.93, c)
                molten(x, stream(x), r, .18*cos(t-6*u))
            molten(227, 64, 16+1.6*sin(t))
        else:
            def flow(u):
                return 64 + 9*sin(t-9*u)*(1-u)
            def spread(u):
                return (5+13*u+3*sin(t-15*u))*(.22+u)*(1-.75*u**8)
            for k, color in enumerate(("#922032", "#ec3a1c", "#ff931f", "#ffda50")):
                ribbon(9, 211, flow, lambda u: spread(u)*(1-k*.26)*min(1, u*8), color)
            for i in range(4):
                u = (phase + i/4) % 1
                molten(9+202*u, flow(u), spread(u)*sin(pi*u)*1.24)
            molten(207, 64, 34+1.4*sin(t))
            for i in range(6):
                a = t+i*tau/6
                oval(207+31*cos(a), 64+26*sin(a), 7, 3.6, "#85202c", a+pi/2, .14)
    else:
        rank = ("plasmapistole", "plasmagewehr", "plasmawerfer").index(id)
        radius = (17, 21, 33)[rank]
        x = 246 - radius
        edge, middle, light = [
            ("#16549e", "#08cfc9", "#94ffea"),
            ("#4335ac", "#7371ff", "#61fbff"),
            ("#51177f", "#a24eff", "#efa4ff")][rank]
        for j in range(rank+2):
            def wave(u):
                return 64 + (11+7*rank)*sin((7+rank*2)*u-t+j*tau/(rank+2))*sin(pi*u)**.6
            for w, c in ((6, edge), (4.4, middle), (2, light)):
                ribbon(7+5*j, x, wave, lambda u: w*sin(pi*u)**.68, c)
        oval(x, 64, radius, radius, edge, wobble=.04)
        oval(x, 63, radius*.9, radius*.86, middle, wobble=.04)
        oval(x, 62, radius*.68, radius*.7, light, wobble=.07)
        if rank:
            for j in range(rank):
                a = .5*sin(t) + j*1.35 - .62
                def orbit(u, width):
                    dx, dy = 1.36*radius*cos(u), .47*radius*sin(u)+width
                    return x-6+dx*cos(a)-dy*sin(a), 64+dx*sin(a)+dy*cos(a)
                for w, c in ((3.1, edge), (1.7, "#73fff9")):
                    shape([orbit(i*pi/42, w*sin(i*pi/56)) for i in range(56)] +
                          [orbit(i*pi/42, -w*sin(i*pi/56)) for i in reversed(range(56))], c)
        for i in range(6):
            u = (i*.4-phase) % 1
            px, py = 16+161*u, 64+(-1)**i*(16+5*i)*sin(pi*u)
            r = 5*sin(pi*u)
            oval(px, py, r, r*.4, light if i%2 else middle, -.22)
        for scale, c in ((.6, light), (.49, "#fffff2")):
            shape([(x+radius*scale*cos(i*pi/4)*(1 if i%2==0 else .34),
                    62+radius*scale*1.18*sin(i*pi/4)*(1 if i%2==0 else .34))
                   for i in range(8)], c)
    # Blur in premultiplied space to preserve saturated contours over snow.
    return layer.convert("RGBa").filter(ImageFilter.GaussianBlur(.46*S)).resize(
        (256, 128), Image.Resampling.LANCZOS).convert("RGBA")
