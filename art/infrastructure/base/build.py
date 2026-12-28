
"""E81 nominal R=2000m Cozy station visual authoring candidate only.
Original procedural geometry uses exact station settings and curvature formula.
Does not replace the runtime model or collision.
"""
from pathlib import Path
import math,sys,tomllib
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma
from model_art import add, sub, mul, dot, cross, unit
CONTRACT=tomllib.loads((REPO/"docs/abnahme/E129-E130-station-authoring.toml").read_text(encoding="utf-8-sig"))
S=CONTRACT["metadata"]["e81_home_settings"];R=float(CONTRACT["metadata"]["planet_radius_m"])
W=S["deck_width_m"]/2; L=S["deck_length_m"]/2; H=S["deck_height_m"];T=S["deck_thickness_m"]; RW=S["ramp_width_m"]/2
FRONT=-L-S["ramp_length_m"]; TOE=math.sqrt(R*R-FRONT*FRONT-RW*RW)-R-.03
ROOF=H+S["hangar_clear_height_m"]+S["roof_thickness_m"];UNDER=ROOF-S["roof_thickness_m"]
PW=S["post_width_m"];RH=S["rail_height_m"]; RT=S["rail_thickness_m"]
PCX=W-PW/2-.20;PCZ=L-PW/2-.20
def ramp(z):return TOE+(H-TOE)*(z-FRONT)/(-L-FRONT)
def ground(x,z):return math.sqrt(R*R-x*x-z*z)-R
def color(hexv):
    raw=[int(hexv[i:i+2],16)/255 for i in (0,2,4)]
    return tuple(c/12.92 if c<=.04045 else ((c+.055)/1.055)**2.4 for c in raw)
for name,h,metal,rough in [
 ("deep_petrol","23454A",.30,.65),("petrol","45696C",.30,.57),("metal","6C8F8E",.48,.57),
 ("mint","91B7B0",.17,.74),("mineral","9FC5BB",.11,.75),("deck_a","A7C9C0",.18,.74),
 ("deck_b","9EBFB7",.18,.74),("walk_a","7FAFA9",.16,.71),("walk_b","86B5AC",.16,.71),
 ("parking_a","749F98",.23,.75),("parking_b","80AA9F",.22,.75),("deck_seam","5C8781",.16,.82),
 ("ivory_a","ECE1C5",.12,.73),("ivory_b","E4D9BD",.10,.77),("ivory_c","F1E9D1",.10,.74),
 ("roof_seam","93AFA4",.15,.85),("ceiling","C0D4C5",.06,.83),("ceiling_seam","6B958D",.10,.83),
 ("apricot","E8A15C",.10,.61),("light_apricot","F9C98A",.08,.72),("gum","354B4B",.02,.92),
 ("warn","D8A367",.12,.70),("letter","214D51",.03,.86),("light","FFE5B5",.05,.48),
 ("indicator","B2E2B8",.07,.42),("gasket","425F5D",.03,.86),("trough","6F8982",.22,.75),
 ]:ma.PAL[name]=(color(h),metal,rough)

class Station(ma.Model):
    def material(self,name):
        i=super().material(name)
        if name=="light":self.materials[i]["emissiveFactor"]=[.95,.62,.26]
        elif name=="indicator":self.materials[i]["emissiveFactor"]=[.17,.40,.22]
        return i

def oriented(face, direction):
    face=list(face)
    if dot(cross(sub(face[1],face[0]),sub(face[2],face[0])),direction)<0:face.reverse()
    return tuple(face)

class Faces:
    def __init__(self):self.groups={}
    def add(self,mat,f,n):self.groups.setdefault(mat,[]).append(oriented(f,n))
    def emit(self,m,name):
        for mat,faces in self.groups.items():
            m.shape(name+" / "+mat,faces,mat)

def cube(m,name,p,size,mat,lod,b=.02):
    # LODs simplify visual chamfers, never the outer bounds.
    if lod==0:return m.box(name,p,size,mat,b=b)
    x,y,z=[a/2 for a in size]
    # LOD1 8-sided footprint, LOD2 square footprint.
    q=min(b,x*.45,z*.45) if lod==1 else 0
    ring=[(x-q,z),(-x+q,z),(-x,z-q),(-x,-z+q),(-x+q,-z),(x-q,-z),(x,-z+q),(x,z-q)] if q else [(x,z),(-x,z),(-x,-z),(x,-z)]
    a=[(u,-y,v) for u,v in ring];c=[(u,y,v) for u,v in ring]
    fs=[oriented(a,(0,-1,0)),oriented(c,(0,1,0))]
    for i in range(len(ring)):
        j=(i+1)%len(ring); d=add(a[i],a[j]);fs.append(oriented((a[i],a[j],c[j],c[i]),(d[0],0,d[2])))
    return m.shape(name,fs,mat,pos=p)

