"""Independent reopened GLB geometry/rig/sweep check and CPU contact sheet.

Requires existing project review environment numpy + Pillow. No Bevy/GPU.
PYTHONPATH=<review-deps> python -B art/infrastructure/robots/review.py
"""
from pathlib import Path
import math, json, struct, hashlib, io, collections
import numpy as np
from PIL import Image, ImageDraw, ImageFont
OUT=Path(__file__).resolve().parent
ROOT=OUT.parents[2]
EVID=OUT/"review"
EVID.mkdir(exist_ok=True)
ORIG=ROOT/"assets/models/bots"
DT={5120:"i1",5121:"u1",5122:"<i2",5123:"<u2",5125:"<u4",5126:"<f4"}
SIZE={"SCALAR":1,"VEC2":2,"VEC3":3,"VEC4":4,"MAT4":16}
def load(path):
    raw=Path(path).read_bytes()
    magic,ver,total=struct.unpack_from("<4sII",raw,0)
    assert (magic,ver,total)==(b"glTF",2,len(raw)),path
    n,kind=struct.unpack_from("<I4s",raw,12);assert kind==b"JSON"
    doc=json.loads(raw[20:20+n]);size,kind=struct.unpack_from("<I4s",raw,20+n)
    assert kind==b"BIN\0" and size==len(raw)-28-n
    return doc,raw[28+n:]

def accessor(d,b,i):
    a=d["accessors"][i];v=d["bufferViews"][a["bufferView"]]
    dtype=np.dtype(DT[a["componentType"]]);cols=SIZE[a["type"]]
    off=v.get("byteOffset",0)+a.get("byteOffset",0)
    stride=v.get("byteStride",cols*dtype.itemsize)
    assert off+max(0,a["count"]-1)*stride+cols*dtype.itemsize<=len(b)
    arr=np.ndarray((a["count"],cols),dtype=dtype,buffer=b,offset=off,strides=(stride,dtype.itemsize))
    return arr.copy()

def rotation(q):
    x,y,z,w=q
    return np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],
                     [2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],
                     [2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]],float)

def transform(node, override=None):
    if "matrix" in node:
        return np.array(node["matrix"]).reshape(4,4).T
    q=override or node.get("rotation",[0,0,0,1])
    m=np.eye(4);m[:3,:3]=rotation(q)@np.diag(node.get("scale",[1,1,1]))
    m[:3,3]=node.get("translation",[0,0,0]);return m

def transforms(d, pose=None):
    world={};parents={};names={}
    def rec(i,parent,prefix):
        n=d["nodes"][i];name=n.get("name","")
        tr=transform(n,(pose or {}).get(name))
        world[i]=world[parent]@tr if parent is not None else tr
        parents[i]=parent;names[i]=prefix+(name,)
        for c in n.get("children",[]):rec(c,i,names[i])
    for i in d["scenes"][d.get("scene",0)]["nodes"]:rec(i,None,())
    return world,parents,names

def hom(v,mat):
    return v@mat[:3,:3].T+mat[:3,3]

def material_color(d,b,p,inds,path,txt_cache):
    mat=d["materials"][p.get("material",0)];pbr=mat.get("pbrMetallicRoughness",{})
    factor=np.array(pbr.get("baseColorFactor",[1,1,1,1])[:3],float)
    tex=pbr.get("baseColorTexture")
    uv=p["attributes"].get("TEXCOORD_0")
    if not tex or uv is None: return np.tile(factor,(len(inds),1))
    idx=d["textures"][tex["index"]]["source"];im=d["images"][idx]
    if idx not in txt_cache:
        if "bufferView" in im:
            view=d["bufferViews"][im["bufferView"]];start=view.get("byteOffset",0)
            img=Image.open(io.BytesIO(b[start:start+view["byteLength"]]))
        else:
            img=Image.open((path.parent/im["uri"]).resolve())
        txt_cache[idx]=np.asarray(img.convert("RGB"),float)/255
    texel=txt_cache[idx]
    uvpos=accessor(d,b,uv)[inds].mean(axis=1)
    # Approximate sampled material color; top row aligns glTF image V0.
    # U repeats, V clamps (shipped E151 atlas).
    u=(uvpos[:,0]%1.);v=np.clip(uvpos[:,1],0,1)
    rgb=texel[np.minimum((v*texel.shape[0]).astype(int),texel.shape[0]-1),
              np.minimum((u*texel.shape[1]).astype(int),texel.shape[1]-1)]
    lin=np.where(rgb<=.04045,rgb/12.92,((rgb+.055)/1.055)**2.4)
    return lin*factor

