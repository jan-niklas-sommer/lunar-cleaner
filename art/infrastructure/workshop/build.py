"""Original E129 workshop candidates, only Python stdlib + repository model_art.
Coordinates from measured exported TOML, never mirror an assembly via negative scale.
Run from repo root: python -B art/infrastructure/workshop/build.py
"""
from pathlib import Path
import math, json, struct, hashlib, sys, tomllib
from collections import defaultdict, Counter
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma

PAL={
 "deep_teal":((.055,.23,.23),.22,.58),
 "petrol":((.12,.34,.33),.17,.54),
 "mint":((.25,.46,.43),.12,.72),
 "mint_light":((.31,.53,.49),.12,.70),
 "deck":((.18,.34,.33),.20,.72),
 "deck_light":((.22,.40,.38),.18,.68),
 "ivory":((.76,.69,.52),.06,.68),
 "cream":((.84,.77,.61),.06,.66),
 "apricot":((.80,.29,.10),.12,.53),
 "hardware":((.09,.13,.14),.48,.61),
 "steel":((.33,.41,.42),.55,.47),
 "light":((.94,.76,.47),.02,.37),
 "window":((.10,.25,.32),.34,.27),
 "collider":((.0,.0,.0),.0,1.0),
}
ma.PAL.update(PAL)
TOML=REPO/"docs/abnahme/E129-E130-station-authoring.toml"
M=ma.Model
def xyz(p):return tuple(float(v) for v in p)
def mid(a,b):return tuple((a[i]+b[i])*.5 for i in range(3))
def size(a,b):return tuple(b[i]-a[i] for i in range(3))
def cross(a,b):return ma.cross(a,b)
def sub(a,b):return ma.sub(a,b)
def dot(a,b):return ma.dot(a,b)
# Eight contractual corners listed x-z-y; make a genuinely closed outward manifold.
def closed_faces(corners):
    ctr=tuple(sum(p[i] for p in corners)/8 for i in range(3))
    F=[]
    for inds in [(0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3)]:
        pts=[corners[i] for i in inds]
        n=cross(sub(pts[1],pts[0]),sub(pts[2],pts[0]))
        if dot(n,sub(pts[0],ctr))<0:pts.reverse()
        F.append(tuple(pts))
    return F
def boxbounds(m,name,lo,hi,mat,parent=None,b=.035):
    return m.box(name,mid(lo,hi),size(lo,hi),mat,parent,b=b)
def fcoord(s,x):return x*s

def export(m,p):
    doc={"asset":{"version":"2.0","generator":"Eisplanet original Cozy Workshop art / measured E129 contract"},
      "scene":0,"scenes":[{"name":p.stem,"nodes":m.roots}],"nodes":m.nodes,"meshes":m.meshes,
      "materials":m.materials,"buffers":[{"byteLength":len(m.blob)}],
      "bufferViews":m.views,"accessors":m.acc}
    if m.animations:doc["animations"]=m.animations
    for mat in doc["materials"]:
        if mat["name"]=="collider":
            # Runtime hides these named COL_ nodes after measurements. Alpha=0 also means
            # neutral visual previews do not show/double-draw exact collider walls.
            mat["pbrMetallicRoughness"]["baseColorFactor"]=[0.,0.,0.,0.]
            mat["alphaMode"]="BLEND"
        if mat["name"]=="light":mat["emissiveFactor"]=[.55,.39,.18]
    js=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode()
    js+=b" "*((-len(js))%4);data=bytes(m.blob)+b"\0"*((-len(m.blob))%4)
    p.write_bytes(struct.pack("<4sII",b"glTF",2,12+8+len(js)+8+len(data))+
      struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(data),b"BIN\0")+data)

