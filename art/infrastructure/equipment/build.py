"""Original Cozy equipment candidate pass; uses only stdlib + current source GLBs.

No runtime assets are written. Existing shape/support envelopes, pivot/skin
contracts and contact geometry are preserved: new material boundaries subdivide
existing triangles, rather than overlaying coplanar decals. Smooth normals only
on the rigid fabric pads. The toy pack is a decorative game prop.
"""
import argparse, copy, hashlib, json, math, struct, zlib
from array import array
from pathlib import Path
from collections import defaultdict

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SOURCES = {"hand_l": ROOT / "assets/models/player/hand_l.glb",
           "hand_r": ROOT / "assets/models/player/hand_r.glb",
           "jetpack": ROOT / "assets/models/jetpack/jetpack.glb"}
PAL = {
    # Linear-light palette: cream textile, spruce & petrol, apricot stitch.
    "fabric": (.092,.145,.143,.0,.87), "grip": (.032,.052,.050,.0,.93),
    "warm_ivory": (.79,.70,.53,.0,.77), "ivory_edge": (.56,.47,.33,.0,.79),
    "petrol": (.105,.30,.275,.04,.68), "deep_teal": (.048,.15,.142,.03,.77),
    "sage": (.25,.42,.335,.04,.70), "apricot": (.88,.39,.17,.0,.65),
    "metal": (.36,.41,.38,.50,.53), "dark_glass": (.025,.07,.07,.32,.28),
    "ice_light": (.21,.72,.68,.08,.32), "dark_edge": (.034,.073,.068,.04,.78),
    "soft_glow": (.45,.64,.48,.03,.37),
}
def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,s): return tuple(x*s for x in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
    s=math.sqrt(dot(a,a))
    return mul(a,1/s) if s>1e-14 else (0.,1.,0.)
def rot(q,v):
    a=q[:3]; t=mul(cross(a,v),2.)
    return add(v,add(mul(t,q[3]),cross(a,t)))
def compose(a,b):
    return (*add(add(mul(a[:3],b[3]),mul(b[:3],a[3])),cross(a[:3],b[:3])),a[3]*b[3]-dot(a[:3],b[:3]))
def quat(axis,a):return (*mul(unit(axis),math.sin(a*.5)),math.cos(a*.5))
def area(a,b,c): return .5*math.sqrt(dot(cross(sub(b,a),sub(c,a)),cross(sub(b,a),sub(c,a))))
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
ZERO=(0.,0.,0.); Q=(0.,0.,0.,1.)
def load(path):
    b=path.read_bytes()
    magic,ver,size=struct.unpack_from("<4sII",b)
    assert magic==b"glTF" and ver==2 and size==len(b)
    n,kind=struct.unpack_from("<I4s",b,12); assert kind==b"JSON"
    doc=json.loads(b[20:20+n])
    k,kind=struct.unpack_from("<I4s",b,20+n);assert kind==b"BIN\0"
    return doc,bytearray(b[28+n:28+n+k])
def save(path,d,b):
    d["buffers"]=[{"byteLength":len(b)}]
    js=json.dumps(d,separators=(",",":"),ensure_ascii=True).encode()
    js+=b" "*((-len(js))%4); b=bytes(b)+b"\0"*((-len(b))%4)
    path.write_bytes(struct.pack("<4sII",b"glTF",2,28+len(js)+len(b))+struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(b),b"BIN\0")+b)
def access(d,b,i):
    a=d["accessors"][i]; v=d["bufferViews"][a["bufferView"]]
    n={"SCALAR":1,"VEC3":3,"VEC4":4,"MAT4":16}[a["type"]]
    f={5126:"f",5125:"I",5123:"H",5121:"B"}[a["componentType"]]
    fmt="<"+f*n; size=struct.calcsize(fmt)
    offset=v.get("byteOffset",0)+a.get("byteOffset",0)
    vals=[struct.unpack_from(fmt,b,offset+j*v.get("byteStride",size)) for j in range(a["count"])]
    return [x[0] for x in vals] if n==1 else vals
