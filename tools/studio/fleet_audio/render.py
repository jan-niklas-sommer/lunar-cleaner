"""Build the three saucer loops from the original E285 Sound session. Python + numpy."""
from argparse import ArgumentParser
from pathlib import Path
import wave

import numpy as np

RATE = 48000
AUDIO = Path(__file__).resolve().parents[3] / "assets/audio"


def read(path):
    with wave.open(str(path), "rb") as wav:
        if wav.getframerate() != RATE or wav.getsampwidth() != 2:
            raise ValueError(f"{path} requires 48 kHz PCM16")
        data = np.frombuffer(wav.readframes(wav.getnframes()), "<i2")
        return data.reshape(-1, wav.getnchannels()).mean(axis=1) / 32768


def rms(x):
    return np.sqrt(np.mean(x ** 2))


def tone(x, low, high):
    # Circular filtering keeps the sample and slope continuous across the wrap.
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    gain = (1 + (low / np.maximum(f, .01)) ** 6) ** -.5
    gain /= np.sqrt(1 + (f / high) ** 8)
    y = np.fft.irfft(np.fft.rfft(x) * gain, n=len(x))
    return y / rms(y)


def loop(x, start, end, fade):
    y = x[round(start * RATE):round(end * RATE)].copy()
    n = round(fade * RATE)
    angle = np.linspace(0, np.pi / 2, n)
    y[-n:] = y[-n:] * np.cos(angle) + y[:n] * np.sin(angle)
    y = y[n:]
    # Lift the quieter sections of the field without flattening individual pulses.
    f = np.fft.rfftfreq(len(y), 1 / RATE)
    power = np.fft.irfft(np.fft.rfft(y * y) * np.exp(-2 * f * f), n=len(y))
    return y / np.sqrt(power + .03 * np.mean(power))


def play(x, t, count=1, shift=0., delay=0.):
    # Integer turns through each loop. All LFOs are cyclic in normalized time t.
    pos = ((count * t + shift) * len(x) + RATE * delay) % len(x)
    return np.interp(pos, np.arange(len(x) + 1), np.append(x, x[0]))


def field(hum, ray, air, moving):
    t = np.arange(round((6.4 if moving else 7.6) * RATE))
    t = t / len(t)
    a = t * 2 * np.pi
    pulse = np.sin((17 if moving else 13) * a + .52 * np.sin(3 * a))
    bend = .00135 * pulse + .0021 * np.sin(4 * a)
    base = tone(play(hum, t, delay=bend), 58, 620)
    # A slow, rounded version of the active ray gives away the same craft at rest.
    wobble = tone(play(ray, t, shift=.27, delay=-.55 * bend), 115, 680)
    breeze = tone(play(air, t, 3, delay=.2 * bend), 62, 1150 if moving else 360)
    bed = base * (1 + .21 * pulse)
    bed += (.56 if moving else .42) * wobble * (1 - .22 * pulse)
    bed += (.29 if moving else .13) * breeze
    return bed + .21 * np.roll(bed, 1751) + .11 * np.roll(bed, 4039)


def column(hum, ray):
    t = np.arange(round(8.4 * RATE)) / (8.4 * RATE)
    a = t * 2 * np.pi
    bend = .00055 * np.sin(22 * a + .4 * np.sin(3 * a))
    core = tone(play(ray, t, 2, delay=bend), 138, 1080)
    halo = tone(play(ray, t, 1, .34, -bend), 70, 530)
    bass = tone(play(hum, t, 1, .66, 2 * bend), 62, 200)
    beam = .85 * core + .63 * halo + .43 * bass
    return beam + .21 * np.roll(beam, 2921) + .15 * np.roll(beam, 5017)


def export(path, data):
    y = tone(data, 45, 4900)
    y = np.tanh(.235 * y)
    y *= 10 ** (-16 / 20) / rms(y)
    if np.max(abs(y)) > .95:
        raise ValueError(f"{path} insufficient headroom")
    pcm = np.rint(y * 32767).astype("<i2")
    with wave.open(str(path), "wb") as wav:
        wav.setparams((1, 2, RATE, 0, "NONE", "NONE"))
        wav.writeframes(pcm.tobytes())
    z = read(path)
    seam = abs(z[-1] - z[0]) / rms(np.diff(z))
    print(f"{path.name} {len(z)/RATE:.2f}s RMS {20*np.log10(rms(z)):.2f} dBFS "
          f"peak {20*np.log10(np.max(abs(z))):.2f} dBFS seam/delta-rms {seam:.2f}")


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("--sources", type=Path, required=True)
    cli.add_argument("--out", type=Path, default=AUDIO / "waldflotte")
    args = cli.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    hum = loop(read(args.sources / "ufo-hover.wav"), 3.14, 10.77, .77)
    ray = loop(read(args.sources / "ufo-beam.wav"), 1.08, 5.84, .54)
    for name in ("hover", "flight"):
        air = read(AUDIO / f"engines/plasma/raumschiff_{name}_outside.wav")
        export(args.out / f"ufo_{name}.wav", field(hum, ray, air, name == "flight"))
    export(args.out / "ufo_beam.wav", column(hum, ray))
