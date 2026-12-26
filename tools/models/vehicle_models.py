"""Original Eisplanet vehicle models; offline stdlib GLB writer and orthographic previews.
No imported meshes, images or fonts. Y up, X right, -Z forward, metres.
"""
from pathlib import Path
from math import sin, cos, pi, sqrt
from collections import defaultdict
from vehicle_trim import TRIM, PAINT, trim_spec, local_chart, strip_chart, tangent, material_texture
from vehicle_weather import FrostCoat, frost_coat, frost_material, FROST_SUFFIX
import json, struct, zlib, argparse

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "assets" / "models"
# E69 palette: construction/insulation/gloves/indicators in linear glTF factors.
def lin(hexcode):
    def channel(x):
        x=x/255
        return x/12.92 if x<=.04045 else ((x+.055)/1.055)**2.4
    return tuple(channel(int(hexcode[i:i+2],16)) for i in (0,2,4))
def mat(rgb,metal,rough,alpha=1):return (lin(rgb),metal,rough,alpha)
MAT = {
 "sage":mat("697E7C",.28,.47),"olive":mat("405957",.2,.56),
 "orange":mat("D38C4A",.26,.42),"ochre":mat("866744",.28,.55),
 "blue":mat("567B8D",.25,.44),"navy":mat("253745",.32,.52),
 "ivory":mat("C2CDD1",.16,.47),"red":mat("A54C41",.25,.38),
 "rubber":mat("232C33",.02,.92),"tread":mat("35434A",.01,.92),
 "steel":mat("647A86",.64,.42),"aluminium":mat("BCC7CB",.65,.37),
 "frame":mat("253745",.35,.49),"black":mat("141D23",.1,.60),
 "glass":mat("8EBDC9",.08,.16,.12),"warm":mat("FFC281",.03,.29),
 "teal":mat("5FE3C8",.27,.35),"violet":mat("A282DC",.45,.38),
 "ship":mat("8397A3",.49,.44),"shipdark":mat("344552",.48,.5),
 "seat":mat("35434B",.02,.8),"panel":mat("232C33",.25,.52),
 "seal":mat("152129",.02,.81),"trim":mat("C2CDD1",.23,.53),
 "amber":mat("FFAF39",.04,.42),"screen":mat("172D38",.05,.44),
 # Local instrument backlight and physical interior insulation. No light
 # emitters/camera lamps: only the dial artwork itself remains visible in shade.
 "dial_face":mat("29424C",.04,.58),"dial_tick":mat("BED8D5",.03,.55),
 "dial_label":mat("A7CBCB",.03,.58),"dial_warn":mat("FFC281",.03,.52),
 "liner":mat("657985",.06,.72),"liner_floor":mat("435660",.06,.82),
}
# Explicit finish IDs separate configurable paint, exterior weathering and cabin.
for base, key in PAINT.items():
    MAT[key]=MAT[base]
    # The roof-only weather semantic inherits exactly the authored paint
    # factors and still participates in the common exterior paint selection.
    MAT[frost_material(key)]=MAT[base]
for key,(row,sample,_) in TRIM.items():
    MAT[key]=mat(sample,0.2,0.58)
