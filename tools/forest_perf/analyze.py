#!/usr/bin/env python3
"""Analyze actual native frame/profiler observations. Standard library only."""
import argparse
import csv
import hashlib
import json
import math
import re
import statistics
from pathlib import Path


PHASE = re.compile(r"E343_SNOW_STAGE lane=(\w+) tick=(\d+) attempts=(\d+) whole_us=(\d+) "
                   r"selection_us=(\d+) build_us=(\d+) publication_cpu_us=(\d+) permit_us=(\d+)")


def percentile(values, q):
    """Nearest rank, inclusive; deterministic even with very small samples."""
    if not values or not 0 < q <= 1:
        raise ValueError("missing observations or invalid percentile")
    return sorted(values)[math.ceil(len(values) * q) - 1]


def frame_stats(ms):
    if not ms or any(not math.isfinite(x) or x <= 0 for x in ms):
        raise ValueError("need finite positive intervals in milliseconds")
    sorted_ms = sorted(ms)
    tail = sorted_ms[-math.ceil(len(ms) / 100):]
    return {"frames": len(ms), "observed_seconds": sum(ms) / 1000,
            "fps_mean": 1000 / statistics.mean(ms), "fps_1pct_low": 1000 / statistics.mean(tail),
            "frame_ms_p50": percentile(ms, .5), "frame_ms_p95": percentile(ms, .95),
            "frame_ms_p99": percentile(ms, .99), "frame_ms_max": sorted_ms[-1],
            "over_16_67ms": sum(x > 1000 / 60 for x in ms),
            "over_33_33ms": sum(x > 1000 / 30 for x in ms),
            "over_50ms": sum(x > 50 for x in ms), "over_100ms": sum(x > 100 for x in ms),
            "over_250ms": sum(x > 250 for x in ms)}


def number_or_none(s):
    if s is None or s.strip() in ("", "N/A", "[N/A]", "Not Supported"):
        return None
    n = float(s)
    return n if math.isfinite(n) and n >= 0 else None


def native_frames(path, warmup=5, width=None, height=None, require_focus=True,
                  start=None, end=None):
    """Keep contiguous real play with same window/present state. Never trim stalls.

    Out-of-window and transition intervals are rejected before aggregate. Any missing
    row breaks continuity. Runs are kept separate for diagnostics, with the retained
    values pooled for actual p95/99. An input may be truncated by a terminated app;
    reject malformed input instead of quietly biasing its tail.
    """
    with open(path, newline="", encoding="utf-8-sig") as f:
        rows = list(csv.DictReader(f))
    groups, current = [], []
    last_index, last_elapsed, last_sig = None, None, None
    run_start = None
    skips = {"phase_or_window": 0, "transition_or_gap": 0, "warmup": 0,
             "out_of_range": 0}
    for r in rows:
        i, elapsed, delta = int(r["frame"]), int(r["elapsed_ns"]), int(r["app_gap_ns"])
        w, h = int(r["width"]), int(r["height"])
        if i <= 0 or elapsed <= 0 or delta <= 0 or delta > elapsed:
            raise ValueError(f"invalid timing row {i}")
        if last_index is not None and (i <= last_index or elapsed <= last_elapsed):
            raise ValueError(f"nonmonotonic timing row {i}")
        sig = (r["phase"], w, h, r["focused"], r["present_mode"])
        good = (sig[0] == "play" and (width is None or width == w) and
                (height is None or height == h) and (not require_focus or sig[3] == "true") and w > 0 and h > 0)
        continuous = last_sig == sig and last_index == i - 1
        if continuous and last_elapsed + delta != elapsed:
            raise ValueError(f"elapsed and interval disagree at frame {i}")
        if not good or not continuous:
            if current:
                groups.append((last_sig, current))
                current = []
            run_start = elapsed if good else None
            skips["transition_or_gap" if good else "phase_or_window"] += 1
        elif elapsed - delta < run_start + round(warmup * 1e9):
            skips["warmup"] += 1
        elif ((start is not None and elapsed - delta < start * 1e9) or
              (end is not None and elapsed > end * 1e9)):
            skips["out_of_range"] += 1
        else:
            current.append(delta / 1e6)
        last_index, last_elapsed, last_sig = i, elapsed, sig
    if current:
        groups.append((last_sig, current))
    signatures = {g[0] for g in groups}
    if len(signatures) > 1:
        raise ValueError("mixed resolution/focus/present mode: analyze independent runs")
    result = {"source": "native Last-to-Last monotonic wall time, not GPU nor displayed frames",
              "all_rows": len(rows), "warmup_per_contiguous_play_seconds": warmup,
              "excluded_rows": skips,
              "actual_window": list(next(iter(signatures))) if signatures else None,
              "runs": [frame_stats(values) for _, values in groups]}
    result["metrics"] = frame_stats([v for _, values in groups for v in values]) if groups else None
    return result


