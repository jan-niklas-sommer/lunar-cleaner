"""Original Eisplanet art; standard library only. Units m, Y up, -Z forward.

Produces GLB 2.0 with indexed meshes and normals, PBR materials, named rigid
joints and empty anchors, plus software-projected PNG inspection views.
No textures or external assets. These are fictional game designs.
"""
import json
import math
import struct
import zlib
from array import array
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "assets" / "models"
PI = math.pi
PAL = {
    "ivory": ((.64,.77,.81), .22, .45),
    "slate": ((.09,.17,.22), .45, .44),
    "rubber": ((.032,.046,.054), .05, .86),
    "steel": ((.42,.52,.57), .74, .34),
    "teal": ((.045,.52,.48), .25, .48),
    "orange": ((.82,.20,.045), .22, .52),
    "violet": ((.37,.13,.62), .18, .52),
    "amber": ((.92,.48,.06), .25, .27),
    "cyan": ((.07,.75,.93), .35, .29),
    "visor": ((.042,.16,.25), .55, .17),
    "solar": ((.045,.11,.26), .52, .23),
    "gas": ((.05,.55,.18), .15, .55),
    "black": ((.012,.025,.035), .12, .70),
    "industrial_shell": ((.45,.58,.64), .18,.64),
    "industrial_frame": ((.035,.075,.105), .38,.60),
    "coated": ((.055,.27,.27), .30,.58),
}
def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,s): return tuple(x*s for x in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
    n=math.sqrt(dot(a,a))
    return mul(a,1/n) if n>1e-12 else (0,1,0)
def quat(axis,angle):
    v=mul(unit(axis),math.sin(angle/2))
    return (*v,math.cos(angle/2))
def rotate(q,v):
    a=q[:3]; t=mul(cross(a,v),2)
    return add(v,add(mul(t,q[3]),cross(a,t)))
def compose(a,b):
    v=add(add(mul(a[:3],b[3]),mul(b[:3],a[3])),cross(a[:3],b[:3]))
    return (*v,a[3]*b[3]-dot(a[:3],b[:3]))
IDENT=(0,0,0,1)
ORIGIN=(0,0,0)

class Model:
    def __init__(self,name):
        self.name=name
        self.nodes=[]
        self.meshes=[]
        self.primitives=[]
        self.blob=bytearray()
        self.views=[]
        self.acc=[]
        self.materials=[]
        self.matids={}
        self.roots=[]
        self.animations=[]
        self.skins=[]
        self.flexibles={}
    def node(self,name,pos=ORIGIN,parent=None,rot=IDENT):
        i=len(self.nodes)
        n={"name":name}
        if pos!=ORIGIN: n["translation"]=list(pos)
        if rot!=IDENT: n["rotation"]=list(rot)
        self.nodes.append(n)
        if parent is None: self.roots.append(i)
        else: self.nodes[parent].setdefault("children",[]).append(i)
        return i
    def material(self,name):
        if name in self.matids:return self.matids[name]
        rgb,metal,rough=PAL[name]
        m={"name":name,"pbrMetallicRoughness":{"baseColorFactor":[*rgb,1],
                 "metallicFactor":metal,"roughnessFactor":rough}}
        if name in ("amber","cyan"):
            m["emissiveFactor"]=[v*.22 for v in rgb]
        i=len(self.materials);self.materials.append(m);self.matids[name]=i
        return i
    def accessor(self,values,vector=False,target=34962):
        while len(self.blob)%4:self.blob.append(0)
        start=len(self.blob)
        if vector:
            self.blob.extend(struct.pack("<"+"f"*(len(values)*3),*(v for a in values for v in a)))
        else:self.blob.extend(struct.pack("<"+"I"*len(values),*values))
        vi=len(self.views);self.views.append({"buffer":0,"byteOffset":start,
            "byteLength":len(self.blob)-start,"target":target})
        a={"bufferView":vi,"componentType":5126 if vector else 5125,
            "count":len(values),"type":"VEC3" if vector else "SCALAR"}
        if vector:
            a["min"]=[min(p[i] for p in values) for i in range(3)]
            a["max"]=[max(p[i] for p in values) for i in range(3)]
        i=len(self.acc);self.acc.append(a);return i
    def shape(self,name,faces,mat,parent=None,pos=ORIGIN,rot=IDENT):
        # Split normals at intentional panel/chamfer edges, no degenerate faces.
        verts=[];normals=[];ind=[];triangles=[]
        for face in faces:
            for j in range(1,len(face)-1):
                p,q,r=face[0],face[j],face[j+1]
                n=cross(sub(q,p),sub(r,p))
                if dot(n,n)<1e-14:continue
                n=unit(n)
                k=len(verts);verts.extend((p,q,r));normals.extend((n,)*3)
                ind.extend((k,k+1,k+2));triangles.append((p,q,r,n))
        if not verts:raise ValueError(name)
        prim={"attributes":{"POSITION":self.accessor(verts,vector=True),
            "NORMAL":self.accessor(normals,vector=True)},"indices":self.accessor(ind,target=34963),
            "material":self.material(mat)}
        i=len(self.meshes);self.meshes.append({"name":name,"primitives":[prim]})
        n=self.node(name,pos,parent,rot)
        self.nodes[n]["mesh"]=i
        self.primitives.append((n,triangles,mat))
        return n
    def box(self,name,p,size,mat,parent=None,b=.04,rot=IDENT):
        x,y,z=map(lambda x:x*.5,size)
        b=min(b,x*.45,y*.45,z*.45)
        def ring(yy,xx,zz,k):
            # Viewed from top: CCW when using x,z coordinates in reverse order.
            return [(xx-k,yy,zz),(-xx+k,yy,zz),(-xx,yy,zz-k),(-xx,yy,-zz+k),
                    (-xx+k,yy,-zz),(xx-k,yy,-zz),(xx,yy,-zz+k),(xx,yy,zz-k)]
        rr=[ring(-y,x-b,z-b,b*.45),ring(-y+b,x,z,b),
            ring(y-b,x,z,b),ring(y,x-b,z-b,b*.45)]
        faces=[rr[0][::-1],rr[-1]]
        for a,c in zip(rr,rr[1:]):
            for i in range(8):
                j=(i+1)%8
                # Outward normal.
                face=(a[i],a[j],c[j],c[i])
                mid=mul(add(add(a[i],a[j]),add(c[i],c[j])),.25)
                normal=cross(sub(face[1],face[0]),sub(face[2],face[0]))
                faces.append(face if dot(normal,(mid[0],0,mid[2]))>=0 else face[::-1])
        # Ensure horizontal caps face the intended directions.
        for i,axis in enumerate(((0,-1,0),(0,1,0))):
            a,c,d=faces[i][:3]
            if dot(cross(sub(c,a),sub(d,a)),axis)<0:faces[i]=faces[i][::-1]
        return self.shape(name,faces,mat,parent,p,rot)
    def tube(self,name,a,b,r,mat,parent=None,inner=0,r2=None,segments=16):
        # Open ring if inner > 0. Solid decorative pin otherwise.
        axis=unit(sub(b,a));u=unit(cross(axis,(0,1,0) if abs(axis[1])<.9 else (1,0,0)))
        v=unit(cross(axis,u));r2=r if r2 is None else r2
        def ring(p,rad):
            return [add(p,add(mul(u,rad*math.cos(i*2*PI/segments)),mul(v,rad*math.sin(i*2*PI/segments)))) for i in range(segments)]
        x,y=ring(a,r),ring(b,r2);faces=[]
        if inner:ix,iy=ring(a,inner),ring(b,inner)
        for i in range(segments):
            j=(i+1)%segments
            faces.append((x[i],x[j],y[j],y[i]))
            if inner:
                faces.extend(((ix[j],ix[i],iy[i],iy[j]),(x[j],x[i],ix[i],ix[j]),(y[i],y[j],iy[j],iy[i])))
            else:faces.extend(((a,x[j],x[i]),(b,y[i],y[j])))
        return self.shape(name,faces,mat,parent)
    def ell(self,name,p,radii,mat,parent=None,lat=(-PI/2,PI/2),lon=(-PI,PI),n=20,m=10):
        def at(a,b):
            x,y,z=radii
            return (x*math.sin(b)*math.cos(a),y*math.sin(a),-z*math.cos(b)*math.cos(a))
        faces=[]
        for j in range(m):
            a=lat[0]+(lat[1]-lat[0])*j/m;aa=lat[0]+(lat[1]-lat[0])*(j+1)/m
            for i in range(n):
                b=lon[0]+(lon[1]-lon[0])*i/n;bb=lon[0]+(lon[1]-lon[0])*(i+1)/n
                face=[at(a,b),at(a,bb),at(aa,bb),at(aa,b)]
                q=mul(add(add(face[0],face[1]),add(face[2],face[3])),.25)
                if dot(cross(sub(face[1],face[0]),sub(face[2],face[0])),q)<0:face.reverse()
                faces.append(tuple(face))
        return self.shape(name,faces,mat,parent,p)
    def flex_joint(self,name,parent,child,axis,radius,length,mat,segments=12,rings=7):
        """Textile seal across two neighboring joint bones, mixed glTF weights.

        Parent local coordinates at bind pose; each ring transitions from
        weight 1 on parent through 50/50 at the hinge to 1 on the child.
        Ends disappear under the overlapping padded rigid panels.
        """
        axis=unit(axis)
        basis=unit(cross(axis,(0,1,0) if abs(axis[1])<.9 else (0,0,1)))
        ortho=unit(cross(axis,basis))
        node=self.nodes[child]
        pivot=tuple(node.get("translation",ORIGIN))
        rest=tuple(node.get("rotation",IDENT))
        inverse=(-rest[0],-rest[1],-rest[2],rest[3])
        verts=[];normals=[];weights=[];joints=[];indices=[]
        for j in range(rings):
            t=2*j/(rings-1)-1
            w=(t+1)/2
            # Rounded joint seal, with three soft molded ribs.
            rad=radius*(.94+.06*math.cos(3*PI*t)**2)
            along=axis if t<=0 else rotate(rest,axis)
            center=add(pivot,mul(along,length*t))
            for i in range(segments):
                a=2*PI*i/segments
                n=add(mul(basis,math.cos(a)),mul(ortho,math.sin(a)))
                n=unit(add(mul(n,1-w),mul(rotate(rest,n),w)))
                verts.append(add(center,mul(n,rad)));normals.append(n)
                joints.extend((0,1,0,0));weights.extend((1-w,w,0.,0.))
        for j in range(rings-1):
            for i in range(segments):
                a=j*segments+i;b=j*segments+(i+1)%segments;c=b+segments;d=a+segments
                face=[a,b,c,a,c,d]
                if dot(cross(sub(verts[b],verts[a]),sub(verts[c],verts[a])),normals[a])<0:
                    face=[a,c,b,a,d,c]
                indices.extend(face)
        def raw(values,fmt,type_,component,count,target=None):
            while len(self.blob)%4:self.blob.append(0)
            start=len(self.blob);self.blob.extend(struct.pack("<"+fmt*len(values),*values))
            view={"buffer":0,"byteOffset":start,"byteLength":len(self.blob)-start}
            if target:view["target"]=target
            j=len(self.views);self.views.append(view)
            i=len(self.acc);self.acc.append({"bufferView":j,"componentType":component,"count":count,"type":type_})
            return i
        bases=((1.,0.,0.),(0.,1.,0.),(0.,0.,1.))
        ib0=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.]
        cols=tuple(rotate(inverse,v) for v in bases)
        trans=rotate(inverse,mul(pivot,-1))
        ib1=[v for col in cols for v in (*col,0.)]+[*trans,1.]
        ib=raw(ib0+ib1,"f","MAT4",5126,2)
        sid=len(self.skins);self.skins.append({"name":name+" two-bone seal",
            "joints":[parent,child],"skeleton":parent,"inverseBindMatrices":ib})
        attrs={"POSITION":self.accessor(verts,vector=True),
               "NORMAL":self.accessor(normals,vector=True),
               "JOINTS_0":raw(joints,"H","VEC4",5123,len(verts),34962),
               "WEIGHTS_0":raw(weights,"f","VEC4",5126,len(verts),34962)}
        prim={"attributes":attrs,"indices":self.accessor(indices,target=34963),
              "material":self.material(mat)}
        mi=len(self.meshes);self.meshes.append({"name":name,"primitives":[prim]})
        n=self.node(name,parent=parent);self.nodes[n].update(mesh=mi,skin=sid)
        triangles=[]
        for a,b,c in zip(indices[::3],indices[1::3],indices[2::3]):
            triangles.append((verts[a],verts[b],verts[c],unit(cross(sub(verts[b],verts[a]),sub(verts[c],verts[a])))))
        self.primitives.append((n,triangles,mat))
        self.flexibles[n]=(parent,child,pivot,inverse,{p:weights[i*4+1] for i,p in enumerate(verts)})
    def animated_rotation(self,node,times,rotations):
        def floats(values,count,kind):
            while len(self.blob)%4:self.blob.append(0)
            start=len(self.blob);self.blob.extend(struct.pack("<"+"f"*len(values),*values))
            vi=len(self.views);self.views.append({"buffer":0,"byteOffset":start,"byteLength":len(self.blob)-start})
            a={"bufferView":vi,"componentType":5126,"count":count,"type":kind}
            if kind=="SCALAR":a.update(min=[min(values)],max=[max(values)])
            i=len(self.acc);self.acc.append(a);return i
        t=floats(times,len(times),"SCALAR")
        q=floats([v for p in rotations for v in p],len(rotations),"VEC4")
        self.animations.append({"name":"Fugenprobe","samplers":[{"input":t,"output":q,"interpolation":"LINEAR"}],
          "channels":[{"sampler":0,"target":{"node":node,"path":"rotation"}}]})
    def export(self,folder,stem):
        dst=ROOT/folder;dst.mkdir(parents=True,exist_ok=True)
        doc={"asset":{"version":"2.0","generator":"Eisplanet original procedural art"},
             "scene":0,"scenes":[{"name":stem,"nodes":self.roots}],
             "nodes":self.nodes,"meshes":self.meshes,"materials":self.materials,
             "buffers":[{"byteLength":len(self.blob)}],"bufferViews":self.views,"accessors":self.acc}
        if self.animations:doc["animations"]=self.animations
        if self.skins:doc["skins"]=self.skins
        js=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode()
        js+=b" "*((-len(js))%4);data=bytes(self.blob)+b"\0"*((-len(self.blob))%4)
        glb=struct.pack("<4sII",b"glTF",2,12+8+len(js)+8+len(data))+struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(data),b"BIN\0")+data
        (dst/(stem+".glb")).write_bytes(glb)
        if (folder == "bots" and stem in ("kleiner_roboter", "grosser_roboter")) or (folder == "supply" and stem not in ("gasfeld", "pipe_support")):
            # E151: preserve original geometry, joints and emitters; add material/UV only.
            import runpy
            finish = Path(__file__).resolve().parents[1] / "assets/materials/trims/tech/finish.py"
            runpy.run_path(str(finish))['process'](dst/(stem+".glb"))
        self.preview(dst/(stem+"_overview.png"),(1.7,1.1,-2.5))
        self.preview(dst/(stem+"_detail.png"),(1.7,2.4,1.8) if stem=="solarzelle" else (-1.6,.68,-2.5),zoom=1.10)
        print(f"{folder}/{stem}: {len(self.nodes)} nodes, {sum(len(x[1]) for x in self.primitives)} triangles, {len(glb)} B")
    def preview(self,path,eye,zoom=1.0):
        # Independent CPU projection of exactly the exported geometry, not Bevy render.
        transforms={}
        def visit(i,t=ORIGIN,q=IDENT):
            n=self.nodes[i];t=add(t,rotate(q,n.get("translation",ORIGIN)));q=compose(q,n.get("rotation",IDENT))
            transforms[i]=(t,q)
            for c in n.get("children",[]):visit(c,t,q)
        for i in self.roots:visit(i)
        view=unit(eye);right=unit(cross((0,1,0),view));up=cross(view,right)
        tris=[]
        for i,tt,mat in self.primitives:
            t,q=transforms[i]
            rgb,metal,rough=PAL[mat]
            for a,b,c,n in tt:
                if i in self.flexibles:
                    parent,child,pivot,iq,weights=self.flexibles[i]
                    pt,pq=transforms[parent];ct,cq=transforms[child]
                    def skin(x):
                        w=weights[x]
                        a=add(pt,rotate(pq,x));b=add(ct,rotate(cq,rotate(iq,sub(x,pivot))))
                        return add(mul(a,1-w),mul(b,w))
                    p=[skin(x) for x in (a,b,c)]
                    n=unit(cross(sub(p[1],p[0]),sub(p[2],p[0])))
                else:
                    p=[add(t,rotate(q,x)) for x in (a,b,c)]
                    n=rotate(q,n)
                if dot(n,view)<-.001:continue
                light=.28+.64*max(0,dot(n,unit((-.15,.9,-.6))))+.12*max(0,dot(n,unit((.8,.4,.7))))
                color=bytes(int(max(0,min(1,(v*light)**.48))*255) for v in rgb)
                tris.append(([(dot(x,right),dot(x,up),dot(x,view)) for x in p],color))
        if not tris:return
        points=[p for tri,_ in tris for p in tri]
        xmin,xmax=min(p[0] for p in points),max(p[0] for p in points)
        ymin,ymax=min(p[1] for p in points),max(p[1] for p in points)
        w,h=480,360
        scale=zoom*min((w-58)/max(.001,xmax-xmin),(h-58)/max(.001,ymax-ymin))
        cx=(xmin+xmax)/2;cy=(ymin+ymax)/2
        pixels=bytearray((21,35,48)*(w*h));zbuf=array("f",[-1e20])*(w*h)
        for tri,color in tris:
            a,b,c=[((x-cx)*scale+w/2,h/2-(y-cy)*scale,z) for x,y,z in tri]
            den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
            if abs(den)<1e-9:continue
            for y in range(max(0,int(min(a[1],b[1],c[1]))),min(h,int(max(a[1],b[1],c[1]))+1)):
                for x in range(max(0,int(min(a[0],b[0],c[0]))),min(w,int(max(a[0],b[0],c[0]))+1)):
                    s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/den
                    t=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/den
                    u=1-s-t
                    if min(s,t,u)<-.001:continue
                    z=s*a[2]+t*b[2]+u*c[2];i=y*w+x
                    if z<=zbuf[i]:continue
                    zbuf[i]=z;pixels[3*i:3*i+3]=color
        def chunk(name,data):return struct.pack(">I",len(data))+name+data+struct.pack(">I",zlib.crc32(name+data)&0xffffffff)
        png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))
        png+=chunk(b"IDAT",zlib.compress(b"".join(b"\0"+pixels[y*w*3:(y+1)*w*3] for y in range(h)),8))+chunk(b"IEND",b"")
        path.write_bytes(png)

