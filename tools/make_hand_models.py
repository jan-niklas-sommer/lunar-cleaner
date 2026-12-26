#!/usr/bin/env python3
"""Originale, absichtlich nichtfunktionsfähige Low-Poly-Requisiten für Lunex.

Meter-Koordinaten dienen nur Bevy und der Handpose. Keine technischen
Bauteile oder funktionsfähigen Geräte: massive, stilisierte Spielformen.
Offline-Generator, ausschließlich Python-Standardbibliothek.
"""
from pathlib import Path
import math
import json
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1] / "assets" / "models"
TAU = math.tau
MAT = {
    # Basisfarbe (linear), Metallness, Roughness, Emission
    "slate": ([0.12, 0.19, 0.25], .50, .40, None),
    "black": ([0.035, 0.047, 0.065], .22, .58, None),
    "ivory": ([0.72, 0.79, 0.86], .15, .34, None),
    "brass": ([0.70, 0.35, 0.09], .52, .35, None),
    "amber": ([0.90, 0.21, 0.045], .18, .43, [0.22, .045, .008]),
    "ice": ([0.055, 0.48, 0.68], .25, .28, [0.02, .35, .55]),
    "plasma": ([0.34, 0.12, 0.84], .2, .30, [0.34, .08, .9]),
    "rock": ([0.19, 0.26, 0.30], .08, .9, None),
    "steel": ([0.42, 0.52, 0.58], .68, .28, None),
}


def add(a, b): return tuple(x+y for x, y in zip(a, b))
def sub(a, b): return tuple(x-y for x, y in zip(a, b))
def mul(a, k): return tuple(x*k for x in a)
def dot(a, b): return sum(x*y for x, y in zip(a, b))
def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
def norm(a):
    d = math.sqrt(dot(a, a))
    return mul(a, 1/d) if d > 1e-12 else (0., 1., 0.)