def append_access(d,b,values,kind):
    vec=kind=="VEC3"
    while len(b)%4:b.append(0)
    off=len(b); fmt="f" if vec else "I"
    v=[c for p in values for c in p] if vec else values
    b.extend(struct.pack("<"+fmt*len(v),*v))
    vi=len(d["bufferViews"]);d["bufferViews"].append({"buffer":0,"byteOffset":off,"byteLength":len(b)-off,"target":34962 if vec else 34963})
    a={"bufferView":vi,"componentType":5126 if vec else 5125,"count":len(values),"type":kind}
    if vec:a.update(min=[min(p[j] for p in values) for j in range(3)],max=[max(p[j] for p in values) for j in range(3)])
    i=len(d["accessors"]);d["accessors"].append(a);return i
def material(d,key):
    name="cozy_"+key
    for i,m in enumerate(d["materials"]):
        if m["name"]==name:return i
    r,g,b,met,rough=PAL[key]
    m={"name":name,"pbrMetallicRoughness":{"baseColorFactor":[r,g,b,1.],"metallicFactor":met,"roughnessFactor":rough}}
    if key in ("ice_light","soft_glow"):m["emissiveFactor"]=[r*.15,g*.15,b*.15]
    i=len(d["materials"]);d["materials"].append(m);return i

# Plane clipping of each face into a complete, nonoverlapping material layout.
# Each output polygon is a subset of the original triangle, no offset or overlay.
def plane_split(poly,plane):
    if not poly:return [],[]
    normal,dist=plane
    inside=[];outside=[]
    for a,c in zip(poly,poly[1:]+poly[:1]):
        sa=dot(normal,a)-dist;sc=dot(normal,c)-dist
        if sa>=-1e-11:inside.append(a)
        if sa< -1e-11:outside.append(a)
        if (sa>=-1e-11)!=(sc>=-1e-11):
            p=add(a,mul(sub(c,a),sa/(sa-sc)))
            inside.append(p);outside.append(p)
    def clean(p):
        r=[]
        for a in p:
            if not r or dot(sub(a,r[-1]),sub(a,r[-1]))>1e-20:r.append(a)
        if len(r)>1 and dot(sub(r[-1],r[0]),sub(r[-1],r[0]))<=1e-20:r.pop()
        return r if len(r)>=3 else []
    return clean(inside),clean(outside)
def convex_cut(poly,planes):
    outs=[]
    for plane in planes:
        poly,o=plane_split(poly,plane)
        if o:outs.append(o)
        if not poly:break
    return poly,outs
def rectangle(i,a,b,j,c,e,chamfer=0):
    sign=lambda x,k:tuple(k if n==x else 0 for n in range(3))
    planes=[(sign(i,1),a),(sign(i,-1),-b),(sign(j,1),c),(sign(j,-1),-e)]
    if chamfer:
        for si,ai in ((1,a),(-1,-b)):
            for sj,aj in ((1,c),(-1,-e)):
                planes.append((add(sign(i,si),sign(j,sj)),ai+aj+chamfer))
    return planes