def unique(xs):return sorted(set(round(float(x),8) for x in xs))
def panelcuts(a,b,step,gap,extra=()):
    n=max(1,round((b-a)/step)); centers=[a+i*(b-a)/n for i in range(1,n)]
    return unique([a,b,*extra,*[q for c in centers for q in (c-gap/2,c+gap/2)]]),centers
def in_seam(x,centers,gap):return any(abs(x-c)<gap/2+1e-8 for c in centers)
def face_grid(F,xs,zs,top,thick,mtop,mbot,mside,skip_front=(),skip_back=False):
    a0,a1=xs[0],xs[-1];b0,b1=zs[0],zs[-1]
    def t(x,z):return (x,top(z),z)
    def b(x,z):return (x,top(z)-thick,z)
    for i,(x,X) in enumerate(zip(xs,xs[1:])):
        for j,(z,Z) in enumerate(zip(zs,zs[1:])):
            u=(x+X)/2;v=(z+Z)/2
            F.add(mtop(u,v,i,j),[t(x,z),t(X,z),t(X,Z),t(x,Z)],(0,1,0))
            F.add(mbot(u,v,i,j),[b(x,z),b(x,Z),b(X,Z),b(X,z)],(0,-1,0))
            # Side faces use precisely the same vertices as both surfaces.
            if i==0:F.add(mside("left",u,v),[b(x,z),b(x,Z),t(x,Z),t(x,z)],(-1,0,0))
            if i==len(xs)-2:F.add(mside("right",u,v),[b(X,z),t(X,z),t(X,Z),b(X,Z)],(1,0,0))
            if j==0 and not any(low<=u<=high for low,high in skip_front):
                F.add(mside("front",u,v),[b(x,z),t(x,z),t(X,z),b(X,z)],(0,0,-1))
            if j==len(zs)-2 and not skip_back:
                F.add(mside("rear",u,v),[b(x,Z),b(X,Z),t(X,Z),t(x,Z)],(0,0,1))
def floor(m,lod):
    # One closed deck + ramp shell, no duplicated internal caps at shared
    # z=-L. Exact top/underside. Material seams are real shared edges.
    dx,cx=panelcuts(-W,W,1.15,.032,(-RW-.09,-RW,-RW+.085,RW-.085,RW,RW+.09,-5.56,-5.48,-2.36,-2.28,2.28,2.36,5.48,5.56))
    dz,cz=panelcuts(-L,L,1.18,.032,(-1.755,-1.68,2.94,3.015))
    startz,rz=panelcuts(FRONT,-L,.65,.025)
    rx=unique([x for x in dx if -RW<=x<=RW])
    f=Faces()
    def decktop(x,z,i,j):
        ax=abs(x); park=2.28<=ax<=5.56 and -1.755<=z<=3.015
        if RW<ax<RW+.09 or (park and (ax<2.36 or ax>5.48 or z< -1.68 or z>2.94)):return "apricot"
        if in_seam(x,cx,.032) or in_seam(z,cz,.032):return "deck_seam"
        if ax<=RW:return ["walk_a","walk_b"][(i+j)%2]
        if park:return ["parking_a","parking_b"][(i+j)%2]
        return ["deck_a","deck_b"][(i+j)%2]
    def underside(x,z,i,j):return "petrol" if j%5==1 or i%11==1 else "deep_petrol"
    face_grid(f,dx,dz,lambda z:H,T,decktop,underside,lambda side,x,z:"petrol",skip_front=[(-RW,RW)])
    def rampmat(x,z,i,j):
        if abs(x)>RW-.085:return "apricot"
        if in_seam(z,rz,.025):return "deck_seam"
        return ["walk_a","walk_b"][(i+j)%2]
    face_grid(f,rx,startz,ramp,T,rampmat,lambda *a:"deep_petrol",lambda *a:"petrol",skip_back=True)
    f.emit(m,"DeckRamp")