def bolt(m,p,parent=None):
    x,y,z=p;m.tube("Fastener",(x,y-.012,z),(x,y+.012,z),.023,"steel",parent,segments=6)

def reference():
    m=Model("Reference")
    m.node("Ground")
    m.box("Chassis",(.0,.11,.05),(1.2,.22,.85),"slate",b=.055)
    m.box("Insulated casing",(0,.4,.18),(.94,.48,.53),"ivory",b=.07)
    m.box("Service cover",(.0,.65,.18),(.70,.07,.39),"steel",b=.035)
    for x in [-.28,.28]:
        for z in [.04,.32]:bolt(m,(x,.69,z))
    for x in [-.29,.29]:
        m.box("Bearing fork",(x,.49,-.20),(.13,.75,.30),"steel",b=.04)
        m.tube("Bearing collar",(x-.083,.66,-.31),(x+.083,.66,-.31),.13,"rubber",inner=.071)
    p=m.node("NozzlePivot",(0,.66,-.31))
    m.tube("Decorative pivot pin",(-.36,0,0),(.36,0,0),.067,"steel",p)
    m.box("Emitter shell",(0,0,-.22),(.40,.27,.39),"teal",p,b=.05)
    m.tube("Socket lip",(0,0,-.40),(0,0,-.50),.15,"steel",p,inner=.10)
    m.tube("Recess insert",(0,0,-.415),(0,0,-.46),.098,"black",p,inner=.068)
    m.node("Nozzle",(0,0,-.51),p);m.node("Effect",(0,0,-.53),p)
    m.tube("Grip",(-.11,.88,.15),(.11,.88,.15),.041,"rubber")
    for x in [-.12,.12]:m.box("Grip mount",(x,.77,.15),(.07,.22,.10),"steel",b=.03)
    m.node("Grip_R",(0,.88,.15));m.node("Grip_L",(-.105,.88,.15))
    m.animated_rotation(p,[0.,1.,2.,3.,4.],[quat((1,0,0),a*PI/180) for a in (0,-25,0,25,0)])
    m.export("registry","reference")
    for name,angle in [("low",-25),("high",25)]:
        m.nodes[p]["rotation"]=quat((1,0,0),angle*PI/180)
        m.preview(ROOT/"registry"/("reference_pivot_"+name+".png"),(1.7,1.0,-2.5))