def pos_axis(i,k,x): return (tuple(k if n==i else 0 for n in range(3)),x)
def styles(stem,name,tier):
    glove=stem.startswith("hand")
    side=1 if stem.endswith("_r") else -1
    # regions applied in order: subsequent non-overlaid region recolors a subset
    if glove:
        if name=="Palm":
            outer=[pos_axis(0,side,.010)]+rectangle(1,-.052,.052,2,-.032,.032,.012)
            panel=[pos_axis(0,side,.010)]+rectangle(1,-.044,.044,2,-.024,.024,.009)
            small=[pos_axis(0,side,.010)]+rectangle(1,-.030,.030,2,-.019,-.011,.003)
            return "fabric",[(outer,"deep_teal"),(panel,"petrol"),(small,"apricot")] if tier==0 else [(outer,"petrol")] if tier==1 else []
        if name=="Cuff":
            # Broad cuff color/continuous rings printed into the same walls.
            ring=rectangle(2,.012,.030,1,-1,1)
            lower=rectangle(2,-.060,-.035,1,-1,1)
            strip=rectangle(2,.036,.043,1,-1,1)
            emblem=[pos_axis(0,side,.041)]+rectangle(1,-.025,.025,2,-.020,.006,.008)
            center=[pos_axis(0,side,.041)]+rectangle(1,-.012,.012,2,-.014,.000,.004)
            return "warm_ivory",[(ring,"petrol"),(lower,"deep_teal"),(strip,"apricot"),(emblem,"ivory_edge"),(center,"sage")] if tier==0 else [(ring,"petrol"),(lower,"deep_teal")] if tier==1 else [(lower,"deep_teal")]
        if name=="Finger pad":
            outside=[pos_axis(2,1,-.001)]
            return "grip",[(outside,"sage")] if tier<=1 else []
        if name=="Finger tip":
            return "deep_teal",[(rectangle(0,-.013,.013,1,-.020,.020,.003)+[pos_axis(2,1,.002)],"petrol")] if tier==0 else []
        if name=="Thumb":
            return "deep_teal",[(rectangle(0,-.024,.024,1,-.019,.019,.006)+[pos_axis(2,1,.002)],"petrol")] if tier==0 else []
        return "grip",[]
    if name=="Insulated expedition cover":
        # Design like a field notebook cover: warm shell, inset printed corners,
        # independent band intersecting existing surface, not pasted-on geometry.
        rear=[pos_axis(2,1,.038)]
        border=rear+rectangle(0,-.151,.151,1,-.190,.190,.025)
        panel=rear+rectangle(0,-.137,.137,1,-.175,.175,.023)
        stripe=rear+rectangle(0,-.119,-.099,1,-.155,.155,.004)
        lower=rear+rectangle(0,-.085,.085,1,-.153,-.120,.009)
        center=rear+rectangle(0,-.058,.058,1,-.144,-.132,.003)
        return "ivory_edge" if tier<2 else "warm_ivory",[(border,"deep_teal"),(panel,"warm_ivory"),(stripe,"apricot"),(lower,"petrol"),(center,"sage")] if tier==0 else [(border,"deep_teal"),(panel,"warm_ivory")] if tier==1 else []
    if name=="Surrounding carrier":
        return "deep_teal",[(rectangle(1,-.215,-.176,2,-1,1),"petrol"),(rectangle(1,.17,.21,2,-1,1),"sage")] if tier==0 else []
    if name=="Teal equipment badge":
        rear=[pos_axis(2,1,.006)]
        center=rear+rectangle(0,-.070,.070,1,-.024,.024,.010)
        label=rear+rectangle(0,-.041,.041,1,-.007,.007,.004)
        return "petrol",[(center,"deep_teal"),(label,"apricot")] if tier==0 else []
    if name=="Recessed status window":return "dark_glass",[]
    if name=="Frost status insert":return "ice_light",[]
    if name.startswith("Art pod"):
        return "petrol",[(rectangle(1,-.095,-.065,2,-1,1),"deep_teal"),(rectangle(1,.045,.080,2,-1,1),"sage")] if tier<=1 else []
    if name.startswith("Protective face"):
        return "warm_ivory",[(rectangle(1,-.053,-.028,0,-1,1),"ivory_edge"),(rectangle(1,-.021,-.014,0,-1,1),"petrol")] if tier==0 else []
    if name.startswith("Safety accent"):return "apricot",[]
    if name.startswith("Decorative light lens"):return "ice_light",[]
    if name.startswith("Solid luminous end cap"):return "deep_teal",[]
    if name.startswith("Webbing clasp"):
        return "metal",[(rectangle(1,-.018,.018,0,-.024,.024,.004)+[pos_axis(2,1,.005)],"apricot")] if tier==0 else []
    if "webbing" in name.lower():
        return "deep_teal",[(rectangle(1,-.041,-.028,2,-1,1),"sage"),(rectangle(1,.018,.030,2,-1,1),"petrol")] if tier==0 else []
    if name=="Upper padded handle":
        return "grip",[(rectangle(0,-.085,.085,2,-1,1),"deep_teal"),(rectangle(0,-.070,.070,2,-1,1),"petrol")] if tier==0 else []
    if name=="Padded back cradle":
        return "grip",[(rectangle(0,-.126,-.090,1,-.184,.184,.014),"fabric"),(rectangle(0,.090,.126,1,-.184,.184,.014),"fabric")] if tier==0 else []
    if name.startswith("Decorative side shoulder"):return "sage",[]
    if "pad" in name.lower() or "cradle" in name.lower() or "webbing" in name.lower() or "cushion" in name.lower():return "grip",[]
    return "deep_teal",[]

