#!/usr/bin/env python3
"""Render the 44 E110 cues offline from the bundled CC0 Foley cuts and NumPy."""
import argparse
import hashlib
import json
from pathlib import Path
import wave
import zlib

import numpy as np


ROOT = Path(__file__).resolve().parent
RATE = 48_000
MS = RATE // 1000


def sha(data):
    return hashlib.sha256(data).hexdigest()


def source_bytes(path):
    return path.read_bytes().replace(b"\r\n", b"\n")


def read_foley():
    index = source_bytes(ROOT / "foley/index.json")
    info = json.loads(index)
    archive = (ROOT / "foley/field.pcm.zlib").read_bytes()
    pcm = zlib.decompress(archive)
    if sha(pcm) != info["pcm_sha256"]:
        raise ValueError("CC0 field recordings failed their SHA-256 check")
    cuts = {}
    frames = 0
    for row in info["sources"]:
        for name, region in row["segments"].items():
            size = region["duration_ms"] * MS
            start = region["archive_frame"]
            cuts[name] = np.frombuffer(pcm, "<i2", count=size, offset=start * 2) / 32768
            frames += size
    if frames * 2 != len(pcm):
        raise ValueError("Clip index and decoded PCM length differ")
    return cuts, {"index_sha256": sha(index), "archive_sha256": sha(archive)}


CUTS, INPUTS = read_foley()


def rms(x):
    return np.sqrt(np.mean(x * x))


def unit(x):
    return x / rms(x)


def fade(x, attack, release):
    """Raised cosine fades. Times are in milliseconds."""
    y = x.copy()
    for edge, ms in ((y, attack), (y[::-1], release)):
        n = min(len(x), round(ms * MS))
        edge[:n] *= np.sin(np.linspace(0, np.pi / 2, n)) ** 2
    return y


def vary(take, speed, trim=0):
    """Fourier resampling keeps the original transient timing within each take."""
    y = fade(CUTS[take][trim * MS:], 1, 13)
    if speed == 1:
        return y
    n = round(len(y) / speed)
    # Truncate the high bins at higher playback rates to suppress aliasing.
    return np.fft.irfft(np.fft.rfft(y), n=n) * (n / len(y))


def colour(x, low, body, high, *, loop=False, dispersion=0):
    """Roll off rumble and hiss, emphasise a broad material band.

    A loop is its own FFT period. Pad impacts so the filtered tail cannot
    wrap to the leading edge. Only alien ice disperses the recorded cracks.
    """
    pad = 0 if loop else 4096
    y = np.pad(x, pad)
    f = np.fft.rfftfreq(len(y), 1 / RATE)
    hz = np.maximum(1, f)
    eq = 1 / np.sqrt((1 + (low / hz)**8) * (1 + (hz / high)**8))
    eq *= 1 + .68 * np.exp(-.5 * (np.log2(hz / body) / .77)**2)
    eq[0] = 0
    spectrum = np.fft.rfft(y) * eq
    if dispersion:
        # Nonlinear phase delays low frequencies more than fine shards.
        spectrum *= np.exp(-1j * dispersion * np.arctan(f / 1150))
    return np.fft.irfft(spectrum, n=len(y))[pad:pad + len(x)]


def bed(take, n, speed, offset, band, overlap=186):
    """Equal-power splice, including the sample just before the loop starts."""
    y = vary(take, speed)
    length = overlap * MS
    k = round((len(y) - n - length) * offset)
    if k < 0:
        raise ValueError(f"{take} is too short for the requested loop")
    x = y[k:k + n].copy()
    a = np.linspace(0, np.pi / 2, length)
    x[:length] = np.sin(a) * x[:length] + np.cos(a) * y[k + n:k + n + length]
    y = unit(colour(x, *band, loop=True))
    # The lake and bubble recordings have a few conspicuously loud pops.
    # Measure energy over a circular 5 ms window so the gain reduction
    # starts before each pop and is also smooth across the playback seam.
    if take in ("fizz", "bubbles"):
        f = np.fft.rfftfreq(len(y), 1 / RATE)
        smooth = np.exp(-.5 * (2 * np.pi * .005 * f)**2)
        energy = np.fft.irfft(np.fft.rfft(y * y) * smooth, n=len(y))
        y /= (1 + (energy / 1.7)**4)**.125
    return y


