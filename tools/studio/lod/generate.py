"""E174 protected, measurable Blender LOD proposals, isolated from shipped art."""
import argparse,copy,hashlib,json,math,re,shutil,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parent
sys.path.insert(0,str(ROOT.parent/"export"));sys.path.insert(0,str(ROOT.parent/"lint"))
from glb_manifest import digest,read_glb,matrix,mul,IDENT,inspect,dependencies
from accessors import Decoder
from audit import Audit
from attachments import compare_anchors
from package_glb import compact,write_glb,install_primitive,mesh_bytes,package_textures
from PIL import Image,ImageDraw,ImageChops

def hierarchy(d):
    out={}
    def visit(i,parent,world):
        n=d["nodes"][i];w=mul(world,matrix(n));out[i]=(w,parent)
        for j in n.get("children",[]):visit(j,i,w)
    for i in d["scenes"][d.get("scene",0)]["nodes"]:visit(i,None,IDENT)
    return out

def point(w,p):return tuple(w[i]*p[0]+w[i+4]*p[1]+w[i+8]*p[2]+w[i+12] for i in range(3))
def scale(w):return max(math.sqrt(sum(w[4*k+r]**2 for r in range(3))) for k in range(3))

def all_parts(d,b):
    dec=Decoder(d,b)
    for i,(w,parent) in hierarchy(d).items():
        n=d["nodes"][i]
        if "mesh" not in n:continue
        for j,p in enumerate(d["meshes"][n["mesh"]]["primitives"]):
            at=p["attributes"];pos=dec.read(at["POSITION"])
            v={"pos":pos,"normal":dec.read(at["NORMAL"]),"ids":[r[0] for r in dec.read(p["indices"])] if "indices" in p else list(range(len(pos)))}
            for k,sem in [("uv","TEXCOORD_0"),("tangent","TANGENT")]:
                if sem in at:v[k]=dec.read(at[sem])
            yield i,j,w,v,p

def bbox(parts):
    lo=[math.inf]*3;hi=[-math.inf]*3
    for _,_,world,v,_ in parts:
        for pos in v["pos"]:
            p=point(world,pos)
            for i in range(3):lo[i]=min(lo[i],p[i]);hi[i]=max(hi[i],p[i])
    return lo,hi

def norm(v):
    l=math.sqrt(sum(x*x for x in v));return tuple(x/l for x in v)