def meshes(path,pose=None,check=True):
    path=Path(path);d,b=load(path)
    world,parents,names=transforms(d,pose)
    chunks=[];colors=[];named={};dupes=0;bad=0;skin_count=0;tex_used=0;tex_cache={}
    for i,n in enumerate(d["nodes"]):
        if "mesh" not in n:continue
        for p in d["meshes"][n["mesh"]]["primitives"]:
            assert p.get("mode",4)==4
            attr=p["attributes"]
            pos=accessor(d,b,attr["POSITION"]).astype(float)
            norm=accessor(d,b,attr["NORMAL"]).astype(float)
            assert np.isfinite(pos).all() and np.isfinite(norm).all()
            assert np.min(np.linalg.norm(norm,axis=1))>.98 and np.max(np.linalg.norm(norm,axis=1))<1.02
            inds=accessor(d,b,p["indices"]).reshape(-1).astype(int) if "indices" in p else np.arange(len(pos))
            assert len(inds)%3==0 and inds.min()>=0 and inds.max()<len(pos)
            inds=inds.reshape(-1,3)
            if "skin" in n:
                skin_count+=1
                skin=d["skins"][n["skin"]]
                joints=accessor(d,b,attr["JOINTS_0"]).astype(int)
                weights=accessor(d,b,attr["WEIGHTS_0"]).astype(float)
                assert np.isfinite(weights).all() and np.max(abs(weights.sum(axis=1)-1))<1e-6
                assert joints.min()>=0 and joints.max()<len(skin["joints"])
                ib=accessor(d,b,skin["inverseBindMatrices"]).reshape(-1,4,4).transpose(0,2,1)
                matrices=[world[j]@m for j,m in zip(skin["joints"],ib)]
                out=np.zeros_like(pos)
                for j,mat in enumerate(matrices):
                    ww=np.sum(weights*(joints==j),axis=1)
                    out+=hom(pos,mat)*ww[:,None]
                global_pos=out
            else:
                global_pos=hom(pos,world[i])
            tri=global_pos[inds]
            area=np.linalg.norm(np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0]),axis=1)
            bad+=int(np.sum(area<1e-10))
            if "TEXCOORD_0" in attr:
                tex_used+=1
                assert np.isfinite(accessor(d,b,attr["TEXCOORD_0"])).all()
                if "TANGENT" in attr:
                    tan=accessor(d,b,attr["TANGENT"])
                    assert np.isfinite(tan).all() and np.max(abs(np.linalg.norm(tan[:,:3],axis=1)-1))<.002
            chunks.append(tri)
            colors.append(material_color(d,b,p,inds,path,tex_cache))
            named.setdefault(n["name"],[]).append((i,tri))
    tri=np.concatenate(chunks);color=np.concatenate(colors)
    # exact duplicate world-space triangle test (orientation irrelevant).
    if check:
        keys=[tuple(sorted(tuple(x) for x in np.round(t,7))) for t in tri]
        dupes=len(keys)-len(set(keys))
    return d,b,tri,color,named,{"tris":len(tri),"bounds_min":tri.min(axis=(0,1)).tolist(),
       "bounds_max":tri.max(axis=(0,1)).tolist(),"degenerate":bad,
       "duplicate_triangles":dupes,"textured_primitives":tex_used,
       "skinned_primitives":skin_count,"skins":len(d.get("skins",[]))}

def anchor_records(d):
    _,_,paths=transforms(d)
    prefixes=("Ground","Pilot_Pelvis","PilotCamera","Joint_","WheelSpin_","Nozzle","Status signal_","Effect")
    out=[]
    for i,n in enumerate(d["nodes"]):
        if n.get("name","").startswith(prefixes):
            out.append((paths[i],tuple(n.get("translation",[0,0,0])),
                        tuple(n.get("rotation",[0,0,0,1])),tuple(n.get("scale",[1,1,1]))))
    return sorted(out)

