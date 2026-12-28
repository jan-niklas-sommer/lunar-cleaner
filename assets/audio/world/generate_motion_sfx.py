"""Road, slipstream and reserve contacts. Run directly or through foley.py."""
import numpy as np

if __package__:
    from . import foley_dsp as fx
else:
    import foley_dsp as fx


def road():
    n = round(fx.SR * 2.615)
    p = fx.TAU * np.arange(n) / n
    rng = np.random.default_rng(8701)
    # Lower pressure fluctuations arrive at the visor independently from the
    # higher-frequency stream crossing the sides of the helmet.
    gust = .9 + .09 * np.sin(2 * p + .55) + .09 * fx.band(rng, n, 4, .94)
    wind = fx.bed("wind", n, 123, 6240, rate=1.16, tilt=-2.78, start=.21, decolor=True)
    air = fx.scatter(rng, n, ["vent"], 126, .125, 480, 3200, speed=.62)
    wind = .42 * fx.diffuse(rng, wind, .85) + .085 * air + .79 * fx.band(rng, n, 152, .85)
    fx.save("motion_wind", gust * wind, True, .56, .1320)

    # Remove the passing car's direction and engine by only using short,
    # high-passed, uncorrelated segments of the rolling sound.
    rng = np.random.default_rng(8702)
    tire = fx.scatter(rng, n, ["street"], 199, .095, 347, 5300)
    powder = fx.scatter(rng, n, ["snow", "snow_back"], 448, .055, 390, 9500,
                        speed=.94)
    tread = 27 * p + .54 * np.sin(4 * p)
    ice = .29 * tire + .71 * fx.band(rng, n, 204, .79) + .14 * fx.band(rng, n, 1330, .66)
    # Compression of fresh powder between tread blocks.
    ice += (.26 + .034 * np.sin(tread)) * np.tanh(.62 * powder) * 2
    # Keep packed snow below the engine as the runtime pitches the tyre up.
    ice = fx.spectrum(ice, 66, 4690, tilt=-1.24)
    fx.save("motion_tire_ice", ice, True, .56, .1127)

    rng = np.random.default_rng(8703)
    gravel = fx.scatter(rng, n, ["gravel", "grit"], 218, .04, 130, 5800, speed=.85)
    taps = fx.scatter(rng, n, ["grit"], 67, .022, 490, 7100, speed=1.19)
    tire = fx.scatter(rng, n, ["street"], 113, .09, 268, 2200, speed=.78)
    contact = (.5 + .5 * np.sin(21 * p + .72 * np.cos(5 * p)))**3
    rock = (.58 + .28 * contact) * fx.band(rng, n, 114, .63)
    rock += .34 * gravel + .32 * tire + .095 * taps
    fx.save("motion_tire_rock", rock, True, .61, .11135)


def alert(empty):
    # A sprung panel contact exciting the warning transducer. The mechanism
    # double-clicks on reserve and a third heavier stop trips on empty.
    n = round((.29 if empty else .20) * fx.SR)
    y = np.zeros(n)
    contacts = ((.002, 1.), (.062, .79), (.127, .87)) if empty else ((.002, 1.), (.078, .72))
    for i, (start, gain) in enumerate(contacts):
        rate = (.82, .68, .47)[i]
        x = fx.clip("off" if i == 1 else "on", 235, 6700, rate=rate, tilt=-2.2)
        # Tame the very narrow contact spike before applying its housing response.
        x = fx.unit(np.tanh(.31 * x))
        fx.add(y, x, start, gain * .11)
        t = np.maximum(0., np.arange(n) / fx.SR - start - .010 / rate)
        ring = fx.TAU * (1093 if empty else 839) * t
        body = np.sin(ring + .41 * np.exp(-t / .003)) * np.exp(-t / .015)
        edge = np.sin(1.81 * ring) * np.exp(-t / .011)
        latch = np.sin(fx.TAU * 285 * t) * np.exp(-t / .025)
        response = .91 * body + .38 * edge + (1.14 if i == 2 else .27) * latch
        y += gain * (1 - np.exp(-t / .00036)) * response
    fx.save("motion_empty" if empty else "motion_reserve", y, False, .76,
            .07716 if empty else .06972)


def main():
    road()
    alert(False)
    alert(True)


if __name__ == "__main__":
    main()
