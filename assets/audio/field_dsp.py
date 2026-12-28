"""Offline DSP shared by the R4 tools, Firing Order and acoustic beds.

Time is in seconds unless noted. All arrays are mono float64 at 48 kHz.
Never resample a loop by abruptly wrapping a microphone recording.
"""
from functools import lru_cache
import hashlib
import json
import wave

import numpy as np

RATE = 48000
TAU = np.pi * 2


def rms(x):
    return float(np.sqrt(np.mean(x*x)))


def unit(x):
    x = x - x.mean()
    level = rms(x)
    if not level > 1e-10:
        raise ValueError("Empty signal")
    return x / level


class Library:
    """Raw cut-outs avoid a network/codec dependency and keep game WAV discovery intact."""

    def __init__(self, path):
        self.path = path
        self.entries = json.loads((path / "sources.json").read_text(encoding="utf-8"))

    @lru_cache(maxsize=64)
    def __getitem__(self, name):
        data = (self.path / (name + ".pcm")).read_bytes()
        meta = self.entries[name]
        if (len(data) != 2 * meta["frames"] or
                hashlib.sha256(data).hexdigest() != meta["sha256"] or
                meta["license"] != "https://creativecommons.org/publicdomain/zero/1.0/"):
            raise ValueError(f"{self.path}/{name}: invalid CC0 cut-out")
        return np.frombuffer(data, "<i2") / 32768.


def eq(x, lo=24, hi=17000, peaks=()):
    """Zero-phase FFT band limiting with broad bell filters in octaves, Hz and dB."""
    f = np.fft.rfftfreq(len(x), 1/RATE)
    g = 1 / np.sqrt((1+(lo / np.maximum(f, .01))**6) * (1+(f/hi)**8))
    g[0] = 0
    if peaks:
        logf = np.log2(np.maximum(1, f))
        for hz, octaves, db in peaks:
            g *= 10**(db*.05 * np.exp(-.5*((logf-np.log2(hz))/octaves)**2))
    return np.fft.irfft(np.fft.rfft(x)*g, n=len(x))


def rate(x, length, speed, offset=0):
    """Time domain resampling with anti-alias low pass for pitched up material."""
    if speed > 1.:
        x = eq(x, 12, 18500/speed)
    at = offset*RATE + np.arange(length)*speed
    return np.interp(at, np.arange(len(x)), x, left=0, right=0)


def wrap(x, n, speed=1., offset=0., blend=.090):
    """Crossfade two continuous portions of a take. The seam lies inside the take."""
    m = round(blend*RATE)
    if m < 2 or offset < 0 or (n+m-1)*speed + offset*RATE > len(x)-1:
        raise ValueError(f"short take: {len(x)/RATE:.3f}s for {n/RATE:.3f}s x{speed} + {offset}")
    take = rate(x, n+m, speed, offset)
    a = np.linspace(0, np.pi/2, m)
    y = take[:n].copy()
    y[:m] = take[n:] * np.cos(a) + y[:m] * np.sin(a)
    return y


def texture(x, amount, width=170, size=2048):
    """STFT spectral detail control, preserving complex phases and transient timing.

    Smooth the log envelope of each window, then reduce stationary ringing
    or harden individual grain attacks. Fourfold overlap, no padding discontinuity.
    """
    half = size//2
    hop = size//4
    src = np.pad(x, (half, size), mode="wrap")
    out = np.zeros_like(src)
    w = np.sin(np.pi * np.arange(size)/size)
    smooth = np.exp(-.5*(TAU*width*size/RATE*np.fft.rfftfreq(2*half))**2)
    for i in range(0, len(src)-size+1, hop):
        z = np.fft.rfft(src[i:i+size]*w)
        log = np.log(np.maximum(abs(z), 1e-9))
        curve = np.fft.irfft(np.fft.rfft(np.r_[log,log[-2:0:-1]]) * smooth)[:half+1]
        z *= np.exp(np.clip(amount*(log-curve), -1., 1.))
        out[i:i+size] += np.fft.irfft(z)*w
    return out[half:half+len(x)]*.5


def fade(x, attack, release):
    y = x.copy()
    for part, t in ((y, attack), (y[::-1], release)):
        n = min(len(x), round(t*RATE))
        if n:
            part[:n] *= np.sin(np.linspace(0,np.pi/2,n))**2
    return y


def finish(x, level, peak=.86, loop=False):
    """Meet a fixed RMS budget with a smooth knee. Do not normalize silence."""
    x = x - np.mean(x)
    if not loop:
        x = fade(x, .0006, .006)
    y = x * (level/rms(x))
    if np.max(np.abs(y)) > peak:
        # Solve once against the original waveform to avoid repeated saturation.
        def bend(gain):
            over = np.maximum(0., np.abs(y)*gain - peak*.58)
            return np.sign(y)*(np.minimum(abs(y)*gain, peak*.58)
                               + peak*.42*np.tanh(over/(peak*.42)))
        low, high = 1., 2.
        while rms(bend(high)) < level and high < 32:
            high *= 2.
        for _ in range(14):
            mid = (low+high)*.5
            if rms(bend(mid)) < level:
                low = mid
            else:
                high = mid
        y = bend(high)
    if abs(rms(y)/level-1) > .005 or not np.isfinite(y).all() or abs(y).max() > peak*1.01:
        raise ValueError(f"headroom: {rms(y)} RMS, {abs(y).max()} peak")
    return y


def save(path, x):
    if not np.max(abs(x)) < 1:
        raise ValueError(path)
    with wave.open(str(path), "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", "NONE"))
        w.writeframes(np.rint(x*32767).astype("<i2").tobytes())