def build(stem,tier):
    d,b=load(SOURCES[stem]);source=copy.deepcopy(d); original_blob=bytes(b)
    d["asset"]["generator"]="Lunar-Cleaner Cozy equipment: surface-partitioned original glTF"
    report=[]
    for node in source["nodes"]:
        if "mesh" not in node:continue
        mi=node["mesh"]; mesh=source["meshes"][mi]; new=[]
        base,regions=styles(stem,node["name"],tier)
        for prim in mesh["primitives"]:
            if "skin" in node:
                # Skin bytes, original primitive indexes, articulated bind and weights untouched.
                p=copy.deepcopy(prim);p["material"]=material(d,"grip");new.append(p);continue
            pp=access(source,original_blob,prim["attributes"]["POSITION"])
            orig_indices=access(source,original_blob,prim["indices"])
            lo=[min(p[j] for p in pp) for j in range(3)]
            hi=[max(p[j] for p in pp) for j in range(3)]
            smooth=node["name"] in ("Palm","Thumb ball","Finger pad","Finger tip","Thumb") or node["name"].startswith("Art pod")
            def normal_at(p,n):
                if not smooth:return n
                center=[(a+c)/2 for a,c in zip(lo,hi)]
                radius=[max((c-a)/2,1e-6) for a,c in zip(lo,hi)]
                sn=unit(tuple((x-o)/(r*r) for x,o,r in zip(p,center,radius)))
                # Soft textile pads while preserving low-poly silhouette.
                return unit(add(mul(sn,.76),mul(n,.24)))
            if not regions and not smooth:
                p=copy.deepcopy(prim);p["material"]=material(d,base);new.append(p);continue
            groups=defaultdict(list);before=after=0.; tri_count=0
            for index in range(0,len(orig_indices),3):
                a,c,e=[pp[i] for i in orig_indices[index:index+3]]
                s=area(a,c,e);before+=s
                n=unit(cross(sub(c,a),sub(e,a)));polys=[([a,c,e],base)]
                for planes,key in regions:
                    nxt=[]
                    for poly,old in polys:
                        inside,outside=convex_cut(poly,planes)
                        nxt.extend((p,old) for p in outside)
                        if inside:nxt.append((inside,key))
                    polys=nxt
                for poly,key in polys:
                    for j in range(1,len(poly)-1):
                        vertices=tuple(struct.unpack('<fff',struct.pack('<fff',*p)) for p in (poly[0],poly[j],poly[j+1])); ar=area(*vertices)
                        if ar<1e-12:continue
                        after+=ar;tri_count+=1
                        for p in vertices:groups[key].append((p,normal_at(p,n)))
            assert math.isclose(before,after,rel_tol=1e-7,abs_tol=1e-9),(stem,node["name"],before,after)
            report.append({"mesh":node["name"],"area_source":before,"area_candidate":after,"triangles_surface_partition":tri_count,"material_regions":len(groups)})
            for key,verts in groups.items():
                points=[p for p,n in verts]; normals=[n for p,n in verts]
                new.append({"attributes":{"POSITION":append_access(d,b,points,"VEC3"),"NORMAL":append_access(d,b,normals,"VEC3")},"indices":append_access(d,b,list(range(len(points))),"SCALAR"),"material":material(d,key)})
        d["meshes"][mi]["primitives"]=new
    out=HERE/f"{stem}_lod{tier}.glb"; save(out,d,b)
    return report

def world(d,pose=None):
    transforms={}; pose=pose or {}
    def go(i,t=ZERO,q=Q):
        n=d["nodes"][i];t=add(t,rot(q,n.get("translation",ZERO)));q=compose(q,pose.get(n.get("name"),n.get("rotation",Q)))
        transforms[i]=(t,q)
        for c in n.get("children",[]):go(c,t,q)
    for i in d["scenes"][d.get("scene",0)]["nodes"]:go(i)
    return transforms
def matv(m,p):
    return tuple(m[j]*p[0]+m[4+j]*p[1]+m[8+j]*p[2]+m[12+j] for j in range(3))
