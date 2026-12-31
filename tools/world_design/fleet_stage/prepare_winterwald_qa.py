#!/usr/bin/env python3
"""One exact local QA-only Winterwald extension; never a release package.

The unchanged pinned canonical packager and independent release verifier prove
984 base rows before extension. The ordinary original verifier independently
proves the full 985-row package. The canonical release contract MUST still
reject the extra row until its owner explicitly supports the new asset.
"""
from __future__ import annotations

import argparse
import copy
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import struct
import subprocess
import sys

BASE_ROWS, FULL_ROWS = 984, 985
BASE_BYTES = 515783337
SOURCE = "assets/ui/winterwald.glb"
NATIVE = "src/studio/cozy_menu/loading/planet.rs"
RUNTIME = "ui/winterwald.glb"
MANIFEST = "forest/asset-manifest.json"
MARKER = ".fleet-500k-preflight.json"
CONTRACT = "normal-station-hd-tracks-gas-generator"
PROFILE = "local-native-winterwald-qa-only/1"


@dataclass(frozen=True)
class ArtSource:
    revision: str
    blob: str
    sha: str
    size: int
    bin_size: int
    vertices: int
    indices: int
    vertex_bytes: int
    index_bytes: int


FAA = ArtSource("faa08e4ebec1e8f72ac514c46f0a8de91ffae564",
                "b5304e4cbd055ae51a692171eff5e49163b06a84",
                "e1ab9ff7affd13980a50860f1992be548d7cd258df79ffa78721f55dc8855c57",
                4977952, 4976968, 125461, 366015, 3512908, 1464060)
FINAL = ArtSource("dbcee9e4c3d7445f9a109d4312567e043649a58a",
                  "75e333c2e0b14b6001a6de6f767ea1f35df34964",
                  "6ca7dfb9ed2d47481a8c834c82b997ec21cec754c2f1d77de4790ed175028cc0",
                  7158920, 7157936, 169703, 601563, 4751684, 2406252)
# Exactly two immutable source profiles, never an arbitrary user-supplied rev.
PROFILES = {"faa": FAA, "final-dbcee": FINAL}


def require(condition, msg):
    if not condition:
        raise ValueError(msg)


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fnv(data):
    h = 0xcbf29ce484222325
    for b in data:
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def record(data):
    return {"bytes": len(data), "sha256": sha(data), "fnv64": fnv(data)}


def unique_object(items):
    out = {}
    for key, val in items:
        require(key not in out, f"Duplicate JSON key: {key}")
        out[key] = val
    return out


def load(data):
    return json.loads(data, object_pairs_hook=unique_object)


def dump(obj):
    # Match the unchanged packager's deterministic Windows newline bytes.
    return (json.dumps(obj, indent=2, sort_keys=True) + "\n").replace("\n", os.linesep).encode("utf-8")


def exact_glb_shape(doc, binary_len, art=FAA):
    require(doc.get("asset", {}).get("version") == "2.0" and doc.get("scene") == 0
            and doc.get("scenes") == [{"nodes": [0]}]
            and doc.get("nodes") == [{"name": "Winterwald", "mesh": 0}], "Original Winterwald scene differs")
    require(doc.get("buffers") == [{"byteLength": art.bin_size}] and binary_len == art.bin_size
            and not doc.get("images") and not doc.get("textures") and not doc.get("animations")
            and not doc.get("extensionsRequired"), "Unexpected original Winterwald dependencies")
    require(doc.get("meshes") == [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2}, "indices": 3, "material": 0}]}]
            and len(doc.get("materials", [])) == 1, "Original Winterwald primitive differs")
    accessors = doc.get("accessors", [])
    require(len(accessors) == 4
            and all(a.get("count") == art.vertices and a.get("bufferView") == 0 for a in accessors[:3])
            and [a.get("componentType") for a in accessors[:3]] == [5126, 5126, 5121]
            and [a.get("byteOffset") for a in accessors[:3]] == [0, 12, 24]
            and [a.get("type") for a in accessors[:3]] == ["VEC3", "VEC3", "VEC4"]
            and accessors[2].get("normalized") is True
            and accessors[3] == {"bufferView": 1, "componentType": 5125, "count": art.indices, "type": "SCALAR"}
            and doc.get("bufferViews") == [{"buffer": 0, "byteLength": art.vertex_bytes, "byteStride": 28, "target": 34962},
                                          {"buffer": 0, "byteOffset": art.vertex_bytes, "byteLength": art.index_bytes, "target": 34963}],
            "Original Winterwald indexed vertex/color layout differs")


