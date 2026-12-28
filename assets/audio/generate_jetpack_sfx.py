"""Foley jetpack from a gas-torch light, nozzle and pressure response."""
import numpy as np

from world.foley_dsp import SR, TAU, add, band, bed, clip, save


def pulse(t, onset, attack, decay):
    age = np.maximum(0., t - onset)
    return -np.expm1(-age / attack) * np.exp(-age / decay)


def exhaust(rng, n, start, rate):
    """Two turbulent nozzles, pressure fluctuations and the hot mixing layer."""
    fire = bed("blow", n, 69, 6200, rate=rate, start=start, tilt=.86)
    chamber = band(rng, n, 84, .60) + .42 * band(rng, n, 166, .57)
    shear = band(rng, n, 661, .86) + .54 * band(rng, n, 1500, .54)
    pressure = .68 * band(rng, n, 49, .60) + .32 * band(rng, n, 172, .57)
    rip = band(rng, n, 2900, .62) + .54 * band(rng, n, 4930, .48)
    return fire, chamber, shear, rip * (.65 + .52 * np.maximum(pressure, 0.))


def ignite():
    # Tighten the valve-to-flame delay for the input cue. A pressure wave
    # reaches the player before the full roar overlaps the thrust loop.
    rng = np.random.default_rng(141)
    n = round(.32 * SR)
    t = np.arange(n) / SR
    fire, chamber, shear, rip = exhaust(rng, n, .03, .76)
    onset = clip("flame", 66, 10400, rate=1.27)
    # Locate the rise from gas flow to combustion in this particular take.
    frame = 192
    level = np.std(onset[:len(onset)//frame*frame].reshape(-1, frame), axis=1)
    start = max(0, np.argmax(level > .67 * level.max()) * frame - round(.012 * SR))
    y = np.zeros(n)
    add(y, onset[start:], gain=.80)
    age = np.maximum(0., t - .008)
    wavefront = (1 - age / .0038) * np.exp(-age / .0038)
    y += 4.1 * wavefront * -np.expm1(-age / .00036)
    y += 1.46 * chamber * pulse(t, .008, .004, .218)
    y += .41 * band(rng, n, 212, .76) * pulse(t, .008, .004, .068)
    y += .87 * fire * pulse(t, .010, .013, .18)
    y += .68 * shear * pulse(t, .018, .029, .146)
    y += .54 * rip * pulse(t, .022, .021, .162)
    y *= np.clip((.32 - t) / .088, 0., 1.)
    save("jetpack_ignite", y, False, .72, .15941)


def thrust():
    rng = np.random.default_rng(147)
    n = round(1.4 * SR)
    p = TAU * np.arange(n) / n
    fire, chamber, shear, rip = exhaust(rng, n, .27, .93)
    # One chamber shared by the two jets, separate pressure fluctuations.
    left = (.66 + .11 * np.cos(23 * p)) * fire
    right = (.49 + .08 * np.cos(29 * p)) * shear
    y = (.64 + .06 * np.sin(5 * p)) * chamber + left + right + .32 * rip
    save("jetpack_thrust", y, True, .72, .17697)


def cool():
    # The mixer releases thrust with a 43 ms time constant. Hot exhaust
    # disappears rapidly, then the pressure in the chamber settles.
    rng = np.random.default_rng(149)
    n = round(.175 * SR)
    t = np.arange(n) / SR
    fire, chamber, shear, rip = exhaust(rng, n, .82, .62)
    y = .88 * rip * pulse(t, 0., .003, .027)
    y += .61 * shear * pulse(t, 0., .004, .039)
    y += .62 * fire * pulse(t, 0., .002, .047)
    y += .45 * chamber * pulse(t, 0., .005, .051)
    y *= np.clip((.175 - t) / .052, 0., 1.)
    save("jetpack_cool", y, False, .56, .108)


def main():
    ignite()
    thrust()
    cool()


if __name__ == "__main__":
    main()
