"""Local MP4 inspection. Report stream facts and review locations, never editorial approval."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
from collections import Counter
from fractions import Fraction
from pathlib import Path

import av
import cv2
import numpy as np


def ffmpeg():
    installed = Path("E:/Studio/tools/ffmpeg.exe")
    return os.getenv("FFMPEG") or (str(installed) if installed.is_file() else shutil.which("ffmpeg"))


def seconds(t):
    return round(float(t), 9) if t is not None else None


def duration(stream):
    return stream.duration * stream.time_base if stream.duration is not None else None


def spans(indices):
    result = []
    for i in indices:
        if result and result[-1][1] == i - 1:
            result[-1][1] = i
        else:
            result.append([i, i])
    return result


def distance(a, b):
    return sum(cv2.mean(cv2.absdiff(a, b))[:3]) / 3


def flash(a, b, c, jump):
    """Large reversal, or a smaller region which changes and immediately returns."""
    if jump >= 18 and distance(a, c) <= max(6, jump * 0.28):
        return True
    if jump < 3:
        return False
    before, during, after = (cv2.cvtColor(x, cv2.COLOR_RGB2GRAY) for x in (a, b, c))
    changed = (cv2.absdiff(during, before) >= 70) & (cv2.absdiff(during, after) >= 70)
    return np.count_nonzero(changed & (cv2.absdiff(before, after) <= 16)) >= 0.05 * changed.size


class Pictures:
    """Retain two prior thumbnails and one stillness anchor, never the film."""

    def __init__(self, stream):
        self.size = (stream.width, stream.height)
        self.thumb = (96, 54) if stream.width >= stream.height else (54, 96)
        self.pts, self.durations = [], []
        self.bad, self.resized, self.black, self.white, self.flash, self.holds = [], [], [], [], [], []
        self.a = self.b = self.anchor = None
        self.last_diff = self.start = 0

    def add(self, f, tb):
        i = len(self.pts)
        self.pts.append(f.pts if f.time_base == tb else None)
        self.durations.append(f.duration)
        if f.is_corrupt:
            self.bad.append(i)
        if (f.width, f.height) != self.size:
            self.resized.append(i)
        if i == 0:
            self.fmt = f.format.name
            self.rotation = f.rotation
        # The area filter integrates the whole decoded frame, including its edges.
        rgb = f.reformat(width=self.thumb[0], height=self.thumb[1], format="rgb24",
                         interpolation="AREA").to_ndarray()
        gray = cv2.cvtColor(rgb, cv2.COLOR_RGB2GRAY)
        if np.count_nonzero(gray <= 12) >= 0.99 * gray.size:
            self.black.append(i)
        if np.count_nonzero(gray >= 244) >= 0.99 * gray.size:
            self.white.append(i)
        if i:
            current = distance(self.b, rgb)
            if i > 1 and flash(self.a, self.b, rgb, min(self.last_diff, current)):
                self.flash.append(i - 1)
            if current > 0.40 or distance(self.anchor, rgb) > 1.0:
                if i - self.start > 1:
                    self.holds.append([self.start, i - 1])
                self.start, self.anchor = i, rgb
            self.last_diff = current
        else:
            self.anchor = rgb
        self.a, self.b = self.b, rgb

    def finish(self, s, report):
        errors, review = report["errors"], report["review"]
        profile = report["profile"]
        n, tb = len(self.pts), s.time_base
        if not n:
            errors.append("no_decoded_video")
            return None
        # Use the dominant clock step rather than averaging a dropped frame away.
        steps = Counter(b - a for a, b in zip(self.pts, self.pts[1:])
                        if a is not None and b is not None and b > a)
        if steps:
            step = Fraction(steps.most_common(1)[0][0])
        else:
            rate = s.guessed_rate or s.average_rate
            if not rate:
                errors.append("unknown_frame_rate")
                return None
            step = 1 / (rate * tb)
        fps = 1 / (step * tb)
        first = self.pts[0]
        bad_pts = [i for i, t in enumerate(self.pts) if t is None
                   or (i and (self.pts[i - 1] is None or t - self.pts[i - 1] != step))]
        bad_durations = [i for i, d in enumerate(self.durations) if d and d != step]
        expected = n / fps
        track = duration(s)
        if n - self.start > 1:
            self.holds.append([self.start, n - 1])
        holds = [[a, b] for a, b in self.holds if (b - a + 1) / fps >= Fraction(2, 5)]
        tail = holds.pop() if holds and holds[-1][1] == n - 1 and holds[-1][0] > 0 else None
        width, height = self.size
        report["video"] = {
            "codec": s.codec_context.name, "pixel_format": self.fmt, "rotation": self.rotation,
            "width": width, "height": height, "sample_aspect_ratio": str(s.sample_aspect_ratio or 1),
            "frames": n, "declared_frames": s.frames, "fps": str(fps), "average_rate": str(s.average_rate),
            "time_base": str(tb), "first_pts": first, "last_pts": self.pts[-1], "step_ticks": str(step),
            "duration_s": seconds(track), "nominal_duration_s": seconds(expected),
            "pts_step_histogram": {str(tick): count for tick, count in sorted(steps.items())},
            "pts_errors": spans(bad_pts), "frame_duration_errors": spans(bad_durations),
            "corrupt": spans(self.bad), "size_changes": spans(self.resized),
            "black": spans(self.black), "white": spans(self.white), "flash": self.flash,
            "still": holds, "still_end": tail, "analysis_size": self.thumb,
        }
        if s.frames and n != s.frames:
            errors.append("frame_count")
        if self.bad or self.resized:
            errors.append("corrupt_or_resized_video")
        if bad_pts or bad_durations or first is None:
            errors.append("video_pts")
        if track is None or abs(track - expected) >= tb:
            errors.append("video_duration")
        if first:
            (review if profile == "reference" else errors).append("video_nonzero_start")
        if profile != "reference":
            if fps not in (30, 60):
                errors.append("delivery_frame_rate")
            if s.codec_context.name != "h264":
                errors.append("delivery_video_codec")
            if self.rotation or s.sample_aspect_ratio not in (None, 1):
                errors.append("delivery_display_geometry")
        if profile == "social" and self.size != (1080, 1920):
            errors.append("social_size")
        if profile == "trailer" and (width < 1920 or height < 1080 or width * 9 != height * 16):
            errors.append("trailer_size")
        if ((profile == "loop" and not 5 <= expected <= 8)
                or (profile == "social" and not 15 <= expected <= 35)
                or (profile == "trailer" and not (15 <= expected <= 25 or expected == 30 or 60 <= expected <= 90))):
            review.append("check_ticket_duration")
        for key in ("black", "white", "flash", "still"):
            if report["video"][key]:
                review.append(key)
        return expected


def loudness(path, trim_samples):
    exe = ffmpeg()
    if not exe:
        raise FileNotFoundError()
    trim = f"atrim=end_sample={trim_samples}," if trim_samples else ""
    argv = [exe, "-hide_banner", "-nostdin", "-nostats", "-xerror", "-threads", "1", "-filter_threads", "1",
            "-protocol_whitelist", "file", "-i", str(path), "-map", "0:a:0", "-vn", "-sn", "-dn",
            "-af", trim + "loudnorm=I=-14:TP=-1:print_format=json", "-f", "null", "-"]
    run = subprocess.run(argv, capture_output=True, timeout=300, check=True)
    records = re.findall(rb'\{\s*"input_i"\s*:[^{}]*\}', run.stderr)
    parsed = json.loads(records[-1])
    i, tp = [float(parsed[k]) for k in ("input_i", "input_tp")]
    return (i if math.isfinite(i) else None, tp if math.isfinite(tp) else None)


class Sound:
    def __init__(self):
        self.first = None
        self.samples = self.blocks = 0
        self.bad, self.discontinuities = [], []

    def add(self, f, s):
        if f.is_corrupt or f.sample_rate != s.rate or len(f.layout.channels) != s.channels:
            self.bad.append(self.blocks)
        t = f.pts * f.time_base if f.pts is not None and f.time_base else None
        if self.blocks == 0:
            self.first = t
        if t is None or self.first is None or (t - self.first) * s.rate != self.samples:
            self.discontinuities.append(self.blocks)
        self.samples += f.samples
        self.blocks += 1

    def finish(self, path, s, video_s, report):
        errors, review = report["errors"], report["review"]
        track = duration(s)
        start = self.first
        clock = Fraction(self.samples, s.rate)
        padding = round((clock - track) * s.rate) if track is not None else None
        report["audio"] = {
            "codec": s.codec_context.name, "sample_rate_hz": s.rate, "channels": s.channels,
            "layout": s.layout.name, "blocks": self.blocks, "samples_decoded": self.samples,
            "first_s": seconds(start), "duration_s": seconds(track), "decoded_duration_s": seconds(clock),
            "decoded_minus_track_samples": padding, "corrupt_blocks": spans(self.bad),
            "pts_errors_blocks": spans(self.discontinuities), "integrated_lufs": None,
            "true_peak_dbtp": None, "meter": "FFmpeg loudnorm input, EBU R128",
        }
        if not self.samples or self.bad or self.discontinuities:
            errors.append("audio_decode_or_pts")
        if padding is None or padding < -1 or padding > max(1024, s.codec_context.frame_size):
            errors.append("audio_sample_count")
        if video_s is not None and start is not None:
            v = report["video"]
            offset = start - (v["first_pts"] or 0) * Fraction(v["time_base"])
            end_offset = offset + (track if track is not None else clock) - video_s
            report["audio"].update(start_offset_s=seconds(offset), end_offset_s=seconds(end_offset))
            if max(abs(offset), abs(end_offset)) > 1 / Fraction(v["fps"]):
                review.append("av_alignment")
        if report["profile"] != "reference" and s.codec_context.name != "aac":
            errors.append("delivery_audio_codec")
        try:
            visible = round(track * s.rate) if track and track < clock else None
            i, tp = loudness(path, visible)
        except (OSError, ValueError, IndexError, KeyError, subprocess.SubprocessError):
            errors.append("ffmpeg_loudness_unavailable")
            return
        report["audio"].update(integrated_lufs=i, true_peak_dbtp=tp)
        if i is None or tp is None:
            review.append("silent_or_below_gate")
        if report["profile"] == "social" and i is not None and abs(i + 14) > 1:
            review.append("social_loudness")
        if tp is not None and tp > -1:
            (errors if report["profile"] == "social" or tp >= 0 else review).append("true_peak")


def inspect(path, profile):
    result = {"schema": 1, "profile": profile, "errors": [], "review": [], "audio": None,
              "video": None, "pyav": av.__version__,
              "limits": "Technical scan only. Image flags use downsampled frames. Full viewing, listening, sync, rights and gameplay checks remain manual."}
    errors = result["errors"]
    try:
        before = path.stat()
        result["bytes"] = before.st_size
        with path.open("rb") as src:
            result["sha256"] = hashlib.file_digest(src, "sha256").hexdigest()
        with av.open(str(path), options={"protocol_whitelist": "file"}) as c:
            video, audio = c.streams.video, c.streams.audio
            result["streams"] = {"video": len(video), "audio": len(audio)}
            # Libavformat groups MP4 and QuickTime under the same demuxer name.
            brand = c.metadata.get("major_brand", "").strip().lower()
            if ("mp4" not in c.format.name.split(",") or path.suffix.lower() != ".mp4"
                    or brand.startswith(("qt", "3gp", "3g2"))):
                errors.append("mp4_container")
            if len(video) != 1 or len(audio) > 1:
                errors.append("unexpected_stream_count")
            if not audio and profile in ("social", "trailer"):
                errors.append("missing_audio")
            if video:
                v = video[0]
                a = audio[0] if audio else None
                v.codec_context.thread_count = 2
                pics, sound = Pictures(v), Sound()
                streams = [v] + ([a] if a else [])
                for stream in streams:
                    stream.codec_context.options = {"err_detect": "explode"}
                try:
                    for packet in c.demux(*streams):
                        if packet.is_corrupt and "corrupt_packet" not in errors:
                            errors.append("corrupt_packet")
                        for frame in packet.decode():
                            if isinstance(frame, av.VideoFrame):
                                pics.add(frame, v.time_base)
                            else:
                                sound.add(frame, a)
                except av.error.FFmpegError:
                    errors.append("decode_stopped")
                video_s = pics.finish(v, result)
                if a:
                    sound.finish(path, a, video_s, result)
        after = path.stat()
        if (before.st_mtime_ns, before.st_size) != (after.st_mtime_ns, after.st_size):
            errors.append("source_changed")
    except (OSError, av.error.FFmpegError, ValueError, ArithmeticError, cv2.error, TypeError) as exc:
        # Raw exception text may contain a private path or arbitrary MP4 tags.
        errors.append("input_" + type(exc).__name__)
    result["status"] = "error" if errors else "review" if result["review"] else "ok"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--profile", default="reference", choices=("social", "trailer", "loop", "reference"))
    args = parser.parse_args()
    src, dst = args.input.resolve(), args.output.resolve()
    if dst.suffix.lower() != ".json" or src == dst or (dst.is_file() and src.is_file() and dst.samefile(src)):
        parser.error("Choose a distinct JSON output.")
    cv2.setNumThreads(1)
    av.logging.set_level(av.logging.PANIC)
    report = inspect(src, args.profile)
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(report["status"], *report["errors"], *report["review"])
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