def glove(m,parent,side=1,open_pose=False):
    # Grip-relative hand; fingers individually articulated rigid padded sections.
    m.ell("Palm",(side*.060,-.010,.018),(.057,.065,.044),"slate",parent,n=16,m=8)
    m.ell("Thumb ball",(side*.042,-.005,-.033),(.035,.035,.038),"rubber",parent,n=12,m=6)
    m.box("Cuff",(side*.079,-.055,.080),(.12,.12,.105),"ivory",parent,b=.025)
    for i in range(4):
        y=.045-i*.028
        j=m.node(f"Joint_Finger_{i+1}",(side*.050,y,-.007),parent,
                 quat((0,1,0),side*(-.15 if open_pose else -.55)))
        m.ell("Finger pad",(side*-.025,0,-.014),(.033,.014,.025),"rubber",j,n=10,m=6)
        k=m.node(f"Joint_Finger_{i+1}_Tip",(side*-.046,0,-.018),j,quat((0,1,0),side*(-.10 if open_pose else -.55)))
        m.ell("Finger tip",(-side*.017,0,-.010),(.023,.013,.018),"slate",k,n=10,m=6)
        m.flex_joint("Segmented finger fabric",j,k,(-side,0,0),.0105,.014,"rubber",segments=10,rings=5)
    j=m.node("Joint_Thumb",(side*.057,-.052,-.026),parent,quat((0,0,1),side*(-.65)))
    m.ell("Thumb",(side*-.025,.014,-.02),(.032,.024,.021),"slate",j,n=12,m=6)

