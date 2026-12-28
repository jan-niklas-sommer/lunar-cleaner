"""Check an isolated 'listen' proof against the 10 original SFX (NumPy).
The optional listening strip contains only cuts of the actual WASAPI signal.
"""
import argparse
import datetime as dt
import re
import wave
from pathlib import Path

import numpy as np


def read(path):
    with wave.open(str(path)) as clip:
        assert clip.getsampwidth() == 2 and clip.getcomptype() == "NONE"
        audio = np.frombuffer(clip.readframes(clip.getnframes()), dtype="<i2")
        return clip.getframerate(), audio.reshape(-1, clip.getnchannels()).mean(axis=1)


def match(mix, hz, start, reference):
    # Compare the first 150 ms, before the next possible strike. Search
    # either side of the game event, allowing for OS buffer scheduling.
    rate, src = read(reference)
    count = int(hz * .15)
    target = np.interp(np.arange(count)*rate/hz, np.arange(len(src)), src)
    target -= target.mean()
    left = round((start-.15)*hz)
    segment = mix[left:round((start+.32)*hz)+count]
    n = len(segment)+count-1
    size = 1 << (n-1).bit_length()
    fft = np.fft.rfft
    corr = np.fft.irfft(fft(segment, size)*fft(target[::-1], size), size)[count-1:len(segment)]
    power = np.cumsum(np.r_[0., segment**2])
    score = corr / np.sqrt(np.maximum(1., power[count:]-power[:-count])*np.dot(target, target))
    peak = score.argmax()
    return (left+peak)/hz-start, score[peak]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", type=Path, help="directory with review.wav and adjacent .err")
    parser.add_argument("start", type=dt.datetime.fromisoformat, help="GAME_CAPTURE START utc value")
    parser.add_argument("--strip", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    log = Path(str(args.proof) + ".err").read_text(encoding="utf-8-sig")
    assert args.start.tzinfo is not None, "Use the full capture UTC timestamp with offset"
    hz, mix = read(args.proof/"review.wav")
    assert hz == 44100 and np.abs(mix).max() < 32767
    frames = {m[:3]: int(m[3]) for m in re.findall(
        r"TOOL_MIX_FRAME tool=(\w+) revision=(\d+) frame=([\d.]+) active=(\d+)", log)}
    clips = {}
    print("tool\trevision\tgame_time_s\tactive_slots\tcommand_s\tmatch_ms\tcorrelation")
    for line in log.splitlines():
        match_line = re.search(r"TOOL_CUE_FRAME tool=(\w+) revision=(\d+) frame=([\d.]+)", line)
        if not match_line:
            continue
        key = match_line.groups()
        name = key[0]
        assert frames[key] > 0, f"{key}: no visible stroke on this cue"
        onset = (dt.datetime.fromisoformat(line.split()[0])-args.start).total_seconds()
        sample = "feuerzeug_ignite" if name == "feuerzeug" else name
        lag, score = match(mix, hz, onset, root/"assets/audio/tools"/(sample+".wav"))
        assert score > .4 and abs(lag) < .15, f"{key}: inspect weak or late match {score=}, {lag=}"
        print(*key, frames[key], f"{onset:.6f}", f"{lag*1000:.2f}", f"{score:.3f}", sep="\t")
        clips.setdefault(name, mix[round((onset-.2)*hz):round((onset+1.4)*hz)].copy())
    assert len(clips) == 10
    if args.strip:
        # Fixed gain for all tools, brief fades only at the edit boundaries.
        fade = np.linspace(0, 1, round(hz*.01))
        for clip in clips.values():
            clip[:len(fade)] *= fade
            clip[-len(fade):] *= fade[::-1]
        data = np.concatenate(list(clips.values()))*8
        assert np.abs(data).max() < 32767
        with wave.open(str(args.strip), "wb") as file:
            file.setparams((1,2,hz,0,"NONE","not compressed"))
            file.writeframes(np.rint(data).astype("<i2").tobytes())


if __name__ == "__main__":
    main()
