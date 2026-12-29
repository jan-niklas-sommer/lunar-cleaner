"""Verify the ledger-free museum evidence against the actual game configuration.

Accept a --proof / --clip folder (including PNGs), or an archived .tsv to
check only the sequence. Does not launch Bevy or touch the player's saves.
"""
import argparse
import csv
from collections import defaultdict
import math
from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify(path, all_sites, reduced):
    root = path if path.is_dir() else None
    if root:
        from PIL import Image, ImageStat

    cfg = tomllib.loads((ROOT / "assets/balancing.toml").read_text(encoding="utf-8"))
    limit = cfg["welt"]["abschluss_prozent"] * 0.01
    families = cfg["expedition"]["discovery"]["family"]
    planned = {(spec["family"].lower(), n) for spec in families for n in range(spec["count"])}
    with (root / "steps.tsv" if root else path).open(encoding="utf-8", newline="") as src:
        rows = list(csv.DictReader(src, delimiter="\t"))
    require(rows, "empty observation")
    clip = rows[0]["image"].startswith("frame-")
    sites = {}
    seen = set()
    states = defaultdict(list)
    renders = defaultdict(dict)
    unique_frames = defaultdict(set)
    area = 0.0
    count = 0
    width = None
    for i, row in enumerate(rows):
        site = int(row["site"])
        key = (row["family"].replace("_", ""), int(row["slot"]))
        name = row["image"]
        require(key in planned and Path(name).name == name and name.endswith(".png"), row)
        require(name not in seen, "duplicate captured file " + name)
        seen.add(name)
        if clip:
            require(name == f"frame-{i:04d}.png" and int(row["frame"]) == i, name)
        identity = (*key, int(row["village_node"]))
        require(sites.setdefault(site, identity) == identity, "site identity changed")
        if all_sites:
            require(site == len(sites), "unexpected tour order")
        value = float(row["free_fraction"])
        paid = float(row["area_m2"])
        require(math.isfinite(paid) and paid >= area and 0 <= value <= 1, row)
        if states[site]:
            prior = states[site][-1]
            require(int(row["frame"]) > int(prior["frame"]), row)
            require(value >= float(prior["free_fraction"]), "frost regressed")
            if float(prior["free_fraction"]) >= limit:
                require(area == paid, "second area credit after recovery")
        else:
            require(value == 0 and area == paid and row["view"] == "frozen", row)
        states[site].append(row)
        expected = len(sites) - 1 + int(value >= limit)
        count = int(row["recovered"])
        require(count == expected, f"early or repeated entry {row}")
        area = paid
        view = row["view"]
        require(view not in {"lift", "vitrine", "bed"} or value >= limit, row)
        if root:
            with Image.open(root / name) as frame:
                if width is None:
                    width = frame.width
                require(frame.size == (width, 720) and width in (1280, 1720), name)
                require(max(ImageStat.Stat(frame).stddev[:3]) > 5, "blank frame " + name)
                # Same 720p Lunex paper position at both aspect ratios.
                if view in {"plate", "vitrine", "silhouette"}:
                    centre = width // 2 + 266
                    pixels = frame.crop((centre-78, 176, centre+78, 326)).tobytes()
                    renders[site][view] = pixels
                    if view == "vitrine":
                        unique_frames[site].add(pixels)
    for index, seq in states.items():
        modes = {sample["view"] for sample in seq}
        required = {"heat", "plate", "vitrine", "frozen"}
        if not reduced:
            required.add("lift")
        require(required <= modes, f"site {index}: missing {required - modes}")
        if root:
            require(renders[index]["plate"] != renders[index]["vitrine"], f"site {index}: static plate")
            if clip:
                require(len(unique_frames[index]) >= 20, "turntable did not move")
    require("silhouette" in {r["view"] for r in rows}, "missing unknown entry")
    require(len(sites) == count == len(set(sites.values())), "incomplete or duplicated sites")
    if all_sites:
        require({v[:2] for v in sites.values()} == planned and len(sites) == len(planned), "incomplete set")
    else:
        require(len(sites) == 1, "use --all for a complete tour")
    kind = f"verified {width}x720 images" if root else "sequence records only"
    print(f"{kind}: {len(rows)} rows, {count} unique, {area:.6f} m², threshold {100*limit:g} %")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("path", type=Path)
    cli.add_argument("--all", action="store_true", help="complete --tour recording")
    cli.add_argument("--reduced-motion", action="store_true", help="accept capture without lift")
    args = cli.parse_args()
    verify(args.path, args.all, args.reduced_motion)