# Break duration (ms), contact tape rate, blend of melt/steam/ice fizz/water,
# then frequency limits and broad emphasis (Hz) for the melt and the break.
MATERIALS = {
    "schnee":       (210, .86, (.75, .12, .54, .035), (75, 380, 2780), (65, 470, 2470)),
    "eis":          (270, 1.0, (.42, .42, .83, .14), (130, 1700, 7700), (90, 1500, 8600)),
    "gletschereis": (450, .68, (.53, .24, .81, .10), (75, 365, 5650), (58, 280, 7200)),
    "blaueis":      (320, 1.1, (.15, .66, .39, .19), (165, 1820, 7280), (155, 2150, 8850)),
    "schwarzeis":   (410, .59, (.53, .19, .85, .08), (80, 320, 2750), (53, 238, 5560)),
    "kristalleis":  (470, 1.18, (.59, .39, .87, .08), (215, 3530, 8600), (157, 3790, 9390)),
    "uralt_eis":    (400, .76, (.53, .26, .57, .28), (90, 805, 4200), (63, 940, 4700)),
    "alien_eis":    (410, .94, (.52, .43, .49, .39), (100, 2610, 8150), (78, 2600, 8400)),
}


# Power average of each original break triplet (7adb44e1), in dBFS.
# Retain the game's material balance while levelling the random variants.
BREAK_LEVELS = {
    "schnee": -21.00, "eis": -22.81, "gletschereis": -22.13, "blaueis": -23.15,
    "schwarzeis": -21.25, "kristalleis": -22.77, "uralt_eis": -21.07, "alien_eis": -25.38,
}


def contact(key, index):
    _, speed, levels, band, _ = MATERIALS[key]
    # Remove subsonic wind from the lake recording before balancing the four
    # takes. Each surface has distinct speeds and edits, even when layered.
    layers = (
        ("melt", speed, (90, 1420, 8500)),
        ("steam", speed * .91, (250, 4000, 10200)),
        ("fizz", speed * 1.07, (275, 3350, 10400)),
        ("bubbles", speed * .83, (185, 880, 4900)),
    )
    x = np.zeros(65536)
    for i, (take, rate, eq) in enumerate(layers):
        offset = ((index * 5 + i * 3) % 11 + 1) / 12
        x += levels[i] * bed(take, len(x), rate, offset, eq)
    return colour(x, *band, loop=True, dispersion=91 if key == "alien_eis" else 0)


