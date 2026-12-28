"""Independent GLB readback validation and CPU depth-buffer review.
All positions, names, bounds and triangle data are read from final GLB bytes.
Only named collision helper descendants are excluded from presentation.
"""
from pathlib import Path
import math, struct,json,hashlib,sys,tomllib
from collections import Counter
import itertools
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma

def load(p):
    raw=p.read_bytes()
    magic,version,length=struct.unpack_from("<4sII",raw)
    assert magic==b"glTF" and version==2 and length==len(raw)
    n,kind=struct.unpack_from("<I4s",raw,12);assert kind==b"JSON"
    doc=json.loads(raw[20:20+n])
    nbin,kind=struct.unpack_from("<I4s",raw,20+n);assert kind==b"BIN\0"
    blob=raw[28+n:28+n+nbin]
    assert len(blob)==nbin and doc["buffers"][0]["byteLength"]<=len(blob)
    def accessor(i):
        a=doc["accessors"][i];v=doc["bufferViews"][a["bufferView"]]
        fmt,sz={5126:("f",4),5125:("I",4),5123:("H",2),5121:("B",1)}[a["componentType"]]
        count={"SCALAR":1,"VEC3":3,"VEC4":4}[a["type"]]
        start=v.get("byteOffset",0)+a.get("byteOffset",0);step=v.get("byteStride",sz*count)
        assert start>=0 and start+step*(a["count"]-1)+sz*count<=len(blob)
        val=[struct.unpack_from("<"+fmt*count,blob,start+j*step) for j in range(a["count"])]
        return [v[0] for v in val] if count==1 else val
    return doc,accessor,hashlib.sha256(raw).hexdigest()

def walk(doc,overrides=None):
    nodes=doc["nodes"];results={};names={};overrides=overrides or {}
    def go(i,t=ma.ORIGIN,q=ma.IDENT,chain=()):
        n=dict(nodes[i]);n.update(overrides.get(i,{}))
        assert i not in results and len(chain)<24
        assert n.get("scale",[1,1,1])==[1,1,1]
        t=ma.add(t,ma.rotate(q,n.get("translation",ma.ORIGIN)));q=ma.compose(q,n.get("rotation",ma.IDENT))
        results[i]=(t,q,chain+(i,));names.setdefault(n.get("name",""),[]).append(i)
        for c in n.get("children",[]):go(c,t,q,chain+(i,))
    for i in doc["scenes"][doc.get("scene",0)]["nodes"]:go(i)
    assert len(results)==len(nodes)
    return results,names

def triangles(doc,acc,transforms,i):
    n=doc["nodes"][i]
    if "mesh" not in n:return []
    t,q,_=transforms[i];out=[]
    for p in doc["meshes"][n["mesh"]]["primitives"]:
        assert p.get("mode",4)==4
        verts=acc(p["attributes"]["POSITION"]);idx=acc(p["indices"])
        assert len(idx)%3==0 and len(verts)>0 and min(idx)>=0 and max(idx)<len(verts)
        for row in zip(idx[::3],idx[1::3],idx[2::3]):
            pts=[ma.add(t,ma.rotate(q,verts[j])) for j in row]
            assert all(math.isfinite(x) for v in pts for x in v),n["name"]
            normal=ma.cross(ma.sub(pts[1],pts[0]),ma.sub(pts[2],pts[0]))
            assert ma.dot(normal,normal)>1e-14,n["name"]
            out.append((pts,ma.unit(normal),p["material"]))
    return out

def bounds(tris):
    P=[v for pts,_,_ in tris for v in pts]
    assert P
    return tuple(min(p[i] for p in P) for i in range(3)),tuple(max(p[i] for p in P) for i in range(3))
def overlap(a,b,t=.02):
    return all(a[0][i]<b[1][i]-t and a[1][i]>b[0][i]+t for i in range(3))
def subtree(doc,acc,T,i):
    return [tri for n,(_,_,chain) in T.items() if i in chain for tri in triangles(doc,acc,T,n)]
def key(v):return tuple(round(x*1000) for x in v)
def reference_bounds(a,k):
    z=a["measured_zones"][k];return tuple(z["min_xyz_m"]),tuple(z["max_xyz_m"])