class Model:
    def __init__(self, key, family, left=None, outlets=()):
        self.key, self.family = key, family
        self.parts, self.anchors = [], {"Grip_R": (0., 0., 0.)}
        if left is not None: self.anchors["Grip_L"] = left
        if outlets:
            self.anchors.update(Nozzle=outlets[0], NozzlePivot=outlets[0], Effect=outlets[0])
        if len(outlets) > 1:
            self.anchors.update(Nozzle_L=outlets[1], Effect_L=outlets[1])

    def part(self, name, mat, verts, tri, pivot=None):
        self.parts.append((name, mat, verts, tri, pivot))

    def export(self):
        lod = ROOT / self.family
        lod.mkdir(parents=True, exist_ok=True)
        glb = {"asset":{"version":"2.0","generator":"Lunex original prop generator"},
               "scene":0, "scenes":[{"nodes":[]}], "nodes":[], "meshes":[],
               "materials": [], "bufferViews":[], "accessors":[], "buffers":[]}
        material_ids = {}
        for key, (color, metal, rough, emit) in MAT.items():
            material = {"name":key,"pbrMetallicRoughness":{
                "baseColorFactor":color+[1.], "metallicFactor":metal,"roughnessFactor":rough}}
            if emit: material["emissiveFactor"] = emit
            material_ids[key] = len(glb["materials"])
            glb["materials"].append(material)
        buf=bytearray()

        def accessor(arr, typ, limits=False):
            while len(buf)%4: buf.append(0)
            start=len(buf)
            flat=[x for v in arr for x in v]
            buf.extend(struct.pack("<"+"f"*len(flat), *flat))
            view=len(glb["bufferViews"])
            glb["bufferViews"].append({"buffer":0, "byteOffset":start, "byteLength":len(buf)-start,
                                       "target":34962})
            item={"bufferView":view, "componentType":5126,"count":len(arr),"type":typ}
            if limits:
                item["min"]=[min(v[i] for v in arr) for i in range(len(arr[0]))]
                item["max"]=[max(v[i] for v in arr) for i in range(len(arr[0]))]
            glb["accessors"].append(item)
            return len(glb["accessors"])-1

        for name, material, verts, tris, pivot in self.parts:
            # Facetonglanz bewusst stilisiert; keine dünnen oder doppelten Dreiecke.
            pos, normals = [], []
            shift = pivot or (0.,0.,0.)
            for i,j,k in tris:
                a,b,c = verts[i],verts[j],verts[k]
                n=cross(sub(b,a),sub(c,a))
                if dot(n,n)<1e-16: continue
                pos.extend([sub(a,shift),sub(b,shift),sub(c,shift)])
                normals.extend([norm(n)]*3)
            if not pos: continue
            primitive={"attributes":{"POSITION":accessor(pos,"VEC3",True),
                                     "NORMAL":accessor(normals,"VEC3")},
                       "material":material_ids[material], "mode":4}
            mesh=len(glb["meshes"])
            glb["meshes"].append({"name":name,"primitives":[primitive]})
            node={"name":name,"mesh":mesh}
            if pivot: node["translation"]=pivot
            glb["scenes"][0]["nodes"].append(len(glb["nodes"]))
            glb["nodes"].append(node)
        # Der farbige Schlagfleck bewegt sich mit dem sichtbaren Schlagteil.
        if self.key == "feuerstock":
            named={node["name"]:i for i,node in enumerate(glb["nodes"])}
            parent,child=named["Joint_Strike"],named["StrikeInset"]
            glb["scenes"][0]["nodes"].remove(child)
            glb["nodes"][parent]["children"]=[child]
        for key, pos in self.anchors.items():
            glb["scenes"][0]["nodes"].append(len(glb["nodes"]))
            glb["nodes"].append({"name":key,"translation":pos})
        glb["buffers"]=[{"byteLength":len(buf)}]
        payload=json.dumps(glb,separators=(",",":"),ensure_ascii=True).encode()
        payload += b" " * ((-len(payload))%4)
        buf.extend(b"\0"*((-len(buf))%4))
        out=struct.pack("<4sII",b"glTF",2,12+8+len(payload)+8+len(buf))
        out+=struct.pack("<I4s",len(payload),b"JSON")+payload
        out+=struct.pack("<I4s",len(buf),b"BIN\0")+buf
        (lod / (self.key+".glb")).write_bytes(out)
        if self.key == "bunsenbrenner":
            # Pure-stdlib finishing pass; all other exports remain byte-identical.
            import runpy
            script = Path(__file__).resolve().parents[1] / "assets/materials/trims/common/burner.py"
            runpy.run_path(str(script))["apply"](lod / (self.key + ".glb"))
        elif self.key != "feuerstock":
            # E151: original ornamental texture binding, no new geometry.
            import runpy
            script = Path(__file__).resolve().parents[1] / "assets/materials/trims/tech/finish.py"
            runpy.run_path(str(script))['process'](lod / (self.key + ".glb"))


def loft(model, name, mat, center, rings, sides=16, rect=False, pivot=None):
    """Geschlossener künstlerischer Körper; gerundete Kasten- oder Kreisprofile."""
    vertices=[]
    for z, rx, ry in rings:
        for i in range(sides):
            a=TAU*i/sides
            c,s=math.cos(a),math.sin(a)
            if rect:
                # Superellipse (abgerundete, breite Form).
                c=math.copysign(abs(c)**.35,c)
                s=math.copysign(abs(s)**.35,s)
            vertices.append(add(center,(rx*c,ry*s,z)))
    triangles=[]
    for q in range(len(rings)-1):
        for i in range(sides):
            j=(i+1)%sides
            a,b=q*sides+i,q*sides+j
            c,d=(q+1)*sides+i,(q+1)*sides+j
            triangles.extend([(a,b,d),(a,d,c)])
    for last, sign in ((0,-1),(len(rings)-1,1)):
        k=len(vertices)
        vertices.append(add(center,(0.,0.,rings[last][0])))
        for i in range(sides):
            a=last*sides+i;b=last*sides+(i+1)%sides
            triangles.append((k,a,b) if sign>0 else (k,b,a))
    model.part(name,mat,vertices,triangles,pivot)


def body(m,name,mat,c,size,pivot=None):
    x,y,z=(k/2 for k in size)
    bevel=min(x,y,z)*.20
    loft(m,name,mat,c,[(-z,x-bevel,y-bevel),(-z+bevel,x,y),
                        (z-bevel,x,y),(z,x-bevel,y-bevel)],rect=True,pivot=pivot)