def helmet(m,parent,accent):
    # A single shared angular contour, split only by material. Every boundary
    # vertex is identical for the shell, gasket slope and recessed visor.
    # This avoids polygon-sized holes along joins of independently sampled caps.
    rx,ry,rz=.222,.242,.216
    lats=sorted(set([-PI/2+i*PI/18 for i in range(19)]+[-.38,-.28,.40,.50]))
    lons=sorted(set([-PI+i*2*PI/32 for i in range(33)]+[-.99,-.89,.89,.99]))
    def at(a,b):
        depth=min(a+.38,.50-a,b+.99,.99-b)
        k=1.-.023*max(0.,min(1.,depth/.10))
        return (rx*k*math.sin(b)*math.cos(a),ry*k*math.sin(a),-rz*k*math.cos(b)*math.cos(a))
    faces={"ivory":[],"rubber":[],"visor":[]}
    for a,aa in zip(lats,lats[1:]):
        for b,bb in zip(lons,lons[1:]):
            lat=(a+aa)/2;lon=(b+bb)/2
            front=-.38<=lat<=.50 and -.99<=lon<=.99
            glass=-.28<=lat<=.40 and -.89<=lon<=.89
            name="visor" if glass else "rubber" if front else "ivory"
            face=[at(a,b),at(a,bb),at(aa,bb),at(aa,b)]
            q=mul(add(add(face[0],face[1]),add(face[2],face[3])),.25)
            if dot(cross(sub(face[1],face[0]),sub(face[2],face[0])),q)<0:face.reverse()
            faces[name].append(tuple(face))
    for k,name in [("ivory","Continuous helmet shell"),("rubber","Visor seal in common edge"),("visor","Recessed visor")]:
        m.shape(name,faces[k],k,parent,(0,.19,0))
    m.box("Helmet rear identification stripe",(0,.27,.213),(.12,.075,.025),accent,parent,b=.012)
    m.tube("Neck ring",(0,-.024,0),(0,.045,0),.144,"rubber",parent,inner=.085)
    for x in [-.20,.20]:m.box("Side clasp",(x,.13,.01),(.052,.09,.10),"steel",parent,b=.017)
