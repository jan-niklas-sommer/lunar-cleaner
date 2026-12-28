
"""Read the actual exported GLB bytes independently, verify rig equivalence,
and rasterize depth-tested Gouraud previews from decoded vertices and skins.
Uses only Python standard library. Run from any working directory.
"""
from pathlib import Path
import math, struct, json, hashlib, zlib, copy
from array import array
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
MODEL=HERE/"models"
OLD=REPO/"assets/models/player"
EVIDENCE=HERE/"review"
STEMS=("host","guest","host_seated","guest_seated")
ID=(0.,0.,0.,1.)
ZERO=(0.,0.,0.)
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def mul(a,k):return tuple(x*k for x in a)
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]
def norm(a):return mul(a,1/max(1e-20,math.sqrt(dot(a,a))))
def qrot(q,v):
    a=q[:3];t=mul(cross(a,v),2.)
    return add(v,add(mul(t,q[3]),cross(a,t)))
def qmul(a,b):
    v=add(add(mul(a[:3],b[3]),mul(b[:3],a[3])),cross(a[:3],b[:3]))
    return (*v,a[3]*b[3]-dot(a[:3],b[:3]))
def axis(a,r):return (*mul(norm(a),math.sin(r/2)),math.cos(r/2))
def qx(a):return axis((1,0,0),a)
def qz(a):return axis((0,0,1),a)
def matrix(m,v,w=1):
    return tuple(m[i]*v[0]+m[i+4]*v[1]+m[i+8]*v[2]+m[i+12]*w for i in range(3))
def finite(vals):return all(math.isfinite(x) for x in vals)
def srgb(a):
    a=max(0.,min(1.,a));return 12.92*a if a<.0031308 else 1.055*a**(1/2.4)-.055