def animate(m,name,node,path,times,values):
    def acc(vals,kind,count):
        while len(m.blob)%4:m.blob.append(0)
        start=len(m.blob);m.blob.extend(struct.pack("<"+"f"*len(vals),*vals))
        i=len(m.views);m.views.append({"buffer":0,"byteOffset":start,"byteLength":len(m.blob)-start})
        j=len(m.acc);a={"bufferView":i,"componentType":5126,"count":count,"type":kind}
        if kind=="SCALAR":a.update(min=[min(vals)],max=[max(vals)])
        m.acc.append(a);return j
    a=acc(times,"SCALAR",len(times));b=acc([v for p in values for v in p],"VEC3" if path=="translation" else "VEC4",len(values))
    m.animations.append({"name":name,"samplers":[{"input":a,"output":b,"interpolation":"LINEAR"}],"channels":[{"sampler":0,"target":{"node":node,"path":path}}]})

# A slab with single, continuous top surface; colours assigned to actual adjacent
# top facets (no raised markings or overlay planes). No visible decorative props in lanes.
def surface_slab(m,name,x0,x1,z0,z1,top,thick,parent,bands=None,rows=None,base="petrol",edge="deep_teal",omit=()):
    X=sorted(set([x0,x1]+([x for x in bands if x0<x<x1] if bands else [])))
    Z=sorted(set([z0,z1]+([z for z in rows if z0<z<z1] if rows else [])))
    allfaces=defaultdict(list)
    for i,(l,r) in enumerate(zip(X,X[1:])):
        for j,(f,b) in enumerate(zip(Z,Z[1:])):
            # Warm lane stripes: narrow x bands, spaced transverse service bands.
            dx=r-l;dz=b-f
            mat="apricot" if dx<.18 else ("mint_light" if dz<.12 else (base if (i+j)%3!=1 else "deck_light" if base=="deck" else base))
            allfaces[mat].append([(l,top(f),f),(l,top(b),b),(r,top(b),b),(r,top(f),f)])
    c=[(x,top(z)-thick if low else top(z),z) for x in (x0,x1) for z in (z0,z1) for low in (True,False)]
    for face in closed_faces(c):
        if all(abs(p[1]-top(p[2]))<1e-8 for p in face):continue
        if ("zmin" in omit and all(abs(p[2]-z0)<1e-8 for p in face)) or ("zmax" in omit and all(abs(p[2]-z1)<1e-8 for p in face)):continue
        allfaces[edge].append(face)
    for mat,faces in sorted(allfaces.items()):
        m.shape(name+"_"+mat,faces,mat,parent)

def pit_floor(m,lx,lz,hole,root):
    # Actual floor has two circular pass-throughs, not an overlapping full plate.
    x0,x1,z0,z1=hole
    centers=[lx-1.4,lx+1.4]
    xs=[x0,centers[0]-.24,centers[0]+.24,centers[1]-.24,centers[1]+.24,x1]
    zs=[z0,lz-.24,lz+.24,z1]
    low,high=2.475,2.545;faces=[];inside=.135
    for l,r in zip(xs,xs[1:]):
        for f,b in zip(zs,zs[1:]):
            x=(l+r)/2;z=(f+b)/2
            if any(abs(x-c)<.00001 for c in centers) and abs(z-lz)<.00001:
                for i in range(16):
                    ss=[]
                    for k in (i,i+1):
                        ang=2*math.pi*k/16;u,w=math.cos(ang),math.sin(ang)
                        t=.24/max(abs(u),abs(w))
                        ss.append(((x+u*t,z+w*t),(x+inside*u,z+inside*w)))
                    (o0,i0),(o1,i1)=ss
                    def P(p,y):return (p[0],y,p[1])
                    faces.extend([[P(o0,high),P(i0,high),P(i1,high),P(o1,high)],
                                  [P(o0,low),P(o1,low),P(i1,low),P(i0,low)],
                                  [P(i0,high),P(i0,low),P(i1,low),P(i1,high)]])
            else:
                faces.extend([[(l,high,f),(l,high,b),(r,high,b),(r,high,f)],
                              [(r,low,f),(r,low,b),(l,low,b),(l,low,f)]])
    faces.extend([[(x0,low,z0),(x0,low,z1),(x0,high,z1),(x0,high,z0)],
                  [(x1,high,z0),(x1,high,z1),(x1,low,z1),(x1,low,z0)],
                  [(x0,high,z0),(x1,high,z0),(x1,low,z0),(x0,low,z0)],
                  [(x0,low,z1),(x1,low,z1),(x1,high,z1),(x0,high,z1)]])
    m.shape("Lift_access_floor_with_real_pass_throughs",faces,"hardware",root)

