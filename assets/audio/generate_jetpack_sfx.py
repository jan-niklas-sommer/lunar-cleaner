"""Original jetpack SFX. Run python assets/audio/generate_jetpack_sfx.py with NumPy."""
import numpy as np

from world.generate_motion_sfx import SR, TAU, band, save


def ignite():
    # The thrust bed already runs at ignition. Add valve contact and a brief
    # pressure front with a low chamber resonance opening into the steady jet.
    rng = np.random.default_rng(141)
    n = round(.28 * SR)
    t = np.arange(n) / SR
    valve = .65 * band(rng,n,2950,.67) * np.exp(-t/.006)
    lag = np.maximum(0., t-.008)
    pressure = (1-np.exp(-lag/.0035)) * np.exp(-lag/.064)
    chamber = np.sin(TAU*(158*lag + 104*.023*(1-np.exp(-lag/.023))))
    flash = band(rng,n,530,.95) + .64*band(rng,n,3300,.87)
    y = valve + pressure * (1.42*chamber + flash + .62*band(rng,n,121,.58))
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
    # Nozzle pressure drops, high steam gives way to the valve closing.
    low = np.sin(TAU*(158*t-213*t*t)) * np.exp(-t/.071)
    vent = (1-np.exp(-t/.006))*np.exp(-t/.098)
    steam = band(rng,n,3750,.61)*np.exp(-t/.115) + .72*band(rng,n,1200,.65)
    d = np.maximum(0., t-.213)
    latch = (1-np.exp(-d/.0006))*np.exp(-d/.013)
    tick = .36*np.sin(TAU*734*d) + .21*band(rng,n,2450,.5)
    save("jetpack_cool", .61*low + vent*steam + latch*tick, False, .72, .13933)


if __name__ == "__main__":
    ignite()
    thrust()
    cool()
