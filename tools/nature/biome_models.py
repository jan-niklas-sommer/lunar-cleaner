#!/usr/bin/env python3
"""E107 original stylized biome forms. No external inputs; CC0-1.0.
Rebuild addon models and append their exact provenance to the E92 manifest.
"""
import json
import math
import struct
from pathlib import Path
from import_nature import cross, dot, sub, unit, sha, quote

ROOT=Path(__file__).resolve().parents[2]
MARK="# E107 ORIGINAL BIOME ADDITIONS"
# Linear glTF base color factors from deliberately muted sRGB art palettes.
def color(rgb):
    return [((x/255+.055)/1.055)**2.4 if x/255>.04045 else x/255/12.92 for x in rgb]+[1.]

MATERIALS={
    "stem":((138,151,145),.92,False),"root":((105,118,111),.96,False),
    "cap_teal":((83,129,130),.88,False),"cap_purple":((119,111,139),.88,False),
    "cap_copper":((153,119,96),.92,False),"rim":((126,151,144),.94,False),
    "gill":((161,157,133),.98,False),"gill_shadow":((104,119,116),.97,False),
    "basalt":((61,75,82),.9,False),"basalt_dark":((43,56,65),.94,False),
    "basalt_ash":((88,97,96),.96,False),"basalt_rust":((106,90,81),.94,False),
    "dry_blade":((161,155,108),.97,True),"dry_tip":((197,185,132),.96,True),
    "reed":((101,134,113),.94,True),"reed_tip":((149,156,111),.94,True),
}

class Form:
    def __init__(self,key):
        self.key=key; self.primitives={}
    def tri(self,a,b,c,mat):
        v=cross(sub(b,a),sub(c,a))
        if dot(v,v)<1e-14:return
        n=unit(v)
        dst=self.primitives.setdefault(mat,[])
        # Flat triangles honor the faceted CC0 surroundings. UVs explicit,
        # even though the original material forms need no external textures.
        for p in (a,b,c): dst.append((p,n,(p[0]*.2+.5,p[2]*.2+.5)))
    def quad(self,a,b,c,d,mat):
        self.tri(a,b,c,mat);self.tri(a,c,d,mat)
    def rings(self,profiles,n,seed,material):
        """Profiles bottom→top; (cx,y,cz,radius,radial irregularity).
        Smooth-shaped but faceted polygon surfaces, caps closed, true pivot."""
        rings=[]
        for j,(cx,y,cz,r,irreg) in enumerate(profiles):
            row=[]
            for i in range(n):
                t=i*math.tau/n
                k=1+irreg*(.53*math.sin(3*t+seed)+.29*math.cos(5*t-seed*.6)+.18*math.sin(2*t+j*.5))
                row.append((cx+r*k*math.cos(t),y+(r*irreg*.1*math.sin(3*t+seed) if r else 0),cz+r*k*math.sin(t)))
            rings.append(row)
        for j,(lo,hi) in enumerate(zip(rings,rings[1:])):
            for i in range(n):
                v=(i+1)%n;mat=material(j,i) if callable(material) else material
                self.quad(lo[i],hi[i],hi[v],lo[v],mat)
    def output(self,out):
        doc={"asset":{"version":"2.0","generator":"Eisplanet E107 original CC0 biome forms"},
         "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"name":"Ground","children":[1]},{"name":self.key,"mesh":0}],
         "meshes":[{"name":self.key,"primitives":[]}],"materials":[],"buffers":[{}],"bufferViews":[],"accessors":[],"images":[],"textures":[]}
        data=bytearray();all_p=[];triangles=0
        def add(rows,fmt,typ,target):
            data.extend(b'\0'*((-len(data))%4));start=len(data)
            data.extend(b''.join(struct.pack("<"+fmt,*r) for r in rows))
            idx=len(doc["bufferViews"]);doc["bufferViews"].append({"buffer":0,"byteOffset":start,"byteLength":len(data)-start,"target":target})
            acc={"bufferView":idx,"componentType":5125 if fmt=="I" else 5126,"count":len(rows),"type":typ}
            if typ=="VEC3":
                acc["min"]=[min(r[i] for r in rows) for i in range(3)];acc["max"]=[max(r[i] for r in rows) for i in range(3)]
            doc["accessors"].append(acc);return len(doc["accessors"])-1
        for mat,rows in self.primitives.items():
            rgb,rough,double=MATERIALS[mat];i=len(doc["materials"])
            doc["materials"].append({"name":mat,"alphaMode":"OPAQUE","doubleSided":double,
              "pbrMetallicRoughness":{"baseColorFactor":color(rgb),"metallicFactor":0.,"roughnessFactor":rough}})
            p,n,uv=map(list,zip(*rows));all_p.extend(p);triangles+=len(p)//3
            # Distinct normals per face require separate vertices, but no
            # runtime primitive generation. Shared GLB Mesh/Material handles.
            attributes={"POSITION":add(p,"3f","VEC3",34962),"NORMAL":add(n,"3f","VEC3",34962),"TEXCOORD_0":add(uv,"2f","VEC2",34962)}
            doc["meshes"][0]["primitives"].append({"attributes":attributes,"indices":add([(i,) for i in range(len(p))],"I","SCALAR",34963),"material":i,"mode":4})
        doc["buffers"][0]["byteLength"]=len(data)
        j=json.dumps(doc,separators=(",",":")).encode();j+=b" "*((-len(j))%4)
        blob=struct.pack("<5I",0x46546c67,2,28+len(j)+len(data),len(j),0x4e4f534a)+j+struct.pack("<2I",len(data),0x004e4942)+data
        f=out/"models"/(self.key+".glb");f.parent.mkdir(exist_ok=True,parents=True);f.write_bytes(blob)
        lo=[min(p[i] for p in all_p) for i in range(3)];hi=[max(p[i] for p in all_p) for i in range(3)]
        return dict(key=self.key,path="nature/models/"+f.name,ground_anchor="Ground",height_m=round(hi[1],4),footprint_radius_m=round(max(math.hypot(p[0],p[2]) for p in all_p),4),
         min_y_m=round(lo[1],4),bounds_min_m=[round(x,4) for x in lo],bounds_max_m=[round(x,4) for x in hi],triangles=triangles,source_id="E107_original",source_node=self.key,sha256=sha(blob))

