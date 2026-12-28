"""Measure a plant's visible contribution with a matching scene/off/scene triple."""
import argparse
import csv
from pathlib import Path
import struct
import subprocess

import numpy as np


def difference(first, omitted, restored):
    if first.shape != restored.shape or first.shape != omitted.shape:
        raise ValueError("Inconsistent image dimensions")
    # Compare in signed integers. Affected pixels can include cast shadows,
    # and are not an object ID buffer. Exclude animated edges by requiring
    # the two normal captures to agree in every channel.
    def delta(a, b):
        return np.abs(np.subtract(a, b, dtype=np.int16)).max(axis=2)
    stable = delta(first, restored) <= 1
    change = np.minimum(delta(first, omitted), delta(omitted, restored))
    changed = (change >= 10) & stable
    y, x = np.array(changed.shape) // 2
    roi = changed[y-64:y+64, x-64:x+64]
    return int(roi.sum()), int(changed.sum()), int((~stable).sum())


def rgb(path, ffmpeg):
    with path.open("rb") as f:
        header = f.read(24)
    if header[:8] != b'\x89PNG\r\n\x1a\n' or struct.unpack(">II", header[16:]) != (1920, 1080):
        raise ValueError(f"Unexpected image: {path.name}")
    output = subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-i", str(path),
                             "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                            stdout=subprocess.PIPE, check=True).stdout
    return np.frombuffer(output, np.uint8).reshape((1080, 1920, 3))


def results(root, route, ffmpeg):
    for line in route.read_text(encoding="utf-8-sig").splitlines():
        if line.startswith("family-"):
            name, count, light, stem, level, *coords = line.split()
            if (count != "1" or level not in ("0", "1", "2") or
                    not name.endswith("-" + level) or list(map(float, coords[6:])) != [0, 0]):
                raise ValueError(f"Invalid plant comparison {name}")
            images = [rgb(root / f"{name}-{suffix}.png", ffmpeg)
                      for suffix in ("000", "omitted", "restored")]
            yield name, stem, level, *difference(*images)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("captures", type=Path)
    p.add_argument("route", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--ffmpeg", default="ffmpeg")
    args = p.parse_args()
    rows = list(results(args.captures, args.route, args.ffmpeg))
    if not rows or len(set(r[0] for r in rows)) != len(rows):
        raise ValueError("Empty route or duplicate name")
    with args.out.open("w", encoding="utf8", newline="") as out:
        writer = csv.writer(out, delimiter="\t", lineterminator="\n")
        writer.writerow(["shot", "family", "lod", "center_px", "affected_px", "unstable_px"])
        writer.writerows(rows)
    print("Triples", len(rows), "fewest stable differences in center", min(r[3] for r in rows))
    failures = [r for r in rows if r[3] < 16]
    for row in failures:
        print("Inspect", *row)
    if failures:
        raise SystemExit("Check obscured or off-center plants")