def cross(a,b):return(a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
VIEWS=[(1,0,0),(0,0,1),(0,1,0),(1,.5,1),(-1,.4,1),(1,.3,-1),(-1,.7,-1)]

def masks(parts,bb):
    center=[(a+b)*.5 for a,b in zip(*bb)];span=max(b-a for a,b in zip(*bb));images=[]
    for direct in VIEWS:
        z=norm(direct);up=(0,0,1) if abs(z[1])>.98 else (0,1,0);x=norm(cross(up,z));y=norm(cross(z,x))
        im=Image.new("1",(384,384),0);draw=ImageDraw.Draw(im);s=300/span
        for world,part in parts:
            points=[]
            for pos in part["pos"]:
                p=point(world,pos);p=[p[i]-center[i] for i in range(3)]
                points.append((192+s*sum(v*w for v,w in zip(x,p)),192-s*sum(v*w for v,w in zip(y,p))))
            for a,b,c in zip(part["ids"][::3],part["ids"][1::3],part["ids"][2::3]):draw.polygon([points[a],points[b],points[c]],fill=1)
        images.append(im)
    return images

def ious(a,b):
    return [ImageChops.logical_and(x,y).histogram()[255]/max(1,ImageChops.logical_or(x,y).histogram()[255]) for x,y in zip(a,b)]

def payload(d,decode,node,pid):
    p=d["meshes"][d["nodes"][node]["mesh"]]["primitives"][pid]
    v={k:decode.read(i) for k,i in sorted(p["attributes"].items())}
    v["indices"]=decode.read(p["indices"]) if "indices" in p else None
    return hashlib.sha256(json.dumps(v,separators=(",",":"),allow_nan=False).encode()).hexdigest()

def material_contract(x):
    return {m["name"]:{**{k:v for k,v in m.items() if k!="textures"},
        "textures":{k:(v["sha256"],v["texcoord"]) for k,v in m["textures"].items()}} for m in x["materials"]}

def report_manifest(path,source,source_hash,src_deps,version,level,selection,anchors):
    rec={"schema":"eisplanet.studio.export","schema_version":1,
         "source":{"name":source.name,"format":"glb","sha256":source_hash,"external_images":src_deps},
         "artifact":{"file":path.name,"sha256":digest(path),"bytes":path.stat().st_size},
         "request":{"collection":None,"objects":[],"required_anchors":anchors,"scene":None},
         "authoring":{"blender_version":version,"scene":"source glTF active scene","selection":selection,
         "units":{"name":"metre","scale_length":1.0,"authoring":"METRIC"},"axes":{"source_up":"+Y","source_forward":"-Z","glb_up":"+Y","glb_forward":"-Z","handedness":"right"},
         "animation_policy":"preserve original GLB animation accessors","export_settings":{"method":"Blender primitive reduction + lossless source hierarchy/material repack","level":level}},
         "glb":inspect(path,True)}
    path.with_name("manifest.json").write_text(json.dumps(rec,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    return rec

def admit(r,p,w,level,bb):
    if "error" in r:return r["error"]
    if len(r["ids"])>=len(p["ids"]):return "No triangle reduction"
    metric=r["metrics"];error=metric["max_surface_m"]*scale(w)
    if error>level["max_surface_m"]:return f"Surface error {error:.6f} m exceeds {level['max_surface_m']}"
    if metric["uv_seam_missing"]>0 or metric.get("uv_seam_edges_changed",0)>0:return "Removed UV seam"
    if metric["uv_p95"]>level["max_uv_p95"]:return f"UV p95 {metric['uv_p95']:.6f} exceeds limit"
    # Preserve the physical contact envelope, even if the body above is reduced.
    old={tuple(round(x,6) for x in point(w,v)) for v in p["pos"] if point(w,v)[1]<=bb[0][1]+0.025}
    new={tuple(round(x,6) for x in point(w,r["pos"][i])) for i in set(r["ids"])}
    if not old.issubset(new):return "Contact vertices moved or removed"
    return None

def build_one(kind,recipe,asset_root,out,blender):
    source=(asset_root/recipe["source"]).resolve(strict=True)
    if not source.is_relative_to(asset_root):raise ValueError("Source escapes asset root")
    out.mkdir();d,b=read_glb(source,True);src_hash=digest(source);src_deps=dependencies(source)
    base_inspect=inspect(source,True);parts=list(all_parts(d,b));bb=bbox(parts);span=max(y-x for x,y in zip(*bb));h=hierarchy(d)
    if d.get("skins") or any(p.get("targets") or p.get("extensions") for _,_,_,_,p in parts):
        raise ValueError("Skinned/morphed/compressed source requires separate specialized simplifier")
    plan=[];selected={};used_meshes={}
    for i,j,w,p,pr in parts:
        n=d["nodes"][i];mesh=n["mesh"];used_meshes.setdefault(mesh,set()).add(i)
        mat=d["materials"][pr["material"]]["name"]
        match=next((x for x in recipe["selection"] if x[:2]==[n["name"],mat]),None)
        if not match:continue
        ancestor=i
        while ancestor is not None:
            label=d["nodes"][ancestor].get("name","")
            if label.startswith("Joint_") and label!="Joint_Chassis":
                raise ValueError(f"{n['name']} is in protected moving assembly {label}")
            ancestor=h[ancestor][1]
        if n.get("skin") is not None or any(k not in ("POSITION","NORMAL","TEXCOORD_0","TANGENT") for k in pr["attributes"]):
            raise ValueError(f"{n['name']}: unknown geometry attributes, protect it")
        if match[2]=="collapse" and "uv" in p:raise ValueError("Textured primitives must use planar reduction")
        key=f"{i}:{j}";selected[key]=(i,j,w,p,mat,mesh,n["name"])
        for lv in recipe["levels"]:plan.append(dict(p,key=key+":"+lv["name"],mode=match[2],angle=lv["angle"],ratio=lv["ratio"]))
    if not selected:raise ValueError("Recipe matched no primitives")
    if any(len(used_meshes[v[5]])!=1 for v in selected.values()):raise ValueError("Selected mesh is multiply instanced; explicit instance-preserving recipe required")
    (out/"reduce-input.json").write_text(json.dumps({"primitives":plan}),encoding="utf-8")
    cmd=[blender,"--background","--factory-startup","--disable-autoexec","--python-exit-code","17","--python",str(ROOT/"blender_reduce.py"),"--",str(out/"reduce-input.json"),str(out/"reduce-output.json")]
    with (out/"blender.log").open("wb") as file:result=subprocess.run(cmd,stdout=file,stderr=subprocess.STDOUT,timeout=300)
    if result.returncode:raise RuntimeError(f"Blender process exit {result.returncode} ({out/'blender.log'})")
    res=json.loads((out/"reduce-output.json").read_text(encoding="utf-8"));version=res["blender"];outputs={p["key"]:p for p in res["primitives"]}
    base_masks=masks([(w,p) for _,_,w,p,_ in parts],bb)
    stage_info=[];previous={};decisions=[];mem=mesh_bytes(d)
    stage=out/"full";stage.mkdir()
    pd,pb=compact(d,b);tex=package_textures(pd,source,asset_root,out/"textures");write_glb(stage/"asset.glb",pd,pb)
    manifest=report_manifest(stage/"asset.glb",source,src_hash,src_deps,version,"full",[],recipe["required_anchors"])
    base_audit=Audit(stage/"asset.glb",out,stage/"manifest.json",recipe["required_anchors"],profile=False).run()
    if not base_audit["static_pass"]:raise ValueError(f"Repacked baseline failed lint: {base_audit['diagnostics']}")
    if material_contract(base_inspect)!=material_contract(manifest["glb"]):raise ValueError("Baseline texture/material contract altered")
    stage_info.append({"name":"full","triangles":manifest["glb"]["triangle_count"],"mesh_bytes":mesh_bytes(pd),"glb_bytes":(stage/"asset.glb").stat().st_size,"sha256":digest(stage/"asset.glb"),"switch_px":None})
    src_dec=Decoder(d,b);protected={f"{i}:{j}":payload(d,src_dec,i,j) for i,j,_,_,_ in parts}
    for level in recipe["levels"]:
        choose=dict(previous)
        for key,(i,j,w,p,mat,mesh,name) in selected.items():
            r=outputs[key+":"+level["name"]];reason=admit(r,p,w,level,bb)
            decisions.append({"level":level["name"],"object":name,"node":i,"primitive":j,"material":mat,"mode":r.get("mode"),
              "source_triangles":len(p["ids"])//3,"candidate_triangles":len(r.get("ids",[]))//3,"metrics":r.get("metrics"),"admitted":reason is None,"reason":reason})
            if reason is None and (key not in choose or len(r["ids"])<len(choose[key]["ids"])):choose[key]=r
        if choose.keys()==previous.keys() and all(choose[k] is previous[k] for k in choose):
            decisions.append({"level":level["name"],"admitted":False,"reason":"No further safe reduction; level excluded"});continue
        silhouette=ious(base_masks,masks([(w,choose.get(f"{i}:{j}",p)) for i,j,w,p,_ in parts],bb))
        if min(silhouette)<level["min_iou"]:
            decisions.append({"level":level["name"],"admitted":False,"reason":"Silhouette overlap gate failed","iou":silhouette});continue
        candidate=copy.deepcopy(d);blob=bytearray(b);notes=[]
        for key,r in choose.items():
            i,j,w,p,mat,mesh,name=selected[key]
            if "source_indices" in r and "tangent" in p:r["tangent"]=[p["tangent"][k] for k in r["source_indices"]]
            install_primitive(candidate,blob,mesh,j,r)
            notes.append({"node":i,"object":name,"primitive":j,"material":mat,"mode":r["mode"],"source_triangles":len(p["ids"])//3,"triangles":len(r["ids"])//3})
        cand,binary=compact(candidate,blob);stage=out/level["name"];stage.mkdir()
        package_textures(cand,source,asset_root,out/"textures");asset=stage/"asset.glb";write_glb(asset,cand,binary)
        manifest=report_manifest(asset,source,src_hash,src_deps,version,level["name"],notes,recipe["required_anchors"])
        actual=manifest["glb"];audit=Audit(asset,out,stage/"manifest.json",recipe["required_anchors"],profile=False).run()
        errors=[]
        if not audit["static_pass"]:errors.append("E173 lint: "+str([x for x in audit["diagnostics"] if x["severity"]=="error"]))
        for key,detail in compare_anchors(base_audit,audit):errors.append(f"{key}: {detail}")
        if material_contract(base_inspect)!=material_contract(actual):errors.append("Material or image hash contract changed")
        if base_inspect["animations"]!=actual["animations"]:errors.append("Animation metadata changed")
        new_dec=Decoder(cand,binary)
        for i,j,_,_,_ in parts:
            if f"{i}:{j}" not in choose and protected[f"{i}:{j}"]!=payload(cand,new_dec,i,j):errors.append(f"Protected primitive {i}:{j} changed")
        tris=actual["triangle_count"]
        if tris>=stage_info[-1]["triangles"]:errors.append("No monotonic triangle reduction")
        if mesh_bytes(cand)>=stage_info[-1]["mesh_bytes"]:errors.append("No monotonic mesh-payload reduction")
        (stage/"lint.json").write_text(json.dumps(audit,indent=2,allow_nan=False)+"\n",encoding="utf-8")
        if errors:
            (stage/"REJECTED.json").write_text(json.dumps(errors,indent=2),encoding="utf-8");decisions.append({"level":level["name"],"admitted":False,"reason":"E173/contract/cost gate","errors":errors});continue
        max_error=max((r["metrics"]["max_surface_m"]*scale(selected[k][2]) for k,r in choose.items()),default=0.)
        screen=min(level["max_screen_px"],0.8*span/max(max_error,1e-6))
        if stage_info[-1]["switch_px"] is not None:screen=min(screen,stage_info[-1]["switch_px"]*.48)
        stage_info.append({"name":level["name"],"triangles":tris,"mesh_bytes":mesh_bytes(cand),"glb_bytes":asset.stat().st_size,"sha256":digest(asset),
             "min_silhouette_iou":min(silhouette),"silhouette_ious":silhouette,"max_sampled_surface_m":max_error,
             "switch_px":screen,"return_px":screen*1.25,"protected_primitives":len(parts)-len(choose),"changed_primitives":notes,"visual_status":"pending native review"})
        previous=choose
    if digest(source)!=src_hash or dependencies(source)!=src_deps:raise RuntimeError("Original model/texture changed")
    result={"schema":"eisplanet.studio.lod","schema_version":1,"kind":kind,"source":recipe["source"],"source_sha256":src_hash,
            "source_mesh_bytes":mem,"source_glb_bytes":source.stat().st_size,"source_bounds_m":bb,"span_m":span,"blender":version,
            "shared_textures":tex,"stages":stage_info,"decisions":decisions,"source_unchanged":True}
    (out/"lod.json").write_text(json.dumps(result,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    lines=[f'kind = {json.dumps(kind)}',f'span = {span}',f'center = {json.dumps([(x+y)*.5 for x,y in zip(*bb)])}',
           'stages = '+json.dumps([r["name"]+"/asset.glb" for r in stage_info]),
           'switch_px = '+json.dumps([r["switch_px"] for r in stage_info[1:]]),'return_px = '+json.dumps([r["return_px"] for r in stage_info[1:]])]
    if kind=="vehicle":lines.append('seat_world = '+json.dumps(base_inspect["anchors"]["Seat_Driver"]["world_matrix"]))
    (out/"viewer.toml").write_text("\n".join(lines)+"\n",encoding="utf-8")
    print(kind,[(s["name"],s["triangles"],s["mesh_bytes"],s["switch_px"]) for s in stage_info],flush=True)
    if len(stage_info)<2:raise RuntimeError(f"{kind}: no safe reduced level")
    return result

def main():
    q=argparse.ArgumentParser(description=__doc__);q.add_argument("--asset-root",type=Path,required=True)
    q.add_argument("--recipe",type=Path,default=ROOT/"recipes.json");q.add_argument("--kind",action="append")
    q.add_argument("--out",type=Path,required=True);q.add_argument("--blender",required=True)
    a=q.parse_args();blender=shutil.which(a.blender);root=a.asset_root.resolve(strict=True);out=a.out.resolve()
    if not blender or out.exists() or out.is_relative_to(root):q.error("Choose actual Blender and a new output directory outside source assets")
    recipe=json.loads(a.recipe.read_text())
    for kind in a.kind or list(recipe):
        if not re.fullmatch(r"[A-Za-z0-9_-]+",kind) or kind not in recipe:q.error("Invalid recipe id")
        levels=recipe[kind]["levels"];names=[l["name"] for l in levels]
        if len(set(names))!=len(names) or any(not re.fullmatch(r"lod[1-9][0-9]*",name) for name in names):q.error("Invalid level directory names")
        for l in levels:
            if not (0<l["ratio"]<1 and 0<=l["angle"]<=30 and 0<l["max_surface_m"] and 0<l["max_uv_p95"] and 0<l["min_iou"]<=1 and 0<l["max_screen_px"]):
                q.error("Invalid quality threshold")
    out.mkdir(parents=True)
    for kind in a.kind or list(recipe):build_one(kind,recipe[kind],root,out/kind,blender)
if __name__=="__main__":main()