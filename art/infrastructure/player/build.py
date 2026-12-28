
from pathlib import Path
import math, struct, sys
HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
sys.path.insert(0,str(REPO/"tools"))
import model_art as ma

# Linear light PBR values, made in-project, no textures or external assets.
ma.PAL.update({
    "ivory": ((.76,.66,.48), .12,.68),
    "slate": ((.075,.165,.172), .18,.73),
    "rubber": ((.037,.058,.061), .02,.88),
    "steel": ((.30,.42,.42), .52,.42),
    "orange": ((.78,.32,.105), .08,.64),
    "violet": ((.37,.205,.48), .08,.64),
    "visor": ((.021,.096,.126), .45,.24),
    "black": ((.016,.028,.03), .02,.89),
    "seam": ((.30,.33,.28), .05,.82),
    "canvas": ((.18,.285,.28), .03,.88),
    "linen": ((.61,.53,.39), .03,.85),
    "darkteal": ((.032,.095,.105), .20,.68),
    "visorglow": ((.104,.247,.265), .40,.30),
    "visorfade": ((.050,.144,.171), .45,.27),
    "status": ((.47,.72,.56), .15,.49),
    "apricot": ((.76,.39,.17), .12,.67),
    "bootupper": ((.096,.145,.143), .03,.80),
})

PI=ma.PI
add,sub,mul,dot,cross,unit,quat,compose=ma.add,ma.sub,ma.mul,ma.dot,ma.cross,ma.unit,ma.quat,ma.compose

def smooth_normals(model,node,radii):
    """Rigid mesh only: replace faceted normals by analytic ellipsoid normals.
    Positions and topology are exactly those emitted by Model.shape.
    """
    prim=model.meshes[model.nodes[node]["mesh"]]["primitives"][0]
    av=model.acc[prim["attributes"]["POSITION"]]
    nv=model.acc[prim["attributes"]["NORMAL"]]
    src=model.views[av["bufferView"]]["byteOffset"]
    dst=model.views[nv["bufferView"]]["byteOffset"]
    for i in range(av["count"]):
        p=struct.unpack_from("<3f",model.blob,src+12*i)
        n=unit(tuple(p[j]/radii[j]**2 for j in range(3)))
        struct.pack_into("<3f",model.blob,dst+12*i,*n)

def elliptic(model,name,p,radii,material,parent,lod,n=16,m=8,zone=None):
    """Continuous rounded suit textile; optional color zones share exact vertices."""
    factor=(1.65,1.05,.72)[lod]
    n=max(8,int(n*factor)); m=max(5,int(m*factor))
    # Symmetric rings, additional central ring to keep silhouette exactly stable.
    lats=sorted(set([-PI/2+i*PI/m for i in range(m+1)]+[0.]+([-0.9,-0.55,-0.44,-0.42,-0.22] if zone else [])))
    lons=sorted(set([-PI+i*2*PI/n for i in range(n+1)]+[-PI/2,0.,PI/2]))
    def at(a,b):
        x,y,z=radii
        return (x*math.sin(b)*math.cos(a),y*math.sin(a),-z*math.cos(b)*math.cos(a))
    faces={}
    for a,aa in zip(lats,lats[1:]):
        for b,bb in zip(lons,lons[1:]):
            mat=zone((a+aa)/2,(b+bb)/2) if zone else material
            f=[at(a,b),at(a,bb),at(aa,bb),at(aa,b)]
            if dot(cross(sub(f[1],f[0]),sub(f[2],f[0])),mul(add(add(f[0],f[1]),add(f[2],f[3])),.25))<0:f.reverse()
            faces.setdefault(mat,[]).append(tuple(f))
    for mat,f in faces.items():
        node=model.shape(name + (" / "+mat if zone else ""),f,mat,parent,p)
        smooth_normals(model,node,radii)

