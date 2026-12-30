"""Read a paid road log and print a reproducible next approach. Never opens a save."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from math import acos, floor
from pathlib import Path
import re
import sys

from karte import HOME, R, dot, node
from anlauf import road_cues


PIN = "cb18269055c43aba87b0616dcf756e516700c02a"


def events(lines, name):
    return [dict(p.split("=", 1) for p in line.split()[2:] if "=" in p)
            for line in lines if line.startswith(f"EARN {name} ")]


def leg(row):
    road, reverse, length, part = row
    if reverse not in ("true", "false"):
        raise ValueError("Invalid direction")
    a, b = divmod(int(road), 2**32)
    if reverse == "true":
        a, b = b, a
    if abs(R * acos(dot(node(a), node(b))) - float(length)) > .00051:
        raise ValueError("Reported road length differs from the seed-42 layout")
    return a, b


def continuation(root, take, previous):
    if not re.fullmatch(r"[a-z0-9_-]+", take):
        raise ValueError("Expected an isolated take name")
    log = (root / "logs" / f"{take}.log").read_bytes()
    lines = log.decode("utf-8", errors="replace").splitlines()
    capture = root / "captures" / take
    meta = json.loads((capture / "take.json").read_text(encoding="utf-8"))
    settings = meta["director"]
    if (meta.get("returncode") != 0 or meta["build"]["revision"] != PIN
            or settings.get("MODE") != "earn" or settings.get("EARN_ROUTE") != "road"
            or settings.get("FPS") != 5 or meta["source_sha256"] == meta["checkpoint_sha256"]
            or not re.fullmatch("[0-9a-f]{64}", meta.get("checkpoint_sha256") or "")
            or not any("Bestaetigter Wald-Speicherstand gesichert." in line
                       for line in lines if line.startswith("CAMERA BOOK "))
            or not any(line.startswith("CAMERA END ") for line in lines)
            or any(line.startswith(("CAMERA BLOCK ", "EARN BLOCK ", "EARN ROAD_AVOID "))
                   for line in lines)):
        raise ValueError("Need a completed, saved solo road take with no detour or block")
    begin, = events(lines, "BEGIN")
    end, = events(lines, "HOLD")
    if (int(begin["tool"]) != int(end["tool"]) or int(begin["source"]) >= int(end["source"])
            or float(end["balance"]) < float(begin["target"])
            or abs(float(begin["spent"])-float(end["spent"])) > 1e-6
            or float(end["m2"]) <= float(begin["m2"])):
        raise ValueError("Need a single-tool earning stage with a confirmed paid gain")

    previous_rows = []
    part_m = 0.0
    if previous:
        checked, _ = road_cues(previous)
        if checked != (capture / "controls.tsv").read_text(encoding="utf-8").splitlines():
            raise ValueError("The prior approach does not match the recorded input")
        previous_rows = [line.split() for s in previous.read_text(encoding="utf-8").splitlines()
                         if (line := s.partition("#")[0].strip())]
        part_m = float(previous_rows[-1][3])
    elif int(settings.get("APPROACH", 0)) > 0:
        raise ValueError("The previous approach table is required")

    legs = events(lines, "ROAD_LEG")
    roads = events(lines, "ROAD")
    rows = [[s["id"], s["reverse"], s["length"], "-"] for s in legs]
    if previous_rows and rows[0][:3] != previous_rows[-1][:3]:
        raise ValueError("The recorded road did not follow the expected handoff")
    current = 353
    for row in previous_rows[:-1] + rows:
        a, b = leg(row)
        if a != current:
            raise ValueError("Road list is discontinuous")
        current = b

    # first_road points away from home. Stop at least 4.5 m before the
    # last confirmed travelled distance, with at least 5 m on either side.
    for i in reversed(range(len(legs))):
        a, b = leg(rows[i])
        if dot(HOME, node(b)) >= dot(HOME, node(a)):
            continue
        if i+1 < len(legs):
            covered = float(legs[i+1]["distance"]) - float(legs[i]["distance"])
        else:
            if roads[-1]["id"] != legs[i]["id"]:
                continue
            covered = float(roads[-1]["track_m"]) - float(legs[i]["distance"])
        if i == 0:
            covered += part_m if previous_rows else 10.0
        safe = floor(2*min(float(rows[i][2])-5.0, covered-4.5))/2
        if safe < 5.0 or (i == 0 and safe <= part_m):
            continue
        rows[i][3] = f"{safe:.1f}"
        result = previous_rows[:-1] + rows[:i+1]
        print(f"{take} log SHA-256 {sha256(log).hexdigest()}", file=sys.stderr)
        print(f"Confirmed gain {float(end['m2'])-float(begin['m2']):.6f} m2. "
              f"Next approach uses {len(result)} legs.", file=sys.stderr)
        return [f"# {take}, seed 42, ROAD_LEG", "# road_id reverse length_m partial_m",
                *(" ".join(row) for row in result)]
    raise ValueError("No verified outward handoff found")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="External capture root")
    parser.add_argument("take", help="Completed paid road take")
    parser.add_argument("--previous", type=Path, help="Earlier weg.tsv for staged routes")
    parser.add_argument("--check", type=Path, help="Check an existing weg.tsv instead of printing it")
    args = parser.parse_args()
    expected = continuation(args.root, args.take, args.previous)
    if args.check:
        if expected != args.check.read_text(encoding="utf-8").splitlines():
            raise SystemExit("Road list differs from the reported approach")
        print("Verified route from the original paid road receipts.")
    else:
        print("\n".join(expected))
