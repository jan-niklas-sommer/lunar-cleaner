"""Independent GLB readback validation and CPU-zbuffer visual witnesses.
Standard library only; not a native Bevy import or gameplay acceptance.
"""
from pathlib import Path
import math, json, struct, hashlib, zlib, collections
from array import array
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
KEYS=("gasanschluss","pipe","coupling","pipe_support","pipeline","solarzelle","speicher","gasfeld")
IDENT=(0.,0.,0.,1.); ZERO=(0.,0.,0.)
def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,b): return tuple(x*b for x in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def norm(a): return math.sqrt(dot(a,a))
def unit(a): return mul(a,1/max(1e-20,norm(a)))
def rotate(q,v):
    a=q[:3];t=mul(cross(a,v),2.)
    return add(v,add(mul(t,q[3]),cross(a,t)))
def compose(a,b):
    v=add(add(mul(a[:3],b[3]),mul(b[:3],a[3])),cross(a[:3],b[:3]))
    return (*v,a[3]*b[3]-dot(a[:3],b[:3]))
def load(p):
    raw=p.read_bytes()
    magic,ver,size=struct.unpack_from("<4sII",raw)
    assert (magic,ver,size)==(b"glTF",2,len(raw)),p
    count,chunk=struct.unpack_from("<I4s",raw,12);assert chunk==b"JSON"
    doc=json.loads(raw[20:20+count])
    binlen,kind=struct.unpack_from("<I4s",raw,20+count);assert kind==b"BIN\0"
    blob=raw[28+count:28+count+binlen]
    assert len(blob)==binlen
    def acc(i):
        a=doc["accessors"][i]; v=doc["bufferViews"][a["bufferView"]]
        fmt,sz={5126:("f",4),5125:("I",4),5123:("H",2),5121:("B",1)}[a["componentType"]]
        dim={"SCALAR":1,"VEC3":3,"VEC2":2,"VEC4":4}[a["type"]]
        stride=v.get("byteStride",sz*dim);off=v.get("byteOffset",0)+a.get("byteOffset",0)
        return [struct.unpack_from("<"+fmt*dim,blob,off+j*stride) for j in range(a["count"])]
    result=[]; anchors={}; xforms={}; node_boxes={}
    def visit(i,t=ZERO,q=IDENT,parent=None):
        n=doc["nodes"][i]
        assert "matrix" not in n and "scale" not in n,p
        t=add(t,rotate(q,n.get("translation",ZERO)));q=compose(q,n.get("rotation",IDENT))
        assert i not in xforms; xforms[i]=(t,q)
        if "mesh" not in n:
            anchors[n["name"]]={"local_translation":list(n.get("translation",ZERO)),"local_rotation":list(n.get("rotation",IDENT)),"world_translation":list(t),"world_rotation":list(q),"parent":parent}
        else:
            pts=[]
            for prim in doc["meshes"][n["mesh"]]["primitives"]:
                assert prim.get("mode",4)==4
                vertices=[add(t,rotate(q,v)) for v in acc(prim["attributes"]["POSITION"])]
                inds=[j[0] for j in acc(prim["indices"])] if "indices" in prim else list(range(len(vertices)))
                rgb=doc["materials"][prim["material"]]["pbrMetallicRoughness"].get("baseColorFactor",[1,1,1,1])[:3]
                assert len(inds)%3==0 and min(inds)>=0 and max(inds)<len(vertices)
                assert all(math.isfinite(x) for v in vertices for x in v)
                for a,b,c in zip(inds[::3],inds[1::3],inds[2::3]):
                    tri=(vertices[a],vertices[b],vertices[c])
                    assert norm(cross(sub(tri[1],tri[0]),sub(tri[2],tri[0])))>1e-9,(p,n["name"],tri)
                    result.append((tri,tuple(rgb),n["name"]))
                    pts.extend(tri)
            node_boxes.setdefault(n["name"],[]).append((tuple(min(v[i] for v in pts) for i in range(3)),tuple(max(v[i] for v in pts) for i in range(3))))
        for c in n.get("children",[]):visit(c,t,q,n.get("name"))
    for i in doc["scenes"][doc.get("scene",0)]["nodes"]:visit(i)
    assert result
    pts=[v for t,_,_ in result for v in t]
    lo=[min(v[i] for v in pts) for i in range(3)];hi=[max(v[i] for v in pts) for i in range(3)]
    def key(v):return tuple(round(x,6) for x in v)
    faces=collections.Counter(tuple(sorted(key(v) for v in t)) for t,_,_ in result)
    duplicate=sum(v-1 for v in faces.values() if v>1)
    return result,anchors,{"sha256":hashlib.sha256(raw).hexdigest(),"triangles":len(result),"bounds_min_m":lo,"bounds_max_m":hi,
        "max_radius_m":max(math.hypot(v[0],v[2]) for v in pts),"duplicate_faces":duplicate,"anchors":anchors,"bytes":len(raw)},node_boxes

def close_list(a,b,abs_tol=1e-6):
    return len(a)==len(b) and all(abs(x-y)<=abs_tol for x,y in zip(a,b))
def assert_anchors(new,old,key):
    assert set(new)==set(old),(key,new,old)
    for k in old:
        assert new[k]["parent"]==old[k]["parent"],(key,k)
        for f in ("local_translation","local_rotation","world_translation","world_rotation"):
            assert close_list(new[k][f],old[k][f]),(key,k,f)
def png(path,w,h,pix):
    def chunk(n,d):return struct.pack(">I",len(d))+n+d+struct.pack(">I",zlib.crc32(n+d)&0xffffffff)
    raw=b"".join(b"\0"+pix[y*w*3:(y+1)*w*3] for y in range(h))
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(raw,8))+chunk(b"IEND",b""))
def srgb(x):return max(0,min(255,round(255*(12.92*x if x<=.0031308 else 1.055*x**(1/2.4)-.055))))
def render(mesh,eye,w=350,h=270):
    view=unit(eye);right=unit(cross((0,1,0),view));up=cross(view,right)
    tris=[]
    for tri,col,name in mesh:
        n=unit(cross(sub(tri[1],tri[0]),sub(tri[2],tri[0])))
        # Two-sided independent diagnostic avoids masking missing rear polygons.
        if dot(n,view)<0:n=mul(n,-1)
        light=.39+.53*max(0,dot(n,unit((-.35,.85,-.45))))+.12*max(0,dot(n,unit((.8,.4,.7))))
        color=bytes(srgb(v*light) for v in col)
        tris.append(([(dot(p,right),dot(p,up),dot(p,view)) for p in tri],color))
    pts=[p for t,_ in tris for p in t];xmin,xmax=min(p[0] for p in pts),max(p[0] for p in pts);ymin,ymax=min(p[1] for p in pts),max(p[1] for p in pts)
    scale=min((w-34)/max(.001,xmax-xmin),(h-34)/max(.001,ymax-ymin));cx=(xmin+xmax)/2;cy=(ymin+ymax)/2
    pixels=bytearray((218,229,220)*(w*h));zbuf=array("f",[-1e20])*(w*h)
    for tri,color in tris:
        a,b,c=[((x-cx)*scale+w/2,h/2-(y-cy)*scale,z) for x,y,z in tri]
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-10:continue
        for y in range(max(0,math.floor(min(a[1],b[1],c[1]))),min(h,math.ceil(max(a[1],b[1],c[1]))+1)):
            for x in range(max(0,math.floor(min(a[0],b[0],c[0]))),min(w,math.ceil(max(a[0],b[0],c[0]))+1)):
                s=((b[1]-c[1])*(x+.5-c[0])+(c[0]-b[0])*(y+.5-c[1]))/den
                t=((c[1]-a[1])*(x+.5-c[0])+(a[0]-c[0])*(y+.5-c[1]))/den
                u=1-s-t
                if min(s,t,u)<-1e-6:continue
                z=s*a[2]+t*b[2]+u*c[2];i=y*w+x
                if z>zbuf[i]: zbuf[i]=z;pixels[3*i:3*i+3]=color
    return pixels
