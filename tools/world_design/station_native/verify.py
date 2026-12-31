"""Read-only verifier for genuine V2 local Solo runtime acceptance evidence.

No input automation, no launch, no save mutation. A missing runtime hook is
not success. The event contract is intentionally separate from UI screenshots.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import sys

PREFIX = "WORLD_STATION_QA "
STATION = {1: 150_000, 2: 650_000}
FLEET = {0: 360_000, 1: 800_000, 2: 2_400_000, 3: 7_200_000, 4: 24_000_000}
MODEL = ("front/gelaendewagen", "front/buschflugzeug", "front/unimog",
         "front/hovercraft", "ufo/ufo")
SLOT = "fleet-v2.forest-globe-paged-extended-solo-checkpoint"


class Rejected(ValueError):
    pass


def require(ok, message):
    if not ok:
        raise Rejected(message)


def digest(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def hexstr(value, widths):
    return isinstance(value, str) and len(value) in widths and re.fullmatch(r"[a-f0-9]+", value) is not None


def integer(value, minimum=0):
    return type(value) is int and value >= minimum


def valid_position(p):
    return (isinstance(p, list) and len(p) == 3 and
            all(type(x) in (float, int) and math.isfinite(x) for x in p))


def event_lines(path):
    with path.open(encoding="utf-8", errors="replace") as f:
        for line in f:
            if line.startswith(PREFIX):
                try:
                    e = json.loads(line[len(PREFIX):])
                except ValueError as exc:
                    raise Rejected("malformed native QA event") from exc
                require(isinstance(e, dict), "native QA event is not an object")
                yield e


def verify_events(events, pid, slot, final_hash):
    world = None
    last_seq = 0
    stage = 0
    paid = {}
    live = {}
    owned = set()
    receipts = {"station": set(), "vehicle": set()}
    seated = None
    start = None
    moved = False
    completed = set()
    reboard = set()
    saved = None
    saved_balance = None
    resumed = False
    released = False
    for e in events:
        k = e.get("event")
        w = e.get("world")
        require(e.get("pid") == pid and e.get("generation") == 2, "foreign native event")
        require(isinstance(w, str) and w and (world is None or world == w), "world identity changed")
        world = w
        require(integer(e.get("seq"), 1) and e["seq"] > last_seq, "non-increasing native event sequence")
        last_seq = e["seq"]
        if k == "released":
            require(e.get("role") == "Solo" and e.get("base_ready") is True
                    and integer(e.get("balance_cents")) and e.get("stage") == stage,
                    "release not authoritative Solo/base/stage")
            if not released:
                require(e.get("resume") is False and stage == 0, "fresh release missing")
                released = True
            else:
                require(e.get("resume") is True and saved is not None and not resumed
                        and e.get("checkpoint_sha256") == saved and stage == 2
                        and e.get("owned") == sorted(owned) and e.get("seat") is None
                        and e.get("balance_cents") == saved_balance,
                        "resume not same paid world/checkpoint/owned fleet")
                # Require live publication again AFTER restored release.
                resumed = True
                live.clear()
            continue
        require(released, "event before actual released world")
        if k in {"station_paid", "vehicle_paid"}:
            domain = k.split("_")[0]
            key = e.get("stage" if domain == "station" else "tier")
            price = (STATION if domain == "station" else FLEET).get(key)
            require(type(key) is int and price is not None and e.get("price_cents") == price,
                    "wrong canonical price or tier")
            receipt = e.get("receipt_seq")
            require(integer(receipt, 1) and receipt not in receipts[domain],
                    "missing or duplicated actual receipt")
            receipts[domain].add(receipt)
            b, a = e.get("before_cents"), e.get("after_cents")
            require(integer(b) and integer(a) and b - a == price, "wallet debit mismatch")
            require(not resumed, "extra purchase on restored world")
            if domain == "station":
                require(key == stage + 1 and (stage == 0 or stage in live), "station order/live mismatch")
                paid[key] = receipt
                stage = key
            else:
                require(key == len(owned) and key not in owned and stage == 2 and len(live) == 2,
                        "vehicle predecessor or station support missing")
                owned.add(key)
        elif k == "station_live":
            key = e.get("stage")
            require(type(key) is int and key in paid and e.get("receipt_seq") == paid[key],
                    "unpaid or wrong-receipt station root")
            require(e.get("root_visible") is True and e.get("support_ready") is True,
                    "station visible/support not confirmed")
            path = e.get("source_path")
            expected = ({"forest/claude/infrastructure/workshop/workshop_left_lod0.glb",
                         "forest/claude/infrastructure/workshop/workshop_right_lod0.glb"} if key == 1 else
                        {"forest/claude/infrastructure/hangar/hangar_left.glb",
                         "forest/claude/infrastructure/hangar/hangar_right.glb"})
            require(path in expected and hexstr(e.get("source_fnv64"), (16,))
                    and hexstr(e.get("foundation_witness"), (16, 64)),
                    "wrong original source or missing adaptive foundation witness")
            stamp = (path, e["source_fnv64"], e["foundation_witness"])
            require(key not in live or live[key] == stamp, "station witness changed inside release")
            live[key] = stamp
            if resumed:
                require(stamp == frozen_live[key], "restored foundation/source witness changed")
        elif k == "vehicle_enter":
            key = e.get("tier")
            require(type(key) is int and key in owned and seated is None and not resumed,
                    "vehicle entry not owned/current")
            require(e.get("original_model_ready") is True
                    and e.get("source_path") == "models/waldflotte/" + MODEL[key] + "_lod0.glb"
                    and hexstr(e.get("source_fnv64"), (16,)) and valid_position(e.get("position")),
                    "genuine HD LOD0 original/actual pose unavailable")
            if key in completed:
                reboard.add(key)
            seated, start, moved = key, e["position"], False
        elif k == "vehicle_pose":
            require(seated is not None and e.get("tier") == seated and valid_position(e.get("position"))
                    and e.get("current_seat") is True, "pose is not current selected seat")
            moved |= math.dist(start, e["position"]) >= 1.0
        elif k == "vehicle_exit":
            require(seated is not None and e.get("tier") == seated and e.get("foot_ready") is True,
                    "exit is not current confirmed foot")
            require(moved or seated in completed, "no actual 1m movement for this tier")
            completed.add(seated)
            seated = None
        elif k == "save":
            require(stage == 2 and len(live) == 2 and owned == set(FLEET) and completed == set(FLEET)
                    and reboard and seated is None and e.get("stage") == 2
                    and e.get("owned") == sorted(owned), "checkpoint before complete actual fleet route")
            require(e.get("slot") == str(slot) and hexstr(e.get("checkpoint_sha256"), (64,)),
                    "save not exact private slot or missing digest")
            require(not resumed, "unexpected post-resume save; close after resumed evidence")
            require(integer(e.get("balance_cents")), "save missing actual wallet")
            saved = e["checkpoint_sha256"]
            saved_balance = e["balance_cents"]
            frozen_live = dict(live)
        elif k in {"fatal", "fault"}:
            raise Rejected("runtime reported fatal/fault")
        else:
            raise Rejected("unknown QA event: " + str(k))
    require(released, "missing actual runtime release hook")
    require(stage == 2 and len(paid) == 2 and owned == set(FLEET), "missing station/Fleet purchase proof")
    require(completed == set(FLEET) and bool(reboard), "missing movement/exit/reboard")
    require(resumed and len(live) == 2 and saved == final_hash,
            "missing restored current roots/support or actual private checkpoint differs")
    return {"world": world, "events": last_seq, "station_count": len(paid),
            "vehicle_count": len(owned), "movement_tiers": sorted(completed),
            "reboard_tiers": sorted(reboard), "checkpoint_sha256": saved}


def read_json(path):
    with path.open(encoding="utf-8") as f:
        return json.load(f)


def verify_run(run, rev, exe_hash, manifest_hash):
    run = Path(run).resolve()
    launch = read_json(run / "launch.json")
    exit_data = read_json(run / "exit.json")
    require(launch.get("status") == "process_spawned_unverified"
            and exit_data.get("status") == "process_exited" and exit_data.get("exit_code") == 0,
            "no observed successful native process exit")
    require(all(exit_data.get(k) == launch.get(k) for k in ("pid", "selection", "stdout", "stderr")),
            "launch/exit mismatch")
    pid = launch.get("pid")
    s = launch.get("selection", {})
    slot = run / SLOT
    require(integer(pid, 1) and s.get("generation") == "v2" and s.get("planet_size") == "medium"
            and s.get("test_budget") is True and s.get("rev") == rev and s.get("exe_sha256") == exe_hash
            and s.get("asset_manifest_sha256") == manifest_hash and s.get("slot") == str(slot),
            "foreign build/stage/size/budget/private slot")
    stdout, stderr = run / "native.log", run / "native-err.log"
    require(launch.get("stdout") == str(stdout) and launch.get("stderr") == str(stderr),
            "foreign native output")
    require(not any(p.is_symlink() for p in (slot, stdout, stderr)), "linked evidence rejected")
    require(slot.is_file() and stdout.is_file() and stderr.is_file(), "native outputs/checkpoint missing")
    with stderr.open(encoding="utf-8", errors="replace") as f:
        require(not any(re.search(r"panicked at|fatal error|E247_CONTOUR_BLOCKED", line, re.I) for line in f),
                "native fatal/render error")
    result = verify_events(event_lines(stdout), pid, slot, digest(slot))
    return {"status": "native_runtime_events_verified", **result,
            "visual_audio_koop_performance_acceptance": False}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("run", type=Path)
    ap.add_argument("--rev", required=True)
    ap.add_argument("--exe-sha256", required=True)
    ap.add_argument("--manifest-sha256", required=True)
    a = ap.parse_args()
    try:
        require(hexstr(a.rev, (40,)) and hexstr(a.exe_sha256, (64,))
                and hexstr(a.manifest_sha256, (64,)), "expected exact lower-case measured pins")
        report = verify_run(a.run, a.rev, a.exe_sha256, a.manifest_sha256)
    except (Rejected, OSError, ValueError, TypeError, KeyError) as exc:
        print(json.dumps({"status": "blocked_or_failed", "reason": str(exc)}))
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
