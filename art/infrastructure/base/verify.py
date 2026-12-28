
"""Read actual static GLBs without generator dependencies; geometric checks and
depth-tested orthographic/perspective renders. Render-only imports numpy/Pillow.
"""
import json,struct,hashlib,math,tomllib
from pathlib import Path
from collections import Counter,defaultdict
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
CF=tomllib.loads((REPO/"docs/abnahme/E129-E130-station-authoring.toml").read_text(encoding="utf-8-sig"))
S=CF["metadata"]["e81_home_settings"];R=float(CF["metadata"]["planet_radius_m"])
W=S["deck_width_m"]/2; L=S["deck_length_m"]/2;H=S["deck_height_m"];T=S["deck_thickness_m"];RW=S["ramp_width_m"]/2
F=-L-S["ramp_length_m"];TOE=math.sqrt(R*R-F*F-RW*RW)-R-.03
ROOF=H+S["hangar_clear_height_m"]+S["roof_thickness_m"];UNDER=ROOF-S["roof_thickness_m"]; RH=S["rail_height_m"]
PW=S["post_width_m"]; PCX=W-PW/2-.20;PCZ=L-PW/2-.20
E=HERE/"review"
def near(a,b,t=.00002):return abs(a-b)<t
def ramp(z):return TOE+(H-TOE)*(z-F)/(-L-F)
def ground(x,z):return math.sqrt(R*R-x*x-z*z)-R
def cross(a,b):return a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def bbox(points):
    return [[min(p[i] for p in points) for i in range(3)],[max(p[i] for p in points) for i in range(3)]]
def verify_bbox(b,wanted):
    assert all(near(x,y) for A,B in zip(b,wanted) for x,y in zip(A,B)),(b,wanted)
def read_glb(path):
    data=path.read_bytes(); magic,v,n=struct.unpack_from("<4sII",data);assert magic==b"glTF" and v==2 and n==len(data)
    j,t=struct.unpack_from("<I4s",data,12);assert t==b"JSON"
    doc=json.loads(data[20:20+j]); bl,bt=struct.unpack_from("<I4s",data,20+j); assert bt==b"BIN\0" and bl==len(data)-28-j
    blob=data[28+j:]; assert doc["buffers"][0]["byteLength"]<=len(blob)
    def acc(i):
        a=doc["accessors"][i]; v=doc["bufferViews"][a["bufferView"]];count=a["count"]
        fmt="<"+{5126:"f",5125:"I",5123:"H"}[a["componentType"]]*{"SCALAR":1,"VEC3":3}[a["type"]]
        st=v.get("byteOffset",0)+a.get("byteOffset",0);step=v.get("byteStride",struct.calcsize(fmt))
        assert st+(count-1)*step+struct.calcsize(fmt)<=v.get("byteOffset",0)+v["byteLength"]<=len(blob)
        return [struct.unpack_from(fmt,blob,st+k*step) for k in range(count)]
    names={};group=defaultdict(list); tris=[]; vertices=0
    assert len(doc["scenes"][0]["nodes"])==len(doc["nodes"])
    for node in doc["nodes"]:
        name=node["name"]; p=node.get("translation",(0,0,0));assert "rotation" not in node and "scale" not in node and "matrix" not in node
        if "mesh" not in node:names[name]=tuple(p);continue
        for pr in doc["meshes"][node["mesh"]]["primitives"]:
            pos=[tuple(a+b for a,b in zip(x,p)) for x in acc(pr["attributes"]["POSITION"])];normal=acc(pr["attributes"]["NORMAL"]); ind=[x[0] for x in acc(pr["indices"])]
            assert len(pos)==len(normal) and len(ind)%3==0 and min(ind)>=0 and max(ind)<len(pos)
            assert all(math.isfinite(x) for v in pos+normal for x in v)
            assert all(.97<=dot(x,x)<=1.03 for x in normal)
            vertices+=len(pos); mat=doc["materials"][pr["material"]]
            for a,b,c in zip(ind[::3],ind[1::3],ind[2::3]):
                tri=(pos[a],pos[b],pos[c]);n=cross(sub(tri[1],tri[0]),sub(tri[2],tri[0]))
                assert dot(n,n)>1e-14,(path,name,tri)
                group[name].append(tri);tris.append((tri,mat))
    assert names.get("Ground")==(.0,.0,.0)
    assert names["Model_Deck_Top"]==(0,H,0) and names["Model_Ramp_Toe"]==(0,TOE,F) and names["Model_Roof_Underside"]==(0,UNDER,0)
    # Check all global triangles including across material slots and nodes.
    faces=Counter(tuple(sorted(tuple(round(x,5) for x in v) for v in tri)) for tri,_ in tris)
    duplicates=sum(v-1 for v in faces.values() if v>1)
    assert duplicates==0,(path,duplicates)
    return tris,dict(group),dict(sha256=hashlib.sha256(data).hexdigest(),triangles=len(tris),vertices=vertices,duplicate_faces=duplicates,degenerate_faces=0,anchors=names,
        bounds=bbox([p for t,_ in tris for p in t]))
