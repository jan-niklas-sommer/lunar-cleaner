"""Reproduce the regular heat-free sprint from an observed seed-42 road list."""
from argparse import ArgumentParser
from math import acos, ceil, hypot
from pathlib import Path
from karte import R, START, Z, dot, node, tangent, toward, unit


def cross(a, b):
    return tuple(a[(i+1) % 3]*b[(i+2) % 3] - a[(i+2) % 3]*b[(i+1) % 3]
                 for i in range(3))


def road_cues(table):
    # The body walks along verified great-circle segments. Heading remains
    # parallel-transported, so no mouse correction or world write is required.
    at, heading, from_id = START, Z, 353
    step_m = 6.0 / 5
    frame, count, lines = 1, 0, []
    rows = [s for row in table.read_text(encoding="utf-8").splitlines()
            if (s := row.partition("#")[0].strip())]
    for i, row in enumerate(rows):
        road, reverse, length, part = row.split()
        key = int(road)
        a, b = key >> 32, key & 0xFFFFFFFF
        if reverse not in ("true", "false"):
            raise ValueError(f"Unknown direction at leg {i+1}")
        if reverse == "true":
            a, b = b, a
        if a != from_id or abs(R*acos(dot(node(a), node(b))) - float(length)) > .00051:
            raise ValueError(f"Unverified or disconnected road at leg {i+1}")
        goal = node(b)
        full = R*acos(dot(at, goal))
        metres = full if part == "-" else float(part)
        if not (0 < metres <= full) or (part != "-" and i+1 != len(rows)):
            raise ValueError(f"Invalid leg extent at {i+1}")
        direction = tangent(goal, at)
        ticks = ceil(metres/step_m)
        forward = metres/(step_m*ticks) * dot(heading, direction)
        right = metres/(step_m*ticks) * dot(cross(heading, at), direction)
        if abs(right) < 0.5e-9:
            right = 0.0
        if hypot(forward, right) > 1.0 + 1e-10:
            raise ValueError("Invalid movement strength")
        comment = "" if part == "-" else f"{part} m toward "
        lines.append(f"{frame} {forward:.9f} {right:.9f} 0 -0.21 0 1 # {comment}road node {b}")
        after = toward(at, goal, metres)
        factor = dot(heading, after)/(1 + dot(at, after))
        heading = unit(tuple(h-(x+y)*factor for h, x, y in zip(heading, at, after)))
        frame += ticks
        count += metres
        at, from_id = after, b
    if not rows:
        raise ValueError("Empty route")
    head = (f"# seed 42, paid industry, 5 fps, CROUCH 0, APPROACH {frame+4}, "
            "proceed without heat until road handoff")
    return [head, "# ready_frame forward right yaw_per_frame pitch heat sprint",
            *lines, f"{frame} 0 0 0 -0.21 0 0"], count


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("table", type=Path, help="Verified weg.tsv. The last row may use a partial distance.")
    cli.add_argument("--print", action="store_true", dest="emit", help="Print TSV instead of validating it.")
    args = cli.parse_args()
    expected, distance = road_cues(args.table)
    if args.emit:
        print("\n".join(expected))
    else:
        source = args.table.with_name("controls.tsv").read_text(encoding="utf-8").splitlines()
        if source != expected:
            for i, (actual, plan) in enumerate(zip(source, expected), 1):
                if actual != plan:
                    raise SystemExit(f"Movement differs on line {i}. Expected {plan}")
            raise SystemExit("Incorrect control row count")
        print(f"Verified {len(expected)-3} legs, {distance:.3f} m, no heat input.")
