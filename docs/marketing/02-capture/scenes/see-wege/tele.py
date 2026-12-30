"""Generate or cross-check a short film-camera rail from a completed lake walk."""
import argparse
import math
from pathlib import Path
import re


# Seconds after arrival, height, lateral offset, travel, vertical and lateral
# framing offsets (metres), vertical field of view (degrees). The registration
# is the real walking position at the end of the approach.
SHOTS = {
    # Low foreground on the left bank, then reveal more of the far shore.
    "bank": (
        (1.50, 1.10, -0.36, -0.08, -0.36, -1.30, 32),
        (4.67, 1.43, -0.03,  0.12,  0.06,  0.04, 30),
        (8.67, 1.80,  0.38,  0.33,  0.31,  1.48, 28)),
    # Low, wide and level on a longer stretch of actual open water.
    "deep": (
        (1.50, 0.92, -0.62, -0.25, -0.56, -1.60, 38),
        (4.67, 1.19, -0.05,  0.16, -0.04, -0.15, 36),
        (8.67, 1.70,  0.55,  0.63,  0.43,  1.32, 34)),
    # Track through the trunk gap with a very slight rise toward the branches.
    "wood": (
        (1.50, 1.48,  0.42, -0.36, -0.56,  0.70, 38),
        (4.67, 1.59,  0.00,  0.01, -0.12,  0.18, 36.5),
        (8.67, 1.70, -0.43,  0.46,  0.32, -0.42, 35)),
    # Start on a roof and ease out toward the other houses.
    "ridge": (
        (1.50, 1.49, -0.46, 0.05, -0.14, -0.95, 15),
        (4.67, 1.65, -0.09, 0.10,  0.30, -0.22, 17.5),
        (8.67, 1.89,  0.43, 0.14,  0.71,  0.73, 21)),
}


def read(text):
    def one(pattern):
        hits = re.findall("^" + pattern + "$", text, re.MULTILINE)
        if len(hits) != 1:
            raise ValueError("Eine eindeutige Drehmarke fehlt")
        return hits[0]

    if re.search(r"^(LAKE|CAMERA) BLOCK ", text, re.MULTILINE):
        raise ValueError("Der Lauf ist blockiert")
    fps = int(one(r"CAMERA CONFIG \d+ \d+ (\d+)"))
    one(r"LAKE MAP ready=\d+ seed=42 radius_m=2000 wood_anchors=\d+")
    site, start, foot, target = one(r"LAKE ARRIVE (bank|deep|wood|ridge) ready=(\d+) "
                                    r"walked_m=[0-9.]+ foot_xyz=([-0-9.,]+) target_xyz=([-0-9.,]+)")
    end = int(one(rf"LAKE END {site} ready=(\d+)"))
    if abs(end - int(start) - fps * 10) > 2:
        raise ValueError("Unvollständige Einstellung oder abweichende Aufnahmezeit")
    p, q = (tuple(map(float, s.split(","))) for s in (foot, target))
    if len(p) != 3 or len(q) != 3 or not 1 < math.dist(p, q) < 150:
        raise ValueError("Ungültige Koordinaten")
    offsets = {int(clock) - int(ready)
               for clock, ready in re.findall(r"^CAMERA RECORD (\d+) (\d+) ", text, re.MULTILINE)
               if int(start) <= int(ready) <= end}
    return site, fps, int(start), p, q, offsets


def cross(a, b):
    return tuple(a[i-2] * b[i-1] - a[i-1] * b[i-2] for i in range(3))


def unit(v):
    length = math.hypot(*v)
    if length < 1e-6:
        raise ValueError("Keine eindeutige Blickrichtung")
    return tuple(x / length for x in v)


def rail(take):
    site, fps, first, p, q, _ = take
    # The rail's +Z points forward. Approximate the local slope of the planet
    # with its reference radius. Do not realign the game camera or observer.
    up = unit((p[0], p[1] + 2000, p[2]))
    right = unit(cross(up, [b - a for a, b in zip(p, q)]))
    ahead = cross(right, up)

    def point(v, x, y, z):
        return [v[i] + right[i]*x + up[i]*y + ahead[i]*z for i in range(3)]

    yield f"# E311  Compact Solo, seed 42, {site}, {fps} fps, FOLLOW=0, ARRIVE={first}"
    yield "# ready  eye_x  eye_y  eye_z  target_x  target_y  target_z  vertical_FOV_deg"
    for sec, height, x, z, dy, dx, fov in SHOTS[site]:
        eye = point(p, x, height, z)
        focus = point(q, dx, dy, 0)
        yield "\t".join([str(first + round(sec * fps)), *(f"{v:.4f}" for v in eye + focus), str(fov)])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    opt = parser.add_mutually_exclusive_group(required=True)
    opt.add_argument("--out", type=Path, help="New or empty external recipe folder")
    opt.add_argument("--verify", type=Path, help="Log of a second walk with the same shot")
    args = parser.parse_args()
    try:
        ref = read(args.reference.read_text(encoding="utf-8", errors="replace"))
        if args.out:
            args.out.mkdir(parents=True, exist_ok=True)
            track = "\n".join(rail(ref)) + "\n"
            if any(args.out.iterdir()):
                raise ValueError("Das Zielverzeichnis ist belegt")
            with (args.out / "rail.tsv").open("x", encoding="ascii", newline="\n") as dest:
                dest.write(track)
        else:
            text = args.verify.read_text(encoding="utf-8", errors="replace")
            other = read(text)
            if not re.search(r"^CAMERA MARK clock=\d+ seed=42 radius=2000 keys=3 acts=0$", text, re.MULTILINE):
                raise ValueError("Keine eindeutige Filmfahrt mit drei Schlüsseln")
            if ref[:2] != other[:2]:
                raise ValueError("Motiv oder Bildrate abweichend")
            frames = abs(ref[2] - other[2])
            foot = math.dist(ref[3], other[3])
            aim = math.dist(ref[4], other[4])
            print(f"Delta ready={frames} foot_m={foot:.3f} target_m={aim:.3f}")
            if frames > ref[1] * 0.25 or max(foot, aim) > 0.25:
                raise ValueError("Kamerafahrt neu auf den gemessenen Ankunftspunkt ausrichten")
        # A continuous run has one clock offset throughout the shot. Use the
        # reference's ready keys but the second take's observed absolute clock.
        offsets = ref[5] if args.out else other[5]
        if len(offsets) == 1:
            base = ref[2] + next(iter(offsets))
            first = base + round(SHOTS[ref[0]][0][0] * ref[1])
            last = base + round(SHOTS[ref[0]][-1][0] * ref[1])
            label = "Referenz" if args.out else "Zweitlauf"
            print(f"{label} --frames {first} {last} 1 --max {base + 11*ref[1]}")
        else:
            print("Absolute Bildnummern mit CAMERA RECORD prüfen.")
    except OSError:
        parser.exit(1, "Eingabedatei oder neues Zielverzeichnis prüfen.\n")
    except ValueError as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()
