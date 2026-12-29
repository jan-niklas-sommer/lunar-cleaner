"""E271 explicit assets-only check for the new Forest candidate.

Reuses existing independent Git/blob/runtime-path verifier and exact fleet
wrapper required files. Does not launch, compile, stage, write or assert
native/visual/audio/gameplay proof. Old E171 package default unchanged.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from forest_evening_package_check import APPROVED_FOLEY_COMMIT, CheckError, verify_assets, require, is_link
from forest_fleet_assets import FLEET_MODELS, ENGINE_AUDIO, TOOL_AUDIO, FONTS
from forest_fieldbook_assets import FIELDBOOK_CONFIGURED_AUDIO, FIELDBOOK_INDUSTRY_ASSETS

REQUIRED_FLEET = FLEET_MODELS | ENGINE_AUDIO | TOOL_AUDIO | FONTS | FIELDBOOK_CONFIGURED_AUDIO | FIELDBOOK_INDUSTRY_ASSETS

def verify_candidate_assets(repo: Path, source: str, manifest: Path, *,
                            owner_trees: bool = False,
                            approved_foley: str = APPROVED_FOLEY_COMMIT) -> dict:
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
    require(not missing, f"Missing required Forest fleet/audio/fonts: {sorted(missing)}")
    return {"schema": "forest-candidate-assets/1", "status": "assets_verified_only",
            "root": str(root), "manifest_sha256": digest,
            "fleet_models": len(FLEET_MODELS), "fleet_engine_cues": len(ENGINE_AUDIO),
            "configured_tool_cues": len(FIELDBOOK_CONFIGURED_AUDIO),
            "industry_original_payloads": len(FIELDBOOK_INDUSTRY_ASSETS),
            "fieldbook": True, "weather": True, "owner_trees_candidate": owner_trees,
            "verified": report, "native_gameplay_proof": False,
            "visual_audio_performance_proof": False, "release_approved": False}

def main(argv=None):
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--repo",type=Path,required=True)
    cli.add_argument("--source-commit",required=True)
    cli.add_argument("--manifest",type=Path,required=True)
    cli.add_argument("--approved-audio-commit",default=APPROVED_FOLEY_COMMIT)
    cli.add_argument("--owner-trees",action="store_true",
                     help="Explicit previously approved HD tree candidate; E281 native gates separate")
    args=cli.parse_args(argv)
    try:
        report=verify_candidate_assets(args.repo,args.source_commit,args.manifest,
                                       owner_trees=args.owner_trees,
                                       approved_foley=args.approved_audio_commit)
    except (OSError,ValueError,TypeError,KeyError,CheckError) as exc:
        print(json.dumps({"schema":"forest-candidate-assets/1","status":"failed","error":str(exc)}))
        return 1
    print(json.dumps(report,indent=2,ensure_ascii=False))
    return 0

if __name__=="__main__":
    raise SystemExit(main())
