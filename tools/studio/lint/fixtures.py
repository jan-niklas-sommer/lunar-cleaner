"""Construct intentionally invalid copies of a known valid E167 export and verify diagnostics.

All malformed copies live in a new outside-repo directory. Original asset and
manifest hashes are checked before/after. No unsupported visual claims.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import struct
from audit import Audit,digest,read_glb

def emit_glb(path,d,b):
    js=json.dumps(d,separators=(",",":"),allow_nan=False).encode("utf-8")
    js+=b" "*((-len(js))%4); b=bytes(b)+b"\x00"*((-len(b))%4)
    content=struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(b),b"BIN\x00")+b
    with path.open("xb") as f:f.write(struct.pack("<4sII",b"glTF",2,12+len(content))+content)

def selected(d):
    for mesh in d["meshes"]:
        for p in mesh["primitives"]:
            if "NORMAL" in p["attributes"] and "TEXCOORD_0" in p["attributes"] and "material" in p:
                material=d["materials"][p["material"]]
                if material.get("pbrMetallicRoughness",{}).get("baseColorTexture"):return p,material
    raise ValueError("Require a real textured E167 fixture")

def set_rows(d,b,index,values,all_rows):
    a=d["accessors"][index];v=d["bufferViews"][a["bufferView"]]
    if a["componentType"]!=5126 or a.get("sparse"):raise ValueError("Fixture expects float accessor")
    size=len(values)*4;stride=v.get("byteStride",size)
    off=v.get("byteOffset",0)+a.get("byteOffset",0)
    for i in range(a["count"] if all_rows else 1):struct.pack_into("<"+"f"*len(values),b,off+i*stride,*values)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",type=Path,required=True);p.add_argument("--manifest",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True);a=p.parse_args()
    a.out.mkdir(parents=True,exist_ok=False)
    initial=(digest(a.source),digest(a.manifest));original,raw=read_glb(a.source)
    m=json.loads(a.manifest.read_text(encoding="utf-8"))
    results=[]
    def execute(name,path,manifest,expected,span=None):
        out=Audit(path,path.parent,manifest,required=("Grip_R",),span_range=span).run()
        codes={d["code"] for d in out["diagnostics"] if d["severity"]=="error"}
        if expected is None:
            if not out["static_pass"] or not out["trim_stacked_triangles"]:
                raise RuntimeError(f"Known valid Trim fixture failed: {codes} or no repeated trim UVs")
        elif expected not in codes or out["static_pass"]:
            raise RuntimeError(f"{name}: expected {expected}; got {codes}")
        results.append({"case":name,"expected_error":expected,"actual_errors":sorted(codes),"report":out})
        print(name,"PASS expected diagnostic",expected or "valid trim",flush=True)
    execute("real_trim",a.source,a.manifest,None)
    for name,expected in [("zero_normal","NORMAL_INVALID"),("nan_normal","NORMAL_INVALID"),
                          ("collapsed_uv","UV_EMPTY"),("missing_uv","UV_MISSING_OR_INVALID"),
                          ("missing_texture","TEXTURE_INVALID"),("broken_image","TEXTURE_INVALID"),
                          ("missing_material","MATERIAL_REF"),("missing_anchor","ANCHOR_REQUIRED"),
                          ("wrong_dimension","UNITS_DIMENSION")]:
        d=copy.deepcopy(original);b=bytearray(raw)
        prim,mat=selected(d);atts=prim["attributes"]
        if name=="zero_normal":set_rows(d,b,atts["NORMAL"],(0,0,0),False)
        elif name=="nan_normal":set_rows(d,b,atts["NORMAL"],(float("nan"),0,1),False)
        elif name=="collapsed_uv":set_rows(d,b,atts["TEXCOORD_0"],(0,0),True)
        elif name=="missing_uv":del atts["TEXCOORD_0"]
        elif name in ("missing_texture","broken_image"):
            im=d["images"][d["textures"][mat["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]]
            if name=="missing_texture":im.clear();im["uri"]="definitely_missing_e173.png"
            else:
                view=d["bufferViews"][im["bufferView"]];start=view.get("byteOffset",0)
                b[start:start+8]=b"BAD IMAGE"[:8]
        elif name=="missing_material":prim["material"]=len(d["materials"])+20
        elif name=="missing_anchor":
            next(n for n in d["nodes"] if n.get("name")=="Grip_R")["name"]="NotTheGrip"
        elif name=="wrong_dimension":
            # 100x artificial root-scale error, no gameplay/model edits.
            for i in d["scenes"][d.get("scene",0)]["nodes"]:
                node=d["nodes"][i]
                if "matrix" in node:
                    node["matrix"]=[v*100 if j%4!=3 else v for j,v in enumerate(node["matrix"])]
                else:
                    node["scale"]=[100*v for v in node.get("scale",[1,1,1])]
                    node["translation"]=[100*v for v in node.get("translation",[0,0,0])]
        dest=a.out/(name+".glb");emit_glb(dest,d,b)
        execute(name,dest,None,expected,(0.05,0.5) if name=="wrong_dimension" else None)
    for name,expected in [("wrong_units","UNITS_MANIFEST"),("wrong_axes","AXES_MANIFEST"),("stale_hash","MANIFEST_ARTIFACT"),("changed_anchor_metadata","MANIFEST_GLB")]:
        altered=copy.deepcopy(m)
        if name=="wrong_units":altered["authoring"]["units"]["scale_length"]=0.01
        elif name=="wrong_axes":altered["authoring"]["axes"]["glb_up"]="+Z"
        elif name=="stale_hash":altered["artifact"]["sha256"]="0"*64
        else:altered["glb"]["anchors"]["Grip_R"]["world_translation"][0]+=0.12
        dest=a.out/(name+".json");dest.write_text(json.dumps(altered,indent=2),encoding="utf-8")
        execute(name,a.source,dest,expected)
    if initial!=(digest(a.source),digest(a.manifest)):raise RuntimeError("Inputs unexpectedly modified")
    (a.out/"fixture-report.json").write_text(json.dumps({"source_sha256":initial[0],"manifest_sha256":initial[1],"unchanged":True,"cases":results},indent=2,ensure_ascii=False,allow_nan=False)+"\n",encoding="utf-8")
    print(f"E173_FIXTURES_PASS {len(results)}/{len(results)}; source and manifest unchanged")

if __name__=="__main__":main()