def exact_glb(data, art=FAA):
    require(len(data) == art.size, "Original Winterwald byte count differs")
    magic, version, length, jsize, kind = struct.unpack_from("<4sIIII", data)
    require((magic, version, length, jsize, kind) == (b"glTF", 2, art.size, 956, 0x4E4F534A), "Original Winterwald header differs")
    doc = load(data[20:20+jsize])
    binary_len, kind = struct.unpack_from("<II", data, 20+jsize)
    require(kind == 0x004E4942 and 28 + jsize + binary_len == len(data), "Original Winterwald BIN closure differs")
    exact_glb_shape(doc, binary_len, art)
    indices = memoryview(data)[28+jsize+art.vertex_bytes:]
    require(max(i[0] for i in struct.iter_unpack("<I", indices)) < art.vertices,
            "Winterwald index outside original vertex range")
    require(sha(data) == art.sha and hashlib.sha1(f"blob {len(data)}\0".encode() + data).hexdigest() == art.blob,
            "Original Winterwald immutable bytes differ")
    return doc


def original_source(repo, art=FAA):
    require(git(repo, "rev-parse", "--verify", art.revision + "^{commit}").decode().strip() == art.revision, "Reviewed exact revision unavailable")
    raw = git(repo, "ls-tree", "-l", "-z", art.revision, "--", SOURCE)
    require(raw.split() == [b"100644", b"blob", art.blob.encode(), str(art.size).encode(), SOURCE.encode() + b"\0"], "Original Winterwald Git source pin differs")
    native = git(repo, "show", f"{art.revision}:{NATIVE}").decode("utf-8-sig")
    require(re.findall(r'\.from_asset\("([^"\r\n]+)"\)', native) == [RUNTIME]
            and re.search(r'GltfAssetLabel::Primitive\s*\{\s*mesh:\s*0,\s*primitive:\s*0,\s*\}', native),
            "Reviewed native Winterwald path/primitive differs")
    data = git(repo, "show", f"{art.revision}:{SOURCE}")
    exact_glb(data, art)
    return data


def extension_manifest(base, art=FAA):
    require(base.get("source_commit") == art.revision and len(base.get("files", {})) == BASE_ROWS
            and base.get("total_bytes") == BASE_BYTES and SOURCE not in base["files"]
            and not any(row["path"].casefold() == RUNTIME for row in base["files"].values())
            and "native_qa_extension" not in base, "Unexpected canonical 984-row base manifest")
    ext = copy.deepcopy(base)
    ext["files"][SOURCE] = {"path": RUNTIME, "git_blob": art.blob, "sha256": art.sha, "bytes": art.size}
    ext["summary"]["glb"] += 1
    ext["total_bytes"] += art.size
    ext["native_qa_extension"] = {"profile": PROFILE, "canonical_base_rows": BASE_ROWS,
                                  "canonical_release_approved": False, "added_original_source": SOURCE}
    return ext


def check_extension(base, ext, art=FAA):
    require(ext == extension_manifest(base, art) and len(ext["files"]) == FULL_ROWS, "Native QA extension differs from unchanged base plus one original row")
    require(sum(row.get("source_commit") is None for row in ext["files"].values()) == 931
            and sum(row.get("source_commit") is not None for row in ext["files"].values()) == 54,
            "Unexpected ordinary/alias row count")


def check_paths(expected, actual):
    require(len(actual) == len(set(p.casefold() for p in actual)) and actual == expected,
            f"Missing or extra QA runtime files: {sorted(expected ^ actual)[:8]}")


def inventory(root):
    actual = set()
    for path in root.rglob("*"):
        require(not path.is_symlink() and not getattr(path.lstat(), "st_file_attributes", 0) & 0x400, "Redirected runtime path")
        if path.is_file():
            actual.add(path.relative_to(root).as_posix())
    return actual