def prefix(group,label):
    return [t for name,ts in group.items() if name.startswith(label) for t in ts]
def closed(tris):
    edges=Counter()
    for tri in tris:
        P=[tuple(round(v,5) for v in t) for t in tri]
        for j,k in ((0,1),(1,2),(2,0)):edges[tuple(sorted((P[j],P[k])))]+=1
    bad=sum(i!=2 for i in edges.values())
    assert bad==0,(len(edges),bad,[(x,y) for x,y in edges.items() if y!=2][:4])
    return len(edges)
def validate_geometry(group,metrics):
    floor=prefix(group,"DeckRamp /");roof=prefix(group,"Roof /")
    b=bbox([p for t in floor for p in t]); verify_bbox(b,[[-W,TOE-T,F],[W,H,L]])
    b=bbox([p for t in roof for p in t]);verify_bbox(b,[[-W,UNDER,-L],[W,ROOF,L]])
    # True top/ramp line and lateral dimensions; ramp joins deck without
    # interior cap. Check every floor vertex against the two planes.
    for tri in floor:
        for x,y,z in tri:
            top=H if z>=-L else ramp(z)
            assert near(y,top) or near(y,top-T),(x,y,z,top)
            if z<-L-.00002:assert abs(x)<=RW+.00002
    shell_edges={"continuous deck+ramp":closed(floor),"roof":closed(roof)}
    for side in (-1,1):
        for fore in (-1,1):
            name="Post "+("L" if side<0 else "R")+("F" if fore<0 else "B")
            P=prefix(group,name+" /"); assert P
            x=side*PCX;z=fore*PCZ;g=ground(x,z);b=ROOF-S["roof_thickness_m"]*.77
            bb=bbox([p for t in P for p in t])
            verify_bbox(bb,[[x-PW*1.10/2,g-.08,z-PW*1.10/2],[x+PW*1.10/2,b,z+PW*1.10/2]])
            shell_edges[name]=closed(P)
            ff=prefix(group,"Foot flange "+name);assert ff
            verify_bbox(bbox([p for t in ff for p in t]),[[x-PW*1.35/2,g-.02,z-PW*1.35/2],[x+PW*1.35/2,g+.07,z+PW*1.35/2]])
            # Main core has actual nominal 0.30m body section at foot.
            core=[p for t in P for p in t if near(p[1],g+.07)]
            assert near(max(p[0] for p in core)-min(p[0] for p in core),PW)
            assert near(max(p[2] for p in core)-min(p[2] for p in core),PW)
    # All actual triangles (including decoration), conservative bbox tests
    # for the OPEN route volumes. Boundaries intentionally exclude the
    # roof/floor and the existing rear guardrail.
    deck_tunnel=([-RW+.006,H+.015,-L+.012],[RW-.006,UNDER-.015,L-.15])
    underdeck=([-RW+.006,.04,-L+.15],[RW-.006,H-T-.012,L-.15])
    def intersects(b,V):return all(b[0][i]<V[1][i] and b[1][i]>V[0][i] for i in range(3))
    for name,ts in group.items():
        for tri in ts:
            bb=bbox(tri)
            assert not intersects(bb,deck_tunnel),(name,"deck center tunnel",bb)
            assert not intersects(bb,underdeck),(name,"underdeck route",bb)
            # Convert the ramp triangle to slope-relative clearance.
            if bb[0][2]<-L-.005 and bb[1][2]>F:
                rel=[(x,y-ramp(z),z) for x,y,z in tri]
                assert not intersects(bbox(rel),([-RW+.006,.012,F], [RW-.006,S["hangar_clear_height_m"],-L-.005])),(name,"ramp access",bb)
    rails=[p for t in prefix(group,"Rail ") for p in t]
    assert near(max(p[1] for p in rails),H+RH)
    assert near(max(p[0] for p in rails),W+.07),max(p[0] for p in rails)
    assert near(min(p[0] for p in rails),-W-.07)
    for name in ("Rear homebase plaque /","Front fascia plaque /","Workbench top /"):
        shell_edges[name]=closed(prefix(group,name))
    metrics.update(closed_shared_edges=shell_edges,deck_dimensions_m=[2*W,2*L,H,T],roof_y_m=[UNDER,ROOF],ramp_toe_y_m=TOE,
      ramp_nominal_m=[RW*2,-L-F],clear_tunnel_width_m=2*RW,underdeck_nominal_clear_height_m=H-T,
      deck_nominal_clear_height_m=UNDER-H,post_centers_m=[[-PCX,-PCZ],[PCX,-PCZ],[-PCX,PCZ],[PCX,PCZ]],
      triangle_bounding_box_route_checks="PASS all actual triangles: deck center corridor, underdeck center corridor, slope-relative ramp; nominal R2000 local art only")

