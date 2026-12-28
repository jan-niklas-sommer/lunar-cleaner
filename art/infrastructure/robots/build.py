"""Original Cozy robot candidates for E46. Candidate-only; existing asset paths untouched.

python -B art/infrastructure/robots/build.py
Pure standard-library geometry. Use shipped E151 trim binding on matching
surfaces, embed original project PNGs with valid UVs to make portable GLBs.
"""
import json, math, struct, tempfile, shutil, runpy, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
OUT=Path(__file__).resolve().parent
sys.path.insert(0,str(ROOT/"tools"))
import model_art as ma
from model_art import Model, add, sub, mul, dot, cross, unit, quat, PI

# Linear PBR colors, not sRGB bytes. Muted mineral enamel / wool / honey.
ma.PAL.update({
    "ivory":((.90,.83,.68),.06,.68),
    "slate":((.12,.19,.19),.14,.73),
    "rubber":((.043,.061,.061),.03,.86),
    "steel":((.38,.46,.43),.53,.39),
    "teal":((.26,.49,.40),.08,.64),
    "orange":((.75,.39,.17),.10,.59),
    "amber":((.92,.58,.21),.12,.47),
    "cyan":((.20,.50,.44),.17,.54),
    "visor":((.045,.14,.16),.23,.29),
    "black":((.025,.044,.044),.08,.84),
    "industrial_shell":((.84,.76,.60),.10,.65),
    "industrial_frame":((.105,.18,.18),.17,.74),
    "coated":((.21,.38,.32),.14,.62),
    "sage":((.45,.57,.45),.10,.61),
    "apricot":((.77,.43,.22),.10,.61),
    "canvas":((.71,.66,.54),.02,.77),
})
# Existing functional names drive imported ECS visual states. Do not bind a
# constantly emissive material to the new outlet: the E151 trim hook assigns
# zero emission, runtime only lights it when actually working.
class CozyModel(Model):
    def material(self,name):
        i=super().material(name)
        if name in ("amber","cyan"):
            self.materials[i]["emissiveFactor"]=[0.,0.,0.]
        return i

def ring_rect(x,z,r,seg,y):
    # Counterclockwise in the x-z projection, evaluated consistently around
    # a real rounded rectangle. Distinct axes retained even with seg=2.
    points=[]
    for cx,cz,A in [(x-r,z-r,0),(-x+r,z-r,90),(-x+r,-z+r,180),(x-r,-z+r,270)]:
        for i in range(seg+1):
            t=math.radians(A+i*90/seg)
            points.append((cx+r*math.cos(t),y,cz+r*math.sin(t)))
    return points

def rounded_hull(m,name,center,profiles,mat,parent=None,seg=4):
    # top/bottom closed, main surfaces segmented into an insulated monocoque.
    rings=[ring_rect(x,z,r,seg,y) for y,x,z,r in profiles]
    faces=[rings[0][::-1],rings[-1]]
    for a,b in zip(rings,rings[1:]):
        for i in range(len(a)):
            j=(i+1)%len(a)
            f=(a[i],a[j],b[j],b[i])
            normal=cross(sub(f[1],f[0]),sub(f[2],f[0]))
            mid=mul(add(add(f[0],f[1]),add(f[2],f[3])),.25)
            faces.append(f if dot(normal,(mid[0],0,mid[2]))>=0 else f[::-1])
    for i,axis in enumerate(((0,-1,0),(0,1,0))):
        a,b,c=faces[i][:3]
        if dot(cross(sub(b,a),sub(c,a)),axis)<0:faces[i]=faces[i][::-1]
    if name=="Insulated hull":
        # The top deck is a separate finish on *the same* closed hull surface,
        # sharing exact boundary vertices. Avoid dark texel slivers on tiny
        # triangulated roof facets from the E151 trim image.
        cap=faces.pop(1)
        n=m.shape(name,faces,mat,parent,center)
        m.shape("Hull upper deck",[cap],mat,parent,center)
        return n
    return m.shape(name,faces,mat,parent,center)

