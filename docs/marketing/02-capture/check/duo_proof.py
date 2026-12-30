"""Read the two independent V12 recordings. Export only a fixed, non-private schema."""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import struct
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import cv2
import numpy as np

ROLES = ("host", "guest")
CUES = ("first_breath", "lift", "two_paths", "two_patches", "meet", "pull_back", "doorway", "final")
WAIT = {"native_ready", "compact_start", "compact_sidestep", "partner_clock", "marks"}
MODELS = {"huette_fischer": "fishing_hut", "huette_foerster": "forester_hut",
          "huette_kraeuter": "herb_hut"}
ANSI = re.compile(r"\x1b\[[\d;]*[a-zA-Z]")
BILL = re.compile(r"BILL (\d+) (\d+) ([01]) Some\(0\) (\d+\.\d+) (\d+\.\d+) (\d+\.\d+)")
TOL = Decimal("0.000000002")


def need(test, message):
    if not test:
        raise ValueError(message)


def one(items):
    need(len(items) == 1, "expected one record")
    return items[0]


def fields(tokens):
    d = dict(p.split("=", 1) for p in tokens)
    need(len(d) == len(tokens), "duplicate field")
    return d


def digest(s):
    need(re.fullmatch(r"[a-f0-9]{16}", s), "invalid fingerprint")
    return hashlib.sha256(s.encode("ascii")).hexdigest()


def read_camera(root, take, role):
    lines = (root / "logs" / f"{take}-{role}.log").read_text("utf-8", errors="replace").splitlines()
    events, camera = defaultdict(list), defaultdict(list)
    bills = []
    diagnostics = Counter()
    for line in lines:
        text = ANSI.sub("", line).strip()
        if text.startswith("DUO "):
            tokens = text.split()
            need(tokens[1] != "BLOCK", "blocked take")
            row = fields(tokens[2:])
            need(row["role"] == role, "role mismatch")
            events[tokens[1]].append(row)
        elif text.startswith("CAMERA "):
            tokens = text.split()
            camera[tokens[1]].append(tokens[2:])
        elif text.startswith("BILL "):
            m = BILL.fullmatch(text)
            need(m and role == "host", "unexpected receipt")
            clock, seq, actor, delta, paid, credit = m.groups()
            bills.append((int(clock), int(seq), int(actor), Decimal(delta), Decimal(paid), Decimal(credit)))
        if re.search(r"\bback[ -]?pressure\b", text, re.I):
            diagnostics["backpressure_mentions"] += 1
        if re.search(r"\b(?:error|panic(?:ked)?|failed|fatal|disconnected|timeout|backtrace)\b", text, re.I):
            diagnostics["error_mentions"] += 1
        if re.search(r"\bwarn(?:ing)?\b", text, re.I):
            known = "No mapping found" in text and "gilrs" in text
            diagnostics["gamepad_mapping" if known else "other_warnings"] += 1
        if re.search(r"\b(?:deform_deferred|unsupported)=[1-9]\d*", text):
            diagnostics["unsupported_or_deferred"] += 1
    need(one(events["PROFILE"])["profile"] == "V12", "profile")
    width, height, fps = map(int, one(camera["CONFIG"]))
    seed = fields(one(camera["MARK"]))
    plan = one(events["PLAN"])
    hut = MODELS[plan["model"].removeprefix("villages/haeuser/")]
    need(sum(row[0] == plan["model"] for row in camera["HUT"]) == 1, "hut inventory")
    page = "Host" if role == "host" else "Invite"
    need(any(row[1] == page for row in camera["BOOK"]), "fieldbook page")
    start = int(one(events["START"])["clock"])
    end = int(one(events["END"])["clock"])
    need(int(one(camera["END"])[0]) > end, "no clean camera end")
    times = {row["cue"]: int(row["clock"]) for row in events["TAKE"]}
    need(tuple(times) == CUES[:-1] and len(events["TAKE"]) == len(times), "cue order")
    times["final"] = end
    need(start == times["first_breath"] and all(a < b for a, b in zip(list(times.values()), list(times.values())[1:])),
         "cue timing")
    reads = events["CHECK"]
    marks = {key: one([r for r in reads if r["cue"] == key and int(r["clock"]) == t])
             for key, t in times.items()}
    for r in reads:
        need((r["wallet"] == "host_only") == (role == "guest"), "role wallet")
        need(r["world"] == marks["final"]["world"], "world changed")
        digest(r["mask"])
    for a, b in zip(reads, reads[1:]):
        need(int(a["clock"]) < int(b["clock"]) and int(a["seq"]) <= int(b["seq"])
             and Decimal(a["area_m2"]) <= Decimal(b["area_m2"]), "non-monotone observations")
    waits = Counter(r["reason"] for r in events["WAIT"])
    need(set(waits) <= WAIT, "unknown wait")
    records = {int(r[0]): r for r in camera["RECORD"] if start <= int(r[0]) <= end}
    if role == "host":
        need(set(records) == set(range(start, end + 1)), "incomplete host records")
        need(all(r[2:6] == ["true", "true", "false", "false"] and r[7] == "atem"
                 and r[11] == "false" for r in records.values()), "host not ready or unexpected tool/pose")
    else:
        need(not records, "unexpected guest economy")
    watch = int(one(events["WATCH"])["clock"])
    need(times["two_patches"] <= watch < times["meet"], "watch outside action")
    report = {
        "fieldbook_page": page, "seed": int(seed["seed"]), "radius_m": int(seed["radius"]),
        "config": [width, height, fps], "plan": {"hut": hut, "slot": int(plan["slot"]),
                                                 "approach_s": float(plan["travel_s"])},
        "first_opposite_view_frame": watch,
        "opposite_view_s": float(one(events["COVERAGE"])["opposite_s"]),
        "observations": len(reads), "visible_model_observations": sum(r["parka"] == "true" for r in reads),
        "host_economy_records": len(records), "wait_log_entries": dict(waits),
        "diagnostics": {k: diagnostics[k] for k in ("backpressure_mentions", "error_mentions", "gamepad_mapping",
                                                   "other_warnings", "unsupported_or_deferred")},
    }
    return report, marks, reads, bills, camera["HUT"], records