class Glb:
    def __init__(self,path):
        self.path=path; self.data=path.read_bytes()
        magic,version,length=struct.unpack_from("<4sII",self.data)
        assert magic==b"glTF" and version==2 and length==len(self.data)
        n,t=struct.unpack_from("<I4s",self.data,12);assert t==b"JSON"
        self.doc=json.loads(self.data[20:20+n])
        sz,t=struct.unpack_from("<I4s",self.data,20+n);assert t==b"BIN\0" and sz==len(self.data)-28-n
        self.bin=self.data[28+n:]; self._cache={}
        assert self.doc["buffers"][0]["byteLength"]<=len(self.bin)
        self.paths={}
        def visit(i,p=""):
            node=self.doc["nodes"][i]
            key=p+"/"+node["name"]
            self.paths[i]=key
            for c in node.get("children",[]):visit(c,key)
        for i in self.doc["scenes"][0]["nodes"]:visit(i)
        assert len(self.paths)==len(self.doc["nodes"])
    def acc(self,i):
        if i not in self._cache:
            a=self.doc["accessors"][i]; v=self.doc["bufferViews"][a["bufferView"]]
            channels={"SCALAR":1,"VEC3":3,"VEC4":4,"MAT4":16}[a["type"]]
            c={5126:"f",5125:"I",5123:"H",5121:"B"}[a["componentType"]]
            fmt="<"+c*channels; size=struct.calcsize(fmt)
            start=v.get("byteOffset",0)+a.get("byteOffset",0); stride=v.get("byteStride",size)
            assert start+(a["count"]-1)*stride+size<=v.get("byteOffset",0)+v["byteLength"]<=len(self.bin)
            self._cache[i]=[struct.unpack_from(fmt,self.bin,start+j*stride) for j in range(a["count"])]
        return self._cache[i]
    def rig(self):
        return {self.paths[i]:(tuple(n.get("translation",ZERO)),tuple(n.get("rotation",ID)),tuple(n.get("scale",(1.,1.,1.)))) for i,n in enumerate(self.doc["nodes"])
          if n["name"].startswith("Joint_") or n["name"] in ("Ground","Camera","Pilot_Pelvis","PilotCamera")}
    def skin_sig(self):
        result={}
        for n in self.doc["nodes"]:
            if "skin" not in n:continue
            s=self.doc["skins"][n["skin"]]; pr=self.doc["meshes"][n["mesh"]]["primitives"][0]
            key=tuple(self.paths[i] for i in s["joints"])
            result[key]=(self.acc(s["inverseBindMatrices"]),{k:self.acc(i) for k,i in pr["attributes"].items()},self.acc(pr["indices"]))
        return result
    def transforms(self,pose=None):
        pose=pose or {}; tr={}
        def visit(i,t=ZERO,q=ID):
            n=self.doc["nodes"][i]; nt=add(t,qrot(q,n.get("translation",ZERO))); nq=qmul(q,pose.get(n["name"],n.get("rotation",ID)))
            assert tuple(n.get("scale",(1.,1.,1.)))==(1.,1.,1.)
            tr[i]=(nt,nq)
            for c in n.get("children",[]):visit(c,nt,nq)
        for i in self.doc["scenes"][0]["nodes"]:visit(i)
        return tr
    def check(self):
        triangles=0; vertices=0; deg=0; duplicate=0; skinned=0; badweights=0; allfaces=set()
        for n in self.doc["nodes"]:
            if "mesh" not in n:continue
            if "skin" in n: skinned+=1
            for pr in self.doc["meshes"][n["mesh"]]["primitives"]:
                pos=self.acc(pr["attributes"]["POSITION"]); normals=self.acc(pr["attributes"]["NORMAL"]); ind=[x[0] for x in self.acc(pr["indices"])]
                assert len(pos)==len(normals) and all(finite(p) for p in pos+normals)
                assert all(.97<=dot(x,x)<=1.03 for x in normals)
                assert len(ind)%3==0 and min(ind)>=0 and max(ind)<len(pos)
                if "skin" in n:
                    j=self.acc(pr["attributes"]["JOINTS_0"]);w=self.acc(pr["attributes"]["WEIGHTS_0"])
                    assert len(j)==len(w)==len(pos)
                    sj=self.doc["skins"][n["skin"]]["joints"]
                    for aa,bb in zip(j,w):
                        if not (all(0<=idx<len(sj) for idx in aa) and all(0<=x<=1 for x in bb) and abs(sum(bb)-1)<1e-6):badweights+=1
                seen=set()
                for a,b,c in zip(ind[::3],ind[1::3],ind[2::3]):
                    t=[pos[i] for i in (a,b,c)]
                    nn=cross(sub(t[1],t[0]),sub(t[2],t[0]))
                    if dot(nn,nn)<1e-14:deg+=1
                    face=tuple(sorted(tuple(round(x,6) for x in p) for p in t))
                    if face in seen:duplicate+=1
                    seen.add(face)
                vertices+=len(pos);triangles+=len(ind)//3
        assert deg==duplicate==badweights==0,(self.path,deg,duplicate,badweights)
        return dict(triangles=triangles,vertices=vertices,skins=skinned,degenerate_faces=deg,duplicate_mesh_faces=duplicate,invalid_weights=badweights,
                    sha256=hashlib.sha256(self.data).hexdigest())

    def closed_shells(self):
        # Seam proof: named multi-material closed shapes share one boundary
        # edge, with no cracks or nonmanifold edges after 10 micrometre weld.
        from collections import Counter
        groups={}
        prefixes=("Continuous helmet / ","Continuous bevel sole / ","Continuous insulated parka / ",
                  "Padded shoulder cap / ","Warm forearm sleeve / ")
        for i,n in enumerate(self.doc["nodes"]):
            if "mesh" not in n:continue
            prefix=next((x for x in prefixes if n["name"].startswith(x)),None)
            if not prefix:continue
            key=self.paths[i].rsplit("/",1)[0]+"/"+prefix
            counts=groups.setdefault(key,Counter())
            for pr in self.doc["meshes"][n["mesh"]]["primitives"]:
                pos=self.acc(pr["attributes"]["POSITION"]);ind=[x[0] for x in self.acc(pr["indices"])]
                for a,b,c in zip(ind[::3],ind[1::3],ind[2::3]):
                    t=[tuple(round(x,5) for x in pos[j]) for j in (a,b,c)]
                    for j,k in ((0,1),(1,2),(2,0)):
                        edge=tuple(sorted((t[j],t[k])))
                        counts[edge]+=1
        assert len(groups)>=6
        details={k:{"edges":len(count),"open_or_nonmanifold":sum(v!=2 for v in count.values())} for k,count in groups.items()}
        assert all(not d["open_or_nonmanifold"] for d in details.values()),details
        return details

    def actual_triangles(self,pose=None):
        tr=self.transforms(pose); result=[]
        for i,n in enumerate(self.doc["nodes"]):
            if "mesh" not in n:continue
            t,q=tr[i]
            for pr in self.doc["meshes"][n["mesh"]]["primitives"]:
                attrs=pr["attributes"]; pos=self.acc(attrs["POSITION"]); normals=self.acc(attrs["NORMAL"]); ind=[x[0] for x in self.acc(pr["indices"])]
                if "skin" in n:
                    s=self.doc["skins"][n["skin"]]; js=self.acc(attrs["JOINTS_0"]); ws=self.acc(attrs["WEIGHTS_0"]); ib=self.acc(s["inverseBindMatrices"])
                    p2=[];n2=[]
                    for p,v,ji,wi in zip(pos,normals,js,ws):
                        a=ZERO;b=ZERO
                        for joint,w in zip(ji,wi):
                            if w==0:continue
                            jt,jq=tr[s["joints"][joint]]
                            a=add(a,mul(add(jt,qrot(jq,matrix(ib[joint],p))),w))
                            b=add(b,mul(qrot(jq,matrix(ib[joint],v,0)),w))
                        p2.append(a);n2.append(norm(b))
                else:
                    p2=[add(t,qrot(q,p)) for p in pos];n2=[norm(qrot(q,x)) for x in normals]
                mat=self.doc["materials"][pr["material"]]["pbrMetallicRoughness"]
                color=tuple(mat["baseColorFactor"][:3]);rough=mat.get("roughnessFactor",1.0);metal=mat.get("metallicFactor",0.)
                for a,b,c in zip(ind[::3],ind[1::3],ind[2::3]):
                    result.append((tuple(p2[j] for j in (a,b,c)),tuple(n2[j] for j in (a,b,c)),color,rough,metal))
        return result

