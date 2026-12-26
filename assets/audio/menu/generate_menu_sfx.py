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

# Material modes as frequency, amplitude, decay in milliseconds.
MATERIAL = {
    "frost": [(695, .45, 6), (1451, .77, 12), (2412, .38, 8), (3937, .12, 4)],
    "latch": [(242, .65, 10), (539, .85, 15), (1140, .54, 7), (2795, .26, 6)],
    "spring": [(394, .55, 9), (727, .82, 13), (1475, .35, 7), (3169, .18, 5)],
    "stop": [(185, .9, 10), (348, .88, 14), (825, .46, 6), (1737, .12, 4)],
    "glass": [(831, .44, 21), (1582, .64, 40), (1601, .31, 31),
              (2697, .36, 20), (4371, .13, 9)],
    "relay": [(317, .65, 8), (921, .76, 8), (1205, .33, 6), (2287, .32, 4)],
}
# Duration, seed, original peak and RMS, contacts. Each contact defines
# time, material, pressure, stiffness, noise centre and friction duration.
CUES = {
    "focus": (.064, 7901, .57, .09005, [
        (0, "frost", 1, 1, 2450, .002)]),
    "activate": (.112, 7902, .73, .11025, [
        (0, "latch", 1, 1, 1550, .003),
        (.015, "frost", .52, .87, 3200, .002)]),
    "back": (.090, 7903, .65, .08669, [
        (0, "spring", 1, 1, 2050, .012),
        (.029, "stop", .36, 1.13, 850, .003)]),
    "reject": (.145, 7904, .74, .07865, [
        (0, "stop", 1, 1, 870, .004),
        (.052, "stop", .68, .94, 750, .003)]),
    "purchase": (.236, 7905, .78, .09269, [
        (0, "latch", 1, 1.06, 1700, .003),
        (.023, "glass", 1.17, 1, 4200, .002)]),
    "connection_error": (.193, 7906, .72, .06139, [
        (0, "relay", 1, 1, 3100, .003),
        (.031, "relay", .64, .97, 2700, .003),
        (.090, "stop", .48, 1.09, 1050, .005)]),
}


def strike(rng, length, material, stiffness, centre, friction):
    # Evaluate each causal resonator directly on the DFT grid. Zero padding
    # gives the longest pole at least nine time constants before wraparound.
    size = 1 << (length + round(.36 * SR) - 1).bit_length()
    f = np.fft.rfftfreq(size, 1 / SR)
    delay = np.exp(-2j * np.pi * f / SR)
    spectrum = np.zeros_like(delay)
    for hz, amplitude, decay_ms in MATERIAL[material]:
        pole = np.exp((-1000 / decay_ms + 2j * np.pi * hz * stiffness) / SR)
        spectrum += amplitude * pole.imag * delay / (
            (1 - pole * delay) * (1 - pole.conjugate() * delay))
    ring = np.fft.irfft(spectrum, n=size)[:length]
    # A separate, broadband surface layer prevents a pitched UI beep.
    shape = (f / centre) ** 2 * np.exp(-(f / centre) ** 2)
    phases = rng.uniform(-np.pi, np.pi, len(f))
    noise = np.fft.irfft(shape * np.exp(1j * phases), n=size)[:length]
    t = np.arange(length) / SR
    grain = noise / np.std(noise) * np.exp(-t / friction)
    if material == "spring":
        # The returning slide rubs along the guide before the rear stop.
        grain *= 1 + 3 * np.sin(np.pi * np.minimum(1, t / .026)) ** 2
    return (ring + .49 * grain) * np.minimum(1, t / .0008)


def render(duration, seed, peak, rms, contacts):
    rng = np.random.default_rng(seed)
    y = np.zeros(round(duration * SR))
    for when, material, pressure, stiffness, centre, friction in contacts:
        start = round((when + .00055) * SR)
        y[start:] += pressure * strike(rng, len(y) - start, material, stiffness,
                                       centre, friction)
    y[-336:] *= .5 + .5 * np.cos(np.linspace(0, np.pi, 336))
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