def plaque(m,cx,root,z=6.977,y=9.18):
    # Small mounted enamel service plate, with actual readable raised W01 strokes.
    # All parts above normal path headroom, inside front edge z=7.0.
    m.box("Workshop_identifier_backplate",(cx,y,z-.013),(1.54,.26,.023),"deep_teal",root,b=.011)
    m.box("Workshop_identifier_ivory",(cx,y,z),(1.46,.22,.022),"ivory",root,b=.009)
    # single-line lettering sized for close inspection (actual painted-looking relief)
    glyphs=[[(0,.11),(.035,-.08),(.09,.04),(.145,-.08),(.18,.11)],
            [(.02,-.08),(.02,.11),(.16,.11),(.16,-.08),(.02,-.08)],
            [(.025,.055),(.09,.11),(.09,-.08),(.16,-.08)]]
    for j,g in enumerate(glyphs):
        xx=cx-.33+j*.23
        for i,((u,v),(uu,vv)) in enumerate(zip(g,g[1:])):
            m.tube(f"Identifier_glyph_{j}_{i}",(xx+u,y+v*.78,z+.012),(xx+uu,y+vv*.78,z+.012),.009,"deep_teal",root,segments=8)
    for i,xx in enumerate((cx-.60,cx+.60)):
        m.tube(f"Identifier_warm_engraving_{i}",(xx,y,z+.012),(xx+.07,y,z+.012),.012,"apricot",root,segments=8)