def fungus(form,x,z,h,r,lean,seed,cap):
    # Slightly bent flaring stalk, neck/cap structurally joined. Gill radial
    # ridges taper into the stem, no detached floating ornamental shapes.
    n=14
    y0=-.014*h; sx=.11*h; cx=x+lean[0];cz=z+lean[1]
    form.rings([
       (x,y0,z,0,0),(x,y0,z,sx*.88,.12),(x,.055*h,z,sx*1.05,.14),
       (x+lean[0]*.12,.18*h,z+lean[1]*.12,sx*.76,.06),
       (x+lean[0]*.48,.46*h,z+lean[1]*.48,sx*.59,.06),
       (cx,.73*h,cz,sx*.64,.07),(cx,.81*h,cz,sx*.91,.06),(cx,.85*h,cz,0,0)
    ],n,seed,lambda j,i:"root" if j<2 else "stem")
    # Cup/dome profile gives distinctive cap silhouette and undercut.
    form.rings([
        (cx,.785*h,cz,0,0),(cx,.775*h,cz,sx*.85,.04),
        (cx,.765*h,cz,r*.68,.09),(cx,.73*h,cz,r*.93,.12),
        (cx,.765*h,cz,r,.105),(cx,.852*h,cz,r*.94,.09),
        (cx,.94*h,cz,r*.64,.08),(cx,h,cz,r*.20,.05),(cx,1.008*h,cz,0,0)
    ],20,seed+.8,lambda j,i:"gill" if j<2 else "gill_shadow" if j==2 else "rim" if j==3 else cap)
    # Radial shallow gill fins are physical folds directly beneath cap.
    for i in range(18):
        t=i*math.tau/18+seed*.12;v=(i+.28)*math.tau/18+seed*.12
        def at(rad,y,q):return(cx+rad*math.cos(q),y,cz+rad*math.sin(q))
        a=at(sx*.86,.772*h,t);b=at(r*.80,.735*h,t);c=at(r*.58,.729*h,v);d=at(sx*.86,.770*h,v)
        form.quad(a,b,c,d,"gill");form.quad(d,c,b,a,"gill_shadow")

def basalt(form,x,z,h,r,seed,lean):
    # Tilted irregular multi-sided columns, with genuine chipped shoulders
    # and contrasting broken ash/oxide bands. Each profile is closed.
    n=5+int(seed*13)%3
    form.rings([
        (x,-.025,z,0,0),(x,-.025,z,r*1.06,.10),
        (x,.21*h,z,r,.10),(x+lean[0]*.3,.52*h,z+lean[1]*.3,r*.94,.12),
        (x+lean[0]*.7,.73*h,z+lean[1]*.7,r*.83,.14),
        (x+lean[0],.93*h,z+lean[1],r*.66,.17),
        (x+lean[0],h,z+lean[1],r*.24,.14),(x+lean[0],h,z+lean[1],0,0)
    ],n,seed,lambda j,i:"basalt_ash" if j>=5 else "basalt_rust" if j==3 and i%3==0 else "basalt_dark" if i%3==1 else "basalt")