def roof(m,lod):
    xs,cx=panelcuts(-W,W,1.50,.036,(-W+.12,-W+.31,-RW,RW,W-.31,W-.12))
    zs,cz=panelcuts(-L,L,1.74,.036,(-L+.12,-L+.31,L-.31,L-.12))
    def top(x,z,i,j):
        if abs(x)>W-.12 or abs(z)>L-.12:return "petrol"
        if abs(x)>W-.31:return "mint"
        if z< -L+.31:return "apricot"
        if z>L-.31:return "mint"
        if in_seam(x,cx,.036) or in_seam(z,cz,.036):return "roof_seam"
        return ["ivory_a","ivory_b","ivory_c"][(i+2*j)%3]
    def bottom(x,z,i,j):
        if abs(x)>W-.12 or abs(z)>L-.12:return "petrol"
        if in_seam(x,cx,.036) or in_seam(z,cz,.036):return "ceiling_seam"
        return "ceiling"
    f=Faces()
    face_grid(f,xs,zs,lambda z:ROOF,S["roof_thickness_m"],top,bottom,
      lambda side,x,z: "apricot" if side=="front" and abs(x)<RW else "petrol")
    f.emit(m,"Roof")
def posts(m,lod):
    for side in (-1,1):
        for fore in (-1,1):
            x=side*PCX;z=fore*PCZ;g=ground(x,z); a=g-.08; b=ROOF-S["roof_thickness_m"]*.77
            name="Post "+("L" if side<0 else "R")+("F" if fore<0 else "B")
            # Continuous color/width profile: foot ring, deck collar,
            # entrance warning band, roof collar are one closed column,
            # not coincident skins running through the post.
            rings=[
               (a,PW,"deep_petrol"),(g+.07,PW,"deep_petrol"),(H-.15,PW,"metal"),
               (H-.14,PW*1.10,"petrol"),(H-.03,PW*1.10,"petrol"),(H-.02,PW,"petrol"),
               (H+.17,PW,"deep_petrol"),(H+.26,PW,"apricot"),(H+.27,PW,"deep_petrol"),
               (UNDER-.14,PW,"deep_petrol"),(UNDER-.13,PW*1.10,"metal"),(UNDER-.04,PW*1.10,"petrol"),
               (UNDER-.03,PW,"deep_petrol"),(b,PW,"deep_petrol")
            ]
            # Uniform rounded square cross section, fixed foot centroid.
            def verts(y,width):
                a=width/2;q=.025 if lod==0 else .015 if lod==1 else 0
                pts=[(a-q,a),(-a+q,a),(-a,a-q),(-a,-a+q),(-a+q,-a),(a-q,-a),(a,-a+q),(a,a-q)] if q else [(a,a),(-a,a),(-a,-a),(a,-a)]
                return [(x+u,y,z+v) for u,v in pts]
            faces=Faces();rr=[verts(y,w) for y,w,mat in rings]
            faces.add("deep_petrol",rr[0],(0,-1,0));faces.add("deep_petrol",rr[-1],(0,1,0))
            for j,(A,B) in enumerate(zip(rr,rr[1:])):
                for i in range(len(A)):
                    k=(i+1)%len(A);p=add(A[i],A[k]);d=(p[0]-2*x,0,p[2]-2*z)
                    faces.add(rings[j+1][2],(A[i],A[k],B[k],B[i]),d)
            faces.emit(m,name)
            cube(m,"Foot flange "+name,(x,g+.025,z),(PW*1.35,.09,PW*1.35),"metal",lod,.012)
            # Four bolts seated in the real flange top; LOD0 only.
            if lod==0:
                for dx in (-.174,.174):
                    for dz in (-.174,.174):
                        m.tube("Foot anchor "+name,(x+dx,g+.068,z+dz),(x+dx,g+.086,z+dz),.017,"deep_petrol",segments=8)
