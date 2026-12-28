"""Rebuild all 20 world WAVs offline using NumPy. See CREDITS.md for takes."""
from pathlib import Path
import sys

import numpy as np


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from world import generate_motion_sfx, foley_dsp as fx
from world.foley_dsp import SR, TAU, add, band, bed, clip, save


def footsteps():
    # A heel striking packed snow. The crust fractures a moment later under
    # the loaded boot, the toe settles, then loose crystals slide off the welt.
    snow = np.zeros(round(.31 * SR))
    add(snow, clip("heel", 48, 260, rate=1.09), gain=.86)
    add(snow, clip("sole", 185, 720, rate=.78), .008, .29)
    add(snow, clip("snow", 210, 10500, rate=1.13, tilt=-1.9), .002, .93)
    save("step_ice", snow, False, .58, .11749)

    # Dry terrain carries the tread impact rather than the long snow crackle.
    ground = np.zeros(round(.20 * SR))
    add(ground, clip("sole", 60, 5600, rate=.92), gain=.72)
    add(ground, clip("gravel", 130, 7600, rate=1.32), .015, .57)
    add(ground, clip("heel_l", 80, 175, rate=1.46), gain=.5)
    save("step_ground", ground, False, .53, .11218)

    jump = np.zeros(round(.18 * SR))
    add(jump, clip("toe", 86, 1550, rate=1.13), gain=.46)
    add(jump, clip("coat", 160, 7800, rate=1.19, tilt=1.3), .012, .94)
    save("jump", jump, False, .55, .13182)

    # Offset contacts so the two boots have their own distinct weights.
    land = np.zeros(round(.27 * SR))
    add(land, clip("heel", 37, 1320, rate=1.22), gain=.95)
    add(land, clip("heel_l", 50, 860, rate=1.24), .039, .58)
    add(land, clip("toe", 120, 3350, rate=.88), .014, .31)
    add(land, clip("snow_back", 310, 8600, rate=1.48, tilt=-1.3), .013, .36)
    add(land, clip("coat", 215, 5350, rate=1.17), .068, .29)
    land[-2160:] *= np.cos(np.linspace(0, TAU / 4, 2160))**2
    save("land", land, False, .52, .11614)


def wind():
    rng = np.random.default_rng(411)
    n = 3 * SR
    gust = bed("wind", n, 58, 4500, decolor=True, tilt=-4.1)
    # Spread the balcony recording with slower air and a fine moving edge.
    slope = .97 + .096 * band(rng, n, 1.3, .64)
    air = fx.scatter(rng, n, ["vent"], 115, .21, 320, 3650, speed=.39)
    y = .83 * slope * fx.diffuse(rng, gust, .72) + .48 * band(rng, n, 128, .88) + .115 * air
    save("wind", y, True, .46, .12445)


def robot(small):
    n = round((1 if small else 1.4) * SR)
    p = TAU * np.arange(n) / n
    rng = np.random.default_rng(511 if small else 512)
    strokes = 6 if small else 4
    cadence = strokes * p + .22 * np.sin(2 * p) + .1 * np.sin(3 * p)
    # Gear teeth, travel and return stroke through a small or large case.
    load = (.5 + .5 * np.sin(cadence))**2
    speed = .71 if small else .38
    drive = bed("gear", n, 158 if small else 61, 3050, rate=speed,
                start=.076, tilt=-1.75)
    chain = bed("ratchet", n, 515, 5200, rate=speed * .82, tilt=-2)
    case = band(rng, n, 163 if small else 88, .59)
    motor = np.sin((735 if small else 442) * p - 1.7 * np.cos(cadence))
    y = (.47 + .26 * load) * drive + (.12 + .31 * load) * chain
    y += (.69 if small else .76) * (.79 + .36 * load) * case + .24 * load * motor
    if small:
        save("robot_small", y, True, .57, .19056)
    else:
        save("robot_large", y, True, .64, .20276)


def propeller():
    rng = np.random.default_rng(517)
    n = round(1.2 * SR)
    phase = TAU * np.arange(n) / n
    # Exactly two blade passages per revolution at 2250 rpm (75 Hz).
    # Above 300 Hz only, remove the reference aircraft's low engine note.
    blade = 90 * phase
    slip = bed("prop", n, 328, 2900, tilt=.84, decolor=True)
    tip = bed("vent", n, 1170, 7490, rate=.86)
    loading = (.5 + .5 * np.sin(blade))**3
    y = .81 * np.sin(blade) + .29 * np.sin(2 * blade + .61)
    y += (.42 + .54 * loading) * slip + .22 * loading * tip
    y += (.12 + .41 * loading) * band(rng, n, 226, .61)
    save("cessna_prop", y, True, .58, .15839)


def tools():
    rng = np.random.default_rng(521)
    # Pressure regulator, gas column in the hose and turbulent outlet hiss.
    n = round(1.2 * SR)
    flow = bed("gas", n, 460, 8400, rate=.76, tilt=-2.3)
    pressure = .82 + .09 * band(rng, n, 8, .8)
    hose = band(rng, n, 359, .80) + .14 * band(rng, n, 994, .18)
    save("gas", pressure * (.79 * flow + .72 * hose), True, .57, .20328)

    n = round(1.60 * SR)
    fire = bed("blow", n, 60, 5500, rate=.84, tilt=.6)
    sparks = fx.scatter(rng, n, ["spark"], 110, .058, 610, 9700, speed=.63)
    burner = .97 * fire + .43 * band(rng, n, 92, .63) + .093 * np.tanh(.53 * sparks)
    save("burner", burner, True, .65, .22979)

    # A charger with a quiet transformer under the coil and fan. Slightly
    # irregular current draw modulates the switching whine and contact rasp.
    n = round(1.5 * SR)
    p = TAU * np.arange(n) / n
    coil = 150 * p + .06 * np.sin(7 * p)
    draw = .72 + .12 * band(rng, n, 4, .52)
    hum = bed("buzz", n, 121, 3700, rate=.88, tilt=.52)
    y = .34 * hum + .37 * np.sin(coil) + .13 * np.sin(2 * coil + .71)
    y += .45 * band(rng, n, 313, .79) + .18 * bed("gas", n, 588, 4590, rate=.65)
    y += draw * (.16 * np.sin(1419 * p + .76 * np.cos(3 * p)) +
                 .095 * np.tanh(.86 * bed("arc", n, 691, 4930, rate=1.11)))
    save("charge", y, True, .52, .15667)

    # Wide arc with a hot, narrow ion whine. Integer cycles keep both ends
    # in phase even as the sidebands move with changing arc intensity.
    n = round(1.6 * SR)
    p = TAU * np.arange(n) / n
    ion = 1213 * p + 1.93 * np.sin(17 * p) + .46 * np.sin(53 * p)
    arc = bed("arc", n, 930, 9600, rate=.74, start=.21, tilt=-2.16)
    hum = bed("buzz", n, 210, 3900, rate=.82, tilt=1.14)
    corona = (.69 + .23 * np.sin(31 * p)) * band(rng, n, 1745, .47)
    y = .48 * np.sin(236 * p + .75 * np.sin(9 * p)) + .29 * np.sin(ion)
    y += .48 * band(rng, n, 255, .8) + .46 * corona + .32 * np.tanh(.57 * arc)
    y += .15 * hum
    save("plasmabeam", y, True, .58, .18620)


if __name__ == "__main__":
    import generate_jetpack_sfx

    footsteps()
    wind()
    robot(True)
    robot(False)
    propeller()
    tools()
    generate_motion_sfx.main()
    generate_jetpack_sfx.main()
