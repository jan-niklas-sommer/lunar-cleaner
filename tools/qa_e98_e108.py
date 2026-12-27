#!/usr/bin/env python3
"""Read-only semantic evidence audit for isolated native E98/E108 captures.

This is NOT a game test runner or visual acceptance. It checks full native
logs, actual capture files, and explicit gameplay criteria. Never infer a
successful fixture from an exit code, PNG existence, or modeled numbers.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import re
import struct
import sys
import zlib

CASES = (
    "coast", "coast:light", "coast:walk", "coast:flight", "coast:steam",
    "surface:starter", "surface:starter-jump", "surface:fall",
    "surface:wall", "surface:projectile", "surface:deck",
)
OPTIONAL = ("coast:runoff",)
MOTION = frozenset(CASES[2:]) | frozenset(OPTIONAL)
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
NUM = r"[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?"
BAD = re.compile(
    r"\bERROR\b|panicked at|shader.*(?:failed|invalid|compilation error)|"
    r"validation error|DeviceLost|REVIEW E(?:98|108).*(?:failed|setup error|boot error|seed error|melt error)",
    re.IGNORECASE,
)


def lines(path: Path) -> list[str]:
    return [ANSI.sub("", s) for s in path.read_text(encoding="utf-8-sig",
                                                    errors="replace").splitlines()]


def read_case_logs(directory: Path) -> list[str]:
    # Both streams; prefer the native stderr stream used by Bevy tracing.
    # De-dup exact repeated lines, not merely equal metric values.
    return list(dict.fromkeys(s for log in ("stderr.log", "stdout.log")
                              if (directory / log).is_file()
                              for s in lines(directory / log)))


def last(log: list[str], marker: str) -> str:
    matches = [s for s in log if marker in s]
    if not matches:
        raise ValueError(f"missing native marker {marker!r}")
    return matches[-1]


def val(s: str, key: str) -> float:
    m = re.search(rf"(?:^|\s){re.escape(key)}=({NUM})", s)
    if not m:
        raise ValueError(f"missing finite numeric {key}")
    v = float(m.group(1))
    if not math.isfinite(v):
        raise ValueError(f"nonfinite {key}")
    return v


def boolean(s: str, key: str) -> bool:
    m = re.search(rf"(?:^|\s){re.escape(key)}=(true|false)\b", s)
    if not m:
        raise ValueError(f"missing bool {key}")
    return m.group(1) == "true"


def option_val(s: str, key: str) -> float | None:
    m = re.search(rf"(?:^|\s){re.escape(key)}=Some\(({NUM})\)", s)
    if m:
        return float(m.group(1))
    if re.search(rf"(?:^|\s){re.escape(key)}=None\b", s):
        return None
    raise ValueError(f"missing option {key}")


def vec(s: str, key: str, wrapped: bool = False) -> tuple[float, float, float]:
    pre = r"DVec3\(" if wrapped else ""
    post = r"\)" if wrapped else ""
    m = re.search(rf"(?:^|\s){re.escape(key)}={pre}({NUM}),\s*({NUM}),\s*({NUM}){post}", s)
    if not m:
        raise ValueError(f"missing finite vector {key}")
    out = tuple(float(x) for x in m.groups())
    if not all(math.isfinite(x) for x in out):
        raise ValueError(f"nonfinite vector {key}")
    return out


def png_dimensions(path: Path) -> tuple[int, int]:
    """Validate native PNG container and CRCs; this is not pixel review."""
    blob = path.read_bytes()
    if len(blob) < 1024 or blob[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path.name}: missing/truncated PNG")
    pos, dims, have_idat = 8, None, False
    while pos + 12 <= len(blob):
        n = struct.unpack_from(">I", blob, pos)[0]
        if n > len(blob) - pos - 12:
            raise ValueError(f"{path.name}: truncated chunk")
        tag, body = blob[pos + 4:pos + 8], blob[pos + 8:pos + 8 + n]
        crc = struct.unpack_from(">I", blob, pos + 8 + n)[0]
        if zlib.crc32(tag + body) & 0xFFFFFFFF != crc:
            raise ValueError(f"{path.name}: bad PNG CRC")
        if tag == b"IHDR":
            if pos != 8 or n != 13:
                raise ValueError(f"{path.name}: invalid IHDR")
            dims = struct.unpack_from(">II", body)
        elif tag == b"IDAT":
            have_idat = True
        elif tag == b"IEND":
            if n or pos + 12 != len(blob) or not dims or not have_idat:
                raise ValueError(f"{path.name}: incomplete PNG")
            return dims
        pos += 12 + n
    raise ValueError(f"{path.name}: missing IEND")


class Audit:
    def __init__(self, case: str):
        self.case = case
        self.errors: list[str] = []
        self.notes: list[str] = []
        self.metrics: dict = {}
        self.review_images: list[str] = []

    def require(self, ok: bool, message: str) -> None:
        if not ok:
            self.errors.append(message)

    def number(self, line: str, key: str) -> float:
        value = val(line, key)
        self.metrics[key] = value
        return value

    def flag(self, line: str, key: str, expected: bool = True) -> bool:
        value = boolean(line, key)
        self.metrics[key] = value
        self.require(value == expected, f"{key} must be {expected}, observed {value}")
        return value

    def report(self) -> dict:
        return {
            "case": self.case,
            "technical_pass": not self.errors,
            "visual_gate": "pending independent human/agent inspection of actual native captures",
            "errors": self.errors, "notes": self.notes,
            "metrics": self.metrics, "review_images": self.review_images,
        }


def audit_coast(a: Audit, log: list[str], target_frames: int) -> None:
    setup = last(log, "REVIEW E108 coast setup actual receipt=true")
    seed = last(log, "REVIEW E108 fixed isolated seed=")
    sumline = last(log, "REVIEW E108 coast frame=")
    light = last(log, "REVIEW E108 coast light elevation=")
    a.require(a.number(seed, "seed") == 42, "not the common isolated seed 42")
    a.require(a.number(setup, "deltas") > 0, "no actual setup delta")
    a.require(a.number(setup, "removed") > 0, "no actual setup volume")
    a.require(a.number(setup, "shallow") > 0, "no shallow released water")
    a.require(a.number(setup, "deep") > a.metrics["shallow"], "no deeper released water")
    a.require(a.number(setup, "retained_rim") > 0, "actual surrounding last ice missing")
    a.metrics["center"] = vec(setup, "center", wrapped=True)
    desired_light = 12 if a.case == "coast:light" else 46
    a.require(a.number(light, "elevation") == desired_light, "unexpected actual light fixture")
    a.require(a.number(sumline, "frame") >= target_frames - 45,
              "last actual coast summary too early")
    a.require(a.number(sumline, "water_mesh_peak") > 0,
              "no actual water mesh entity ever published")
    fx_peak = a.number(sumline, "fx_peak")
    gameplay_volume = a.number(sumline, "new_gameplay_volume")
    a.require(gameplay_volume >= -1e-5, "world volume decreased")
    if a.case in ("coast", "coast:light"):
        a.flag(sumline, "wading")
    elif a.case == "coast:walk":
        for key in ("submerged", "wading", "dry"):
            a.flag(sumline, key)
        states = []
        for s in log:
            if "REVIEW E108 coast traversal=" not in s:
                continue
            m = re.search(r"traversal=(Submerged|Wading|Dry)", s)
            if m:
                states.append(m[1])
                a.require(val(s, "above_bed") >= -0.003,
                          f"actual bed penetration at {m[1]}")
        idx = 0
        for state in states:
            if idx < 3 and state == ("Submerged", "Wading", "Dry")[idx]:
                idx += 1
        a.require(idx == 3, f"missing actual ordered Submerged→Wading→Dry: {states}")
        a.metrics["traversal_order"] = states
    elif a.case == "coast:flight":
        a.flag(sumline, "thrust")
        a.require(a.number(sumline, "max_above_bed") > 2.0, "no actual powered flight height")
        if "water_airborne_peak=" in sumline:
            a.require(a.number(sumline, "water_airborne_peak") > 0,
                      "no actual water mesh while above bed by >2 m")
        else:
            a.notes.append("older log has only overall water peak; inspect airborne sequence")
    elif a.case in ("coast:steam", "coast:runoff"):
        a.require(fx_peak > 0, "no actual coastal FX entity")
        a.require(gameplay_volume > 1e-6, "no new volume from actual post-setup hot hit")
        if "steam_peak=" in sumline and a.case == "coast:steam":
            a.require(a.number(sumline, "steam_peak") > 0, "steam itself not emitted")
        if a.case == "coast:runoff":
            a.require(a.number(sumline, "runoff_peak") > 0, "no actual runoff emitted")
            hot_receipt = option_val(sumline, "actual_hot_receipt")
            remaining = option_val(sumline, "island_remaining_m")
            a.metrics.update(actual_hot_receipt=hot_receipt, island_remaining_m=remaining)
            a.require(hot_receipt is not None and hot_receipt > 0, "no actual checked hot receipt")
            a.require(a.number(sumline, "confirmed_contacts") > 0, "no actual confirmed E110 contact")
            a.require(remaining is not None and remaining == 0.0, "actual retained island still iced")
        elif "runoff_peak=" in sumline:
            a.number(sumline, "runoff_peak")
        else:
            a.notes.append("older combined FX metric does not independently prove runoff")
        if a.case == "coast:steam":
            a.require("tool=grosser_flammenwerfer" in sumline,
                      "expected normal purchased fictional heat tool not selected")


def audit_surface(a: Audit, log: list[str], target_frames: int) -> None:
    setup = last(log, "REVIEW E98 accelerated setup only receipt=true")
    pre = last(log, "REVIEW E98 pre-melt actual feet=")
    s = last(log, "REVIEW E98 case=")
    a.require(a.number(setup, "deltas") > 0, "no actual checked setup delta")
    a.require(a.number(setup, "removed_total_m3") > 0, "no actual checked setup removal")
    drop = a.number(setup, "actual_center_drop_m")
    radius = a.number(pre, "clear_radius")
    bed = a.number(setup, "signed_bed")
    a.require(drop > 0.01, "no actual solid removed beneath actor")
    a.require(a.number(s, "frame") >= target_frames - 45,
              "last actual fixed probe summary too early")
    a.require(a.number(s, "active_ticks") >= 10, "no sustained actual fixed tick observer")
    air = a.number(s, "air_ticks")
    a.require(a.number(s, "min_center_gap") >= -0.002,
              "physical center penetrated actual current solid")
    gap = a.number(s, "min_footprint_gap")
    if gap < -0.002:
        a.notes.append("negative footprint gap requires visual/geometry review; actual center checked separately")
    a.flag(s, "thrust", False)
    fall_speed = a.number(s, "max_fall_speed")
    travel = a.number(s, "max_travel")
    a.number(s, "max_support_gap")
    if a.case == "surface:deck":
        a.flag(s, "platform")
        a.flag(s, "terrain")
        a.require(travel > 15.0, "no actual deck/ramp-to-ground excursion")
        return
    a.require(air > 0, "no actual airborne tick after falling through removal")
    a.flag(s, "landed")
    grounds = [x for x in log if "REVIEW E98 fixed=" in x and "grounded=true" in x]
    a.require(bool(grounds), "no actual grounded fixed-tick evidence")
    if a.case in ("surface:starter", "surface:starter-jump"):
        a.flag(s, "starter_exit_ice")
        a.require(travel > radius, "actor did not actually leave the starter crater")
        if a.case == "surface:starter-jump":
            a.flag(s, "jump")
            a.flag(s, "jump_land")
        else:
            a.flag(s, "jump", False)
    else:
        a.require(drop >= 3.0 and bed < 0.0, "deep signed crater not actually prepared")
        a.require(fall_speed > 5.0, "no real fast fall observed")
        a.require(any(val(x, "signed_feet") < 0 for x in grounds),
                  "no real grounded pose below reference radius")
    if a.case == "surface:wall":
        w = last(log, "REVIEW E98 before jump after actual wall walk")
        at = a.number(w, "distance_m")
        speed = a.number(w, "actual_speed_m_s")
        a.require(0.5 * radius < at <= radius + 0.04, "no actual approach to wall")
        a.require(speed < 0.2, "forward input had not actually stopped at wall")
        a.require(travel <= radius + 0.07, "actor moved through/over the intended deep wall")
        a.flag(s, "jump")
        a.flag(s, "jump_land")
    if a.case == "surface:projectile":
        r = last(log, "REVIEW E98 ray=finite segment kind=Wall")
        a.require(a.number(r, "dist") > 0, "invalid finite wall contact")
        a.require("Wall" in last(log, "REVIEW E98 actual gameplay aim before shot="),
                  "ordinary gameplay aim did not actually report wall")
        a.require(a.number(s, "impacts") == 1, "expected exactly one actual game impact")
        a.flag(s, "receipt")
        error = option_val(s, "impact_error_m")
        a.metrics["impact_error_m"] = error
        a.require(error is not None and error <= 0.03,
                  "first actual game impact disagreed with finite wall")


def audit_case(directory: Path, run: dict, size: tuple[int, int]) -> Audit:
    a = Audit(run["case"])
    a.require(run.get("exit") == 0, f"native exit code {run.get('exit')!r}")
    a.require(not run.get("timeout") and not run.get("failure"), "native timeout/launch failure")
    if not directory.is_dir():
        a.errors.append("native result directory missing")
        return a
    log = read_case_logs(directory)
    a.require(bool(log), "native full logs missing")
    failures = [line for line in log if BAD.search(line)]
    a.require(not failures, f"{len(failures)} native error/shader/panic markers")
    if failures:
        # Redact unrelated logs: emit only the matched class, not arbitrary detail.
        a.notes.append("inspect original isolated error log locally")
    try:
        png = directory / "view.png"
        a.require(png_dimensions(png) == size, "native final PNG dimensions differ")
        a.review_images.append(str(png))
        if a.case in MOTION:
            sequence = sorted((directory / "frames").glob("frame-*.png"))
            a.require(len(sequence) >= 3, "no sufficient actual motion sequence")
            if sequence:
                for p in (sequence[0], sequence[len(sequence)//2], sequence[-1]):
                    a.require(png_dimensions(p) == size, f"sequence PNG size mismatch {p.name}")
                a.review_images.extend(str(p) for p in sequence)
    except (OSError, ValueError, struct.error) as e:
        a.errors.append(f"native PNG integrity: {e}")
    try:
        if a.case.startswith("coast"):
            audit_coast(a, log, int(run["frames"]))
        else:
            audit_surface(a, log, int(run["frames"]))
    except (ValueError, KeyError) as e:
        a.errors.append(str(e))
    return a


def audit_pair(host: Path, guest: Path) -> dict:
    a = Audit("E98 actual local Host/Gast protocol-5 pair")
    try:
        hl, gl = lines(host), lines(guest)
        h = last(hl, "REVIEW E98 PAIR role=Host ")
        g = last(gl, "REVIEW E98 PAIR role=Guest ")
        a.require("kind=Wall" in h and "kind=Wall" in g, "both actual processes must independently report Wall")
        a.require(val(h, "seed") == val(g, "seed") and val(h, "seq") == val(g, "seq"),
                  "host/guest accepted seed or receipt seq disagrees")
        a.metrics["seed_text"] = re.search(r"\bseed=(\d+)", h)[1]
        a.metrics["seq_text"] = re.search(r"\bseq=(\d+)", h)[1]
        # Compare integer identities exactly, not their double representation.
        a.require(re.search(r"\bseed=(\d+)", h)[1] == re.search(r"\bseed=(\d+)", g)[1]
                  and re.search(r"\bseq=(\d+)", h)[1] == re.search(r"\bseq=(\d+)", g)[1],
                  "exact integer host/guest identity differs")
        point = math.dist(vec(h, "point"), vec(g, "point"))
        direction = math.dist(vec(h, "direction"), vec(g, "direction"))
        dist = abs(val(h, "distance_m") - val(g, "distance_m"))
        a.metrics.update(point_error_m=point, direction_error=direction, distance_error_m=dist)
        a.require(point <= 1e-5 and direction <= 1e-8 and dist <= 1e-5,
                  "actual independent finite wall results differ")
        support = last(gl, "REVIEW E98 PAIR guest actual replicated signed_feet=")
        a.require(abs(a.number(support, "support_gap")) <= 0.05,
                  "actual guest ground support invalid")
        a.require(not any(BAD.search(x) for x in hl+gl), "host/guest native error marker")
    except (OSError, ValueError, TypeError) as e:
        a.errors.append(str(e))
    return a.report()


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run_dir", type=Path, help="fresh native results directory")
    p.add_argument("--cases", nargs="+", choices=CASES + OPTIONAL, default=list(CASES))
    p.add_argument("--expected-sha", help="expected frozen exe SHA-256 from the coordinator")
    p.add_argument("--pair-host-log", type=Path)
    p.add_argument("--pair-guest-log", type=Path)
    p.add_argument("--require-pair", action="store_true")
    args = p.parse_args()
    root = args.run_dir.resolve()
    try:
        manifest = json.loads((root / "results.json").read_text(encoding="utf-8-sig"))
        size = tuple(int(s) for s in manifest["size"].split("x"))
        assert len(size) == 2 and min(size) > 0
        runs = {run["case"]: run for run in manifest["runs"]}
    except (OSError, ValueError, KeyError, AssertionError) as e:
        p.error(f"invalid native result manifest: {e}")
    results, global_errors = [], []
    if args.expected_sha and manifest.get("exe_sha256", "").lower() != args.expected_sha.lower():
        global_errors.append("manifest frozen executable SHA mismatch")
    if manifest.get("seed") != 42:
        global_errors.append("manifest does not declare common review seed 42")
    if len(runs) != len(manifest["runs"]):
        global_errors.append("duplicate case records in manifest")
    for case in args.cases:
        if case in runs:
            results.append(audit_case(root / case.replace(":", "-"), runs[case], size).report())
        else:
            global_errors.append(f"missing actual native case {case}")
    by_case = {r["case"]: r for r in results}
    if "coast" in by_case and "coast:light" in by_case:
        left, right = (by_case[k]["metrics"] for k in ("coast", "coast:light"))
        for key in ("seed", "removed", "shallow", "deep", "retained_rim", "center"):
            if key not in left or key not in right or left[key] != right[key]:
                global_errors.append(f"same-seed coast lighting A/B geometry mismatch: {key}")
    pair = None
    if args.pair_host_log and args.pair_guest_log:
        pair = audit_pair(args.pair_host_log, args.pair_guest_log)
    elif args.require_pair:
        global_errors.append("actual local Host/Gast protocol wall logs required")
    complete_cases = all(k in by_case and by_case[k]["technical_pass"] for k in CASES)
    technical_pass = not global_errors and all(x["technical_pass"] for x in results) \
        and (pair is None or pair["technical_pass"])
    print(json.dumps({
        "technical_pass": technical_pass,
        "all_standard_cases_technically_pass": complete_cases,
        "runoff_separate_live_evidence": by_case.get("coast:runoff", "not supplied; distinct actual runoff visibility remains open"),
        "pair": pair if pair is not None else "not supplied; local Host/Gast acceptance remains open",
        "visual_gate": "not evaluated by this audit; actual selected PNGs still require visual inspection",
        "global_errors": global_errors,
        "results": results,
    }, ensure_ascii=False, indent=2))
    return 0 if technical_pass else 1


if __name__ == "__main__":
    sys.exit(main())


