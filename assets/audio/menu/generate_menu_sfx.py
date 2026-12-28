"""Six short console gestures. Run offline with Python 3 and NumPy."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
if __name__ == "__main__":
    sys.path.insert(0, str(HERE.parent))

from menu.foley_dsp import Cue


def main():
    # 38. A single detent under frosted glass. Nearly silent by the next hover.
    c = Cue(HERE, 64)
    c.hit("trigger", 0, .63, 1.08, start=19, end=49, high=5800, body=970)
    c.hit("tick", 1, .54, .79, high=4100, body=1200, decay=11)
    c.hit("latch", 5, .18, .78, start=56, end=91, high=2200, body=450)
    c.reflections(384, 2, 8, .13)
    c.save("focus", .57, .073)

    # 39. The key moves, the cassette latch catches, a steel pin springs back.
    c = Cue(HERE, 112)
    c.hit("toggle", 0, .63, 1.14, start=9, end=61, body=550)
    c.hit("latch", 6, 1., .89, start=92, high=7100, body=610)
    c.hit("trigger", 38, .44, .98, start=52, high=5800)
    c.hit("tick", 29, .28, .63, high=3700, decay=18)
    c.reflections(394, 3, 14, .21)
    c.save("activate", .73, .103)

    # 40. The mechanism opens. Let the rail slide and soften the return stop.
    c = Cue(HERE, 90)
    c.hit("eject", 0, .74, 1.34, end=88, high=4400, body=1670)
    c.hit("reset", 1, .41, .88, start=8, high=6700, decay=15)
    c.hit("tick", 7, .33, .52, high=3500, decay=8)
    c.hit("latch", 23, .49, .67, start=112, high=2200, body=420, decay=18)
    c.reflections(404, 2, 12, .17)
    c.save("back", .65, .086)

    # 41. The key bottoms out, rebounds, and hits the padded stop a second time.
    c = Cue(HERE, 145)
    c.hit("latch", 0, .81, .54, start=119, end=152, high=1750, body=320)
    c.hit("toggle", 0, .37, .71, start=10, end=52, high=4800)
    c.hit("eject", 50, .82, .56, start=3, high=1800, body=310, decay=24)
    c.hit("trigger", 53, .76, .33, start=51, high=2350, decay=15)
    c.hit("latch", 62, .75, .46, start=120, high=2000, body=280, decay=22)
    c.reflections(414, 4, 17, .18)
    c.save("reject", .74, .079)

    # 42. A metal token hits the payout tray and bounces among the other coins.
    c = Cue(HERE, 236)
    c.hit("trigger", 0, .45, .87, start=17, end=55, high=5100)
    c.hit("latch", 11, .39, .68, start=116, high=3700, body=420, decay=20)
    c.hit("coin", 37, 1., .57, high=8700, body=2000)
    c.hit("tick", 51, .5, .47, high=4200, body=1400)
    c.hit("coin", 124, .52, .94, high=6100, body=4400, end=66)
    c.hit("tick", 133, .3, .63, high=5200, body=2150)
    c.reflections(424, 5, 65, .42)
    c.save("purchase", .78, .09)

    # 43. The relay chatters. Short grains from the rail add contact noise
    # before the heavier circuit breaker cuts the link.
    c = Cue(HERE, 193)
    c.hit("relay", 0, .66, .89, high=7800, body=2100)
    c.hit("eject", 0, .31, 1.45, start=4, end=88, high=9100, low=900, decay=23)
    c.hit("trigger", 36, .51, .73, start=52, high=6500)
    c.hit("reset", 49, .43, .87, start=13, high=5900)
    for i, t in enumerate([8, 19, 53, 70, 88, 96]):
        speed = (1.14, 1.66, 1.32, .93, .73, 1.82)[i]
        c.hit("eject", t, .39, speed, start=29 + i*6, end=42 + i*6,
              low=1700, high=7800, body=3300)
    c.hit("toggle", 129, .86, .51, start=9, high=3800, body=350)
    c.hit("eject", 132, .57, .61, start=89, high=2650, body=650)
    c.reflections(434, 3, 17, .15)
    c.save("connection_error", .72, .062)


if __name__ == "__main__":
    main()
