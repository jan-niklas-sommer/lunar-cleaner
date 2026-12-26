"""Original jetpack SFX. Run python assets/audio/generate_jetpack_sfx.py with NumPy."""
import numpy as np

from world.generate_motion_sfx import SR, TAU, band, save


def pulse(t, onset, attack, decay):
    age = np.maximum(0., t - onset)
    return -np.expm1(-age / attack) * np.exp(-age / decay)


def plume(rng, t):
    # Independent Fourier textures for chamber turbulence, the mixing layer
    # and hot gas tearing at the nozzle lip. Pressure fluctuations break up
    # the broadband hiss in short correlated bursts.
    n = len(t)
    chamber = band(rng, n, 88, .61) + .64 * band(rng, n, 196, .56)
    shear = band(rng, n, 524, .89) + .60 * band(rng, n, 1140, .66)
    rip = band(rng, n, 2520, .67) + .54 * band(rng, n, 4860, .51)
    pressure = .62 * band(rng, n, 62, .68) + .38 * band(rng, n, 216, .5)
    return chamber, shear, rip * (.73 + .59 * np.maximum(pressure, 0.))


def ignite():
    # The mixer ramps up sustained thrust over the first few tenths of a
    # second. Start with a compressive front followed by rapid rarefaction,
    # then open the exhaust into a dense, widening roar above that loop.
    rng = np.random.default_rng(141)
    n = round(.32 * SR)
    t = np.arange(n) / SR
    chamber, shear, rip = plume(rng, t)
    age = np.maximum(0., t - .008)
    front = -np.expm1(-age / .00036) * (1. - age / .0033) * np.exp(-age / .0033)
    y = 2.8 * front + .26 * rip * pulse(t, 0., .001, .011)
    y += 1.11 * chamber * pulse(t, .008, .004, .173)
    y += .75 * band(rng, n, 69, .43) * pulse(t, .014, .014, .091)
    y += .75 * shear * pulse(t, .009, .019, .222)
    y += .66 * rip * pulse(t, .014, .034, .198)
    y += .62 * band(rng, n, 315, .76) * pulse(t, .046, .034, .166)
    y *= np.clip((.32 - t) / .046, 0., 1.)
    save("jetpack_ignite", y, False, .72, .15941)


def thrust():
    rng = np.random.default_rng(147)
    n = round(1.4 * SR)
    p = TAU * np.arange(n) / n
    # Integer cycles at the loop boundary. The two nozzle beds pulse
    # independently above a common low chamber rumble.
    pressure = 1. + .066*np.sin(5*p) + .038*np.sin(17*p)
    chamber = .83*band(rng,n,158,.43) + .39*np.sin(126*p+.33*np.sin(6*p))
    left = (.64+.09*np.cos(23*p))*band(rng,n,625,1.05)
    right = (.48+.08*np.cos(29*p))*band(rng,n,1760,.94)
    air = .24*band(rng,n,4800,.6)
    save("jetpack_thrust", pressure*(chamber+left+right)+air, True, .72, .17697)


def cool():
    # The existing thrust loop retires with a 43 ms time constant. Let the
    # flame collapse on top of it. The bright edge goes first, leaving only
    # residual chamber turbulence and no second ignition or latch.
    rng = np.random.default_rng(149)
    n = round(.175 * SR)
    t = np.arange(n) / SR
    chamber, shear, rip = plume(rng, t)
    y = .78 * rip * pulse(t, 0., .003, .031)
    y += .88 * shear * pulse(t, 0., .004, .048)
    y += .55 * chamber * pulse(t, 0., .004, .062)
    y *= np.clip((.175 - t) / .052, 0., 1.)
    save("jetpack_cool", y, False, .56, .108)


if __name__ == "__main__":
    ignite()
    thrust()
    cool()