def bounds(tris):
    points=[p for tri,*_ in tris for p in tri]
    return [[min(p[i] for p in points) for i in range(3)],[max(p[i] for p in points) for i in range(3)]]
def poses(seated):
    if seated:
        return {"deep elbow":{"Joint_Elbow_L":qx(1.25),"Joint_Elbow_R":qx(1.25)}}
    stride=.43
    return {
     "walk":{"Joint_Shoulder_R":qmul(qz(.16),qx(stride)),"Joint_Shoulder_L":qmul(qz(-.16),qx(-stride)),
             "Joint_Elbow_R":qx(.23+stride*.25),"Joint_Elbow_L":qx(.23+stride*.25),
             "Joint_Hip_R":qx(-stride),"Joint_Hip_L":qx(stride),"Joint_Knee_R":qx(-stride*.7),"Joint_Knee_L":ID,"Joint_Head":qx(.18)},
     "two-hand tool":{"Joint_Shoulder_R":qmul(qz(.16),qx(.70)),"Joint_Shoulder_L":qmul(qz(-.16),qx(.45)),
             "Joint_Elbow_R":qx(.62),"Joint_Elbow_L":qx(.62),"Joint_Head":qx(.15)},
     "deep elbow":{"Joint_Elbow_L":qx(1.25),"Joint_Elbow_R":qx(1.25)}
    }

def render(tris,eye,W=300,H=340,scale=None,center=None):
    v=norm(eye); right=norm(cross((0,1,0),v));up=cross(v,right)
    projected=[]; key=norm((-.35,.85,-.55));fill=norm((.9,.45,.6))
    half=norm(add(key,v))
    for p,n,c,rough,metal in tris:
        # Face winding may differ only around original skin seal; do not hide
        # any backfaces, depth-test the actual surfaces from both sides.
        pp=[(dot(x,right),dot(x,up),dot(x,v)) for x in p]
        colors=[]
        for normal in n:
            diffuse=.34+.60*max(0,dot(normal,key))+.12*max(0,dot(normal,fill))
            spec=(.04+.16*metal)*max(0,dot(normal,half))**(5.+22.*(1.-rough))
            colors.append(tuple(int(srgb(x*diffuse+spec)*255) for x in c))
        projected.append((pp,colors))
    bs=[p for tri,_ in projected for p in tri]
    if center is None:
        x0=min(p[0] for p in bs);x1=max(p[0] for p in bs);y0=min(p[1] for p in bs);y1=max(p[1] for p in bs)
        center=((x0+x1)/2,(y0+y1)/2)
        scale=min((W-45)/max(.001,x1-x0),(H-45)/max(.001,y1-y0))
    cx,cy=center
    pix=bytearray(bytes((35,56,64))*(W*H));z=array("f",[-1e20])*(W*H)
    for tri,col in projected:
        a,b,c=[((x-cx)*scale+W/2,H/2-(y-cy)*scale,d) for x,y,d in tri]
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-9:continue
        xa=max(0,int(min(a[0],b[0],c[0]))); xb=min(W-1,int(max(a[0],b[0],c[0]))+1)
        ya=max(0,int(min(a[1],b[1],c[1]))); yb=min(H-1,int(max(a[1],b[1],c[1]))+1)
        for y in range(ya,yb+1):
            for x in range(xa,xb+1):
                s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/den
                t=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/den; u=1-s-t
                if min(s,t,u)<-.001:continue
                depth=s*a[2]+t*b[2]+u*c[2];i=y*W+x
                if depth<=z[i]:continue
                z[i]=depth
                pix[3*i:3*i+3]=bytes(max(0,min(255,int(s*col[0][j]+t*col[1][j]+u*col[2][j]))) for j in range(3))
    return pix,scale,center
