"""Original jetpack SFX. Run python assets/audio/generate_jetpack_sfx.py with NumPy."""
import numpy as np

from world.generate_motion_sfx import SR, TAU, band, save


def pulse(t, onset, attack, decay):
    age = np.maximum(0., t - onset)
    return -np.expm1(-age / attack) * np.exp(-age / decay)


def valve(rng, t, onset, scale):
    # The same spool travels in both directions. Its seat and retaining clip
    # ring at different inharmonic bands, excited again by a weaker rebound.
    n = len(t)
    plate = band(rng, n, 723 * scale, .155) + .61 * band(rng, n, 1560 * scale, .078)
    clip = band(rng, n, 3380 * scale, .066) + .35 * band(rng, n, 5010 * scale, .18)
    strike = band(rng, n, 3130, .8)
    contact = strike * pulse(t, onset, .00012, .0023)
    contact += plate * pulse(t, onset, .0003, .012)
    contact += .54 * clip * pulse(t, onset + .0007, .00021, .018)
    contact += .52 * (strike + plate) * pulse(t, onset + .0084, .00024, .0043)
    return contact


def ignite():
    # Thrust is already running. A pilot valve clicks, then two staggered
    # pressure fronts load the harness and blow through the nozzle throats.
    rng = np.random.default_rng(141)
    n = round(.28 * SR)
    t = np.arange(n) / SR
    y = 1.14 * valve(rng, t, .001, 1.)
    y += .42 * band(rng, n, 2640, .55) * pulse(t, .011, .002, .018)
    for start, weight in ((.033, 1.), (.054, .78)):
        chamber = band(rng, n, 136, .54) + .57 * band(rng, n, 349, .42)
        fracture = band(rng, n, 940, .78) + .58 * band(rng, n, 3190, .49)
        y += weight * chamber * pulse(t, start, .0023, .066)
        y += weight * fracture * pulse(t, start, .0008, .021)
    y += .56 * band(rng, n, 620, .87) * pulse(t, .058, .017, .082)
    y += .22 * band(rng, n, 2210, .58) * pulse(t, .067, .016, .071)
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
    rng = np.random.default_rng(149)
    n = round(.38 * SR)
    t = np.arange(n) / SR
    # Feed shuts first. Residual gas vents in two stages through the relief
    # port, the seat snaps shut, then the spring catches against its stop.
    y = .62 * valve(rng, t, .001, .91)
    y += .93 * band(rng, n, 172, .57) * pulse(t, .002, .002, .036)
    y += .66 * band(rng, n, 3420, .55) * pulse(t, .017, .004, .064)
    y += .53 * band(rng, n, 1650, .48) * pulse(t, .031, .012, .089)
    y += .50 * band(rng, n, 820, .56) * pulse(t, .095, .005, .051)
    y += .23 * band(rng, n, 4310, .33) * pulse(t, .104, .003, .042)
    y *= 1. - .94 * np.clip((t - .181) / .012, 0., 1.)
    y += .76 * valve(rng, t, .190, 1.)
    y += .48 * band(rng, n, 335, .36) * pulse(t, .191, .0008, .024)
    y += .32 * valve(rng, t, .228, 1.11)
    save("jetpack_cool", y, False, .72, .13933)


if __name__ == "__main__":
    ignite()
    thrust()
    cool()