def rod(m,name,mat,a,b,r,flat=16):
    z=norm(sub(b,a)); x=norm(cross((0.,1.,0.),z))
    if abs(dot(x,z)) > .1: x=norm(cross((1.,0.,0.),z))
    y=norm(cross(z,x))
    length=math.sqrt(dot(sub(b,a),sub(b,a)))
    center=mul(add(a,b),.5)
    vs=[];ts=[]
    for k in (0,1):
        p=a if k==0 else b
        for i in range(flat):
            angle=TAU*i/flat
            vs.append(add(p,add(mul(x,r*math.cos(angle)),mul(y,r*math.sin(angle)))))
    for i in range(flat):
        j=(i+1)%flat
        ts.extend([(i,j,flat+j),(i,flat+j,flat+i)])
    vs += [a,b]
    for i in range(flat):
        j=(i+1)%flat
        ts.extend([(2*flat,j,i),(2*flat+1,flat+i,flat+j)])
    m.part(name,mat,vs,ts)


def ring(m,name,mat,c,r,t,segments=24):
    vs=[]; ts=[]; sides=10
    for i in range(segments):
        a=TAU*i/segments
        for j in range(sides):
            b=TAU*j/sides
            rr=r+t*math.cos(b)
            vs.append(add(c,(rr*math.cos(a),rr*math.sin(a),t*math.sin(b))))
    for i in range(segments):
        for j in range(sides):
            a=i*sides+j;b=((i+1)%segments)*sides+j
            c0=((i+1)%segments)*sides+(j+1)%sides;d=i*sides+(j+1)%sides
            ts.extend([(a,b,c0),(a,c0,d)])
    m.part(name,mat,vs,ts)


def stone(m,c,s,pivot):
    rx,ry,rz=s
    # Unregelmäßige, facettierte Eiswelt-Kristallform, massive Requisite.
    verts=[add(c,(0,ry,0)),add(c,(0,-ry,0))]
    for j in (0,1):
        for i in range(7):
            a=TAU*i/7+j*.17
            r=.82 + .16*math.sin(5*i+2*j)
            verts.append(add(c,(math.cos(a)*rx*r,ry*(.38 if j==0 else -.42),math.sin(a)*rz*r)))
    faces=[]
    for i in range(7):
        n=(i+1)%7
        faces.extend([(0,2+n,2+i),(2+i,2+n,9+n),(2+i,9+n,9+i),(1,9+i,9+n)])
    # Konvexe Facetten nach außen orientieren.
    oriented=[]
    for a,b,d in faces:
        p,q,r=verts[a],verts[b],verts[d]
        if dot(cross(sub(q,p),sub(r,p)),sub(mul(add(add(p,q),r),1/3),c))<0:b,d=d,b
        oriented.append((a,b,d))
    # Cut a deliberately flat stylized face into a rough decorative stone so
    # the visible steel piece meets a single plane. No duplicate cap faces.
    plane = -.130
    kept, tris, boundary = [], [], []
    def interp(p, q):
        u=(plane-p[0])/(q[0]-p[0])
        return (plane,p[1]+u*(q[1]-p[1]),p[2]+u*(q[2]-p[2]))
    for tri in oriented:
        poly=[verts[i] for i in tri]; out=[]
        for p,q in zip(poly,poly[1:]+poly[:1]):
            if p[0] <= plane: out.append(p)
            if (p[0] <= plane) != (q[0] <= plane):
                v=interp(p,q); out.append(v)
                if not any(dot(sub(v,w),sub(v,w)) < 1e-14 for w in boundary):
                    boundary.append(v)
        offset=len(kept);kept.extend(out)
        tris.extend((offset,offset+j,offset+j+1) for j in range(1,len(out)-1))
    m.part("Joint_Stone","rock",kept,tris,pivot)
    mid=tuple(sum(v[i] for v in boundary)/len(boundary) for i in range(3))
    boundary.sort(key=lambda v:math.atan2(v[2]-mid[2],v[1]-mid[1]))
    m.part("ColdFacet","slate",[mid]+boundary,
           [(0,i+1,(i+1)%len(boundary)+1) for i in range(len(boundary))],pivot)