def write_png(path,p,w,h):
    def chunk(n,d):return struct.pack(">I",len(d))+n+d+struct.pack(">I",zlib.crc32(n+d)&0xffffffff)
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+
         chunk(b"IDAT",zlib.compress(b"".join(b"\0"+p[y*w*3:(y+1)*w*3] for y in range(h)),8))+chunk(b"IEND",b""))
def sheet(path,rows):
    W=300;H=340; cols=len(rows[0]); totalW=W*cols; totalH=H*len(rows)
    out=bytearray(totalW*totalH*3)
    for iy,row in enumerate(rows):
        for ix,p in enumerate(row):
            for y in range(H):
                n=((iy*H+y)*totalW+ix*W)*3
                out[n:n+W*3]=p[y*W*3:(y+1)*W*3]
    write_png(path,out,totalW,totalH)
def main():
    EVIDENCE.mkdir(exist_ok=True)
    data={}
    for stem in STEMS:
        old=Glb(OLD/(stem+".glb"))
        originals=old.actual_triangles(); previous_bounds=bounds(originals); ro=old.rig();so=old.skin_sig()
        candidates=[]; reports=[]
        for lod in range(3):
            glb=Glb(MODEL/f"{stem}_lod{lod}.glb")
            m=glb.check();assert glb.rig()==ro,stem
            assert glb.skin_sig()==so,(stem,lod,"skin bytes differ")
            tris=glb.actual_triangles();b=bounds(tris);m.update(bounds=b,rig_identical=True,skin_attributes_and_inverse_binds_identical=True)
            # Width, height, depth and seat origin: no outward growth > 2cm.
            delta=max(abs(b[i][j]-previous_bounds[i][j]) for i in range(2) for j in range(3))
            assert delta<=.021,(stem,lod,previous_bounds,b,delta)
            m["max_bounds_delta_m"]=delta; m["closed_shared_material_shells"]=glb.closed_shells(); faces=[tuple(sorted(tuple(round(x,4) for x in p) for p in tri[0])) for tri in tris]; m["global_duplicate_faces"]=len(faces)-len(set(faces)); assert m["global_duplicate_faces"]==0
            reports.append(m);candidates.append((glb,tris))
        assert reports[0]["triangles"]>reports[1]["triangles"]>reports[2]["triangles"]
        digest=hashlib.sha256("".join(m["sha256"] for m in reports).encode()).hexdigest()
        data[stem]={"source_sha256":hashlib.sha256(old.data).hexdigest(),"source_bounds":previous_bounds,"rig_nodes":len(ro),"skin_count":len(so),"hash":digest,"lods":reports}
        views=[(1.55,1.1,-2.6),(-2.2,.7,-.3),(1.6,.9,2.4)]
        rows=[[],[],[]]
        for eye in views:
            pix,s,c=render(originals,eye);rows[0].append(pix)
            rows[1].append(render(candidates[0][1],eye,scale=s,center=c)[0])
            rows[2].append(render(candidates[2][1],eye,scale=s,center=c)[0])
        sheet(EVIDENCE/(stem+"_compare.png"),rows)
        # Re-opened actual weighted meshes in representative runtime poses.
        pose_rows=[]
        for name,pose in poses("seated" in stem).items():
            o=old.actual_triangles(pose);new=candidates[0][0].actual_triangles(pose)
            data[stem].setdefault("poses",{})[name]={"source_bounds":bounds(o),"candidate_bounds":bounds(new)}
            row=[]
            for eye in [(1.7,.8,-2.6),(-2.2,.65,-.4)]:
                po,s,c=render(o,eye);row.append(po);row.append(render(new,eye,scale=s,center=c)[0])
            pose_rows.append(row)
        sheet(EVIDENCE/(stem+"_poses.png"),pose_rows)
        print(stem,[m["triangles"] for m in reports],"rig",len(ro),"skins",len(so),"delta",max(m["max_bounds_delta_m"] for m in reports),flush=True)
    (HERE/"manifest.json").write_text(json.dumps(data,indent=2)+"\n",encoding="utf-8")
    print("All 12 final candidate GLBs validated with exact original rig and skin data.")

if __name__=="__main__":main()