# Every row is an independent edit. Layers specify the take, playback rate,
# relative RMS, optional delay and optional leading trim in milliseconds.
BREAKS = {
    "schnee": (
        (("powder_a", 1.06, 1, 0, 15), ("crust_b", .78, .28, 17, 44)),
        (("powder_b", 1.14, 1), ("boot_d", .72, .29, 22)),
        (("powder_c", .94, 1), ("slush_b", .72, .32, 32)),
    ),
    "eis": (
        (("crust_c", .97, .86, 0, 15), ("snap_a", .85, .45, 28), ("slush_c", 1.07, .28, 62)),
        (("crust_b", 1.14, 1, 0, 53), ("snap_d", .98, .62, 0, 68), ("slush_a", .81, .34, 64)),
        (("crust_a", 1.07, .81, 0, 11), ("snap_b", 1.06, .48, 0, 38), ("slush_b", .94, .46, 37)),
    ),
    "gletschereis": (
        (("creak_a", .79, .97), ("shatter", .84, .73, 24, 81),
         ("snap_d", .81, .29, 0, 71), ("lake_a", .71, .24, 52)),
        (("creak_b", .74, .94, 0, 12), ("slush_a", .79, .64, 21),
         ("snap_a", .89, .54, 2, 8), ("lake_b", .66, .22, 38)),
        (("creak_c", .85, 1, 0, 19), ("crust_c", .77, .44, 18),
         ("shatter", .97, 1.11, 51), ("lake_a", .61, .28, 24, 61)),
    ),
    "blaueis": (
        (("crust_e", .90, .85, 0, 97), ("snap_a", 1.05, .45),
         ("splinter_a", .79, .27, 38), ("shatter", .76, .36, 44, 75)),
        (("slush_b", 1.02, .87), ("snap_d", .89, .52, 0, 68),
         ("splinter_d", .83, .30, 104), ("crust_a", .78, .35, 18)),
        (("crust_a", .98, .63, 0, 10), ("snap_c", 1.14, .31),
         ("splinter_e", .75, .34, 16), ("slush_a", 1.16, .64, 41)),
    ),
    "schwarzeis": (
        (("creak_b", .64, .79, 0, 12), ("shatter", .55, .49, 19, 84),
         ("lake_b", .52, .26, 14), ("snap_b", .71, .35, 0, 46)),
        (("creak_c", .68, .85, 0, 22), ("crust_e", .63, .55, 0, 97),
         ("lake_a", .49, .34, 42), ("snap_d", .65, .61, 0, 69)),
        (("creak_a", .58, .80, 0, 6), ("snap_a", .57, .48, 0, 12),
         ("lake_b", .42, .25, 17, 46), ("crust_b", .72, .47, 70, 52)),
    ),
    "kristalleis": (
        (("snap_a", 1.08, .58), ("shatter", 1.17, .85, 0, 85),
         ("splinter_c", 1.09, .43, 17), ("splinter_f", 1.24, .24, 161), ("crust_b", .85, .56, 22, 38)),
        (("snap_d", 1.03, .76, 0, 71), ("crust_e", 1.18, .64, 13, 64),
         ("splinter_e", 1.17, .43), ("splinter_b", 1.37, .31, 106), ("slush_b", .84, .52, 18)),
        (("snap_c", .94, .47, 0, 15), ("slush_a", 1.18, .59),
         ("splinter_d", 1.11, .33, 13), ("splinter_a", 1.25, .48, 55), ("crust_a", .91, .54, 7)),
    ),
    "uralt_eis": (
        (("creak_c", .97, .92, 0, 21), ("crust_a", .81, .65),
         ("slush_b", .65, .49, 56), ("powder_c", .69, .32, 91)),
        (("creak_a", 1.04, .87), ("boot_e", .63, .61),
         ("crust_b", .83, .63, 0, 52), ("slush_c", .84, .44, 77)),
        (("creak_b", 1.08, .75, 0, 9), ("crust_c", .59, .68, 13),
         ("snap_b", .72, .29, 55), ("powder_b", .64, .48, 92)),
    ),
    "alien_eis": (
        (("snap_d", .69, .46, 0, 71), ("slush_a", .78, .65),
         ("lake_a", 1.61, .45, 9), ("splinter_b", .69, .37, 46)),
        (("snap_b", .82, .33, 0, 47), ("crust_c", 1.09, .74, 0, 14),
         ("lake_b", 1.38, .52, 34), ("splinter_f", .81, .35, 123)),
        (("snap_a", .71, .47, 0, 11), ("slush_b", .73, .75, 23),
         ("lake_a", 1.85, .52, 33, 51), ("splinter_c", .61, .39, 77)),
    ),
}

STEPS = {
    "schnee": (("boot_d", .87, .87), ("boot_a", 1.15, .55, 17, 15), ("crust_d", .83, .39)),
    "eis": (("boot_b", 1.04, .76, 0, 15), ("crust_b", 1.23, .72, 0, 53), ("snap_c", .83, .14, 19)),
    "gletschereis": (("boot_e", .91, .78), ("crust_d", .87, .42), ("creak_a", .98, .55, 8)),
    "blaueis": (("boot_c", .96, .72), ("crust_e", .82, .53, 0, 95), ("splinter_a", .76, .14, 33)),
    "schwarzeis": (("boot_d", 1.12, .72), ("creak_b", .91, .49), ("crust_d", .74, .65, 0, 68)),
    "kristalleis": (("boot_a", 1.12, .86, 0, 16), ("slush_c", 1.32, .43), ("splinter_d", 1.09, .22, 34)),
    "uralt_eis": (("boot_b", .84, .85, 0, 16), ("crust_a", .92, .63), ("creak_c", .92, .48, 15)),
    "alien_eis": (("boot_c", 1.13, .80), ("slush_b", .77, .53), ("lake_b", 1.52, .33, 9, 64)),
}