def rounded_box(m,name,center,size,mat,parent=None,b=.035,seg=3):
    x,y,z=(s/2 for s in size)
    b=min(b,x*.37,y*.40,z*.37)
    return rounded_hull(m,name,center,[
        (-y,x-b,z-b,max(b*.8,.002)),
        (-y+b,x,z,max(b*1.1,.003)),
        ( y-b,x,z,max(b*1.1,.003)),
        ( y,x-b,z-b,max(b*.8,.002))
    ],mat,parent,seg)

def annular_track(m,w,s,seg):
    # Belt set around the real three hub centers; annular yz profile.
    x=s*w*.37
    cy=w*.18;zc=w*.304
    outer=w*.13;inner=w*.091
    def profile(r,xx):
        pts=[]
        for i in range(seg+1):
            a=-math.pi/2+math.pi*i/seg
            pts.append((xx,cy+r*math.sin(a),zc+r*math.cos(a)))
        for i in range(seg+1):
            a=math.pi/2+math.pi*i/seg
            pts.append((xx,cy+r*math.sin(a),-zc+r*math.cos(a)))
        return pts
    a,b=profile(outer,x-.12*w),profile(outer,x+.12*w)
    c,d=profile(inner,x-.12*w),profile(inner,x+.12*w)
    faces=[]
    for i in range(len(a)):
        j=(i+1)%len(a)
        # tests and independently rendered views confirm outward sides.
        faces += [(a[i],b[i],b[j],a[j]),(c[j],d[j],d[i],c[i]),(a[i],a[j],c[j],c[i]),(b[j],b[i],d[i],d[j])]
    # The profile is CCW in yz and outward surfaces must wind consistently.
    return m.shape("Rubber tracked belt",faces,"rubber")

