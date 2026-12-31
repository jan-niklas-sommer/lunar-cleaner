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
                         station_autoproof: bool = False) -> dict[str, str]:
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
        elif key in V2_INCOMPATIBLE or key in {"FOREST_STATION_NATIVE_QA", "FOREST_STATION_NATIVE_AUTOPROOF"}:
            require(value == "0", f"Incompatible V2 local Solo role/proof: {key}")


def frozen_env(prior: dict[str, str], root: Path, slot: Path, size: str, generation_v2: bool = False, station_qa: bool = False, station_autoproof: bool = False) -> dict[str, str]:
    # Windows env keys are case-insensitive. Existing V1 keeps its exact
    # isolated defaults. V2 additionally rejects protected inherited roles.
    selected = selected_environment(root, slot, size, generation_v2, station_qa, station_autoproof)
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


def launch_native(exe: Path, run: Path, env: dict[str, str], wait: bool, selected: dict | None = None) -> int:
    # Parent was validated by the same native user-home rule as the save. Do
    # not create missing ancestors or overwrite a race-created directory.
    checked = private_run_path(run, Path(env["FOREST_ASSET_ROOT"]), env)
    require(checked == run, "Private run parent changed after preflight")
    if selected is not None:
        require(selected.get("generation") in {"v1", "v2"}, "Invalid native generation selection")
        generation_v2 = selected["generation"] == "v2"
        slot = run / slot_name(generation_v2)
        full_stage = selected.get("station_full_stage", False)
        require(type(full_stage) is bool, "Invalid full Station stage selection")
        stage_rev = FULL_STAGE_REV if full_stage else REV
        require(Path(selected["slot"]) == slot and selected["asset_stage_rev"] == stage_rev,
                "Native private slot or original stage revision changed after preflight")
        require(sha(Path(env["FOREST_ASSET_ROOT"]) / MANIFEST) == selected["asset_manifest_sha256"],
                "Original stage manifest changed after preflight")
        station_qa = selected.get("station_qa", False)
        require(type(station_qa) is bool, "Invalid native Station QA selection")
        station_autoproof = selected.get("station_autoproof", False)
        require(type(station_autoproof) is bool and (not station_autoproof or selected.get("test_budget") is True and wait),
                "Native startup proof requires exact dedicated 500k test stage and observed exit")
        require(not station_autoproof or full_stage, "Native startup proof requires complete verified Station stage, not historical 821 rows")
        if full_stage:
            require(generation_v2 and station_qa and selected.get("test_budget") is True,
                    "Complete Station stage requires explicit V2 Solo QA and dedicated 500k stage")
            validate_full_stage_pins(Path(env["FOREST_ASSET_ROOT"]))
        expected = selected_environment(Path(env["FOREST_ASSET_ROOT"]), slot, selected["planet_size"], generation_v2, station_qa, station_autoproof)
        require({k: v for k, v in env.items() if k.upper().startswith("FOREST_")} == expected,
                "Native role/environment/private slot changed after exact preflight")
        require(selected["rev"] != REV and selected["exe_sha256"] != EXE_HASH if generation_v2
                else selected["rev"] == REV and selected["exe_sha256"] == EXE_HASH,
                "Native generation or executable proof changed after preflight")
        require(sha(exe) == selected["exe_sha256"], "Native executable changed after preflight")
    run.mkdir(exist_ok=False)
    require(run.resolve(strict=True) == run, "New private run directory redirected")
    # A separate Windows process group prevents interrupting this wrapper
    # from automatically delivering CTRL-C to the user's game. No kill/abort.
    creation = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) if os.name == "nt" else 0
    with (run / "native.log").open("xb") as stdout, (run / "native-err.log").open("xb") as stderr:
        proc = subprocess.Popen([str(exe)], cwd=run, env=env, stdout=stdout, stderr=stderr,
                                creationflags=creation)
        status = {"status": "process_spawned_unverified", "pid": proc.pid,
                  "native_gameplay_proof": False, "window_ready_verified": False,
                  "stdout": str(run / "native.log"), "stderr": str(run / "native-err.log")}
        if selected is not None:
            status["selection"] = selected
        with (run / "launch.json").open("x", encoding="utf-8") as f:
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
    with (run / "exit.json").open("x", encoding="utf-8") as f:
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