def grip(m):
    body(m,"GripShell","black",(0,-.024,.012),(.087,.15,.092))
    body(m,"GripAccent","slate",(0,-.025,.057),(.06,.085,.014))


def emitter(m,name,xyz,r,glow):
    # Leuchtende, massive Kunstform mit sichtbarem Zierrahmen. Keine innere Mechanik.
    x,y,z=xyz
    loft(m,name+"DarkSocket","black",(x,y,z+.009),[(-.009,r*.8,r*.8),(.014,r,r)])
    ring(m,name+"Trim","steel",(x,y,z),r,.008 if r>.04 else .005)
    loft(m,name+"Glyph",glow,(x,y,z+.001),[(-.002,r*.57,r*.57),(.002,r*.57,r*.57)],sides=14)


def early_models():
    models=[]
    m=Model("feuerstock","early",(-.18,.02,-.04),((-.13,.022,-.043),))
    stone(m,(-.18,.025,-.05),(.068,.070,.075),(-.18,.02,-.04))
    body(m,"Joint_Strike","steel",(0,.013,-.012),(.076,.056,.115),pivot=(0,0,0))
    body(m,"StrikeInset","brass",(-.041,.016,-.025),(.012,.035,.065))
    models.append(m)
    for key, storm in (("feuerzeug",False),("sturmfeuerzeug",True)):
        m=Model(key,"early",None,((0,.083,-.045),))
        body(m,"RoundedHeater","ivory" if not storm else "slate",(0,.012,0),(.085,.15,.07))
        body(m,"ColoredBadge","amber",(0,.008,.037),(.051,.055,.009))
        body(m,"ArtCap","steel",(0,.071,-.001),(.085,.05,.074))
        body(m,"Joint_Dial","black",(.022,.095,.020),(.045,.018,.032),pivot=(.022,.095,.020))
        emitter(m,"WarmGlyph",(0,.084,-.045),.024,"amber")
        models.append(m)
    m=Model("bunsenbrenner","early",None,((0,.045,-.20),))
    grip(m)
    body(m,"Body","ivory",(0,.055,-.055),(.12,.12,.19))
    body(m,"InsetBand","slate",(0,.064,-.09),(.128,.08,.063))
    # The folded vent cover has a real seated rim. Its distinct finish never
    # relies on a dominant-axis material swap across a curved enamel shoulder.
    body(m,"VentCassette","slate",(0,.115,-.057),(.099,.013,.149))
    # Paired ceramic witness tabs sit on the back of the top deck, not in the vent slots.
    for x in (-.021,.021):
        body(m,"Badge","ice",(x,.114,.024),(.009,.005,.010))
    # Tapered retained collar closes the former air gap; both ends seat inside the bodies.
    loft(m,"RetainingFerrule","steel",(0,.045,-.166),
         [(-.015,.030,.030),(-.012,.037,.037),(.008,.045,.045),(.021,.047,.047)])
    emitter(m,"HeatGlyph",(0,.045,-.20),.033,"amber")
    models.append(m)
    for dual in (False,True):
        k="doppel_unkrautbrenner" if dual else "unkrautbrenner"
        outlets=((-0.15,.04,-.48),(.15,.04,-.48)) if dual else ((0,.04,-.48),)
        m=Model(k,"early",(-.16,.04,-.25) if dual else None,outlets)
        grip(m)
        body(m,"Housing","ivory",(0,.047,-.075),(.17,.13,.22))
        body(m,"Badge","amber",(0,.116,-.07),(.10,.012,.08))
        for i,(x,y,z) in enumerate(outlets):
            # Geschlossene stilisierte Balken, keine Leitung für Funktionsbau.
            rod(m,f"Arm_{i}","slate",(0,.04,-.16),(x,.04,-.36),.033)
            rod(m,f"ArtRail_{i}","steel",(x,.04,-.36),(x,.04,-.45),.027)
            body(m,f"WarmFront_{i}","black",(x,.04,-.445),(.09,.08,.055))
            emitter(m,f"Glyph_{i}",(x,y,z),.035,"amber")
        if dual:
            body(m,"Brace","ivory",(0,.04,-.26),(.35,.07,.07))
            body(m,"SecondHold","black",(-.16,.04,-.25),(.07,.10,.08))
        models.append(m)
    return models