def triangles(d,b,pose=None,shift=ZERO):
    ts=world(d,pose); result=[]
    for i,n in enumerate(d["nodes"]):
        if "mesh" not in n:continue
        t,q=ts[i]
        for prim in d["meshes"][n["mesh"]]["primitives"]:
            attr=prim["attributes"]; points=access(d,b,attr["POSITION"])
            inds=access(d,b,prim["indices"]); normal=access(d,b,attr["NORMAL"])
            m=d["materials"][prim["material"]]["pbrMetallicRoughness"]; rgb=m["baseColorFactor"][:3]
            if "skin" in n:
                skin=d["skins"][n["skin"]]; inv=access(d,b,skin["inverseBindMatrices"]); joints=access(d,b,attr["JOINTS_0"]); weights=access(d,b,attr["WEIGHTS_0"])
                def skinned(j,p):
                    r=ZERO
                    for k,w in zip(joints[j],weights[j]):
                        if not w:continue
                        jt,jq=ts[skin["joints"][k]]
                        # Inverse bind matrices are in mesh-local coordinates in existing source.
                        r=add(r,mul(add(jt,rot(jq,matv(inv[k],p))),w))
                    return add(r,shift)
                pp=[skinned(j,p) for j,p in enumerate(points)]
                nn=None
            else:
                pp=[add(add(t,rot(q,p)),shift) for p in points];nn=[rot(q,z) for z in normal]
            for a,c,e in zip(inds[::3],inds[1::3],inds[2::3]):
                v=pp[a],pp[c],pp[e]
                # Color and actual normal per triangle; average rigid normals for softened fabric.
                tri_n=unit(cross(sub(v[1],v[0]),sub(v[2],v[0])))
                light_n=unit(add(add(nn[a],nn[c]),nn[e])) if nn else tri_n
                result.append((i,v,tri_n,light_n,rgb))
    return result
def pose_for(stem,p):
    if stem.startswith("hand"):
        s=1 if stem.endswith("_r") else -1
        return {f"Joint_Finger_{i}{tag}":quat((0,1,0),-s*p*(.76 if tag else 1.0)) for i in range(1,5) for tag in ("","_Tip")}
    if stem=="jetpack":return {f"Joint_Nozzle_{k}":quat((1,0,0),p) for k in ("L","R")}
    return {}
def bounds(ts):
    points=[p for _,v,_,_,_ in ts for p in v]
    return [[min(p[n] for p in points) for n in range(3)],[max(p[n] for p in points) for n in range(3)]]
def geometry_surface(d,b):
    return sum(area(*v) for _,v,_,_,_ in triangles(d,b))
def check(stem,tier,reports):
    src,bb=load(SOURCES[stem]); dr,pb=load(HERE/f"{stem}_lod{tier}.glb")
    assert dr["nodes"]==src["nodes"],"node parents/transforms changed"
    assert dr.get("skins",[])==src.get("skins",[]), "skin skeleton changed"
    assert pb[:len(bb)]==bb, "original buffers/IBMs changed"
    assert len(dr["meshes"])==len(src["meshes"])
    invalid=0; duplicates=0
    for node in dr["nodes"]:
        if "mesh" not in node:continue
        found=set()
        for p in dr["meshes"][node["mesh"]]["primitives"]:
            buf=access(dr,pb,p["attributes"]["POSITION"]);idx=access(dr,pb,p["indices"])
            assert all(math.isfinite(x) for v in buf for x in v)
            assert all(0<=j<len(buf) for j in idx)
            assert len(idx)%3==0
            if "skin" in node:
                original=src["meshes"][node["mesh"]]["primitives"][0]
                assert p["attributes"]==original["attributes"] and p["indices"]==original["indices"]
                weights=access(dr,pb,p["attributes"]["WEIGHTS_0"])
                assert all(abs(sum(w)-1.)<1e-6 and min(w)>=0 for w in weights)
            for a,c,e in zip(idx[::3],idx[1::3],idx[2::3]):
                v=buf[a],buf[c],buf[e]
                if area(*v)<1e-13:invalid+=1
                k=tuple(sorted(tuple(round(x,8) for x in point) for point in v))
                if k in found: duplicates+=1
                found.add(k)
    assert not invalid and not duplicates,(stem,tier,invalid,duplicates)
    comparisons=[]
    poses=[None,.12,.28,.40,.46,.52,.56,.72] if stem.startswith("hand") else [None,0.,-.06,-.12,-.18,-.24]
    for pose in poses:
        state=pose_for(stem,pose) if pose is not None else None
        before=triangles(src,bb,state);after=triangles(dr,pb,state)
        a,b=bounds(before),bounds(after)
        max_err=max(abs(x-y) for u,v in zip(a,b) for x,y in zip(u,v))
        aa=sum(area(*v) for _,v,_,_,_ in before);ab=sum(area(*v) for _,v,_,_,_ in after)
        assert max_err<2e-7 and math.isclose(aa,ab,rel_tol=2e-6,abs_tol=2e-8),(stem,pose,max_err,aa,ab)
        comparisons.append({"pose_rad":pose,"original_triangle_area":aa,"candidate_triangle_area":ab,"max_surface_bounds_error_m":max_err})
    stab=triangles(dr,pb)
    return {"source_sha256":sha(SOURCES[stem]),"sha256":sha(HERE/f"{stem}_lod{tier}.glb"),"triangles":len(stab),"node_count":len(dr["nodes"]),"skin_count":len(dr.get("skins",[])),"finite":True,"duplicate_triangles_per_node":duplicates,"degenerate_triangles":invalid,"bounds":bounds(stab),"exact_original_binary_prefix":True,"exact_nodes_and_skins":True,"pose_comparisons":comparisons,"surface_checks":reports}