def sheet(path,renders,w,h,cols):
    rows=math.ceil(len(renders)/cols);pix=bytearray((239,235,222)*(cols*w*rows*h))
    for k,raw in enumerate(renders):
        x=k%cols*w;y=k//cols*h
        for y0 in range(h):
            a=((y+y0)*cols*w+x)*3;b=y0*w*3
            pix[a:a+w*3]=raw[b:b+w*3]
    png(path,w*cols,h*rows,pix)

def check_closed_groups(mesh):
    # Reweld split normal vertices for topological readback. Material bands
    # are joined into their intended solid. Repeated same-name instances are
    # disjoint or buried intentional joints; they do not share coincident faces.
    groups=collections.defaultdict(list)
    for t,_,name in mesh:
        if name.startswith("Continuous annular surface"):name="annular"
        if name in ("Curved isolation seat","Formed steel cradle"):name="cradle"
        if name.startswith("Vent basin continuous"):name="vent basin"
        groups[name].append(t)
    def q(v):return tuple(round(x,6) for x in v)
    total=0
    for name,tris in groups.items():
        edges=collections.Counter(tuple(sorted((q(t[i]),q(t[(i+1)%3])))) for t in tris for i in range(3))
        directed=collections.Counter((q(t[i]),q(t[(i+1)%3])) for t in tris for i in range(3))
        volume=sum(dot(t[0],cross(t[1],t[2]))/6 for t in tris)
        assert all(v==2 for v in edges.values()),(name,"open or multiply-used welded edges")
        assert all(v==directed.get((b,a),0) for (a,b),v in directed.items()),(name,"inconsistent winding")
        assert volume>0,(name,"negative signed volume")
        total+=len(edges)
    return {"closed_material_group_count":len(groups),"closed_welded_edges":total}
