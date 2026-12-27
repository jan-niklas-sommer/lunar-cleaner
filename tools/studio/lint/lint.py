"""Run a read-only E173 model audit, never auto-repair assets."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

from audit import Audit,Image
from attachments import attach_result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--glb",type=Path)
    mode.add_argument("--catalog",type=Path,help="Directory to recursively scan .glb files")
    p.add_argument("--asset-root",type=Path,help="Fence for local texture paths (catalog root or GLB directory by default)")
    p.add_argument("--reference",type=Path,help="For a single GLB, compare exact named anchor hierarchy/matrices to an existing reference GLB")
    p.add_argument("--manifest",type=Path,help="Explicit E167 manifest for one GLB only")
    p.add_argument("--require-anchor",action="append",default=[])
    p.add_argument("--profile",choices=["auto","none"],default="auto")
    p.add_argument("--span-m",type=float,nargs=2,metavar=("MIN","MAX"),help="Explicit maximum bounding dimension range in metres")
    p.add_argument("--trim-material",action="append",default=[],help="Additional material name where UV stacking is intentional")
    p.add_argument("--report",type=Path,help="Write new JSON report, refusing overwrite")
    a=p.parse_args()
    if Image is None:p.error("Pillow required (local validated image decoding)")
    if (a.manifest or a.reference) and a.catalog:p.error("--manifest and --reference apply to one GLB")
    if a.span_m and not (0<a.span_m[0]<=a.span_m[1]):p.error("Invalid dimension range")
    if a.report and a.report.exists():p.error("Report already exists")
    root=(a.asset_root or a.catalog or a.glb.parent).resolve()
    files=[a.glb] if a.glb else sorted(a.catalog.rglob("*.glb"))
    if not root.is_dir() or not files:p.error("Asset root or catalog is missing/empty")
    if any(not f.is_file() or not f.resolve().is_relative_to(root) for f in files):p.error("Model input outside declared asset root or missing")
    if a.report and any(a.report.resolve()==f.resolve() for f in files):p.error("Report cannot overwrite a model")
    if a.reference and (not a.reference.is_file() or not a.reference.resolve().is_relative_to(root)):p.error("Reference GLB must exist within asset root")
    cache={}
    reports=[]
    for f in files:
        adjacent=f.parent/"manifest.json"
        manifest=a.manifest
        if manifest is None and f.name=="asset.glb" and adjacent.is_file():manifest=adjacent
        out=Audit(f,root,manifest,a.require_anchor,a.profile=="auto",a.span_m,a.trim_material,cache).run()
        reports.append(out)
    # Existing hand-LODs are independent assets. Never generate or repair one here.
    byname={r["file"]:r for r in reports}
    if a.catalog:
        for report in reports:
            name=report["file"]
            if name.endswith("_lod.glb") and name[:-8]+".glb" in byname:
                attach_result(byname[name[:-8]+".glb"],report)
    elif a.reference:
        ref=Audit(a.reference,root,profile=a.profile=="auto",image_cache=cache).run()
        if not ref["static_pass"]:p.error("Reference GLB failed its own static checks; audit it separately")
        attach_result(ref,reports[0])
    for out in reports:
        counts=out["counts"]
        print(f"{'PASS' if out['static_pass'] else 'FAIL'} {out['file']}: {out['triangles']} triangles, errors={counts.get('error',0)}, warnings={counts.get('warning',0)}; manual visual review still required")
        for d in out["diagnostics"]:
            if d["severity"]=="error":print(f"  {d['code']} [{d['object']} | {d['material']} | primitive={d['primitive']}]: {d['detail']}")
    totals=Counter(d["severity"] for r in reports for d in r["diagnostics"])
    result={"schema":"eisplanet.studio.lint","schema_version":1,"models":len(reports),"passed":sum(r["static_pass"] for r in reports),"diagnostics":dict(totals),"reports":reports}
    if a.report:
        with a.report.open("x",encoding="utf-8") as f:json.dump(result,f,indent=2,ensure_ascii=False,allow_nan=False);f.write("\n")
    print(f"E173_STATIC: {result['passed']}/{result['models']} pass; {dict(totals)} (visual != error)")
    return 1 if totals["error"] else 0

if __name__=="__main__":raise SystemExit(main())