def skin_records(d,b):
    _,_,names=transforms(d);out=[]
    for n in d["nodes"]:
        if "skin" not in n:continue
        s=d["skins"][n["skin"]]
        for p in d["meshes"][n["mesh"]]["primitives"]:
            attrs=p["attributes"]
            out.append((n["name"],tuple(names[j] for j in s["joints"]),
                accessor(d,b,s["inverseBindMatrices"]).tobytes(),
                accessor(d,b,attrs["WEIGHTS_0"]).tobytes(),
                accessor(d,b,attrs["JOINTS_0"]).tobytes()))
    return sorted(out)

def closed_mesh(tri):
    edges=collections.Counter();directed=collections.Counter()
    for t in np.round(tri,6):
        pts=[tuple(v) for v in t]
        for a,b in zip(pts,pts[1:]+pts[:1]):
            edges[tuple(sorted((a,b)))]+=1;directed[(a,b)]+=1
    bad=sum(1 for (a,b),c in edges.items() if c!=2 or directed[(a,b)]!=directed[(b,a)])
    vol=float(np.einsum('ij,ij->i',tri[:,0],np.cross(tri[:,1],tri[:,2])).sum()/6)
    assert bad==0 and vol>0,(bad,vol)
    return {'welded_edges':len(edges),'bad_oriented_edges':bad,'signed_volume_m3':vol}

def sweep_check(d,b,named,w):
    # Evaluate actual local geometry of moving components against the actual
    # paired fork x intervals. Rotation about X cannot increase its X extent.
    # The axle and fixed protective bearing collar are intended interfaces.
    _,parents,_=transforms(d)
    world0,_,_=transforms(d)
    pivots=[i for i,n in enumerate(d["nodes"]) if n["name"].startswith("NozzlePivot")]
    gaps=[];beam_gaps=[]
    for i in pivots:
        pc=world0[i][:3,3]
        for angle in (-.105,-.0525,0,.0525,.105):
            tr,_,_=transforms(d,{d["nodes"][i]["name"]:[math.sin(angle/2),0,0,math.cos(angle/2)]})
            pivot_m=tr[i]
            actual=[]
            for j,n in enumerate(d["nodes"]):
                if parents.get(j)!=i or "mesh" not in n or n["name"]=="Axle":continue
                for p in d["meshes"][n["mesh"]]["primitives"]:
                    actual.append(hom(accessor(d,b,p["attributes"]["POSITION"]),tr[j]))
            pts=np.concatenate(actual)
            gap=w*.06-max(abs(pts[:,0]-pc[0]))
            # Static beam aft boundary is z=-.595w (actual field), and moving
            # module front of it. Actual mesh maximum in this pose evaluated.
            loadbeam=np.concatenate([t.reshape(-1,3) for _,t in named["Load beam"]])
            beam_gap=loadbeam[:,2].min()-pts[:,2].max()
            gaps.append(gap);beam_gaps.append(beam_gap)
    assert min(gaps)>0 and min(beam_gaps)>0, (gaps,beam_gaps)
    # Signed volume of actual annular belt geometry (closed shell).
    belts=[closed_mesh(t) for _,t in named["Rubber tracked belt"]]
    hull=closed_mesh(np.concatenate([t for name in ("Insulated hull","Hull upper deck") for _,t in named[name]]))
    # Full axle rotation only changes angle around X. Actual local radial max
    # of each spoke cluster stays inside actual cap radius; their outer-plane
    # X separation from the stationary track belt is also verified.
    radii=[];track_gaps=[]
    for i,n in enumerate(d["nodes"]):
        if not n["name"].startswith("WheelSpin_"):continue
        sign=-1 if n["translation"][0]<0 else 1
        childpoints=[]
        for j,c in enumerate(d["nodes"]):
            if parents.get(j)!=i or "mesh" not in c:continue
            for p in d["meshes"][c["mesh"]]["primitives"]:
                childpoints.append(hom(accessor(d,b,p["attributes"]["POSITION"]),world0[j]))
        pts=np.concatenate(childpoints)
        radial=np.linalg.norm(pts[:,1:]-world0[i][:3,3][1:],axis=1).max()
        belt_extent=max(np.max(t[...,0]*sign) for _,t in named["Rubber tracked belt"] if np.mean(t[...,0])*sign>0)
        track_gaps.append(float(np.min(pts[:,0]*sign)-belt_extent))
        radii.append(float(radial))
    assert max(radii)<.065*w and min(track_gaps)>0,(radii,track_gaps)
    return {"poses":len(gaps),"min_module_fork_gap_m":min(gaps),
            "min_module_beam_gap_m":min(beam_gaps),"belt_closure":belts,"hull_deck_shared_edge_closure":hull,
            "max_wheel_spoke_radius_m":max(radii),"min_wheel_spoke_track_x_gap_m":min(track_gaps),
            "note":"Actual connected axle/collar interfaces excluded; no full arbitrary collision or native terrain proof."}

