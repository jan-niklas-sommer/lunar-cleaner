"""Independent GLB-serialized validation + CPU screenshots of actual candidate meshes.

No native Bevy/collision or approval conclusions. Test exact authoring witnesses,
finite indexed geometry, measured closed COL faces, all 5 lane static AABBs,
real door neutral and sampled visible moving section clearance. Exclude only
intentional joints/material seams and transparent collider witness geometry.
"""
from pathlib import Path
import math, struct, json, hashlib, sys, tomllib
from collections import Counter
import itertools

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma

DATA=tomllib.loads((REPO/"docs/abnahme/E129-E130-station-authoring.toml").read_text(encoding="utf-8"))
LAYOUTS=[a for a in DATA["model_assets"] if "hangar" in a["asset_path"]]

def load(path):
    raw=path.read_bytes()
    magic,version,length=struct.unpack_from("<4sII",raw)
    assert (magic,version,length)==(b"glTF",2,len(raw))
    jn,jtype=struct.unpack_from("<I4s",raw,12); assert jtype==b"JSON"
    doc=json.loads(raw[20:20+jn]); bn,btype=struct.unpack_from("<I4s",raw,20+jn); assert btype==b"BIN\0"
    blob=raw[28+jn:28+jn+bn]
    assert len(blob)==bn and len(raw)==28+jn+bn
    return doc,blob

def accessor(d,b,i):
    a=d["accessors"][i]; v=d["bufferViews"][a["bufferView"]]
    n={"SCALAR":1,"VEC3":3}[a["type"]]
    fmt={5125:"I",5126:"f"}[a["componentType"]]
    o=v.get("byteOffset",0)+a.get("byteOffset",0)
    stride=v.get("byteStride",n*4)
    if n==1:return [struct.unpack_from("<"+fmt,b,o+j*stride)[0] for j in range(a["count"])]
    return [struct.unpack_from("<"+fmt*n,b,o+j*stride) for j in range(a["count"])]

def scene(doc,blob,pose=None):
    seen=set();node_pos={}; parent={}; meshes={}; names={}
    def visit(i,t=(0.,0.,0.),q=(0.,0.,0.,1.),p=None):
        assert i not in seen; seen.add(i); nd=doc["nodes"][i]
        assert "matrix" not in nd and "scale" not in nd
        pos=nd.get("translation",(0.,0.,0.))
        if pose is not None and i in pose:pos=pose[i]
        t=ma.add(t,ma.rotate(q,pos)); q=ma.compose(q,nd.get("rotation",(0.,0.,0.,1.)))
        node_pos[i]=(t,q); parent[i]=p
        names.setdefault(nd["name"],[]).append(i)
        if "mesh" in nd:
            for prim in doc["meshes"][nd["mesh"]]["primitives"]:
                assert prim.get("mode",4)==4
                pts=accessor(doc,blob,prim["attributes"]["POSITION"])
                norms=accessor(doc,blob,prim["attributes"]["NORMAL"])
                idx=accessor(doc,blob,prim["indices"])
                assert len(pts)==len(norms) and len(idx)%3==0 and pts and idx
                assert all(math.isfinite(x) for pts_ in (pts,norms) for v in pts_ for x in v)
                assert all(0<=j<len(pts) for j in idx)
                v=[ma.add(t,ma.rotate(q,a)) for a in pts]
                tr=[(v[idx[k]],v[idx[k+1]],v[idx[k+2]]) for k in range(0,len(idx),3)]
                assert all(ma.dot(ma.cross(ma.sub(b,a),ma.sub(c,a)),ma.cross(ma.sub(b,a),ma.sub(c,a)))>1e-14 for a,b,c in tr), (nd["name"],"degenerate")
                mat=doc["materials"][prim["material"]]
                meshes[i]=(v,tr,mat)
        for c in nd.get("children",[]):visit(c,t,q,i)
    for i in doc["scenes"][doc["scene"]]["nodes"]:visit(i)
    assert seen==set(range(len(doc["nodes"])))
    assert all(len(v)==1 for v in names.values()),[(k,v) for k,v in names.items() if len(v)>1]
    return node_pos,parent,meshes,{k:v[0] for k,v in names.items()}

def bounds(points):
    return tuple(min(p[i] for p in points) for i in range(3)),tuple(max(p[i] for p in points) for i in range(3))
def overlaps(a,b,tol=.0005):
    return all(a[0][i]<b[1][i]-tol and a[1][i]>b[0][i]+tol for i in range(3))
def zone(b):return tuple(b["min_xyz_m"]),tuple(b["max_xyz_m"])
def below(n,ancestor,parent):
    while n is not None:
        if n==ancestor:return True
        n=parent[n]
    return False

def pose_at(doc,blob,t):
    anim=doc["animations"][0];result={}
    for ch in anim["channels"]:
        assert ch["target"]["path"]=="translation"
        sp=anim["samplers"][ch["sampler"]]; ts=accessor(doc,blob,sp["input"]); val=accessor(doc,blob,sp["output"])
        assert len(ts)==len(val)==4 and ts==[0.,1.,2.,3.]
        k=min(len(ts)-2,max(0,int(t)));f=(t-ts[k])/(ts[k+1]-ts[k])
        result[ch["target"]["node"]]=tuple(a*(1-f)+b*f for a,b in zip(val[k],val[k+1]))
    return result

