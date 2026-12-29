"""Audit the native thaw bursts for a one-frame dropout. Optionally encode them.

The input directories contain the PNGs from capture.py pilot and trio. This is
offline QA only. No image is interpolated, repaired or skipped on failure.
"""
import argparse
from pathlib import Path
import subprocess
import tempfile


def changes(a, b):
    return sum(abs(x - y) for x, y in zip(a, b)) / len(a)


def inspect(ffmpeg, folder, key):
    # Compare both sides of each interior frame with its two neighbours.
    # A missing surface makes two large, opposite steps with a small net change.
    size = 192 * 108
    raw = subprocess.check_output([
        ffmpeg, "-nostdin", "-v", "error", "-xerror", "-start_number", "0",
        "-i", f"{key}-%03d.png", "-vf", "scale=192:108:flags=area,format=gray",
        "-f", "rawvideo", "-"], cwd=folder)
    if len(raw) != 25 * size:
        raise ValueError(f"{key}: expected exactly 25 native frames")
    frames = [raw[i:i+size] for i in range(0, len(raw), size)]
    spikes = []
    for i, (a, b, c) in enumerate(zip(frames, frames[1:], frames[2:]), 1):
        jump = min(changes(a, b), changes(b, c))
        net = changes(a, c)
        if jump > max(0.55, 2 * net):
            spikes.append(f"{key}-{i:03}.png jump={jump:.3f} net={net:.3f}")
    return spikes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--pilot", type=Path, required=True)
    parser.add_argument("--trio", type=Path)
    parser.add_argument("--out", type=Path, help="New MP4, requires both routes")
    args = parser.parse_args()
    if args.out and not args.trio:
        parser.error("--out requires --trio")
    frames, issues = [], []

    def still(folder, key, n):
        frames.extend([folder / f"{key}.png"] * n)

    def burst(folder, key, hold):
        issues.extend(inspect(args.ffmpeg, folder, key))
        frames.extend(folder / f"{key}-{i:03}.png" for i in range(25))
        still(folder, key, hold)

    for name in ("bark", "rock", "facade"):
        still(args.pilot, name + "-frozen", 24)
        for phase, hold in (("spot", 11), ("part", 10), ("clear", 17)):
            burst(args.pilot, f"{name}-{phase}", hold)
    for phase in ("frozen", "part", "clear"):
        still(args.pilot, "cabin-" + phase, 30)
    if args.trio:
        still(args.trio, "hollow-frozen", 32)
        burst(args.trio, "hollow-part", 22)
        burst(args.trio, "hollow-clear", 34)
    if issues:
        raise SystemExit("Inspect isolated frame changes before encoding:\n" + "\n".join(issues))
    print(f"Checked {275 if args.trio else 225} native thaw frames, no isolated flash")
    if args.out:
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "film.ffconcat"
            lines = ["ffconcat version 1.0"]
            for frame in frames:
                path = frame.resolve(strict=True).as_posix()
                if "\n" in path or "\r" in path:
                    raise ValueError("Newline in frame path")
                lines.append("file '" + path.replace("'", "'\\''") + "'")
            manifest.write_bytes(("\n".join(lines) + "\n").encode())
            subprocess.run([
                args.ffmpeg, "-n", "-nostdin", "-v", "error", "-xerror", "-f", "concat",
                "-safe", "0", "-r", "30", "-i", str(manifest), "-an", "-c:v", "libx264",
                "-preset", "veryfast", "-crf", "16", "-pix_fmt", "yuv420p",
                "-movflags", "+faststart", str(args.out)], check=True)
            print(f"{len(frames)} frames at 30 fps: {args.out}")


if __name__ == "__main__":
    main()
