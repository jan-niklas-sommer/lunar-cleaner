"""Verify the native no-image E263 route and print a per-tool TSV."""
import argparse
import re
from pathlib import Path

from performance import TOOLS


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify(path):
    log = Path(f"{path}.log").read_text(encoding="utf-8-sig")
    err = Path(f"{path}.err").read_text(encoding="utf-8-sig")
    require("TOOL_VFX_READY" in err and "geometry=3d" in err, "Missing mesh pool")
    require(not re.search(r"\bERROR\b|panicked at|fatal runtime error", err + log), "Renderer error")
    require(log.count("VFX_DONE ") == 1 and (path / "frost.bin").stat().st_size, "Incomplete run")
    names = TOOLS + ("lavawerfer", "plasmapistole", "plasmagewehr", "plasmawerfer")
    records = {name: {} for name in names}
    visible = set()
    for line in log.splitlines():
        if not line.startswith("VFX_BETA "):
            continue
        _, name, tick, details = line.split(maxsplit=3)
        info = dict(re.findall(r"(\w+)=([-\w.]+)", details))
        t = int(tick)
        require(t not in records[name], f"Duplicate frame {name} {t}")
        records[name][t] = info
        if int(info["active"]) > 0 and info["aim"] != "Idle":
            visible.add((name, info["revision"], info["frame"]))
    cues = re.findall(r"TOOL_CUE_FRAME tool=(\w+) revision=(\d+) frame=([\d.]+)", err)
    require({c[0] for c in cues} == set(TOOLS), "Unexpected or absent tool cue")
    require(len(cues) == len(set(cues)) and set(cues) <= visible, "Cue outside visible tool use")
    melts = {int(i) for i in re.findall(r"FOREST_MELT_CUE tool=(\d+)", err)}
    require(melts == set(range(len(TOOLS))), "Missing or unexpected snow cue")
    print("tool\tmode\toutlets_max\tcues_on_frame\twall_frames\tfirst_eye_m\tlast_eye_m")
    for name in names:
        frames = records[name]
        require(list(frames) == list(range(7, 44)), f"Incomplete frame sequence for {name}")
        peak = max(int(f["active"]) for f in frames.values())
        require(peak == (2 if name == "doppel_unkrautbrenner" else 1), f"Invalid outlet count for {name}")
        if name not in TOOLS:
            require(all(f["aim"] == "Idle" and f["hot"] == f["receipt"] == "false"
                        for f in frames.values()), f"Pose modified gameplay for {name}")
            print(name, "pose", peak, 0, 0, "-", "-", sep="\t")
            continue
        require(any(f["receipt"] == "true" and f["hot"] == "true" for f in frames.values()),
                f"Missing confirmed snow change for {name}")
        approach = [frames[t] for t in range(31, 43)]
        require(any((name, f["revision"], f["frame"]) in cues for f in approach),
                f"Tool inaudible without snow for {name}")
        require(all(f["hot"] == f["receipt"] == "false" and f["revision"] == frames[30]["revision"]
                    for f in approach), f"Unexpected heat at cabin wall for {name}")
        hits = [f for f in approach if f["aim"] == "Blocked"]
        require(hits and all(f["plane"] == "true" for f in hits), f"No usable wall for {name}")
        distances = [float(f["distance"]) for f in hits]
        require(0 < distances[-1] and distances == sorted(distances, reverse=True),
                f"Inconsistent contact point for {name}")
        require(any(int(f["active"]) > 0 for f in hits), f"Empty wall response for {name}")
        if name not in ("feuerstock", "atem"):
            require(all(int(f["active"]) == peak for f in hits), f"Lost a nozzle at {name}")
            require(distances[-1] < distances[0], f"No approach for {name}")
        print(name, "live", peak, sum(c[0] == name for c in cues), len(hits),
              f"{distances[0]:.4f}", f"{distances[-1]:.4f}", sep="\t")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", type=Path)
    try:
        verify(parser.parse_args().proof)
    except (OSError, KeyError, ValueError) as error:
        parser.error(str(error))
