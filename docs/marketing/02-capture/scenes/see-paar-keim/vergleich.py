"""Stumme Doppelansicht für die interne Bildprüfung. Host links oder oben."""

import argparse
import re
from fractions import Fraction
from pathlib import Path

import av
import cv2 as cv
import numpy as np


def slate(root, take, role):
    logs = (root / "logs" / f"{take}-{role}.log").read_text(
        encoding="utf-8", errors="replace"
    )
    cues = re.findall(r"^CAMERA SLATE (\d+)$", logs, re.M)
    starts = re.findall(rf"^DUO START role={role} clock=(\d+)$", logs, re.M)
    if len(cues) != 1 or len(starts) != 1:
        raise ValueError(f"{role}: Startmarken fehlen oder sind mehrdeutig")
    print(f"{role}: SLATE {cues[0]}, DUO START {starts[0]}")
    return int(cues[0])


def shot(root, take, role, number, size):
    path = root / "captures" / f"{take}-{role}" / f"f-{number:07d}.png"
    if not path.is_file():
        raise ValueError(f"{role}: Bild {number} fehlt")
    frame = cv.imdecode(np.frombuffer(path.read_bytes(), np.uint8), cv.IMREAD_COLOR)
    width, height = size
    if frame is None or frame.shape != (height, width, 3):
        raise ValueError(f"{role}: Bild {number} defekt oder unerwartetes Format")
    tile = (540, 960) if height > width else (960, 540)
    return cv.resize(frame, tile, interpolation=cv.INTER_AREA)


def render(root, take, first, last, output, wide=False):
    if not re.fullmatch(r"[a-z0-9_-]+", take) or first > last:
        raise ValueError("Ungültige Aufnahme oder Bildfolge")
    if output.suffix.lower() != ".mp4":
        raise ValueError("Ausgabe mit Endung .mp4 angeben")
    roles = ("host", "guest")
    size = (1920, 1080) if wide else (1080, 1920)
    canvas = (960, 1080) if wide else (1080, 960)
    stack = np.vstack if wide else np.hstack
    stamp = [slate(root, take, role) for role in roles]
    for role, base in zip(roles, stamp):
        print(f"{role}: {base + first} bis {base + last}")
    rate = Fraction(1, 30)
    cv.setNumThreads(1)
    output.parent.mkdir(exist_ok=True, parents=True)
    with output.open("xb") as file:
        # Ausschließlich die hier erzeugte Datei bei unvollständiger Ausgabe löschen.
        try:
            with av.open(file, "w", format="mp4") as mux:
                stream = mux.add_stream("libx264", rate=30)
                stream.width, stream.height = canvas
                stream.pix_fmt = "yuv420p"
                stream.options = {"preset": "veryfast", "crf": "17", "threads": "2"}
                for index, offset in enumerate(range(first, last + 1)):
                    pair = stack(
                        [
                            shot(root, take, role, base + offset, size)
                            for role, base in zip(roles, stamp)
                        ]
                    )
                    frame = av.VideoFrame.from_ndarray(pair, format="bgr24")
                    frame.time_base = rate
                    frame.pts = index
                    mux.mux(stream.encode(frame))
                mux.mux(stream.encode(None))
            file.close()
            count = 0
            with av.open(str(output)) as src:
                for frame in src.decode(video=0):
                    if (frame.width, frame.height) != canvas or (
                        frame.pts is None or frame.pts * frame.time_base != count * rate
                    ):
                        raise ValueError(f"Unerwartetes Bild oder Zeitstempel bei {count}")
                    count += 1
            if count != last - first + 1:
                raise ValueError("Bildfolge unvollständig")
        except Exception:
            file.close()
            output.unlink(missing_ok=True)
            raise
    layout = "oben Host und unten Gast" if wide else "links Host und rechts Gast"
    print(f"{count} Bildpaare bei 30 fps, {layout}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path, help="Medienordner mit captures/ und logs/")
    cli.add_argument("take", help="Gemeinsamer Name vor -host und -guest")
    cli.add_argument("output", type=Path, help="Neues externes Ziel im MP4-Format")
    cli.add_argument("--first", type=int, default=-20, help="Erster Abstand zur SLATE")
    cli.add_argument("--last", type=int, default=950, help="Letzter Abstand zur SLATE")
    cli.add_argument("--wide", action="store_true", help="1920 × 1080, Host über Gast")
    render(**vars(cli.parse_args()))