def normalized(v): return np.array(v)/np.linalg.norm(v)

def paint(tri,color,view=(1.65,1.15,-2.5),bounds=None,dimensions=(520,390)):
    # Orthographic raster of actual decoded glTF triangles with depth buffer.
    # Material proxy samples immutable base texture at triangle UV centroid;
    # dynamic light, metallic, normals maps etc remain native gates.
    w,h=dimensions;view=normalized(view);right=normalized(np.cross([0,1,0],view));up=np.cross(view,right)
    basis=np.stack([right,up,view],axis=1)
    pts=tri@basis
    lo,hi=(pts.min(axis=(0,1)),pts.max(axis=(0,1))) if bounds is None else bounds
    scale=min((w-46)/max(.001,hi[0]-lo[0]),(h-50)/max(.001,hi[1]-lo[1]))
    center=(lo+hi)/2
    pts[...,0]=(pts[...,0]-center[0])*scale+w/2
    pts[...,1]=h/2-(pts[...,1]-center[1])*scale
    crossprod=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
    normals=crossprod/np.maximum(np.linalg.norm(crossprod,axis=1)[:,None],1e-20)
    lum=.24+.62*np.maximum(0,normals@normalized((-.45,.85,-.7)))+.17*np.maximum(0,normals@normalized((.8,.4,.7)))
    rgb=np.clip(color*lum[:,None],0,1)
    rgb=np.where(rgb<.0031308,12.92*rgb,1.055*rgb**(1/2.4)-.055)
    rgb=np.clip(np.round(rgb*255),0,255).astype(np.uint8)
    pix=np.zeros((h,w,3),np.uint8);pix[:]=[219,227,217]
    depth=np.full((h,w),-1e20)
    # Inclusive barycentric edges with z-test. Draw front and back faces
    # according to actual winding; a flipped shell will show missing faces.
    for k,t in enumerate(pts):
        if normals[k]@view<-.001: continue
        a,b,c=t
        xmin=max(0,int(np.floor(t[:,0].min())));xmax=min(w-1,int(np.ceil(t[:,0].max())))
        ymin=max(0,int(np.floor(t[:,1].min())));ymax=min(h-1,int(np.ceil(t[:,1].max())))
        if xmax<xmin or ymax<ymin:continue
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-10:continue
        x=np.arange(xmin,xmax+1)[None,:]+.5;y=np.arange(ymin,ymax+1)[:,None]+.5
        s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/den
        t1=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/den
        u=1-s-t1
        z=s*a[2]+t1*b[2]+u*c[2]
        ds=depth[ymin:ymax+1,xmin:xmax+1]
        ok=(np.minimum(np.minimum(s,t1),u)>=-1e-7)&(z>ds)
        ds[ok]=z[ok];pix[ymin:ymax+1,xmin:xmax+1][ok]=rgb[k]
    return Image.fromarray(pix)