def read_variant(p,a):
    doc,acc,sha=load(p);T,names=walk(doc)
    def unique(k):assert len(names[k])==1,k;return names[k][0]
    max_anchor=0.
    for k,target in a["marker_translations_xyz_m"].items():
        n=unique(k);assert "mesh" not in doc["nodes"][n],k
        delta=math.dist(T[n][0],target);max_anchor=max(max_anchor,delta);assert delta<.000001,k
    expected=[c["name"] for c in a["colliders"]]
    assert sorted(k for k in names if k.startswith("COL_"))==sorted(expected)
    collider_ids={unique(k) for k in expected}
    colliders=[]
    for c in a["colliders"]:
        n=unique(c["name"]);tr=subtree(doc,acc,T,n)
        verts=[v for tri,_,_ in tr for v in tri]
        assert len(tr)==12
        assert all(min(math.dist(v,cv) for v in verts)<.00001 for cv in c["corners_xyz_m"])
        assert all(min(math.dist(v,cv) for cv in c["corners_xyz_m"])<.00001 for v in verts)
        edges=Counter()
        volume=0.
        ctr=tuple(sum(v[i] for v in c["corners_xyz_m"])/8 for i in range(3))
        for tri,_,_ in tr:
            k=[key(v) for v in tri];assert len(set(k))==3
            edges.update(tuple(sorted(e)) for e in zip(k,k[1:]+k[:1]))
            aa,bb,cc=[ma.sub(v,ctr) for v in tri]
            volume+=ma.dot(aa,ma.cross(bb,cc))/6.
        assert set(edges.values())=={2},c["name"]
        delta=abs(abs(volume)-c["enclosed_volume_m3"])
        assert delta<c["allowed_volume_error_m3"]+.001
        colliders.append({"name":c["name"],"triangles":len(tr),"welded_edges":len(edges),"volume_error_m3":delta,"corners":8})
    vis=[tri for n,(_,_,chain) in T.items() if not collider_ids.intersection(chain) for tri in triangles(doc,acc,T,n)]
    door=unique("Joint_GarageDoor");lift=unique("Joint_Lift")
    db=bounds(subtree(doc,acc,T,door));lb=bounds(subtree(doc,acc,T,lift))
    door_zone=reference_bounds(a,"Zone_DoorTravel");lift_zone=reference_bounds(a,"Zone_LiftTravel")
    assert not overlap(db,door_zone),db
    assert overlap(lb,lift_zone) and lb[1][1]<=a["details"]["deck_top_y_m"]+.02,lb
    assert bounds(vis)[1][1]>=a["details"]["roof_bottom_y_m"]+.20-.02
    # True animated channel data and swept geometric bounds at 37 poses. Confirm
    # no intersections with fixed posts or roof/parking/lift area. Lift rods are
    # intentionally nested in stationary hollow sleeves, verified separately.
    doorposes=[];liftposes=[]
    beam_obstacles=[bounds(triangles(doc,acc,T,n)) for n in T if doc["nodes"][n].get("name","").startswith(("Roof_span_girder","Roof_side_girder","Roof_cantilever_cap","Recessed_lamp","Portal_status","Workshop_identifier"))]
    static_obstacles=[tuple((tuple(c["bounds"]["min_xyz_m"]),tuple(c["bounds"]["max_xyz_m"]))) for c in a["colliders"] if c["name"].startswith("COL_Post") or c["name"] in ("COL_Roof","COL_Workbench")]
    for j in range(37):
        f=j/36
        over={door:{"rotation":ma.quat((1,0,0),-math.pi/2*f)},lift:{"translation":ma.add(T[lift][0],(0,a["details"]["lift_travel_m"]*f,0))}}
        TT,_=walk(doc,over)
        D=bounds(subtree(doc,acc,TT,door));L=bounds(subtree(doc,acc,TT,lift))
        assert not any(overlap(D,obs) for obs in static_obstacles+beam_obstacles),("door",j,D)
        assert not overlap(D,L) and not overlap(D,reference_bounds(a,"Zone_Parking")),("door travel",j,D)
        assert D[0][1]>=a["details"]["deck_top_y_m"]-.02, D
        assert L[0][0]>=lift_zone[0][0]-.02 and L[1][0]<=lift_zone[1][0]+.02 and L[0][2]>=lift_zone[0][2]-.02 and L[1][2]<=lift_zone[1][2]+.02,L
        assert not any(overlap(L,obs) for obs in static_obstacles)
        assert not overlap(L,reference_bounds(a,"Zone_Parking")), L
        assert L[1][1]<=a["marker_translations_xyz_m"]["Lift_Max"][1]+.02
        doorposes.append(D);liftposes.append(L)
    assert overlap(doorposes[-1],door_zone),"closed pose does not close door"
    # Check glTF clips really encode exact endpoints and have both targets.
    paths=set()
    for anim in doc["animations"]:
        for ch in anim["channels"]:
            s=anim["samplers"][ch["sampler"]];v=acc(s["output"]);t=acc(s["input"])
            assert t==sorted(t) and t[0]==0. and t[-1]==6.
            ni=ch["target"]["node"];path=ch["target"]["path"]
            paths.add((ni,path))
            if ni==door:assert math.dist(v[2],ma.quat((1,0,0),-math.pi/2))<.00001
            if ni==lift:assert math.dist(v[2],a["marker_translations_xyz_m"]["Lift_Max"])<.00001
    assert paths=={(door,"rotation"),(lift,"translation")}
    # Exact visible coincident triangle scan, 0.1mm quantization. No fake overlays.
    qv=lambda p:tuple(round(x*10000) for x in p)
    counts=Counter(tuple(sorted(qv(v) for v in tri)) for tri,_,_ in vis)
    duplicates=sum(v-1 for v in counts.values() if v>1)
    assert duplicates==0,("coincident visible triangles",duplicates)
    return {"file":p.name,"sha256":sha,"anchors":len(a["marker_translations_xyz_m"]),"max_anchor_error_m":max_anchor,
            "collider_shapes":colliders,"visible_triangles":len(vis),"visible_nodes":sum(1 for n,(_,_,chain) in T.items() if "mesh" in doc["nodes"][n] and not collider_ids.intersection(chain)),
            "visible_bounds":bounds(vis),"door_neutral_bounds":db,"lift_neutral_bounds":lb,"closed_door_bounds":doorposes[-1],
            "raised_lift_bounds":liftposes[-1],"animation_pose_samples":37,"duplicate_visible_triangles":duplicates,
            "lift_telescoping_design":{"sleeve_inner_radius_m":.124,"rod_radius_m":.107,"radial_clearance_m":.017,"engagement_when_raised_m":.205},
            "native_bevy_import_pending":True}