def render(tris,eye,target,path,perspective=False,size=(840,640),fov=56):
    # Independent actual mesh rasterization. No Bevy/GPU or physical lighting.
    import numpy as np
    from PIL import Image,ImageDraw
    Wd,Hd=size; eye=np.array(eye,float);target=np.array(target,float)
    direction=target-eye;direction/=np.linalg.norm(direction)
    right=np.cross(direction,[0,1,0]); right/=np.linalg.norm(right);up=np.cross(right,direction)
    M=np.stack((right,up,direction),axis=1)
    depth=np.full((Hd,Wd),np.inf,dtype=np.float32)
    g=np.linspace(0,1,Hd)[:,None,None]
    pix=np.broadcast_to(np.array([35,57,63])*(1-g)+np.array([49,76,80])*g,(Hd,Wd,3)).copy().astype(np.uint8)
    def srgb(rgb):return np.where(rgb<=.0031308,12.92*rgb,1.055*np.clip(rgb,0,1)**(1/2.4)-.055)
    arr=np.array([t for t,_ in tris]);pro=(arr-eye)@M
    if not perspective:
        lo=pro[:,:,:2].reshape(-1,2).min(axis=0);hi=pro[:,:,:2].reshape(-1,2).max(axis=0)
        center=(lo+hi)/2; scale=min((Wd-80)/(hi[0]-lo[0]),(Hd-70)/(hi[1]-lo[1]))
    else: focal=Hd/(2*math.tan(math.radians(fov/2)));center=np.zeros(2)
    key=np.array([-.45,.85,-.44]);key/=np.linalg.norm(key);fill=np.array([.65,.45,.6]);fill/=np.linalg.norm(fill)
    cache={}
    def raster(T,color):
        z=T[:,2]
        if perspective: P=T[:,:2]*(focal/z[:,None]);Z=1/z
        else:P=(T[:,:2]-center)*scale; Z=z
        P[:,0]+=Wd/2;P[:,1]=Hd/2-P[:,1]
        a,b,c=P
        minx=max(0,math.floor(min(P[:,0])));maxx=min(Wd-1,math.ceil(max(P[:,0])))
        miny=max(0,math.floor(min(P[:,1])));maxy=min(Hd-1,math.ceil(max(P[:,1])))
        if minx>maxx or miny>maxy:return
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-9:return
        yy,xx=np.mgrid[miny:maxy+1,minx:maxx+1]; xx=xx+.5; yy=yy+.5
        s=((b[1]-c[1])*(xx-c[0])+(c[0]-b[0])*(yy-c[1]))/den
        t=((c[1]-a[1])*(xx-c[0])+(a[0]-c[0])*(yy-c[1]))/den;u=1-s-t
        d=s*Z[0]+t*Z[1]+u*Z[2]
        if perspective:d=1/np.maximum(d,1e-8)
        dst=depth[miny:maxy+1,minx:maxx+1];mask=(s>=-1e-6)&(t>=-1e-6)&(u>=-1e-6)&(d<dst)
        dst[mask]=d[mask];pix[miny:maxy+1,minx:maxx+1][mask]=color
    def clip(T):
        if not perspective:return [T]
        near=.08; out=[]
        for a,b in zip(T,np.roll(T,-1,axis=0)):
            aa=a[2]>=near;bb=b[2]>=near
            if aa:out.append(a)
            if aa!=bb:
                k=(near-a[2])/(b[2]-a[2]);out.append(a+(b-a)*k)
        return [np.array([out[0],out[i],out[i+1]]) for i in range(1,len(out)-1)] if len(out)>=3 else []
    # simple physically inspired diffuse/ambient, emissive adds only
    # appearance; no claim to lights reflected in real game.
    for i,(_,mat) in enumerate(tris):
        n=np.cross(arr[i,1]-arr[i,0],arr[i,2]-arr[i,0]);n/=np.linalg.norm(n)
        color=np.array(mat["pbrMetallicRoughness"]["baseColorFactor"][:3]);em=np.array(mat.get("emissiveFactor",[0,0,0]))
        shade=.43+.53*max(0,np.dot(n,key))+.18*max(0,np.dot(n,fill))
        rgb=np.clip(srgb(color*shade+em*.45)*255,0,255).astype(np.uint8)
        for t in clip(pro[i]):raster(t.copy(),rgb)
    im=Image.fromarray(pix);im.save(path)
