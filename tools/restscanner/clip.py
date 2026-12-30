"""Encode only the scanner's optional native Bevy proof frames with FFmpeg."""
from __future__ import annotations

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile


def timeline(frames: Path) -> tuple[str, int, int]:
    stamps = [int(s) for s in (frames / "time-ms.txt").read_text("ascii").splitlines()]
    if not 2 <= len(stamps) <= 360 or stamps[0] != 0:
        raise ValueError("Invalid native frame count or origin")
    lines = ["ffconcat version 1.0"]
    for i, t in enumerate(stamps):
        name = f"{i:04}.png"
        path = frames / name
        if not path.is_file() or path.is_symlink():
            raise ValueError(f"Missing native frame {name}")
        lines.append(f"file '{name}'")
        if i + 1 < len(stamps):
            delta = stamps[i + 1] - t
            if delta <= 0:
                raise ValueError("Non-monotone frame clock")
            lines.append(f"duration {delta / 1000:.3f}")
    return "\n".join(lines) + "\n", len(stamps), stamps[-1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", type=Path, help="Newly captured --proof directory with --record")
    parser.add_argument("output", type=Path, help="New MP4 file")
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--hold-last", action="store_true",
                        help="Hold the last native frame for another 1.5 s to read the result")
    args = parser.parse_args()
    if args.output.suffix.lower() != ".mp4" or args.output.exists() or args.output.is_symlink():
        parser.error("Choose a new MP4 output file")
    if "slot_untouched=true result=recorded" not in (args.proof / "proof.txt").read_text("utf-8"):
        parser.error("Native QA did not finish")
    frames = args.proof / "frames"
    data, n, ms = timeline(frames)
    # Safe, relative numeric frame names only. FFmpeg never captures a screen
    # or audio source. Repetition at 24 Hz follows the original sample times.
    with tempfile.NamedTemporaryFile(dir=frames, suffix=".ffconcat", delete=False) as handle:
        temp = Path(handle.name)
        handle.write(data.encode("ascii"))
    filters = "fps=24,format=yuv420p"
    if args.hold_last:
        filters += ",tpad=stop_mode=clone:stop=36"
    try:
        subprocess.run([args.ffmpeg, "-nostdin", "-v", "error", "-n", "-f", "concat",
                        "-safe", "1", "-i", str(temp), "-an", "-vf", filters,
                        "-c:v", "libx264", "-threads", "2", "-crf", "18", "-movflags",
                        "+faststart", str(args.output.resolve())], check=True)
    finally:
        temp.unlink()
    print(f"{n} Bevy samples over {ms / 1000:.3f} s" + (" + 1.5 s still" if args.hold_last else ""))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Frostspuren: {error}", file=sys.stderr)
        raise SystemExit(1)
