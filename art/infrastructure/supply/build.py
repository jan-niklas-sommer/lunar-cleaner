"""Original isolated Cozy game-art supply candidates. Python standard library.
No active asset writes, no external art, no gameplay values.
"""
from pathlib import Path
import math, json, struct, sys
HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma
from model_art import Model,quat
ma.PAL.update({
    "cream": ((.76,.69,.52),.08,.67),
    "petrol": ((.067,.21,.205),.17,.69),
    "mist": ((.25,.43,.365),.14,.66),
    "peach": ((.76,.36,.15),.13,.53),
    "metal": ((.37,.43,.45),.48,.46),
    "graphite": ((.055,.084,.093),.12,.79),
    "screen": ((.011,.036,.045),.23,.38),
    "pv": ((.034,.105,.17),.25,.38),
    "pv2": ((.045,.14,.205),.25,.43),
    "jade": ((.18,.43,.32),.04,.78),
    "mineral": ((.32,.56,.42),.05,.82),
    "mineral_light": ((.47,.65,.51),.03,.82),
    "shale": ((.16,.27,.25),.01,.92),
    "frost": ((.52,.68,.59),.02,.87),
    "vent_mint": ((.19,.66,.48),.03,.62),
    "vent_cyan": ((.075,.56,.52),.06,.49),
    "vent_dark": ((.037,.18,.16),.03,.86),
})
N=(32,20,12)
def tube(m,name,a,b,r,mat,lod,inner=0,r2=None):
    return m.tube(name,a,b,r,mat,inner=inner,r2=r2,segments=N[lod])
def box(m,name,p,size,mat,b=.04,rot=ma.IDENT,parent=None):
    return m.box(name,p,size,mat,parent,b,rot)
def bolt(m,x,y,z,lod,r=.035):
    return m.tube("Countersunk captive fastener",(x,y-.012,z),(x,y+.009,z),r,"metal",segments=(12,8,6)[lod])
def base(m,w,d,lod,embedded=-.05):
    # One flared structural footing, inset top face, smaller rubber anti-slip crown.
    box(m,"Chamfered foundation",(0,embedded+.105,0),(w,.21,d),"petrol",b=.075)
    box(m,"Inset foundation pad",(0,embedded+.214,0),(w*.92,.012,d*.92),"mist",b=.006)
    if lod<2:
        for x in (-w*.37,w*.37):
            for z in (-d*.35,d*.35):
                bolt(m,x,embedded+.219,z,lod)
def frame(m,name,p,w,h,z_depth,face_front_z,lod):
    # Live glyphs are runtime meshes; no fake status rendered here.
    x,y,z=p
    box(m,name+" mounting flange",(x,y,min(z,face_front_z+.006+z_depth/2-.002)),(w,h,z_depth),"graphite",b=.022)
    box(m,name+" dark glass",(x,y,face_front_z+.006),(w*.84,h*.78,.012),"screen",b=.005)

def gas_tap(lod):
    m=Model("Cozy gas collection post");m.node("Ground")
    base(m,1.50,1.45,lod,-.05)
    tube(m,"Mast pedestal",(0,.14,0),(0,.64,0),.44,"petrol",lod,inner=.19)
    tube(m,"Isolation band",(0,.32,0),(0,.40,0),.451,"graphite",lod,inner=.431)
    tube(m,"Insulated column",(0,.46,0),(0,2.60,0),.20,"mist",lod)
    tube(m,"Upper guard collar",(0,2.45,0),(0,2.61,0),.27,"metal",lod,inner=.185)
    # Front branch enters the column; ring and liner leave the opening visible.
    tube(m,"Outlet sleeve",(0,1.36,-.10),(0,1.36,-.47),.17,"metal",lod,inner=.108)
    tube(m,"Outlet liner",(0,1.36,-.29),(0,1.36,-.465),.105,"graphite",lod,inner=.071)
    tube(m,"Outlet shoulder",(0,1.36,-.105),(0,1.36,-.275),.205,"petrol",lod,inner=.161)
    m.node("Nozzle",(0,1.36,-.48));m.node("Effect",(0,1.36,-.50))
    box(m,"Mast console shell",(0,2.75,0),(.72,.46,.78),"cream",b=.105)
    frame(m,"Console",(0,2.77,-.386),.44,.25,.068,-.437,lod)
    box(m,"Console cap",(0,2.921,0),(.58,.095,.60),"peach",b=.039)
    # Triangulated braces are seated at the base and terminate on the pedestal.
    for s in (-1,1):
        tube(m,"Slanted support",(s*.52,.14,0),(s*.25,.73,0),.065,"metal",lod)
        if lod<2: box(m,"Brace foot",(s*.52,.198,0),(.17,.032,.24),"cream",b=.013)
    if lod==0:
        for a in range(4):
            q=a*math.pi/2
            bolt(m,.32*math.cos(q),.646,.32*math.sin(q),lod,r=.034)
    return m