def main():
    E.mkdir(exist_ok=True)
    records=[]; data=[]
    for lod in range(3):
        path=HERE/"models"/f"homebase_lod{lod}.glb"
        tris,group,m=read_glb(path);validate_geometry(group,m);records.append(m);data.append(tris)
        print(f"LOD {lod}: {m['triangles']} triangles, bounds {m['bounds']}, all route/closed-shell checks OK",flush=True)
    assert records[0]["triangles"]>records[1]["triangles"]>records[2]["triangles"]
    digest=hashlib.sha256("".join(m["sha256"] for m in records).encode()).hexdigest()
    manifest={"homebase":{"hash":digest,"contract_seed":42,"radius_m":R,"lods":records,"scope":"candidate authoring art only; no runtime or collision"}}
    (HERE/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    angles=[
       ("overview",(24,21,-29),(0,2.0,-5),False,(900,690)),
       ("front",(0,7.5,-29),(0,2.8,-3),False,(900,690)),
       ("rear",(-16,7,23),(0,2.8,-1),False,(900,690)),
       ("underdeck",(0,1.25,12),(0,1.0,0),True,(900,690)),
       ("entry",(0,2.0,-19.0),(0,3.70,-3.0),True,(900,690)),
       ("bench",(-1.9,4.30,1.7),(-4.4,3.4,4.5),True,(900,690))
    ]
    for name,eye,target,p,sz in angles:
        render(data[0],eye,target,E/(name+".png"),p,sz,68 if name=="bench" else 56)
    from PIL import Image
    row=Image.new("RGB",(1500,400))
    for i in range(3):
        p=E/f"lod{i}.png";render(data[i],angles[0][1],angles[0][2],p,False,(500,400));row.paste(Image.open(p),(500*i,0))
    row.save(E/"lod_compare.png")
    print("Actual decoded GLB render views complete; no native game claim.",flush=True)
if __name__=="__main__":main()
