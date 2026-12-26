"""Original Eisplanet vehicle models; offline stdlib GLB writer and orthographic previews.
No imported meshes, images or fonts. Y up, X right, -Z forward, metres.
"""
from pathlib import Path
from math import sin, cos, pi, sqrt
from collections import defaultdict
import json, struct, zlib, argparse

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "assets" / "models"
# linear RGB base factors: color, metal, rough, alpha
MAT = {
 "sage": ((.23,.32,.22),.28,.47,1), "olive":((.13,.19,.12),.20,.56,1),
 "orange":((.95,.31,.06),.20,.38,1), "ochre":((.63,.19,.03),.30,.52,1),
 "blue":((.08,.29,.49),.22,.39,1), "navy":((.04,.105,.17),.3,.50,1),
 "ivory":((.78,.81,.78),.12,.42,1), "red":((.68,.06,.035),.25,.36,1),
 "rubber":((.035,.04,.045),.02,.92,1), "tread":((.065,.07,.07),.01,.92,1),
 "steel":((.28,.32,.34),.75,.38,1),"aluminium":((.62,.65,.66),.82,.33,1),
 "frame":((.055,.065,.075),.42,.49,1),"black":((.018,.024,.03),.1,.60,1),
 "glass":((.075,.23,.31),.10,.17,.27),"warm":((1.,.72,.24),.03,.28,1),
 "teal":((.08,.68,.61),.3,.34,1),"violet":((.30,.16,.50),.45,.32,1),
 "ship":((.28,.34,.45),.60,.40,1),"shipdark":((.10,.13,.20),.55,.47,1),
 "seat":((.15,.18,.20),.02,.80,1),"panel":((.06,.08,.105),.4,.51,1),
}
def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,x): return tuple(t*x for t in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def norm(a):
    l=sqrt(dot(a,a))
    return mul(a,1/l) if l>1e-12 else (0,0,0)
def mean(a,b): return mul(add(a,b),.5)
def center(items): return mul(tuple(sum(p[i] for p in items) for i in range(3)),1/len(items))

class Model:
    def __init__(self,key,family,lod):
        self.key=key; self.family=family; self.lod=lod
        self.nodes=[{"name":"Ground","translation":[0,0,0],"children":[]}]
        self.groups=defaultdict(list);self.current=0
        self.steps=12 if lod else 24
    def node(self,name,at=(0,0,0),parent=0):
        idx=len(self.nodes); self.nodes.append({"name":name,"translation":list(at),"children":[]})
        self.nodes[parent]["children"].append(idx); return idx
    def anchor(self,name,at,parent=0): return self.node(name,at,parent)
    def face(self,points,material,node=None,reverse=False):
        if reverse: points=points[::-1]
        node=self.current if node is None else node
        for i in range(1,len(points)-1):
            a,b,c=points[0],points[i],points[i+1]; n=norm(cross(sub(b,a),sub(c,a)))
            if dot(n,n)>.9: self.groups[(node,material)].append((a,b,c,n))
    def shells(self,rings,material,node=None,patch=None,caps=True):
        n=len(rings[0])
        for k in range(len(rings)-1):
            for i in range(n):
                j=(i+1)%n
                mat=patch(k,i) if patch else material
                if mat: self.face([rings[k][i],rings[k][j],rings[k+1][j],rings[k+1][i]],mat,node)
        if caps:
            self.face(rings[0],material,node,True);self.face(rings[-1],material,node)
    def box(self,c,size,mat,node=None,bevel=.04):
        x,y,z=c;w,h,d=(v*.5 for v in size);b=min(bevel,w*.45,h*.45,d*.45)
        def ring(zz,ww,hh,bb):
            bb=min(bb,ww*.45,hh*.45)
            xy=[(ww,-hh+bb),(ww,hh-bb),(ww-bb,hh),(-ww+bb,hh),(-ww,hh-bb),(-ww,-hh+bb),(-ww+bb,-hh),(ww-bb,-hh)]
            return [(x+u,y+v,z+zz) for u,v in xy]
        if self.lod: b=min(b,.016)
        self.shells([ring(-d,w-b,h-b,b*.55),ring(-d+b,w,h,b),ring(d-b,w,h,b),ring(d,w-b,h-b,b*.55)],mat,node)
    def poly_z(self, xy, low, high, mat,node=None):
        self.shells([[(x,y,low) for x,y in xy],[(x,y,high) for x,y in xy]],mat,node)
    def plate(self, points, thickness, mat,node=None):
        n=norm(cross(sub(points[1],points[0]),sub(points[2],points[0])))
        a=[sub(p,mul(n,thickness*.5)) for p in points];b=[add(p,mul(n,thickness*.5)) for p in points]
        self.shells([a,b],mat,node)
    def cyl(self,a,b,r1,r2,mat,node=None,steps=None,caps=True):
        axis=norm(sub(b,a)); u=norm(cross((0,1,0) if abs(axis[1])<.9 else (1,0,0),axis));v=cross(axis,u)
        n=steps or self.steps
        rings=[[add(c,add(mul(u,r*cos(2*pi*i/n)),mul(v,r*sin(2*pi*i/n)))) for i in range(n)] for c,r in [(a,r1),(b,r2)]]
        self.shells(rings,mat,node,caps=caps)
    def tube(self,pts,r,mat,node=None):
        for a,b in zip(pts,pts[1:]): self.cyl(a,b,r,r,mat,node,8 if self.lod else 12)
    def loft(self,sections,mat,node=None,n=None,patch=None,square=1.0,caps=True):
        n=n or self.steps
        def pot(t):
            return (1 if t>=0 else -1)*abs(t)**square
        rings=[[(cx+sx*pot(cos(i*2*pi/n)),cy+sy*pot(sin(i*2*pi/n)),z) for i in range(n)] for z,cx,cy,sx,sy in sections]
        self.shells(rings,mat,node,patch,caps)
    def torus(self,c,major,minor,mat,node=None,n=None,m=None): # axis z
        n=n or (16 if self.lod else 40);m=m or (5 if self.lod else 10)
        rings=[]
        for i in range(n):
            t=2*pi*i/n; rings.append([add(c,((major+minor*cos(2*pi*j/m))*cos(t),(major+minor*cos(2*pi*j/m))*sin(t),minor*sin(2*pi*j/m))) for j in range(m)])
        for k in range(n):
            for i in range(m):
                self.face([rings[k][i],rings[(k+1)%n][i],rings[(k+1)%n][(i+1)%m],rings[k][(i+1)%m]],mat,node)
    def frame(self,points,r,mat="frame",node=None):
        self.tube(points+[points[0]],r,mat,node)
    def pane(self,points,frame=.035,node=None):
        self.plate(points,.012,"glass",node); self.frame(points,frame,"frame",node)
    def anchors(self,seat,camera,effect):
        self.anchor("Seat_Driver",seat);self.anchor("Seat_Helper",seat);self.anchor("Camera",camera)
        self.anchor("Nozzle",effect);self.anchor("Effect",effect);self.anchor("NozzlePivot",effect)
    def wheel(self,label,c,r,w,steer=False,parent=0):
        p=self.node("Joint_Steer_"+label,c,parent) if steer else parent
        n=self.node("Joint_Wheel_"+label,(0,0,0) if steer else c,p)
        # free rounded tire shoulder, separate hub and tire, axis X
        for a,b,ra,rb in [(-w/2,-w*.35,r*.90,r),(-w*.35,w*.35,r,r),(w*.35,w/2,r,r*.90)]:
            self.cyl((a,0,0),(b,0,0),ra,rb,"rubber",n,caps=False)
        self.cyl((-w/2,0,0),(w/2,0,0),r*.90,r*.90,"rubber",n,caps=True) # cap rim face
        self.cyl((-w/2-.012,0,0),(w/2+.012,0,0),r*.56,r*.56,"steel",n)
        self.cyl((-w/2-.028,0,0),(w/2+.028,0,0),r*.32,r*.32,"aluminium",n)
        if not self.lod:
            for i in range(20):
                a=i*2*pi/20
                # shallow tread bars across contact surface, oriented tangentially
                for x in (-w*.23,w*.23):
                    p0=(x-w*.20,(r+.006)*cos(a-.045),(r+.006)*sin(a-.045))
                    p1=(x+w*.20,(r+.006)*cos(a-.045),(r+.006)*sin(a-.045))
                    p2=(x+w*.20,(r+.006)*cos(a+.045),(r+.006)*sin(a+.045))
                    p3=(x-w*.20,(r+.006)*cos(a+.045),(r+.006)*sin(a+.045))
                    self.plate([p0,p1,p2,p3],.012,"tread",n)
            for s in (-1,1):
                for i in range(5):
                    a=i*2*pi/5
                    self.cyl((s*(w*.5+.03),r*.22*cos(a),r*.22*sin(a)),(s*(w*.5+.07),r*.22*cos(a),r*.22*sin(a)),r*.045,r*.038,"frame",n,steps=6)
        return n
    def seat(self,anchor,w=.48,d=.48):
        x,y,z=anchor
        self.box((x,y-.16,z),(w,.14,d),"seat",bevel=.07)
        self.box((x,y+.20,z+d*.46),(w,.76,.14),"seat",bevel=.07)
        self.box((x,y+.58,z+d*.46),(w*.55,.18,.15),"seat",bevel=.055)
        self.box((x,y-.29,z),(w*.72,.12,d*.73),"frame")
    def cabin(self,xw,zfront,zback,y_sill,y_roof,mat,seats,frontslant=.12):
        # roof and floor panels + no solid window backing; individual framed openings
        roof_front=zfront+frontslant;roof_back=zback-.07
        self.box((0,y_roof+.06,(roof_front+roof_back)/2),(2*xw+.04,.14,roof_back-roof_front+.14),mat,bevel=.07)
        self.box((0,y_sill-.09,(zfront+zback)/2),(2*xw,.18,zback-zfront+.07),mat)
        ymid=y_sill+.11;top=y_roof-.055;xb=xw-.05
        front=[(-xb,ymid,zfront),(xb,ymid,zfront),(xb-.035,top,roof_front),(-xb+.035,top,roof_front)]
        self.pane(front,.045)
        self.tube([(0,ymid,zfront),(0,top,roof_front)],.034,"frame")
        back=[(xb,ymid,zback),(-xb,ymid,zback),(-xb+.035,top,roof_back),(xb-.035,top,roof_back)]
        self.pane(back,.045)
        for side in (-1,1):
            xx=side*xb
            mid=(zfront+zback)*.5
            for z0,z1 in [(zfront,mid-.045),(mid+.045,zback)]:
                q=[(xx,ymid,z0),(xx,ymid,z1),(side*(xb-.035),top,z1-.035),(side*(xb-.035),top,z0+.05)]
                self.pane(q,.042)
            self.tube([(xx,ymid,mid),(side*(xb-.035),top,mid)],.045,mat)
            self.box((side*(xw-.02),ymid-.10,(zfront+zback)*.5),(.045,.15,zback-zfront),mat)
        for seat in seats:self.seat(seat)
        self.box((0,y_sill+.005,zfront+.22),(xw*1.78,.19,.36),"panel",bevel=.06)
        for x,y,z in seats[:1]:
            self.tube([(x,y-.02,z-.30),(x,y+.13,z-.43)],.045,"steel")
            self.torus((x,y+.13,z-.44),.15,.025,"frame",n=18,m=6)
    def export(self,path):
        data=bytearray();views=[];access=[]; meshes=[];material_keys=list(MAT)
        def pack(vals,fmt,typ,count,mn=None,mx=None,target=34962):
            while len(data)%4:data.append(0)
            start=len(data); data.extend(struct.pack("<"+fmt*len(vals),*vals))
            v=len(views);views.append({"buffer":0,"byteOffset":start,"byteLength":len(data)-start,"target":target})
            a={"bufferView":v,"componentType":5126 if fmt=="f" else 5125,"count":count,"type":typ}
            if mn is not None:a["min"]=mn;a["max"]=mx
            access.append(a);return len(access)-1
        bynode=defaultdict(list)
        for (nid,mat),triangles in self.groups.items():
            pos=[];normal=[];indices=[];unique={}
            for a,b,c,n in triangles:
                for p in (a,b,c):
                    key=tuple(round(x,6) for x in (*p,*n))
                    idx=unique.get(key)
                    if idx is None:
                        idx=len(pos)//3;unique[key]=idx;pos.extend(p);normal.extend(n)
                    indices.append(idx)
            mn=[min(pos[i::3]) for i in range(3)];mx=[max(pos[i::3]) for i in range(3)]
            pa=pack(pos,"f","VEC3",len(pos)//3,mn,mx);na=pack(normal,"f","VEC3",len(normal)//3)
            ia=pack(indices,"I","SCALAR",len(indices),target=34963)
            bynode[nid].append({"attributes":{"POSITION":pa,"NORMAL":na},"indices":ia,"material":material_keys.index(mat)})
        for nid,prims in bynode.items():
            self.nodes[nid]["mesh"]=len(meshes);meshes.append({"name":self.nodes[nid]["name"],"primitives":prims})
        materials=[]
        for key,(rgb,metal,rough,alpha) in MAT.items():
            m={"name":key,"pbrMetallicRoughness":{"baseColorFactor":[*rgb,alpha],"metallicFactor":metal,"roughnessFactor":rough}}
            if alpha<1:m.update(alphaMode="BLEND",doubleSided=True)
            if key in ("warm","teal"):m["emissiveFactor"]=[x*.32 for x in rgb]
            materials.append(m)
        nodes=[{k:v for k,v in x.items() if k!="children" or v} for x in self.nodes]
        doc={"asset":{"version":"2.0","generator":"Eisplanet original vehicle generator"},"scene":0,"scenes":[{"nodes":[0]}],
             "nodes":nodes,"meshes":meshes,"materials":materials,"buffers":[{"byteLength":len(data)}],"bufferViews":views,"accessors":access}
        js=json.dumps(doc,separators=(",",":")).encode()
        js+=b" "*((-len(js))%4);data+=b"\0"*((-len(data))%4)
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_bytes(struct.pack("<4sII",b'glTF',2,12+8+len(js)+8+len(data))+struct.pack("<I4s",len(js),b'JSON')+js+struct.pack("<I4s",len(data),b'BIN\0')+data)
        return len(meshes),sum(len(x) for x in self.groups.values()),len(data)
# Common body with true side-wheel openings. Side skins follow the upper envelope of round wheel clearance.
def car_fenders(m,xouter,ytop,zmin,zmax,zaxles,rad,cy,mat):
    cuts=[zmin,zmax]
    n=8 if m.lod else 16
    for axle in zaxles:
        cuts.extend(axle+rad*cos(pi*i/n) for i in range(n+1))
    cuts=sorted(z for z in cuts if zmin<=z<=zmax)
    def lower(z):
        return max(.55, max((cy+sqrt(max(0,rad*rad-(z-a)**2)) if abs(z-a)<=rad else .55) for a in zaxles))
    for side in (-1,1):
        for z0,z1 in zip(cuts,cuts[1:]):
            if z1-z0<1e-6:continue
            y0,y1=lower(z0),lower(z1);xx=side*xouter
            if min(y0,y1)>ytop-.005:continue
            # wheel pockets are open below these surfaces.
            m.plate([(xx,y0,z0),(xx,y1,z1),(xx,ytop,z1),(xx,ytop,z0)],.045,mat)
            m.plate([(xx-side*.20,y0,z0),(xx-side*.20,y1,z1),(xx,y1,z1),(xx,y0,z0)],.045,"frame")
        if not m.lod:
            for axle in zaxles:
                arc=[(side*(xouter+.018),cy+rad*sin(pi*k/n),axle+rad*cos(pi*k/n)) for k in range(n+1)]
                m.tube(arc,.034,"rubber")
def axles(m,centers,wheelx,r,w,steer=True):
    for i,z in enumerate(centers):
        m.cyl((-wheelx,r,z),(wheelx,r,z),r*.18,r*.18,"steel")
        for s,label in [(-1,"L"),(1,"R")]:
            m.wheel(("F" if i==0 else "R")+label,(s*wheelx,r,z),r,w,steer and i==0)
            m.tube([(s*.43,r+.30,z-.12),(s*.73,r+.04,z)],r*.08,"steel")
def offroad(lod):
    m=Model("g_klasse","transport",lod);m.anchors((-.44,1.26,-.45),(0,1.69,-.55),(0,.66,2.38))
    m.box((0,.60,0),(1.05,.29,4.35),"frame",bevel=.08)
    for x in (-.41,.41):m.box((x,.45,0),(.14,.16,4.45),"steel")
    axles(m,[-1.42,1.42],.99,.43,.28)
    car_fenders(m,.91,1.12,-2.14,2.15,[-1.42,1.42],.56,.43,"sage")
    m.box((0,.97,-1.47),(1.75,.30,1.30),"sage",bevel=.065)
    m.box((0,.92,1.77),(1.68,.32,.72),"sage")
    m.cabin(.87,-.91,2.03,1.12,1.99,"sage",[(-.44,1.26,-.45),(.44,1.26,-.45)],.13)
    # pelvis anchors match seat cushion plane by intentional seat height offset
    for side in (-1,1):
        for z in (-.68,.64):
            m.box((side*.936,1.06,z),(.045,.065,.34),"frame")
        m.box((side*.94,.73,.01),(.12,.10,1.39),"steel")
        m.box((side*1.01,1.58,-.8),(.20,.15,.25),"frame")
        m.tube([(side*.8,1.45,-.78),(side*1.01,1.55,-.8)],.04,"steel")
        m.box((side*.61,1.02,-2.16),(.38,.28,.09),"frame")
        m.box((side*.61,1.02,-2.215),(.26,.17,.036),"warm")
        m.box((side*.72,1.03,2.17),(.17,.22,.07),"red")
    m.box((0,.96,-2.18),(.77,.37,.11),"frame")
    for x in (-.28,-.14,0,.14,.28):m.box((x,.96,-2.25),(.045,.27,.04),"steel")
    for z in (-2.28,2.29):
        m.box((0,.55,z),(1.92,.22,.27),"frame",bevel=.075)
        for x in (-.55,.55):m.box((x,.5,z*.96),(.15,.16,.38),"steel")
    m.box((0,2.09,.45),(1.58,.075,1.65),"frame")
    if not lod:
        for x in (-.7,.7):m.tube([(x,2.09,-.25),(x,2.16,-.25),(x,2.16,1.45),(x,2.09,1.45)],.026,"steel")
        for y in (.70,.95,1.12):
            m.box((.92,y,.31),(.037,.045,.58),"olive")
    return m
def wing(m,x0,x1,y,z,chord,thick,mat,tip=False):
    # Airfoil sections share a continuous shell; the wingtip is a material seam, not an overlapping second wing.
    profile=[(0,0),(.15,.70),(.36,1),(.72,.60),(1,0),(.72,-.09),(.30,-.29),(.08,-.13)]
    steps=[0,.89,1] if tip else [0,1]
    sections=[(x0+(x1-x0)*t,y+.12*t,z+.14*t,1-.30*t) for t in steps]
    rings=[[(x,yy+h*thick*s,zz+q*chord*s) for q,h in profile] for x,yy,zz,s in sections]
    if x1<x0:rings=rings[::-1]
    m.shells(rings,mat,patch=(lambda k,i: "red" if k==(0 if x1<x0 else 1) else mat) if tip else None,caps=False)
    m.face(rings[0] if x1<x0 else rings[-1],"red" if tip else mat,reverse=x1<x0)
def airplane(lod):
    m=Model("cessna","transport",lod);m.anchors((-.30,1.55,-.65),(0,2.02,-.75),(0,1.14,2.2))
    n=12 if lod else 24
    sections=[(-3.23,0,1.25,.31,.33),(-2.87,0,1.33,.52,.45),(-1.72,0,1.45,.59,.56),(-1.26,0,1.57,.60,.69),
              (.65,0,1.57,.61,.69),(1.15,0,1.44,.50,.53),(3.1,0,1.43,.30,.31),(4.8,0,1.57,.15,.18)]
    def pane(k,i):
        # Actual shell sectors in the cabin become transparent glazing, not overlays.
        a=(i+.5)*2*pi/n
        if k in (2,3) and .23<sin(a)<.89: return "glass"
        return "ivory" if k not in (0,1) else "red"
    m.loft(sections,"ivory",n=n,patch=pane,square=.72)
    m.box((0,1.12,-.25),(1.0,.13,2.35),"panel")
    for x in (-.30,.30):m.seat((x,1.55,-.65),.42,.42)
    m.box((0,1.42,-1.28),(.97,.21,.23),"panel")
    for x in (-.31,-.13,.09):m.cyl((x,1.53,-1.20),(x,1.53,-1.18),.055,.055,"steel",steps=12)
    for x in (-.30,.30):m.tube([(x,1.52,-1.1),(x,1.58,-.92)],.045,"frame")
    # Metallic frames at front/rear window ring; plate posts on both sides.
    for z in (-1.72,-1.26,.65):
        for side in (-1,1):
            m.tube([(side*.58,1.55,z),(side*.46,2.04,z),(side*.2,2.21,z)],.027,"frame")
    for side in (-1,1):
        wing(m,0.0,side*5.45,2.28,-1.24,2.00,.24,"ivory",tip=True)
        # Lift strut mounts within lower ribs and wing spar.
        b=(side*.57,1.03,-.35);e=(side*3.1,2.22,-.57)
        m.tube([b,e],.067,"steel")
        m.box((side*.58,1.10,-.34),(.13,.21,.39),"steel")
        m.box((side*3.1,2.23,-.57),(.36,.10,.27),"steel")
        wheelpos=(side*1.22,.26,.23)
        m.tube([(side*.47,.99,.1),(side*.92,.29,.18),wheelpos],.07,"steel")
        m.wheel(("ML" if side<0 else "MR"),wheelpos,.26,.18)
        wing(m,side*.12,side*1.73,1.65,3.98,.93,.12,"ivory")
    m.tube([(0,.96,-2.34),(0,.48,-2.44),(0,.23,-2.44)],.059,"steel")
    m.wheel("N",(0,.23,-2.44),.23,.15,True)
    # Vertical tail fin, extruded across span with proper airfoil-shaped plate.
    tail=[(-.058,1.65,3.72),(-.058,2.95,4.21),(-.058,2.93,4.64),(-.058,1.68,4.93)]
    m.plate(tail,.12,"red")
    m.box((0,1.66,4.35),(.20,.14,.76),"steel")
    prop=m.node("Joint_Propeller",(0,1.25,-3.30))
    m.cyl((0,0,.11),(0,0,-.17),.25,.145,"aluminium",prop)
    m.cyl((0,0,-.17),(0,0,-.34),.145,.025,"aluminium",prop)
    for s in (-1,1):
        pts=[(s*.11,-.075,-.12),(s*.27,-.125,-.15),(s*.88,-.055,-.20),(s*.97,.035,-.19),(s*.67,.12,-.15),(s*.17,.08,-.10)]
        if s<0:pts=pts[::-1]
        m.plate(pts,.046,"frame",prop)
        m.plate([(s*.84,-.04,-.225),(s*.96,.035,-.225),(s*.84,.09,-.225),(s*.77,.09,-.225)],.012,"warm",prop)
    return m
def workbeam(m,base,front,y,n=9,retractable=False):
    # Visible rail anchored to the fixed chassis mount; sliding segments are visual only.
    m.box((0,y+.045,front+.18),(2.0 if retractable else base*.72,.30,.42),"frame")
    for sign,label in [(-1,"L"),(1,"R")]:
        j=m.node("Joint_Beam_"+label,(0,y,front))
        m.box((sign*base/4,0,0),(base/2,.22,.25),"steel",j)
        m.box((sign*base/4,.14,-.045),(base/2,.102,.12),"aluminium",j)
        if not m.lod:m.box((sign*base/4,.21,-.045),(base/2,.045,.065),"frame",j)
    for i in range(n):
        xx=((i+.5)/n-.5)*base
        j=m.node("Joint_Nozzle_"+str(i),(xx,y-.22,front))
        m.box((0,.14,0),(.25,.23,.25),"frame",j)
        m.cyl((0,.05,0),(0,-.20,0),.105,.075,"aluminium",j)
        m.cyl((0,-.20,0),(0,-.245,0),.075,.075,"black",j)
def implement_truck(lod):
    m=Model("unimog","work",lod);m.anchors((-.52,1.85,-1.50),(0,2.53,-1.8),(0,.3,-3.4))
    m.box((0,1.00,0),(1.28,.31,5.75),"frame",bevel=.08)
    for x in (-.48,.48):m.box((x,.74,0),(.19,.25,5.65),"steel")
    axles(m,[-1.55,1.55],1.29,.62,.40)
    car_fenders(m,1.17,1.48,-2.55,2.65,[-1.55,1.55],.76,.62,"ochre")
    m.box((0,1.42,-1.59),(2.26,.38,2.14),"orange")
    m.cabin(1.05,-2.43,-.53,1.63,2.86,"orange",[(-.52,1.85,-1.50),(.52,1.85,-1.50)],.23)
    m.box((0,1.39,1.18),(2.27,.20,3.32),"steel")
    # Rounded cargo/energy canister support saddles; distinct straps.
    m.loft([(-.35,0,1.90,.69,.66),(-.15,0,1.90,.9,.7),(2.15,0,1.90,.9,.7),(2.48,0,1.90,.50,.48)],"ochre",n=20 if not lod else 10)
    for z in (.15,1.87):
        m.loft([(z-.04,0,1.90,.916,.716),(z+.04,0,1.90,.916,.716)],"frame",n=20 if not lod else 10,caps=False)
        for s in (-1,1):m.tube([(s*.7,1.47,z),(s*.81,1.59,z),(s*.88,1.87,z)],.065,"steel")
    m.box((0,1.41,-2.56),(1.30,.30,.10),"frame")
    for s in (-1,1):
        m.box((s*.78,1.45,-2.63),(.36,.18,.08),"warm")
        m.box((s*1.18,1.28,-1.3),(.22,.13,.64),"steel")
        m.box((s*1.18,1.00,-1.3),(.26,.12,.43),"steel")
        m.tube([(s*.57,1.0,-2.66),(s*.57,.76,-3.38)],.12,"steel")
        m.tube([(s*.85,1.37,-2.50),(s*.57,.76,-3.38)],.085,"frame")
        m.tube([(s*.66,1.48,-2.40),(s*.65,1.10,-2.75),(s*.57,.95,-3.38)],.045,"black")
    m.box((0,.94,-2.67),(2.34,.26,.27),"frame",bevel=.09)
    workbeam(m,5.0,-3.4,.68)
    return m
def hull_perim(w,l,n=28):
    # Rounded rect with continuous chamfered corners, no loose corner caps.
    arr=[]
    for i in range(n):
        a=2*pi*i/n;c=cos(a);s=sin(a)
        arr.append((w*(1 if c>=0 else -1)*abs(c)**.63,l*(1 if s>=0 else -1)*abs(s)**.63))
    return arr
def hovercraft(lod):
    m=Model("hovercraft","work",lod);m.anchors((-.60,1.35,-1.80),(0,2.0,-1.95),(0,-.38,-5.0))
    n=24 if lod else 44; per=hull_perim(2.63,3.93,n)
    # Two connected shell levels (bottom relative to hover height -0.5 m).
    rings=[[(x*s,y,z*s) for x,z in per] for y,s in [(-.39,.90),(-.12,1.00),(.39,1.0),(.61,.96),(.83,.82)]]
    # Perim winding in XZ is clockwise viewed from +Y, reverse to preserve outward normals.
    m.shells([r[::-1] for r in rings],"navy",patch=lambda k,i:"rubber" if k<2 else "blue")
    for i in range(n):
        x0,z0=per[i];x1,z1=per[(i+1)%n];x=(x0+x1)/2;z=(z0+z1)/2
        # individual skirt sections follow the continuous belt; seams follow local normals
        a=(x0*.94,-.35,z0*.94);b=(x1*.94,-.35,z1*.94);c=(x*1.012,.23,z*1.012)
        m.plate([a,b,c],.04,"tread")
        if not lod:
            m.tube([(x*1.003,-.06,z*1.003),(x*.95,-.35,z*.95)],.02,"frame")
            m.cyl((x,.42,z),(x*.98,.47,z*.98),.04,.04,"steel",steps=8)
    m.box((0,.90,-1.8),(2.65,.24,2.58),"navy",bevel=.13)
    # Open cockpit with low side rail, dashboard and angled windscreen.
    for x in (-.60,.60):m.seat((x,1.35,-1.8),.54,.48)
    m.box((0,1.18,-2.65),(2.1,.33,.52),"blue",bevel=.17)
    m.pane([(-1.12,1.34,-2.9),(1.12,1.34,-2.9),(.94,2.04,-2.36),(-.94,2.04,-2.36)],.055)
    for s in (-1,1):
        m.tube([(s*1.06,1.34,-2.89),(s*1.19,1.35,-1.18),(s*.8,1.82,-.63)],.067,"aluminium")
        m.box((s*1.42,1.03,1.04),(.78,.28,2.19),"steel")
        m.loft([(-.05,s*1.42,1.4,.3,.32),(.11,s*1.42,1.4,.43,.42),(2.02,s*1.42,1.4,.43,.42),(2.2,s*1.42,1.4,.3,.32)],"navy",n=12 if lod else 20)
        m.tube([(s*1.45,.72,-3.5),(s*1.05,.25,-5.0)],.15,"steel")
        m.tube([(s*1.45,.78,-3.35),(s*1.05,.42,-5.0)],.052,"frame")
    # Rear fan in a rigid safety ring fixed via four bedding braces.
    hub=(0,2.12,3.24);m.torus(hub,1.41,.11,"aluminium",n=28 if lod else 44)
    for s in (-1,1):
        m.tube([(s*.78,.68,2.50),(s*1.12,1.24,3.24)],.105,"steel")
        m.tube([(s*1.23,2.12,3.24),(s*.9,2.64,3.12)],.055,"frame")
    m.cyl((0,2.12,2.82),(0,2.12,3.48),.29,.29,"navy")
    prop=m.node("Joint_Propeller",hub)
    for i in range(5):
        a=2*pi*i/5
        pts=[]
        for rad,offset in [(.2,-.18),(.62,-.13),(1.25,-.055),(1.25,.11),(.65,.39),(.25,.28)]:
            pts.append((rad*cos(a+offset),rad*sin(a+offset),0.0))
        m.plate(pts,.061,"steel",prop)
    # Cage braces in plane behind rotating blades, no blade contact.
    if not lod:
        for i in range(8):
            a=2*pi*i/8
            m.tube([(0,2.12,3.62),(1.39*cos(a),2.12+1.39*sin(a),3.58),(1.41*cos(a),2.12+1.41*sin(a),3.24)],.025,"frame")
    workbeam(m,10.0,-5.0,.28)
    return m
def spaceship(lod):
    m=Model("raumschiff","work",lod);m.anchors((-.65,2.25,-5.20),(0,3.18,-5.85),(0,-.6,0))
    n=12 if lod else 20
    # Continuous faceted lifting body. Separate forward canopy replaces shell faces.
    sect=[(-9.0,0,1.25,1.3,.52),(-7.3,0,1.62,2.95,1.36),(-5.4,0,1.88,3.75,1.58),
          (-3.65,0,1.9,4.35,1.54),(2.4,0,1.75,5.0,1.42),(7.7,0,1.52,4.8,1.25),(9.05,0,1.27,3.8,.85)]
    def surface(k,i):
        a=(i+.5)*2*pi/n
        if k in (1,2) and sin(a)>.58:return "glass"
        return "ship" if sin(a)>-.05 else "shipdark"
    m.loft(sect,"ship",n=n,patch=surface,square=.58)
    m.box((0,1.70,-5.2),(3.5,.20,2.8),"panel",bevel=.12)
    for x in (-.65,.65):m.seat((x,2.25,-5.2),.62,.61)
    m.box((0,2.05,-6.2),(2.9,.26,.44),"panel",bevel=.10)
    for x in (-.85,0,.85):m.box((x,2.24,-6.20),(.49,.04,.25),"teal")
    for z,width in [(-7.3,2.95),(-5.4,3.75),(-3.65,4.35)]:
        m.tube([(-width*.73,2.58,z),(-width*.35,3.10,z),(0,3.18,z),(width*.35,3.10,z),(width*.73,2.58,z)],.055,"frame")
    # Load-bearing wing roots and pods intersect the continuous body at the shoulders.
    for side in (-1,1):
        points=[(side*4.0,1.25,-4.5),(side*7.7,1.25,-1.2),(side*9.0,1.25,6.8),(side*5.5,1.25,8.0),(side*4.0,1.25,2.0)]
        m.plate(points,.83,"ship")
        m.tube([(side*4.2,1.9,-4),(side*7.4,1.9,-1.2),(side*8.6,1.9,6.2)],.15,"shipdark")
        m.box((side*5.8,2.0,2.4),(1.18,.27,5.3),"frame",bevel=.11)
        m.box((side*5.8,2.17,2.4),(.85,.055,4.9),"teal")
        for z in (-1.1,6.0):
            x=side*(8.85 if z<0 else 9.95)
            # Forked cradle on a shoulder bracket, with pod swept volume entirely outboard
            # of the wing. A raised U-shaped frame supports the outer trunnion block.
            attach=side*(7.45 if z<0 else 8.6)
            m.box(((attach+x-side*.70)*.5,1.38,z),(abs(attach-x+side*.70)+.25,.39,.85),"shipdark")
            m.box((x,2.52,z),(1.72,.22,.62),"steel")
            for s in (-1,1):
                m.box((x+s*.76,1.91,z),(.19,1.25,.54),"frame")
                m.box((x+s*.76,1.37,z),(.25,.68,.90),"frame")
                m.cyl((x+s*.57,1.38,z),(x+s*.87,1.38,z),.30,.30,"aluminium")
            j=m.node("Joint_Engine_"+("L" if side<0 else "R")+("_F" if z<0 else "_R"),(x,1.38,z))
            m.cyl((0,.48,0),(0,-.74,0),.55,.60,"shipdark",j)
            m.cyl((0,-.74,0),(0,-.86,0),.60,.50,"steel",j)
            m.cyl((0,-.86,0),(0,-.9,0),.45,.45,"teal",j)
    m.box((0,2.88,4.25),(5.0,.43,4.55),"shipdark",bevel=.25)
    for x in (-1.3,0,1.3):m.box((x,3.11,4.25),(1.05,.11,3.75),"aluminium",bevel=.09)
    # Belly recessed implement rail; extends only as visual thaw span.
    m.box((0,.13,0),(4.6,.33,1.18),"frame",bevel=.12)
    for x in (-2.0,2.0):m.box((x,.11,0),(.34,.58,1.12),"steel")
    workbeam(m,20.0,0,-.17,11,retractable=True)
    return m

# Preview the same triangles that are serialized, with real node offsets and optionally low LOD.
def rotate(p,axis,angle):
    if not angle:return p
    x,y,z=p;c=cos(angle);s=sin(angle)
    return (x,c*y-s*z,s*y+c*z) if axis=="x" else ((c*x+s*z,y,-s*x+c*z) if axis=="y" else (c*x-s*y,s*x+c*y,z))
def triangles(m,pose=None):
    pose=pose or {};parents={}
    for i,node in enumerate(m.nodes):
        for j in node["children"]:parents[j]=i
    def transform(p,i):
        node=m.nodes[i];name=node["name"];t=list(node["translation"])
        base={"unimog":5.0,"hovercraft":10.0,"raumschiff":20.0}.get(m.key,1)
        width=pose.get("width",base);stow=pose.get("stow",0)
        span=width*(1-stow)+3.3*stow if m.key=="raumschiff" else width
        if name.startswith("Joint_Beam_"):
            if m.key=="raumschiff":p=(p[0]*span/base,p[1],p[2])
            else:t[0]+=(1 if name.endswith("_R") else -1)*(span-base)*.5
        elif name.startswith("Joint_Nozzle_"):
            k=int(name.split("_")[-1]);count=11 if m.key=="raumschiff" else 9
            t[0]=((k+.5)/count-.5)*span
            p=rotate(p,"x",stow*pi/2)
        elif name.startswith("Joint_Steer_"):p=rotate(p,"y",pose.get("steer",0))
        elif name.startswith("Joint_Wheel_"):p=rotate(p,"x",pose.get("roll",0))
        elif name=="Joint_Propeller":p=rotate(p,"z",pose.get("spin",0))
        elif name.startswith("Joint_Engine_"):p=rotate(p,"x",-stow*pi/2)
        p=add(p,t)
        return transform(p,parents[i]) if i in parents else p
    for (nid,mat),tris in m.groups.items():
        for a,b,c,n in tris:
            a,b,c=(transform(p,nid) for p in (a,b,c)); n=norm(cross(sub(b,a),sub(c,a)))
            yield (a,b,c,n,mat)
def srgb(c):return int(255*(max(0,min(c,1))**(1/2.2)))
def preview(m,eye,width=400,height=280,pose=None):
    tris=list(triangles(m,pose));fwd=norm(eye);right=norm(cross((0,1,0),fwd));up=cross(fwd,right)
    def cam(p):return (dot(p,right),dot(p,up),dot(p,fwd))
    transformed=[(cam(a),cam(b),cam(c),n,mat) for a,b,c,n,mat in tris]
    xs=[p[0] for t in transformed for p in t[:3]];ys=[p[1] for t in transformed for p in t[:3]]
    scale=min((width-28)/(max(xs)-min(xs)),(height-26)/(max(ys)-min(ys)))
    cx=(max(xs)+min(xs))*.5;cy=(max(ys)+min(ys))*.5
    pixels=bytearray([0]*(width*height*3));zbuf=[-1e30]*(width*height)
    for y in range(height):
        k=15+int(15*y/height)
        for x in range(width):i=(y*width+x)*3;pixels[i:i+3]=bytes((k,k+6,k+12))
    light=norm((-0.4,.8,-.5))
    def raster(t,alpha):
        a,b,c,n,mat=t
        a,b,c=[((p[0]-cx)*scale+width/2,height/2-(p[1]-cy)*scale,p[2]) for p in (a,b,c)]
        x0=max(0,int(min(a[0],b[0],c[0])));x1=min(width-1,int(max(a[0],b[0],c[0]))+1)
        y0=max(0,int(min(a[1],b[1],c[1])));y1=min(height-1,int(max(a[1],b[1],c[1]))+1)
        den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(den)<1e-9:return
        rgb,metal,rough,_=MAT[mat]
        diff=.33+.67*abs(dot(n,light))
        reflected=max(0,dot(n,norm(add(light,fwd))))**max(3,12*(1-rough))
        col=[srgb(v*diff+(.12 if metal>.3 else .018)*reflected) for v in rgb]
        for y in range(y0,y1+1):
            for x in range(x0,x1+1):
                px=x+.5;py=y+.5
                u=((b[1]-c[1])*(px-c[0])+(c[0]-b[0])*(py-c[1]))/den
                v=((c[1]-a[1])*(px-c[0])+(a[0]-c[0])*(py-c[1]))/den
                w=1-u-v
                if min(u,v,w)<-1e-5:continue
                z=u*a[2]+v*b[2]+w*c[2];i=y*width+x
                if z<=zbuf[i]:continue
                j=i*3
                if alpha==1:
                    zbuf[i]=z;pixels[j:j+3]=bytes(col)
                else:pixels[j:j+3]=bytes(round(pixels[j+k]*(1-alpha)+col[k]*alpha) for k in range(3))
    opaque=[t for t in transformed if MAT[t[-1]][3]==1];transparent=[t for t in transformed if MAT[t[-1]][3]<1]
    for t in opaque:raster(t,1)
    for t in sorted(transparent,key=lambda t:sum(p[2] for p in t[:3])):raster(t,MAT[t[-1]][3])
    return pixels
def png(path,w,h,pixels):
    def chunk(t,data):return struct.pack(">I",len(data))+t+data+struct.pack(">I",zlib.crc32(t+data)&0xffffffff)
    rows=b"".join(b"\0"+bytes(pixels[i*w*3:(i+1)*w*3]) for i in range(h))
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(rows,9))+chunk(b"IEND",b""))
def build(only=None):
    funcs=[offroad,airplane,implement_truck,hovercraft,spaceship]
    contact=MODEL/"vehicle_previews";contact.mkdir(parents=True,exist_ok=True)
    for fn in funcs:
        if only and fn.__name__ != only: continue
        high=fn(False);low=fn(True)
        for m,suffix in [(high,""),(low,"_lod")]:
            path=MODEL/m.family/(m.key+suffix+".glb")
            metrics=m.export(path);print(m.key+suffix,metrics,path.stat().st_size)
        w,h=420,280;sheet=bytearray(w*h*3*4)
        for i,(m,eye) in enumerate([(high,(5,3,-7)),(high,(-6,2,5)),(high,(3,-3,-5)),(low,(5,3,-7))]):
            pix=preview(m,eye,w,h)
            for row in range(h):
                a=(i//2*h+row)*w*2*3+(i%2*w)*3
                sheet[a:a+w*3]=pix[row*w*3:(row+1)*w*3]
        png(contact/(high.key+".png"),w*2,h*2,sheet)
        # Motion sheet: two rows front/underside; each column one actual stage.
        stages={
            "g_klasse":[{"steer":-.42,"roll":0},{"steer":0,"roll":1.1},{"steer":.42,"roll":2.2}],
            "cessna":[{"spin":0,"steer":.42},{"spin":pi/2,"steer":0},{"spin":pi,"steer":-.42}],
            "unimog":[{"width":v,"steer":.42,"roll":1.0} for v in [5,6,7,8]],
            "hovercraft":[{"width":v,"spin":i*pi/3} for i,v in enumerate([10,12,14,16])],
            "raumschiff":[{"width":v} for v in [20,30,40,50]]+[{"width":50,"stow":.5},{"width":50,"stow":1}],
        }[high.key]
        w,h=330,230;cols=len(stages);sheet=bytearray(w*h*3*cols*2)
        for i,pose in enumerate(stages):
            for row,eye in enumerate([(2.5,1.4,-7),(3,-4,-7)]):
                pix=preview(high,eye,w,h,pose)
                for yy in range(h):
                    a=((row*h+yy)*(w*cols)+i*w)*3
                    sheet[a:a+w*3]=pix[yy*w*3:(yy+1)*w*3]
        png(contact/(high.key+"_motion.png"),w*cols,h*2,sheet)
if __name__=="__main__":
    parser=argparse.ArgumentParser();parser.add_argument("--model");args=parser.parse_args();build(args.model)
