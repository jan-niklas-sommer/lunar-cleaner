#!/usr/bin/env python3
"""Fail-closed preflight and explicit new local original Fleet Solo launch.

No game/build is started by default. Existing assets and saves are never changed
unless --prepare-budget is explicitly requested for a previously verified 500k
TEST stage. The optional far-remote optical audit is informative, not a local
Solo admission requirement. V1 defaults to the measured 7613b688 build;
explicit V2 requires a reviewed new executable/commit pin and distinct slot.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import struct
import math
import sys
import tomllib

REV = "7613b6887508090f331dd7af23ef67dfa8e34c07"
EXE_HASH = "44aa75b221d7e5c43a52ac5a9838da155e5a2fe96d235f46e68d3b50120b3187"
TREE = "0f0f728d541ad001b0a14cc68d0cc58eb628e73f"
# Independently verified exact complete original caf14a85 runtime closure.
# Former 821-row stage stays the ordinary historical launcher default only.
FULL_STAGE_REV = "caf14a85750a1d6624d8ff4d0289ad19a6968577"
FULL_MANIFEST_SHA = "cc0aaa18f0e9db254f141a4080443dc7fa5002b2ecffae121a724bc14fddf7bc"
FULL_BALANCE_SHA = "bc0f7ba5dbede28623b1e12b481e2ad3c6cb5a34f1cc1b4a9b12c6edbda512c9"
FULL_BUDGET_SHA = "019c508d7c94f04535bea76a15945f1b88b20899700b0c12c45a89986e799b51"
FULL_ROWS, FULL_SOURCE_ROWS, FULL_ALIAS_ROWS = 984, 930, 54
# Explicit native-only verified original Winterwald art extension, not a
# canonical packager/release approval. Independently measured exact closed tuple.
ART_STAGE_REV = "faa08e4ebec1e8f72ac514c46f0a8de91ffae564"
ART_MANIFEST_SHA = "5f508dbaa7b67406a9edfcc25f50f3ce0a15930e51d7437d174b902cd2bcad41"
ART_BALANCE_SHA = "bc0f7ba5dbede28623b1e12b481e2ad3c6cb5a34f1cc1b4a9b12c6edbda512c9"
ART_BUDGET_SHA = "40fc0f2b504fa157016c646239e28ecd7b9a8a060023b32e215f55e27a7f270a"
ART_MANIFEST_FNV = "0x566a34c8b03fcc6c"
ART_BUDGET_FNV = "0x71a41e2dd9fde5c6"
ART_GLB_FNV = "0xfa3f3d9c5a0215a1"
ART_ROWS, ART_SOURCE_ROWS, ART_ALIAS_ROWS = 985, 931, 54
ART_SOURCE = "assets/ui/winterwald.glb"
ART_PATH = "ui/winterwald.glb"
ART_BLOB = "b5304e4cbd055ae51a692171eff5e49163b06a84"
ART_BYTES = 4977952
ART_SHA = "e1ab9ff7affd13980a50860f1992be548d7cd258df79ffa78721f55dc8855c57"
ART_PROFILE = "local-native-winterwald-qa-only/1"
ART_FLAG = "FOREST_STATION_NATIVE_ART_STAGE"
FINAL_ART_STAGE_REV = "dbcee9e4c3d7445f9a109d4312567e043649a58a"
# Independently measured final-dbcee native-only 985-row closure.
FINAL_ART_MANIFEST_SHA = "2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0"
FINAL_ART_BALANCE_SHA = "bc0f7ba5dbede28623b1e12b481e2ad3c6cb5a34f1cc1b4a9b12c6edbda512c9"
FINAL_ART_BUDGET_SHA = "e9946d831f023a42f6a93703d3b72c12e51087c1769805c28a58371d5c499eaa"
FINAL_ART_MANIFEST_FNV = "0x3b996f4067d7561a"
FINAL_ART_BUDGET_FNV = "0x73325ff5197a3bca"
FINAL_ART_GLB_FNV = "0x32fcdf554064171f"
FINAL_ART_BLOB = "75e333c2e0b14b6001a6de6f767ea1f35df34964"
FINAL_ART_BYTES = 7158920
FINAL_ART_SHA = "6ca7dfb9ed2d47481a8c834c82b997ec21cec754c2f1d77de4790ed175028cc0"
FINAL_ART_FLAG = "FOREST_STATION_NATIVE_FINAL_ART_STAGE"
ADAPTIVE_SNOW_FLAG = "FOREST_SNOW_INTERIOR"
ADAPTIVE_SNOW_VALUE = "adaptive-grid-8"
SAVE_CREATE_FLAG = "FOREST_STATION_NATIVE_SAVE_CREATE"
SAVE_RESTORE_FLAG = "FOREST_STATION_NATIVE_SAVE_RESTORE"
SAVE_CHECKPOINT_SHA = "FOREST_STATION_NATIVE_SAVE_CHECKPOINT_SHA"
SAVE_SNAPSHOT_SHA = "FOREST_STATION_NATIVE_SAVE_SNAPSHOT_SHA"
SAVE_SNAPSHOT_NAME = "station-save-proof.snapshot"
CONTRACT = "normal-station-hd-tracks-gas-generator"
MANIFEST = Path("forest/asset-manifest.json")
BUDGET_PROOF = ".fleet-500k-preflight.json"
SLOT_NAME = "fleet.forest-globe-paged-extended-solo-checkpoint"
V2_SLOT_NAME = "fleet-v2.forest-globe-paged-extended-solo-checkpoint"
V2_SLOT_KEY = "FOREST_BOOK_PAGED_V2_SOLO_SLOT"
V1_SLOT_KEY = "FOREST_BOOK_PAGED_SOLO_SLOT"
V2_INCOMPATIBLE = frozenset((
    "FOREST_FIELDBOOK_COMPACT_SOLO", "FOREST_FIELDBOOK_COMPACT_NETWORK", "FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK",
    "FOREST_FIELDBOOK_HD_V16", "FOREST_FIELDBOOK_HD_COMBINED_V17", "FOREST_FIELDBOOK_HD_COMBINED_GENERATOR",
    "FOREST_FIELDBOOK_LOCAL_SPLIT", "FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT", "FOREST_FIELDBOOK_HOST_FLEET",
    "FOREST_FIELDBOOK_GUEST_ACTION_V8", "FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9", "FOREST_FIELDBOOK_GUEST_CONFIGURED_V10",
    "FOREST_FIELDBOOK_HOST_BREATH_V11", "FOREST_FIELDBOOK_HOST_TOOLS_V13", "FOREST_FIELDBOOK_INDUSTRY_VIEW_V14",
    "FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15", "FOREST_FIELDBOOK_HD_SANDBOX", "FOREST_SANDBOX",
    "FOREST_PLANET_SIZE_RESTART", "FOREST_GLOBAL_PROOF", "FOREST_GLOBAL_GAMEPLAY_PROOF", "FOREST_FLEET_PROOF",
))
FLAGS = (
    "FIELDBOOK", "FIELDBOOK_EXTENDED", "FIELDBOOK_CONFIGURED_HEAT", "OWNER_TREE_BANK",
    "FIELDBOOK_NORMAL_WORLD", "FIELDBOOK_NORMAL_STATION", "FIELDBOOK_NORMAL_STATION_COMPACT",
    "FIELDBOOK_NORMAL_STATION_INDUSTRY", "FIELDBOOK_INDUSTRY", "FIELDBOOK_STORAGE_POWER",
    "FIELDBOOK_JETPACK", "FIELDBOOK_ROBOT_TRACKS", "FIELDBOOK_GAS_GENERATOR",
    "FIELDBOOK_ROBOT_POWER", "FIELDBOOK_PAGED_GROUND",
)


def require(ok: bool, why: str) -> None:
    if not ok:
        raise ValueError(why)


def sha(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def git(repo: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(repo), *args])


def slot_name(generation_v2: bool) -> str:
    return V2_SLOT_NAME if generation_v2 else SLOT_NAME


def selected_environment(root: Path, slot: Path, size: str, generation_v2: bool, station_qa: bool = False,
                         station_autoproof: bool = False, station_art_stage: bool = False, station_final_art_stage: bool = False, station_final_art_preview: bool = False, save_create: bool = False, save_restore: bool = False, checkpoint_sha: str | None = None, snapshot_sha: str | None = None, adaptive_snow: bool = False, budget500k: bool = False) -> dict[str, str]:
    require(type(adaptive_snow) is bool and type(budget500k) is bool and (not adaptive_snow or generation_v2 and station_qa and station_final_art_preview and size == "medium" and budget500k and not station_autoproof and not save_create and not save_restore),
            "Adaptive snow requires explicit Medium V2 interactive final-art QA with dedicated 500k")
    require(not(save_create and save_restore), "Fresh and cold save proof modes are mutually exclusive")
    require(not(save_create or save_restore) or station_final_art_stage and station_autoproof and station_qa and generation_v2,
            "Save proof requires exact final artwork V2 Solo QA autoproof")
    require((save_restore and bool(checkpoint_sha and re.fullmatch(r"[0-9a-f]{64}",checkpoint_sha))
             and bool(snapshot_sha and re.fullmatch(r"[0-9a-f]{64}",snapshot_sha))) or
            (not save_restore and checkpoint_sha is None and snapshot_sha is None), "Invalid or unexpected cold save proof SHA pins")
    require(sum((station_art_stage,station_final_art_stage,station_final_art_preview)) <= 1, "Historical and final art stages are mutually exclusive")
    require(not station_final_art_preview or generation_v2 and station_qa and not station_autoproof,
            "Final art preview requires explicit V2 Solo QA without autoproof")
    require(not (station_art_stage or station_final_art_stage) or station_autoproof and station_qa and generation_v2, "Art stage requires explicit Station autoproof QA V2 Solo")
    require(not station_autoproof or station_qa and generation_v2, "Native startup proof requires explicit Station QA V2 Solo")
    require(not station_qa or generation_v2, "Station QA requires explicit V2 Solo")
    require(size in {"small", "medium", "large"}, "Invalid selected planet size")
    require(slot.name == slot_name(generation_v2), "Selected private slot filename differs from world generation")
    selected = {"FOREST_" + flag: "1" for flag in FLAGS}
    selected.update(FOREST_ASSET_ROOT=str(root), FOREST_PLANET_SIZE=size, FOREST_SESSION_NETWORK_SCOPE="local")
    selected[V2_SLOT_KEY if generation_v2 else V1_SLOT_KEY] = str(slot)
    if generation_v2:
        selected["FOREST_PLANET_GENERATION_V2"] = "1"
    if station_qa:
        selected["FOREST_STATION_NATIVE_QA"] = "1"
    if station_autoproof:
        selected["FOREST_STATION_NATIVE_AUTOPROOF"] = "1"
    if station_art_stage:
        selected[ART_FLAG] = "1"
    if station_final_art_stage:
        selected[FINAL_ART_FLAG] = "1"
    if save_create:
        selected[SAVE_CREATE_FLAG] = "1"
    if save_restore:
        selected[SAVE_RESTORE_FLAG] = "1"
        selected[SAVE_CHECKPOINT_SHA] = checkpoint_sha
        selected[SAVE_SNAPSHOT_SHA] = snapshot_sha
    if adaptive_snow:
        selected[ADAPTIVE_SNOW_FLAG] = ADAPTIVE_SNOW_VALUE
    return selected


def reject_v2_conflicts(prior: dict[str, str], expected: dict[str, str]) -> None:
    # V2 is a specifically selected local candidate, not an implicit
    # translation of an already selected legacy/Host/Guest role or save path.
    for key, value in prior.items():
        key = key.upper()
        if key in expected:
            require(value == expected[key], f"Contradictory inherited V2 selection: {key}")
        elif key.startswith(("FOREST_BOOK_", "FOREST_SESSION_", "FOREST_PLANET_JOIN_", "FOREST_PRODUCT_")) or key in {
            "FOREST_PRODUCT", "FOREST_GLOBAL_PROOF", "FOREST_GLOBAL_GAMEPLAY_PROOF", "FOREST_FLEET_PROOF"}:
            require(False, f"Protected private slot/network/proof selection incompatible with V2: {key}")
        elif key in V2_INCOMPATIBLE or key in {"FOREST_STATION_NATIVE_QA", "FOREST_STATION_NATIVE_AUTOPROOF", ART_FLAG, FINAL_ART_FLAG, SAVE_CREATE_FLAG, SAVE_RESTORE_FLAG, SAVE_CHECKPOINT_SHA, SAVE_SNAPSHOT_SHA}:
            require(value == "0", f"Incompatible V2 local Solo role/proof: {key}")


def frozen_env(prior: dict[str, str], root: Path, slot: Path, size: str, generation_v2: bool = False, station_qa: bool = False, station_autoproof: bool = False, station_art_stage: bool = False, station_final_art_stage: bool = False, station_final_art_preview: bool = False, save_create: bool = False, save_restore: bool = False, checkpoint_sha: str | None = None, snapshot_sha: str | None = None, adaptive_snow: bool = False, budget500k: bool = False) -> dict[str, str]:
    # Windows env keys are case-insensitive. Existing V1 keeps its exact
    # isolated defaults. V2 additionally rejects protected inherited roles.
    selected = selected_environment(root, slot, size, generation_v2, station_qa, station_autoproof, station_art_stage, station_final_art_stage, station_final_art_preview, save_create, save_restore, checkpoint_sha, snapshot_sha, adaptive_snow, budget500k)
    if generation_v2:
        reject_v2_conflicts(prior, selected)
    result = {k: v for k, v in prior.items() if not k.upper().startswith("FOREST_")}
    result.update(selected)
    return result


def private_run_path(raw: Path, asset_root: Path, environ: dict[str, str] | None = None) -> Path:
    """Mirror the native private_join_path contract before expensive checks."""
    env = os.environ if environ is None else environ
    home_key = "USERPROFILE" if os.name == "nt" else "HOME"
    home_text = env.get(home_key)
    require(bool(home_text), f"Cannot locate current user home ({home_key})")
    require(raw.is_absolute(), "Private run directory needs an absolute user-home path")
    name = raw.name
    require(bool(name) and name not in {".", ".."} and ":" not in name
            and not name.endswith((".", " ")) and not getattr(os.path, "isreserved", lambda _: False)(name),
            "Invalid or ambiguous private run directory name")
    home = Path(home_text).resolve(strict=True)
    require(home.is_dir(), "Current user home unavailable")
    require(raw.parent.is_dir(), "Private run parent must already exist")
    parent = raw.parent.resolve(strict=True)
    require(parent.is_relative_to(home), "Private run directory must remain inside current user home")
    run = parent / name
    require(not os.path.lexists(run) and not run.is_relative_to(asset_root) and not asset_root.is_relative_to(run),
            "Fresh run directory must be absent and outside the asset root")
    return run


def proof_restore_run_path(raw: Path, asset_root: Path, environ: dict[str, str] | None = None) -> Path:
    # The only existing-directory exception. Caller MUST verify original exact
    # create receipts, snapshot and checkpoint before any child or new logs.
    env=os.environ if environ is None else environ
    key="USERPROFILE" if os.name=="nt" else "HOME"
    require(bool(env.get(key)) and raw.is_absolute() and raw.is_dir(), "Cold proof requires original absolute private run directory")
    home=Path(env[key]).resolve(strict=True);run=raw.resolve(strict=True)
    require(run==raw and run!=home and run.is_relative_to(home) and run.parent.is_dir()
            and not run.is_symlink() and not run.is_relative_to(asset_root) and not asset_root.is_relative_to(run),
            "Cold proof run must be the same real directory inside current user home")
    for name in ("restore-native.log","restore-native-err.log","restore-launch.json","restore-exit.json"):
        require(not os.path.lexists(run/name),"Cold proof already attempted; no overwrite/retry in same run")
    return run


def proof_restore_receipts(run: Path, size: str, rev: str, exe_hash: str) -> tuple[str,str]:
    def regular(name,limit):
        p=safe_path(run,name)
        require(0<p.stat().st_size<=limit,f"Invalid original proof evidence {name}")
        return p
    launch=json.loads(regular("launch.json",1024*1024).read_text(encoding="utf-8"))
    exited=json.loads(regular("exit.json",1024*1024).read_text(encoding="utf-8"))
    selection=launch.get("selection",{});pid=launch.get("pid");slot=run/V2_SLOT_NAME
    require(type(pid) is int and pid>0 and launch.get("status")=="process_spawned_unverified"
            and exited.get("status")=="process_exited" and exited.get("exit_code")==0 and exited.get("pid")==pid
            and exited.get("selection")==selection and launch.get("native_gameplay_proof") is False
            and launch.get("stdout")==str(run/"native.log") and launch.get("stderr")==str(run/"native-err.log"),
            "Cold proof requires exact observed successful original creation launch/exit receipts")
    expected={"generation":"v2","planet_size":size,"rev":rev,"exe_sha256":exe_hash,"asset_stage_rev":FINAL_ART_STAGE_REV,
              "asset_manifest_sha256":FINAL_ART_MANIFEST_SHA,"test_budget":True,"slot":str(slot),
              "station_qa":True,"station_autoproof":True,"station_final_art_stage":True,"station_save_create":True,
              "canonical_release_approved":False}
    require(all(selection.get(k)==v for k,v in expected.items()) and not selection.get("station_final_art_preview")
            and not selection.get("station_save_restore") and not selection.get("station_full_stage") and not selection.get("station_art_stage"),
            "Cold proof refuses different source, EXE, original stage, world size, role, or non-creation/user preview slot")
    text=regular("native.log",16*1024*1024).read_text(encoding="utf-8")
    matches=re.findall(r"^WORLD_STATION_SAVE_PROOF CREATE_PASS scope=fresh_save_leave_no_heat size=(small|medium|large) seed=(\d+) profile=([0-9a-f]{16}) source=0 area_bits=0000000000000000 balance_bits=([0-9a-f]{16}) checkpoint_sha256=([0-9a-f]{64}) snapshot_sha256=([0-9a-f]{64}) actual_save_receipts=2 heat_verified=false paid_fleet_verified=false$",text,re.M)
    require(len(matches)==1 and matches[0][0]==size,"Missing exact actual native fresh Save/Leave proof result")
    _,_,profile,balance_bits,checkpoint,snapshot=matches[0]
    balance=struct.unpack(">d",bytes.fromhex(balance_bits))[0]
    require(math.isfinite(balance) and balance>=0.,"Invalid actual proof wallet bits")
    cents=int(math.floor(balance*100.+0.5))
    def native_slot_matches(value):
        # Rust Windows canonicalize emits the explicit Win32 device prefix;
        # accept only that spelling of the same absolute private slot, not
        # a symlink/relative/foreign path or general alternate file.
        if not isinstance(value,str):return False
        if os.name=="nt" and value.startswith("\\\\?\\") and re.match(r"^[A-Za-z]:\\",value[4:]):
            value=value[4:]
        return Path(value)==slot
    events=[json.loads(line[len("WORLD_STATION_QA "):]) for line in text.splitlines() if line.startswith("WORLD_STATION_QA ")]
    saves=[e for e in events if e.get("event")=="save"]
    require(len(saves)==2 and all(e.get("pid")==pid and e.get("generation")==2 and e.get("world")==profile
                and e.get("stage")==0 and native_slot_matches(e.get("slot")) and e.get("owned")==[] and e.get("balance_cents")==cents
                and type(e.get("seq")) is int and e["seq"]>0 for e in saves)
            and saves[0]["seq"]<saves[1]["seq"] and saves[-1].get("checkpoint_sha256")==checkpoint
            and not any(e.get("event") in {"station_paid","vehicle_paid"} for e in events),
            "Original actual two native save receipts do not match the same base Solo private checkpoint")
    require(sha(regular(V2_SLOT_NAME,64*1024*1024))==checkpoint and sha(regular(SAVE_SNAPSHOT_NAME,16*1024*1024))==snapshot,
            "Actual original private checkpoint or diagnostic snapshot bytes changed")
    return checkpoint,snapshot


def launch_native(exe: Path, run: Path, env: dict[str, str], wait: bool, selected: dict | None = None) -> int:
    # Parent was validated by the same native user-home rule as the save. Do
    # not create missing ancestors or overwrite a race-created directory.
    cold=selected is not None and selected.get("station_save_restore") is True
    checked = (proof_restore_run_path if cold else private_run_path)(run, Path(env["FOREST_ASSET_ROOT"]), env)
    require(checked == run, "Private run parent changed after preflight")
    require(selected is not None or env.get(ART_FLAG) != "1" and env.get(FINAL_ART_FLAG) != "1" and not any(k.upper()==ADAPTIVE_SNOW_FLAG for k in env), "Native-only art/adaptive stage needs exact preflight selection")
    if selected is not None:
        require(selected.get("generation") in {"v1", "v2"}, "Invalid native generation selection")
        generation_v2 = selected["generation"] == "v2"
        slot = run / slot_name(generation_v2)
        full_stage = selected.get("station_full_stage", False)
        art_stage = selected.get("station_art_stage", False)
        final_art_stage = selected.get("station_final_art_stage", False)
        final_art_preview = selected.get("station_final_art_preview", False)
        adaptive_snow = selected.get("adaptive_snow", False)
        require(type(adaptive_snow) is bool and (not adaptive_snow or final_art_preview is True and selected.get("planet_size") == "medium" and generation_v2 and selected.get("test_budget") is True and not wait),
                "Adaptive snow requires explicit Medium V2 interactive final-art QA with dedicated 500k")
        require(all(type(v) is bool for v in (full_stage,art_stage,final_art_stage,final_art_preview)) and sum((full_stage,art_stage,final_art_stage,final_art_preview)) <= 1,
                "Invalid or competing Station stage selection")
        stage_rev = FINAL_ART_STAGE_REV if final_art_stage or final_art_preview else ART_STAGE_REV if art_stage else FULL_STAGE_REV if full_stage else REV
        require(Path(selected["slot"]) == slot and selected["asset_stage_rev"] == stage_rev,
                "Native private slot or original stage revision changed after preflight")
        require(sha(Path(env["FOREST_ASSET_ROOT"]) / MANIFEST) == selected["asset_manifest_sha256"],
                "Original stage manifest changed after preflight")
        station_qa = selected.get("station_qa", False)
        require(type(station_qa) is bool, "Invalid native Station QA selection")
        station_autoproof = selected.get("station_autoproof", False)
        require(type(station_autoproof) is bool and (not station_autoproof or selected.get("test_budget") is True and wait),
                "Native startup proof requires exact dedicated 500k test stage and observed exit")
        require(not station_autoproof or full_stage or art_stage or final_art_stage, "Native startup proof requires complete verified Station stage, not historical 821 rows")
        require(not (art_stage or final_art_stage) or station_autoproof and station_qa and generation_v2 and selected.get("test_budget") is True and wait,
                "Art stage requires explicit native V2 QA autoproof, dedicated 500k, observed exit")
        require(not final_art_preview or generation_v2 and station_qa and not station_autoproof and selected.get("test_budget") is True and not wait,
                "Final art preview requires V2 Solo QA, dedicated 500k, detach, and no autoproof")
        if full_stage:
            require(generation_v2 and station_qa and selected.get("test_budget") is True,
                    "Complete Station stage requires explicit V2 Solo QA and dedicated 500k stage")
            validate_full_stage_pins(Path(env["FOREST_ASSET_ROOT"]))
        if art_stage or final_art_stage or final_art_preview:
            require(selected.get("canonical_release_approved") is False, "Native-only art stage cannot claim canonical release approval")
            art_root = Path(env["FOREST_ASSET_ROOT"])
            art_manifest = preflight_manifest(art_root, stage_rev)
            verify_art_payload(art_root, art_manifest)
        save_create=selected.get("station_save_create",False);save_restore=selected.get("station_save_restore",False)
        require(type(save_create) is bool and type(save_restore) is bool and not(save_create and save_restore),"Invalid save proof mode")
        require(not(save_create or save_restore) or final_art_stage and station_autoproof and wait,"Save proof requires observed final-stage autoproof")
        checkpoint=snapshot=None
        if save_restore:
            checkpoint,snapshot=proof_restore_receipts(run,selected["planet_size"],selected["rev"],selected["exe_sha256"])
            require(checkpoint==selected.get("checkpoint_sha256") and snapshot==selected.get("snapshot_sha256"),"Cold original SHA pins changed after preflight")
        expected = selected_environment(Path(env["FOREST_ASSET_ROOT"]), slot, selected["planet_size"], generation_v2, station_qa, station_autoproof, art_stage, final_art_stage, final_art_preview,save_create,save_restore,checkpoint,snapshot,adaptive_snow,selected.get("test_budget",False))
        require({k: v for k, v in env.items() if k.upper().startswith("FOREST_")} == expected,
                "Native role/environment/private slot changed after exact preflight")
        require(selected["rev"] != REV and selected["exe_sha256"] != EXE_HASH if generation_v2
                else selected["rev"] == REV and selected["exe_sha256"] == EXE_HASH,
                "Native generation or executable proof changed after preflight")
        require(sha(exe) == selected["exe_sha256"], "Native executable changed after preflight")
    if not cold:
        run.mkdir(exist_ok=False)
    require(run.resolve(strict=True) == run, "New private run directory redirected")
    # A separate Windows process group prevents interrupting this wrapper
    # from automatically delivering CTRL-C to the user's game. No kill/abort.
    creation = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) if os.name == "nt" else 0
    prefix="restore-" if cold else ""
    with (run / (prefix+"native.log")).open("xb") as stdout, (run / (prefix+"native-err.log")).open("xb") as stderr:
        proc = subprocess.Popen([str(exe)], cwd=run, env=env, stdout=stdout, stderr=stderr,
                                creationflags=creation)
        status = {"status": "process_spawned_unverified", "pid": proc.pid,
                  "native_gameplay_proof": False, "window_ready_verified": False,
                  "stdout": str(run / (prefix+"native.log")), "stderr": str(run / (prefix+"native-err.log"))}
        if selected is not None:
            status["selection"] = selected
        with (run / (prefix+"launch.json")).open("x", encoding="utf-8") as f:
            json.dump(status, f, indent=2)
        print(json.dumps(status, indent=2), flush=True)
        if not wait:
            print("Detached; process/window/game readiness and eventual exit are not verified.", flush=True)
            return 0
        try:
            code = proc.wait()
        except KeyboardInterrupt:
            print(f"Stopped observing PID={proc.pid}; the launcher did not terminate the child.", flush=True)
            return 130
    result = {**status, "status": "process_exited", "exit_code": code}
    with (run / (prefix+"exit.json")).open("x", encoding="utf-8") as f:
        json.dump(result, f, indent=2)
    print(json.dumps(result, indent=2), flush=True)
    return code


def budget_bytes(original: bytes) -> bytes:
    # One intentional frozen local-test financial term; no physics or asset
    # modifications. Preserve every byte outside the selected numeric literal.
    out, n = re.subn(rb"(?m)^(startgeld\s*=\s*)0\.01(?=\s+\#)", rb"\g<1>500000.0", original)
    require(n == 1, "Expected one original 0.01 starting-balance term")
    a, b = tomllib.loads(original.decode()), tomllib.loads(out.decode())
    require(a["wirtschaft"]["startgeld"] == 0.01, "Original starting balance differs")
    a["wirtschaft"]["startgeld"] = 500000.0
    require(a == b, "Budget stage must differ only in starting balance")
    return out


def safe_path(root: Path, text: str) -> Path:
    rel = PurePosixPath(text)
    require(not rel.is_absolute() and rel.as_posix() == text and ".." not in rel.parts
            and "\\" not in text and ":" not in text, f"Invalid runtime asset path {text!r}")
    path = root.joinpath(*rel.parts)
    require(path.is_file() and path.resolve() == path, f"Missing or redirected asset {text}")
    return path


def validate_full_stage_pins(root: Path) -> None:
    for rel, expected in ((MANIFEST.as_posix(), FULL_MANIFEST_SHA),
                          ("balancing.toml", FULL_BALANCE_SHA), (BUDGET_PROOF, FULL_BUDGET_SHA)):
        require(sha(safe_path(root, rel)) == expected, f"Complete Station stage measured pin mismatch: {rel}")


def stage_counts(stage_rev: str) -> tuple[int, int, int] | None:
    if stage_rev == FULL_STAGE_REV:
        return FULL_ROWS, FULL_SOURCE_ROWS, FULL_ALIAS_ROWS
    if stage_rev in {ART_STAGE_REV, FINAL_ART_STAGE_REV}:
        return ART_ROWS, ART_SOURCE_ROWS, ART_ALIAS_ROWS
    return None


def art_pins(stage_rev: str) -> tuple[str, str, str, str, int, str]:
    if stage_rev == ART_STAGE_REV:
        return ART_MANIFEST_SHA, ART_BALANCE_SHA, ART_BUDGET_SHA, ART_SHA, ART_BYTES, ART_BLOB
    require(stage_rev == FINAL_ART_STAGE_REV,"Unknown explicit artwork stage")
    return FINAL_ART_MANIFEST_SHA, FINAL_ART_BALANCE_SHA, FINAL_ART_BUDGET_SHA, FINAL_ART_SHA, FINAL_ART_BYTES, FINAL_ART_BLOB


def validate_art_stage_pins(root: Path, stage_rev: str = ART_STAGE_REV) -> None:
    manifest_sha,balance_sha,budget_sha,glb_sha,glb_bytes,_ = art_pins(stage_rev)
    for rel, expected in ((MANIFEST.as_posix(), manifest_sha), ("balancing.toml", balance_sha),
                          (BUDGET_PROOF, budget_sha), (ART_PATH, glb_sha)):
        require(sha(safe_path(root, rel)) == expected,
                f"Native-only Station art stage measured pin mismatch: {rel}")
    require(safe_path(root, ART_PATH).stat().st_size == glb_bytes, "Original Winterwald byte length differs")


def verify_art_inventory(root: Path, m: dict) -> None:
    expected = {row["path"] for row in m["files"].values()} | {MANIFEST.as_posix(), BUDGET_PROOF}
    expected_dirs = {p.as_posix() for x in expected for p in PurePosixPath(x).parents if p != PurePosixPath(".")}
    entries = list(root.rglob("*"))
    require(all(p.resolve() == p and not p.is_symlink() and (p.is_file() or p.is_dir()) for p in entries),
            "Native-only Station art stage contains redirected or nonregular path")
    actual = {p.relative_to(root).as_posix() for p in entries if p.is_file()}
    actual_dirs = {p.relative_to(root).as_posix() for p in entries if p.is_dir()}
    require(len(expected) == ART_ROWS + 2 and actual == expected and actual_dirs == expected_dirs,
            "Native-only Station art stage has missing or unverified extra files/directories")


def verify_art_payload(root: Path, m: dict) -> None:
    # Recheck entire exact closed payload just before native launch; the only
    # intentional mutable source is already individually pinned 500k balance.
    validate_art_stage_pins(root, m.get("source_commit"))
    verify_art_inventory(root, m)
    for source, row in m["files"].items():
        if source != "assets/balancing.toml":
            path = safe_path(root, row["path"])
            require(path.stat().st_size == row["bytes"] and sha(path) == row["sha256"], f"Test stage drift: {row['path']}")


def preflight_manifest(root: Path, stage_rev: str = REV) -> dict:
    path = safe_path(root, MANIFEST.as_posix())
    require(path.stat().st_size <= 100 * 1024 * 1024, "Manifest exceeds bounded size")
    m = json.loads(path.read_text(encoding="utf-8"))
    require(stage_rev in {REV, FULL_STAGE_REV, ART_STAGE_REV, FINAL_ART_STAGE_REV} and m.get("source_commit") == stage_rev,
            f"Stage source is {m.get('source_commit')}, needs {stage_rev}")
    counts = stage_counts(stage_rev)
    if counts is not None:
        if stage_rev == FULL_STAGE_REV:
            validate_full_stage_pins(root)
        else:
            validate_art_stage_pins(root, stage_rev)
        rows = m["files"]
        require(len(rows) == counts[0] and sum(row.get("source_commit") is None for row in rows.values()) == counts[1]
                and sum(row.get("source_commit") == TREE for row in rows.values()) == counts[2],
                f"Complete Station stage does not contain exact {counts[1]} current +{counts[2]} immutable aliases")
        if stage_rev in {ART_STAGE_REV, FINAL_ART_STAGE_REV}:
            extra = m.get("native_qa_extension", {})
            require(extra == {"profile": ART_PROFILE, "canonical_base_rows": FULL_ROWS,
                              "canonical_release_approved": False, "added_original_source": ART_SOURCE},
                    "Art stage is not exact native QA-only extension provenance")
            row = rows.get(ART_SOURCE, {})
            _,_,_,glb_sha,glb_bytes,glb_blob=art_pins(stage_rev)
            require(row.get("path") == ART_PATH and row.get("bytes") == glb_bytes and row.get("sha256") == glb_sha
                    and row.get("git_blob") == glb_blob and row.get("source_commit") is None,
                    "Art stage original Winterwald Git source row differs")
    require(m.get("nature_profile") == "owner-hd-candidate" and m.get("tree_source_commit") == TREE,
            "Current exact original HD vegetation bank is required")
    require(m.get("generator_profile") == "forest-stationary-gas-electric-v1", "Original generator profile missing")
    return m


def canonical_verify(repo: Path, root: Path) -> dict:
    verifier = repo / "tools/forest_candidate_assets.py"
    require(verifier.is_file(), "Full repo tools/forest_candidate_assets.py required")
    cmd = [sys.executable, "-B", str(verifier), "--repo", str(repo), "--source-commit", REV,
           "--manifest", str(root / MANIFEST), "--owner-trees", "--release-contract", CONTRACT]
    result = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
    require(result.returncode == 0, "Canonical generator-stage verifier failed:\n" +
            (result.stdout + result.stderr).decode(errors="replace")[-4000:])
    report = json.loads(result.stdout)
    require(report.get("status") == "assets_verified_only" and report.get("manifest_sha256") == sha(root / MANIFEST),
            "Unexpected canonical verifier result")
    return report


def check_budget(root: Path, repo: Path, m: dict, original: bytes, stage_rev: str = REV) -> None:
    proof = json.loads(safe_path(root, BUDGET_PROOF).read_text(encoding="utf-8"))
    require("500k" in root.name.lower() and proof == budget_proof(root, original, stage_rev), "500k test proof invalid")
    count = 0
    for source, row in m["files"].items():
        path = safe_path(root, row["path"])
        if source == "assets/balancing.toml":
            require(path.read_bytes() == budget_bytes(original), "Budget does not match exact test substitution")
            count += 1
        else:
            require(path.stat().st_size == row["bytes"] and sha(path) == row["sha256"], f"Test stage drift: {row['path']}")
    require(count == 1, "No unique original balancing file in manifest")
    counts = stage_counts(stage_rev)
    if stage_rev in {ART_STAGE_REV, FINAL_ART_STAGE_REV}:
        verify_art_inventory(root, m)
    elif counts is not None:
        expected = {row["path"] for row in m["files"].values()} | {MANIFEST.as_posix(), BUDGET_PROOF}
        actual = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
        require(len(expected) == counts[0] + 2 and actual == expected,
                "Complete Station stage has missing or unverified extra files")


def budget_proof(root: Path, original: bytes, stage_rev: str = REV) -> dict:
    return {"rev": stage_rev, "manifest_sha256": sha(root / MANIFEST),
            "original_sha256": hashlib.sha256(original).hexdigest(),
            "test_sha256": hashlib.sha256(budget_bytes(original)).hexdigest(), "startgeld": 500000.0}


def optical_audit(repo: Path, rev: str = REV) -> list[str]:
    # Exact same normalized FNV-1a as the native far-peer optional reader.
    base = PurePosixPath("src/forest_planet")
    recipe = git(repo, "show", f"{rev}:{base}/global_peer_open_ground.rs").decode()
    rows = re.findall(r'\("([^\"]+)",include_bytes!\("([^\"]+)"\),0x([0-9a-f]+)\)', recipe)
    require(len(rows) == 19, "Unexpected native optical recipe audit closure")
    bad = []
    import posixpath
    for name, file, expected in rows:
        path = posixpath.normpath(str(base / file))
        h = 0xcbf29ce484222325
        for byte in git(repo, "show", f"{rev}:{path}").replace(b"\r\n", b"\n"):
            h = ((h ^ byte) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
        if h != int(expected, 16):
            bad.append(f"{name}: expected={expected} actual={h:016x}")
    return bad


def verify_adaptive_snow_source(repo: Path, reviewed_rev: str) -> None:
    source = git(repo, "show", reviewed_rev + ":src/forest_planet/global_frost_render.rs")
    require(b'var_os("FOREST_SNOW_INTERIOR")' in source and
            b'Some(v) if v == "adaptive-grid-8" =>' in source and
            b'COARSE_VISUAL_TOLERANCE' in source and
            b'FOREST_SNOW_INTERIOR_MODE adaptive-grid-8 real visual raster' in source,
            "Reviewed source has no actual adaptive-grid-8 snow visual mode")


def build_pin(repo: Path, exe: Path, generation_v2: bool, reviewed_rev: str | None, measured_hash: str | None) -> tuple[str, str]:
    if not generation_v2:
        require(reviewed_rev is None and measured_hash is None, "V2 build pins require explicit --generation-v2")
        require(git(repo, "rev-parse", REV).decode().strip() == REV, "Pinned source unavailable")
        require(exe.is_file() and sha(exe) == EXE_HASH, "Executable differs from 7613b688 measured build")
        return REV, EXE_HASH
    require(bool(reviewed_rev and re.fullmatch(r"[0-9a-f]{40}", reviewed_rev))
            and bool(measured_hash and re.fullmatch(r"[0-9a-fA-F]{64}", measured_hash)),
            "V2 requires explicit full reviewed build revision and measured new executable SHA256")
    assert reviewed_rev is not None and measured_hash is not None
    measured_hash = measured_hash.lower()
    require(reviewed_rev != REV and measured_hash != EXE_HASH, "The old measured V1 executable cannot launch V2")
    require(git(repo, "rev-parse", "--verify", reviewed_rev + "^{commit}").decode().strip() == reviewed_rev,
            "Reviewed V2 build commit unavailable")
    require(subprocess.run(["git", "-C", str(repo), "merge-base", "--is-ancestor", REV, reviewed_rev],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0,
            "Reviewed V2 build does not preserve the original integrated asset baseline")
    central = git(repo,"show",reviewed_rev + ":examples/forest_planet_global_play.rs")
    fieldbook = git(repo,"show",reviewed_rev + ":examples/support/forest_fieldbook_session.rs")
    require(b"FOREST_PLANET_GENERATION_V2" in central and b"with_curated_layout" in central and V2_SLOT_KEY.encode() in fieldbook,
            "Reviewed source has no actual V2 native opt-in/private slot")
    require(exe.is_file() and sha(exe) == measured_hash, "V2 executable differs from measured reviewed build")
    return reviewed_rev, measured_hash


def v2_stage_compatibility(repo: Path, reviewed_rev: str, manifest: dict) -> int:
    # Existing stage is exactly the original verified 7613b688 package, not
    # a fabricated manifest for the new build. All declared non-aliased
    # payloads must still be identical in the reviewed V2 tree; original HD
    # aliases remain explicitly pinned to their historical source commits.
    def tree_at(rev):
        result = {}
        for row in git(repo, "ls-tree", "-r", "-z", rev).split(b"\0"):
            if row:
                meta, path = row.split(b"\t", 1)
                result[path.decode()] = meta.split()[2].decode()
        return result
    tree = tree_at(reviewed_rev)
    counts = stage_counts(manifest.get("source_commit"))
    aliases = tree_at(TREE) if counts is not None else {}
    checked = alias_checked = 0
    for source, row in manifest["files"].items():
        if row.get("source_commit") is not None:
            require(row["source_commit"] == TREE, f"Unexpected explicit HD source pin: {source}")
            if counts is not None:
                require(aliases.get(row.get("source_path")) == row["git_blob"],
                        f"Complete Station stage alias differs from actual immutable Git source: {source}")
                alias_checked += 1
            continue
        require(tree.get(source) == row["git_blob"], f"Reviewed V2 build differs from verified runtime asset: {source}")
        checked += 1
    require(checked > 0, "Empty original runtime input closure")
    if counts is not None:
        require(checked == counts[1] and alias_checked == counts[2],
                f"Complete Stage actual Git closure must prove {counts[1]} current and {counts[2]} original alias rows")
    return checked


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", type=Path, required=True, help="Full checkout with asset verifier tools")
    ap.add_argument("--exe", type=Path, required=True)
    ap.add_argument("--assets", type=Path, required=True)
    ap.add_argument("--run-dir", type=Path, required=True, help="New run/save/log folder inside current user home; parent must exist")
    ap.add_argument("--size", choices=("small", "medium", "large"), default="small")
    ap.add_argument("--generation-v2", action="store_true", help="Explicit curated QA local Solo only, never V1 by fallback")
    ap.add_argument("--station-qa", action="store_true", help="Opt-in actual native Station/Fleet evidence hooks; V2 Solo only")
    ap.add_argument("--station-full-stage", action="store_true", help="Select exact independently verified caf14a85 complete 984-row 500k Station stage")
    ap.add_argument("--station-art-stage", action="store_true", help="Select exact native QA-only 985-row original Winterwald art stage, not a release approval")
    ap.add_argument("--station-final-art-stage", action="store_true", help="Select final user-approved dbcee original artwork in separately verified native QA-only stage")
    ap.add_argument("--station-final-art-preview", action="store_true", help="Interactive local final artwork QA preview; verified stage, detach, no autoproof/auto-exit")
    ap.add_argument("--station-save-create", action="store_true", help="Actual fresh Solo Save/Leave proof, no heat/purchases")
    ap.add_argument("--station-save-restore", action="store_true", help="Actual cold Continue of exact prior save-proof slot only")
    ap.add_argument("--station-autoproof", action="store_true", help="Actual native fresh V2 Solo startup proof only; requires QA, prepared 500k stage, observed exit")
    ap.add_argument("--v2-build-rev", help="Full reviewed V2 integrated source commit")
    ap.add_argument("--v2-exe-sha256", help="Measured SHA256 of the actual new V2 native executable")
    ap.add_argument("--adaptive-snow", action="store_true", help="Opt-in reviewed adaptive-grid-8 interior visual geometry; Medium interactive V2 final-art QA only, not a release approval")
    ap.add_argument("--budget500k", action="store_true", help="Use explicitly prepared isolated 500k test stage")
    ap.add_argument("--prepare-budget", action="store_true", help="Verify then change only a dedicated new stage whose name contains 500k")
    ap.add_argument("--launch", action="store_true", help="Start exactly one real native local Solo candidate after preflight")
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--wait", dest="wait", action="store_true", default=True, help="Observe native process until exit; write exit.json (default)")
    mode.add_argument("--detach", dest="wait", action="store_false", help="Spawn only; window/game readiness and eventual exit not verified")
    args = ap.parse_args(argv)
    try:
        require(not args.adaptive_snow or args.size == "medium" and args.generation_v2 and args.station_qa and args.station_final_art_preview and args.budget500k and not args.station_autoproof and not args.wait and not args.prepare_budget and not args.station_save_create and not args.station_save_restore,
                "Adaptive snow requires explicit Medium V2 interactive final-art QA with dedicated 500k")
        require(not (args.station_save_create and args.station_save_restore),"Fresh and cold save proof modes are mutually exclusive")
        require(not(args.station_save_create or args.station_save_restore) or args.station_final_art_stage and args.station_autoproof and args.station_qa and args.generation_v2 and args.budget500k and args.wait and not args.prepare_budget,
                "Save proof requires observed exact final-art V2 Solo QA autoproof")
        require(not args.station_qa or args.generation_v2, "Station QA requires explicit V2 Solo")
        require(not args.station_full_stage or args.station_qa and args.generation_v2 and args.budget500k and not args.prepare_budget,
                "Complete Station stage requires explicit V2 Solo QA, already verified 500k balance")
        require(sum((args.station_full_stage,args.station_art_stage,args.station_final_art_stage,args.station_final_art_preview)) <= 1, "Station full and art stage options are mutually exclusive")
        require(not args.station_final_art_preview or args.station_qa and args.generation_v2 and args.budget500k and not args.station_autoproof and not args.wait and not args.prepare_budget,
                "Final art preview requires explicit V2 Solo QA, prepared 500k, --detach, and no autoproof")
        require(not (args.station_art_stage or args.station_final_art_stage) or args.station_autoproof and args.station_qa and args.generation_v2 and args.budget500k and args.wait and not args.prepare_budget,
                "Native-only art stage requires explicit Station autoproof QA V2 Solo, prepared 500k, and --wait")
        require(not args.station_autoproof or (args.station_full_stage or args.station_art_stage or args.station_final_art_stage) and args.station_qa and args.generation_v2 and args.budget500k and args.wait and not args.prepare_budget,
                "Native startup proof requires explicit Station QA V2 Solo, complete verified 500k stage, and --wait")
        repo, exe, root = [p.resolve() for p in (args.repo, args.exe, args.assets)]
        rev, exe_hash = build_pin(repo, exe, args.generation_v2, args.v2_build_rev, args.v2_exe_sha256)
        if args.adaptive_snow:
            verify_adaptive_snow_source(repo, rev)
        stage_rev = FINAL_ART_STAGE_REV if args.station_final_art_stage or args.station_final_art_preview else ART_STAGE_REV if args.station_art_stage else FULL_STAGE_REV if args.station_full_stage else REV
        if args.station_full_stage or args.station_art_stage or args.station_final_art_stage or args.station_final_art_preview:
            require(subprocess.run(["git","-C",str(repo),"merge-base","--is-ancestor",stage_rev,rev],
                                   stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode == 0,
                    "Reviewed V2 build does not preserve selected exact complete stage source")
        if args.station_qa:
            helper = git(repo, "show", rev + ":examples/support/forest_session_station_qa.rs")
            require(b"FOREST_STATION_NATIVE_QA" in helper and b"WORLD_STATION_QA" in helper,
                    "Reviewed V2 source has no actual Station QA event hooks")
        if args.station_autoproof or args.station_final_art_preview:
            helper = git(repo, "show", rev + ":examples/support/forest_session_station_autoproof.rs")
            require(b"FOREST_STATION_NATIVE_AUTOPROOF" in helper and b"WORLD_STATION_AUTOPROOF PASS" in helper
                    and b"0x94c85a5734d60a6b" in helper and b"0xb4a47bb34f60805c" in helper,
                    "Reviewed V2 source has no actual complete-stage native startup proof driver")
            if args.station_art_stage:
                require(ART_FLAG.encode() in helper and ART_MANIFEST_FNV.encode() in helper
                        and ART_BUDGET_FNV.encode() in helper and ART_GLB_FNV.encode() in helper,
                        "Reviewed V2 source has no exact native-only Winterwald art-stage proof driver")
            if args.station_final_art_stage or args.station_final_art_preview:
                require(FINAL_ART_FLAG.encode() in helper and FINAL_ART_MANIFEST_FNV.encode() in helper and FINAL_ART_BUDGET_FNV.encode() in helper and FINAL_ART_GLB_FNV.encode() in helper,
                        "Reviewed V2 source has no exact final native-only artwork proof driver")
        if args.station_save_create or args.station_save_restore:
            require(SAVE_CREATE_FLAG.encode() in helper and SAVE_RESTORE_FLAG.encode() in helper
                    and b"WORLD_STATION_SAVE_PROOF CREATE_PASS" in helper and b"WORLD_STATION_SAVE_PROOF RESTORE_PASS" in helper,
                    "Reviewed source has no actual fresh Save/Leave and cold Continue proof driver")
        run = (proof_restore_run_path if args.station_save_restore else private_run_path)(args.run_dir, root)
        checkpoint,snapshot=proof_restore_receipts(run,args.size,rev,exe_hash) if args.station_save_restore else (None,None)
        env = frozen_env(dict(os.environ), root, run / slot_name(args.generation_v2), args.size, args.generation_v2, args.station_qa, args.station_autoproof, args.station_art_stage, args.station_final_art_stage, args.station_final_art_preview,args.station_save_create,args.station_save_restore,checkpoint,snapshot,args.adaptive_snow,args.budget500k)
        bad = optical_audit(repo, rev)
        print(json.dumps({"native_optical_remote_v16_eligible": not bad, "optical_mismatches": bad,
                          "local_solo_optical_dependency": False}, indent=2), flush=True)
        m = preflight_manifest(root, stage_rev)
        compatible = v2_stage_compatibility(repo, rev, m) if args.generation_v2 else None
        counts = stage_counts(stage_rev)
        if counts is not None:
            require(compatible == counts[1], "Complete Station stage source closure differs from actual reviewed build")
        original = git(repo, "show", stage_rev + ":assets/balancing.toml")
        if args.prepare_budget:
            require(args.budget500k and not args.launch and "500k" in root.name.lower(),
                    "Budget preparation requires --budget500k, a dedicated 500k stage, and no --launch")
            require(not (root / BUDGET_PROOF).exists(), "Budget stage already prepared; no overwrite")
            canonical_verify(repo, root)
            balance = safe_path(root, "balancing.toml")
            require(balance.read_bytes() == original and balance.stat().st_nlink == 1, "Need isolated unmodified balance file")
            tmp = root / ".fleet-500k-balancing.tmp"
            with tmp.open("xb") as f:
                f.write(budget_bytes(original))
            os.replace(tmp, balance)
            with (root / BUDGET_PROOF).open("x", encoding="utf-8") as f:
                json.dump(budget_proof(root, original), f, indent=2)
        if args.budget500k:
            check_budget(root, repo, m, original, stage_rev)
        else:
            canonical_verify(repo, root)
            require((root / "balancing.toml").read_bytes() == original, "Production balancing changed")
        selected = {"generation": "v2" if args.generation_v2 else "v1", "planet_size": args.size,
                    "rev": rev, "exe_sha256": exe_hash, "asset_stage_rev": stage_rev,
                    "asset_manifest_sha256": sha(root / MANIFEST), "test_budget": args.budget500k,
                    "slot": str(run / slot_name(args.generation_v2)), "v2_matching_stage_source_rows": compatible}
        if args.generation_v2:
            selected["station_qa"] = args.station_qa
            selected["station_autoproof"] = args.station_autoproof
            selected["station_full_stage"] = args.station_full_stage
            if args.station_art_stage:
                selected["station_art_stage"] = True
                selected["canonical_release_approved"] = False
            if args.station_final_art_stage:
                selected["station_final_art_stage"] = True
                selected["canonical_release_approved"] = False
            if args.station_final_art_preview:
                selected["station_final_art_preview"] = True
                selected["canonical_release_approved"] = False
        if args.adaptive_snow:
            selected["adaptive_snow"] = True
        if args.station_save_create:
            selected["station_save_create"]=True
        if args.station_save_restore:
            selected.update(station_save_restore=True,checkpoint_sha256=checkpoint,snapshot_sha256=snapshot)
        print(json.dumps({"status": "preflight_only", **selected,
                          "argv": [str(exe)], "environment": {k: v for k, v in env.items() if k.startswith("FOREST_")},
                          "native_gameplay_proof": False}, indent=2), flush=True)
        if args.launch:
            return launch_native(exe, run, env, args.wait, selected)
        return 0
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        print(f"FLEET PREFLIGHT BLOCKED: {exc}", file=sys.stderr, flush=True)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
