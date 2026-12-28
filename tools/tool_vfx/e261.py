"""Original Waldplanet artwork, E261, project license.

Draw one nozzle at a time. Straight-alpha sRGB, phase measured in turns.
The gas heel follows the palette of art/claude-cozy/effekte/flamme_gas.
No source pixels or model data are included.
"""
from math import cos, sin, tau

from PIL import Image, ImageDraw, ImageFilter

# Painted paths: end x, lateral reach, belly radius, curl, rhythm offset.
# The large flamethrower uses broad rolling lobes, the weeder a split fan.
PATHS = {
    "bunsenbrenner": [(137, -16, 8, 6, 1), (228, 0, 15, 8, 0)],
    "unkrautbrenner": [(163, -43, 12, 6, 1), (191, 42, 13, -6, 4),
                       (219, -22, 14, 8, 3), (233, 10, 15, -9, 0)],
    "doppel_unkrautbrenner": [(210, 25, 16, -11, 3), (231, -19, 19, 10, 0),
                              (136, 0, 12, -5, 2)],
    "flammenwerfer": [(161, 33, 17, -15, 4), (196, -37, 16, 10, 0),
                       (235, 6, 26, -18, 1), (117, -14, 12, 9, 5)],
    "grosser_flammenwerfer": [(149, -39, 19, 12, 1), (182, 38, 21, -16, 3),
                               (211, -26, 26, 18, 0), (232, 15, 26, -17, 4),
                               (185, 0, 29, -15, 2)],
}

S = 3


def render(id, phase):
    paths = PATHS[id]
    t = phase * tau
    canvas = Image.new("RGBA", (256*S, 128*S))
    brush = ImageDraw.Draw(canvas)

    def tongue(path, length, width, color):
        end, reach, belly, curl, offset = path
        beat = t + offset
        end = 5 + (end - 5 + 9*sin(beat) + 3*cos(2*t-offset))*length
        top, bottom = [], []
        for i in range(97):
            u = i/96
            x = 5 + (end-5)*u
            wave = x*.046 - t + offset
            y = (64 + reach*(u*length)**1.37 + curl*u*length*
                 (.52*sin(wave) + .25*sin(wave*1.7 + .7*t) + .36*sin(u*tau)))
            # Rounded base, billowing middle, trailing point.
            r = belly*width*(1-u)**.69*(.32 + 2.15*u**.86)
            r *= min(1, (x-5)**.5/2) * (1 + .21*sin(wave*2+.4) + .12*cos(wave))
            top.append((S*x, S*(y-r)))
            bottom.append((S*x, S*(y+r)))
        brush.polygon(top + bottom[::-1], color)

    for length, width, color in (
        (1, 1, (195, 53, 47, 166)),
        (.976, .90, (251, 85, 32, 218)),
        (.904, .78, (255, 136, 33, 228)),
        (.795, .61, (255, 201, 60, 242)),
        (.637, .39, (255, 239, 133, 249)),
    ):
        for path in paths:
            tongue(path, length, width, color)

    gas = id == "bunsenbrenner"
    heel = (113 if gas else 93, 0, 11, 4, .5)
    if gas:
        tongue(heel, 1, 1, (61, 120, 209, 224))
        tongue(heel, .8, .74, (89, 217, 245, 236))
    tongue(heel, .59, .49, (255, 255, 227, 247))

    # Each ember disappears completely before winding back to its origin.
    for j in range(len(paths)+1):
        age = (phase + j*.382) % 1
        weight = sin(age*tau/2)
        x = 50 + 177*age + 8*cos(j)
        y = 64 + (-1)**j * (13 + 28*age + 3*len(paths) + 4*sin(t+j))
        for scale, rgb in ((1, (249, 86, 29)), (.57, (255, 232, 119))):
            r = scale*weight*(2.2 + j%3*.55)
            brush.ellipse(((x-1.6*r)*S, (y-r)*S, (x+1.6*r)*S, (y+r)*S),
                          (*rgb, round(246*weight)))

    image = canvas.resize((256, 128), Image.Resampling.LANCZOS)
    haze = Image.new("RGBA", image.size, (255, 129, 38))
    haze.putalpha(image.getchannel("A").filter(ImageFilter.GaussianBlur(2)).point(
        lambda a: a*.28))
    frame = Image.alpha_composite(haze, image)
    frame.paste((0, 0, 0, 0), (0, 0, 2, 128))
    return frame