def make_robot(stem,wide,lod):
    m=CozyModel(stem);w=3.0 if wide else 1.0;length=w*.92
    seg=(5,3,2)[lod]; round_seg=(24,12,8)[lod]
    m.node("Ground")
    rounded_box(m,"Underframe",(0,w*.17,0),(w*.66,w*.18,length),"industrial_frame",b=w*.06,seg=seg)
    # Body front/back center planes maintain original display mount locations.
    # Large worker is distinct by its twin panel read and triple utility head,
    # not by enlarging an arbitrary decoration or breaching the contact envelope.
    rounded_hull(m,"Insulated hull",(0,w*.39,.04),[
        (-w*.175,w*.27,length*.30,w*.08),
        (-w*.11,w*.33,length*.375,w*.105),
        ( w*.11,w*.33,length*.375,w*.112),
        ( w*.175,w*.275,length*.32,w*.100),
    ],"industrial_shell",seg=seg)
    rounded_box(m,"Hatch seal",(0,w*.566,.07),(w*.462,w*.018,length*.508),"rubber",b=w*.005,seg=seg)
    if wide:
        rounded_box(m,"Maintenance panel",(-w*.116,w*.586,.07),(w*.210,w*.043,length*.485),"coated",b=w*.017,seg=seg)
        rounded_box(m,"Auxiliary utility hatch",(w*.116,w*.586,.07),(w*.210,w*.043,length*.485),"sage",b=w*.017,seg=seg)
    else:
        rounded_box(m,"Maintenance panel",(0,w*.586,.07),(w*.442,w*.043,length*.485),"coated",b=w*.017,seg=seg)
    for s in (-1,1):
        # Sparse integral side protectors; no protrusion beyond the legacy tread.
        rounded_box(m,"Side casing",(s*w*.302,w*.345,.03),(w*.065,w*.135,w*.50),"sage",b=w*.024,seg=seg)
        rounded_box(m,"Inset wear stripe",(s*w*.337,w*.345,.03),(w*.018,w*.055,w*.30),"coated",b=w*.008,seg=2)
        if lod<2:
            for z in (-.11,.02,.15):
                rounded_box(m,"Molded protector rib",(s*w*.339,w*.345,z*w),(w*.024,w*.064,w*.023),"apricot" if abs(z-.02)<.01 else "coated",b=w*.008,seg=2)
        x=s*w*.37
        annular_track(m,w,s,(10,6,3)[lod])
        for k,z in enumerate([-.31*w,0,.31*w]):
            # axle, joint transform, wheel radius and tread contact all legacy
            # locations. Hub disk shares actual belt support.
            m.tube("Wheel hub",(x-s*w*.10,w*.17,z),(x+s*w*.13,w*.17,z),w*.11,"steel",segments=round_seg)
            m.tube("Inset hub cap",(x+s*w*.131,w*.17,z),(x+s*w*.15,w*.17,z),w*.065,"coated",segments=round_seg)
            j=m.node(f"WheelSpin_{s}_{k}",(x+s*w*.150,w*.17,z))
            # Three separated rigid spokes, each sharing the cap seat.
            # A single central insert masks no faces exactly, and rotates with
            # the axle. Their x extents do not exceed legacy spoke envelope.
            if lod==0:
                for a in (0,2*PI/3,4*PI/3):
                    m.box("Spoke inset",(s*w*.007,.038*w*math.cos(a),.038*w*math.sin(a)),(w*.018,w*.035,w*.012),"steel",j,b=w*.003,rot=quat((1,0,0),a))
            elif lod==1:
                for a in (0,PI):
                    m.box("Spoke inset",(s*w*.007,.034*w*math.cos(a),0),(w*.018,w*.044,w*.021),"steel",j,b=w*.003,rot=quat((1,0,0),a))
            else:
                m.box("Axle indicator",(s*w*.007,0,0),(w*.018,w*.07,w*.024),"steel",j,b=w*.004)
        for z in ([-.34,-.204,-.068,.068,.204,.34] if lod==0 else [-.34,-.17,0,.17,.34] if lod==1 else [-.31,0,.31]):
            # Contact floor remains legacy y=.013 exactly; attach into belt.
            m.box("Track contact shoe",(x,w*.045,z*w),(w*.235,w*.064,w*(.12 if lod==0 else .16)),"industrial_frame",b=w*.014)
        if lod==0:
            for z in (-.30,-.10,.10,.30):
                m.box("Raised top tread",(x,w*.309,z*w),(w*.235,w*.038,w*.14),"industrial_frame",b=w*.010)
        rounded_box(m,"Front beam bracket",(s*w*.28,w*.29,-w*.44),(w*.11,w*.26,w*.24),"steel",b=w*.025,seg=seg)

    rounded_box(m,"Load beam",(0,w*.29,-w*.53),(w*.86,w*.13,w*.13),"steel",b=w*.025,seg=seg)
    count=3 if wide else 1
    for i in range(count):
        x=w*((i+.5)/count-.5)*.8
        m.box("Gimbal fork left",(x-w*.09,w*.22,-w*.58),(w*.06,w*.23,w*.17),"industrial_frame",b=w*.018)
        m.box("Gimbal fork right",(x+w*.09,w*.22,-w*.58),(w*.06,w*.23,w*.17),"industrial_frame",b=w*.018)
        p=m.node("NozzlePivot" if i==0 else f"NozzlePivot_{i+1}",(x,w*.24,-w*.63))
        m.tube("Axle",(-w*.115,0,0),(w*.115,0,0),w*.036,"steel",p,segments=round_seg)
        # The old rectangular module touched the inward fork limit; this
        # narrower body is fully between the actual forks at every X rotation.
        rounded_box(m,"Heat module",(0,0,-w*.075),(w*.106,w*.13,w*.17),"orange",p,b=w*.025,seg=seg)
        m.tube("Fictional glow outlet",(0,0,-w*.15),(0,0,-w*.22),w*.055,"steel",p,inner=w*.036,segments=round_seg)
        m.tube("Module top collar",(0,w*.066,-w*.075),(0,w*.094,-w*.075),w*.026,"steel",p,segments=round_seg)
        m.node("Nozzle" if i==0 else f"Nozzle_{i+1}",(0,0,-w*.23),p)
        # Closed hardline to the fixed rear of the fork. Transfer through the
        # visible axle is abstract sci-fi utility. No visual cable crosses
        # the moving module's swept space.
        if lod<2:
            for side in (-1,1):
                m.tube("Fork protection collar",(x+side*w*.064,w*.24,-w*.63),(x+side*w*.121,w*.24,-w*.63),w*.055,"coated",segments=round_seg,inner=w*.037)
        if lod==0:
            a=(x+w*.09,w*.356,-w*.47);b=(x+w*.09,w*.33,-w*.55)
            m.tube("Protected fixed sleeve",a,b,w*.016,"rubber",segments=12)

    # Panels are seated flush over the same legacy hull plane. The signal
    # node transforms (including both front and rear) are byte-value stable.
    for side in (-1,1):
        hull_z=.04+side*length*.75*.5
        rounded_box(m,"Status panel mounting saddle",(0,w*.50,hull_z-side*w*.024),(w*.358,w*.128,w*.090),"industrial_shell",b=w*.019,seg=seg)
        rounded_box(m,"Status recess",(0,w*.50,hull_z+side*w*.018),(w*.34,w*.12,w*.05),"black",b=w*.012,seg=seg)
        for i in range(3):
            m.box(f"Status signal_{i}",((i-1)*w*.086,w*.50,hull_z+side*w*.048),(w*.052,w*.072,w*.018),"amber",b=w*.005)
        # Integral corner identification pads (muted, no false light).
        if lod<2:
            for x in (-.245,.245):
                m.box("Station identification tab",(x*w,w*.43,hull_z+side*w*.009),(w*.047,w*.049,w*.018),"apricot",b=w*.006)
    if wide and lod<2:
        for s in (-1,1):
            # Two molded hard-wearing saddle bands across the top hatch;
            # keep inside the maximum height by a shallow material partition
            # seated on the hollow panel edge instead of stacking above it.
            rounded_box(m,"Wide worker hatch side protector",(s*w*.245,w*.571,.07),(w*.041,w*.037,w*.32),"apricot",b=w*.011,seg=seg)

    m.node("Joint_Signal",(0,w*.62,0));m.node("Effect",(0,w*.06,-w*.71))
    return m