def verify(path,a):
    d,b=load(path); neutral=scene(d,b)
    pos,parents,meshes,names=neutral
    assert tuple(pos[names["HangarRoot"]][0])==(0,0,0)
    max_anchor_err=0.
    for name,p in a["marker_translations_xyz_m"].items():
        i=names[name]; assert i not in meshes
        e=math.dist(pos[i][0],p);max_anchor_err=max(max_anchor_err,e);assert e<=.00001,(name,e)
    for name,v in a["measured_zones"].items():
        p=pos[names[name+"_Min"]][0];q=pos[names[name+"_Max"]][0]
        lo,hi=zone(v);assert math.dist(p,lo)<.00001 and math.dist(q,hi)<.00001,name
    colliders=set()
    max_corner=0.;max_vol=0.
    for c in a["colliders"]:
        n=names[c["name"]];colliders.add(n)
        v,ts,mat=meshes[n]
        assert mat["alphaMode"]=="BLEND" and mat["pbrMetallicRoughness"]["baseColorFactor"][3]==0
        assert len(ts)==12
        origin=ma.mul(ma.add(*zone(c["bounds"])),.5)
        def key(x):return tuple(round(y*1000) for y in x)
        edges=Counter();vol=0
        for a1,b1,c1 in ts:
            for u,w in ((a1,b1),(b1,c1),(c1,a1)):edges[tuple(sorted((key(u),key(w))))]+=1
            vol+=ma.dot(ma.sub(a1,origin),ma.cross(ma.sub(b1,origin),ma.sub(c1,origin)))/6
        assert len(edges)==18 and set(edges.values())=={2},c["name"]
        assert len(set(key(p) for p in v))==8
        delta=abs(vol-c["enclosed_volume_m3"])
        assert vol>0 and delta<=c["allowed_volume_error_m3"],(c["name"],vol,delta)
        max_vol=max(max_vol,delta)
        for p in c["corners_xyz_m"]:
            e=min(math.dist(p,q) for q in v);assert e<.00001,(c["name"],e)
            max_corner=max(max_corner,e)
    assert len(colliders)==9
    # Visible reachable structural art and 5 true lanes, no imaginary floor plate.
    visible={i:row for i,row in meshes.items() if i not in colliders}
    assert len(visible)>3 and max(p[1] for v,_,_ in visible.values() for p in v)>=a["details"]["roof_top_y_m"]-.02
    vb={i:bounds(v) for i,(v,_,_) in visible.items()}
    for lane in a["hangar_lanes"]:
        zr=zone(lane["corridor"])
        errors=[d["nodes"][i]["name"] for i,bb in vb.items() if overlaps(bb,zr,tol=.02)]
        assert not errors,(lane["id"],"neutral blocks lane",errors)
        # Exact berth/corridor location witnesses and exits must themselves be in declared lane.
        for point in (lane["site_xyz_m"],lane["exit_xyz_m"]):
            assert all(zr[0][k]-.001<=point[k]<=zr[1][k]+.001 for k in range(3)),(lane["id"],point,zr)
    doors={}
    for j in a["moving_joints"]:
        r=names[j["name"]]; lane=next(x for x in a["hangar_lanes"] if x.get("door_sweep") and j["name"].endswith(x["id"]))
        members={i for i in visible if below(i,r,parents)}
        assert len(members)>=6 and math.dist(pos[r][0],j["recommended_pivot_xyz_m"])<.00001
        leaf=bounds([p for i in members for p in visible[i][0]])
        assert not overlaps(leaf,zone(lane["door_sweep"]),tol=.02),j["name"]
        doors[j["name"]]=(r,members,lane)
    assert len(doors)==3
    # Duplicate coplanar exact triangles check across visible exported meshes.
    keys=Counter(tuple(sorted(tuple(round(x,6) for x in p) for p in tri)) for _,ts,_ in visible.values() for tri in ts)
    assert max(keys.values())==1,"duplicate visible triangle"
    # Check actual moving panels for clear mechanical path, all seven intermediate
    # samples including fully closed/open, no penetration stationary solids.
    # This is deliberately AABB conservative for our axis-aligned box shapes. Door
    # shell + decorative attached stripe/seal are one attached group; overlap within
    # that slat assembly is intentional. Other lane travel remains open at all poses.
    samples=[0.,.125,.25,.5,.75,.875,1.,2.,2.25,2.5,2.75,3.]
    min_z_gap=math.inf
    tested=0
    anim_nodes={ch["target"]["node"] for ch in d["animations"][0]["channels"]}
    assert len(anim_nodes)==18
    static={i:v for i,v in vb.items() if not any(i in value[1] for value in doors.values())}
    for t in samples:
        pp,pr,mm,nn=scene(d,b,pose_at(d,b,t)); boxes={i:bounds(mm[i][0]) for i in visible}
        for door,(root,members,lane) in doors.items():
            slats=[i for i in anim_nodes if below(i,root,pr)]
            assert len(slats)==6
            groups=[(i,{k for k in members if below(k,i,pr)}) for i in slats]
            assert set.union(*(g for i,g in groups))==members
            group_boxes={i:bounds([p for k in g for p in mm[k][0]]) for i,g in groups}
            for (i,u),(j,w) in itertools.combinations(group_boxes.items(),2):
                gap=max(w[0][2]-u[1][2],u[0][2]-w[1][2])
                min_z_gap=min(gap,min_z_gap)
                assert gap>0,(door,t,"cross-track collision",gap)
            for i,g in groups:
                for k in g:
                    for s,sb in static.items():
                        if overlaps(boxes[k],sb,tol=.003):
                            raise AssertionError((door,t,"door-static intersection",d["nodes"][k]["name"],d["nodes"][s]["name"],boxes[k],sb))
                    # Above clearance at neutral, closed state intentionally closes this lane.
                    for other in a["hangar_lanes"]:
                        if other["id"]!=lane["id"]:
                            assert not overlaps(boxes[k],zone(other["corridor"]),tol=.02),(t,door,other["id"])
                    tested+=len(static)
            if t==1.:
                closed=bounds([p for k in members for p in mm[k][0]])
                assert closed[0][1]<=.02 and closed[1][1]>=lane["door_sweep"]["max_xyz_m"][1]-.02
                assert closed[0][0]<lane["door_sweep"]["min_xyz_m"][0] and closed[1][0]>lane["door_sweep"]["max_xyz_m"][0]
    return {"hash":hashlib.sha256(path.read_bytes()).hexdigest(),"size_bytes":path.stat().st_size,
            "nodes":len(d["nodes"]),"visible_meshes":len(visible),"triangle_count":sum(len(r[1]) for r in meshes.values()),
            "contract_markers":len(a["marker_translations_xyz_m"]),"max_marker_error_m":max_anchor_err,
            "closed_colliders":len(colliders),"max_corner_error_m":max_corner,"max_volume_error_m3":max_vol,
            "neutral_corridors_free":len(a["hangar_lanes"]),"neutral_door_sweeps_free":len(doors),
            "door_motion_samples":samples,"door_static_aabb_pairs_checked":tested,
            "minimum_moving_track_gap_m":min_z_gap,"duplicate_visible_triangles":0,
            "notes":"Candidate only. Exact model geometry/anchors inspected; CPU conservative bounds, not native live E109 or Coop acceptance."}

