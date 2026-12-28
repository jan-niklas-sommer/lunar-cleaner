"""Surface fractures for one field, a group of fields and the entire planet.

First scatter reflections off the ice. Keep the much closer sounds of trapped
air escaping and meltwater dripping in front of this diffuse return.
"""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
if __name__ == "__main__":
    sys.path.insert(0, str(HERE.parent))

from menu.foley_dsp import Cue


def main():
    # 45. A pinhole in the ice and the first small burst of air.
    c = Cue(HERE, 520)
    c.hit("split", 13, .23, .45, high=4100, body=950, decay=125)
    c.hit("shimmer", 126, .17, .87, high=5600, body=1750)
    c.reflections(454, 7, 126, .94)
    c.hit("snap", 0, .66, .83, start=4, high=6400, body=650)
    c.hit("crack", 5, .47, .76, start=15, end=146, low=95, high=4100, body=360)
    c.hit("drop", 39, .43, .78, high=6200, body=780, end=93, decay=67)
    c.hit("ripple", 4, .12, .83, high=2500, low=130, decay=118)
    c.reflections(455, 8, 92, .32)
    c.save("field", .60, .064)

    # 46. Two edges shear in succession. A smaller sliver answers the second.
    c = Cue(HERE, 580)
    c.hit("shimmer", 18, .34, .52, high=4600, body=980)
    c.hit("jingle", 117, .32, .69, end=161, high=5200, body=1350)
    c.hit("settle", 226, .31, .88, high=6200, body=1800)
    c.reflections(464, 12, 144, .83)
    c.hit("snap", 0, .63, .76, start=5, high=5800, body=850)
    c.hit("crack", 143, .48, .98, start=355, low=110, high=5900, body=490)
    c.hit("drop", 154, .61, 1.17, high=6200, body=990, end=93, decay=82)
    c.hit("bubbles", 101, .32, 1.27, high=5200, body=890, decay=120)
    c.hit("ripple", 24, .11, 1.51, high=2500, low=130, decay=199)
    c.reflections(465, 11, 126, .37)
    c.save("multiple", .66, .074)

    # 47. The last sheet gives way. A deep fracture travels across the lake.
    # The last fragments melt and a final droplet falls into open water.
    c = Cue(HERE, 920)
    c.hit("split", 32, .32, .34, low=90, high=3100, body=660)
    c.hit("jingle", 102, .26, .63, high=6300, body=1260, decay=355)
    c.hit("shimmer", 268, .31, .87, high=6800, body=2600)
    c.hit("settle", 476, .31, 1.03, high=6300, body=2110)
    c.hit("ripple", 226, .072, 2.4, high=2700, low=200, decay=191)
    c.reflections(474, 16, 248, 1.05)
    c.hit("crack", 0, .72, .72, start=357, low=80, high=4700, body=410)
    c.hit("crush", 6, .59, .39, low=69, high=2400, body=230, decay=400, start=203)
    c.hit("sheet", 19, .27, 1.77, low=165, high=8300, body=1650, decay=350, start=204)
    c.hit("bubbles", 137, .38, .78, high=5400, body=990, decay=255)
    c.hit("drop", 329, .26, 1.34, high=7800, body=1170)
    c.hit("bubbles", 466, .145, 1.86, high=8200, body=2300, decay=210)
    c.hit("drop", 660, .127, 1.13, high=7600, body=1640, end=115)
    c.hit("lake", 0, .21, .47, high=1700, low=91, decay=271)
    c.reflections(475, 14, 168, .48)
    c.save("victory", .70, .074)


if __name__ == "__main__":
    main()
