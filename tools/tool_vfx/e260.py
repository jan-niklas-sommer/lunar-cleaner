"""E260. Original Eisplanet artwork, CC0-1.0. Straight alpha, sRGB.
The E179 upright flame and impact sheets have a different pivot and cadence.
These strokes start at the mouth or wick. Contact steam is supplied separately.
"""
from math import cos, pi, sin, tau

from PIL import Image, ImageDraw, ImageFilter

S = 3


def _paper():
    return Image.new("RGBA", (256 * S, 128 * S))


def _oval(draw, x, y, w, h, color):
    draw.ellipse(((x-w)*S, (y-h)*S, (x+w)*S, (y+h)*S), color)


def _soften(image, radius):
    return image.convert("RGBa").filter(ImageFilter.GaussianBlur(radius*S)).convert("RGBA")


def _breath(phase):
    cloud = _paper()
    # A thin curl connects successive exhalations to the mouth.
    brush = ImageDraw.Draw(cloud)
    for i in range(65):
        t = i / 64
        y = 64 + 4*t*sin(tau*(phase-t))
        _oval(brush, 8+72*t, y, 4, 3+10*t, (221, 246, 255, int(124*(1-t*t))))

    for age in sorted(((phase+i/3) % 1 for i in range(3)), reverse=True):
        puff = _paper()
        brush = ImageDraw.Draw(puff)
        x = 14 + 189*age
        y = 64 - 17*age**2 + 6*sin(tau*age)
        r = 5 + 32*age**0.83
        lobes = [(-.72,.05,.6), (.01,.26,.87), (.48,-.17,.77), (-.18,-.42,.73)]
        for dy, scale, color in [
            (.105, 1, (77, 144, 209, 216)),
            (-.04, .98, (159, 217, 250, 229)),
            (-.15, .87, (235, 252, 255, 226)),
        ]:
            for u, v, size in lobes:
                _oval(brush, x+u*r, y+(v+dy)*r, r*size*scale, r*size*scale, color)
        _oval(brush, x-.25*r, y-.83*r, .31*r, .15*r, (255,255,255,246))
        _oval(brush, x+.76*r, y-.55*r, .13*r, .1*r, (255,255,255,236))
        _oval(brush, x-.86*r, y+.91*r, .16*r, .16*r, (211,240,255,170))
        fade = min(1, age*8) * (1-age**2)**2
        puff.putalpha(puff.getchannel("A").point(lambda a: a*fade))
        cloud.alpha_composite(puff)
    return _soften(cloud, 1.55)


def _fire(tool, phase):
    # Draw the tip and folds as distinct curved strokes, outside to inside.
    stock = tool == "feuerstock"
    storm = tool == "sturmfeuerzeug"
    angle = tau*phase
    length, width, lift = {
        "feuerstock": (129, 22, 24),
        "feuerzeug": (182, 34, 30),
        "sturmfeuerzeug": (223, 19, 6),
    }[tool]
    length += (11 if stock else 6)*sin(angle) + 4*cos(2*angle)
    body = _paper()
    brush = ImageDraw.Draw(body)
    palette = (
        [(68,71,179,187), (53,141,238,218), (107,227,255,245), (255,254,217,248)]
        if storm else
        [(206,61,23,189), (255,111,30,236), (255,191,44,248), (255,248,169,255)]
    )

    def stroke(extent, bend, radius, color):
        top, bottom = [], []
        for i in range(81):
            t = i/80
            u = t*extent
            x = 6+length*u
            wave = sin(8*u-angle) + .36*cos(14*u-2*angle)
            y = 64-lift*u*u + width*(bend*t**1.65 + wave*u*.42)
            w = width*radius*(sin(t*pi)**.56)*(1.36-1.32*t)
            w *= 1 + .11*cos(9*u-angle)
            top.append((x*S, (y-w)*S))
            bottom.append((x*S, (y+w)*S))
        brush.polygon(top + bottom[::-1], color)

    for layer, color in enumerate(palette):
        f = (1, .87, .64, .37)[layer]
        reach = (1, .96, .77, .48)[layer]
        if stock or storm:
            stroke((.62+.07*cos(angle))*reach, -1.26*f, .6*f, color)
        stroke((.7+.05*sin(angle))*reach, (1.42 if stock else .83)*f, .52*f, color)
        stroke(reach, 0, f, color)

    for index in range(6 if stock else 3):
        t = (phase + index*.381966) % 1
        direction = 1 if index % 2 else -1
        x = 41 + t*(197-index*7)
        y = 64 + direction*(22 + (29-index)*sin(2.1*t)) - 4*t
        size = (2.8+index%3)*sin(t*pi)
        if size < .3:
            continue
        rgb = palette[2][:3]
        _oval(brush, x, y, size*1.56, size, (*rgb, int(230*(1-t*t))))
        _oval(brush, x-1, y-.5, size*.85, size*.54, (255,251,200,int(255*(1-t*t))))
    glow = _soften(body, 3.5)
    glow.putalpha(glow.getchannel("A").point(lambda a: a*.27))
    glow.alpha_composite(_soften(body, .64))
    return glow


def render(id, phase):
    """Sample a looping local effect. The right edge is the maximum reach."""
    phase %= 1
    frame = _breath(phase) if id == "atem" else _fire(id, phase)
    # Guard the atlas gutters even after filtering the halo.
    frame = frame.resize((256, 128), Image.Resampling.LANCZOS)
    frame.paste((0, 0, 0, 0), (0, 0, 2, 128))
    return frame