def lathed_ring(m,profile,inner,segments):
    # Continuous exterior surface with material bands; exactly two end annuli and
    # one continuous inner bore. No stacked shells/caps along shared planes.
    def ring(y,r):
        return [(r*math.cos(2*math.pi*i/segments),y,r*math.sin(2*math.pi*i/segments)) for i in range(segments)]
    outer=[ring(y,r) for y,r,_ in profile]
    by={}
    for ix,(a,b) in enumerate(zip(outer,outer[1:])):
        material=profile[ix][2]
        for i in range(segments):
            j=(i+1)%segments
            by.setdefault(material,[]).append((a[i],b[i],b[j],a[j]))
    inner_profile=[(profile[0][0],inner),(profile[-1][0],inner)] if isinstance(inner,(int,float)) else inner
    inside=[ring(y,r) for y,r in inner_profile]
    lo,hi=inside[0],inside[-1]
    faces=[]
    for a,b in zip(inside,inside[1:]):
        for i in range(segments):
            j=(i+1)%segments
            faces.append((a[i],a[j],b[j],b[i]))
    for i in range(segments):
        j=(i+1)%segments
        faces.extend([(outer[0][i],outer[0][j],lo[j],lo[i]),(outer[-1][i],hi[i],hi[j],outer[-1][j])])
    by["metal"]=by.get("metal",[])+faces
    for mat,ff in by.items():
        m.shape("Continuous annular surface "+mat,ff,mat)

def pipe(lod,coupling=False):
    m=Model("Cozy sleeve" if coupling else "Cozy pipe");m.node("Ground")
    if coupling:
        # Keep legacy 1.18 outer, 1 length, +Y axis; tapered radial running
        # clearance avoids coplanar inner bore/pipe outer walls.
        profile=[(-.5,1.11,"metal"),(-.40,1.18,"cream"),(-.29,1.18,"peach"),(-.15,1.145,"petrol"),(.15,1.145,"peach"),(.29,1.18,"cream"),(.40,1.18,"metal"),(.5,1.11,"metal")]
        inner=[(-.5,1.08),(-.15,1.045),(.15,1.045),(.5,1.08)]
    else:
        profile=[(-.5,.95,"metal"),(-.43,1.0,"mist"),(-.29,1.0,"petrol"),(-.23,.985,"mist"),(.23,.985,"petrol"),(.29,1.0,"mist"),(.43,1.0,"metal"),(.5,.95,"metal")]
        inner=.76
    lathed_ring(m,profile,inner,(32,20,16)[lod] if coupling else N[lod])
    return m

