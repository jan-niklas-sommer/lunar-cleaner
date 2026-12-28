"""Original E130 hangar expansion candidates. stdlib, exact measured authoring data only.

Run from repository root: python -B art/infrastructure/hangar/build.py
No active game files are changed. GLB neutral pose is the genuinely open layout.
All art is original; shared model_art is used only for mesh primitives.
"""
from pathlib import Path
import sys, struct, json, math, tomllib

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma

PAL={
 "cream":((.84,.77,.61),.06,.68), "ivory":((.76,.69,.52),.08,.72),
 "teal":((.12,.34,.33),.16,.65), "deep_teal":((.055,.23,.23),.24,.60),
 "hardware":((.09,.13,.14),.45,.46), "steel_satin":((.40,.48,.47),.62,.49),
 "apricot":((.80,.29,.10),.12,.64), "slat":((.25,.46,.43),.20,.68),
 "cool_glass":((.12,.26,.30),.14,.28), "lamp":((.91,.73,.43),.08,.45),
 "collider_hidden":((0.,0.,0.),0.,1.),
}
ma.PAL.update(PAL)
TOML=REPO/"docs/abnahme/E129-E130-station-authoring.toml"
LAYOUTS=[a for a in tomllib.loads(TOML.read_text(encoding="utf-8"))["model_assets"] if "hangar" in a["asset_path"]]

def midpoint(a,b): return tuple((x+y)*.5 for x,y in zip(a,b))
def ext(a,b): return tuple(y-x for x,y in zip(a,b))

def box_bounds(m,name,lo,hi,mat,parent,bevel=.035):
    assert all(a<b for a,b in zip(lo,hi)), (name,lo,hi)
    return m.box(name,midpoint(lo,hi),ext(lo,hi),mat,parent,b=bevel)

def exact_collider(m,shape,parent):
    # Contractual eight-corner order is x,z,y. Winding is explicitly outward.
    v=[tuple(v) for v in shape["corners_xyz_m"]]
    quads=((0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3))
    center=tuple(sum(p[i] for p in v)/8 for i in range(3))
    faces=[]
    for q in quads:
        row=tuple(v[i] for i in q)
        n=ma.cross(ma.sub(row[1],row[0]),ma.sub(row[2],row[0]))
        if ma.dot(n,ma.sub(midpoint(row[0],row[2]),center))<0: row=row[::-1]
        faces.append(row)
    return m.shape(shape["name"],faces,"collider_hidden",parent)

def raw_anim_accessor(m,values,kind):
    while len(m.blob)%4:m.blob.append(0)
    i=len(m.views); offset=len(m.blob)
    flat=list(values) if kind=="SCALAR" else [x for t in values for x in t]
    m.blob.extend(struct.pack("<"+"f"*len(flat),*flat))
    m.views.append({"buffer":0,"byteOffset":offset,"byteLength":len(m.blob)-offset})
    a={"bufferView":i,"componentType":5126,"count":len(values),"type":kind}
    if kind=="SCALAR":a.update(min=[min(values)],max=[max(values)])
    j=len(m.acc);m.acc.append(a);return j

def glyph(m,number,center,size,parent):
    # Original 7-bar numerals, not a font/texture. Raised badge front, distinct depth.
    x,y,z=center
    # local positions in sign plane: upper, mid, lower horizontals and four verticals.
    bits={"1":"bc","2":"abged","3":"abgcd"}[str(number)]
    w,h=size,.66*size
    segs={"a":(0,+h*.5,w*.66,.09*h),"g":(0,0,w*.66,.09*h),"d":(0,-h*.5,w*.66,.09*h),
          "f":(-w*.36,+h*.26,.08*w,h*.41),"b":(+w*.36,+h*.26,.08*w,h*.41),
          "e":(-w*.36,-h*.26,.08*w,h*.41),"c":(+w*.36,-h*.26,.08*w,h*.41)}
    for s in bits:
        dx,dy,sx,sy=segs[s]
        m.box(f"Badge_{number}_glyph_{s}",(x+dx,y+dy,z),(sx,sy,.015),"cream",parent,b=.004)