def astronaut(stem,accent,seated=False,folder=None,driver=False):
    m=Model(stem)
    # Seated helper origin is the pelvis; free-standing player origin is ground.
    shift=-.92 if seated else 0
    def p(x,y,z=0):return (x,y+shift,z)
    m.node("Ground" if not seated else "Pilot_Pelvis",(0,0,0))
    m.ell("Insulated pelvis",p(0,.91),(.245,.17,.17),"slate",n=18,m=8)
    m.ell("Suit shell",p(0,1.19),(.285,.328,.195),"ivory",n=20,m=10)
    m.box("Chest equipment",p(0,1.28,-.176),(.36,.26,.09),"slate",b=.045)
    m.box("Team chest strip",p(0,1.35,-.227),(.24,.065,.022),accent,b=.014)
    m.box("Backpack shell",p(0,1.18,.19),(.38,.47,.21),"slate",b=.065)
    m.box("Backpack inset panel",p(0,1.18,.31),(.26,.32,.045),"steel",b=.035)
    for side in (-1,1):
        m.box("Harness",p(side*.185,1.16,-.16),(.055,.37,.075),"rubber",b=.02)
    head=m.node("Joint_Head",p(0,1.47))
    helmet(m,head,accent)
    m.node("PilotCamera" if driver else "Camera",(0,.23,-.16),head)
    for side,tag in [(-1,"L"),(1,"R")]:
        shoulder_rot=compose(quat((0,0,1),-side*.16),quat((1,0,0),.89)) if driver else quat((0,0,1),side*.16)
        shoulder=m.node("Joint_Shoulder_"+tag,p(side*.28,1.37),rot=shoulder_rot)
        m.ell("Shoulder pad",(0,-.03,0),(.135,.145,.145),accent,shoulder,n=16,m=8)
        m.ell("Padded upper sleeve",(0,-.18,.0),(.11,.20,.115),"ivory",shoulder,n=16,m=8)
        elbow=m.node("Joint_Elbow_"+tag,(0,-.31,0),shoulder,quat((1,0,0),.69 if driver else (.85 if seated else .23)))
        m.flex_joint("Flexible elbow sleeve",shoulder,elbow,(0,-1,0),.104,.075,"rubber",segments=16,rings=7)
        m.ell("Forearm sleeve",(0,-.14,-.024),(.095,.165,.102),"ivory",elbow,n=14,m=7)
        hand=m.node("Joint_Hand_"+tag,(0,-.27,-.015),elbow,quat((1,0,0),-PI/2))
        glove(m,hand,side)
        hip=m.node("Joint_Hip_"+tag,p(side*.125,.86),rot=quat((1,0,0),1.48 if seated else 0))
        m.ell("Upper trouser",(0,-.20,0),(.135,.245,.144),"slate",hip,n=14,m=8)
        knee=m.node("Joint_Knee_"+tag,(0,-.40,0),hip,quat((1,0,0),-1.42 if seated else 0))
        m.ell("Knee reinforcement",(0,0,-.065),(.12,.12,.102),accent,knee,n=12,m=6)
        m.ell("Lower trouser",(0,-.17,0),(.105,.205,.117),"ivory",knee,n=14,m=8)
        m.box("Boot",(0,-.37,-.075),(.22,.18,.33),"rubber",knee,b=.05)
        m.box("Non-slip sole",(0,-.445,-.084),(.235,.055,.34),"slate",knee,b=.022)
        for z in (-.20,-.11,-.02):m.box("Tread",(0,-.472,z),(.20,.022,.038),"black",knee,b=.006)
    folder=folder or ("bots" if seated else "player")
    m.export(folder,stem)
    # Software deformation inspection at a deep elbow bend.
    for node in m.nodes:
        if node["name"].startswith("Joint_Elbow_"):node["rotation"]=quat((1,0,0),1.25)
    m.preview(ROOT/folder/(stem+"_bend.png"),(1.7,1.1,-2.5))