def preflight_manifest(root: Path, stage_rev: str = REV) -> dict:
    path = safe_path(root, MANIFEST.as_posix())
    require(path.stat().st_size <= 100 * 1024 * 1024, "Manifest exceeds bounded size")
    m = json.loads(path.read_text(encoding="utf-8"))
    require(stage_rev in {REV, FULL_STAGE_REV} and m.get("source_commit") == stage_rev,
            f"Stage source is {m.get('source_commit')}, needs {stage_rev}")
    if stage_rev == FULL_STAGE_REV:
        validate_full_stage_pins(root)
        rows = m["files"]
        require(len(rows) == FULL_ROWS and sum(row.get("source_commit") is None for row in rows.values()) == FULL_SOURCE_ROWS
                and sum(row.get("source_commit") == TREE for row in rows.values()) == FULL_ALIAS_ROWS,
                "Complete Station stage does not contain exact 930 current +54 immutable aliases")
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
    if stage_rev == FULL_STAGE_REV:
        expected = {row["path"] for row in m["files"].values()} | {MANIFEST.as_posix(), BUDGET_PROOF}
        actual = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
        require(len(expected) == FULL_ROWS + 2 and actual == expected,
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
    full = manifest.get("source_commit") == FULL_STAGE_REV
    aliases = tree_at(TREE) if full else {}
    checked = alias_checked = 0
    for source, row in manifest["files"].items():
        if row.get("source_commit") is not None:
            require(row["source_commit"] == TREE, f"Unexpected explicit HD source pin: {source}")
            if full:
                require(aliases.get(row.get("source_path")) == row["git_blob"],
                        f"Complete Station stage alias differs from actual immutable Git source: {source}")
                alias_checked += 1
            continue
        require(tree.get(source) == row["git_blob"], f"Reviewed V2 build differs from verified runtime asset: {source}")
        checked += 1
    require(checked > 0, "Empty original runtime input closure")
    if full:
        require(checked == FULL_SOURCE_ROWS and alias_checked == FULL_ALIAS_ROWS,
                "Complete Stage actual Git closure must prove 930 current and 54 original alias rows")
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
    ap.add_argument("--station-autoproof", action="store_true", help="Actual native fresh V2 Solo startup proof only; requires QA, prepared 500k stage, observed exit")
    ap.add_argument("--v2-build-rev", help="Full reviewed V2 integrated source commit")
    ap.add_argument("--v2-exe-sha256", help="Measured SHA256 of the actual new V2 native executable")
    ap.add_argument("--budget500k", action="store_true", help="Use explicitly prepared isolated 500k test stage")
    ap.add_argument("--prepare-budget", action="store_true", help="Verify then change only a dedicated new stage whose name contains 500k")
    ap.add_argument("--launch", action="store_true", help="Start exactly one real native local Solo candidate after preflight")
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--wait", dest="wait", action="store_true", default=True, help="Observe native process until exit; write exit.json (default)")
    mode.add_argument("--detach", dest="wait", action="store_false", help="Spawn only; window/game readiness and eventual exit not verified")
    args = ap.parse_args(argv)
    try:
        require(not args.station_qa or args.generation_v2, "Station QA requires explicit V2 Solo")
        require(not args.station_full_stage or args.station_qa and args.generation_v2 and args.budget500k and not args.prepare_budget,
                "Complete Station stage requires explicit V2 Solo QA, already verified 500k balance")
        require(not args.station_autoproof or args.station_full_stage and args.station_qa and args.generation_v2 and args.budget500k and args.wait and not args.prepare_budget,
                "Native startup proof requires explicit Station QA V2 Solo, complete verified 984-row 500k stage, and --wait")
        repo, exe, root = [p.resolve() for p in (args.repo, args.exe, args.assets)]
        rev, exe_hash = build_pin(repo, exe, args.generation_v2, args.v2_build_rev, args.v2_exe_sha256)
        stage_rev = FULL_STAGE_REV if args.station_full_stage else REV
        if args.station_full_stage:
            require(subprocess.run(["git","-C",str(repo),"merge-base","--is-ancestor",stage_rev,rev],
                                   stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode == 0,
                    "Reviewed V2 build does not preserve exact complete caf14a85 stage source")
        if args.station_qa:
            helper = git(repo, "show", rev + ":examples/support/forest_session_station_qa.rs")
            require(b"FOREST_STATION_NATIVE_QA" in helper and b"WORLD_STATION_QA" in helper,
                    "Reviewed V2 source has no actual Station QA event hooks")
        if args.station_autoproof:
            helper = git(repo, "show", rev + ":examples/support/forest_session_station_autoproof.rs")
            require(b"FOREST_STATION_NATIVE_AUTOPROOF" in helper and b"WORLD_STATION_AUTOPROOF PASS" in helper
                    and b"0x94c85a5734d60a6b" in helper and b"0xb4a47bb34f60805c" in helper,
                    "Reviewed V2 source has no actual complete-stage native startup proof driver")
        run = private_run_path(args.run_dir, root)
        env = frozen_env(dict(os.environ), root, run / slot_name(args.generation_v2), args.size, args.generation_v2, args.station_qa, args.station_autoproof)
        bad = optical_audit(repo, rev)
        print(json.dumps({"native_optical_remote_v16_eligible": not bad, "optical_mismatches": bad,
                          "local_solo_optical_dependency": False}, indent=2), flush=True)
        m = preflight_manifest(root, stage_rev)
        compatible = v2_stage_compatibility(repo, rev, m) if args.generation_v2 else None
        if args.station_full_stage:
            require(compatible == FULL_SOURCE_ROWS, "Complete Station stage source closure differs from actual reviewed build")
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