def render(path,pose,view,output,subset=None):
    # Reopen actual serialized meshes; only omit explicitly transparent collider witnesses.
    # Use standard depth-buffer projection of actual triangles and exported material colors.
    d,b=load(path)
    _,_,meshes,names=scene(d,b,pose_at(d,b,pose))
    m=ma.Model("Independent GLB view")
    for i,(v,ts,mat) in meshes.items():
        pbr=mat["pbrMetallicRoughness"]
        if pbr["baseColorFactor"][3]<.01:continue
        name=d["nodes"][i]["name"]
        if subset and not subset(name):continue
        color=tuple(pbr["baseColorFactor"][:3]);ma.PAL["snapshot:"+mat["name"]]=(color,pbr["metallicFactor"],pbr["roughnessFactor"])
        k=m.node(name);tris=[]
        for a,c,e in ts:
            tris.append((a,c,e,ma.unit(ma.cross(ma.sub(c,a),ma.sub(e,a)))))
        m.primitives.append((k,tris,"snapshot:"+mat["name"]))
    m.preview(output,view)

if __name__=="__main__":
    report={}
    out=HERE/"review";out.mkdir(exist_ok=True)
    for a in LAYOUTS:
        path=HERE/Path(a["asset_path"]).name; rec=verify(path,a);report[path.stem]=rec
        print(path.stem, json.dumps(rec),flush=True)
        for label,view in (("overview",(.95,.50,1.9)),("rear",(-1.4,.8,-1.7)),("front",(0,.07,1))):
            render(path,0.,view,out/(path.stem+"_"+label+".png"))
        # Candidate actual door assembly multi-pose comparison with near-level front view.
        for p,label in ((.5,"half"),(1.,"closed")):
            render(path,p,(.70,.13,1.9),out/(path.stem+"_doors_"+label+".png"))
        # Detailed isolated actual Robot Left door parts: no fake generated detail mesh.
        # This lets the reviewer see the telescopic tracks, door label, weather hood,
        # and bottom trim at useful scale instead of a few pixels in the 28m overview.
        sel=lambda s:s.startswith("RobotLeft ") or s.startswith("Badge_2_")
        for p,label in ((0.,"open"),(.5,"half"),(1.,"closed")):
            render(path,p,(.56,.14,1.9),out/(path.stem+"_detail_"+label+".png"),sel)
    (HERE/"manifest.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
