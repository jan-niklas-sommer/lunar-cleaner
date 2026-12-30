"""Reproducible, generated QA signal only. Never include these clips in campaign assets."""
import json
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np

from check import ffmpeg


def render(path, *, defect=False, silent=False, spot=False):
    # Moving test card, 30 fps. A 997 Hz metering tone is not a production stem.
    argv = [ffmpeg(), "-nostdin", "-v", "error", "-n", "-f", "rawvideo", "-pixel_format", "rgb24",
            "-video_size", "384x216", "-framerate", "30", "-i", "pipe:0"]
    if not silent:
        argv += ["-f", "lavfi", "-i", "sine=frequency=997:sample_rate=48000:duration=2.4",
                 "-ac", "2", "-af", "volume=7dB", "-c:a", "aac", "-b:a", "160k"]
    if defect:
        argv += ["-vf", r"select=not(eq(n\,48))", "-fps_mode", "passthrough"]
    argv += ["-c:v", "libx264", "-preset", "veryfast", "-threads", "2", "-pix_fmt", "yuv420p",
             "-movflags", "+faststart", str(path)]
    data = bytearray()
    for i in range(150 if silent else 72):
        j = i if silent else min(i, 54)
        if defect and 22 <= i <= 38:
            j = 22
        card = np.full((216, 384, 3), (37, 75, 96), np.uint8)
        cv2.circle(card, (36 + j * 5 % 312, 108), 31, (241, 150, 73), -1)
        if defect and i == 6:
            card[:] = 0
        if defect and i == 12:
            card[:] = 255
        if spot and i == 15:
            card[0:64, 280:380] = 235
        data.extend(card.tobytes())
    subprocess.run(argv, input=data, check=True)


def portrait(path):
    subprocess.run([ffmpeg(), "-nostdin", "-v", "error", "-n",
                    "-f", "lavfi", "-i", "color=c=0x254b60:size=1080x1920:rate=30:duration=15",
                    "-f", "lavfi", "-i", "color=c=0xf19649:size=300x270:rate=30:duration=15",
                    "-f", "lavfi", "-i", "sine=frequency=997:sample_rate=48000:duration=15",
                    "-filter_complex_threads", "1", "-filter_complex",
                    "[0:v][1:v]overlay=x='390+340*sin(t*3)':y='820+550*cos(t*3)'[card]",
                    "-map", "[card]", "-map", "2:a", "-c:v", "libx264", "-preset", "ultrafast",
                    "-threads", "2", "-pix_fmt", "yuv420p", "-ac", "2", "-af", "volume=7dB",
                    "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", str(path)], check=True)


def run(clip, profile, expected):
    dst = clip.with_suffix("." + profile + ".json")
    proc = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("check.py")),
                           str(clip), str(dst), "--profile", profile])
    raw = dst.read_text("utf-8")
    assert clip.name not in raw and clip.parent.as_posix() not in raw
    assert json.dumps(str(clip.parent))[1:-1] not in raw
    report = json.loads(raw)
    assert report["status"] == expected and proc.returncode == int(expected == "error"), report
    return report


def main():
    directory = Path(sys.argv[1]).resolve()
    if directory.is_relative_to(Path(__file__).resolve().parents[4]):
        raise SystemExit("Use a new private directory outside the repository.")
    directory.mkdir(parents=True, exist_ok=False)
    clean, bad, loop, broken, spot, master = [
        directory / (name + ".mp4") for name in ("motion", "defect", "loop", "broken", "spot", "portrait")]
    render(clean)
    render(bad, defect=True)
    render(loop, silent=True)
    render(spot, spot=True)
    portrait(master)
    content = master.read_bytes()
    broken.write_bytes(content[:len(content) // 2])
    good = run(clean, "reference", "ok")
    assert good["video"]["frames"] == 72 and good["video"]["still_end"] == [54, 71]
    audio = good["audio"]
    assert audio["sample_rate_hz"] == 48000 and audio["channels"] == 2
    assert -16 < audio["integrated_lufs"] < -12 and -18 < audio["true_peak_dbtp"] < -11
    failed = run(bad, "reference", "error")
    assert "video_pts" in failed["errors"] and failed["video"]["pts_errors"] == [[48, 48]]
    assert failed["video"]["flash"] == [6, 12]
    assert failed["video"]["black"] == [[6, 6]] and failed["video"]["white"] == [[12, 12]]
    assert failed["video"]["still"] == [[22, 38]]
    assert "trailer_size" in run(clean, "trailer", "error")["errors"]
    assert "social_size" in run(clean, "social", "error")["errors"]
    assert run(loop, "loop", "ok")["audio"] is None
    assert run(spot, "reference", "review")["video"]["flash"] == [15]
    assert run(master, "social", "ok")["video"]["frames"] == 450
    assert "frame_count" in run(broken, "social", "error")["errors"]
    print("All eight synthetic MP4 checks passed.")


if __name__ == "__main__":
    main()
