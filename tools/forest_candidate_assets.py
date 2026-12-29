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

from forest_evening_package_check import APPROVED_FOLEY_COMMIT, CheckError, verify_assets, require, is_link
from forest_fleet_assets import FLEET_MODELS, ENGINE_AUDIO, TOOL_AUDIO, FONTS
from forest_fieldbook_assets import (FIELDBOOK_CONFIGURED_AUDIO, FIELDBOOK_INDUSTRY_ASSETS,
                                     FIELDBOOK_JETPACK_ASSETS, FIELDBOOK_JETPACK_MODELS)

REQUIRED_FLEET = (FLEET_MODELS | ENGINE_AUDIO | TOOL_AUDIO | FONTS | FIELDBOOK_CONFIGURED_AUDIO
                  | FIELDBOOK_INDUSTRY_ASSETS | FIELDBOOK_JETPACK_ASSETS | FIELDBOOK_JETPACK_MODELS)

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
    root, report = verify_assets(manifest, repo, source, approved_foley,
                                 owner_trees=owner_trees, fieldbook=True, weather=True)
    require(report.get("manifest_sha256") == digest and manifest.read_bytes() == raw,
            "Candidate manifest changed during verification")
    current = json.loads(raw.decode("utf-8"))
    names = set(current["files"])
    missing = REQUIRED_FLEET - names
    require(not missing, f"Missing required Forest fleet/audio/fonts/Jetpack: {sorted(missing)}")
    result = {"schema": "forest-candidate-assets/1", "status": "assets_verified_only",
            "root": str(root), "manifest_sha256": digest,
            "fleet_models": len(FLEET_MODELS), "fleet_engine_cues": len(ENGINE_AUDIO),
            "configured_tool_cues": len(FIELDBOOK_CONFIGURED_AUDIO),
            "industry_original_payloads": len(FIELDBOOK_INDUSTRY_ASSETS),
            "jetpack_original_payloads": len(FIELDBOOK_JETPACK_ASSETS | FIELDBOOK_JETPACK_MODELS),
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
    cli.add_argument("--release-contract",choices=("fieldbook", "normal-station-hd"),
                     help="Explicit exact staged inventory/GLB/asset-notice contract; normal-station-hd requires --owner-trees")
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