def hand(stem,side):
    m=Model(stem);root=m.node("Grip_R" if side==1 else "Grip_L")
    glove(m,root,side)
    m.export("player",stem)
    for name,angle in [("open",-.12),("closed",-.72)]:
        for n in m.nodes:
            if n["name"].startswith("Joint_Finger_"):n["rotation"]=quat((0,1,0),side*angle)
        m.preview(ROOT/"player"/(stem+"_"+name+".png"),(1.7,1.1,-2.5))

def robot(stem,wide):
    m=Model(stem);w=3.0 if wide else 1.0;length=w*.92
    m.node("Ground")
    m.box("Underframe",(0,w*.17,.0),(w*.66,w*.18,length),"industrial_frame",b=w*.06)
    m.box("Insulated hull",(0,w*.39,.04),(w*.66,w*.35,length*.75),"industrial_shell",b=w*.09)
    m.box("Maintenance panel",(0,w*.58,.07),(w*.46,w*.055,length*.50),"coated",b=w*.024)
    for s in [-1,1]:
        x=s*w*.37
        m.box("Track carrier",(x,w*.18,0),(w*.24,w*.26,length),"rubber",b=w*.09)
        for k,z in enumerate([-.31*w,0,.31*w]):
            m.tube("Wheel hub",(x-s*w*.10,w*.17,z),(x+s*w*.13,w*.17,z),w*.11,"steel",segments=16)
            m.tube("Inset hub cap",(x+s*w*.131,w*.17,z),(x+s*w*.15,w*.17,z),w*.065,"industrial_frame")
            j=m.node(f"WheelSpin_{s}_{k}",(x+s*w*.150,w*.17,z))
            # Recessed axle-face spokes rotate around their actual axle.
            m.box("Spoke inset",(s*w*.005,0,0),(w*.018,w*.102,w*.016),"steel",j,b=w*.004)
            m.box("Spoke inset",(s*w*.008,0,0),(w*.018,w*.016,w*.102),"steel",j,b=w*.004)
        for z in [-.34*w,-.17*w,0,.17*w,.34*w]:m.box("Track shoe",(x,w*.045,z),(w*.235,w*.064,w*.16),"industrial_frame",b=w*.014)
        m.box("Front beam bracket",(s*w*.28,w*.29,-w*.44),(w*.11,w*.26,w*.24),"steel",b=w*.025)
    m.box("Load beam",(0,w*.29,-w*.53),(w*.86,w*.13,w*.13),"steel",b=w*.025)
    count=3 if wide else 1
    for i in range(count):
        x=w*((i+.5)/count-.5)*.8
        m.box("Gimbal fork left",(x-w*.09,w*.22,-w*.58),(w*.06,w*.23,w*.17),"industrial_frame",b=w*.018)
        m.box("Gimbal fork right",(x+w*.09,w*.22,-w*.58),(w*.06,w*.23,w*.17),"industrial_frame",b=w*.018)
        p=m.node("NozzlePivot" if i==0 else f"NozzlePivot_{i+1}",(x,w*.24,-w*.63))
        m.tube("Axle",(-w*.115,0,0),(w*.115,0,0),w*.036,"steel",p)
        m.box("Heat module",(0,0,-w*.07),(w*.13,w*.13,w*.17),"orange",p,b=w*.025)
        m.tube("Fictional glow outlet",(0,0,-w*.15),(0,0,-w*.22),w*.055,"steel",p,inner=w*.036)
        m.node("Nozzle" if i==0 else f"Nozzle_{i+1}",(0,0,-w*.23),p)
        # Visual cable sleeve resting against the support fork, with a round
        # protective bend and a bonded collar at the moving shell.
        q0=(x,w*.38,-w*.47);q1=(x,w*.43,-w*.55);q2=(x,w*.38,-w*.63)
        m.tube("Decorative insulated sleeve",q0,q1,w*.019,"rubber",segments=10)
        m.ell("Rounded cable bend",q1,(w*.020,)*3,"rubber",n=10,m=5)
        m.tube("Decorative insulated sleeve",q1,q2,w*.019,"rubber",segments=10)
        q3=(x,w*.37,-w*.705)
        m.ell("Rounded cable bend",q2,(w*.020,)*3,"rubber",n=10,m=5)
        m.tube("Decorative insulated sleeve",q2,q3,w*.019,"rubber",segments=10)
        m.tube("Module top collar",(0,w*.066,-w*.075),(0,w*.13,-w*.075),w*.026,"steel",p,segments=12)

    # Two bounded indicator panels set into the actual front/back hull.
    # Three bars are reshaped into I/II/III or a moving sequence by ECS.
    for side in [-1,1]:
        hull_z=.04+side*length*.75*.5
        m.box("Status recess",(0,w*.50,hull_z+side*w*.018),(w*.34,w*.12,w*.05),"black",b=w*.012)
        for i in range(3):
            m.box(f"Status signal_{i}",((i-1)*w*.086,w*.50,hull_z+side*w*.048),
                  (w*.052,w*.072,w*.018),"amber",b=w*.005)

    m.node("Joint_Signal",(0,w*.62,0))
    m.node("Effect",(0,w*.06,-w*.71))
    m.export("bots",stem)