def saddle(lod):
    m=Model("Cozy pipe cradle");m.node("Ground")
    box(m,"Embedded foot",(0,.035,0),(.67,.14,.38),"petrol",b=.047)
    box(m,"Formed pedestal",(0,.126,0),(.24,.13,.245),"mist",b=.03)
    # Single swept cradle with uninterrupted padded bore facing the actual
    # 0.20 m pipe at y=.40, with 0.002 m clearance before tessellation.
    seg=(18,12,10)[lod]
    def arc(radius,z):
        return [(radius*math.cos(math.radians(-160+140*i/seg)),
                 .40+radius*math.sin(math.radians(-160+140*i/seg)),z) for i in range(seg+1)]
    a,b,c,d=arc(.202,-.11),arc(.202,.11),arc(.255,-.11),arc(.255,.11)
    soft=[];shell=[]
    for i in range(seg):
        j=i+1
        soft.append((a[i],a[j],b[j],b[i]))
        shell.extend([(c[i],d[i],d[j],c[j]),(a[i],c[i],c[j],a[j]),(b[i],b[j],d[j],d[i])])
    shell.extend([(a[0],b[0],d[0],c[0]),(a[-1],c[-1],d[-1],b[-1])])
    m.shape("Curved isolation seat",[f[::-1] for f in soft],"graphite")
    m.shape("Formed steel cradle",[f[::-1] for f in shell],"cream")
    if lod<2:
        for s in (-1,1): bolt(m,s*.245,.10,0,lod,r=.035)
    return m

def junction(lod):
    m=Model("Cozy route manifold");m.node("Ground")
    base(m,1.1,1.1,lod,-.02)
    tube(m,"Manifold circular base",(0,.177,0),(0,.466,0),.43,"petrol",lod,inner=.14)
    tube(m,"Manifold ring",(0,.29,0),(0,.35,0),.438,"metal",lod,inner=.415)
    box(m,"Rounded branch housing",(0,.43,0),(.63,.34,.63),"cream",b=.085)
    frame(m,"Status lamp",(0,.53,-.310),.33,.19,.050,-.340,lod)
    box(m,"Service top",(0,.601,.035),(.40,.046,.34),"mist",b=.022)
    m.node("Nozzle",(0,.4,-.33))
    if lod==0:
        for x in (-.18,.18): bolt(m,x,.616,.10,lod,r=.028)
    return m

def solar(lod):
    m=Model("Cozy solar collector");m.node("Ground")
    base(m,1.2,1.0,lod,-.02)
    tube(m,"Mast socket",(0,.16,0),(0,.29,0),.21,"petrol",lod,inner=.116)
    tube(m,"Painted mast",(0,.20,0),(0,1.24,0),.12,"mist",lod)
    box(m,"Cast panel bearing",(0,1.20,0),(.48,.25,.24),"metal",b=.055)
    box(m,"Front controller housing",(0,.63,-.114),(.39,.36,.25),"cream",b=.052)
    frame(m,"Solar controller",(0,.63,-.232),.31,.18,.024,-.251,lod)
    tube(m,"Cable boot",(0,.17,-.11),(0,.49,-.11),.038,"graphite",lod)
    tube(m,"Cable spine",(0,.785,-.11),(0,1.16,-.11),.038,"graphite",lod)
    p=m.node("Joint_Panel",(0,1.36,0),rot=quat((1,0,0),.5))
    box(m,"Panel rigid tray",(0,0,0),(3.0,.13,2.0),"cream",b=.055,parent=p)
    box(m,"Inset dark weather gasket",(0,.064,0),(2.87,.022,1.87),"petrol",b=.012,parent=p)
    # Preserve the panel perimeter and thickness. Fewer cells are an intentional
    # geometric LOD, not a change to the productive photovoltaic count.
    nx,nz=((6,4),(3,2),(1,1))[lod]
    sx,sz=2.79/nx,1.77/nz
    for i in range(nx):
        for j in range(nz):
            x=(i-(nx-1)/2)*sx;z=(j-(nz-1)/2)*sz
            box(m,"Inset photovoltaic tile",(x,.0805,z),(sx-.020,.017,sz-.020),"pv" if (i+j)%3 else "pv2",b=.004,parent=p)
    box(m,"Under-panel terminal box",(0,-.106,.77),(.56,.13,.25),"petrol",b=.045,parent=p)
    if lod<2:
        for s in (-1,1):
            box(m,"Under-panel stiffener",(s*.89,-.075,0),(.13,.04,1.60),"metal",b=.017,parent=p)
    m.node("Effect",(0,.09,.0),p)
    return m

