"""Validate E263 native captures and print TSV. Only Python 3.11+ required.

Wall is elapsed frame time, not CPU time. GPU readings are asynchronous
RenderGraph measurements reported at the indicated tick. P95 is nearest rank.
Memory covers each whole process run, including startup, even on stable rows.
"""
import argparse
import csv
import hashlib
import math
import re
import statistics
import sys
from datetime import datetime
from pathlib import Path


TOOLS = ("atem", "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
         "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
         "grosser_flammenwerfer", "lava_gun")
WARMUP, SPAN = 96, 48
CYCLE = (TOOLS[6], TOOLS[8], TOOLS[7])


def require(ok, message):
    if not ok:
        raise ValueError(message)


def memory(path):
    samples = []
    previous = None
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        stamp, size = line.split()
        now = datetime.fromisoformat(stamp)
        require(stamp.endswith("Z") and (previous is None or now > previous),
                f"{path}: expected increasing UTC timestamps")
        previous = now
        samples.append(int(size))
    require(len(samples) >= 2 and min(samples) >= 0 and max(samples) > 0,
            f"{path}: missing or invalid dedicated-memory samples")
    return len(samples), f"{max(samples) / 2**20:.3f}"


def stats(values):
    ordered = sorted(values)
    require(ordered, "missing measurements")
    p95 = ordered[math.ceil(0.95 * len(ordered)) - 1]
    return (len(values), *(f"{v:.4f}" for v in (statistics.median(ordered), p95, ordered[-1])))


def capture(path, quality, hit, paired=False):
    log = Path(f"{path}.log").read_text(encoding="utf-8-sig")
    err = Path(f"{path}.err").read_text(encoding="utf-8-sig")
    require(err.strip() and not re.search(r"\bERROR\b|panicked at|fatal runtime error", err + log),
            f"{path}: missing diagnostics or runtime failure")
    ready = re.findall(r"TOOL_VFX_READY quality=Res\((\w+)\)", err)
    require(ready == ([] if quality == "Off" else [quality]), f"{path}: unexpected VFX profile")
    route = TOOLS if hit else CYCLE * 4
    records = [line for line in log.splitlines() if line.startswith(("VFX_PERF", "VFX_DONE"))]
    require(len(records) == SPAN * len(route) + 1, f"{path}: incomplete or duplicate run")
    done = re.fullmatch(r"VFX_DONE area=(\d+\.\d+) balance=(\d+\.\d+) revision=(\d+)", records[-1])
    require(done, f"{path}: missing or invalid VFX_DONE")
    area, balance, revision = done.groups()
    require(math.isfinite(float(area)) and math.isfinite(float(balance))
            and (float(area) > 0) == hit and (int(revision) > 0) == hit,
            f"{path}: unexpected contact result")
    frost = (path / "frost.bin").read_bytes()
    require(frost, f"{path}: empty frost snapshot")
    frames = []
    for i, line in enumerate(records[:-1]):
        label, tick, tool, t, active, wall, gpu = line.split()
        turn, phase = divmod(i, SPAN)
        require((label, int(tick), tool, int(t)) == ("VFX_PERF", WARMUP + i, route[turn], phase),
                f"{path}: wrong tick, tool or phase at frame {i}")
        active, wall, gpu = int(active), float(wall), float(gpu)
        require(0 <= active <= 12 and (quality != "Off" or active == 0)
                and 0 < wall < math.inf and (gpu == -1 or 0 < gpu < math.inf),
                f"{path}: invalid sample {line}")
        frames.append((int(tick), tool, phase, active, wall, gpu))

    intervals = {}
    if hit:
        entries = [line.split() for line in log.splitlines() if line.startswith("VFX_GROUND ")]
        require(len(entries) == len(frames), f"{path}: missing ground timings")
        for (_, tick, tool, ms), frame in zip(entries, frames, strict=True):
            require((int(tick), tool) == frame[:2] and 0 <= float(ms) < math.inf,
                    f"{path}: invalid ground interval {tick}")
            intervals[int(tick)] = float(ms)
    groups = {"all": frames}
    if paired:
        # Keep the last ten samples of each half, away from switches
        # and the asynchronous timestamp readback near a transition.
        groups = {"hidden": [], "draw": []}
        for tick, tool, phase, active, wall, gpu in frames:
            if phase % (SPAN // 2) not in range(13, 23):
                continue
            hidden = ((tick-WARMUP) // SPAN) % 2 == phase // (SPAN // 2)
            require(hidden == (active == 0), f"{path}: unexpected visibility on tick {tick}")
            groups["hidden" if hidden else "draw"].append((tick, tool, phase, active, wall, gpu))
    elif not hit:
        groups["stable"] = [f for f in frames[SPAN * len(CYCLE):]
                            if 13 <= f[2] <= 22 or 37 <= f[2] <= 42]
        require(all((f[3] > 0) == (quality != "Off") for f in groups["stable"]),
                f"{path}: unstable slot occupancy")
    mem = memory(path / "memory.txt")
    rows = []
    for window, subset in groups.items():
        gpu = [f[5] for f in subset if f[5] != -1]
        peak = max(subset, key=lambda f: f[4])
        require(len(gpu) * 2 > len(subset), f"{path}: insufficient GPU coverage ({window})")
        require(window == "hidden" or quality == "Off" or any(f[3] for f in subset), f"{path}: no active VFX")
        rows.append(("bench_pair" if paired else "bench_hit" if hit else "bench", quality, window,
                     *stats(gpu), *stats([f[4] for f in subset]), peak[0], peak[1],
                     f"{intervals[peak[0]]:.4f}" if hit else "-",
                     max(f[3] for f in subset), *mem, area, balance, revision,
                     hashlib.sha256(frost).hexdigest()))
    return (done.groups(), frost), rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("off", "low", "high", "hit-off", "hit-high"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--pair", type=Path, help="Optional same-process High draw comparison")
    args = parser.parse_args()
    rows = []
    try:
        for hit, paths in ((False, (args.off, args.low, args.high)), (True, (args.hit_off, args.hit_high))):
            baseline = None
            for path, quality in zip(paths, ("Off", "High") if hit else ("Off", "Low", "High"), strict=True):
                result, summary = capture(path, quality, hit)
                require(baseline is None or result == baseline, f"{path}: VFX_DONE or frost.bin differs from Off")
                baseline = result
                rows.extend(summary)
            if args.pair and not hit:
                paired, summary = capture(args.pair, "High", False, paired=True)
                require(paired == baseline, f"{args.pair}: result differs from Off")
                rows.extend(summary)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(("route profile window gpu_n gpu_median_ms gpu_p95_ms gpu_max_ms "
                     "wall_n wall_median_ms wall_p95_ms wall_max_ms wall_max_tick wall_max_tool "
                     "ground_interval_at_wall_max_ms slots_max run_memory_n run_peak_MiB area_m2 balance revision frost_sha256").split())
    writer.writerows(rows)


if __name__ == "__main__":
    main()
