"""Original, non-musical mechanical console latch / glass impact SFX.

No samples or third-party content. Python 3 standard library.
Every impact couples a short, band-limited contact to inharmonic, damped
resonances of a small metal switch and a glass cover. Reject is deliberately
duller, purchase gains a longer material ring, not an ordered musical phrase.
"""
from pathlib import Path
import math
import random
import struct
import wave
import json

SR = 48000
HERE = Path(__file__).resolve().parent
TAU = math.tau
# Modes in Hz, initial relative amplitude and decay time in seconds.
SHELL = [(536, .19, .013), (1081, .14, .008), (1837, .11, .006),
         (2933, .075, .0045)]
GLASS = [(1579, .18, .017), (2513, .19, .020), (3817, .095, .011),
         (5963, .04, .006)]
# cue, duration, seed, [time, pressure, stiffness, glass share, tail factor].
# A rebound is quieter than its primary latch. Nominal starts are 0.55 ms
# after cue dispatch to avoid a waveform discontinuity.
CUES = {
    "focus": (.064, 7901, [(0, .54, 1.13, .52, .78), (.008, .16, .94, .30, .65)]),
    "activate": (.112, 7902, [(0, .82, .97, .44, 1.05), (.012, .29, 1.07, .80, .93)]),
    "back": (.090, 7903, [(0, .68, .84, .40, .80), (.018, .21, .71, .31, .75)]),
    "reject": (.145, 7904, [(0, .77, .77, .13, 1), (.041, .32, .68, .08, .74)]),
    "purchase": (.236, 7905, [(0, .88, .97, .66, 1.65), (.010, .28, 1.01, .85, 1.5)]),
    "connection_error": (.193, 7906, [(0, .69, .65, .21, .85),
          (.036, .37, .71, .14, .82), (.080, .18, .69, .09, .7)]),
}
PEAKS = {"focus": .57, "activate": .73, "back": .65, "reject": .74,
         "purchase": .78, "connection_error": .72}

def render(name, duration, seed, contacts):
    rng = random.Random(seed)
    y = [0.] * round(duration * SR)
    for when, pressure, stiffness, glass, tail in contacts:
        start = round((when + .00055) * SR)
        lp_slow = lp_fast = 0.
        modes = SHELL + GLASS
        for i in range(start, len(y)):
            t = (i-start)/SR
            attack = min(1., t/.0012)
            # Contact transmits primarily mid-band noise, not brittle white hiss.
            n = rng.uniform(-1., 1.)
            lp_slow += .085 * (n-lp_slow)
            lp_fast += .515 * (n-lp_fast)
            contact = (lp_fast - lp_slow) * .34 * math.exp(-t/.0018)
            contact += .17 * math.sin(TAU*217*stiffness*t) * math.exp(-t/.004)
            ring = 0.
            for k, (f, amp, decay) in enumerate(modes):
                mix = (1.-.72*glass) if k < len(SHELL) else glass
                ring += mix * amp * math.sin(TAU*f*stiffness*t) * math.exp(-t/(tail*decay))
            # Broad low contact thud, responsive but not a bass-heavy "boom".
            detent = .11 * math.sin(TAU*335*stiffness*t)*math.exp(-t/.008)
            y[i] += pressure*attack*(contact + ring + detent)
    # A gentle final window prevents clicks at the buffer seam.
    nfade = round(.007 * SR)
    for i in range(nfade):
        y[-1-i] *= .5 - .5*math.cos(math.pi*i/(nfade-1))
    peak = max(map(abs,y))
    return [int(round(v/peak*PEAKS[name]*32767)) for v in y]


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
    for name, (duration, seed, contacts) in CUES.items():
        path = HERE/(name+".wav")
        old = old_metrics(path)
        pcm = render(name,duration,seed,contacts)
        with wave.open(str(path),"wb") as w:
            w.setparams((1,2,SR,0,"NONE","not compressed"))
            w.writeframes(struct.pack("<%dh" % len(pcm),*pcm))
        report[name] = {"previous":old,"new":metrics(pcm)}
    print(json.dumps(report,indent=2))

if __name__ == "__main__":
    main()