def heavy_models():
    models=[]
    items=[
      ("flammenwerfer",(-.11,.02,-.18),.42,.19,.16,"amber",.060),
      ("grosser_flammenwerfer",(-.17,.04,-.31),.60,.26,.23,"amber",.084),
      ("lava_gun",(-.14,.03,-.23),.53,.21,.17,"amber",.046),
      ("lavawerfer",(-.14,.03,-.23),.46,.25,.23,"amber",.086),
      ("plasmapistole",None,.26,.14,.12,"plasma",.043),
      ("plasmagewehr",(-.13,.03,-.24),.56,.19,.16,"plasma",.049),
      ("plasmawerfer",(-.13,.03,-.24),.57,.29,.26,"plasma",.093),
    ]
    for key,left,length,width,h,glow,lip in items:
        # Absichtlich fantasiehafte, massive Requisite statt technischer Waffe.
        nozzle=(0,.06,-length)
        m=Model(key,"heavy",left,(nozzle,))
        grip(m)
        center=(0,.055,-length*.37)
        body(m,"Shell","slate",center,(width,h,length*.77))
        body(m,"TopShield","ivory",(0,.06+h*.40,-length*.38),(width*.80,h*.25,length*.56))
        for i,x in enumerate((-width*.49,width*.49)):
            body(m,f"ArtSide_{i}","black",(x,.055,-length*.35),(.024,h*.64,length*.50))
            for j in range(3):
                body(m,f"Graphic_{i}_{j}",glow,(x+math.copysign(.016,x),.055,-length*(.20+j*.12)),(.010,h*.34,length*.045))
        body(m,"FrontTrim","steel",(0,.06,-length+.090),(width*.72,h*.70,.10))
        body(m,"FrontShroud","black",(0,.06,-length+.053),(max(lip*2.35,.10),max(lip*2.35,.10),.060))
        emitter(m,"LightGlyph",nozzle,lip,glow)
        if key == "lava_gun":
            body(m,"LongAccent","amber",(0,.06+h*.40,-length*.69),(width*.42,h*.15,length*.21))
        if key in ("flammenwerfer","grosser_flammenwerfer"):
            body(m,"ArtFrame","brass",(0,.06-h*.45,-length*.44),(width*.90,h*.23,length*.43))
        if key in ("plasmagewehr","plasmawerfer"):
            body(m,"PulseCrown","plasma",(0,.06+h*.52,-length*.43),(width*.50,h*.10,length*.24))
        if key=="lavawerfer":
            body(m,"FurnaceBadge","amber",(0,.06+h*.52,-length*.38),(width*.58,h*.12,length*.20))
        if left is not None:
            body(m,"SecondHold","black",left,(.075,.095,.09))
            body(m,"SecondHoldSaddle","steel",(left[0]*.63,left[1]+.01,left[2]),(.10,.08,.10))
        if key in ("grosser_flammenwerfer","plasmawerfer","lavawerfer"):
            # Große, kantig eingefasste Farbfelder als Gewichtssilhouette.
            body(m,"RearBlock","ivory",(0,.075,.055),(width*.83,h*.84,.14))
            body(m,"WeightBadge",glow,(0,.075,.129),(width*.50,h*.44,.012))
        models.append(m)
    return models


def png(path, width, height, data):
    def chunk(tag, content):
        return struct.pack(">I",len(content))+tag+content+struct.pack(">I",zlib.crc32(tag+content)&0xffffffff)
    rows=b"".join(b"\0"+data[i*width*3:(i+1)*width*3] for i in range(height))
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",width,height,8,2,0,0,0))
                     +chunk(b"IDAT",zlib.compress(rows,9))+chunk(b"IEND",b""))


