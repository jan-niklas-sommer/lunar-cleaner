"""A/B derselben nativen Eisroute. CPU misst First bis Last, GPU den Rendergraphen.

Zwei Prozesse mit identischem Profil, Licht und neuer FOREST_ICE_REVIEW pro Lauf.
Beispiel: python -B tools/ice_shell/compare.py pfad/off pfad/on --scene cabin
fs_per_pixel summiert beide Hauptpässe pro Ausgabepixel als Overdraw-Indikator.
Die asynchronen GPU-Stichproben werden nicht einzelnen CPU-Frames zugeordnet.
"""
import argparse
import csv
import math
from pathlib import Path
from statistics import median
import sys

META = "profile mood reduced scenes adapter width height".split()
SHARING = "coats entities meshes vertices materials".split()
METRICS = "frame_ms cpu_ms gpu_ms opaque_ms transparent_ms opaque_fs transparent_fs opaque_vs transparent_vs".split()
MIN_SAMPLES = 120


def read_run(path, mode):
    path = path / "bench.csv" if path.is_dir() else path
    scenes, sharing, meta = {}, {}, {}
    with path.open(encoding="utf-8-sig", newline="") as stream:
        for i, row in enumerate(csv.DictReader(stream), 2):
            if None in row or None in row.values() or row["mode"] != mode:
                raise ValueError(f"{path}:{i} erwartet vollständige {mode}-Messung")
            name = row["scene"]
            current = {key: row[key] for key in META}
            if meta and meta != current:
                raise ValueError(f"{path}:{i} Messbedingungen gewechselt")
            meta = current
            frames = scenes.setdefault(name, [])
            if int(row["frame"]) != len(frames):
                raise ValueError(f"{path}:{i} Framefolge von {name} unterbrochen")
            counts = tuple(int(row[key]) for key in SHARING)
            if (mode == "off" and any(counts)) or (mode == "on" and min(counts) <= 0):
                raise ValueError(f"{path}:{i} Eishautbestand passt nicht zu {mode}")
            if sharing.setdefault(name, counts) != counts:
                raise ValueError(f"{path}:{i} widersprüchlicher Meshbestand")
            vals = {key: float(row[key]) for key in METRICS if row.get(key)}
            if (not vals.get("frame_ms") or "cpu_ms" not in vals
                    or any(not math.isfinite(x) or x < 0 for x in vals.values())):
                raise ValueError(f"{path}:{i} ungültige Messwerte")
            if "opaque_fs" in vals and "transparent_fs" in vals:
                pixels = int(row["width"]) * int(row["height"])
                vals["fs_per_pixel"] = (vals["opaque_fs"] + vals["transparent_fs"]) / pixels
            frames.append(vals)
    if not scenes:
        raise ValueError(f"{path} enthält keine Messung")
    return meta, scenes, sharing


def stats(frames, key):
    values = sorted(frame[key] for frame in frames if key in frame)
    n = len(values)
    # Median and nearest-rank p95. Insufficient data stays blank, including
    # adapters without pipeline statistics or timestamp queries.
    if n < MIN_SAMPLES:
        return n, None, None
    return n, median(values), values[math.ceil(0.95 * n) - 1]


def compare(args):
    meta, off, _ = read_run(args.off, "off")
    other, on, sharing = read_run(args.on, "on")
    if meta != other:
        raise ValueError(f"unterschiedliche Messbedingungen: {meta} / {other}")
    if args.scene:
        names = [args.scene]
    else:
        if list(off) != list(on) or len(off) != int(meta["scenes"]):
            raise ValueError("unvollständige oder abweichende Kameraroute")
        names = list(off)
    if meta["mood"] == "session":
        print("Hinweis: Licht nicht fixiert. Für Belege FOREST_VISUAL_MOOD setzen.", file=sys.stderr)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    columns = "metric n_off n_on p50_off p50_on delta_p50 p95_off p95_on delta_p95".split()
    if args.csv:
        writer.writerow([*META, "scene", *SHARING, *columns])
    else:
        print(" ".join(f"{key}={value}" for key, value in meta.items()))
        print("Differenz on - off, n < 120 pro Lauf bleibt ohne Quantile.")
    for name in names:
        if (name not in off or name not in on
                or len(off[name]) != len(on[name]) or len(on[name]) < MIN_SAMPLES):
            raise ValueError(f"{name} fehlt oder hat zu wenige bzw. ungleiche Framezahlen")
        if not args.csv:
            print(f"\n{name}  " + " ".join(f"{key}={n}" for key, n in zip(SHARING, sharing[name])))
            print(f"{columns[0]:<16}" + "".join(f"{key:>13}" for key in columns[1:]))
        for metric in [*METRICS, "fs_per_pixel"]:
            n, a50, a95 = stats(off[name], metric)
            m, b50, b95 = stats(on[name], metric)
            cells = [str(n), str(m)]
            for a, b in ((a50, b50), (a95, b95)):
                delta = b - a if None not in (a, b) else None
                cells += ["" if x is None else str(round(x, 6)) for x in (a, b, delta)]
            if args.csv:
                writer.writerow([*meta.values(), name, *sharing[name], metric, *cells])
            else:
                print(f"{metric:<16}" + "".join(f"{s or '-':>13}" for s in cells))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("off", type=Path, help="Referenzordner oder bench.csv")
    parser.add_argument("on", type=Path, help="Eishautordner oder bench.csv")
    parser.add_argument("--scene", help="einzelne abgeschlossene Szene, auch während laufender Route")
    parser.add_argument("--csv", action="store_true", help="maschinenlesbare Ausgabe")
    try:
        compare(parser.parse_args())
    except (OSError, KeyError, ValueError, ZeroDivisionError, csv.Error) as error:
        parser.error(str(error))