def build(a,level):
    name=Path(a["asset_path"]).stem
    m=M(name);root=m.node("WorkshopAssembly")
    # Preserve exact marker/collider/animation structure across LOD. At distance,
    # flatten tiny decorative chamfers rather than remove visible large panels.
    raw_box=m.box
    def lod_box(name,p,size,mat,parent=None,b=.04,rot=ma.IDENT):
        if level==2:b=0.0
        elif level==1 and name.startswith(("Roof_cassette","Column_","Roof_long_edge","Roof_short_edge","Door_insulated_section","Workbench_drawer","Workbench_inset_surface")):b=0.0
        return raw_box(name,p,size,mat,parent,b=b,rot=rot)
    m.box=lod_box
    A={k:xyz(v) for k,v in a["marker_translations_xyz_m"].items()}
    # Exact measured marker empties, including WorkshopRoot, all static + zone witnesses.
    for k,p in sorted(A.items()):m.node(k,p,root)
    for c in a["colliders"]:
        m.shape(c["name"],closed_faces([xyz(p) for p in c["corners_xyz_m"]]),"collider",root)
    C={c["name"]:c for c in a["colliders"]}
    bounds=lambda k:(xyz(C[k]["bounds"]["min_xyz_m"]),xyz(C[k]["bounds"]["max_xyz_m"]))
    dl,dh=bounds("COL_Deck");rl,rh=bounds("COL_Roof")
    x0,x1=dl[0],dh[0];z0,z1=dl[2],dh[2];y=dh[1];cx=(x0+x1)/2
    lx,ly,lz=A["Lift_Base"];lift_w=4.8;lift_length=4.8
    # Cut the visible deck into four adjoining spans around the flush lift plate.
    # Lift perimeter gap is 35mm. The pit base is recessed under the authentic skin.
    gap=.035;hole=(lx-lift_w/2-gap,lx+lift_w/2+gap,lz-lift_length/2-gap,lz+lift_length/2+gap)
    hx0,hx1,hz0,hz1=hole
    bands=[]
    for p in [A["Lift_Base"],A["Parking_0"],A["Parking_1"]]:
        for xx in (p[0]-2.65,p[0]+2.65):
            bands.extend([xx-.052,xx+.052])
    rows=[-5.8,-5.7,-.02,.08,4.9,5.0]
    for i,(l,r,f,b) in enumerate([(x0,x1,z0,hz0),(x0,x1,hz1,z1),(x0,hx0,hz0,hz1),(hx1,x1,hz0,hz1)]):
        surface_slab(m,f"Deck_span_{i:02}",l,r,f,b,lambda z:y,.25,root,bands,rows,"deck","deep_teal",omit=("zmax",) if i==0 else ("zmin","zmax"))
    m.shape("Lift_pit_wall_rear", [[(hx0,y-.25,hz0),(hx0,y,hz0),(hx1,y,hz0),(hx1,y-.25,hz0)]], "deep_teal",root)
    m.shape("Lift_pit_wall_front", [[(hx1,y-.25,hz1),(hx1,y,hz1),(hx0,y,hz1),(hx0,y-.25,hz1)]], "deep_teal",root)
    pit_floor(m,lx,lz,hole,root)
    # A true sloping ramp, not an AABB slab. Every stripe belongs to original top facets.
    ramp=C["COL_Ramp"];rmin,rmax=bounds("COL_Ramp");slope,intercept,thick=ramp["ramp_slope_intercept_thickness"]
    ramp_bands=[]
    lane=(x1-x0)/3
    for xx in (x0+.38,x0+lane,x0+2*lane,x1-.38):
        ramp_bands.extend([xx-.06,xx+.06])
    ramp_rows=[]
    for zz in range(8,23,2 if level<2 else 4):ramp_rows.extend([zz,zz+.09])
    surface_slab(m,"Ramp_treads",x0,x1,rmin[2],rmax[2],lambda z:slope*z+intercept,thick,root,ramp_bands,ramp_rows,"deck","deep_teal",omit=("zmin",))
    # Roof true section and load path. Keep lower structural beams above the lift envelope.
    rooflo,roofhi=rl[1],rh[1]
    m.box("Roof_underside",(cx,rooflo+.044,0),(x1-x0,.088,z1-z0),"deep_teal",root,b=.027)
    # Individually formed upper roof cassettes with real seams. Centered cool-tint
    # skylight-like service cassettes are solid insulated panels, not fake glass.
    # Four subtle edge accents repeat the station's warm fieldbook enamel style.
    xx=[x0+.26,x0+.43]+[x0+.43+(x1-x0-.86)*j/6 for j in range(1,6)]+[x1-.43,x1-.26]
    zz=[z0+.26,-4.25,-1.58,1.58,4.25,z1-.26]
    for i,(l,r) in enumerate(zip(xx,xx[1:])):
        for j,(f,b) in enumerate(zip(zz,zz[1:])):
            narrow=(r-l)<.2;center=(i in (2,3,4,5) and j==2)
            mat="apricot" if narrow and j in (0,4) else "petrol" if narrow else "window" if center else "cream" if (i+j)%3 else "ivory"
            seam=.013 if narrow else .022
            m.box(f"Roof_cassette_{i}_{j}",((l+r)/2,rooflo+.146,(f+b)/2),(r-l-seam,.108,b-f-.022),mat,root,b=.023 if level<2 else .009)
    for i,xx in enumerate((x0+.13,x1-.13)):
        m.box(f"Roof_short_edge_fascia_{i}",(xx,rooflo+.146,0),(.252,.108,z1-z0),"petrol",root,b=.023)
    for i,zz in enumerate((z0+.13,z1-.13)):
        m.box(f"Roof_long_edge_fascia_{i}",(cx,rooflo+.146,zz),(x1-x0-.52,.108,.252),"petrol",root,b=.023)
    # Major perimeter colours remain stable across LOD. LOD0 has small fitted
    # hardware on roof seams. Tops stay <= measured roof.max.Y.
    if level<2:
        for i,xx in enumerate((x0+.36,x1-.36)):
            for j,zz in enumerate((-5.4,-3.3,-1.1,1.1,3.3,5.4) if level==0 else (-5.4,0.,5.4)):
                # Capped screws deliberately use recessed seam instead of overlay faces.
                m.tube(f"Roof_edge_fastener_{i}_{j}",(xx,rooflo+.179,zz),(xx,rooflo+.198,zz),.029,"steel",root,segments=10 if level==0 else 6)
    # Actual four columns from precise corner foundations. Foot collars stay in exact footprint.
    for i in range(4):
        lo,hi=bounds(f"COL_Post_{i}");p=A[f"Post_Foot_{i}"];q=A[f"Post_Top_{i}"]
        # Glazed post collars are real segments sharing the measured column
        # footprint, with 4 mm mating seams instead of overlapping geometry.
        ys=[lo[1],lo[1]+.22,y-.30,y-.08,hi[1]-.26,hi[1]]
        colors=["hardware","deep_teal","apricot","deep_teal","petrol"]
        for j,(ya,yb) in enumerate(zip(ys,ys[1:])):
            m.box(f"Column_{i}_segment_{j}",(p[0],(ya+yb)/2,p[2]),(.30,yb-ya-.004,.30),colors[j],root,b=.019)
        if level==0:
            # Small recessed service fasteners at column collars. Mounted bolts within
            # column envelope; slightly visible on bevel corners, none in a traffic path.
            for j in range(2):
                m.tube(f"Post_{i}_bolt_{j}",(p[0]-.143,hi[1]-.26+j*.10,p[2]-.10),(p[0]-.146,hi[1]-.26+j*.10,p[2]-.10),.020,"steel",root,segments=8)
    # Sub-deck edge beams form continuous load paths beneath the deck plate.
    # Do not place structural props in the open underdeck route or on external join.
    for zz in (-6.35,6.35):
        m.box("Deck_perimeter_beam_"+str(zz),(cx,y-.36,zz),(x1-x0-.58,.19,.30),"deep_teal",root,b=.025)
    for xx in (A["Post_Foot_0"][0],A["Post_Foot_2"][0]):
        m.box("Deck_end_beam_"+str(xx),(xx,y-.36,0),(.30,.19,12.7),"deep_teal",root,b=.025)
    # Rear girder over the rear post pair. Front beam is shifted to z>6.83,
    # physically beyond the complete open/close sweep; end bearing caps at y>9.33
    # connect it to real columns without entering the door's articulated volume.
    m.box("Roof_span_girder_rear",(cx,rooflo-.110,-6.35),(abs(A["Post_Foot_2"][0]-A["Post_Foot_0"][0]),.21,.26),"deep_teal",root,b=.025)
    m.box("Roof_span_girder_front",(cx,rooflo-.153,6.91),(x1-x0-.57,.30,.15),"petrol",root,b=.019)
    for i,xx in enumerate((A["Post_Foot_0"][0],A["Post_Foot_2"][0])):
        m.box(f"Roof_cantilever_cap_{i}",(xx,rooflo-.020,6.61),(.27,.036,.72),"steel",root,b=.010)
        m.box(f"Roof_side_girder_{i}",(xx,rooflo-.115,0),(.22,.22,12.42),"deep_teal",root,b=.023)
    # Integrated identifier fixed to front beam. Body and graphic remain within
    # 7-m roof edge and above travel. Select a warm accent around station identity.
    plaque(m,cx,root)
    for i,xx in enumerate((cx-2.0,cx+2.0)):
        m.box(f"Portal_status_socket_{i}",(xx,9.183,6.982),(.23,.18,.026),"hardware",root,b=.010)
        m.box(f"Portal_status_lens_{i}",(xx,9.183,6.993),(.15,.082,.012),"light",root,b=.005)
    # Visible reinforcement under the deck attaches to the column and main beam,
    # kept above 2.12m along post edges; no floor prop in walk/drive routes.
    for i in range(4):
        p=A[f"Post_Foot_{i}"];d=1 if p[0]<cx else -1
        m.tube(f"Deck_knee_brace_{i}",(p[0],y-.65,p[2]),(p[0]+d*.48,y-.36,p[2]),.072,"petrol",root,segments=12 if level==0 else 8)
    # A safe girder across rear width, clear of max lift vehicle roof height.
    # Roof lights recessed above the 9.025m measured LiftTravel ceiling.
    for j,p in enumerate([A["Lift_Base"],A["Parking_0"],A["Parking_1"]]):
        xx=p[0]
        m.box(f"Recessed_lamp_{j}_housing",(xx,rooflo-.061,-4.15),(2.2,.12,.32),"deep_teal",root,b=.035)
        m.box(f"Recessed_lamp_{j}_lens",(xx,rooflo-.125,-4.15),(1.96,.025,.22),"light",root,b=.011)
    # Lift deck plate's top surface is exactly flush at rest, colored inset lanes.
    joint=m.node("Joint_Lift",A["Lift_Base"],root)
    surface_slab(m,"Lift_platform",-lift_w/2,lift_w/2,-lift_length/2,lift_length/2,lambda z:0.,.20,joint,[-1.85,-1.73,1.73,1.85],[-1.5,-1.4,1.4,1.5],"mint","deep_teal")
    # Two real nested hydraulic posts. Fixed hollow sleeves and moving rods have a
    # radial clearance; rod stays engaged by >10cm even at exported maximum rise.
    for i,dx in enumerate((-1.4,1.4)):
        x=lx+dx
        m.box(f"Lift_foot_{i}",(x,.06,lz),(.54,.18,.54),"hardware",root,b=.035)
        m.tube(f"Lift_sleeve_{i}",(x,.14,lz),(x,2.38,lz),.18,"steel",root,inner=.124,segments=20 if level==0 else 12 if level==1 else 8)
        m.tube(f"Lift_piston_{i}",(dx,-1.85,0),(dx,-.20,0),.107,"steel",joint,segments=20 if level==0 else 12 if level==1 else 8)
    animate(m,"Lift_service_cycle",joint,"translation",[0.,1.5,3.,4.5,6.],[A["Lift_Base"],A["Lift_Base"],A["Lift_Max"],A["Lift_Max"],A["Lift_Base"]])
    # Garage leaf. Three connected panel runs form a lightweight stiffened canopy.
    # Open leaf sits entirely inboard of the travel envelope. The measured marker
    # Door_Upper remains exact; actual hinge axis is inboard 0.32m, so the open
    # mesh never overlaps the entrance. During lowering it swings into door plane.
    px,_,pz=A["Door_Upper"];pivot=(px,9.245,pz-.32)
    door=m.node("Joint_GarageDoor",pivot,root)
    dzone=a["measured_zones"]["Zone_DoorTravel"];dw=dzone["max_xyz_m"][0]-dzone["min_xyz_m"][0]-.52
    # y +/- .075, z -6.36..-.015. Actual interlocking visual segments.
    length=6.36;nb=9 if level<2 else 5
    gap_z=.016
    for j in range(nb):
        zhi=-.014-j*length/nb;zlo=-.014-(j+1)*length/nb+gap_z
        m.box(f"Door_insulated_section_{j:02}",(0,0,(zhi+zlo)/2),(dw,.124,zhi-zlo),"ivory" if j not in (0,nb-1) else "petrol",door,b=.022)
        if level==0 and j%2==1:
            # Stiffener rib follows the leaf. Do not protrude into the roof.
            m.box(f"Door_interior_stiffener_{j:02}",(0,-.076,(zhi+zlo)/2),(dw-.16,.030,.08),"deep_teal",door,b=.011)
    # Continuous actual end frames keep all panel segments permanently attached.
    for dx in (-dw/2+.065,dw/2-.065):
        m.box("Door_perimeter_"+str(dx),(dx,-.01,-length/2-.007),(.115,.13,length),"petrol",door,b=.018)
    # Warm safety edge as real section, not texture overlay.
    m.box("Door_safety_edge",(0,-.004,-length-.019),(dw,.145,.065),"apricot",door,b=.026)
    # Bearing housings on existing columns are stationary; plate wings clear these.
    for j,x in enumerate((dzone["min_xyz_m"][0]-.07,dzone["max_xyz_m"][0]+.07)):
        m.box(f"Door_bearing_bracket_{j}",(x,pivot[1],pivot[2]),(.18,.22,.24),"steel",root,b=.025)
    for i,dx in enumerate((-dw/2+.065,dw/2-.065)):
        m.tube(f"Door_hinge_{i}",(dx-.051,0,0),(dx+.051,0,0),.030,"steel",door,segments=12 if level==0 else 8)
    # Steel axle ends continue from moving hinge sleeves to the fixed column housing.
    for i,s in enumerate((-1,1)):
        inner=px+s*(dw/2-.020);outer=px+s*(dw/2+.27)
        m.tube(f"Door_axle_{i}",(inner,pivot[1],pivot[2]),(outer,pivot[1],pivot[2]),.019,"hardware",root,segments=12 if level==0 else 8)
    animate(m,"Door_service_cycle",door,"rotation",[0.,1.5,3.,4.5,6.],[ma.IDENT,ma.IDENT,ma.quat((1,0,0),-math.pi/2),ma.quat((1,0,0),-math.pi/2),ma.IDENT])
    # Workbench exactly within its authoritative static solid envelope.
    bl,bh=bounds("COL_Workbench");wx=(bl[0]+bh[0])/2;wz=(bl[2]+bh[2])/2
    side=1 if A["Workbench"][0]>0 else -1
    inward=-side
    m.box("Workbench_toe_kick",(wx,bl[1]+.09,wz),(.75,.18,1.94),"hardware",root,b=.025)
    for i,zz in enumerate((wz-.49,wz+.49)):
        m.box(f"Workbench_cabinet_{i}",(wx,bl[1]+.50,zz),(.75,.77,.95),"petrol",root,b=.041)
        for j in range(3 if level==0 else 2 if level==1 else 1):
            yy=bl[1]+.25+j*.20
            m.box(f"Workbench_drawer_{i}_{j}",(wx+inward*.368,yy,zz),(.055,.175,.84),"ivory",root,b=.018)
            m.box(f"Workbench_pull_{i}_{j}",(wx+inward*.389,yy,zz),(.018,.035,.28),"hardware",root,b=.007)
    m.box("Workbench_worktop_base",(wx,bh[1]-.081,wz),(.80,.066,2.0),"cream",root,b=.022)
    for i,(f,b,mat) in enumerate([(-1.,-.58,"cream"),(-.58,.44,"hardware"),(.44,.80,"cream"),(.80,1.,"apricot")]):
        m.box(f"Workbench_inset_surface_{i}",(wx,bh[1]-.023,wz+(f+b)/2),(.79,.046,b-f-.007),mat,root,b=.009)
    return m

def main():
    data=tomllib.loads(TOML.read_text(encoding="utf-8"))
    models=[a for a in data["model_assets"] if "workshop_" in a["asset_path"]]
    for a in models:
        for i in range(3):
            m=build(a,i);dst=HERE/(Path(a["asset_path"]).stem+f"_lod{i}.glb")
            export(m,dst);print(dst.name,dst.stat().st_size,"nodes",len(m.nodes),"meshes",len(m.meshes))
if __name__=="__main__":main()