def front_hit(mesh,x,y):
    # Frontmost exported primitive at a sampled point on the live display plane.
    front=math.inf
    for tri,_,name in mesh:
        a,b,c=tri
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-12:continue
        s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/den
        t=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/den
        u=1-s-t
        if min(s,t,u)>-1e-7:front=min(front,s*a[2]+t*b[2]+u*c[2])
    return front
def check_display(key,mesh):
    # Fixed local coordinates from src/models/supply.rs::display_frame and
    # battery fill pieces. Sample the glyph envelope, not fake mesh state.
    frames={"gasanschluss":(0,2.77,-.443,.15),"pipeline":(0,.53,-.346,.12),
            "solarzelle":(0,.63,-.258,.135),"speicher":(.60,1.56,-1.063,.23)}
    if key not in frames:return None
    x,y,z,scale=frames[key]
    points=[(x+scale*.42*i/4,y+scale*.42*j/4) for i in range(-4,5) for j in range(-4,5)]
    if key=="speicher":
        points.extend((-.16+i*.115+o,1.42+.25*j/10) for i in range(5) for o in (-.039,0,.039) for j in range(11))
    gap=min(front_hit(mesh,xx,yy)-(z+.003) for xx,yy in points)
    assert gap>=-1e-5,(key,"live glyph mesh occluded",gap)
    return {"checked_samples":len(points),"minimum_screen_clearance_m":gap}
def point_seg_dist2(a,b):
    # distance origin to a segment in the projected x/y plane
    d=sub(b,a);t=max(0,min(1,-dot(a,d)/max(1e-20,dot(d,d))))
    return norm(add(a,mul(d,t)))
def validate_saddle(mesh):
    # The cradle and visible foot are external to pipe cross-section. For each
    # projected triangle verify origin not contained and edge radial clearance.
    r_min=1e9
    for tri,_,name in mesh:
        v=[(x,y-.4,0.) for x,y,z in tri]
        s=[cross(sub(v[(i+1)%3],v[i]),mul(v[i],-1))[2] for i in range(3)]
        if abs(cross(sub(v[1],v[0]),sub(v[2],v[0]))[2])>1e-10 and (min(s)>=0 or max(s)<=0):r=0.
        else:r=min(point_seg_dist2(v[i],v[(i+1)%3]) for i in range(3))
        r_min=min(r_min,r)
    assert r_min>=.199,(r_min,"cradle penetrates pipe")
    return r_min
def bore_profile(mesh,maximum_radius=1.1):
    # Extract actual inner ring radii, independent of generator.
    rows=collections.defaultdict(list)
    for tri,_,_ in mesh:
        for x,y,z in tri:
            r=math.hypot(x,z)
            if r < maximum_radius:rows[round(y,5)].append(r)
    return sorted((y,min(v)) for y,v in rows.items())
def linear_at(profile,y):
    if y<=profile[0][0]:return profile[0][1]
    if y>=profile[-1][0]:return profile[-1][1]
    for (a,r),(b,s) in zip(profile,profile[1:]):
        if a<=y<=b:return r+(s-r)*(y-a)/(b-a)
