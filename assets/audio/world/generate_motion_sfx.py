"""Original movement effects and Fourier primitives for jetpack SFX. Requires NumPy."""
import json
from pathlib import Path
import wave

import numpy as np

ROOT = Path(__file__).resolve().parent
SR = 48000
TAU = 2 * np.pi


def band(rng, n, hz, width):
    """Unit RMS texture. Gaussian amplitude in octaves, random phase, periodic by design."""
    f = np.fft.rfftfreq(n, 1 / SR)
    spectrum = np.zeros(len(f), dtype=complex)
    profile = np.exp(-.5 * (np.log2(f[1:-1] / hz) / width)**2)
    spectrum[1:-1] = profile * np.exp(1j * rng.uniform(0, TAU, len(profile)))
    y = np.fft.irfft(spectrum, n=n)
    return y / y.std()


def save(name, y, loop, peak, rms):
    """Preserve the previous files' RMS and headroom without hard clipping."""
    if loop:
        # Keep equal endpoints as expected by the existing seam test.
        d = (y[-1] - y[0]) / 2
        fade = np.cos(np.linspace(0, np.pi / 2, 12))**2
        y[:12] += d * fade
        y[-12:] -= d * fade[::-1]
        window = np.ones_like(y)
    else:
        window = np.ones_like(y)
        window[:24] = np.sin(np.linspace(0, np.pi / 2, 24))**2
        window[-384:] = np.cos(np.linspace(0, np.pi / 2, 384))**2
    y -= np.average(y, weights=window)
    y /= abs(y).max()
    low, high = -3., 12.
    for _ in range(24):
        drive = (low + high) / 2
        shaped = np.tanh(drive * y) if drive > 0 else y * (1 - drive*y*y)
        signal = window * shaped
        signal -= window * signal.sum() / window.sum()
        signal *= peak / abs(signal).max()
        if signal.std() < rms:
            low = drive
        else:
            high = drive
    pcm = np.rint(signal * 32767).astype('<i2')
    assert abs(pcm).max() < .8 * 32768
    assert abs(pcm.std() / 32768 / rms - 1) < .02
    assert pcm[0] == pcm[-1] and (loop or pcm[0] == 0)
    with wave.open(str(ROOT / f"{name}.wav"), "wb") as w:
        w.setparams((1, 2, SR, 0, "NONE", "not compressed"))
        w.writeframes(pcm.tobytes())
    print(json.dumps(dict(name=name, length_s=len(y)/SR, peak=float(abs(pcm).max()/32768),
                          rms=float(pcm.std()/32768), seam=0)))


def road():
    n = round(SR * 2.615)
    p = TAU * np.arange(n) / n
    rng = np.random.default_rng(8701)
    # Turbulence at the helmet, a slower gust passing across the visor.
    gust = .9 + .17*np.sin(2*p+.55) + .09*np.sin(5*p) + .05*np.sin(13*p)
    wind = gust * (.73*band(rng, n, 152, .96) + .57*band(rng, n, 456, 1.1))
    wind += gust**2 * (.18*band(rng, n, 1020, .17) + .18*band(rng, n, 2360, .8))
    save("motion_wind", wind, True, .56, .1320)

    rng = np.random.default_rng(8702)
    # Rolling tread sweeping over a thin film with intermittent crystalline flecks.
    tread = 27*p + .54*np.sin(4*p)
    ice = (.88 + .12*np.sin(tread)) * (.67*band(rng,n,470,.77) + .63*band(rng,n,2220,.72))
    ice += (.3+.17*np.sin(7*p)) * band(rng,n,1470,.12)
    ice += grit(rng, n, 98, 4700, .0026)
    save("motion_tire_ice", ice, True, .56, .1357)

    rng = np.random.default_rng(8703)
    # Tyre deformation over uneven rock and asynchronous gravel taps.
    contact = (.5 + .5*np.sin(21*p + .72*np.cos(5*p)))**3
    rock = (.78+.32*contact) * (.8*band(rng,n,116,.64) + .46*band(rng,n,342,.91))
    rock += .24*band(rng,n,1290,.82) + grit(rng, n, 145, 674, .007)
    save("motion_tire_rock", rock, True, .61, .11585)


def grit(rng, n, count, hz, decay):
    # Circular convolution of sparse contacts with the surface response.
    impacts = np.zeros(n)
    impacts[rng.choice(n, count, replace=False)] = rng.uniform(.25, 1., count)
    t = np.arange(n) / SR
    response = band(rng,n,hz,.57) * np.exp(-t/decay)
    return np.fft.irfft(np.fft.rfft(impacts) * np.fft.rfft(response), n)


def alert(empty):
    # Two contacts for reserve. The third contact latches with a low metal stop.
    rng = np.random.default_rng(8712 if empty else 8711)
    n = round((.29 if empty else .20)*SR)
    y = np.zeros(n)
    contacts = ((.002,1.),(.062,.83),(.127,.80)) if empty else ((.002,1.),(.078,.65))
    for start, gain in contacts:
        t = np.maximum(0., np.arange(n)/SR-start)
        click = .25 * band(rng,n,3450,.68)*np.exp(-t/.003)
        body = np.sin(TAU*(1220 if empty else 931)*t)*np.exp(-t/.013)
        overtone = .42*np.sin(TAU*(2134 if empty else 1697)*t)*np.exp(-t/.009)
        latch = (.72 if empty and start == .127 else .24)*np.sin(TAU*293*t)*np.exp(-t/.021)
        y += gain * (1-np.exp(-t/.00045)) * (click + body + overtone + latch)
    save("motion_empty" if empty else "motion_reserve", y, False, .76, .07716 if empty else .06972)


if __name__ == "__main__":
    road()
    alert(False)
    alert(True)
