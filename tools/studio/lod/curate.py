"""Curate only explicitly accepted native-reviewed LODs into Studio assets.

No originals or rejected variants are copied. The exact GPU-reviewed GLB bytes
and required shared texture payloads are preserved. No production registration.
"""
import argparse,json,shutil
from pathlib import Path
from generate import digest,inspect,dependencies,Audit,compare_anchors,material_contract,read_glb

def main():
    q=argparse.ArgumentParser(description=__doc__);q.add_argument("--data",type=Path,required=True)
    q.add_argument("--native-proof",type=Path,required=True);q.add_argument("--asset-root",type=Path,required=True)
    q.add_argument("--out",type=Path,required=True);q.add_argument("--report",type=Path,required=True)
    q.add_argument("--kind",action="append",choices=("vehicle","tree","machine"),help="Select reviewed subset; default all three")
    q.add_argument("--approve-reviewed-native",action="store_true",help="Explicit human/agent review of actual native proof required")
    a=q.parse_args()
    root=a.asset_root.resolve(strict=True);out=a.out.resolve()
    if not a.approve_reviewed_native:q.error("Review native images before curating")
    if out.exists() or a.report.exists() or not out.is_relative_to(root/"studio"):q.error("Choose a new Studio-only asset folder and report")
    proof=json.loads(a.native_proof.read_text())
    out.mkdir(parents=True)
    catalog=[];reports=[]
    kinds=a.kind or ["vehicle","tree","machine"]
    if len(set(kinds))!=len(kinds):q.error("Duplicate LOD kind")
    for kind in kinds:
        stage_root=a.data/kind;summary=json.loads((stage_root/"lod.json").read_text())
        reviewed={n:h for n,h in proof[kind]["stages"]}
        source=(root/summary["source"]).resolve(strict=True)
        if not source.is_relative_to(root) or digest(source)!=summary["source_sha256"]:raise ValueError("Original source hash changed")
        base=Audit(source,root,profile=False).run()
        if not base["static_pass"]:raise ValueError("Original asset failed static lint")
        model={"id":kind,"original_url":summary["source"],"original_sha256":summary["source_sha256"],
               "original_triangles":summary["stages"][0]["triangles"],"original_mesh_bytes":summary["stages"][0]["mesh_bytes"],"variants":[]}
        actual_original=inspect(source,True)
        for stage in summary["stages"][1:]:
            name=stage["name"];src=stage_root/name/"asset.glb"
            if digest(src)!=stage["sha256"] or reviewed.get(name)!=stage["sha256"]:raise ValueError("Stage is not the native-reviewed artifact")
            if (src.parent/"REJECTED.json").exists():raise ValueError("Rejected stage")
            dest=out/kind/name;dest.mkdir(parents=True)
            shutil.copyfile(src,dest/"asset.glb")
            # The packaged binary image URIs must stay exact; only the required
            # deps of that reduced model are copied into shared stage textures.
            for uri,h in dependencies(src).items():
                input_texture=(src.parent/uri).resolve(strict=True)
                output_texture=(dest/uri).resolve()
                if not input_texture.is_relative_to(stage_root.resolve()/"textures") or not output_texture.is_relative_to(out/kind/"textures"):
                    raise ValueError(f"Unexpected image path {uri}")
                output_texture.parent.mkdir(exist_ok=True,parents=True)
                if output_texture.exists():
                    if digest(output_texture)!=h:raise ValueError("Shared image differs")
                else:shutil.copyfile(input_texture,output_texture)
                if digest(output_texture)!=h:raise ValueError("Copied texture hash differs")
            manifest=json.loads((src.parent/"manifest.json").read_text())
            manifest["source"]["asset_path"]=summary["source"]
            manifest["lod_review"]={"native_reviewed_sha256":stage["sha256"],"kind":kind,"level":name,"switch_px":stage["switch_px"],
                 "return_px":stage["return_px"],"proof":"docs/studio/e174/README.md","status":"native_reviewed_candidate"}
            (dest/"manifest.json").write_text(json.dumps(manifest,indent=2,allow_nan=False)+"\n",encoding="utf-8")
            actual=Audit(dest/"asset.glb",root,dest/"manifest.json",profile=False).run()
            if not actual["static_pass"]:raise ValueError(f"Packaged artifact fails self lint: {dest}")
            issues=compare_anchors(base,actual)
            if issues:raise ValueError(f"Packaged artifact differs from original anchors: {issues}")
            if material_contract(actual_original)!=material_contract(inspect(dest/"asset.glb",True)):raise ValueError("Packaged material/texture contract differs")
            path=(dest/"asset.glb").relative_to(root).as_posix()
            reports.append({"asset_url":path,"static_pass":True,"anchor_reference":summary["source"],"anchor_issues":issues,
                            "sha256":digest(dest/"asset.glb"),"report":actual})
            model["variants"].append({"url":path,"manifest_url":(dest/"manifest.json").relative_to(root).as_posix(),
                "sha256":stage["sha256"],"triangles":stage["triangles"],"mesh_bytes":stage["mesh_bytes"],
                "switch_px":stage["switch_px"],"return_px":stage["return_px"]})
        catalog.append(model)
    (out/"catalog.json").write_text(json.dumps({"schema":"eisplanet.studio.lod_catalog","schema_version":1,
         "status":"native_reviewed_studio_candidates_not_registered","models":catalog},indent=2)+"\n",encoding="utf-8")
    a.report.write_text(json.dumps({"schema_version":1,"packaged":len(reports),"all_static_pass":True,"reports":reports},indent=2,allow_nan=False)+"\n",encoding="utf-8")
    print("E174_CURATED",len(reports),"accepted variants only")
if __name__=="__main__":main()