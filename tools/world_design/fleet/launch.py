#!/usr/bin/env python3
"""Fail-closed preflight and explicit new local original Fleet Solo launch.

No game/build is started by default. Existing assets and saves are never changed
unless --prepare-budget is explicitly requested for a previously verified 500k
TEST stage. The optional far-remote optical audit is informative, not a local
Solo admission requirement. The executable is the measured 7613b688 build.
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
CONTRACT = "normal-station-hd-tracks-gas-generator"
MANIFEST = Path("forest/asset-manifest.json")
BUDGET_PROOF = ".fleet-500k-preflight.json"
SLOT_NAME = "fleet.forest-globe-paged-extended-solo-checkpoint"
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


def frozen_env(prior: dict[str, str], root: Path, slot: Path, size: str) -> dict[str, str]:
    # Windows env keys are case-insensitive. Do not retain contradictory mode,
    # proof, save, debug, money, network, or benchmark flags from another run.
    result = {k: v for k, v in prior.items() if not k.upper().startswith("FOREST_")}
    result.update({"FOREST_" + flag: "1" for flag in FLAGS})
    result.update(FOREST_ASSET_ROOT=str(root), FOREST_BOOK_PAGED_SOLO_SLOT=str(slot),
                  FOREST_PLANET_SIZE=size, FOREST_SESSION_NETWORK_SCOPE="local")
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


def launch_native(exe: Path, run: Path, env: dict[str, str], wait: bool) -> int:
    # Parent was validated by the same native user-home rule as the save. Do
    # not create missing ancestors or overwrite a race-created directory.
    checked = private_run_path(run, Path(env["FOREST_ASSET_ROOT"]), env)
    require(checked == run, "Private run parent changed after preflight")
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


def preflight_manifest(root: Path) -> dict:
    path = safe_path(root, MANIFEST.as_posix())
    require(path.stat().st_size <= 100 * 1024 * 1024, "Manifest exceeds bounded size")
    m = json.loads(path.read_text(encoding="utf-8"))
    require(m.get("source_commit") == REV, f"Stage source is {m.get('source_commit')}, needs {REV}")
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


def check_budget(root: Path, repo: Path, m: dict, original: bytes) -> None:
    proof = json.loads(safe_path(root, BUDGET_PROOF).read_text(encoding="utf-8"))
    require("500k" in root.name.lower() and proof == budget_proof(root, original), "500k test proof invalid")
    count = 0
    for source, row in m["files"].items():
        path = safe_path(root, row["path"])
        if source == "assets/balancing.toml":
            require(path.read_bytes() == budget_bytes(original), "Budget does not match exact test substitution")
            count += 1
        else:
            require(path.stat().st_size == row["bytes"] and sha(path) == row["sha256"], f"Test stage drift: {row['path']}")
    require(count == 1, "No unique original balancing file in manifest")


def budget_proof(root: Path, original: bytes) -> dict:
    return {"rev": REV, "manifest_sha256": sha(root / MANIFEST),
            "original_sha256": hashlib.sha256(original).hexdigest(),
            "test_sha256": hashlib.sha256(budget_bytes(original)).hexdigest(), "startgeld": 500000.0}


def optical_audit(repo: Path) -> list[str]:
    # Exact same normalized FNV-1a as the native far-peer optional reader.
    base = PurePosixPath("src/forest_planet")
    recipe = git(repo, "show", f"{REV}:{base}/global_peer_open_ground.rs").decode()
    rows = re.findall(r'\("([^\"]+)",include_bytes!\("([^\"]+)"\),0x([0-9a-f]+)\)', recipe)
    require(len(rows) == 19, "Unexpected native optical recipe audit closure")
    bad = []
    import posixpath
    for name, file, expected in rows:
        path = posixpath.normpath(str(base / file))
        h = 0xcbf29ce484222325
        for byte in git(repo, "show", f"{REV}:{path}").replace(b"\r\n", b"\n"):
            h = ((h ^ byte) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
        if h != int(expected, 16):
            bad.append(f"{name}: expected={expected} actual={h:016x}")
    return bad


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", type=Path, required=True, help="Full checkout with asset verifier tools")
    ap.add_argument("--exe", type=Path, required=True)
    ap.add_argument("--assets", type=Path, required=True)
    ap.add_argument("--run-dir", type=Path, required=True, help="New run/save/log folder inside current user home; parent must exist")
    ap.add_argument("--size", choices=("small", "medium", "large"), default="small")
    ap.add_argument("--budget500k", action="store_true", help="Use explicitly prepared isolated 500k test stage")
    ap.add_argument("--prepare-budget", action="store_true", help="Verify then change only a dedicated new stage whose name contains 500k")
    ap.add_argument("--launch", action="store_true", help="Start exactly one real native local Solo candidate after preflight")
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--wait", dest="wait", action="store_true", default=True, help="Observe native process until exit; write exit.json (default)")
    mode.add_argument("--detach", dest="wait", action="store_false", help="Spawn only; window/game readiness and eventual exit not verified")
    args = ap.parse_args(argv)
    try:
        repo, exe, root = [p.resolve() for p in (args.repo, args.exe, args.assets)]
        require(git(repo, "rev-parse", REV).decode().strip() == REV, "Pinned source unavailable")
        require(exe.is_file() and sha(exe) == EXE_HASH, "Executable differs from 7613b688 measured build")
        run = private_run_path(args.run_dir, root)
        bad = optical_audit(repo)
        print(json.dumps({"native_optical_remote_v16_eligible": not bad, "optical_mismatches": bad,
                          "local_solo_optical_dependency": False}, indent=2), flush=True)
        m = preflight_manifest(root)
        original = git(repo, "show", REV + ":assets/balancing.toml")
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
            check_budget(root, repo, m, original)
        else:
            canonical_verify(repo, root)
            require((root / "balancing.toml").read_bytes() == original, "Production balancing changed")
        env = frozen_env(dict(os.environ), root, run / SLOT_NAME, args.size)
        print(json.dumps({"status": "preflight_only", "rev": REV, "exe_sha256": EXE_HASH,
                          "asset_manifest_sha256": sha(root / MANIFEST), "test_budget": args.budget500k,
                          "argv": [str(exe)], "environment": {k: v for k, v in env.items() if k.startswith("FOREST_")},
                          "native_gameplay_proof": False}, indent=2), flush=True)
        if args.launch:
            return launch_native(exe, run, env, args.wait)
        return 0
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        print(f"FLEET PREFLIGHT BLOCKED: {exc}", file=sys.stderr, flush=True)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