def impact(key, layers, step=False):
    duration, _, _, _, band = MATERIALS[key]
    n = round((190 + duration * .18 if step else duration) * MS)
    mix = np.zeros(n)
    for take, speed, weight, *edit in layers:
        delay, trim = (edit + [0, 0])[:2]
        start = delay * MS
        x = vary(take, speed, trim)[:n - start]
        # Smooth the end of the actual recording even when its tail fits.
        y = fade(x, 1.3, min(56, len(x) / (3 * MS)))
        mix[start:start + len(y)] += weight * unit(y)
    if step:
        # Keep the sole under the brighter crust texture and leave room for
        # the game's primary footfall, which already carries the weight.
        band = (80, min(1200, band[1]), min(6450, 1.4 * band[2]))
    phase = (48 if step else 132) if key == "alien_eis" else 0
    x = colour(mix, *band, dispersion=phase)
    # The next action can arrive before the full tail ends. Soften distant
    # debris progressively instead of cutting off the last loud fragment.
    decay = np.maximum(0, np.linspace(0, 1, n) - (.53 if step else .29))
    return fade(x * np.exp(-2.2 * decay), 1.6, 32)


def wind():
    canopy = bed("trees", 131072, .94, .36, (70, 430, 7700), 435)
    leaves = bed("leaves", 131072, .99, .62, (185, 2250, 8650), 514)
    return canopy + .38 * leaves


def call(index):
    take, n, speed = [("bird", 21927, .96), ("robin", 25905, 1), ("call", 26413, 1)][index]
    y = vary(take, speed)
    x = colour(np.pad(y, (0, n - len(y))), 680, 3200, 8100)
    # Light, irregular reflections at the forest edge.
    room = np.zeros_like(x)
    for ms, gain in ((29, .094), (51, .062), (68, .047), (97, .035), (119, .022)):
        room[ms * MS:] += gain * x[:-ms * MS]
    return fade(x + colour(room, 540, 2200, 5200), 9, 48)


def write_clip(path, x, target, loop=False):
    # Preserve the existing mix levels. A continuous soft knee catches only
    # the sharpest ice spikes, leaving the rest of the recordings linear.
    y = unit(x) * 10**(target / 20)
    for _ in range(3):
        q = np.where(np.abs(y) <= .40, y,
                     np.sign(y) * (.40 + .39 * np.tanh((np.abs(y) - .40) / .39)))
        y *= 10**(target / 20) / rms(q)
    if loop:
        # Rotate the period to a low-slope crossing. Never alter the join.
        delta = np.diff(q, prepend=q[-1])
        q = np.roll(q, -np.argmin(np.abs(delta) + .25 * np.abs(q)))
    pcm = np.rint(q * 32767).astype("<i2")
    with wave.open(str(path), "wb") as w:
        w.setparams((1, 2, RATE, len(pcm), "NONE", "not compressed"))
        w.writeframes(pcm.tobytes())
    q = pcm / 32768
    row = dict(file=path.name, seconds=len(q) / RATE,
               rms_db=round(float(20 * np.log10(rms(q))), 2),
               peak_db=round(float(20 * np.log10(max(abs(q)))), 2),
               sha256=sha(path.read_bytes()), loop=loop)
    if loop:
        row["seam_delta_over_typical_delta"] = round(float(abs(q[0] - q[-1]) / rms(np.diff(q))), 3)
    return row


def make(out):
    out.mkdir(parents=True, exist_ok=True)
    rows = []
    for i, key in enumerate(MATERIALS):
        rows.append(write_clip(out / f"contact_{key}.wav", contact(key, i), -24, True))
        for j, layers in enumerate(BREAKS[key]):
            path = out / f"break_{key}_{j}.wav"
            rows.append(write_clip(path, impact(key, layers), BREAK_LEVELS[key]))
        rows.append(write_clip(out / f"step_{key}.wav", impact(key, STEPS[key], True), -24))
    rows.append(write_clip(out / "forest_wind.wav", wind(), -27, True))
    for j in range(3):
        rows.append(write_clip(out / f"forest_call_{j}.wav", call(j), -28))
    meta = {
        "license": "CC0-1.0", "creator": "Eisplanet Foley edit, field recordings in foley/index.json",
        "source": "assets/audio/ice_layers/generate_ice_layers.py",
        "generator_sha256": sha(source_bytes(Path(__file__))),
        "generator_hash_encoding": "UTF-8 LF", "foley": INPUTS,
        "sample_rate_hz": RATE, "channels": 1, "bits": 16, "assets": rows,
    }
    (out / "manifest.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} WAVs, {len(CUTS)} source excerpts, peak {max(r['peak_db'] for r in rows)} dBFS")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=ROOT)
    make(p.parse_args().out)