def visor_helmet(m,parent,accent,lod):
    # Shared ellipsoid topology split by material. No overlaid glass/decal
    # polygons, zero coplanar shell/visors, constant outer envelope.
    rx,ry,rz=.222,.242,.216
    n=(48,32,24)[lod]; rows=(28,18,14)[lod]
    lats=sorted(set([-PI/2+i*PI/rows for i in range(rows+1)]+[-.38,-.28,.16,.29,.40,.50,0.]))
    lons=sorted(set([-PI+i*2*PI/n for i in range(n+1)]+[-.99,-.89,-.58,-.32,.19,.43,.89,.99,-PI/2,0.,PI/2]))
    def at(a,b):
        depth=min(a+.38,.50-a,b+.99,.99-b)
        k=1.-.023*max(0.,min(1.,depth/.10))
        return (rx*k*math.sin(b)*math.cos(a),ry*k*math.sin(a),-rz*k*math.cos(b)*math.cos(a))
    faces={}
    for a,aa in zip(lats,lats[1:]):
        for b,bb in zip(lons,lons[1:]):
            lat=(a+aa)/2;lon=(b+bb)/2
            front=-.38<=lat<=.50 and -.99<=lon<=.99
            glass=-.28<=lat<=.40 and -.89<=lon<=.89
            # Broad, subdued enamel-like highlight inset in the curved glass,
            # same contour, not a second translucent intersecting shell.
            if glass:
                if lat>=.29:mat="visorglow"
                elif lat>=.16:mat="visorfade"
                else:mat="visor"
            elif front:mat="rubber"
            elif abs(lon)>2.75 and lat>.05:mat=accent # rear team slash
            else:mat="ivory"
            f=[at(a,b),at(a,bb),at(aa,bb),at(aa,b)]
            q=mul(add(add(f[0],f[1]),add(f[2],f[3])),.25)
            if dot(cross(sub(f[1],f[0]),sub(f[2],f[0])),q)<0:f.reverse()
            faces.setdefault(mat,[]).append(tuple(f))
    for mat,f in faces.items():
        n=m.shape("Continuous helmet / "+mat,f,mat,parent,(0,.19,0))
        smooth_normals(m,n,(rx,ry,rz))
    # Retain exact neck/camera envelope and lateral mount positions.
    m.tube("Neck ring",(0,-.024,0),(0,.045,0),.144,"rubber",parent,inner=.085,segments=(32,20,16)[lod])
    for side in (-1,1):
        m.box("Helmet clasp",(side*.20,.13,.01),(.052,.09,.10),"steel",parent,b=.017)
        m.box("Clasp inset",(side*.222,.13,.01),(.014,.043,.055),accent,parent,b=.005)


def sole_with_welt(m,parent):
    # One closed bevel contour, material on the top bevel, no separate
    # overlapping welt layer. Replaces rejected thin intersecting strip.
    x,y,z=.235/2,.055/2,.34/2
    b=min(.022,x*.45,y*.45,z*.45)
    def ring(yy,xx,zz,k):
        return [(xx-k,yy,zz),(-xx+k,yy,zz),(-xx,yy,zz-k),(-xx,yy,-zz+k),
                (-xx+k,yy,-zz),(xx-k,yy,-zz),(xx,yy,-zz+k),(xx,yy,zz-k)]
    rr=[ring(-y,x-b,z-b,b*.45),ring(-y+b,x,z,b),ring(y-b,x,z,b),ring(y,x-b,z-b,b*.45)]
    faces={"slate":[rr[0][::-1]],"linen":[rr[-1]]}
    for idx,(a,c) in enumerate(zip(rr,rr[1:])):
        for i in range(8):
            j=(i+1)%8
            f=(a[i],a[j],c[j],c[i])
            mid=mul(add(add(a[i],a[j]),add(c[i],c[j])),.25)
            if dot(cross(sub(f[1],f[0]),sub(f[2],f[0])),(mid[0],0,mid[2]))<0:f=f[::-1]
            faces["linen" if idx==2 else "slate"].append(f)
    for k,face,up in [("slate",faces["slate"][0],-1),("linen",faces["linen"][0],1)]:
        if cross(sub(face[1],face[0]),sub(face[2],face[0]))[1]*up<0:faces[k][0]=face[::-1]
    for mat,f in faces.items():m.shape("Continuous bevel sole / "+mat,f,mat,parent,(0,-.445,-.084))

