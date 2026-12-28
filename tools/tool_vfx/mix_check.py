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


def film(args, log, starts, root):
    """Use render-submission UTC, not playback correlation, for all pictures.

    This preserves stalls and OS buffer latency. No interpolation, time
    stretching, replacement audio or invented frames between game captures.
    """
    import bisect
    import subprocess
    import imageio_ffmpeg
    from PIL import Image, ImageDraw, ImageFont
    from gallery import TOOLS

    pictures = {}
    for line in log.splitlines():
        record = re.search(r"TOOL_MIX_FRAME tool=(\w+).*?tick=(\d+)", line)
        if record:
            tool, tick = record.groups()
            frame_time = (dt.datetime.fromisoformat(line.split()[0])-args.start).total_seconds()
            pictures.setdefault(tool, []).append((frame_time, int(tick)))
    font = ImageFont.truetype(root / "assets/fonts/FiraSans-Bold.ttf", 26)
    hint = ImageFont.truetype(root / "assets/fonts/FiraSans-Regular.ttf", 20)
    command = [imageio_ffmpeg.get_ffmpeg_exe(), "-v", "error", "-y",
               "-f", "rawvideo", "-pixel_format", "rgb24", "-video_size", "1152x780",
               "-framerate", "30", "-i", "pipe:0", "-i", str(args.strip),
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "fast", "-crf", "18",
               "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", str(args.film)]
    assert list(starts) == [name for name, _ in TOOLS[:10]]
    with subprocess.Popen(command, stdin=subprocess.PIPE) as encoder:
        for i, (tool, title) in enumerate(TOOLS[:10]):
            stamps = pictures[tool]
            assert [tick for _, tick in stamps] == list(range(48))
            assert stamps == sorted(stamps)
            card = Image.new("RGB", (1152, 780), "#122434")
            draw = ImageDraw.Draw(card)
            draw.text((24, 736), f"{i+1:02}   {title}", "#84e5cc", font)
            draw.text((1128, 740), "Waldplanet   /   Originaler Spielmix", "#f3f5f8", hint, anchor="ra")
            last = None
            for n in range(48):
                t = starts[tool] - .2 + n/30
                index = max(0, bisect.bisect_right(stamps, (t, 48)) - 1)
                if index != last:
                    with Image.open(args.proof / f"{i:02}-{tool}-{index:02}.png") as shot:
                        assert shot.width * 5 == shot.height * 8
                        card.paste(shot.convert("RGB").resize((1152, 720), Image.Resampling.LANCZOS))
                    last = index
                encoder.stdin.write(card.tobytes())
        encoder.stdin.close()
        if encoder.wait() != 0:
            raise RuntimeError("Proof video encoding failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", type=Path, help="directory with review.wav and adjacent .err")
    parser.add_argument("start", type=dt.datetime.fromisoformat, help="GAME_CAPTURE START utc value")
    parser.add_argument("--strip", type=Path)
    parser.add_argument("--film", type=Path, help="requires film captures, Pillow, imageio-ffmpeg and --strip")
    args = parser.parse_args()
    if args.film and not args.strip:
        parser.error("--film requires --strip")
    root = Path(__file__).resolve().parents[2]
    log = Path(str(args.proof) + ".err").read_text(encoding="utf-8-sig")
    assert args.start.tzinfo is not None, "Use the full capture UTC timestamp with offset"
    hz, mix = read(args.proof/"review.wav")
    assert hz == 44100 and np.abs(mix).max() < 32767
    frames = {m[:3]: int(m[3]) for m in re.findall(
        r"TOOL_MIX_FRAME tool=(\w+) revision=(\d+) frame=([\d.]+) active=(\d+)", log)}
    clips = {}
    starts = {}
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
        starts.setdefault(name, onset)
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
        if args.film:
            film(args, log, starts, root)


if __name__ == "__main__":
    main()
