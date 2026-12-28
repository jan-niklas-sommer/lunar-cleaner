"""Offline Fourier processing of short CC0 recordings for the UI and rewards.

All times are in milliseconds. CREDITS.md alongside each caller lists the
original recordings and the exact cuts stored as mono 48 kHz signed 16-bit PCM.
"""
from functools import lru_cache
import hashlib
import json
from pathlib import Path
import wave

import numpy as np

RATE = 48000


@lru_cache(maxsize=None)
def recordings(directory):
    files = {}
    manifest = json.loads((directory / "sources.json").read_text(encoding="utf-8"))
    for name, info in manifest.items():
        path = directory / (name + ".pcm")
        data = path.read_bytes()
        if len(data) != 2 * info["frames"] or hashlib.sha256(data).hexdigest() != info["sha256"]:
            raise ValueError(f"{path} does not match sources.json")
        files[name] = np.frombuffer(data, "<i2")
    return files


def frames(ms):
    return round(ms * RATE / 1000)


def taper(x, attack, release):
    for side, length in ((x, attack), (x[::-1], release)):
        n = min(len(x), frames(length))
        side[:n] *= np.sin(np.linspace(0, np.pi / 2, n)) ** 2


def filter_contact(x, speed, low, high, body):
    """Shape at playback frequencies, retaining the contact's measured phase.

    Pad both ends to keep the filter response off the opposite edge. Fourier
    upsampling leaves only fractional delays for linear interpolation.
    """
    pad = frames(30)
    n = 1 << (len(x) + 2 * pad - 1).bit_length()
    f = np.fft.rfftfreq(n, 1 / RATE) * speed
    spectrum = np.fft.rfft(np.pad(x, (pad, pad)), n)
    spectrum /= np.sqrt(1 + (low / np.maximum(f, 1))**6)
    spectrum /= np.sqrt(1 + (f / high)**8)
    if body:
        spectrum *= 1 + 1.8 * np.exp(-.5 * (np.log2(np.maximum(f, 1) / body) / .64)**2)
    spectrum[f >= RATE * .47] = 0
    spectrum[0] = spectrum[-1] = 0
    up = np.fft.irfft(spectrum, 4 * n) * 4
    idx = (pad + np.arange(0, len(x), speed)) * 4
    return np.interp(idx, np.arange(len(up)), up)


class Cue:
    def __init__(self, directory, duration):
        self.directory = Path(directory)
        self.x = np.zeros(frames(duration))

    def hit(self, part, at, gain, speed=1, *, start=0, end=None,
            low=130, high=9000, body=None, decay=None):
        """One independently trimmed, sized and damped mechanical contact."""
        pcm = recordings(self.directory / "foley")[part]
        x = pcm[frames(start):None if end is None else frames(end)].astype(float)
        taper(x, .65, min(6, .25 * len(x) / frames(1)))
        y = filter_contact(x, speed, low, high, body)
        if decay:
            y *= np.exp(-np.arange(len(y)) / frames(decay))
        i = frames(at)
        length = min(len(y), len(self.x) - i)
        self.x[i:i + length] += gain * y[:length] / np.max(np.abs(y))

    def reflections(self, seed, delay, decay, gain):
        """Diffuse return of the actual mix, with progressively damped highs."""
        rng = np.random.default_rng(seed)
        size = len(self.x)
        n = 1 << (2 * size - 1).bit_length()
        dry = np.fft.rfft(self.x, n)
        f = np.fft.rfftfreq(n, 1 / RATE)
        wet = np.zeros_like(self.x)
        t = np.arange(size) - frames(delay)
        for lp, damping, amount in ((6400, .38, .36), (2600, 1., 1.)):
            ir = rng.standard_normal(size) * np.exp(-np.maximum(t, 0) / frames(decay * damping))
            ir[t < 0] = 0
            transfer = np.fft.rfft(ir, n) / np.sqrt(1 + (f / lp)**6)
            wet += amount * np.fft.irfft(dry * transfer, n)[:size]
        self.x += wet * (gain * np.linalg.norm(self.x) / np.linalg.norm(wet))

    def save(self, name, peak, rms):
        """Match existing event level, using only the soft limiting needed."""
        x = self.x
        x -= np.mean(x)
        taper(x, .5, min(45, .1 * len(x) / frames(1)))
        x /= np.max(np.abs(x))
        y = x * (rms / np.sqrt(np.mean(x**2)))
        if np.max(np.abs(y)) > peak:
            lo, hi = 0., 12.
            for _ in range(32):
                drive = (lo + hi) / 2
                y = np.tanh(x * drive)
                y *= rms / np.sqrt(np.mean(y**2))
                if np.max(np.abs(y)) > peak:
                    lo = drive
                else:
                    hi = drive
        pcm = np.rint(y * 32767).astype("<i2")
        assert pcm[0] == pcm[-1] == 0, name
        assert np.max(np.abs(pcm)) <= round(peak * 32767), name
        assert abs(np.sqrt(np.mean((pcm / 32767)**2)) - rms) < .0001, name
        with wave.open(str(self.directory / (name + ".wav")), "wb") as w:
            w.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
            w.writeframes(pcm.tobytes())
        print(f"{name}: {len(x)*1000/RATE:.0f} ms, peak {np.max(np.abs(y)):.3f}, "
              f"RMS {20*np.log10(rms):.1f} dBFS")