def native_snow(path):
    lanes = {}
    with open(path, encoding="utf-8-sig", errors="replace") as f:
        for line in f:
            match = PHASE.search(line)
            if match:
                lane, tick, attempts, whole, selection, build, publication, permit = match.groups()
                values = lanes.setdefault(lane, [])
                values.append(tuple(map(int, (tick, attempts, whole, selection, build, publication, permit))))
    out = {}
    for lane, observations in lanes.items():
        jobs = [v for v in observations if v[1] > 0]
        if not jobs:
            out[lane] = {"admitted_frames": 0, "sampled_idle_frames": len(observations)}
            continue
        out[lane] = {"admitted_frames": len(jobs), "attempts": sum(v[1] for v in jobs),
                     "sampled_idle_frames": len(observations) - len(jobs)}
        for name, ix in (("whole", 2), ("selection", 3), ("build", 4), ("publication_cpu", 5), ("permit", 6)):
            values = [v[ix] / 1000 for v in jobs]
            out[lane][name + "_ms_p50"] = percentile(values, .5)
            out[lane][name + "_ms_p95"] = percentile(values, .95)
            out[lane][name + "_ms_max"] = max(values)
    return {"source": "existing E343 CPU instrumentation; publication is CPU submission, NOT GPU execution",
            "lanes": out}


def telemetry(path):
    with open(path, encoding="utf-8-sig", newline="") as f:
        rows = list(csv.DictReader(f))
    out = {"samples": len(rows), "scope": "all samples in collector file; begin/end align separately to the frame region"}
    for field in ("process_cpu_pct_machine", "process_cpu_core_equiv", "working_mib", "private_mib",
                  "gpu_global_pct", "gpu_global_memory_pct", "gpu_global_used_mib", "gpu_global_total_mib",
                  "gpu_process_dedicated_mib", "gpu_process_shared_mib", "gpu_process_engine_max_pct"):
        vals = [v for r in rows if (v := number_or_none(r.get(field))) is not None]
        out[field] = {"samples": len(vals), "p50": percentile(vals, .5), "p95": percentile(vals, .95),
                      "max": max(vals)} if vals else None
    return out


def presentmon(path, pid, swapchain=None):
    """Optional external evidence; do not combine different swapchains or modes."""
    with open(path, newline="", encoding="utf-8-sig") as f:
        rows = list(csv.DictReader(f))
    rows = [r for r in rows if str(r.get("ProcessID", r.get("ProcessId", ""))).strip() == str(pid)]
    chains = {r.get("SwapChainAddress") for r in rows}
    if swapchain is not None:
        rows = [r for r in rows if r.get("SwapChainAddress") == swapchain]
    elif len(chains) != 1 or None in chains:
        raise ValueError("selected PID needs one known swapchain; specify --swapchain")
    out = {"source": "external PresentMon CSV (no inference from CPU intervals)", "rows": len(rows), "pid": pid,
           "swapchain": swapchain or next(iter(chains), None)}
    for field in ("MsBetweenPresents", "MsBetweenDisplayChange", "CPUFrameTime", "GPUTime", "GPUBusy"):
        vals = [v for r in rows if (v := number_or_none(r.get(field))) is not None and v > 0]
        out[field] = (frame_stats(vals) if field.startswith("MsBetween") else
                      {"samples": len(vals), "ms_p50": percentile(vals, .5), "ms_p95": percentile(vals, .95),
                       "ms_p99": percentile(vals, .99), "ms_max": max(vals)}) if vals else None
    return out