def gas_tap():
    m=Model("Gasanschluss");m.node("Ground")
    m.box("Embedded footing",(0,.13,0),(1.5,.36,1.45),"industrial_frame",b=.11)
    m.tube("Socket collar",(0,.28,0),(0,.51,0),.46,"steel",inner=.27)
    m.tube("Protective riser",(0,.46,0),(0,2.7,0),.20,"coated")
    m.box("Flanged junction",(0,2.75,0),(.72,.46,.78),"industrial_shell",b=.10)
    m.box("Recessed gauge",(0,2.77,-.394),(.44,.25,.065),"black",b=.03)
    m.box("Gauge display",(0,2.77,-.433),(.35,.19,.012),"visor",b=.012)
    m.tube("Coupling collar",(0,1.36,-.10),(0,1.36,-.47),.17,"steel",inner=.105)
    m.tube("Socket liner",(0,1.36,-.28),(0,1.36,-.465),.103,"rubber",inner=.071)
    m.node("Nozzle",(0,1.36,-.48));m.node("Effect",(0,1.36,-.50))
    m.tube("Lower rotary manifold",(0,.27,0),(0,.64,0),.45,"steel",inner=.21)
    m.tube("Manifold isolation band",(0,.36,0),(0,.43,0),.455,"rubber",inner=.43)
    for x in [-.53,.53]:
        m.box("Column brace",(x,.58,0),(.13,.62,.20),"steel",b=.035)
    m.export("supply","gasanschluss")
def pipe(stem,coupling=False):
    m=Model(stem);m.node("Ground")
    # Axis +Y for exact legacy segment transform; unit hull radius and unit length.
    if coupling:
        m.tube("Connection sleeve",(0,-.5,0),(0,.5,0),1.18,"steel",inner=1.0)
    else:
        m.tube("Pipe barrel",(0,-.5,0),(0,.5,0),1.0,"coated",inner=.76)
    m.export("supply",stem)
def pipe_support():
    m=Model("Pipe saddle");m.node("Ground")
    m.box("Embedded foot",(0,.035,0),(.67,.14,.38),"industrial_frame",b=.045)
    m.box("Pedestal",(0,.126,0),(.23,.148,.24),"steel",b=.025)
    for side in [-1,1]:
        m.box("V saddle cheek",(side*.15,.217,0),(.11,.23,.22),"steel",
            b=.02,rot=quat((0,0,1),-side*.67))
        m.box("Isolation pad",(side*.137,.259,0),(.043,.13,.223),"rubber",
            b=.009,rot=quat((0,0,1),-side*.67))
        m.tube("Captive fastener",(side*.24,.09,0),(side*.24,.13,0),.039,"steel",segments=10)
    m.export("supply","pipe_support")
def junction():
    m=Model("Pipeline");m.node("Ground")
    m.box("Anchored base",(0,.09,0),(1.1,.22,1.1),"industrial_frame",b=.06)
    m.tube("Riser",(0,.12,0),(0,.57,0),.15,"steel")
    m.box("Junction block",(0,.43,0),(.63,.34,.63),"industrial_shell",b=.065)
    m.tube("Rotary lower junction",(0,.25,0),(0,.48,0),.43,"steel",inner=.14)
    m.box("Status frame",(0,.53,-.322),(.33,.19,.045),"black",b=.017)
    m.box("Status face",(0,.53,-.342),(.27,.15,.014),"visor",b=.012)
    m.node("Nozzle",(0,.4,-.33));m.export("supply","pipeline")
