"""Compare exact project originals with two Blender repeat exports; generate Bevy expectations."""
import argparse
import json
from pathlib import Path
import math
import sys
from glb_manifest import digest, inspect, dependencies


def compare(original, derived):
    messages=[]
    if original["triangle_count"]!=derived["triangle_count"]:
        messages.append("Triangle count differs")
    if original["anchors"].keys()!=derived["anchors"].keys():
        messages.append("Anchor name set differs")
    max_delta=0.
    for name in original["anchors"].keys() & derived["anchors"].keys():
        a,b=(d["anchors"][name] for d in (original,derived))
        if a["parent"]!=b["parent"]:
            messages.append(f"Anchor {name} has different parent")
        for key in ("local_matrix","world_matrix"):
            max_delta=max(max_delta,max(abs(x-y) for x,y in zip(a[key],b[key])))
    if max_delta>5e-5:
        messages.append(f"Anchor delta exceeds tolerance: {max_delta}")
    ma,mb=({m["name"]:m for m in d["materials"]} for d in (original,derived))
    if ma.keys()!=mb.keys():
        messages.append("Used material name set differs")
    for n in ma.keys() & mb.keys():
        m1,m2=ma[n],mb[n]
        if m1["textures"].keys()!=m2["textures"].keys():
            messages.append(f"{n}: changed texture roles")
        for role in m1["textures"].keys() & m2["textures"].keys():
            a,b=(m["textures"][role] for m in (m1,m2))
            if (a["sha256"],a["texcoord"])!=(b["sha256"],b["texcoord"]):
                messages.append(f"{n}: changed {role} image/UV channel")
        for k in ("metallic","roughness","base_color","emissive","alpha_mode","double_sided"):
            a,b=m1[k],m2[k]
            if isinstance(a,list):
                same=all(abs(x-y)<1e-5 for x,y in zip(a,b))
            elif isinstance(a,(float,int)):
                same=abs(a-b)<1e-5
            else:
                same=a==b
            if not same:messages.append(f"{n}: changed {k}: {a!r} vs {b!r}")
    if original["animations"]!=derived["animations"]:
        messages.append("Animation contract differs")
    if messages:
        raise ValueError("; ".join(messages))
    return max_delta


def expectations(original,dest):
    rows=["[anchors]"]
    for n,a in sorted(original["anchors"].items()):
        rows.append(f'{json.dumps(n)} = {json.dumps(a["world_matrix"])}')
    rows+=["","[materials]"]
    for m in sorted(original["materials"],key=lambda m:m["name"]):
        rows.append(f'{json.dumps(m["name"])} = {json.dumps(sorted(m["textures"]))}')
    dest.write_text("\n".join(rows)+"\n",encoding="utf-8")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",type=Path,required=True)
    p.add_argument("--a",type=Path,required=True)
    p.add_argument("--b",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True)
    a=p.parse_args()
    original=inspect(a.source,True)
    result=[]
    for run in (a.a,a.b):
        m=json.loads((run/"manifest.json").read_text(encoding="utf-8"))
        path=run/m["artifact"]["file"]
        if m["schema_version"]!=1 or m["source"]["sha256"]!=digest(a.source) or m["source"]["external_images"]!=dependencies(a.source) or m["artifact"]["sha256"]!=digest(path):
            raise ValueError(f"{run}: hash/provenance mismatch")
        if m["glb"]!=inspect(path):
            raise ValueError(f"{run}: forged or stale metadata")
        result.append({"artifact_sha256":digest(path),"max_anchor_matrix_delta":compare(original,m["glb"]),"blender_version":m["authoring"]["blender_version"]})
    result.append({"repeat_artifact_byte_identical":result[0]["artifact_sha256"]==result[1]["artifact_sha256"],
                   "repeat_max_anchor_matrix_delta":compare(inspect(a.a/"asset.glb"),inspect(a.b/"asset.glb"))})
    a.out.mkdir(parents=True,exist_ok=False)
    expectations(original,a.out/"expected.toml")
    report={"source_sha256":digest(a.source),"source_external_images":dependencies(a.source),
            "triangle_count":original["triangle_count"],"anchors":len(original["anchors"]),
            "materials":len(original["materials"]),"texture_roles":sum(len(m["textures"]) for m in original["materials"]),
            "comparison":result}
    (a.out/"comparison.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(json.dumps(report))
if __name__=="__main__":
    main()