def write_glb(path,m):
    doc={"asset":{"version":"2.0","generator":"Eisplanet Cozy infrastructure originals"},
         "scene":0,"scenes":[{"name":m.name,"nodes":m.roots}],"nodes":m.nodes,"meshes":m.meshes,
         "materials":m.materials,"buffers":[{"byteLength":len(m.blob)}],
         "bufferViews":m.views,"accessors":m.acc}
    if m.animations:doc["animations"]=m.animations
    if m.skins:doc["skins"]=m.skins
    raw_write(path,doc,bytearray(m.blob))

def raw_write(path,doc,bin):
    bin.extend(bytes(-len(bin)%4));doc["buffers"][0]["byteLength"]=len(bin)
    js=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode();js+=b" "*(-len(js)%4)
    path.write_bytes(struct.pack("<4sII",b"glTF",2,28+len(js)+len(bin))+struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(bin),b"BIN\0")+bin)

def read_glb(path):
    raw=Path(path).read_bytes();n=struct.unpack_from("<I",raw,12)[0]
    return json.loads(raw[20:20+n]),bytearray(raw[28+n:])

# Reuse actual E151 project UV material binder, then embed the already-shipped
# atlas PNGs. No third-party textures, no edits to the source atlas.
def trim_robot(path,m,stem,temp):
    intermediate=temp/"bots"/(stem+".glb");intermediate.parent.mkdir(exist_ok=True)
    write_glb(intermediate,m)
    finish=runpy.run_path(str(ROOT/"assets/materials/trims/tech/finish.py"))
    changed=finish["process"](intermediate)
    assert changed>=3,("trim binding",changed)
    doc,blob=read_glb(intermediate)
    colors={"E151_Enamel":[.92,.86,.72,1.],
            "E151_ExteriorPanel":[.40,.63,.48,1.],
            "E154_SootExterior_tech":[.86,.48,.26,1.],
            "E151_OpticalRing_Warm":[.75,.49,.22,1.],
            "E154_HeatFinish":[.57,.58,.49,1.]}
    for mat in doc["materials"]:
        if mat["name"] in colors:
            mat["pbrMetallicRoughness"]["baseColorFactor"]=colors[mat["name"]]
    for img in doc.get("images",[]):
        f=(intermediate.parent/img.pop("uri")).resolve()
        b=f.read_bytes();blob.extend(bytes(-len(blob)%4))
        idx=len(doc["bufferViews"])
        doc["bufferViews"].append({"buffer":0,"byteOffset":len(blob),"byteLength":len(b)})
        blob.extend(b);img.update(bufferView=idx,mimeType="image/png")
    raw_write(path,doc,blob)