def suit(stem,accent,seated,lod):
    m=ma.Model(stem)
    shift=-.92 if seated else 0
    def p(x,y,z=0):return (x,y+shift,z)
    m.node("Pilot_Pelvis" if seated else "Ground",(0,0,0))
    elliptic(m,"Insulated pelvis",p(0,.91),(.245,.17,.17),"slate",None,lod,18,8)
    def torso_zone(a,b):
        if a<-.44:return "canvas"
        if -.44<=a<-.22:return "linen"
        return "ivory"
    elliptic(m,"Continuous insulated parka",p(0,1.19),(.285,.328,.195),"ivory",None,lod,20,10,torso_zone)
    # Pouch base + shallow raised face, within existing chest attachment depth.
    m.box("Chest utility pouch",p(0,1.28,-.176),(.36,.26,.086),"darkteal",b=.043)
    m.box("Rounded chest pouch fabric face",p(0,1.28,-.217),(.29,.194,.015),"slate",b=.018)
    m.box("Team chest textile",p(0,1.338,-.226),(.235,.052,.016),accent,b=.007)
    m.box("Chest status inset",p(-.086,1.239,-.226),(.08,.053,.012),"visor",b=.005)
    m.box("Charge indicator",p(-.086,1.239,-.233),(.047,.016,.005),"status",b=.002)
    m.box("Chest slot flap",p(.060,1.242,-.226),(.145,.065,.016),"linen",b=.007)
    # A supported, soft-shell pack with an inset rear panel; not a new
    # equipment system or a second seat attachment.
    m.box("Insulated backpack shell",p(0,1.18,.19),(.38,.47,.21),"slate",b=.065)
    m.box("Backpack panel",p(0,1.18,.309),(.26,.32,.039),"canvas",b=.027)
    m.box("Backpack soft panel inset",p(0,1.18,.329),(.206,.272,.014),"linen",b=.015)
    m.box("Backpack team label",p(0,1.259,.337),(.156,.051,.010),accent,b=.005)
    for y in (1.13,1.17,1.21):
        m.box("Backpack ventilation rib",p(0,y,.338),(.133,.013,.009),"steel",b=.002)
    for side in (-1,1):
        m.box("Harness shoulder strap",p(side*.185,1.16,-.16),(.055,.37,.075),"rubber",b=.02)
        m.box("Harness quick buckle",p(side*.185,1.19,-.198),(.064,.061,.018),"steel",b=.008)
    head=m.node("Joint_Head",p(0,1.47))
    visor_helmet(m,head,accent,lod)
    m.node("PilotCamera" if seated else "Camera",(0,.23,-.16),head)
    for side,tag in [(-1,"L"),(1,"R")]:
        shoulder_rot=compose(quat((0,0,1),-side*.16),quat((1,0,0),.89)) if seated else quat((0,0,1),side*.16)
        shoulder=m.node("Joint_Shoulder_"+tag,p(side*.28,1.37),rot=shoulder_rot)
        def sh_zone(a,b):
            return "canvas" if a<-.42 else accent
        elliptic(m,"Padded shoulder cap",(0,-.03,0),(.135,.145,.145),accent,shoulder,lod,16,8,sh_zone)
        elliptic(m,"Insulated upper sleeve",(0,-.18,.0),(.11,.20,.115),"ivory",shoulder,lod,16,8)
        elbow=m.node("Joint_Elbow_"+tag,(0,-.31,0),shoulder,quat((1,0,0),.69 if seated else .23))
        # Unchanged real two-bone seal geometry, weights and inverse bind.
        m.flex_joint("Flexible elbow sleeve",shoulder,elbow,(0,-1,0),.104,.075,"rubber",segments=16,rings=7)
        def forearm_zone(a,b):
            return "canvas" if -.9<a<-.55 else "ivory"
        elliptic(m,"Warm forearm sleeve",(0,-.14,-.024),(.095,.165,.102),"ivory",elbow,lod,14,7,forearm_zone)
        hand=m.node("Joint_Hand_"+tag,(0,-.27,-.015),elbow,quat((1,0,0),-PI/2))
        # Keep hand/finger geometry and weighted seal implementation exact.
        ma.glove(m,hand,side)
        hip=m.node("Joint_Hip_"+tag,p(side*.125,.86),rot=quat((1,0,0),1.48 if seated else 0))
        elliptic(m,"Insulated upper trouser",(0,-.20,0),(.135,.245,.144),"slate",hip,lod,14,8)
        knee=m.node("Joint_Knee_"+tag,(0,-.40,0),hip,quat((1,0,0),-1.42 if seated else 0))
        elliptic(m,"Knee reinforcement",(0,0,-.065),(.12,.12,.102),accent,knee,lod,12,6)
        elliptic(m,"Lower trouser",(0,-.17,0),(.105,.205,.117),"ivory",knee,lod,14,8)
        m.box("Boot upper", (0,-.37,-.075),(.22,.18,.33),"bootupper",knee,b=.05)
        # Rubber sole plus accent welt in the existing stacked boot interface.
        sole_with_welt(m,knee)
        for z in (-.20,-.11,-.02):
            m.box("Tread",(0,-.472,z),(.20,.022,.038),"black",knee,b=.006)
    return m

def main():
    ma.ROOT=HERE
    for stem,accent,seated in [("host","orange",False),("guest","violet",False),
                               ("host_seated","orange",True),("guest_seated","violet",True)]:
        for lod in range(3):
            m=suit(stem,accent,seated,lod)
            # Repo's original export includes CPU views. They are supplemental;
            # verify.py independently decodes the final GLB and renders poses.
            m.export("models",f"{stem}_lod{lod}")
            if lod==0:
                for node in m.nodes:
                    if node["name"].startswith("Joint_Elbow_"):node["rotation"]=quat((1,0,0),1.25)
                m.preview(HERE/"models"/(stem+"_bend.png"),(1.7,1.1,-2.5))

if __name__=="__main__":main()