def battery(lod):
    m=Model("Cozy power storage");m.node("Ground")
    base(m,3.05,2.03,lod,-.025)
    box(m,"Inset isolation plinth",(0,.244,0),(2.89,.116,1.91),"graphite",b=.045)
    box(m,"Insulated storage shell",(0,1.04,0),(2.84,1.70,1.87),"cream",b=.15)
    box(m,"Top seam",(0,1.892,0),(2.59,.043,1.64),"petrol",b=.016)
    box(m,"Molded top rain cap",(0,1.94,0),(2.60,.15,1.65),"mist",b=.065)
    box(m,"Service cassette",(0,1.06,-.935),(2.25,1.26,.085),"petrol",b=.080)
    frame(m,"Live battery console",(.26,1.55,-.990),1.22,.47,.12,-1.056,lod)
    # Five empty slots are deliberately dark; the runtime owns fill and state.
    for i in range(5):
        box(m,"Empty charge segment",(-.16+i*.115,1.545,-1.056),(.09,.27,.004),"graphite",b=.001)
    box(m,"Instrument divider",(.43,1.55,-1.057),(.018,.30,.007),"metal",b=.002)
    m.node("Effect",(.36,1.55,-1.06))
    for x in (-.64,-.25):
        tube(m,"Charging flange",(x,.65,-.95),(x,.65,-1.09),.16,"metal",lod,inner=.103)
        tube(m,"Lined socket",(x,.65,-.982),(x,.65,-1.087),.10,"graphite",lod,inner=.067)
    m.node("Nozzle",(-.64,.65,-1.10))
    for s in (-1,1):
        # Wrap straps hug insulated casing, clear frontal instrument and socket.
        for y in (.39,1.66):
            box(m,"Colored support clamp",(s*1.23,y,0),(.22,.15,1.97),"peach",b=.045)
        if lod==0:
            # Small recessed cooling field on the back, separate from gameplay.
            for y in (.76,.89,1.02,1.15):
                box(m,"Back heat-spreader rib",(s*.76,y,.944),(.56,.070,.055),"mist",b=.028)
        if lod<2:
            for yy in (.39,1.66):
                box(m,"Clamp fastener",(s*1.23,yy,-.986),(.08,.063,.029),"metal",b=.012)
    return m

def rock(m,name,x,z,r,h,seed,lod,mat):
    # A single closed faceted nodule, staggered concentric rings; organic uneven
    # profile rather than rectangular blocks, visible embedded root.
    sides=(9,7,5)[lod]
    phase=.37*seed
    ring=[]
    for k,(y,rad) in enumerate(((-.275,r*.70),(.02,r),(.34*h,r*.84),(h,r*.40))):
        ring.append([(x+(.12*r*math.sin(seed))*k/3+(1+.17*math.sin(i*2.7+seed))*rad*math.cos(phase+i*2*math.pi/sides),
                      y+(.06*h*math.sin(i*1.31+seed) if k>0 else 0),
                      z+(.14*r*math.cos(seed))*k/3+(1+.13*math.cos(i*1.9+seed))*rad*.83*math.sin(phase+i*2*math.pi/sides)) for i in range(sides)])
    faces=[tuple(ring[0]),tuple(reversed(ring[-1]))]
    for a,b in zip(ring,ring[1:]):
        for i in range(sides):
            j=(i+1)%sides
            faces.append((a[i],b[i],b[j],a[j]))
    m.shape(name,faces,mat)