def build(a):
    stem=Path(a["asset_path"]).stem
    m=ma.Model(stem)
    marker=a["marker_translations_xyz_m"]
    assert tuple(marker["HangarRoot"])==(0,0,0)
    root=m.node("HangarRoot")
    for name,p in sorted(marker.items()):
        if name!="HangarRoot":m.node(name,tuple(p),root)
    for s in a["colliders"]: exact_collider(m,s,root)
    roof=a["colliders"][0]["bounds"]; lo,hi=roof["min_xyz_m"],roof["max_xyz_m"]
    lx,ly,lz=lo; hx,hy,hz=hi; y=ly
    cx,_,cz=midpoint(lo,hi)
    front=hz
    # Contract-matching roof skin: lower chassis and upper segmented roof cassette.
    # No beams beneath the measured clearance plane.
    box_bounds(m,"Continuous insulated lower roof skin",(lx,y,lz),(hx,y+.075,hz),"deep_teal",root,.022)
    # Tile the top by real bay location. Slight open seams expose the supported lower skin,
    # no doubled/coplanar broad surfaces. Rounded panel top flush with measured roof max.
    mobile=[b for b in a["hangar_lanes"] if "door_sweep" in b]
    centers=sorted([b["site_xyz_m"][0] for b in mobile])
    split=[lx]+[(p+q)*.5 for p,q in zip(centers,centers[1:])]+[hx]
    for i,(l,r) in enumerate(zip(split,split[1:])):
        for j in range(3):
            z0=lz+(hz-lz)*j/3;z1=lz+(hz-lz)*(j+1)/3
            # Contrasting service-edge strip around each panel, inside roof collider envelope.
            box_bounds(m,f"Insulated roof cassette {i+1}.{j+1}",(l+.014,y+.068,z0+.014),(r-.014,hy,z1-.014),
                       "ivory" if j==1 else "cream",root,.050)
            # Short raised weather seams and colored cap rails. This roof remains
            # authored to the exact measured primary slab. All weather details are
            # non-walkable presentation pieces above that slab (native gate pending).
            for k in range(2):
                at_z=z0+(z1-z0)*(.15+.70*k)
                m.box(f"Weather seam {i+1}.{j+1}.{k}",((l+r)*.5,hy+.018,at_z),
                      (r-l-.16,.055,.10),"teal" if j==1 else "steel_satin",root,b=.020)
            if j!=1:
                # Broad inset-colored maintenance/inspection hatch with framework, roof-top
                # only. Real rounded plate mounted on the existing weather cassette, no
                # fictional glass aperture or extra traversable roof.
                c=(l+r)*.5; zz=(z0+z1)*.5
                m.box(f"Inspection hatch bed {i+1}.{j}",(c,hy+.018,zz),
                      (min(3.60,(r-l)*.70),.060,1.30),"deep_teal",root,b=.023)
                m.box(f"Inspection hatch lid {i+1}.{j}",(c,hy+.074,zz),
                      (min(3.40,(r-l)*.65),.090,1.12),"cool_glass",root,b=.040)
                for sg in (-1,1):
                    m.box(f"Hatch hinge cap {i+1}.{j}.{sg}",(c+sg*min(1.40,(r-l)*.28),hy+.092,zz+.49),
                          (.20,.11,.21),"steel_satin",root,b=.032)
        # One low vent with seated, angled louvres per real bay; never mistaken for a gameplay module.
        c=(l+r)*.5
        m.box(f"Vent welded foot {i+1}",(c,hy+.046,cz-.75),(2.35,.105,.69),"deep_teal",root,b=.042)
        m.box(f"Vent cap {i+1}",(c,hy+.196,cz-.75),(2.15,.22,.59),"teal",root,b=.07)
        for k in range(7):
            m.box(f"Vent rib {i+1}.{k}",(c-.78+k*.26,hy+.317,cz-.75),(.080,.035,.40),"steel_satin",root,b=.013)
    # Continuous visual teal lip at both eaves, exact lower y clearance.
    for sg,z in ((-1,lz+.045),(1,hz-.045)):
        m.box(f"External capped fascia {sg}",(cx,y+.103,z),(hx-lx-.075,.205,.095),"deep_teal",root,b=.025)
        m.box(f"Warm weather pinstripe {sg}",(cx,y+.16,z+sg*.050),(hx-lx-.17,.048,.012),"apricot",root,b=.012)
    # Visible structural post surfaces equal exact measured members, with layered ends.
    # Anchor data is contract-only; no geometry on Zone/Bay/Exit empties.
    for i,s in enumerate(a["colliders"][1:]):
        p,q=s["bounds"]["min_xyz_m"],s["bounds"]["max_xyz_m"]
        x,fy,z=p;xx,ty,zz=q
        foot=fy+.20; neck=ty-.24
        box_bounds(m,f"Post {i+1} cast foot",(x,fy,z),(xx,foot,zz),"hardware",root,.022)
        box_bounds(m,f"Post {i+1} main support",(x+.014,foot-.012,z+.014),(xx-.014,neck+.012,zz-.014),
                   "deep_teal",root,.032)
        box_bounds(m,f"Post {i+1} collar",(x,neck,z),(xx,ty,zz),"teal",root,.026)
        # Accent protector jacket; width no wider than contractual support.
        box_bounds(m,f"Post {i+1} apricot protector",(x+.005,foot+.06,z+.005),
                   (xx-.005,foot+.32,zz-.005),"apricot",root,.020)
        # Small visible fastener heads at outside face; stay within contract x footprint, put
        # only on exterior z face, where mobile corridor x range excludes the post.
        sign=1 if z>cz else -1
        zface=zz if sign>0 else z
        m.tube(f"Post {i+1} flange bolt",(x+.15,fy+.11,zface-sign*.012),
               (x+.15,fy+.11,zface+sign*.012),.038,"steel_satin",root,segments=8)
    # Two rear storage berth weather awnings. No floor: runtime actual terrain is authoritative.
    # The upper decorative shelter projects from the existing supported roof edge; no new
    # unverified COL_ geometry. Keep every detail above the reserved 3.416m free envelope.
    for store in [b for b in a["hangar_lanes"] if "door_sweep" not in b]:
        b=store["berth"]; p,q=b["min_xyz_m"],b["max_xyz_m"]
        n=store["id"]
        x0,x1=p[0]-.10,q[0]+.10; z0,z1=p[2]-.10,lz+.008
        # inclined ribs run from existing roof edge to cantilever awning eave; stay within upper skin
        box_bounds(m,f"{n} cantilever beam low",(x0,y+.004,z0),(x1,y+.12,z1),"deep_teal",root,.035)
        box_bounds(m,f"{n} weather cover",(x0+.025,y+.105,z0+.025),(x1-.025,hy,z1-.010),"cream",root,.055)
        for xw in (x0+.15,x1-.15):
            m.box(f"{n} cantilever edge trim {xw:.2f}",(xw,hy+.023,(z0+z1)*.5),(.11,.055,z1-z0-.09),"teal",root,b=.023)
        # Actual cantilever stiffeners run onto the existing supported roof structure:
        # the eave legs are in the same measured high roof plane, not in parking rooms.
        for sg,xx in ((-1,x0+.16),(1,x1-.16)):
            m.box(f"{n} steel cantilever anchorage {sg}",(xx,y+.075,(z0+lz+.70)*.5),
                  (.19,.15,lz+.70-z0-.03),"deep_teal",root,b=.025)
        # Rear eave storage sign with original cabinet/battery pictogram, never a parked unit.
        xc=(x0+x1)*.5
        m.box(f"{n} badge seated",(xc,hy+.145,z0+.06),(1.60,.36,.19),"teal",root,b=.075)
        # Exterior rear face, icon is a warm outline and segmented center.
        for k in range(3):
            m.box(f"{n} badge storage cell {k}",(xc-.36+.36*k,hy+.145,z0-.043),(.24,.205,.026),
                  "cream",root,b=.026)
        m.box(f"{n} badge accent",(xc,hy+.06,z0-.056),(.85,.053,.025),"apricot",root,b=.015)
    # Actual telescopic segmented doors. Open pose: all six sections nested outside/above
    # roof edge with 6 unique guide depths, no visible mesh in any neutral door sweep.
    # Each slat slides independently, non-contact in z even when nested.
    # The closed state deliberately occupies DoorSweep, not traversal-ready.
    times=raw_anim_accessor(m,[0.,1.,2.,3.],"SCALAR")
    channels=[];samplers=[]
    for i,lane in enumerate(mobile,1):
        id=lane["id"]; j=next(j for j in a["moving_joints"] if j["name"]==f"Joint_Door_{id}")
        px,py,pz=j["recommended_pivot_xyz_m"]
        b=lane["door_sweep"]; b0,b1=b["min_xyz_m"],b["max_xyz_m"]
        x0,x1=b0[0],b1[0]; width=x1-x0
        # Fixed exterior jambs outside the measured x clear envelope. Their front
        # attachment is integrated with actual post/roof line, not in the flight room.
        for sg,xx in ((-1,x0-.095),(1,x1+.095)):
            # Actual three-piece C guide: backbone outboard of the slat edge, both
            # cheeks outside the full nested-depth range. No solid block through leaf.
            outside=xx+sg*.028
            m.box(f"{id} telescoping guide backbone {sg}",(outside,py*.5+.345,pz+.14),
                  (.096,py+.69,.32),"hardware",root,b=.016)
            for cheek_z in (pz-.017,pz+.299):
                m.box(f"{id} guide cheek {sg} {cheek_z:.3f}",(xx,py*.5+.345,cheek_z),
                      (.15,py+.69,.032),"steel_satin",root,b=.008)
            # Upper rail and exterior endcaps mount on the hood above the nested stack.
            m.box(f"{id} guide cap {sg}",(xx,py+.72,pz+.142),(.17,.12,.32),"teal",root,b=.025)
            m.box(f"{id} guide-to-roof seating lug {sg}",(xx,py+.15,pz-.145),(.245,.19,.25),
                  "teal",root,b=.032)
        # Header support exterior strip; support shoulders against roof, forward face above route.
        m.box(f"{id} header bearing",(px,py+.15,pz-.091),(width+.40,.25,.14),"deep_teal",root,b=.040)
        # six moving descendants; parent origin = original recommended upper marker.
        joint=m.node(j["name"],tuple(j["recommended_pivot_xyz_m"]),root)
        n=6; step=py/n; sh=step+.018
        for k in range(n):
            # physically different depth tracks, all positive z outside measured roof edge.
            z=.034+k*.043
            opened=.032+sh/2
            # Closed positions stack down without interpenetration (slats overlap only in Y
            # lip projection, but separate Z tracks); closed upper edge approx py+0.009.
            closed=-(k+.5)*step
            # Start guide header behind outermost top slat only, not over path.
            color="slat" if k==n-1 else ("cream" if k%2==0 else "ivory")
            slat=m.box(f"{id} nested door section {k+1}",(0,opened,z),(width+.12,sh,.034),
                       color,joint,b=.012)
            # Raised narrow lower lip on external front; max thickness still < next depth.
            # Avoid duplicate face/overlap: body detail on outside of most forward panel only.
            if k==n-1:
                m.box(f"{id} door bottom seal",(0,-sh/2+.033,.018),(width+.06,.057,.024),"hardware",slat,b=.009)
                m.box(f"{id} warm door stripe",(0,-sh/2+.115,.019),(width*.74,.055,.022),"apricot",slat,b=.009)
            # Main animation not runtime changed, demonstration of real sliding segments
            # (open at 0s, close at 1/2s, reopen at 3s).
            out=raw_anim_accessor(m,[(0,opened,z),(0,closed,z),(0,closed,z),(0,opened,z)],"VEC3")
            si=len(samplers);samplers.append({"input":times,"output":out,"interpolation":"LINEAR"})
            channels.append({"sampler":si,"target":{"node":slat,"path":"translation"}})
        # Approximate header box over the grounded guides. Neutral slat stack is visible below it.
        m.box(f"{id} upper weather hood",(px,py+.76,pz+.14),(width+.40,.25,.48),"cream",root,b=.070)
        m.box(f"{id} upper hood teal trim",(px,py+.80,pz+.393),(width+.18,.115,.035),"teal",root,b=.018)
        m.box(f"{id} fascia badge plate",(px,py+.99,pz+.28),(2.20,.52,.24),"deep_teal",root,b=.13)
        glyph(m,i,(px,py+.99,pz+.408),.58,root)
        # Easy-read independent badge identifier and activity pictogram. No invented live
        # status: these are static bay-type pictograms until runtime actually assigns status.
        if id=="Aircraft":
            for sg in (-1,1):
                m.box(f"{id} flight icon wing {sg}",(px+sg*.71,py+1.00,pz+.405),(.40,.078,.026),
                      "apricot",root,b=.025)
                m.box(f"{id} flight icon spine {sg}",(px+sg*.71,py+1.00,pz+.405),(.075,.22,.025),
                      "apricot",root,b=.020)
        else:
            for sg in (-1,1):
                center_x=px+sg*.71
                m.box(f"{id} machine icon face {sg}",(center_x,py+.99,pz+.405),(.37,.21,.023),
                      "apricot",root,b=.035)
                for sg2 in (-1,1):
                    m.box(f"{id} machine icon eye {sg} {sg2}",(center_x+sg2*.085,py+1.015,pz+.421),
                          (.061,.048,.019),"deep_teal",root,b=.012)
        # Recessed status lights on the bearing hood, not a runtime status simulation.
        for zsg in (-1,1):
            m.box(f"{id} exterior mounted lamp {zsg}",(px+zsg*(width*.5-.34),py+.71,pz+.389),
                  (.26,.125,.11),"hardware",root,b=.03)
            m.box(f"{id} warm lamp cap {zsg}",(px+zsg*(width*.5-.34),py+.71,pz+.449),
                  (.21,.085,.025),"lamp",root,b=.02)
    m.animations=[{"name":"Authoring_Door_Sweep_Open_Close_Open","samplers":samplers,"channels":channels}]
    # Actual geometry exported once, without original runtime files or active paths.
    # Collision witnesses remain loaded real closed meshes; alpha=0 to avoid preview overlay.
    m.materials[m.matids["collider_hidden"]]["pbrMetallicRoughness"]["baseColorFactor"]=[0.,0.,0.,0.]
    m.materials[m.matids["collider_hidden"]]["alphaMode"]="BLEND"
    doc={"asset":{"version":"2.0","generator":"Eisplanet Cozy hangar original authoring"},
         "scene":0,"scenes":[{"name":stem,"nodes":m.roots}],"nodes":m.nodes,"meshes":m.meshes,
         "materials":m.materials,"buffers":[{"byteLength":len(m.blob)}],
         "bufferViews":m.views,"accessors":m.acc,"animations":m.animations}
    raw=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode()
    raw+=b" "*((-len(raw))%4); data=bytes(m.blob)+b"\0"*((-len(m.blob))%4)
    dst=HERE/(stem+".glb")
    dst.write_bytes(struct.pack("<4sII",b"glTF",2,12+8+len(raw)+8+len(data))
                    +struct.pack("<I4s",len(raw),b"JSON")+raw+struct.pack("<I4s",len(data),b"BIN\0")+data)
    print(stem,len(m.nodes),"nodes",sum(len(t) for _,t,_ in m.primitives),"triangles",dst.stat().st_size,"B")

if __name__=="__main__":
    for a in LAYOUTS:build(a)