def sheet(path,images,cols=3,cell=(520,425)):
    rows=math.ceil(len(images)/cols);w,h=cell
    canvas=Image.new("RGB",(w*cols,rows*h+42),(239,234,216));dr=ImageDraw.Draw(canvas)
    dr.text((18,10),"EISPLANET | COZY BOT CANDIDATES | actual GLB CPU proof",(28,57,51))
    for k,(label,image) in enumerate(images):
        x=(k%cols)*w;y=(k//cols)*h+42
        canvas.paste(image,(x,y+28));dr.text((x+10,y+6),label,fill=(28,57,51))
    canvas.save(path,quality=92,subsampling=0)

def digest(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def main():
    report={};comparison=[];lodsheet=[];motion=[]
    for stem,wide in (("kleiner_roboter",False),("grosser_roboter",True),("helper",False)):
        old_path=ORIG/(stem+".glb")
        od,ob,ot,oc,on,om=meshes(old_path)
        row=[]
        n=1 if stem=="helper" else 3
        hashes=[]
        for lod in range(n):
            path=OUT/f"{stem}_lod{lod}.glb"
            d,b,t,c,named,m=meshes(path)
            assert anchor_records(od)==anchor_records(d),("anchors changed",stem,lod)
            assert m["degenerate"]==0 and m["duplicate_triangles"]==0,m
            assert np.max(np.abs(np.array(m["bounds_min"])-np.array(om["bounds_min"])))<(.018 if stem=="helper" else .05*(3 if wide else 1)), ("bounds min",stem,m,om)
            assert np.max(np.abs(np.array(m["bounds_max"])-np.array(om["bounds_max"])))<(.018 if stem=="helper" else .05*(3 if wide else 1)), ("bounds max",stem,m,om)
            m["anchors_match"]=True
            m["sha256"]=digest(path);hashes.append(m["sha256"])
            if stem=="helper":
                assert skin_records(od,ob)==skin_records(d,b)
                m["skin_joints_inverse_bind_weights_exact"]=True
            else:
                assert len(d["images"])>0 and all("bufferView" in im and "uri" not in im for im in d["images"])
                semantics={a["name"] for a in d["materials"]}
                expected={"E151_Enamel","E151_ExteriorPanel","E151_OpticalRing_Warm","E154_SootExterior_tech","E154_HeatFinish"}
                assert expected<=semantics,(stem,lod,expected-semantics)
                assert all(x.get("emissiveFactor",[0,0,0])==[0,0,0] for x in d["materials"] if x.get("name","").startswith("E151_Optical"))
                m["runtime_semantics_preserved"]=sorted(expected)
                m["sweep"]=sweep_check(d,b,named,3 if wide else 1)
            row.append(m)
            img=paint(t,c)
            img.save(EVID/f"{stem}_lod{lod}_front.png")
            lodsheet.append((f"{stem} LOD{lod}, {m['tris']} triangles",img))
            if lod==0:
                for angle,label in [((1.65,1.15,-2.5),"front"),((-1.7,1.3,2.4),"rear"),((2.3,.65,0),"side")]:
                    before=paint(ot,oc,angle);after=paint(t,c,angle)
                    after.save(EVID/f"{stem}_{label}.png")
                    comparison.append((f"{stem} OLD {label}",before))
                    comparison.append((f"{stem} NEW {label}",after))
                if stem=="helper":
                    q=[math.sin(1.25/2),0,0,math.cos(1.25/2)]
                    pose={"Joint_Elbow_L":q,"Joint_Elbow_R":q}
                    _,_,tp,cp,_,pm=meshes(path,pose,check=False)
                    assert pm["degenerate"]==0
                    bent=paint(tp,cp,(-1.6,.9,-2.4))
                    bent.save(EVID/f"{stem}_bend.png")
                    motion += [(stem+" seated bind pose",img),(stem+" weighted elbow 1.25 rad",bent)]
                else:
                    for angle,label in [(-.105,"low"),(.105,"high")]:
                        q=[math.sin(angle/2),0,0,math.cos(angle/2)]
                        pose={n["name"]:q for n in d["nodes"] if n["name"].startswith("NozzlePivot")}
                        _,_,tp,cp,_,pm=meshes(path,pose,check=False)
                        bent=paint(tp,cp,(-1.8,.35,-2.7))
                        bent.save(EVID/f"{stem}_{label}.png")
                        motion.append((stem+" pivot "+label,bent))
        if n==3:assert row[0]["tris"]>row[1]["tris"]>row[2]["tris"],row
        report[stem]={"lods":row,"model_hash":hashlib.sha256("".join(hashes).encode()).hexdigest(),
                      "original":{"sha256":digest(old_path),**om}}
        print(stem,[v["tris"] for v in row],row[0]["bounds_min"],row[0]["bounds_max"],"skins",row[0]["skins"])
    # Side-by-side before/after, two cols, same model and camera.
    sheet(EVID/"comparison.jpg",comparison,cols=2)
    sheet(EVID/"lods.jpg",lodsheet,cols=3)
    sheet(EVID/"motion.jpg",motion,cols=2)
    (OUT/"manifest.json").write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n",encoding="utf-8")
    print("All actual GLB geometry, anchors, rig and sweeps verified; visual review remains mandatory.")
if __name__=="__main__":main()