def render_spans(path):
    """Real timestamp/CPU diagnostic observation, per span (nested; never sum)."""
    with open(path, newline="", encoding="utf-8-sig") as f:
        grouped = {}
        for r in csv.DictReader(f):
            metric = r["path"]
            value = number_or_none(r["span_ms"])
            if value is not None and metric.startswith("render/") and metric.endswith(("/elapsed_gpu", "/elapsed_cpu")):
                grouped.setdefault(metric, []).append(value)
    return {"scope": "Bevy render diagnostics; delayed readback may omit frames. Nested spans not additive; absence is unsupported or unobserved, never zero.",
            "gpu_timing": "actual_timestamp_samples" if any(path.endswith("/elapsed_gpu") for path in grouped) else "unavailable_or_unobserved_no_gpu_time",
            "spans": {metric: {"samples": len(vals), "ms_p50": percentile(vals, .5), "ms_p95": percentile(vals, .95),
                               "ms_p99": percentile(vals, .99), "ms_max": max(vals)} for metric, vals in sorted(grouped.items())}}


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while data := f.read(1024 * 1024):
            h.update(data)
    return h.hexdigest()


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--frames", type=Path, required=True)
    p.add_argument("--native-log", type=Path)
    p.add_argument("--telemetry", type=Path)
    p.add_argument("--presentmon", type=Path)
    p.add_argument("--render-spans", type=Path)
    p.add_argument("--pid", type=int)
    p.add_argument("--swapchain")
    p.add_argument("--warmup-seconds", type=float, default=5)
    p.add_argument("--start-seconds", type=float, help="elapsed from native probe install")
    p.add_argument("--end-seconds", type=float)
    p.add_argument("--width", type=int)
    p.add_argument("--height", type=int)
    p.add_argument("--allow-unfocused", action="store_true", help="proof only; report explicitly")
    p.add_argument("--exe", type=Path, required=True)
    p.add_argument("--asset-manifest", type=Path, required=True)
    p.add_argument("--commit", required=True)
    p.add_argument("--profile", required=True)
    p.add_argument("--scenario", required=True)
    p.add_argument("--settings", required=True, help="seed/profile/route/graphics/Vsync etc")
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args(argv)
    if a.warmup_seconds < 0 or a.start_seconds is not None and a.start_seconds < 0 or a.end_seconds is not None and a.end_seconds <= (a.start_seconds or 0):
        p.error("invalid time range")
    result = {"metadata": {"commit": a.commit, "profile": a.profile, "scenario": a.scenario, "settings": a.settings,
                           "exe_sha256": digest(a.exe), "asset_manifest_sha256": digest(a.asset_manifest),
                           "allow_unfocused": a.allow_unfocused},
              "native": native_frames(a.frames, a.warmup_seconds, a.width, a.height,
                                      not a.allow_unfocused, a.start_seconds, a.end_seconds)}
    if a.native_log:
        result["snow"] = native_snow(a.native_log)
    if a.telemetry:
        result["telemetry"] = telemetry(a.telemetry)
    if a.render_spans:
        result["render_spans"] = render_spans(a.render_spans)
    if a.presentmon:
        if a.pid is None:
            p.error("--presentmon requires --pid")
        result["presentmon"] = presentmon(a.presentmon, a.pid, a.swapchain)
    m = result["native"]["metrics"]
    result["adequacy"] = ("no_valid_play_frames" if m is None else
                          "short_diagnostic_only" if m["frames"] < 1000 or m["observed_seconds"] < 20 else
                          "sample_count_sufficient_not_product_gate")
    with open(a.output, "x", encoding="utf-8") as f:
        json.dump(result, f, indent=2, allow_nan=False)
        f.write("\n")
    print(result["adequacy"], json.dumps(m))
    return 0 if m is not None else 2


if __name__ == "__main__":
    raise SystemExit(main())



