"""Zehn Sekunden Abendlicht für die interne Trailerprüfung."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


# Aufnahme, erste und letzte absolute PNG-Nummer. Uhr und Tempo bleiben erhalten.
CUTS = (
    ("zwei11-guest", 357, 403),
    ("zwei11-host", 626, 794),
    ("zwei11-host", 1218, 1301),
)


def pictures(root):
    for take, first, last in CUTS:
        folder = root / "captures" / take
        meta = json.loads((folder / "take.json").read_text(encoding="utf-8"))
        director = meta["director"]
        role = take.rsplit("-", 1)[-1]
        if (
            meta["returncode"] != 0
            or meta["build"]["revision"] != "546b4eb0593f4ee735841e65fee639b0b3eb05a2"
            or meta["profile"]["VISUAL_MOOD"] != "apricot-evening"
            or director["MODE"] != role
            or director["HUD"] != "off"
            or [director[k] for k in ("WIDTH", "HEIGHT", "FPS", "EVERY")] != [1920, 1080, 30, 1]
        ):
            raise ValueError(f"{take} passt nicht zur Schnittvorlage")
        expected = Path(__file__).parent / role / "rail.tsv"
        if expected.read_text(encoding="utf-8") != (folder / "rail.tsv").read_text(encoding="utf-8"):
            raise ValueError(f"{take} hat eine abweichende Kamerafahrt")
        for number in range(first, last + 1):
            shot = folder / f"f-{number:07d}.png"
            if not shot.is_file():
                raise FileNotFoundError(f"{take} Bild {number} fehlt")
            yield shot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Medienordner mit captures/")
    parser.add_argument("output", type=Path, help="Neues externes Ziel im MP4-Format")
    args = parser.parse_args()
    dst = args.output
    if dst.suffix.lower() != ".mp4" or dst.exists():
        parser.error("Bitte einen neuen MP4-Pfad wählen")
    ffmpeg = os.getenv("FFMPEG") or shutil.which("ffmpeg") or "E:/Studio/tools/ffmpeg.exe"
    shots = list(pictures(args.root))
    dst.parent.mkdir(exist_ok=True, parents=True)
    offsets = []
    elapsed = 0
    for _, first, last in CUTS:
        offsets.append(f"{elapsed / 30:.8f}")
        elapsed += last - first + 1
    command = [
        ffmpeg, "-hide_banner", "-loglevel", "error", "-n", "-nostdin",
        "-threads", "2", "-f", "image2pipe", "-framerate", "30",
        "-vcodec", "png", "-i", "pipe:0",
        "-map", "0:v:0", "-map_metadata", "-1", "-an", "-sn",
        "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,"
               "setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709",
        "-c:v", "libx264", "-threads", "2", "-preset", "medium", "-crf", "14",
        "-colorspace", "bt709", "-color_range", "tv",
        "-color_primaries", "bt709", "-color_trc", "bt709",
        "-force_key_frames", ",".join(offsets), "-movflags", "+faststart", str(dst),
    ]
    signature = hashlib.sha256()
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    with subprocess.Popen(command, stdin=subprocess.PIPE, creationflags=flags) as proc:
        with proc.stdin:
            for path in shots:
                data = path.read_bytes()
                signature.update(hashlib.sha256(data).digest())
                proc.stdin.write(data)
        if proc.wait():
            raise SystemExit("FFmpeg konnte die Probe nicht vollständig schreiben")
    print(f"{len(shots)} Bilder, 30 fps. Quellen-SHA-256 {signature.hexdigest()}")
    print(f"MP4-SHA-256 {hashlib.sha256(dst.read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