def rail(m,lod):
    # Same E81 axes, same heights, open ramp and center tunnel.
    # Build true sloped cuboid spans, terminated within the rail posts.
    post_points={}
    def beam(name,A,B,upheight,mat):
        dx=B[0]-A[0];dz=B[2]-A[2];length=math.hypot(dx,dz)
        if length<.03:return
        u=(dx/length,0,dz/length);side=(-u[2]*RT/2,0,u[0]*RT/2)
        # 5mm buried into the posts, not full-width overlap.
        A=add(A,mul(u,RT*.45));B=sub(B,mul(u,RT*.45))
        verts=[add(p,add(mul(side,s),(0,y,0))) for p in (A,B) for s,y in [(-1,0),(1,0),(1,upheight),(-1,upheight)]]
        inds=((0,1,2,3),(4,7,6,5),(0,4,5,1),(3,2,6,7),(0,3,7,4),(1,5,6,2))
        center=mul(tuple(sum(p[i] for p in verts) for i in range(3)),1/len(verts))
        ff=[]
        for ids in inds:
            f=[verts[j] for j in ids];c=mul(tuple(sum(p[i] for p in f) for i in range(3)),.25)
            ff.append(oriented(f,sub(c,center)))
        m.shape(name,ff,mat)
    def run(A,B):
        n=math.ceil(math.hypot(B[0]-A[0],B[2]-A[2])/1.6)
        positions=[tuple(A[i]+(B[i]-A[i])*j/n for i in range(3)) for j in range(n+1)]
        for p in positions:
            post_points[tuple(round(x,6) for x in p)]=p
        for a,b in zip(positions,positions[1:]):
            beam("Rail handgrip",add(a,(0,RH-RT,0)),add(b,(0,RH-RT,0)),RT,"mint")
            beam("Rail middle",add(a,(0,RH*.49-RT/2,0)),add(b,(0,RH*.49-RT/2,0)),RT,"petrol")
    for s in (-1,1):
        run((s*W,H,-L),(s*W,H,L))
        run((s*(RW+.1),H,-L),(s*W,H,-L))
        run((s*(RW+.1),TOE,FRONT),(s*(RW+.1),H,-L))
    run((-W,H,L),(W,H,L))
    for p in post_points.values():
        cube(m,"Rail post",add(p,(0,RH/2,0)),(RT,RH,RT),"deep_petrol",lod,.008)
        cube(m,"Rail foot",add(p,(0,.022,0)),(RT*1.40,.044,RT*1.40),"petrol",lod,.005)
    # Back rail sign physically fixed to two middle rails; no obstruction
    # in the central walk or ramp, only the existing rear guard footprint.
    sign(m,"Rear homebase plaque",(2.25,H+RH*.745,L),1.35,RH*.34,.075,"HOMEBASE",-1,lod)
FONT={
 "H":["101","101","111","101","101"],"O":["111","101","101","101","111"],
 "M":["10001","11011","10101","10001","10001"],"E":["111","100","110","100","111"],
 "B":["110","101","110","101","110"],"A":["010","101","111","101","101"],
 "S":["111","100","111","001","111"],"W":["10001","10001","10101","11011","10001"],
 "R":["110","101","110","101","101"],"K":["101","101","110","101","101"],
 "N":["1001","1101","1011","1001","1001"],"1":["010","110","010","010","111"],
 "0":["111","101","101","101","111"]," ":["0"]*5
}
def sign(m,name,p,w,h,d,word,face,lod):
    # Solid enamel plaque, pixel-glyph ink replaces the actual front
    # surface cell by cell. No alpha cards or depth-offset decals.
    glyph=["0".join(FONT[ch][row] for ch in word) for row in range(5)]
    cols=len(glyph[0]);cell=min(w*.76/cols,h*.66/5)
    x,y,z=p;lo=x-w/2;hi=x+w/2;bottom=y-h/2;top=y+h/2
    gx=x-cols*cell/2;gy=y-5*cell/2
    xs=unique([lo,hi]+[gx+i*cell for i in range(cols+1)])
    ys=unique([bottom,top]+[gy+i*cell for i in range(6)])
    near=z+face*d/2;far=z-face*d/2;f=Faces()
    for a,b in zip(xs,xs[1:]):
        for c,e in zip(ys,ys[1:]):
            u=(a+b)/2;v=(c+e)/2
            ix=int(math.floor((u-gx)/cell));iy=int(math.floor((v-gy)/cell))
            if face==-1:ix=cols-1-ix
            material="letter" if 0<=ix<cols and 0<=iy<5 and glyph[4-iy][ix]=="1" else "ivory_a"
            f.add(material,[(a,c,near),(b,c,near),(b,e,near),(a,e,near)],(0,0,face))
            f.add("petrol",[(a,c,far),(a,e,far),(b,e,far),(b,c,far)],(0,0,-face))
            if abs(a-lo)<1e-7:f.add("petrol",[(a,c,near),(a,e,near),(a,e,far),(a,c,far)],(-1,0,0))
            if abs(b-hi)<1e-7:f.add("petrol",[(b,c,near),(b,c,far),(b,e,far),(b,e,near)],(1,0,0))
            if abs(c-bottom)<1e-7:f.add("petrol",[(a,c,near),(a,c,far),(b,c,far),(b,c,near)],(0,-1,0))
            if abs(e-top)<1e-7:f.add("petrol",[(a,e,near),(b,e,near),(b,e,far),(a,e,far)],(0,1,0))
    f.emit(m,name)