def render_sheet(models):
    # Zwei Ansichten pro Modell, orthogonale Software-Vorschau mit Streiflicht.
    # Gleiche Assets wie im GLB; kein In-Engine- oder Fingerkontakt-Nachweis.
    cols=4; tilew=280; tileh=190
    views=[(1.0,.62,1.30),(-1.0,.30,-1.30)]
    rows=(len(models)*2+cols-1)//cols
    width,height=cols*tilew,rows*tileh
    data=bytearray([23,31,42]*(width*height))
    depth=[-float("inf")]*(width*height)
    svg=[f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><rect width="100%" height="100%" fill="#171f2a"/>']
    for i,m in enumerate(models):
        for v,view in enumerate(views):
            idx=i*2+v; x0=(idx%cols)*tilew;y0=(idx//cols)*tileh
            forward=norm(view); right=norm(cross((0.,1.,0.),forward)); up=cross(forward,right)
            verts=[p for _,_,vs,_,_ in m.parts for p in vs]
            xs=[dot(p,right) for p in verts];ys=[dot(p,up) for p in verts]
            midx=(max(xs)+min(xs))*.5;midy=(max(ys)+min(ys))*.5
            scale=min((tilew-30)/max(.001,max(xs)-min(xs)),(tileh-33)/max(.001,max(ys)-min(ys)))
            def proj(p): return (x0+tilew*.5+(dot(p,right)-midx)*scale,
                                 y0+tileh*.5-(dot(p,up)-midy)*scale,dot(p,forward))
            tris=[]
            light=norm((-.35,.85,.58))
            for _,mat,vs,ts,_ in m.parts:
                c,_,_,em=MAT[mat]
                for a,b,d in ts:
                    p,q,r=vs[a],vs[b],vs[d]
                    n=norm(cross(sub(q,p),sub(r,p)))
                    if dot(n,forward)<0: continue
                    s=.36+.64*max(0.,dot(n,light))
                    color=[int(255*min(1.,max(0.,c[k]*s+(.25*em[k] if em else 0)))**.455) for k in range(3)]
                    z=dot(mul(add(add(p,q),r),1/3),forward)
                    tris.append((z,proj(p),proj(q),proj(r),color))
            tris.sort(key=lambda t:t[0])
            for _,a,b,c,col in tris:
                svg.append(f'<polygon points="{a[0]:.1f},{a[1]:.1f} {b[0]:.1f},{b[1]:.1f} {c[0]:.1f},{c[1]:.1f}" fill="rgb({col[0]},{col[1]},{col[2]})"/>')
                # Scanline-Füllung mit interpoliertem Tiefenpuffer.
                lo=max(y0,int(math.ceil(min(a[1],b[1],c[1]))))
                hi=min(y0+tileh-1,int(math.floor(max(a[1],b[1],c[1]))))
                for y in range(lo,hi+1):
                    xx=[]
                    for p,q in ((a,b),(b,c),(c,a)):
                        if p[1]!=q[1] and min(p[1],q[1])<=y<max(p[1],q[1]):
                            t=(y-p[1])/(q[1]-p[1])
                            xx.append((p[0]+(q[0]-p[0])*t,p[2]+(q[2]-p[2])*t))
                    if len(xx)<2:continue
                    xx.sort()
                    (l,zl),(r,zr)=xx[0],xx[-1]
                    xa=max(x0,math.ceil(l));xb=min(x0+tilew-1,math.floor(r))
                    if xb>=xa:
                        step=(zr-zl)/(r-l) if r!=l else 0
                        color=bytes(col)
                        for x in range(xa,xb+1):
                            pix=y*width+x
                            z=zl+step*(x-l)
                            if z>depth[pix]:
                                depth[pix]=z
                                k=pix*3
                                data[k:k+3]=color
            svg.append(f'<text x="{x0+9}" y="{y0+tileh-7}" fill="#b9c9d7" font-size="12" font-family="sans-serif">{m.key} / {"Front" if v==0 else "Rueckseite"}</text>')
    svg.append("</svg>")
    family=models[0].family
    p=ROOT/family
    (p/"kontaktbogen.svg").write_text("".join(svg),encoding="utf-8")
    png(p/"kontaktbogen.png",width,height,data)


if __name__=="__main__":
    for group in (early_models(),heavy_models()):
        for model in group:
            model.export()
        render_sheet(group)
        print(group[0].family, [m.key for m in group])