def tuft(form,scale,reed=False):
    for i in range(12 if reed else 10):
        t=i*2.39996323
        spread=.09*scale*(i%3+1)/3
        base=(spread*math.cos(t),-.005,spread*math.sin(t))
        h=scale*(.48+.38*((i*37%11)/10))
        bend=scale*(.15+.09*((i*11%7)/6))
        width=scale*(.034+.015*(i%3))
        # Resting, middle, taper tip. Gentle arc and twisted edges.
        across=(-math.sin(t)*width,0,math.cos(t)*width)
        stem=(base[0]+bend*.3*math.cos(t),h*.52,base[2]+bend*.3*math.sin(t))
        tip=(base[0]+bend*math.cos(t),h,base[2]+bend*math.sin(t))
        add=lambda p,v,s:tuple(x+s*y for x,y in zip(p,v))
        a=add(base,across,-.55);b=add(base,across,.55)
        c=add(stem,across,.75);d=add(stem,across,-.65)
        form.quad(a,b,c,d,"reed" if reed else "dry_blade")
        form.tri(d,c,tip,"reed_tip" if reed else "dry_tip")

def append_originals(out:Path):
    forms=[]
    a=Form("fungus_spire");fungus(a,-.08,0,3.8,1.28,(.29,-.13),1.2,"cap_teal");fungus(a,.77,.31,1.55,.63,(-.13,.12),2.1,"cap_purple");forms.append((a,"tree","fungus_tree"))
    a=Form("fungus_canopy");fungus(a,0,0,3.15,1.67,(-.18,.16),.4,"cap_purple");fungus(a,-1.02,.37,1.05,.42,(.05,.04),3.7,"cap_copper");forms.append((a,"tree","fungus_tree"))
    a=Form("fungus_cluster")
    for x,z,h,r,t in [(-.23,-.09,.64,.27,0.3),(.04,.04,.90,.32,1.6),(.27,-.11,.53,.23,2.4),(-.07,.27,.39,.18,4.2),(.18,.26,.44,.17,5.5)]:
        fungus(a,x,z,h,r,(.03*math.sin(t),.04*math.cos(t)),t,"cap_copper" if t<2 else "cap_teal")
    forms.append((a,"shrub","fungus_shrub"))
    a=Form("basalt_spire")
    for x,z,h,r,t in [(-.24,.14,1.25,.33,.2),(.08,0,2.15,.42,1.2),(.46,-.08,.96,.29,2.8),(.15,.43,1.39,.31,4.2)]:
        basalt(a,x,z,h,r,t,(.12*math.sin(t),.08*math.cos(t)))
    forms.append((a,"rock","basalt"))
    a=Form("basalt_cluster")
    for x,z,h,r,t in [(-.38,.05,.74,.38,.2),(.04,-.23,1.10,.44,1.4),(.42,.03,.69,.32,3.0),(.05,.34,.47,.35,4.8)]:
        basalt(a,x,z,h,r,t,(.11*math.sin(t),.08*math.cos(t)))
    forms.append((a,"rock","basalt"))
    a=Form("dry_tuft");tuft(a,.38);forms.append((a,"groundcover","dry_grass"))
    a=Form("coastal_reed");tuft(a,.57,True);forms.append((a,"groundcover","reed"))
    source_path=Path(__file__).resolve()
    source=dict(id="E107_original",creator="Eisplanet / original procedural forms",license="CC0-1.0",release="E107",
        page="repo:tools/nature/biome_models.py",download="repo:tools/nature/biome_models.py",license_evidence="https://creativecommons.org/publicdomain/zero/1.0/",
        source_file="tools/nature/biome_models.py",source_bytes=source_path.stat().st_size,sha256=sha(source_path.read_bytes()))
    section="\n"+MARK+"\n\n[[sources]]\n"+"\n".join(f"{k} = {quote(v)}" for k,v in source.items())+"\n"
    for shape,kind,family in forms:
        row=shape.output(out);row.update(kind=kind,family=family)
        section+="\n[[models]]\n"+"\n".join(f"{k} = {quote(v)}" for k,v in row.items())+"\n"
        print(row["key"],row["triangles"],row["height_m"],row["footprint_radius_m"],flush=True)
    file=out/"manifest.toml";text=file.read_text(encoding="utf-8").split(MARK,1)[0].rstrip()
    file.write_text(text+"\n"+section,encoding="utf-8",newline="\n")

if __name__=="__main__":
    append_originals(ROOT/"assets"/"nature")