def bench(m,lod):
    x=-S["deck_width_m"]*4.4/12; z=S["deck_length_m"]*4.5/14
    w=S["bench_width_m"];d=S["bench_depth_m"];bh=S["bench_height_m"]; top=H+bh
    # Actual nominal bounds: cabinet front/back/legs and status worktop.
    # The right service recess is open in this static authoring view.
    cube(m,"Bench plinth",(x,H+.075,z),(w,.15,d),"deep_petrol",lod,.04)
    cube(m,"Bench rear frame",(x,H+.54,z+d/2-.045),(w,.86,.09),"petrol",lod,.025)
    for u in (-w/2+.065,0.,w/2-.065):
        cube(m,"Bench upright",(x+u,H+.54,z),(.13,.86,d-.01),"petrol",lod,.022)
    for j in range(3):
        y=H+.304+j*.246
        cube(m,"Bench left drawer",(x-.49,y,z-.01),(.80,.226,d-.09),"ivory_b",lod,.03)
        cube(m,"Drawer grip",(x-.49,y,z-d/2+.013),(.38,.045,.026),"apricot",lod,.009)
    for y in (H+.205,H+.56,H+.935):
        cube(m,"Bench open recess shelf",(x+.49,y,z+.035),(.83,.045,d-.12),"mint",lod,.012)
    cube(m,"Retracted service shutter header",(x+.49,H+.929,z-d/2+.023),(.82,.09,.046),"metal",lod,.012)
    # Surface occupies exact upper 0.10m; inset colored status patch has
    # shared actual surface, not an overlapping top plane.
    F=Faces();xs=unique([x-w/2,x-w*.19,x+w*.19,x+w/2]);zs=unique([z-d/2,z-d*.22,z+d*.22,z+d/2])
    face_grid(F,xs,zs,lambda z:top,.10,
      lambda xx,zz,i,j:"deep_petrol" if i==1 and j==1 else "mineral",
      lambda *a:"petrol",lambda *a:"petrol")
    F.emit(m,"Workbench top")
    # Two narrow support blocks connect sign to cabinet rear frame, under roof.
    if lod==0:
        for xx in (x-.75,x+.75):
            for zz in (z-.28,z+.28):
                m.tube("Bench surface fastener",(xx,top-.003,zz),(xx,top+.001,zz),.022,"petrol",segments=8)
def lighting(m,lod):
    # Warm-white emissive lenses flush at roof underside; no baked
    # point lights claim. Runtime warm lamps stay authoritative.
    for s in (-1,1):
        x=s*W*.35;z=-L*.36
        cube(m,"Recessed lamp housing",(x,UNDER+.012,z),(.26,.024,L*.31),"gasket",lod,.009)
        cube(m,"Warm work lens",(x,UNDER-.002,z),(.18,.008,L*.27),"light",lod,.003)
        m.node("Lamp_"+("L" if s<0 else "R"),(x,UNDER-.075,z))
        x=s*PCX-s*PW/2;z=-PCZ; y=H+S["hangar_clear_height_m"]*.51
        cube(m,"Column uplight housing",(x,y,z),(.06,.19,PW*.86),"gasket",lod,.015)
        cube(m,"Warm column uplight lens",(x-s*.035,y+.052,z),(.016,.08,PW*.69),"light",lod,.006)
    bx=-S["deck_width_m"]*4.4/12;bz=S["deck_length_m"]*4.5/14
    cube(m,"Workbench task housing",(bx,UNDER+.010,bz),(.50,.020,.24),"gasket",lod,.009)
    cube(m,"Warm task lens",(bx,UNDER-.002,bz),(.44,.008,.17),"light",lod,.003)

def model(lod):
    m=Station("Homebase original Cozy author candidate")
    m.node("Ground");m.node("Model_Deck_Top",(0,H,0));m.node("Model_Ramp_Toe",(0,TOE,FRONT));m.node("Model_Roof_Underside",(0,UNDER,0))
    floor(m,lod);roof(m,lod);posts(m,lod);rail(m,lod);bench(m,lod);lighting(m,lod)
    sign(m,"Front fascia plaque",(0,UNDER+.10,-L-.004),1.80,.16,.018,"HOMEBASE",-1,lod)
    return m

def main():
    ma.ROOT=HERE
    for lod in range(3):
        m=model(lod);m.export("models",f"homebase_lod{lod}")
if __name__=="__main__":main()