def assembly(pipe_mesh,coupling_mesh,lod):
    # Actual GLB profile sampled in runtime dimensions. Conservative circle
    # envelope, half-turn axis bisector, gap .018-.055 (segment >=.30 m), sleeve .18m.
    # Include aligned straight and representative 12-degree bend (6 per half).
    prof=bore_profile(coupling_mesh);p_prof=bore_profile(pipe_mesh)
    seg=(32,20,16)[lod]; chord=math.cos(math.pi/seg)
    gaps=[]
    for angle in (0,4,8,12):
        half=math.radians(angle/2)
        minimum=1e9
        # Pipe distal cross sections entirely outside sleeve ignored.
        for i in range(151):
            s=.018+.107*i/150
            # Outer conservative radius 0.20; the actual pipe outer never exceeds it.
            for j in range(360):
                phase=j*math.tau/360
                x=.20*math.cos(phase)*math.cos(half)+s*math.sin(half)
                y=s*math.cos(half)-.20*math.cos(phase)*math.sin(half)
                z=.20*math.sin(phase)
                if abs(y)>.09:continue
                r=math.hypot(x,z)
                # Chord correction covers minimum polygonal bore, with all possible
                # roll angles. Actual non-circular outer geometry is conservatively circumscribed.
                bore=.20*linear_at(prof,y/.18)*chord
                minimum=min(minimum,bore-r)
        gaps.append({"bend_deg":angle,"minimum_conservative_clearance_m":minimum})
    # Coarsest polygon is deliberately not allowed to shrink bore below the ring radius.
    assert all(v["minimum_conservative_clearance_m"]>0 for v in gaps),(lod,gaps)
    return gaps

def placed(mesh,t,axis_deg=0,scale=(1,1,1)):
    a=math.radians(axis_deg); q=(0,0,math.sin(a/2),math.cos(a/2))
    return [(tuple(add(t,rotate(q,tuple(v[i]*scale[i] for i in range(3)))) for v in tri),col,n) for tri,col,n in mesh]

def main():
    report={"description":"Independent exported GLB candidate-only readback. No native visual acceptance.","models":{}}
    review=HERE/"review";review.mkdir(exist_ok=True)
    parsed={}
    for key in KEYS:
        old,anchors,om,_=load(REPO/"assets/models/supply"/(key+".glb"))
        entity={"original":om,"lods":[]}; meshes=[]
        for lod in range(3):
            mesh,mark,m,boxes=load(HERE/(key+"_lod"+str(lod)+".glb"))
            assert_anchors(mark,anchors,key)
            assert m["duplicate_faces"]==0,(key,lod,m["duplicate_faces"])
            m.update(check_closed_groups(mesh))
            if len(entity["lods"]): assert m["triangles"]<entity["lods"][-1]["triangles"],key
            if key in ("pipe","coupling"):
                assert abs(m["bounds_min_m"][1]+.5)<1e-6 and abs(m["bounds_max_m"][1]-.5)<1e-6,key
                assert abs(m["max_radius_m"]-(1. if key=="pipe" else 1.18))<1e-6,key
            if key=="pipe_support": m["minimum_radius_from_real_pipe_axis_m"]=validate_saddle(mesh)
            clearance=check_display(key,mesh)
            if clearance:m["display_clearance"]=clearance
            meshes.append(mesh);entity["lods"].append(m)
            parsed[key,lod]=mesh
            print(key,lod,m["triangles"],"bounds",tuple(round(i,3) for i in m["bounds_min_m"]),tuple(round(i,3) for i in m["bounds_max_m"]),flush=True)
        entity["combined_sha256"]=hashlib.sha256("".join(m["sha256"] for m in entity["lods"]).encode()).hexdigest()
        report["models"][key]=entity
        # three exported views, original and LODs from the same eye.
        angles=((2.,1.3,-2.8),(-2.2,1.9,2.4),(.2,3.8,-1.7))
        sheet(review/(key+"_angles.png"),[render(meshes[0],eye) for eye in angles],350,270,3)
        sheet(review/(key+"_lods.png"),[render(mesh,angles[0],300,235) for mesh in [old]+meshes],300,235,4)
    report["pipe_assembly"]={}
    for lod in range(3):
        m=assembly(parsed["pipe",lod],parsed["coupling",lod],lod)
        report["pipe_assembly"][str(lod)]=m
        # Render actual two aligned pipe pieces plus sleeve at correct runtime dimensions.
        mesh=placed(parsed["pipe",lod],(0,-.5,0),0,(.2,.89,.2))+placed(parsed["pipe",lod],(0,.5,0),0,(.2,.89,.2))+placed(parsed["coupling",lod],ZERO,0,(.2,.18,.2))
        if lod==0:sheet(review/"actual_pipe_joint.png",[render(mesh,eye) for eye in ((1.8,1.1,-2.),(.1,2.6,-1.7))],350,270,2)
    (HERE/"metrics.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("Validated all 8 x 3 exported candidate GLBs: exact anchor transforms, finite/indices/triangle area, unique faces, progressively fewer LOD triangles, fixed pipe end/radii and support clearance.")
if __name__=="__main__":main()
