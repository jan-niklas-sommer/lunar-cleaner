"""Shared, offline Foley processing. NumPy only. All material is mono, 48 kHz."""
from pathlib import Path
import wave

import numpy as np


ROOT = Path(__file__).resolve().parent
SR = 48_000
TAU = np.pi * 2
with np.load(ROOT / "recordings.npz", allow_pickle=False) as archive:
    RECORDINGS = {name: pcm.astype(float) / 32768 for name, pcm in archive.items()}


def unit(x):
    return (x - x.mean()) / x.std()


def spectrum(x, low, high, *, tilt=0):
    """Zero-phase bandpass. Tilt is dB/octave. For looping input the filter wraps."""
    freq = np.fft.rfftfreq(len(x), 1 / SR)
    f = np.maximum(1., freq)
    gain = (f / 500)**(tilt / 6.0206)
    gain /= np.sqrt((1 + (low / f)**8) * (1 + (f / high)**8))
    gain[0] = 0
    return unit(np.fft.irfft(np.fft.rfft(x) * gain, len(x)))


def band(rng, n, hz, width):
    """Gaussian spectral envelope in octaves, periodic by construction."""
    f = np.fft.rfftfreq(n, 1 / SR)
    bins = np.zeros(len(f), dtype=complex)
    profile = np.exp(-.5 * (np.log2(f[1:-1] / hz) / width)**2)
    bins[1:-1] = profile * np.exp(1j * rng.uniform(0, TAU, len(profile)))
    return unit(np.fft.irfft(bins, n))


def clip(key, low, high, *, rate=1., tilt=0):
    """Band-limit before varispeed playback and retain the recorded attack."""
    x = RECORDINGS[key]
    margin = 960
    y = spectrum(np.pad(x, margin), low / rate, min(high, 17_000) / rate,
                 tilt=tilt)[margin:-margin]
    y = np.interp(np.arange(0, len(y), rate), np.arange(len(y)), y)
    y[-384:] *= np.cos(np.linspace(0, TAU / 4, 384))**2
    return y / y.std()


def add(y, x, start=0, gain=1):
    """Place one contact without wrapping it back into the attack."""
    i = round(start * SR)
    take = x[:len(y) - i]
    y[i:i + len(take)] += gain * take


def bed(key, n, low, high, *, rate=1., tilt=0, start=0, decolor=False):
    """Turn a recording into a continuous bed with an equal-power splice."""
    raw = RECORDINGS[key][round(start * SR):]
    length = round(n * rate)
    fade = min(round(.14 * SR), length // 2, len(raw) - length)
    if fade < 480:
        raise ValueError(f"{key} needs a longer recording")
    x = raw[:length].copy()
    a = np.linspace(0, TAU / 4, fade)
    x[:fade] = x[:fade] * np.sin(a) + raw[length:length + fade] * np.cos(a)
    if decolor:
        # Suppress the resonances of the recording site, not its changing gusts.
        spec = np.fft.rfft(x)
        power = np.convolve(abs(spec)**2, np.ones(101) / 101, mode='same')
        x = np.fft.irfft(spec / np.sqrt(power + 1e-5 * power.max()), len(x))
    x = spectrum(x, low / rate, high / rate, tilt=tilt)
    # Fourier interpolation also drops any bins above the destination Nyquist.
    bins = np.fft.rfft(x)
    bins[-1] = 0
    return unit(np.fft.irfft(bins, n))


def diffuse(rng, x, amount):
    """Spread local transients in a loop without changing its power spectrum."""
    bins = np.fft.rfft(x)
    bins[1:-1] *= np.exp(1j * amount * rng.uniform(-np.pi, np.pi, len(bins) - 2))
    return np.fft.irfft(bins, len(x))


def scatter(rng, n, keys, count, duration, low, high, *, speed=1):
    """Reassemble small recorded events with overlapping Hann windows."""
    sources = [clip(k, low, high, rate=speed) for k in keys]
    y = np.zeros(n)
    for _ in range(count):
        x = sources[rng.integers(len(sources))]
        length = round(duration * SR * rng.uniform(.7, 1.3))
        idx = np.arange(length) * rng.uniform(.82, 1.15)
        idx += rng.uniform(0., len(x) - idx[-1] - 1)
        grain = np.interp(idx, np.arange(len(x)), x)
        start = rng.integers(n)
        y[(start + np.arange(length)) % n] += grain * np.hanning(length)
    return unit(y)


def save(name, y, loop, peak, rms):
    """Match the mixer reference RMS with smooth crest-factor control."""
    if loop:
        # Put the join on a small slope, away from exposed edge transients.
        i = np.argmin(np.abs(y - np.roll(y, 1)) + .05 * np.abs(y))
        y = np.roll(y, -i)
        y[0] = y[-1] = (y[0] + y[-1]) / 2
    window = np.ones_like(y)
    if not loop:
        window[:24] = np.sin(np.linspace(0, TAU / 4, 24))**2
        window[-384:] = np.cos(np.linspace(0, TAU / 4, 384))**2
    y -= np.average(y, weights=window)
    y /= abs(y).max()
    # Do not expand a naturally softer transient merely to hit the peak ceiling.
    lo, hi = 0., 40.
    for _ in range(20):
        drive = (lo + hi) / 2
        shaped = np.tanh(drive * y)
        signal = window * (shaped - np.average(shaped, weights=window))
        signal *= rms / signal.std()
        if abs(signal).max() > peak:
            lo = drive
        else:
            hi = drive
    pcm = np.rint(signal * 32767).astype('<i2')
    assert abs(signal).max() < peak + .0002, (name, "peak", abs(signal).max())
    assert abs(pcm.std() / 32768 / rms - 1) < .001
    assert pcm[0] == pcm[-1] and (loop or pcm[0] == 0)
    with wave.open(str(ROOT / f"{name}.wav"), "wb") as w:
        w.setparams((1, 2, SR, 0, "NONE", "not compressed"))
        w.writeframes(pcm.tobytes())
    print(f"{name:18s} {len(y) / SR:5.3f}s  peak {abs(pcm).max()/32768:.3f}  "
          f"RMS {pcm.std()/32768:.4f}")