BG=(222,231,222)
def srgb(v):return max(0,min(255,round(255*(12.92*v if v<=.0031308 else 1.055*v**(1/2.4)-.055))))
def raster(ts,eye,w=480,h=380,frame=None):
    view=unit(eye); right=unit(cross((0,1,0),view)); up=cross(view,right)
    projected=[]
    for i,v,n,ln,rgb in ts:
        if dot(n,view)<-1e-10:continue
        p=[(dot(x,right),dot(x,up),dot(x,view)) for x in v]
        light=.38+.48*max(0,dot(ln,unit((-.35,.85,.58))))+.14*max(0,dot(ln,unit((.8,.4,-.68))))
        projected.append((p,tuple(srgb(v*light) for v in rgb)))
    pts=[p for t,c in projected for p in t]
    bbox=frame or (min(p[0] for p in pts),max(p[0] for p in pts),min(p[1] for p in pts),max(p[1] for p in pts))
    xmin,xmax,ymin,ymax=bbox
    scale=min((w-52)/max(1e-5,xmax-xmin),(h-55)/max(1e-5,ymax-ymin))
    cx=(xmin+xmax)/2;cy=(ymin+ymax)/2
    zbuf=array("f",[-1e20])*(w*h); pixels=bytearray(BG*(w*h))
    for tri,color in projected:
        a,b,c=[((x-cx)*scale+w/2,h/2-(y-cy)*scale,z) for x,y,z in tri]
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-10:continue
        for y in range(max(0,int(min(a[1],b[1],c[1]))),min(h,int(max(a[1],b[1],c[1]))+1)):
            for x in range(max(0,int(min(a[0],b[0],c[0]))),min(w,int(max(a[0],b[0],c[0]))+1)):
                s=((b[1]-c[1])*(x+.5-c[0])+(c[0]-b[0])*(y+.5-c[1]))/den
                t=((c[1]-a[1])*(x+.5-c[0])+(a[0]-c[0])*(y+.5-c[1]))/den
                u=1-s-t
                if min(s,t,u)<-1e-5:continue
                z=s*a[2]+t*b[2]+u*c[2]; k=y*w+x
                if z<=zbuf[k]:continue
                zbuf[k]=z;pixels[3*k:3*k+3]=bytes(color)
    return pixels