class CozyHelper(CozyModel):
    # Source E41/E46 rig preserved rather than destructively rebuilding
    # skinned hands. Slightly more fitted shoulder/knee pads and curved panel.
    def box(self,name,p,size,mat,parent=None,b=.04,rot=ma.IDENT):
        if name=="Chest equipment":
            return rounded_box(self,name,p,(.346,.252,.088),"coated",parent,b=.036,seg=5)
        if name=="Backpack shell":
            return rounded_box(self,name,p,size,"coated",parent,b=.054,seg=5)
        if name=="Backpack inset panel":
            return rounded_box(self,name,p,(.25,.31,.043),"canvas",parent,b=.025,seg=4)
        if name=="Team chest strip":
            return rounded_box(self,name,p,(.235,.06,.022),"apricot",parent,b=.012,seg=3)
        if name=="Helmet rear identification stripe":
            return super().box(name,p,size,"apricot",parent,b,rot)
        if name=="Harness":
            mat="rubber"
        return super().box(name,p,size,mat,parent,b,rot)
    def ell(self,name,p,radii,mat,parent=None,**kw):
        if name=="Shoulder pad":
            radii=(.133,.145,.143);mat="teal"
            # Split the upper textile edge into a material border on the same
            # surface: no decal floating across the sleeve or duplicate faces.
            n,k=20,10;face_groups={"teal":[], "sage":[]}
            rx,ry,rz=radii
            def point(a,b):return (rx*math.sin(b)*math.cos(a),ry*math.sin(a),-rz*math.cos(b)*math.cos(a))
            for j in range(k):
                a=-PI/2+PI*j/k;aa=-PI/2+PI*(j+1)/k
                for i in range(n):
                    b=-PI+2*PI*i/n;bb=-PI+2*PI*(i+1)/n
                    face=[point(a,b),point(a,bb),point(aa,bb),point(aa,b)]
                    q=mul(add(add(face[0],face[1]),add(face[2],face[3])),.25)
                    if dot(cross(sub(face[1],face[0]),sub(face[2],face[0])),q)<0:face.reverse()
                    face_groups["sage" if j in (7,8) else "teal"].append(face)
            result=self.shape(name,face_groups["teal"],"teal",parent,p)
            self.shape("Shoulder textile border",face_groups["sage"],"sage",parent,p)
            return result
        elif name=="Knee reinforcement":
            radii=(.118,.120,.102);mat="teal"
            kw.update(n=16,m=8)
        elif name=="Insulated pelvis":
            mat="slate"
        return super().ell(name,p,radii,mat,parent,**kw)
    def export(self,folder,stem):
        # Never call legacy exporter; original runtime files remain untouched.
        write_glb(OUT/"helper_lod0.glb",self)
    def preview(self,*args,**kwargs):
        # Independent reopened-GLB renderer in review.py handles all views.
        pass

def main():
    # temp is below the scoped output folder, automatically cleaned after use.
    with tempfile.TemporaryDirectory(prefix="_build_",dir=OUT) as dest:
        for stem,wide in (("kleiner_roboter",False),("grosser_roboter",True)):
            for lod in range(3):
                m=make_robot(stem,wide,lod)
                trim_robot(OUT/f"{stem}_lod{lod}.glb",m,stem,Path(dest))
    old=ma.Model
    ma.Model=CozyHelper
    try: ma.astronaut("helper","teal",True,folder="bots",driver=True)
    finally: ma.Model=old
    print("Exported six robot LODs and one intact seated helper rig.")
if __name__=="__main__":main()