def negative_tests(base, ext, data, expected, actual, art=FAA):
    cases = []
    def reject(name, f):
        try:
            f()
        except (ValueError, KeyError, TypeError, struct.error):
            cases.append(name)
            return
        raise ValueError(f"Negative QA test unexpectedly accepted: {name}")
    for name, change in (
        ("missing-row", lambda x: x["files"].pop(SOURCE)),
        ("extra-row", lambda x: x["files"].update({"assets/ui/extra.glb": x["files"][SOURCE]})),
        ("wrong-source-revision", lambda x: x.update(source_commit="0" * 40)),
        ("wrong-source-blob", lambda x: x["files"][SOURCE].update(git_blob="0" * 40)),
        ("wrong-runtime-alias", lambda x: x["files"][SOURCE].update(path="ui/renamed.glb")),
        ("changed-original-row", lambda x: x["files"]["assets/balancing.toml"].update(bytes=0)),
        ("false-release-claim", lambda x: x["native_qa_extension"].update(canonical_release_approved=True)),
    ):
        bad = copy.deepcopy(ext)
        change(bad)
        reject(name, lambda: check_extension(base, bad, art))
    reject("missing-disk-path", lambda: check_paths(expected, actual - {RUNTIME}))
    reject("extra-disk-path", lambda: check_paths(expected, actual | {"ui/extra.glb"}))
    reject("bad-glb-header", lambda: exact_glb(b"bad!" + data[4:], art))
    reject("bad-glb-payload", lambda: exact_glb(data[:-1] + bytes([data[-1] ^ 1]), art))
    doc = exact_glb(data, art)
    bad = copy.deepcopy(doc)
    bad["buffers"][0]["uri"] = "foreign.bin"
    reject("foreign-glb-dependency", lambda: exact_glb_shape(bad, art.bin_size, art))
    other = FINAL if art == FAA else FAA
    reject("wrong-approved-art-profile", lambda: exact_glb(data, other))
    return cases


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--art-profile", choices=tuple(PROFILES), default="faa", help="Select exact immutable original artwork; FAA historical default, final-dbcee explicitly")
    ap.add_argument("--repo", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--evidence-dir", required=True, type=Path)
    args = ap.parse_args()
    art = PROFILES[args.art_profile]
    rev = art.revision
    repo, out, evidence = (p.resolve() for p in (args.repo, args.out, args.evidence_dir))
    require(not out.exists() and not evidence.exists() and out.parent.is_dir() and evidence.parent.is_dir()
            and "500k" in out.name.lower() and not out.is_relative_to(evidence) and not evidence.is_relative_to(out),
            "Use distinct new QA stage and evidence directories; no overwrite")
    data = original_source(repo, art)
    evidence.mkdir()
    modules = evidence / "exact-tools"
    modules.mkdir()
    for p in git(repo, "ls-tree", "-r", "--name-only", rev, "tools").decode().splitlines():
        src = PurePosixPath(p)
        if src.parent.as_posix() == "tools" and p.startswith("tools/forest_") and p.endswith(".py"):
            (modules / src.name).write_bytes(git(repo, "show", f"{rev}:{p}"))
    (modules / "launch.py").write_bytes(git(repo, "show", f"{rev}:tools/world_design/fleet/launch.py"))
    sys.path.insert(0, str(modules))
    import forest_fleet_assets as fleet
    from forest_evening_package_check import verify_assets, APPROVED_FOLEY_COMMIT, CheckError
    import forest_release_asset_contract as release
    import launch
    base = fleet.base
    base.ROOTS[fleet.FLEET_ROOT] = fleet.FLEET_ROOT.removeprefix("assets/")
    base.EXTRA_FILES |= fleet.FLEET_MODELS | fleet.ENGINE_AUDIO | fleet.TOOL_AUDIO | fleet.FONTS
    base.EXTRA_ROOTS += tuple(sorted(fleet.ENGINE_AUDIO))
    flags = {"owner_trees": True, "fieldbook": True, "weather": True, "gas_generator": True}
    base.stage(repo, rev, out, **flags)
    base.stage(repo, rev, out, True, **flags)
    manifest_path = out / MANIFEST
    baseline = manifest_path.read_bytes()
    baseline_doc = load(baseline)
    ext = extension_manifest(baseline_doc, art)
    (evidence / "canonical-baseline-manifest.json").write_bytes(baseline)
    command = [sys.executable, "-B", str(modules / "forest_candidate_assets.py"), "--repo", str(repo),
               "--source-commit", rev, "--manifest", str(manifest_path), "--owner-trees", "--release-contract", CONTRACT]
    result = subprocess.run(command, capture_output=True, check=False)
    (evidence / "canonical-baseline-report.json").write_bytes(result.stdout + result.stderr)
    require(result.returncode == 0, f"Canonical baseline independent verifier failed: {result.stdout[-3000:]} {result.stderr[-3000:]}")
    proof = load(result.stdout)
    require(proof.get("manifest_sha256") == sha(baseline) and proof.get("status") == "assets_verified_only"
            and proof["explicit_release_asset_contract"]["exact_asset_inventory_verified"] is True
            and proof["explicit_release_asset_contract"]["ordinary_glb_uri_closure_verified"] is True,
            "Missing canonical baseline independent evidence")
    # Append only the one measured original in this private, newly verified base.
    target = out / RUNTIME
    require(not target.exists() and target.parent.is_dir(), "Unexpected competing Winterwald runtime asset")
    with target.open("xb") as stream:
        stream.write(data)
    with (out / ".native-qa-manifest.tmp").open("xb") as stream:
        stream.write(dump(ext))
    os.replace(out / ".native-qa-manifest.tmp", manifest_path)
    full = load(manifest_path.read_bytes())
    check_extension(baseline_doc, full, art)
    paths = {row["path"] for row in full["files"].values()} | {MANIFEST}
    actual = inventory(out)
    check_paths(paths, actual)
    exact_glb(target.read_bytes(), art)
    negative = negative_tests(baseline_doc, full, data, paths, actual, art)
    _, ordinary = verify_assets(manifest_path, repo, rev, APPROVED_FOLEY_COMMIT,
                                owner_trees=True, fieldbook=True, weather=True)
    require(ordinary["files"] == FULL_ROWS and ordinary["total_bytes"] == BASE_BYTES + art.size
            and ordinary["tracked_blob_hashes_verified"] is True, "Missing independent full original-byte proof")
    # Prove the existing canonical release contract remains strict. Never claim
    # the complete QA extension was approved under the original release policy.
    # The ordinary fleet selection added by the standard wrapper is unchanged.
    try:
        release.verify_release_asset_contract(repo, rev, out, full, profile=CONTRACT, owner_trees=True)
    except CheckError as error:
        require("Unexpected or incomplete explicit candidate inventory" in str(error) and SOURCE in str(error),
                f"Unexpected canonical release rejection reason: {error}")
        canonical_negative = str(error)
    else:
        raise ValueError("Pinned historical release contract unexpectedly accepts the QA-only extra asset")
    original = git(repo, "show", rev + ":assets/balancing.toml")
    bal = out / "balancing.toml"
    require(bal.read_bytes() == original and bal.stat().st_nlink == 1, "Original balancing must be exactly isolated")
    with (out / ".fleet-500k-balancing.tmp").open("xb") as stream:
        stream.write(launch.budget_bytes(original))
    os.replace(out / ".fleet-500k-balancing.tmp", bal)
    with (out / MARKER).open("x", encoding="utf-8") as stream:
        json.dump(launch.budget_proof(out, original, rev), stream, indent=2)
    launch.check_budget(out, repo, full, original, rev)
    check_paths(paths | {MARKER}, inventory(out))
    final = {"schema": PROFILE, "source_commit": rev, "art_profile": args.art_profile, "canonical_baseline_verified": True,
             "canonical_baseline_manifest": record(baseline), "canonical_baseline_report": record(result.stdout),
             "native_only_full_source_verified": ordinary, "negative_checks": negative,
             "canonical_release_contract_rejection": canonical_negative, "release_approved": False,
             "native_gameplay_proof": False, "new_original_glb": {"source": SOURCE, "runtime": RUNTIME, "git_blob": art.blob, **record(data)},
             "manifest": record(manifest_path.read_bytes()), "balancing": record(bal.read_bytes()),
             "budget_marker": record((out / MARKER).read_bytes()), "stage_paths": len(paths) + 1}
    (evidence / "native-art-qa-report.json").write_bytes(dump(final))
    print(json.dumps(final, indent=2), flush=True)


if __name__ == "__main__":
    main()