def png(path,pixels,w,h):
    def chunk(name,data):return struct.pack(">I",len(data))+name+data+struct.pack(">I",zlib.crc32(name+data)&0xffffffff)
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(b"".join(b"\0"+pixels[y*w*3:(y+1)*w*3] for y in range(h)),8))+chunk(b"IEND",b""))
def sheet(path,cells,w,h,cols):
    rows=(len(cells)+cols-1)//cols; gap=12; W=cols*(w+gap)+gap;H=rows*(h+gap)+gap
    out=bytearray((248,241,222)*(W*H))
    for k,data in enumerate(cells):
        x=gap+(k%cols)*(w+gap); y=gap+(k//cols)*(h+gap)
        for r in range(h):
            o=((y+r)*W+x)*3;out[o:o+w*3]=data[r*w*3:(r+1)*w*3]
    png(path,out,W,H)
def evidence(stem):
    rev=HERE/"review";rev.mkdir(exist_ok=True)
    src,bb=load(SOURCES[stem]);d,b=load(HERE/f"{stem}_lod0.glb")
    old=triangles(src,bb);new=triangles(d,b)
    side=1 if stem.endswith("_r") else -1
    eyes=[(side*1.7,1.1,-2.5),(-side*1.8,.5,-2.2),(side*2.7,.75,2.2)] if stem.startswith("hand") else [(1.7,1.1,2.5),(-1.6,.68,2.5),(1.2,1.6,-2.2)]
    cells=[]
    for ts in (old,new):
        for eye in eyes:cells.append(raster(ts,eye,w=380,h=320))
    sheet(rev/f"{stem}-original-vs-cozy.png",cells,380,320,3)
    # Runtime angle set uses .76 distal factor, not original preview shortcut.
    angles=[.12,.52,.72] if stem.startswith("hand") else [0,-.12,-.24]
    directions=[eyes[0],eyes[-1]]
    cells=[]
    for eye in directions:
        for a in angles:cells.append(raster(triangles(d,b,pose_for(stem,a)),eye,w=380,h=320))
    sheet(rev/f"{stem}-pose-sweep.png",cells,380,320,3)
    cells=[]
    for n in (0,1,2):
        ll,buf=load(HERE/f"{stem}_lod{n}.glb");cells.append(raster(triangles(ll,buf),eyes[0],w=380,h=320))
    sheet(rev/f"{stem}-lod-review.png",cells,380,320,3)

def fit_evidence():
    # Match the production avatar-mount translation (actual geometry, no new collision).
    host,bb=load(ROOT/"assets/models/player/host.glb")
    old,b0=load(SOURCES["jetpack"]);new,b1=load(HERE/"jetpack_lod0.glb")
    h=triangles(host,bb);offset=(0.,1.18,.31);cells=[]
    for d,b in ((old,b0),(new,b1)):
        for eye in ((1.8,.8,2.7),(-1.7,.5,2.5),(2.6,.3,.2)):
            ts=h+triangles(d,b,pose_for("jetpack",-.24),offset)
            cells.append(raster(ts,eye,w=380,h=420))
    sheet(HERE/"review/jetpack-avatar-fit.png",cells,380,420,3)

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--skip-previews",action="store_true")
    args=parser.parse_args()
    out={}
    for stem in SOURCES:
        results={}
        for tier in (0,1,2):
            rpt=build(stem,tier);results[str(tier)]=check(stem,tier,rpt)
        out[stem]=results
        t=[r["triangles"] for r in results.values()]
        assert t[0]>t[1]>t[2],(stem,t)
        print(stem,t,"exact nodes / skins / original geometry checked",flush=True)
        if not args.skip_previews:evidence(stem)
    # Mirrored articulated envelopes and total surface check across both hands.
    mirror=[]
    for tier in (0,1,2):
        left,lb=load(HERE/f"hand_l_lod{tier}.glb");right,rb=load(HERE/f"hand_r_lod{tier}.glb")
        for p in (None,.12,.28,.40,.46,.52,.56,.72):
            lt=triangles(left,lb,pose_for("hand_l",p) if p is not None else None)
            rt=triangles(right,rb,pose_for("hand_r",p) if p is not None else None)
            a,c=bounds(lt),bounds(rt); reflected=[[-c[1][0],c[0][1],c[0][2]],[-c[0][0],c[1][1],c[1][2]]]
            err=max(abs(x-y) for v,w in zip(a,reflected) for x,y in zip(v,w))
            assert err<2e-7 and math.isclose(sum(area(*v) for _,v,_,_,_ in lt),sum(area(*v) for _,v,_,_,_ in rt),rel_tol=2e-6), (tier,p,err)
            mirror.append({"tier":tier,"pose_rad":p,"reflected_bounds_error_m":err})
    (HERE/"review/mirror-check.json").write_text(json.dumps(mirror,indent=2)+"\n",encoding="utf-8")
    if not args.skip_previews:fit_evidence()
    (HERE/"metrics.json").write_text(json.dumps(out,indent=2)+"\n",encoding="utf-8")
if __name__=="__main__":main()