def pictures(directory, config, marks, reads):
    w, h, _ = config
    start, last = int(marks["first_breath"]["clock"]), int(marks["final"]["clock"])
    tail = int(marks["doorway"]["clock"])
    frames = range(start, last + 1)
    group = hashlib.sha256()
    still, prev, peak = set(), None, 0.
    approach = range(int(marks["two_paths"]["clock"]), int(marks["two_patches"]["clock"]))
    last_key, identical_pairs = None, 0
    down = [int(r["clock"]) for r in reads if r["cue"] == "two_patches" and float(r["pitch_deg"]) < -60]
    contrast = []
    for i in frames:
        p = directory / f"f-{i:07d}.png"
        need(p.is_file() and not p.is_symlink(), "missing frame")
        raw = p.read_bytes()
        need(raw[:8] == b"\x89PNG\r\n\x1a\n" and raw[-8:] == b"IEND\xaeB\x60\x82"
             and struct.unpack(">II", raw[16:24]) == (w, h), "invalid PNG header or dimensions")
        key = hashlib.sha256(raw).digest()
        group.update(struct.pack(">I", i) + key)
        if i in approach:
            identical_pairs += int(key == last_key)
            last_key = key
        gray = cv2.imdecode(np.frombuffer(raw, np.uint8), cv2.IMREAD_REDUCED_GRAYSCALE_4)
        need(gray is not None and gray.shape == (h // 4, w // 4), "PNG decode")
        if i >= tail:
            still.add(key)
            if prev is not None:
                peak = max(peak, cv2.mean(cv2.absdiff(gray, prev))[0])
            prev = gray
        if down and down[0] <= i <= down[-1]:
            center = gray[h // 16:3 * h // 16, w // 16:3 * w // 16]
            contrast.append((float(cv2.meanStdDev(center)[1].item()), i))
    return {"first": start, "last": last, "decoded": len(frames), "missing": 0,
            "ordered_png_sha256": group.hexdigest(),
            "approach": {"adjacent_pairs": len(approach) - 1, "byte_identical_pairs": identical_pairs},
            "doorway": {"first": tail, "frames": last - tail + 1, "different_file_hashes": len(still),
                        "peak_mean_gray_difference": round(peak, 9)},
            "downward_interval": None if not down else {
                "first": down[0], "last": down[-1], "max_center_gray_std": round(max(contrast)[0], 4),
                "peak_frame": max(contrast)[1]}}


def payments(marks, bills, records):
    begin, patch, end = [int(marks[c]["clock"]) for c in ("first_breath", "two_patches", "final")]
    previous = int(marks["first_breath"]["seq"])
    total = Decimal(marks["first_breath"]["area_m2"])
    wallet = Decimal(marks["first_breath"]["wallet"])
    actors = [{"actor": i, "count": 0, "patch_count": 0, "area_m2": Decimal(0), "euros": Decimal(0)}
              for i in range(2)]
    rows = []
    for at, seq, who, delta, paid, credit in bills:
        need(begin <= at <= end and seq > previous and delta > 0 and credit > 0, "receipt ordering or amount")
        previous, total, wallet = seq, total + delta, wallet + credit
        need(abs(total - paid) <= TOL, "paid progression")
        r = records[at]
        need(int(r[6]) >= seq and abs(Decimal(r[8]) - paid) <= TOL
             and abs(Decimal(r[9]) - wallet) <= TOL, "receipt not reflected in host record")
        actors[who]["count"] += 1
        actors[who]["patch_count"] += int(patch <= at < int(marks["meet"]["clock"]))
        actors[who]["area_m2"] += delta
        actors[who]["euros"] += credit
        rows.append([at, seq, who, float(delta), float(paid), float(credit)])
    need(all(a["patch_count"] for a in actors), "positive work on both routes missing")
    need(abs(total - Decimal(marks["final"]["area_m2"])) <= TOL
         and abs(wallet - Decimal(marks["final"]["wallet"])) <= Decimal("0.00000001"), "final account")
    for a in actors:
        a.update(area_m2=float(a["area_m2"]), euros=float(a["euros"]))
    return {"actors": actors, "only_positive_records": True,
            "columns": ["host_frame", "sequence", "actor", "added_m2", "paid_total_m2", "credited_euros"],
            "receipts": rows, "final_host_balance_euros": float(marks["final"]["wallet"])}


def check(root, take):
    pair = [read_camera(root, take, role) for role in ROLES]
    (host, a, _, bills, huts, records), (guest, b, _, _, huts_b, _) = pair
    need(huts == huts_b and all(host[k] == guest[k] for k in ("seed", "radius_m", "config", "plan")),
         "independent plans or scene mismatch")
    need(host["config"][2] == 30, "unexpected cadence")
    sampled = [set() for _ in ROLES]
    states = {}
    for role, (_, _, reads, *_) in enumerate(pair):
        for r in reads:
            seq = int(r["seq"])
            sampled[role].add(seq)
            state = (r["world"], r["mask"], r["area_m2"])
            need(states.setdefault(seq, state) == state, "conflicting observations for one sequence")
    shared = []
    for cue in CUES:
        x, y = a[cue], b[cue]
        need(all(x[k] == y[k] for k in ("world", "mask", "seq", "area_m2")), "inconsistent shared cue")
        need(x["dir"] == y["peer"] and x["peer"] == y["dir"], "unmatched positions")
        if shared and float(x["area_m2"]) > shared[-1]["confirmed_m2"]:
            need(digest(x["mask"]) != shared[-1]["mask_sha256"], "unchanged frost after progress")
        shared.append({"cue": cue, "host_frame": int(x["clock"]), "guest_frame": int(y["clock"]),
                       "sequence": int(x["seq"]), "confirmed_m2": float(x["area_m2"]),
                       "mask_sha256": digest(x["mask"])})
    evidence = {"schema": 1, "take": take, "profile": "V12", "host": host, "guest": guest,
                "same_hut_inventory_and_plan": True, "world_sha256": digest(a["final"]["world"]),
                "matching_sampled_sequences": sorted(set.intersection(*sampled)),
                "world_mask_sequence_area_and_crossed_positions_match": len(shared), "shared": shared,
                "billing": payments(a, bills, records)}
    for role, (report, marks, reads, *_) in zip(ROLES, pair):
        report["images"] = pictures(root / "captures" / f"{take}-{role}", report["config"], marks, reads)
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Local capture root with logs/ and captures/")
    parser.add_argument("--out", type=Path, default=Path(__file__).resolve().parent)
    parser.add_argument("--take", nargs="+", default=["zwei02", "zwei03"])
    opts = parser.parse_args()
    cv2.setNumThreads(1)
    opts.out.mkdir(exist_ok=True, parents=True)
    for take in opts.take:
        if not re.fullmatch(r"zwei[0-9]{2}", take):
            parser.error("Use a numbered local take.")
        try:
            result = check(opts.root, take)
            data = json.dumps(result, indent=2, allow_nan=False) + "\n"
            dst = opts.out / f"duo-{take}.json"
            need(not dst.is_symlink(), "output link")
            dst.write_text(data, encoding="utf-8", newline="\n")
            print(take, "recordings checked", flush=True)
        except (OSError, KeyError, IndexError, ValueError, ArithmeticError, cv2.error, struct.error) as exc:
            # Never include paths, unexpected data or unfiltered diagnostics in output.
            print(take, "inspection failed", type(exc).__name__, file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