EMIT={"warm":.32,"teal":.32,"amber":.32,
      "dial_face":.30,"dial_tick":.46,"dial_label":.43,"dial_warn":.48}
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
        self.groups=defaultdict(list);self.charts=defaultdict(list);self.current=0;self.trim_box_bounds=None
        self.cockpit_audit=[]
        self.steps=12 if lod else 24
    def node(self,name,at=(0,0,0),parent=None):
        if parent is None:parent=self.current
        idx=len(self.nodes); self.nodes.append({"name":name,"translation":list(at),"children":[]})
        self.nodes[parent]["children"].append(idx); return idx
    def anchor(self,name,at,parent=None): return self.node(name,at,parent)
    def face(self,points,material,node=None,reverse=False,chart=None):
        if reverse: points=points[::-1];chart=chart[::-1] if chart is not None else None
        node=self.current if node is None else node
        if isinstance(material,FrostCoat):
            # Opt-in only at physically outside construction calls. Keep the
            # old actual triangle order, positions and normals unchanged;
            # only choose the static material semantic per outward face.
            for i in range(1,len(points)-1):
                a,b,c=points[0],points[i],points[i+1];n=norm(cross(sub(b,a),sub(c,a)))
                if dot(n,n)>.9:self.groups[(node,material.resolve(n))].append((a,b,c,n))
            return
        # Coating specification is evaluated on actual broad faces, not small curved
        # return bevels. A signed axis picks the physically visible face.
        if isinstance(material,tuple):
            fallback,paint,axes=material
            normal=norm(cross(sub(points[1],points[0]),sub(points[2],points[0])))
            material=paint if any(normal[a]*sgn>.995 for a,sgn in axes) else fallback
        if material in TRIM and chart is None:
            chart=local_chart(points,TRIM[material][0],self.trim_box_bounds)
        for i in range(1,len(points)-1):
            a,b,c=points[0],points[i],points[i+1]; n=norm(cross(sub(b,a),sub(c,a)))
            if dot(n,n)>.9:
                self.groups[(node,material)].append((a,b,c,n))
                if material in TRIM:
                    uv=(chart[0],chart[i],chart[i+1])
                    self.charts[(node,material)].append((uv,tangent((a,b,c),uv,n)))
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
        # Stable broad-face reference dimensions independent of bevel tessellation/LOD.
        self.trim_box_bounds=(c,size)
        self.shells([ring(-d,w-b,h-b,b*.55),ring(-d+b,w,h,b),ring(d-b,w,h,b),ring(d,w-b,h-b,b*.55)],mat,node)
        self.trim_box_bounds=None
    def poly_z(self, xy, low, high, mat,node=None):
        self.shells([[(x,y,low) for x,y in xy],[(x,y,high) for x,y in xy]],mat,node)
    def plate(self, points, thickness, mat,node=None,trim=None,chart=None):
        n=norm(cross(sub(points[1],points[0]),sub(points[2],points[0])))
        a=[sub(p,mul(n,thickness*.5)) for p in points];b=[add(p,mul(n,thickness*.5)) for p in points]
        if trim:
            self.shells([a,b],mat,node,caps=False)
            self.face(a,trim,node,reverse=True,chart=chart)
            self.face(b,trim,node,chart=chart)
        else:self.shells([a,b],mat,node)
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
    def cockpit_shell(self,sections,patch,n,square,wall):
        """Finite-thickness insulated loft with recessed, single-surface glazing.
        Exterior and interior share section edges; opaque patches have a real
        inward-facing lining. Glazing is inset into the reveal, not a second
        coincident face or a double-sided opaque hull cheat.
        """
        def pot(t):
            return (1 if t>=0 else -1)*abs(t)**square
        def rings(inset):
            out=[]
            for z,cx,cy,sx,sy in sections:
                d=min(inset,sx*.30,sy*.30)
                out.append([(cx+(sx-d)*pot(cos(i*2*pi/n)),cy+(sy-d)*pot(sin(i*2*pi/n)),z) for i in range(n)])
            return out
        outer=rings(0.0); glass=rings(wall*.40); inner=rings(wall)
        count=len(sections)-1
        modes=[[patch(k,i) for i in range(n)] for k in range(count)]
        def material(k,i):return modes[k][i%n] if 0<=k<count else None
        lined=windows=reveals=0
        for k in range(count):
            for i in range(n):
                j=(i+1)%n
                corners=[(k,i),(k,j),(k+1,j),(k+1,i)]
                def face(grid):return [grid[a][b] for a,b in corners]
                kind=material(k,i)
                if kind=="glass":
                    self.face(face(glass),"glass");windows+=1
                    # At the boundary, a machined reveal connects exterior
                    # shell -> glazing -> insulation. At internal glass seams
                    # both panels share their exact same inset edge.
                    neighbors=[(k-1,i),(k,j),(k+1,i),(k,i-1)]
                    for edge,(nk,ni) in enumerate(neighbors):
                        if material(nk,ni)=="glass":continue
                        a,b=corners[edge],corners[(edge+1)%4]
                        def at(grid,p):return grid[p[0]][p[1]]
                        rim=[at(outer,a),at(outer,b),at(glass,b),at(glass,a)]
                        seal=[at(glass,a),at(glass,b),at(inner,b),at(inner,a)]
                        self.face(rim,"Vehicle Exterior Trim Hem",chart=strip_chart(rim,3))
                        self.face(seal,"Vehicle Cabin Trim Seal",chart=strip_chart(seal,0))
                        reveals+=1
                elif kind:
                    self.face(face(outer),frost_coat(kind))
                    # Inward-facing solid skin makes nose/deck/side walls
                    # visible from the actual driver eye. Liner and outer
                    # panel have a physical nonzero separation.
                    self.face(face(inner),"liner" if sin((i+.5)*2*pi/n)>.02 else "liner_floor",reverse=True)
                    lined+=1
        self.face(outer[0],patch(0,0),reverse=True)
        self.face(outer[-1],patch(count-1,0))
        cap_front=[(x,y,z+wall*.65) for x,y,z in inner[0]]
        cap_back=[(x,y,z-wall*.65) for x,y,z in inner[-1]]
        self.face(cap_front,"liner_floor"); self.face(cap_back,"liner",reverse=True)
        self.cockpit_audit.append((lined,windows,reveals,wall))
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
        # A continuous weatherseal and a recessed single optical surface.
        # The outline is a closed extruded ring; no extra transparent overlapping plates.
        c=center(points);normal=norm(cross(sub(points[1],points[0]),sub(points[2],points[0])))
        def ring(expand,depth):
            return [add(add(p,mul(norm(sub(p,c)),expand)),mul(normal,depth)) for p in points]
        outer0=ring(frame,.018);outer1=ring(frame,-.018)
        inner0=ring(-frame*.65,.006);inner1=ring(-frame*.65,-.006)
        for rings,mat in [([outer1,outer0],"Vehicle Exterior Trim Hem"),
                          ([outer0,inner0],"Vehicle Exterior Trim Seal"),
                          ([inner0,inner1],"Vehicle Cabin Trim Seal"),
                          ([inner1,outer1],"Vehicle Cabin Trim Hem")]:
            u=0.
            width=sum(sqrt(dot(sub(a,b),sub(a,b))) for a,b in zip(rings[0],rings[1]))/len(points)
            for i in range(len(points)):
                j=(i+1)%len(points)
                q=[rings[0][i],rings[0][j],rings[1][j],rings[1][i]]
                span=sqrt(dot(sub(points[j],points[i]),sub(points[j],points[i])))
                self.face(q,mat,node,chart=strip_chart(q,TRIM[mat][0],u,u+span,cross_width=width))
                u+=span
        self.face(ring(-frame*.67,0),"glass",node)
    def anchors(self,seat,camera,effect):
        self.anchor("Seat_Driver",seat);self.anchor("Seat_Helper",seat);self.anchor("Camera",camera)
        self.anchor("Nozzle",effect);self.anchor("Effect",effect);self.anchor("NozzlePivot",effect)
    def wheel(self,label,c,r,w,steer=False,parent=0):
        p=self.node("Joint_Steer_"+label,c,parent) if steer else parent
        n=self.node("Joint_Wheel_"+label,(0,0,0) if steer else c,p)
        # free rounded tire shoulder, separate hub and tire, axis X
        for a,b,ra,rb in [(-w/2,-w*.35,r*.90,r),(-w*.35,w*.35,r,r),(w*.35,w/2,r,r*.90)]:
            self.cyl((a,0,0),(b,0,0),ra,rb,"rubber",n,caps=False)
        # Separate annular tire sidewalls; no hidden cylinder or coplanar caps.
        for sign in (-1,1):
            wall=[]
            for rad in (r*.57,r*.90):
                wall.append([(sign*w*.5,rad*cos(2*pi*i/self.steps),rad*sin(2*pi*i/self.steps)) for i in range(self.steps)])
            self.shells(wall if sign<0 else wall[::-1],"rubber",n,caps=False)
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
        # Upright winter suit backpack has a real recess in the backrest.
        # Centre backplate behind backpack, narrow perimeter supports, no solid
        # cushion through the equipment shell.
        self.box((x,y+.18,z+.46),(w*.91,.61,.087),trim_spec("frame","Vehicle Cabin Trim Composite",2),bevel=.035)
        for side in (-1,1):
            self.box((x+side*w*.48,y+.17,z+.33),(w*.14,.55,.18),"seat",bevel=.03)
            self.tube([(x+side*w*.40,y-.26,z+.16),(x+side*w*.40,y+.43,z+.40)],.035,"steel")
        self.box((x,y+.52,z+.44),(w*.55,.18,.12),"seat",bevel=.035)
        self.box((x,y-.29,z),(w*.72,.12,d*.73),trim_spec("frame","Vehicle Cabin Trim Hem",1))
        for a in (-1,1):
            self.box((x+a*w*.43,y-.105,z),(w*.13,.13,d*.92),"seat",bevel=.04)

            self.box((x+a*w*.30,y-.35,z),(w*.15,.12,d*1.14),"steel")
        if not self.lod:
            self.tube([(x-w*.60,y+.27,z+.42),(x-w*.60,y-.15,z+.22)],.018,"seal")
            self.box((x+w*.40,y-.135,z+d*.04),(.042,.065,.060),"amber",bevel=.01)
    def gauge(self,name,c,r,warm=False):
        x,y,z=c
        # instrument faces look toward the driver (+Z); needle is a local joint.
        self.cyl((x,y,z-.025),(x,y,z),r*1.12,r*1.12,"frame",steps=24 if not self.lod else 12)
        self.cyl((x,y,z+.001),(x,y,z+.005),r*.97,r*.97,"dial_face",steps=24 if not self.lod else 12)
        n=9 if not self.lod else 5
        for i in range(n):
            angle=(-.75+i*1.5/(n-1))*pi+pi*.5
            v=(cos(angle),sin(angle))
            a=(x+v[0]*r*.77,y+v[1]*r*.77,z+.008)
            b=(x+v[0]*r*.92,y+v[1]*r*.92,z+.008)
            self.tube([a,b],r*(.035 if i in (0,n-1,n//2) else .027),"dial_tick")
        j=self.node("Joint_Gauge_"+name,(x,y,z+.013))
        self.plate([(-r*.035,0,0),(r*.035,0,0),(0,r*.78,0)],.006,"amber" if warm else "teal",j)
        self.cyl((0,0,0),(0,0,.009),r*.12,r*.12,"steel",j,steps=12)
    def placard(self,text,c,scale=.012,material="dial_label"):
        # Original simple block-stroke lettering; deliberately short instrument markings.
        seg={
            "S":["111","100","111","001","111"],"P":["110","101","110","100","100"],
            "D":["110","101","101","101","110"],"R":["110","101","110","101","101"],
            "M":["101","111","111","101","101"],"K":["101","110","100","110","101"],
            "H":["101","101","111","101","101"],"A":["010","101","111","101","101"],
            "L":["100","100","100","100","111"],"T":["111","010","010","010","010"],
            "E":["111","100","110","100","111"],"N":["101","111","111","111","101"],
            "W":["101","101","111","111","101"],"O":["111","101","101","101","111"],
            "/":["001","001","010","100","100"]," ":["000"]*5}
        x,y,z=c
        offset=-(len(text)*4-1)*scale/2
        for i,char in enumerate(text):
            for row,pattern in enumerate(seg.get(char,seg[" "])):
                for col,on in enumerate(pattern):
                    if on=="1":
                        p=(x+offset+(i*4+col)*scale,y+(2-row)*scale,z)
                        self.box(p,(scale*.96,scale*.96,.002),material,bevel=.0003)
    def controls(self,x,y,z,kind="road",wide=.72):
        # Low instrument binnacle, angled column, driver wheel at the actual turning pivot.
        if kind=="air":
            self.box((x,y,z-.11),(wide,.26,.25),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.035)
        elif kind=="ship":
            self.box((x,y,z-.11),(wide,.28,.25),trim_spec("shipdark","Vehicle Cabin Trim Composite",1,2),bevel=.075)
        elif kind=="hover":
            self.box((x,y,z-.11),(wide,.27,.25),trim_spec("navy","Vehicle Cabin Trim Composite",1,2),bevel=.055)
        else:
            self.box((x,y,z-.11),(wide,.27,.25),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.055)
        # Small mounted label brow above the wheel rim; its physical face
        # houses the luminous lettering rather than floating text.
        if not self.lod:
            self.box((x,y+.143,z-.022),(wide*.86,.062,.10),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.008)
        for name,xx,rad in [("Speed",x-.13,.094),("Load",x+.13,.094)]:
            if kind=="air":name="Height" if name=="Load" else name
            if kind=="hover" or kind=="ship":name="Energy" if name=="Load" else name
            self.gauge(name,(xx,y+.019,z+.024),rad,name=="Load")
            if not self.lod:
                label={"Speed":"KM/H","Load":"RPM","Height":"ALT","Energy":"POWER"}[name]
                self.placard(label,(xx,y+.155,z+.031),.0058)
        if kind in ("hover","ship"):
            self.gauge("Work",(x+wide*.38,y-.075,z+.025),.045,True)
            if not self.lod:self.placard("WORK",(x+wide*.38,y+.028,z+.03),.005,"dial_warn")
        if kind=="road" or kind=="hover":
            self.tube([(x,y-.19,z-.07),(x,y-.015,z+.27)],.036,"steel")
            j=self.node("Joint_Control",(x,y+.025,z+.27))
            self.torus((0,0,0),.165,.025,"rubber",j,n=28 if not self.lod else 16,m=8 if not self.lod else 5)
            self.anchor("ControlGrip_L",(-.165,0,.035),j);self.anchor("ControlGrip_R",(.165,0,.035),j)
            for a in (-1,1):
                self.tube([(0,0,0),(a*.145,.03,0)],.026,"steel",j)
            self.tube([(0,0,0),(0,-.145,0)],.025,"steel",j)
            self.cyl((0,0,-.028),(0,0,.035),.067,.06,"panel",j,steps=14)
        else:
            self.tube([(x,y-.21,z-.06),(x,y-.085,z+.30)],.028,"steel")
            j=self.node("Joint_Control",(x,y-.04,z+.30))
            self.tube([(-.18,.075,0),(-.13,-.055,0),(.13,-.055,0),(.18,.075,0)],.032,"rubber",j)
            self.anchor("ControlGrip_L",(-.175,.04,.035),j);self.anchor("ControlGrip_R",(.175,.04,.035),j)
            self.box((0,-.055,0),(.10,.09,.10),"frame",j)
    def cabin(self,xw,zfront,zback,y_sill,y_roof,mat,seats,frontslant=.12):
        # Raised floor, longitudinal frame, discrete structural pillars, fitted windows
        # and a separate rear cargo panel. All visible body panels have thickness.
        roof_front=zfront+frontslant;roof_back=zback-.07
        self.box((0,y_roof+.06,(roof_front+roof_back)/2),(2*xw+.04,.14,roof_back-roof_front+.14),frost_coat(mat),bevel=.065)
        floor=y_sill-(.40 if y_sill>1.5 else .46)
        self.box((0,floor-.06,(zfront+zback)/2),(2*xw-.11,.12,zback-zfront+.055),"panel",bevel=.035)
        ymid=y_sill+.105;top=y_roof-.055;xb=xw-.055
        front=[(-xb+.065,ymid,zfront+.008),(xb-.065,ymid,zfront+.008),(xb-.105,top-.015,roof_front),( -xb+.105,top-.015,roof_front)]
        self.pane(front,.045)
        back=[(xb-.06,ymid+.09,zback-.005),(-xb+.06,ymid+.09,zback-.005),(-xb+.10,top-.02,roof_back),(xb-.10,top-.02,roof_back)]
        self.pane(back,.047)
        mid=zfront+(zback-zfront)*.43
        for side in (-1,1):
            xx=side*xb
            # A/B/C posts share a frame roof/floor junction; glass inset ~35 mm.
            self.tube([(xx,ymid,zfront),(side*(xb-.04),top,roof_front)],.058,"frame")
            self.tube([(xx,ymid,mid),(side*(xb-.04),top,mid)],.066,"frame")
            self.tube([(xx,ymid,zback),(side*(xb-.04),top,roof_back)],.058,"frame")
            cargo=zback-.52 if y_sill<1.5 else zback-.085
            for z0,z1 in [(zfront+.075,mid-.08),(mid+.08,cargo)]:
                q=[(xx-side*.027,ymid+.025,z0),(xx-side*.027,ymid+.025,z1),(side*(xb-.066),top-.027,z1-.035),(side*(xb-.066),top-.027,z0+.05)]
                self.pane(q,.035)
                # separated pressed door skins and dark seal edge below glass
                self.box((side*(xw-.044),(floor+ymid)*.5,(z0+z1)*.5),(.083,ymid-floor-.035,z1-z0),mat,bevel=.018)
                self.box((side*(xw-.092),ymid-.10,(z0+z1)*.5),(.034,.12,z1-z0-.07),trim_spec("panel","Vehicle Cabin Trim Composite",0),bevel=.012)
                self.box((side*(xw-.09),ymid-.11,z1-.16),(.055,.067,.18),"rubber",bevel=.02)
                self.box((side*(xw+.028),ymid-.145,z1-.17),(.043,.056,.22),"frame",bevel=.015)
                self.tube([(side*(xw+.055),ymid-.145,z1-.24),(side*(xw+.055),ymid-.145,z1-.10)],.020,"steel")
            if y_sill<1.5:
                # Rear pillar and insulated cargo-quarter panel close the upper
                # door end with proper continuous material and real seam.
                self.plate([(xx,ymid+.025,cargo+.012),(xx,ymid+.025,zback-.017),(side*(xb-.04),top,zback-.065),(side*(xb-.04),top,cargo+.012)],.052,mat)
                self.box((side*(xw-.044),(floor+ymid)*.5,(cargo+zback)*.5),(.083,ymid-floor-.035,zback-cargo-.035),mat,bevel=.018)
            self.box((side*(xw-.04),ymid-.035,(zfront+zback)*.5),(.078,.08,zback-zfront),trim_spec("frame","Vehicle Exterior Trim Hem",1),bevel=.014)
        # rear lower bulkhead and front cowl below windscreen
        self.box((0,(floor+ymid)*.5,zback-.055),(2*xb,.9*(ymid-floor),.10),mat,bevel=.035)
        self.box((0,y_sill-.05,zfront+.14),(2*xb,.22,.33),"frame",bevel=.035)
        for seat in seats:self.seat(seat)
        # Driver dashboard directly under the sight line; cabin controls within reach.
        x,yy,zz=seats[0]
        wide=min(.70,xb*1.03)
        dash_low=y_sill+.05;bin_low=yy+.275-.135
        self.box((0,y_sill+.015,zfront+.105),(2*xb-.08,.15,.25),"panel",bevel=.028)
        self.box((x,(dash_low+bin_low)*.5,zfront+.075),(wide*.90,bin_low-dash_low+.035,.24),"panel",bevel=.035)
        self.controls(x,yy+.275,zfront+(.18 if y_sill>1.5 else .10),"road",wide=wide)
        self.box((0,y_sill-.12,(zfront+zz)*.5),(.21,.22,.50),"panel",bevel=.035)
        self.box((0,y_sill+.015,zz-.20),(.115,.05,.16),"screen",bevel=.01)
        self.tube([(0,y_sill-.02,zz+.05),(0,y_sill+.12,zz-.035)],.025,"steel")
        self.box((0,y_sill+.13,zz-.035),(.088,.063,.078),"rubber",bevel=.017)
        for s in (-1,1):
            self.box((x+s*.115,floor+.12,zfront+.20),(.095,.12,.04),"tread",bevel=.012)
    def export(self,path):
        data=bytearray();views=[];access=[]; meshes=[]
        used={mat for _,mat in self.groups}
        # The old palette remains unchanged; do not emit unused FrostTop
        # material handles into each GLB's named-material table.
        material_keys=[key for key in MAT if not key.endswith(FROST_SUFFIX) or key in used]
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
            tex=[];tan=[];mapped=mat in TRIM
            for ti,(a,b,c,n) in enumerate(triangles):
                if mapped: uv,t=self.charts[(nid,mat)][ti]
                for vi,p in enumerate((a,b,c)):
                    key=tuple(round(x,6) for x in (*p,*n,*uv[vi],*t)) if mapped else tuple(round(x,6) for x in (*p,*n))
                    idx=unique.get(key)
                    if idx is None:
                        idx=len(pos)//3;unique[key]=idx;pos.extend(p);normal.extend(n)
                        if mapped:tex.extend(uv[vi]);tan.extend(t)
                    indices.append(idx)
            mn=[min(pos[i::3]) for i in range(3)];mx=[max(pos[i::3]) for i in range(3)]
            pa=pack(pos,"f","VEC3",len(pos)//3,mn,mx);na=pack(normal,"f","VEC3",len(normal)//3)
            ia=pack(indices,"I","SCALAR",len(indices),target=34963)
            attrs={"POSITION":pa,"NORMAL":na}
            if mapped:
                attrs["TEXCOORD_0"]=pack(tex,"f","VEC2",len(tex)//2)
                attrs["TANGENT"]=pack(tan,"f","VEC4",len(tan)//4)
            bynode[nid].append({"attributes":attrs,"indices":ia,"material":material_keys.index(mat)})
        for nid,prims in bynode.items():
            self.nodes[nid]["mesh"]=len(meshes);meshes.append({"name":self.nodes[nid]["name"],"primitives":prims})
        materials=[]
        for key in material_keys:
            rgb,metal,rough,alpha=MAT[key]
            m={"name":key,"pbrMetallicRoughness":{"baseColorFactor":[*rgb,alpha],"metallicFactor":metal,"roughnessFactor":rough}}
            if alpha<1:m.update(alphaMode="BLEND",doubleSided=True)
            if key in EMIT:m["emissiveFactor"]=[x*EMIT[key] for x in rgb]
            if key in TRIM: material_texture(m,key)
            materials.append(m)
        nodes=[{k:v for k,v in x.items() if k!="children" or v} for x in self.nodes]
        doc={"asset":{"version":"2.0","generator":"Eisplanet original vehicle generator"},"scene":0,"scenes":[{"nodes":[0]}],
             "nodes":nodes,"meshes":meshes,"materials":materials,"buffers":[{"byteLength":len(data)}],"bufferViews":views,"accessors":access}
        doc["images"]=[{"uri":"../../materials/trims/vehicles/"+name+".png"} for name in ("base_color","normal","orm")]
        doc["samplers"]=[{"magFilter":9729,"minFilter":9987,"wrapS":10497,"wrapT":33071}]
        doc["textures"]=[{"sampler":0,"source":i} for i in range(3)]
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
            q=[(xx-side*.20,y0,z0),(xx-side*.20,y1,z1),(xx,y1,z1),(xx,y0,z0)]
            # Stable physical coordinate of each perimeter segment, not a UV
            # reset at each tessellation. Continuous along the circular arch.
            def arc_length(z):
                from math import asin
                d=z-zmin
                for a in zaxles:
                    # The true construction truncates the low circular
                    # return at y=.55. Integrate the resulting flat/arc
                    # profile, not the imaginary full semicircle.
                    rise=sqrt(max(0.,rad*rad-max(0.,.55-cy)**2))
                    qz=max(-rise/rad,min(rise/rad,(z-a)/rad))
                    linear=max(0.,min(2*rise,z-(a-rise)))
                    d+=rad*(asin(qz)+asin(rise/rad))-linear
                return d
            m.plate(q,.045,"frame",trim="Vehicle Exterior Trim Hem",
                    chart=strip_chart(q,3,arc_length(z0),arc_length(z1),cross_width=.20))
        if not m.lod:
            for axle in zaxles:
                arc=[(side*(xouter+.018),cy+rad*sin(pi*k/n),axle+rad*cos(pi*k/n)) for k in range(n+1)]
                m.tube(arc,.034,"rubber")
def axles(m,centers,wheelx,r,w,steer=True):
    for i,z in enumerate(centers):
        m.cyl((-wheelx,r,z),(wheelx,r,z),r*.18,r*.18,"steel")
        for s,label in [(-1,"L"),(1,"R")]:
            m.wheel(("F" if i==0 else "R")+label,(s*wheelx,r,z),r,w,steer and i==0)
            # Art-only load path from ladder frame to axle, articulated shock sleeve.
            m.tube([(s*.43,r+.30,z-.12),(s*.73,r+.04,z)],r*.08,"steel")
            a=(s*(wheelx-.28),r+.04,z+.13);b=(s*(wheelx-.45),r+.40,z+.13)
            m.cyl(a,mean(a,b),r*.085,r*.085,"aluminium",steps=12)
            m.cyl(mean(a,b),b,r*.13,r*.13,"frame",steps=12)
            axis=norm(sub(b,a));u=norm(cross(axis,(0,0,1)));v=cross(axis,u)
            if not m.lod:
                coil=[add(add(a,mul(sub(b,a),i/48)),add(mul(u,r*.13*cos(i*pi/6)),mul(v,r*.13*sin(i*pi/6)))) for i in range(49)]
                m.tube(coil,r*.025,"steel")
def offroad(lod):
    m=Model("g_klasse","transport",lod)
    m.box((0,.54,0),(.36,.22,4.35),"frame",bevel=.08)
    for x in (-.41,.41):m.box((x,.45,0),(.14,.16,4.45),"steel")
    axles(m,[-1.42,1.42],.99,.43,.28)
    m.current=m.node("Joint_Chassis",(0,0,0),0)
    m.anchors((-.34,1.26,-.25),(-.34,2.04,-.41),(0,.66,2.38))
    car_fenders(m,.91,1.12,-2.14,2.15,[-1.42,1.42],.56,.43,PAINT["sage"])
    # Raised insulated bonnet with real perimeter and inset intake/cowl.
    m.box((0,.96,-1.60),(1.75,.29,1.05),frost_coat(PAINT["sage"]),bevel=.065)
    m.box((0,1.119,-1.60),(1.55,.036,1.00),frost_coat(PAINT["olive"]),bevel=.014)
    m.box((0,1.149,-1.60),(1.49,.033,.94),frost_coat(PAINT["sage"]),bevel=.012)
    for x in (-.57,.57):
        m.box((x,1.17,-1.86),(.26,.021,.43),trim_spec("frame","Vehicle Exterior Trim Grille",1),bevel=.009)
        for z in (-2.0,-1.91,-1.82,-1.73):m.box((x,1.182,z),(.23,.015,.035),"steel",bevel=.004)
    m.box((0,.92,1.77),(1.68,.32,.72),PAINT["sage"])
    m.cabin(.87,-1.07,2.03,1.12,2.29,PAINT["sage"],[(-.34,1.26,-.25),(.44,1.26,-.25)],.15)
    # pelvis anchors match seat cushion plane by intentional seat height offset
    for side in (-1,1):
        for z in (-.68,.64):
            m.box((side*.936,1.06,z),(.045,.065,.34),"frame")
        m.box((side*.94,.73,.01),(.12,.10,1.39),trim_spec("steel","Vehicle Exterior Trim Hem",1))
        m.box((side*1.01,1.58,-.8),(.20,.15,.25),"frame")
        m.tube([(side*.8,1.45,-.78),(side*1.01,1.55,-.8)],.04,"steel")
        m.box((side*.61,1.02,-2.16),(.38,.28,.09),"frame")
        m.box((side*.61,1.02,-2.215),(.26,.17,.036),"warm")
        m.box((side*.72,1.03,2.17),(.17,.22,.07),"red")
    m.box((0,.96,-2.18),(.77,.37,.11),trim_spec("frame","Vehicle Exterior Trim Grille",-3))
    for x in (-.28,-.14,0,.14,.28):m.box((x,.96,-2.25),(.045,.27,.04),"steel")
    for z in (-2.28,2.29):
        m.box((0,.55,z),(1.92,.22,.27),"frame",bevel=.075)
        for x in (-.55,.55):m.box((x,.5,z*.96),(.15,.16,.38),"steel")
    # Exhaust cosmetic outlet, mechanically connected to rear frame.
    m.cyl((-.52,.46,1.95),(-.52,.48,2.37),.055,.052,"steel")
    m.cyl((-.52,.48,2.37),(-.52,.48,2.383),.043,.043,"black")
    m.box((0,2.385,.45),(1.58,.065,1.65),"frame")
    m.box((0,2.426,.47),(1.40,.035,1.43),frost_coat(PAINT["olive"]),bevel=.012)
    # Back door is a separate metal closure and carry rack, not an all-glass box.
    m.box((0,1.19,2.12),(1.50,.34,.075),"frame",bevel=.018)
    m.box((0,1.19,2.168),(1.42,.27,.040),PAINT["sage"],bevel=.012)
    m.box((-.36,1.20,2.195),(.24,.062,.024),"steel",bevel=.008)
    for side in (-1,1):
        m.box((side*.91,.42,1.95),(.28,.39,.045),"rubber",bevel=.015)
        m.box((side*.91,.63,1.92),(.34,.075,.15),"steel",bevel=.018)
        for z in (-1.0,.48,1.92):
            m.box((side*.87,1.07,z),(.047,.16,.12),"frame",bevel=.008)
    if not lod:
        for x in (-.7,.7):m.tube([(x,2.39,-.25),(x,2.46,-.25),(x,2.46,1.45),(x,2.39,1.45)],.026,"steel")
        for y in (.70,.95,1.12):
            m.box((.92,y,.31),(.037,.045,.58),PAINT["olive"])
    return m
def wing(m,x0,x1,y,z,chord,thick,mat,tip=False):
    # Airfoil sections share a continuous shell; the wingtip is a material seam, not an overlapping second wing.
    profile=[(0,0),(.15,.70),(.36,1),(.72,.60),(1,0),(.72,-.09),(.30,-.29),(.08,-.13)]
    steps=[0,.89,1] if tip else [0,1]
    sections=[(x0+(x1-x0)*t,y+.12*t,z+.14*t,1-.30*t) for t in steps]
    rings=[[(x,yy+h*thick*s,zz+q*chord*s) for q,h in profile] for x,yy,zz,s in sections]
    if x1<x0:rings=rings[::-1]
    m.shells(rings,frost_coat(mat),
             patch=(lambda k,i:frost_coat(PAINT["red"] if k==(0 if x1<x0 else 1) else mat)) if tip else None,
             caps=False)
    m.face(rings[0] if x1<x0 else rings[-1],PAINT["red"] if tip else mat,reverse=x1<x0)
def airplane(lod):
    m=Model("cessna","transport",lod);m.anchors((-.12,1.55,-.65),(-.12,2.33,-.81),(0,1.14,2.2))
    n=12 if lod else 24
    sections=[(-3.23,0,1.25,.31,.33),(-2.87,0,1.33,.52,.45),(-1.72,0,1.50,.64,.65),(-1.26,0,1.65,.73,.96),
              (.65,0,1.65,.73,.96),(1.15,0,1.52,.60,.66),(3.1,0,1.43,.30,.31),(4.8,0,1.57,.15,.18)]
    def pane(k,i):
        # Actual shell sectors in the cabin become transparent glazing, not overlays.
        a=(i+.5)*2*pi/n
        if k==2 and sin(a)>.28: return "glass"
        if k==3 and .12<sin(a)<.87:return "glass"
        return PAINT["navy"] if sin(a)<-.45 else (PAINT["ivory"] if k not in (0,1) else PAINT["red"])
    m.cockpit_shell(sections,pane,n,.72,.035)
    m.box((0,.89,-.25),(.92,.10,2.35),"panel")
    m.seat((-.12,1.55,-.65),.56,.42)
    m.box((-.12,1.37,-1.47),(.47,.68,.19),"panel",bevel=.045)
    m.controls(-.12,1.84,-1.40,"air",.52)
    m.cyl((-.20,1.02,-2.16),(-.20,.93,-1.90),.043,.04,"steel")
    m.cyl((-.20,.93,-1.90),(-.20,.93,-1.888),.032,.032,"black")
    # Right instrument side is warm/neutral and does not obstruct the windscreens.
    m.box((.37,1.59,-1.39),(.26,.19,.30),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.04)
    m.box((.37,1.68,-1.19),(.20,.08,.04),"screen",bevel=.01)
    m.tube([(0,1.17,-.87),(0,1.40,-1.08)],.030,"steel")
    m.box((0,1.42,-1.08),(.10,.10,.086),"rubber",bevel=.027)
    # Cabin hoop is the integral reveal and liner border of cockpit_shell;
    # no isolated tube spanning the glass or hovering over the nose.
    for side in (-1,1):
        m.box((side*.581,1.43,-.02),(.032,.068,.20),"frame",bevel=.01)
        m.tube([(side*.54,1.30,-1.20),(side*.60,1.35,.61)],.022,"steel")
    for side in (-1,1):
        wing(m,0.0,side*5.45,2.63,-1.24,2.00,.24,PAINT["ivory"],tip=True)
        # Lift strut mounts within lower ribs and wing spar.
        b=(side*.57,1.03,-.35);e=(side*3.1,2.57,-.57)
        m.tube([b,e],.067,"steel")
        m.box((side*.58,1.10,-.34),(.13,.21,.39),"steel")
        m.box((side*3.1,2.58,-.57),(.36,.10,.27),"steel")
        wheelpos=(side*1.22,.26,.23)
        m.tube([(side*.47,.99,.1),(side*.92,.29,.18),wheelpos],.07,"steel")
        m.wheel(("ML" if side<0 else "MR"),wheelpos,.26,.18)
        wing(m,side*.12,side*1.73,1.65,3.98,.93,.12,PAINT["ivory"])
    m.tube([(0,.96,-2.34),(0,.48,-2.44),(0,.23,-2.44)],.059,"steel")
    m.cyl((0,.93,-2.34),(0,.65,-2.40),.10,.10,"frame")
    m.cyl((0,.66,-2.40),(0,.33,-2.44),.060,.060,"aluminium")
    for side in (-1,1):
        m.box((side*.49,1.33,-2.65),(.065,.17,.39),trim_spec("frame","Vehicle Exterior Trim Grille",0),bevel=.022)
        for z in (-2.80,-2.69,-2.58):m.box((side*.531,1.33,z),(.020,.13,.048),"steel",bevel=.008)
    m.wheel("N",(0,.23,-2.44),.23,.15,True)
    # Vertical tail fin, extruded across span with proper airfoil-shaped plate.
    tail=[(-.058,1.65,3.72),(-.058,2.95,4.21),(-.058,2.93,4.64),(-.058,1.68,4.93)]
    m.plate(tail,.12,PAINT["red"])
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
    m=Model("unimog","work",lod)
    m.box((0,1.00,0),(1.28,.31,5.75),"frame",bevel=.08)
    for x in (-.48,.48):m.box((x,.74,0),(.19,.25,5.65),"steel")
    axles(m,[-1.55,1.55],1.29,.62,.40)
    m.current=m.node("Joint_Chassis",(0,0,0),0)
    m.anchors((-.52,1.85,-1.50),(-.52,2.63,-1.66),(0,.3,-3.4))
    car_fenders(m,1.17,1.48,-2.55,2.65,[-1.55,1.55],.76,.62,PAINT["ochre"])
    m.box((0,1.42,-2.36),(2.26,.38,.32),PAINT["orange"])
    m.box((0,1.36,-.63),(2.16,.27,.25),PAINT["orange"])
    for x in (-1.10,1.10):m.box((x,1.38,-1.49),(.13,.25,1.79),PAINT["orange"])
    m.cabin(1.05,-2.43,-.53,1.63,2.86,PAINT["orange"],[(-.52,1.85,-1.50),(.52,1.85,-1.50)],.23)
    m.box((0,1.39,1.18),(2.27,.20,3.32),"steel")
    # Rounded cargo/energy canister support saddles; distinct straps.
    m.loft([(-.35,0,1.90,.69,.66),(-.15,0,1.90,.9,.7),(2.15,0,1.90,.9,.7),(2.48,0,1.90,.50,.48)],frost_coat(PAINT["ochre"]),n=20 if not lod else 10)
    for z in (.15,1.87):
        m.loft([(z-.04,0,1.90,.916,.716),(z+.04,0,1.90,.916,.716)],"frame",n=20 if not lod else 10,caps=False)
        for s in (-1,1):m.tube([(s*.7,1.47,z),(s*.81,1.59,z),(s*.88,1.87,z)],.065,"steel")
    m.box((0,1.41,-2.56),(1.30,.30,.10),trim_spec("frame","Vehicle Exterior Trim Grille",-3))
    # Roof-mounted state signal housing, not a detached UI element.
    m.box((0,3.055,-1.45),(.95,.15,.28),"frame",bevel=.035)
    for s in (-1,1):
        m.box((s*.78,1.45,-2.63),(.36,.18,.08),"warm")
        m.box((s*1.18,1.28,-1.3),(.22,.13,.64),trim_spec("steel","Vehicle Exterior Trim Hem",0,1))
        m.box((s*1.18,1.00,-1.3),(.26,.12,.43),trim_spec("steel","Vehicle Exterior Trim Hem",0,1))
        m.tube([(s*.57,1.0,-2.66),(s*.57,.76,-3.38)],.12,"steel")
        m.tube([(s*.85,1.37,-2.50),(s*.57,.76,-3.38)],.085,"frame")
        m.tube([(s*.66,1.48,-2.40),(s*.65,1.10,-2.75),(s*.57,.95,-3.38)],.045,"black")
    m.box((0,.94,-2.67),(2.34,.26,.27),"frame",bevel=.09)
    m.current=0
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
    m=Model("hovercraft","work",lod);m.anchors((-.60,1.46,-1.80),(-.60,2.24,-1.96),(0,-.38,-5.0))
    n=24 if lod else 44; per=hull_perim(2.63,3.93,n)
    # Two connected shell levels (bottom relative to hover height -0.5 m).
    rings=[[(x*s,y,z*s) for x,z in per] for y,s in [(-.39,.90),(-.12,1.00),(.39,1.0),(.61,.96),(.83,.82)]]
    # Perim winding in XZ is clockwise viewed from +Y, reverse to preserve outward normals.
    # Real continuous skirt: longitudinal U follows physical perimeter,
    # transverse V follows molded sidewall height. Keep tread reinforcement
    # triangles distinct, preserving the original shell silhouette.
    rr=[r[::-1] for r in rings];uu=0.
    for i in range(n):
        j=(i+1)%n
        span=sqrt(dot(sub(rr[1][j],rr[1][i]),sub(rr[1][j],rr[1][i])))
        for k in range(len(rr)-1):
            q=[rr[k][i],rr[k][j],rr[k+1][j],rr[k+1][i]]
            if k<2:m.face(q,"Vehicle Exterior Trim Seal",chart=strip_chart(q,0,uu,uu+span,cross_width=(.42 if k==0 else .51)))
            else:m.face(q,frost_coat(PAINT["blue"]))
        uu+=span
    m.face(rr[0],PAINT["navy"],reverse=True)
    # This is the entire deck, including the open driver's footwell.
    # Conservatively keep it wear-only. Never infer frost from flat +Y alone.
    m.face(rr[-1],PAINT["navy"])
    for i in range(n):
        x0,z0=per[i];x1,z1=per[(i+1)%n];x=(x0+x1)/2;z=(z0+z1)/2
        # individual skirt sections follow the continuous belt; seams follow local normals
        a=(x0*.94,-.35,z0*.94);b=(x1*.94,-.35,z1*.94);c=(x*1.012,.23,z*1.012)
        m.plate([a,b,c],.04,"tread")
        if not lod:
            m.tube([(x*1.003,-.06,z*1.003),(x*.95,-.35,z*.95)],.02,"frame")
            m.cyl((x,.42,z),(x*.98,.47,z*.98),.04,.04,"steel",steps=8)
    # Continuous hull top is deck; side rails and separate seat plinths leave
    # a real recessed driver's footwell facing the work edge.
    for side in (-1,1):
        m.box((side*1.22,.91,-1.8),(.20,.20,2.58),"navy",bevel=.055)
        m.box((side*.60,1.02,-1.54),(.65,.39,.61),"navy",bevel=.051)
    m.box((0,.846,-2.38),(1.96,.032,.85),"tread",bevel=.025)
    # Open cockpit with low side rail, dashboard and angled windscreen.
    for x in (-.60,.60):m.seat((x,1.46,-1.8),.54,.48)
    m.box((0,1.18,-2.65),(2.1,.33,.52),PAINT["blue"],bevel=.12)
    m.box((-.60,1.47,-2.65),(.67,.27,.25),"panel",bevel=.04)
    m.controls(-.60,1.73,-2.55,"hover",.82)
    # Work status display on a physical insulated central bracket.
    m.box((0,1.47,-1.12),(.23,1.15,.22),"navy",bevel=.035)
    m.box((0,2.07,-1.10),(.89,.12,.27),"frame",bevel=.022)
    m.box((.48,1.41,-2.62),(.80,.17,.32),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.04)
    m.box((.50,1.495,-2.45),(.43,.025,.13),"screen",bevel=.009)
    for s in (-1,1):
        m.box((s*1.10,1.14,-1.77),(.20,.29,1.27),"navy",bevel=.06)
        m.box((s*1.10,1.31,-1.77),(.18,.065,1.1),"rubber",bevel=.025)
        m.tube([(s*.87,.93,-1.21),(s*.87,1.20,-1.21)],.025,"steel")
    m.pane([(-1.12,1.34,-2.9),(1.12,1.34,-2.9),(.94,2.28,-2.36),(-.94,2.28,-2.36)],.055)
    for s in (-1,1):
        m.tube([(s*1.06,1.34,-2.89),(s*1.19,1.35,-1.18),(s*.8,1.82,-.63)],.067,"aluminium")
        m.box((s*1.42,1.03,1.04),(.78,.28,2.19),trim_spec("steel","Vehicle Exterior Trim Hem",0,1))
        m.loft([(-.05,s*1.42,1.4,.3,.32),(.11,s*1.42,1.4,.43,.42),(2.02,s*1.42,1.4,.43,.42),(2.2,s*1.42,1.4,.3,.32)],trim_spec("navy","Vehicle Exterior Trim Grille",2),n=12 if lod else 20)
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
    m=Model("raumschiff","work",lod);m.anchors((-.65,2.25,-5.20),(-.65,3.03,-5.36),(0,-.6,0))
    n=12 if lod else 20
    # Continuous faceted lifting body. Separate forward canopy replaces shell faces.
    sect=[(-9.0,0,1.25,1.3,.52),(-7.3,0,1.62,2.95,1.36),(-5.4,0,1.88,3.75,1.58),
          (-3.65,0,1.9,4.35,1.54),(2.4,0,1.75,5.0,1.42),(7.7,0,1.52,4.8,1.25),(9.05,0,1.27,3.8,.85)]
    def surface(k,i):
        a=(i+.5)*2*pi/n
        # Forward panoramic upper nose glazing leaves the normal -18 degree
        # seat sightline open; the low tip cap and lateral structure remain solid.
        if (k==0 and sin(a)>.70) or (k in (1,2) and sin(a)>.58):return "glass"
        return PAINT["ship"] if sin(a)>-.05 else PAINT["shipdark"]
    m.cockpit_shell(sect,surface,n,.58,.055)
    m.box((0,1.55,-5.2),(3.5,.14,2.8),"panel",bevel=.065)
    for x in (-.65,.65):m.seat((x,2.25,-5.2),.62,.61)
    m.box((0,2.05,-6.2),(2.9,.26,.44),"panel",bevel=.10)
    m.box((-.65,2.275,-6.11),(.89,.23,.26),trim_spec("shipdark","Vehicle Cabin Trim Composite",1,2),bevel=.04)
    m.controls(-.65,2.52,-5.95,"ship",1.01)
    m.box((.58,2.31,-6.24),(1.12,.28,.40),trim_spec("panel","Vehicle Cabin Trim Composite",1,2),bevel=.065)
    m.box((.56,2.38,-6.0),(.62,.17,.04),"screen",bevel=.014)
    m.gauge("Height",(0,2.41,-5.97),.075)
    for side in (-1,1):
        m.box((side*1.39,2.13,-5.15),(.20,.37,1.13),"shipdark",bevel=.05)
        m.box((side*1.38,2.34,-5.15),(.18,.06,.93),"seat",bevel=.025)
    m.box((0,2.18,-5.21),(.25,.32,.94),"panel",bevel=.04)
    m.box((0,2.356,-5.33),(.20,.036,.42),"screen",bevel=.01)
    # The front/rear canopy edges are now finite wall reveals following
    # actual sections, bonded to continuous side/roof lining. Deliberately
    # no artificial free-standing bow across the driver's sightline.
    # Load-bearing wing roots and pods intersect the continuous body at the shoulders.
    for side in (-1,1):
        points=[(side*4.0,1.25,-4.5),(side*7.7,1.25,-1.2),(side*9.0,1.25,6.8),(side*5.5,1.25,8.0),(side*4.0,1.25,2.0)]
        m.plate(points,.83,frost_coat(PAINT["ship"]))
        m.tube([(side*4.2,1.9,-4),(side*7.4,1.9,-1.2),(side*8.6,1.9,6.2)],.15,"shipdark")
        m.box((side*5.8,2.0,2.4),(1.18,.27,5.3),"frame",bevel=.11)
        m.box((side*5.8,2.17,2.4),(.85,.055,4.9),"teal")
        for z in (-1.1,6.0):
            x=side*(8.85 if z<0 else 9.95)
            # Forked cradle on a shoulder bracket, with pod swept volume entirely outboard
            # of the wing. A raised U-shaped frame supports the outer trunnion block.
            attach=side*(7.45 if z<0 else 8.6)
            m.box(((attach+x-side*.70)*.5,1.38,z),(abs(attach-x+side*.70)+.25,.39,.85),"shipdark")
            m.box((x,2.52,z),(1.72,.22,.62),trim_spec("steel","Vehicle Exterior Trim Hem",0,1))
            for s in (-1,1):
                m.box((x+s*.76,1.91,z),(.19,1.25,.54),"frame")
                m.box((x+s*.76,1.37,z),(.25,.68,.90),"frame")
                m.cyl((x+s*.57,1.38,z),(x+s*.87,1.38,z),.30,.30,"aluminium")
            j=m.node("Joint_Engine_"+("L" if side<0 else "R")+("_F" if z<0 else "_R"),(x,1.38,z))
            m.cyl((0,.48,0),(0,-.74,0),.55,.60,"shipdark",j)
            m.cyl((0,-.74,0),(0,-.86,0),.60,.50,"steel",j)
            m.cyl((0,-.86,0),(0,-.9,0),.45,.45,"teal",j)
    m.box((0,2.88,4.25),(5.0,.43,4.55),"shipdark",bevel=.25)
    m.box((0,3.225,4.0),(2.3,.27,.48),trim_spec("shipdark","Vehicle Exterior Trim Grille",2),bevel=.065)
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
        elif name=="Joint_Chassis":
            p=rotate(rotate(p,"x",pose.get("pitch",0)),"z",pose.get("lean",0))
        elif name=="Joint_Control":p=rotate(p,"z",pose.get("steer",0)*2)
        elif name.startswith("Joint_Gauge_"):p=rotate(p,"z",pose.get("needle",0))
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
def cockpit_preview(m,width=540,height=320,pose=None,shadowed=False):
    """Perspective geometry check from exported Camera anchor; near-plane clipped.
    This is NOT a Bevy/game screenshot. Actual capture is a separate acceptance step."""
    eye=tuple(next(n["translation"] for n in m.nodes if n["name"]=="Camera"))
    pitch=-.32
    fwd=(0,sin(pitch),-cos(pitch));up=(0,cos(pitch),sin(pitch))
    def cam(p):
        q=sub(p,eye);return (q[0],dot(q,up),dot(q,fwd))
    def clip(pts):
        out=[]
        for a,b in zip(pts,pts[1:]+pts[:1]):
            if a[2]>=.05:out.append(a)
            if (a[2]>=.05)!=(b[2]>=.05):
                t=(.05-a[2])/(b[2]-a[2]);out.append(add(a,mul(sub(b,a),t)))
        return out
    # Perspective projection, perspective-correct depth, simple diffuse material lighting.
    pix=bytearray(bytes((100,142,170))*width*height);zbuf=[0.]*(width*height)
    lens=height*.5/(sin(pi/6)/cos(pi/6))
    def project(p):return (width*.5+p[0]*lens/p[2],height*.5-p[1]*lens/p[2],1/p[2])
    world=list(triangles(m,pose))
    for transparent in (False,True):
        for a,b,c,n,mat in world:
            rgb,metal,rough,alpha=MAT[mat]
            if (alpha<1)!=transparent:continue
            if alpha==1 and dot(n,sub(eye,a))<0:continue
            pts=clip([cam(a),cam(b),cam(c)])
            if len(pts)<3:continue
            diff=(.035+.08*abs(dot(n,norm((-.4,.65,-.5))))) if shadowed else (.38+.62*abs(dot(n,norm((-.4,.65,-.5)))))
            color=[srgb(v*(diff+EMIT.get(mat,0.0))) for v in rgb]
            for i in range(1,len(pts)-1):
                a,b,c=[project(p) for p in (pts[0],pts[i],pts[i+1])]
                den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
                if abs(den)<1e-8:continue
                for yy in range(max(0,int(min(p[1] for p in (a,b,c)))),min(height,int(max(p[1] for p in (a,b,c)))+1)):
                    for xx in range(max(0,int(min(p[0] for p in (a,b,c)))),min(width,int(max(p[0] for p in (a,b,c)))+1)):
                        u=((b[1]-c[1])*(xx+.5-c[0])+(c[0]-b[0])*(yy+.5-c[1]))/den
                        v=((c[1]-a[1])*(xx+.5-c[0])+(a[0]-c[0])*(yy+.5-c[1]))/den;w=1-u-v
                        if min(u,v,w)<0:continue
                        depth=u*a[2]+v*b[2]+w*c[2];q=yy*width+xx
                        if depth<=zbuf[q]:continue
                        if not transparent:zbuf[q]=depth
                        idx=q*3
                        pix[idx:idx+3]=bytes(round(pix[idx+k]*(1-alpha)+color[k]*alpha) for k in range(3))
    return pix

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
        col=[srgb(v*(diff+EMIT.get(mat,0.0))+(.12 if metal>.3 else .018)*reflected) for v in rgb]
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
def build(only=None,assets_only=False):
    funcs=[offroad,airplane,implement_truck,hovercraft,spaceship]
    contact=MODEL/"vehicle_previews";contact.mkdir(parents=True,exist_ok=True)
    for fn in funcs:
        if only and fn.__name__ != only: continue
        high=fn(False);low=fn(True)
        for m,suffix in [(high,""),(low,"_lod")]:
            path=MODEL/m.family/(m.key+suffix+".glb")
            metrics=m.export(path);print(m.key+suffix,metrics,path.stat().st_size)
        if assets_only:continue
        w,h=420,280;sheet=bytearray(w*h*3*4)
        for i,(m,eye) in enumerate([(high,(5,3,-7)),(high,(-6,2,5)),(high,(3,-3,-5)),(low,(5,3,-7))]):
            pix=preview(m,eye,w,h)
            for row in range(h):
                a=(i//2*h+row)*w*2*3+(i%2*w)*3
                sheet[a:a+w*3]=pix[row*w*3:(row+1)*w*3]
        png(contact/(high.key+".png"),w*2,h*2,sheet)
        png(contact/(high.key+"_cockpit.png"),540,320,cockpit_preview(high))
        png(contact/(high.key+"_cockpit_shade.png"),540,320,cockpit_preview(high,shadowed=True))
        # Motion sheet: two rows front/underside; each column one actual stage.
        stages={
            "g_klasse":[{"steer":-.42,"roll":0,"lean":.013,"pitch":.012},{"steer":0,"roll":1.1},{"steer":.42,"roll":2.2,"lean":-.013,"pitch":-.012}],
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
    parser=argparse.ArgumentParser();parser.add_argument("--model");parser.add_argument("--assets-only",action="store_true");args=parser.parse_args();build(args.model,args.assets_only)
