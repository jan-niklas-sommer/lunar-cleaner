"""Original console SFX, offline Fourier synthesis. Python 3 + NumPy.
Each strike excites a bank of damped, inharmonic material modes and a
seeded friction spectrum. No samples. All times in seconds, modes in Hz.
"""
import json
import math
from pathlib import Path
import struct
import wave

import numpy as np

SR = 48000
HERE = Path(__file__).resolve().parent

# A small polar station console. The glass cover slides on a notched rail,
# with a spring underneath and a padded stop. The same parts recur in each cue.
# name: seconds, seed, peak, RMS, (contact time, part, force, tuning)
CUES = {
    "focus": (.064, 7901, .57, .078, [
        (0, "rail", .36, 1.2), (.008, "glass", .49, 1.04), (.017, "pin", .28, 1.1)]),
    "activate": (.112, 7902, .73, .103, [
        (0, "pin", .73, 1), (.009, "rail", .42, .94), (.024, "pad", 1, 1),
        (.029, "glass", .67, .92), (.043, "pin", .28, .84)]),
    "back": (.090, 7903, .65, .086, [
        (0, "glass", .42, .94), (.004, "rail", .85, .85),
        (.028, "pin", .55, .81), (.042, "pad", .83, .91)]),
    "reject": (.145, 7904, .74, .079, [
        (0, "pad", .93, .78), (.006, "rail", .59, .54),
        (.048, "pad", .75, .68), (.057, "pin", .38, .52), (.068, "rail", .51, .62)]),
    "purchase": (.236, 7905, .78, .09, [
        (0, "rail", .61, .81), (.013, "pin", .68, 1.02), (.031, "pad", .85, 1.2),
        (.049, "crystal", 1.05, 1), (.067, "glass", .44, 1.22), (.101, "glass", .32, 1.6)]),
    "connection_error": (.193, 7906, .72, .062, [
        (0, "pin", .71, .98), (.012, "arc", .84, 1.12),
        (.056, "pin", .39, .87), (.065, "arc", .72, .67),
        (.101, "pad", .96, .7), (.125, "rail", .32, .48)]),
}

# Main resonance, contact texture, ringing time, friction time, texture mix.
PARTS = {
    "pad": (179, 630, .014, .009, .52),
    "pin": (564, 2590, .006, .004, .75),
    "glass": (1237, 3840, .013, .005, .55),
    "rail": (448, 1780, .005, .018, .93),
    "arc": (876, 3410, .009, .014, .89),
    "crystal": (1062, 3100, .072, .023, .17),
}


def contact(rng, n, part, pitch):
    base, centre, decay, friction, texture = PARTS[part]
    t = np.arange(n) / SR
    f = np.fft.rfftfreq(n, 1 / SR)
    # A finite cluster of irregular contacts drives the housing. Calculate
    # the distributed surface texture with random phase on the Fourier grid.
    z = f / (centre * pitch)
    spectrum = z**1.5 * np.exp(-z**1.45) * np.exp(2j*np.pi*rng.random(len(f)))
    noise = np.fft.irfft(spectrum, n=n)
    grain = noise / noise.std() * np.exp(-t/friction)
    if part in ("arc", "rail"):
        teeth = np.zeros(n)
        for dt in np.cumsum(rng.uniform(.0015, .0047, 10)):
            teeth += np.exp(-((t-dt)/.00072)**2)
        grain *= (.16 + teeth) * (1 if part == "arc" else .45 + 45*t)
    modes = np.zeros(n)
    for ratio, gain in [(1, 1), (1.037, .39), (1.79, .55), (2.83, .32), (4.11, .13)]:
        hz = base * pitch * ratio
        modes += gain*np.exp(-t*np.sqrt(ratio)/decay)*np.sin(2*np.pi*hz*t + rng.uniform(-.6,.6))
    return (texture*grain + (1-texture)*modes) * (1-np.exp(-t/.00042))


def render(duration, seed, peak, rms, contacts):
    rng = np.random.default_rng(seed)
    y = np.zeros(round(duration * SR))
    for when, part, force, pitch in contacts:
        i = round(when * SR)
        y[i:] += force * contact(rng, len(y)-i, part, pitch)
    # Reflections inside the shallow enclosure.
    dry = y.copy()
    for delay, gain in [(109, -.18), (182, .12), (439, .078)]:
        y[delay:] += dry[:-delay]*gain
    y[-336:] *= .5 + .5 * np.cos(np.linspace(0, np.pi, 336))
    y = np.tanh(.235*y/np.std(y))
    y *= min(peak / np.max(np.abs(y)), rms / np.sqrt(np.mean(y ** 2)))
    return np.rint(y * 32767).astype("<i2").tolist()


def metrics(samples):
    norm = [x/32768 for x in samples]
    sq = sum(x*x for x in norm)
    cumulative = 0.
    energy95 = 0
    for i,x in enumerate(norm):
        cumulative += x*x
        if cumulative >= .95*sq:
            energy95 = (i+1)/SR
            break
    return dict(duration_ms=round(len(norm)*1000/SR,1),
                peak=round(max(map(abs,norm)),5),
                rms=round(math.sqrt(sq/len(norm)),5),
                energy95_ms=round(energy95*1000,1),
                first_sample=samples[0], last_sample=samples[-1])


def old_metrics(path):
    if not path.exists():
        return None
    with wave.open(str(path),"rb") as w:
        assert (w.getframerate(), w.getnchannels(), w.getsampwidth()) == (SR,1,2)
        return metrics(struct.unpack("<%dh" % w.getnframes(),w.readframes(w.getnframes())))


def main():
    report = {}
    for name, args in CUES.items():
        path = HERE/(name+".wav")
        old = old_metrics(path)
        pcm = render(*args)
        info = metrics(pcm)
        assert info["first_sample"] == info["last_sample"] == 0, name
        assert info["peak"] <= args[2] + .00001, name
        assert abs(20 * math.log10(info["rms"] / args[3])) < 1.6, name
        with wave.open(str(path),"wb") as w:
            w.setparams((1,2,SR,0,"NONE","not compressed"))
            w.writeframes(struct.pack("<%dh" % len(pcm),*pcm))
        report[name] = {"previous":old,"new":info}
    print(json.dumps(report,indent=2))

if __name__ == "__main__":
    main()