def solar():
    m=Model("Solar");m.node("Ground")
    m.box("Ground flange",(0,.09,0),(1.2,.22,1.0),"industrial_frame",b=.06)
    m.tube("Post",(0,.17,0),(0,1.24,0),.12,"steel")
    m.box("Pivot clevis",(0,1.20,0),(.48,.25,.24),"steel",b=.055)
    m.box("Control enclosure",(0,.63,-.115),(.39,.36,.25),"industrial_frame",b=.034)
    m.box("Control display",(0,.63,-.246),(.28,.18,.018),"visor",b=.012)
    m.tube("Cable boot at mast",(0,.10,0),(0,.27,0),.22,"rubber",inner=.12)
    m.tube("Protected cable spine",(0,.27,-.11),(0,.48,-.11),.037,"rubber")
    m.tube("Protected cable spine",(0,.80,-.11),(0,1.15,-.11),.037,"rubber")
    p=m.node("Joint_Panel",(0,1.36,0),rot=quat((1,0,0),.5))
    m.box("Framed backing",(0,0,0),(3.0,.13,2.0),"steel",p,b=.05)
    m.box("Gasket",(0,.066,0),(2.86,.02,1.86),"rubber",p,b=.018)
    # Cell surfaces are separate from frame with distinct narrow inset seams.
    for i in range(6):
        for j in range(4):
            x=(i-2.5)*.465;z=(j-1.5)*.455
            m.box("Inset photovoltaic tile",(x,.081,z),(.442,.017,.427),"solar",p,b=.004)
    m.box("Junction underside",(0,-.11,.77),(.56,.13,.25),"industrial_frame",p,b=.04)
    m.node("Effect",(0,.09,.0),p)
    m.export("supply","solarzelle")
def battery():
    m=Model("Speicher");m.node("Ground")
    m.box("Ground sled",(0,.12,0),(3.05,.29,2.03),"industrial_frame",b=.11)
    m.box("Sealed cable entry skirt",(0,.10,0),(3.055,.105,2.036),"rubber",b=.031)
    m.box("Insulated case",(0,1.04,0),(2.84,1.7,1.87),"industrial_shell",b=.14)
    m.box("Top cover",(0,1.94,0),(2.60,.15,1.65),"steel",b=.07)
    m.box("Inset service panel",(0,1.06,-.935),(2.25,1.26,.085),"industrial_frame",b=.075)
    m.box("Display surround",(.26,1.55,-.988),(1.22,.47,.085),"black",b=.035)
    m.box("Display",(.26,1.55,-1.046),(1.10,.39,.02),"visor",b=.018)
    for i in range(5):
        m.box("Recessed charge segment",(-.16+i*.115,1.545,-1.057),(.09,.27,.004),
              "black",b=.001)
    m.box("Instrument divider",(.43,1.55,-1.059),(.018,.30,.007),"steel",b=.002)
    m.node("Effect",(.36,1.55,-1.06))
    for x in [-.64,-.25]:
        m.tube("Charging flange",(x,.65,-.95),(x,.65,-1.09),.16,"steel",inner=.102)
        m.tube("Lined socket",(x,.65,-.98),(x,.65,-1.087),.10,"rubber",inner=.067)
    m.node("Nozzle",(-.64,.65,-1.10))
    for x in [-1.23,1.23]:
        for y in [.38,1.66]:m.box("Support clamp",(x,y,.0),(.22,.15,1.97),"coated",b=.036)
    m.export("supply","speicher")
def revealed_field():
    m=Model("Gas discovery");m.node("Ground")
    # Abstract stylised crystalline deposit: irregular low polygonal rims.
    for i in range(12):
        a=i*PI/6;r=2.3+(i%3)*.65;x=r*math.cos(a);z=r*math.sin(a)
        h=.27+(i%4)*.24
        m.box("Embedded ice-green deposit",(x,h*.22,z),(.56,h,.82),"gas",b=.085,rot=quat((0,1,0),-a))
    m.box("Low central formation",(0,.12,0),(1.9,.30,1.55),"gas",b=.12)
    m.export("supply","gasfeld")
def seat():
    m=Model("Seat reference");m.node("Ground")
    m.box("Pedestal",(0,.20,0),(.65,.40,.65),"slate",b=.10)
    m.box("Seat cushion",(0,.51,0),(.57,.20,.60),"rubber",b=.075)
    m.box("Backrest",(0,.90,.30),(.58,.68,.17),"teal",b=.075)
    m.box("Head rest",(0,1.32,.32),(.39,.17,.16),"rubber",b=.05)
    m.node("Seat_Helper",(0,.68,0))
    m.node("Seat_Driver",(0,.68,0))
    m.node("Camera",(0,1.42,-.08));m.export("registry","seat")

if __name__=="__main__":
    reference();seat()
    astronaut("host","orange");astronaut("guest","violet")
    hand("hand_r",1);hand("hand_l",-1)
    astronaut("host_seated","orange",True,folder="player",driver=True)
    astronaut("guest_seated","violet",True,folder="player",driver=True)
    astronaut("helper","teal",True,folder="bots",driver=True)
    robot("kleiner_roboter",False);robot("grosser_roboter",True)
    gas_tap();junction();pipe("pipe");pipe("coupling",True);pipe_support();solar();battery();revealed_field()
