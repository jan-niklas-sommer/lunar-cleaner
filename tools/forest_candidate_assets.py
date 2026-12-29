"""E271 explicit assets-only check for the new Forest candidate.

Reuses existing independent Git/blob/runtime-path verifier and exact fleet
wrapper required files. An explicit release asset contract additionally
checks the exact immutable selected inventory, ordinary GLB URI closure and
original asset notice plan or supplied separate notice directory. Does not
launch, compile, stage, write or assert native/visual/audio/gameplay proof.
Old verifier/E171 package defaults unchanged.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from forest_evening_package_check import APPROVED_FOLEY_COMMIT, CheckError, verify_assets, require, is_link, git
from forest_fleet_assets import FLEET_MODELS, ENGINE_AUDIO, TOOL_AUDIO, FONTS
from forest_generator_assets import GENERATOR_CONTRACT, check_generator_manifest
from forest_fieldbook_assets import (FIELDBOOK_CONFIGURED_AUDIO, FIELDBOOK_INDUSTRY_ASSETS,
                                     FIELDBOOK_INDUSTRY_ORIGINALS, FIELDBOOK_ROBOT_VISUALS,
                                     FIELDBOOK_JETPACK_ASSETS, FIELDBOOK_JETPACK_MODELS,
                                     FIELDBOOK_DRY_WEAR_ASSETS, FIELDBOOK_ENGINE_CABIN_AUDIO,
                                     FIELDBOOK_ENGINE_CABIN_PINS, FIELDBOOK_ENGINE_CABIN_BYTES, verify_dry_wear_sources)

REQUIRED_FLEET = (FLEET_MODELS | ENGINE_AUDIO | TOOL_AUDIO | FONTS | FIELDBOOK_CONFIGURED_AUDIO
                  | FIELDBOOK_INDUSTRY_ASSETS | FIELDBOOK_JETPACK_ASSETS | FIELDBOOK_JETPACK_MODELS
                  | FIELDBOOK_DRY_WEAR_ASSETS | FIELDBOOK_ENGINE_CABIN_AUDIO)

def verify_candidate_assets(repo: Path, source: str, manifest: Path, *,
                            owner_trees: bool = False,
                            approved_foley: str = APPROVED_FOLEY_COMMIT,
                            release_contract: str | None = None,
                            notice_root: Path | None = None) -> dict:
    require(release_contract is not None or notice_root is None,
            "A separate asset notice directory requires an explicit release asset contract")
    if not manifest.is_file() or is_link(manifest) or not 0 < manifest.stat().st_size <= 100*1024*1024:
        raise CheckError("Candidate manifest size invalid")
    raw = manifest.read_bytes()
    if not raw or len(raw)>100*1024*1024:
        raise CheckError("Candidate manifest size invalid")
    digest = hashlib.sha256(raw).hexdigest()
    current = json.loads(raw.decode("utf-8"))
    gas_generator = release_contract == GENERATOR_CONTRACT
    require(not gas_generator or owner_trees, "Selected generator contract requires explicit approved HD trees")
    check_generator_manifest(current, gas_generator)
    root, report = verify_assets(manifest, repo, source, approved_foley,
                                 owner_trees=owner_trees, fieldbook=True, weather=True)
    require(report.get("manifest_sha256") == digest and manifest.read_bytes() == raw,
            "Candidate manifest changed during verification")
    names = set(current["files"])
    missing = REQUIRED_FLEET - names
    require(not missing, f"Missing required Forest fleet/audio/fonts/Jetpack/E154 shader/original cabin: {sorted(missing)}")
    # verify_assets already read the real files and source tree; use exact
    # current original pins, never accept a generated substitute by count.
    cabin_pins = []
    for path, oid in sorted(FIELDBOOK_ENGINE_CABIN_PINS.items()):
        row = current["files"][path]
        require(row["git_blob"] == oid and row["bytes"] == FIELDBOOK_ENGINE_CABIN_BYTES
                and row["path"] == path.removeprefix("assets/"), f"Original cabin source mismatch: {path}")
        cabin_pins.append({"source_path": path, "runtime_path": row["path"], "git_blob": oid, "bytes": row["bytes"]})
    # Independently re-read the exact source Git tree; do not trust a staged
    # claim about embedded data. This does not inspect the compiled binary.
    dry_wear_sources = verify_dry_wear_sources(repo, report["source_commit"], git)
    result = {"schema": "forest-candidate-assets/1", "status": "assets_verified_only",
            "root": str(root), "manifest_sha256": digest,
            "fleet_models": len(FLEET_MODELS), "fleet_engine_cues": len(ENGINE_AUDIO),
            "fleet_engine_cabin_cues": len(cabin_pins), "fleet_engine_cabin_original_pins": cabin_pins,
            "configured_tool_cues": len(FIELDBOOK_CONFIGURED_AUDIO),
            "industry_original_payloads": len(FIELDBOOK_INDUSTRY_ORIGINALS),
            "robot_visual_payloads": len(FIELDBOOK_ROBOT_VISUALS),
            "jetpack_original_payloads": len(FIELDBOOK_JETPACK_ASSETS | FIELDBOOK_JETPACK_MODELS),
            "dry_wear_original_shader_payloads": len(FIELDBOOK_DRY_WEAR_ASSETS),
            "dry_wear_source_pins": dry_wear_sources,
            "dry_wear_executable_embedding_verified": False,
            "fieldbook": True, "weather": True, "owner_trees_candidate": owner_trees,
            "verified": report, "native_gameplay_proof": False,
            "visual_audio_performance_proof": False, "release_approved": False}
    if release_contract is not None:
        from forest_release_asset_contract import verify_release_asset_contract
        result["explicit_release_asset_contract"] = verify_release_asset_contract(
            repo, report["source_commit"], root, current, profile=release_contract,
            owner_trees=owner_trees, notice_root=notice_root)
        require(manifest.read_bytes() == raw, "Candidate manifest changed during explicit contract verification")
    return result

def main(argv=None):
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--repo",type=Path,required=True)
    cli.add_argument("--source-commit",required=True)
    cli.add_argument("--manifest",type=Path,required=True)
    cli.add_argument("--approved-audio-commit",default=APPROVED_FOLEY_COMMIT)
    cli.add_argument("--owner-trees",action="store_true",
                     help="Explicit previously approved HD tree candidate; E281 native gates separate")
    cli.add_argument("--release-contract",choices=("fieldbook", "normal-station-hd", "hd-network-v16", "normal-station-hd-tracks", GENERATOR_CONTRACT),
                     help="Explicit exact staged inventory/GLB/asset-notice contract; all selected HD profiles require --owner-trees")
    cli.add_argument("--notice-root",type=Path,
                     help="Optional separate already-copied original asset notice directory; read-only exact closure check")
    args=cli.parse_args(argv)
    try:
        report=verify_candidate_assets(args.repo,args.source_commit,args.manifest,
                                       owner_trees=args.owner_trees,
                                       approved_foley=args.approved_audio_commit,
                                       release_contract=args.release_contract, notice_root=args.notice_root)
    except (OSError,ValueError,TypeError,KeyError,CheckError) as exc:
        print(json.dumps({"schema":"forest-candidate-assets/1","status":"failed","error":str(exc)}))
        return 1
    print(json.dumps(report,indent=2,ensure_ascii=False))
    return 0

if __name__=="__main__":
    raise SystemExit(main())
