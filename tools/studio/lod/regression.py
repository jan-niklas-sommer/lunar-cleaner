"""Regression: valid cheaper LOD with its own valid manifest but a shifted Seat_Driver parent."""
import argparse,copy,json,sys
from pathlib import Path
from generate import read_glb,write_glb,digest,inspect,dependencies,report_manifest,Audit,compare_anchors

def main():
    q=argparse.ArgumentParser(description=__doc__);q.add_argument("--vehicle",type=Path,required=True)
    q.add_argument("--original",type=Path,required=True);q.add_argument("--bad-dir",default="bad-parent");a=q.parse_args()
    root=a.vehicle.resolve(strict=True);source=a.original.resolve(strict=True)
    info=json.loads((root/"lod.json").read_text())
    baseline=root/"full"/"asset.glb";good=root/info["stages"][1]["name"]/"asset.glb"
    original=inspect(baseline,True)
    own_good=inspect(good,True)
    assert own_good["triangle_count"]<original["triangle_count"]
    original_digest=digest(source);bad=root/a.bad_dir;bad.mkdir()
    d,b=read_glb(good,True);parent=next(n for n in d["nodes"] if n.get("name")=="Joint_Chassis")
    if "matrix" in parent:parent["matrix"][12]+=.1
    else:parent["translation"]=list(parent.get("translation",[0,0,0]));parent["translation"][0]+=.1
    badglb=bad/"asset.glb";write_glb(badglb,d,b)
    manifest=report_manifest(badglb,source,original_digest,dependencies(source),info["blender"],"bad-parent",[],["Ground","Seat_Driver"])
    before=original["anchors"]["Seat_Driver"];after=manifest["glb"]["anchors"]["Seat_Driver"]
    assert before["local_matrix"]==after["local_matrix"],"Regression must preserve local anchor transform"
    assert before["parent"]==after["parent"],"Seat remains under the same named parent"
    assert abs(after["world_translation"][0]-before["world_translation"][0]-.1)<1e-6
    base=Audit(baseline,root,baseline.with_name("manifest.json"),profile=False).run()
    mutant=Audit(badglb,root,badglb.with_name("manifest.json"),profile=False).run()
    if not mutant["static_pass"]:raise ValueError("Mutant must have internally valid own manifest: "+str(mutant["diagnostics"]))
    issues=compare_anchors(base,mutant)
    if not any(path.endswith("/Seat_Driver") for path,_ in issues):raise AssertionError("Wrong model-root anchor escaped cross-stage gate")
    assert original_digest==digest(source)
    result={"case":"cheaper_lod_with_valid_own_manifest_shifted_parent","original_triangles":original["triangle_count"],
            "bad_triangles":manifest["glb"]["triangle_count"],"local_matrix_identical":True,"named_parent_identical":True,
            "original_world_translation":before["world_translation"],"bad_world_translation":after["world_translation"],
            "self_manifest_lint_pass":mutant["static_pass"],"cross_stage_rejected":True,"issues":issues,
            "mutant_glb_sha256":digest(badglb),"mutant_manifest_sha256":digest(badglb.with_name("manifest.json"))}
    (bad/"REJECTED.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print("E174_BAD_PARENT_REJECTED",json.dumps(result))
if __name__=="__main__":main()