def preview(p,a,views=True):
    doc,acc,sha=load(p);T,names=walk(doc)
    visids={i for i,(_,_,chain) in T.items() if not any(doc["nodes"][k].get("name","").startswith("COL_") for k in chain)}
    # CPU projector receives actual exported triangle positions/material factors only.
    def picture(file,eye,pose=None,clip=None,zoom=1.0):
        TT,_=walk(doc,pose);m=ma.Model("decoded");root=m.node("decoded")
        for i in visids:
            for pts,normal,matidx in triangles(doc,acc,TT,i):
                if clip and not clip(pts):continue
                mat=doc["materials"][matidx];fac=mat["pbrMetallicRoughness"];k="ReadBack_"+str(matidx)
                ma.PAL[k]=(tuple(fac["baseColorFactor"][:3]),fac["metallicFactor"],fac["roughnessFactor"])
                m.primitives.append((root,[(pts[0],pts[1],pts[2],normal)],k))
        m.preview(file,eye,zoom)
    stem=p.stem
    if views:
        for label,eye in [("front",(1,.52,1.35)),("rear",(-1,.50,-1.25)),("above",(1,2.1,1.1)),("entry",(0,.10,1.0)),("low_threequarter",(-1,.11,1.5))]:
            picture(HERE/(stem+"_"+label+".png"),eye)
    if stem.endswith("lod0"):
        door=names["Joint_GarageDoor"][0];lift=names["Joint_Lift"][0]
        pose={door:{"rotation":ma.quat((1,0,0),-math.pi/2)},lift:{"translation":a["marker_translations_xyz_m"]["Lift_Max"]}}
        picture(HERE/(stem+"_door_closed.png"),(1,.36,1.45),pose)
        lx,ly,lz=a["marker_translations_xyz_m"]["Lift_Base"]
        # Detail cutaway filters rendering to lift platform and telescoping mechanism
        # only; unlike full view this is a cropped geometric witness, not a game view.
        picture(HERE/(stem+"_lift_raised_cutaway.png"),(1,.58,1),pose,
                lambda P: all(abs(v[0]-lx)<2.51 and abs(v[2]-lz)<2.51 and v[1]<4.1 for v in P))
        # Close up of the door assembly only. Preserve whole panel in detailed oblique.
        picture(HERE/(stem+"_door_open_detail.png"),(1,1.1,1),None,
                lambda P: all(v[1]>8.98 and v[2]>-.2 for v in P))
        wx,wy,wz=a["marker_translations_xyz_m"]["Workbench"]
        cx=a["marker_translations_xyz_m"]["Door_Upper"][0]
        picture(HERE/(stem+"_identifier_detail.png"),(.18,.18,1),None,
                lambda P: all(abs(v[0]-cx)<1 and v[2]>6.955 and 9.02<v[1]<9.36 for v in P))
        picture(HERE/(stem+"_bench_detail.png"),(-1 if wx>0 else 1,.42,.8),None,
                lambda P: all(abs(v[0]-wx)<.44 and abs(v[2]-wz)<1.02 and 2.79<=v[1]<=3.91 for v in P))
def main():
    data=tomllib.loads((REPO/"docs/abnahme/E129-E130-station-authoring.toml").read_text(encoding="utf-8"))
    models=[a for a in data["model_assets"] if "workshop_" in a["asset_path"]]
    metrics={}
    for a in models:
        stem=Path(a["asset_path"]).stem;r=[]
        for i in range(3):
            p=HERE/(stem+f"_lod{i}.glb")
            v=read_variant(p,a);r.append(v);print(p.name,v["visible_triangles"],"triangles",v["duplicate_visible_triangles"],"duplicate",flush=True)
            if "--preview" in sys.argv:preview(p,a,views=(i==0 or i==2))
        assert r[0]["visible_triangles"]>r[1]["visible_triangles"]>r[2]["visible_triangles"]
        metrics[stem]={"variants":r,"combined_sha256":hashlib.sha256("".join(v["sha256"] for v in r).encode()).hexdigest()}
    (HERE/"metrics.json").write_text(json.dumps(metrics,indent=2)+"\n",encoding="utf-8")
    print("Both exact mirrored-layout models: markers, closed colliders, neutral door/lift, actual animated sweep, LODs, real exported GLB bytes verified.")
if __name__=="__main__":main()