def vent_cluster(m,lod):
    # Low, continuous mineral spring-basin. A dark inner depression, not open
    # to the terrain; no emitted FX or real extraction hardware.
    n=(16,12,8)[lod]
    def ring(r,y,variation):
        result=[]
        for i in range(n):
            a=math.tau*i/n
            v=1+.09*math.sin(3*a+.7)+.05*math.cos(5*a)
            result.append((r*v*math.cos(a),y+variation*(.6*math.cos(3*a)+.4*math.sin(5*a)),
                           .81*r*v*math.sin(a)))
        return result
    rings=[ring(.84,-.275,0),ring(1.11,.025,.035),ring(.91,.18,.025),
           ring(.50,.29,.055),ring(.34,.11,.015),ring(.22,.075,0)]
    faces={"shale":[tuple(rings[0])],"jade":[],"mineral":[],"vent_mint":[],"vent_dark":[tuple(reversed(rings[-1]))]}
    for k,(a,b) in enumerate(zip(rings,rings[1:])):
        color=("shale","jade","mineral","vent_mint","vent_dark")[k]
        for i in range(n):
            j=(i+1)%n;faces[color].append((a[i],b[i],b[j],a[j]))
    for mat,ff in faces.items():m.shape("Vent basin continuous "+mat,ff,mat)
    # Three crystalline fins grow out of the basin's top ridge: one tall
    # and two lower leaning pieces. Separate silhouettes, all grounded in
    # the rim instead of repeating isolated rocks.
    crystals=((.62,-.13,.14,.53,.0),(-.39,.44,.15,.41,1.8),(-.65,-.15,.12,.47,3.8))
    for j,(x,z,r,h,phase) in enumerate(crystals):
        side=(7,6,5)[lod]
        rings=[]
        for a,b,y in ((r,0,.135),(r*1.04,.025,.28),(r*.72,.055,h*.88),(r*.17,.08,h)):
            rings.append([(x+b*math.cos(phase)+a*(1+.11*math.sin(i*2.7+j))*math.cos(phase+math.tau*i/side),
                           y+(0.025*math.sin(i*1.7+j) if y>.15 else 0),
                           z+b*math.sin(phase)+a*.8*math.sin(phase+math.tau*i/side)) for i in range(side)])
        ff=[tuple(rings[0]),tuple(reversed(rings[-1]))]
        for a,b in zip(rings,rings[1:]):
            for i in range(side):
                k=(i+1)%side;ff.append((a[i],b[i],b[k],a[k]))
        m.shape("Low mint crystal fin",ff,"vent_cyan" if j==0 else "vent_mint")
def gasfield(lod):
    m=Model("Cozy exposed gas deposit");m.node("Ground")
    n=12
    for i in range(n):
        a=i*math.tau/n+.075*math.sin(1.7*i)
        rr=2.3+.56*(i%3)+.07*math.sin(i*3)
        x,z=rr*math.cos(a),rr*math.sin(a)
        h=.24+.14*((i*3)%4)
        rock(m,"Embedded mineral nodule",x,z,.39+(i%3)*.035,h,i,lod,("jade","mineral","mineral_light")[i%3])
    vent_cluster(m,lod)
    if lod<2:
        for i in range(4):
            a=.21+i*math.tau/4
            rock(m,"Small embedded mineral fragment",1.48*math.cos(a),1.48*math.sin(a),.18,.12,30+i,lod,"frost")
    return m

BUILDERS={
 'gasanschluss':gas_tap,'pipe':pipe,'coupling':lambda l:pipe(l,True),
 'pipe_support':saddle,'pipeline':junction,'solarzelle':solar,
 'speicher':battery,'gasfeld':gasfield,
}
def export(m,path):
    doc={"asset":{"version":"2.0","generator":"Eisplanet Cozy supply independent art"},"scene":0,
         "scenes":[{"name":path.stem,"nodes":m.roots}],"nodes":m.nodes,"meshes":m.meshes,
         "materials":m.materials,"buffers":[{"byteLength":len(m.blob)}],
         "bufferViews":m.views,"accessors":m.acc}
    js=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode()
    js+=b" "*((-len(js))%4); data=bytes(m.blob)+b"\0"*((-len(m.blob))%4)
    path.write_bytes(struct.pack("<4sII",b"glTF",2,28+len(js)+len(data))+struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(data),b"BIN\0")+data)
if __name__=="__main__":
    for key,fn in BUILDERS.items():
        for lod in range(3):
            m=fn(lod);p=HERE/(key+"_lod"+str(lod)+".glb");export(m,p)
            print(p.name,sum(len(x[1]) for x in m.primitives),"triangles")
