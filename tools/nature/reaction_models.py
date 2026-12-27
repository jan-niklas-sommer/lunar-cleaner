#!/usr/bin/env python3
"""E202 original geothermal forms. Reproducible, no imported assets.

Metres, glTF +Y up, radial GroundAnchor, genuine closed continuous shells.
All colour bands and emissive areas share the same triangulated surface:
no duplicate overlays, decorative floating pieces or hidden coincident faces.
`--check` verifies committed binary content; `--proof` renders actual GLB
triangles with a small offline CPU rasterizer (not an in-game witness).
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import math
import re
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/nature/reactions"
SOURCE = "tools/nature/reaction_models.py"
TAU = math.tau


def lerp(a, b, t):
    return tuple(x * (1 - t) + y * t for x, y in zip(a, b))


def lin(rgb):
    return tuple(((v / 255 + .055) / 1.055) ** 2.4 if v / 255 > .04045 else v / 255 / 12.92 for v in rgb)


def sub(a, b): return tuple(x - y for x, y in zip(a, b))
def dot(a, b): return sum(x * y for x, y in zip(a, b))
def cross(a, b): return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])


def norm(a):
    length = math.sqrt(dot(a, a))
    if length <= 1e-10:
        raise ValueError(f"degenerate {a}")
    return tuple(v / length for v in a)


# Shared existing matte cool volcanic art palette, newly authored colour
# gradients. Glowing oranges repeat the warm cozy UI accent instead of neon.
DARK = (43, 56, 65)
STONE = (87, 100, 103)
BASALT = (61, 75, 82)
OXIDE = (146, 98, 70)
RUST = (111, 77, 65)
LAVA = (194, 66, 39)
HOT = (244, 137, 65)
COAL = (104, 49, 43)
CREAM = (255, 195, 106)

MATERIALS = {
    "weathered_basalt": (.94, (0., 0., 0.)),
    "mineral_crust": (.89, (0., 0., 0.)),
    "cooling_coals": (.78, (.055, .007, .001)),
    "molten_copper": (.64, (.40, .044, .004)),
    "molten_apricot": (.58, (.67, .13, .018)),
}


def wav(a, phase):
    return .49*math.sin(3*a+phase) + .29*math.cos(5*a-phase*.42) + .22*math.sin(2*a+.27)


class Form:
    def __init__(self, key, anchor):
        self.key = key
        self.anchor = anchor
        self.points = []
        self.tri = []

    def ring(self, n, f):
        ix = tuple(range(len(self.points), len(self.points)+n))
        self.points.extend(f(i*TAU/n) for i in range(n))
        return ix

    def pole(self, p):
        i = len(self.points)
        self.points.append(p)
        return (i,)

    def band(self, a, b, material, colors):
        # Cross-section runs from sole, along outer wall, over the lip and
        # down into the cavity. Every edge shared exactly twice.
        n = max(len(a), len(b))
        for i in range(n):
            j = (i + 1) % n
            aa, ab = a[i % len(a)], a[j % len(a)]
            ba, bb = b[i % len(b)], b[j % len(b)]
            corners = ((aa, 0), (ba, 1), (bb, 1), (ab, 0))
            for ls in ((0, 1, 2), (0, 2, 3)):
                rows = [corners[k] for k in ls]
                ids = tuple(p for p, _ in rows)
                if len(set(ids)) < 3:
                    continue
                mat = material(i)
                col = tuple(lin(colors(self.points[p], side,mat)) for p,side in rows)
                self.tri.append((ids, mat, col))


def geology(key, *, vent):
    # A bent, fractured fumarole with a craggy collar and orange recessed
    # throat versus a shallow scalloped lava pocket with cooling crust tongues.
    # The low profile is deliberate: both fit the frozen source contract at
    # 0.3m radial envelope, rather than visibly protruding through thick ice.
    n = 36 if vent else 48
    form = Form(key, (0., .045 if vent else .012, 0.))
    if vent:
        profiles = [
          # radius, height, ellipse z, x offset, radial irregularity, vertical irregularity
          (.18,-.024,.78,0.,.19,.000),
          (.235,-.015,.79,-.009,.23,.004),
          (.245,.007,.77,-.009,.24,.011),
          (.207,.036,.71,-.014,.26,.017),
          (.155,.065,.69,-.011,.28,.022),
          (.112,.088,.73,-.004,.29,.027),
          (.083,.076,.72,.001,.20,.015),
          (.061,.054,.74,.003,.15,.008),
          (.047,.025,.79,.002,.14,.003),
          (.026,.019,.78,.001,.14,.001),
        ]
        ring_colors = [DARK, DARK, BASALT, BASALT, STONE, STONE, OXIDE, RUST, COAL, HOT]
        materials = ["weathered_basalt"]*5 + ["mineral_crust"]*2 + ["cooling_coals", "molten_copper", "molten_apricot"]
        pole_height = .020
    else:
        profiles = [
          (.17,-.017,.76,.006,.12,.000),
          (.233,-.016,.79,.006,.24,.002),
          (.244,.000,.76,.002,.25,.005),
          (.223,.013,.73,.002,.24,.009),
          (.197,.015,.71,.005,.20,.008),
          (.178,.007,.72,.005,.25,.004),
          (.141,.008,.72,.007,.21,.002),
          (.104,.009,.76,.006,.25,.001),
          (.063,.0095,.85,.002,.28,.001),
          (.025,.011,.90,.001,.21,.001),
        ]
        ring_colors = [DARK, DARK, BASALT, STONE, OXIDE, COAL, LAVA, HOT, HOT, CREAM]
        materials = ["weathered_basalt"]*4 + ["mineral_crust", "cooling_coals", "molten_copper", "molten_apricot", "molten_apricot", "molten_apricot"]
        pole_height = .0115
    rings = []
    for k,(r,y,ellipse,offset,rough,h) in enumerate(profiles):
        def point(a):
            # Organic correlations across neighbouring layers, not a random
            # arrangement of primitives. Uneven exposed rim keeps readable silhouette.
            q = a + .04 * math.sin(2*a+k*.28)
            rad = r * (1 + rough*wav(q, .9 if vent else 2.6))
            crag = .45*math.sin(3*q+.2) + .25*math.cos(5*q+1.3) + .17*math.sin(q+2.2) + .13*math.cos(9*q-.3)
            if vent and k in (3,4,5):
                rift=max(0.,math.cos(5*q+.6))**4
                rad *= 1 + .12*rift
                crag += .12*rift
            if not vent and k in (3,4):
                rad *= 1 + .055*math.cos(9*q+.5)
            if not vent and k in (5,6,7,8):
                rad *= 1 + .18*math.cos(2*q+1.4) + .07*math.sin(3*q-.8)
            return (offset + rad*math.cos(q), y + h*crag, rad*ellipse*math.sin(q))
        rings.append(form.ring(n, point))
    base=form.pole((0., profiles[0][1], 0.))
    tip=form.pole((0.,pole_height,0.))
    sequence=[base]+rings+[tip]
    palette=[DARK]+ring_colors+[CREAM if not vent else HOT]
    for k, (a,b) in enumerate(zip(sequence,sequence[1:])):
        def material(i):
            if k == 0: return "weathered_basalt"
            m = materials[k-1]
            if not vent and k in (6,7,8):
                # Cooling tongues enter the lava from the rim. They are the
                # same physical surface, not layered decals susceptible to Z-fight.
                q = TAU*(i+.5)/n
                tongue=math.cos(2*q+1.35)+.27*math.sin(3*q+.7)
                if tongue > (.23,.66,.97)[k-6]: return "cooling_coals"
                if k == 6 or math.sin(3*q + k*.7) > .3: return "molten_copper"
            return m
        def colors(p, side, mat):
            a = math.atan2(p[2],p[0])
            c = palette[k + side]
            v = .48 + .26*math.sin(5*a + k*.37)+.15*math.cos(9*a-.3)
            if vent and k in (2,3,4,5):
                strata=.5+.5*math.sin(8*a+k*.5)
                c = lerp(c, OXIDE if math.sin(3*a+.9) > .78 else DARK, .39*v)
                c = lerp(c,STONE,.22*strata if k in (3,5) else .08*strata)
            elif not vent and k in (6,7,8):
                shade=COAL if math.cos(2*a+1.35) > .45 else HOT
                c=lerp(c, shade, .66*v)
                if mat=="cooling_coals":
                    c = lerp(BASALT, RUST, .30+.25*v)
                elif mat=="molten_copper":
                    c = lerp(c,LAVA,.35)
            return lerp(c, DARK if k < 5 else RUST, .08*v)
        form.band(a,b,material,colors)
    return form


def build(form):
    # One physical closed mesh; materials split primitives only as required
    # by glTF. Bake UVs and vertex colour, exact anchors are plain child nodes.
    doc={"asset":{"version":"2.0","generator":"Eisplanet E202 original natural geology"},
         "scene":0,"scenes":[{"nodes":[0]}],
         "nodes":[{"name":"GroundAnchor","children":[1,2]},
                  {"name":form.key,"mesh":0},
                  {"name":"EnvironmentSource","translation":list(form.anchor)}],
         "meshes":[{"name":form.key,"primitives":[]}],"materials":[],
         "buffers":[{}],"bufferViews":[],"accessors":[]}
    data=bytearray()
    def accessor(rows,fmt,typ,target):
        data.extend(b'\0' * (-len(data)%4)); start=len(data)
        data.extend(b''.join(struct.pack('<'+fmt,*p) for p in rows))
        v=len(doc['bufferViews']); doc['bufferViews'].append(dict(buffer=0,byteOffset=start,byteLength=len(data)-start,target=target))
        d=dict(bufferView=v,componentType=5125 if fmt=='I' else 5126,count=len(rows),type=typ)
        if typ == 'VEC3' and target == 34962:
            d.update(min=[min(p[i] for p in rows) for i in range(3)],max=[max(p[i] for p in rows) for i in range(3)])
        doc['accessors'].append(d);return len(doc['accessors'])-1
    for mat,(rough,emit) in MATERIALS.items():
        faces=[(ids,col) for ids,m,col in form.tri if m==mat]
        if not faces: continue
        ps=[]; ns=[]; uv=[]; cs=[]
        for ids,colors in faces:
            p=[form.points[i] for i in ids]
            normal=norm(cross(sub(p[1],p[0]),sub(p[2],p[0])))
            ps.extend(p); ns.extend((normal,)*3)
            uv.extend((.5+q[0]/.6,.5+q[2]/.6) for q in p)
            cs.extend(colors)
        m=len(doc['materials']);doc['materials'].append({"name":mat,"alphaMode":"OPAQUE","doubleSided":False,
            "pbrMetallicRoughness":{"baseColorFactor":[1.,1.,1.,1.],"metallicFactor":0.,"roughnessFactor":rough},"emissiveFactor":list(emit)})
        attrs={"POSITION": accessor(ps,'3f','VEC3',34962),"NORMAL": accessor(ns,'3f','VEC3',34962),
               "TEXCOORD_0":accessor(uv,'2f','VEC2',34962),"COLOR_0":accessor(cs,'3f','VEC3',34962)}
        doc['meshes'][0]['primitives'].append(dict(attributes=attrs,indices=accessor([(i,) for i in range(len(ps))],'I','SCALAR',34963),material=m,mode=4))
    doc['buffers'][0]['byteLength']=len(data)
    j=json.dumps(doc,separators=(',',':'),ensure_ascii=True).encode();j+=b' ' * (-len(j)%4)
    return struct.pack('<5I',0x46546c67,2,28+len(j)+len(data),len(j),0x4e4f534a)+j+struct.pack('<2I',len(data),0x004e4942)+data


def parse(blob):
    magic,v,total,n,chunk=struct.unpack_from('<5I',blob)
    assert (magic,v,total,chunk)==(0x46546c67,2,len(blob),0x4e4f534a)
    doc=json.loads(blob[20:20+n]);size,kind=struct.unpack_from('<2I',blob,20+n)
    data=blob[28+n:];assert (size,kind)==(len(data),0x004e4942)
    def values(i):
        a=doc['accessors'][i]; view=doc['bufferViews'][a['bufferView']]
        dims={'VEC3':3,'VEC2':2,'SCALAR':1}[a['type']]
        fmt='<'+('f' if a['componentType']==5126 else 'I')*dims
        return list(struct.iter_unpack(fmt,data[view['byteOffset']:view['byteOffset']+view['byteLength']]))
    return doc,values


def audit(key, blob):
    doc,values=parse(blob)
    assert doc['scenes'][0]['nodes']==[0] and doc['nodes'][0]=={'name':'GroundAnchor','children':[1,2]}
    assert doc['nodes'][1]=={'name':key,'mesh':0} and doc['nodes'][2]['name']=='EnvironmentSource'
    xyz=[]; triangles=[]; colors=[]; triangles_set=set(); edges=Counter(); directed=Counter(); signed_volume=0.
    for prim in doc['meshes'][0]['primitives']:
        a=prim['attributes'];p=values(a['POSITION']);ns=values(a['NORMAL']);uv=values(a['TEXCOORD_0']);c=values(a['COLOR_0'])
        assert len(p)==len(ns)==len(uv)==len(c)
        assert all(math.isfinite(f) for a in p+ns+uv+c for f in a)
        assert all(abs(dot(n,n)-1)<1e-5 for n in ns)
        assert all(0<=f<=1 for a in uv+c for f in a)
        idx=[v[0] for v in values(prim['indices'])]; assert idx and max(idx)<len(p) and len(idx)%3==0
        for i,j,k in zip(idx[::3],idx[1::3],idx[2::3]):
            face=(p[i],p[j],p[k]); n=cross(sub(face[1],face[0]),sub(face[2],face[0]));assert dot(n,n)>1e-16
            assert dot(norm(n),ns[i])>.999 and dot(norm(n),ns[j])>.999 and dot(norm(n),ns[k])>.999
            ks=tuple(sorted(face));assert ks not in triangles_set, 'duplicate face';triangles_set.add(ks)
            for u,v in zip(face,face[1:]+face[:1]):
                edges[tuple(sorted((u,v)))]+=1;directed[(u,v)]+=1
            signed_volume+=dot(face[0],cross(face[1],face[2]))/6
            triangles.append((face,(ns[i],ns[j],ns[k]),(c[i],c[j],c[k]),doc['materials'][prim['material']]))
        xyz.extend(p)
    assert all(v==2 for v in edges.values()) and all(v==1 and directed[(b,a)]==1 for (a,b),v in directed.items()), 'open/nonmanifold surface'
    assert signed_volume>0, 'inside-out'
    lo=[min(p[i] for p in xyz) for i in range(3)];hi=[max(p[i] for p in xyz) for i in range(3)]
    r=max(math.hypot(p[0],p[2]) for p in xyz)
    anchor=doc['nodes'][2]['translation']
    # Conservatively rounded UP to mm, exact actual generated GLB bounds.
    footprint_mm=math.ceil(r*1000);height_mm=math.ceil(hi[1]*1000)
    assert 0<footprint_mm<=300 and 0<height_mm<=(135 if 'vent' in key else 30)
    assert lo[1]<0<anchor[1]<hi[1] and math.hypot(anchor[0],anchor[2])<r
    record=dict(family_key=key,path='nature/reactions/'+key+'.glb',ground_anchor='GroundAnchor',visible_source_anchor='EnvironmentSource',
        footprint_mm=footprint_mm,height_mm=height_mm,bounds_min_m=lo,bounds_max_m=hi,environment_source_m=anchor,
        triangles=len(triangles),welded_vertices=len(set(xyz)),materials=len(doc['materials']),bytes=len(blob),sha256=hashlib.sha256(blob).hexdigest())
    return record,triangles


def proof(assets, path):
    import numpy as np
    from PIL import Image,ImageDraw,ImageFont
    # CPU z-buffer with orthographic camera, no Bevy or GPU usage. Render
    # the actual exported triangle positions, normals, vertex RGB and PBR
    # emission; approximate studio-style lighting, not native shader proof.
    panels=[]
    for key,triangles in assets:
      for label,eye in [('THREE-QUARTER',(.48,.52,.79)),('REVERSE LOW',(-.74,.22,-.58)),('OVERHEAD',(.06,1.,.04))]:
        sz=440; yy,xx=np.mgrid[:sz,:sz];
        image=np.zeros((sz,sz,3),float); gradient=(yy/sz)[...,None]
        image[:]=np.array([.78,.85,.84])*(1-gradient)+np.array([.60,.71,.71])*gradient
        zbuf=np.full((sz,sz),-1e9)
        E=np.array(eye);E=E/np.linalg.norm(E);up=np.array([0.,1.,0.]);right=np.cross(up,E);right/=np.linalg.norm(right);up=np.cross(E,right)
        coords=np.array([right,up,E]);scale=690
        def project(p):
            v=np.array(p)@coords.T; v[:,0]=sz*.5+v[:,0]*scale;v[:,1]=sz*.49-v[:,1]*scale;return v
        # Simple elliptical contact shadow is only background studio lighting.
        # It never conceals geometry, and the low view reveals the underside.
        center=project([(0.,-.017,0.)])[0]
        shadow=np.exp(-(((xx-center[0])/(sz*.29))**2+((yy-center[1])/(sz*(.13 if label!='OVERHEAD' else .28)))**2)*2.1)*.20
        image*=1-shadow[...,None]
        light=np.array([-.65,.80,.41]);light/=np.linalg.norm(light)
        for ps,ns,cs,m in triangles:
            if np.dot(ns[0],E)<=0: continue
            pts=project(ps); x0=max(0,int(np.floor(pts[:,0].min())));x1=min(sz,int(np.ceil(pts[:,0].max()))+1);y0=max(0,int(np.floor(pts[:,1].min())));y1=min(sz,int(np.ceil(pts[:,1].max()))+1)
            if x1<=x0 or y1<=y0:continue
            y,x=np.mgrid[y0:y1,x0:x1];x=x+.5;y=y+.5;a,b,c=pts
            den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1]);
            if abs(den)<1e-8:continue
            s=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/den;t=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/den;w=1-s-t
            depth=a[2]*s+b[2]*t+c[2]*w;zb=zbuf[y0:y1,x0:x1];mask=(s>=-1e-7)&(t>=-1e-7)&(w>=-1e-7)&(depth>zb)
            rgb=s[...,None]*np.array(cs[0])+t[...,None]*np.array(cs[1])+w[...,None]*np.array(cs[2]);diff=.34+.72*max(0.,np.dot(ns[0],light));em=np.array(m['emissiveFactor']);rgb=np.clip(rgb*diff+em*.42,0,1);rgb=np.where(rgb<=.0031308,rgb*12.92,1.055*rgb**(1/2.4)-.055)
            image[y0:y1,x0:x1][mask]=rgb[mask];zb[mask]=depth[mask]
        im=Image.fromarray(np.uint8(np.clip(image*255,0,255)));draw=ImageDraw.Draw(im);font=ImageFont.load_default(size=17);draw.text((14,12),label,fill='#173d42',font=font);panels.append(im)
    sheet=Image.new('RGB',(3*440,2*440+86),'#fff1cf');draw=ImageDraw.Draw(sheet);font=ImageFont.load_default(size=25)
    for i,im in enumerate(panels):
        x=(i%3)*440;y=(i//3)*483+43;sheet.paste(im,(x,y))
    draw.text((20,9),'E202  /  FUMAROLE - RECESSED WARM THROAT',fill='#173d42',font=font)
    draw.text((20,492),'E202  /  LAVA POCKET - COOLED CRUST & MOLTEN CENTRE',fill='#173d42',font=font)
    path.parent.mkdir(parents=True,exist_ok=True);sheet.save(path,quality=92)


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--check',action='store_true');parser.add_argument('--proof',type=Path);args=parser.parse_args()
    records=[];views=[]
    for key,vent in [('natural_geothermal_vent',True),('natural_exposed_lava_pool',False)]:
        blob=build(geology(key,vent=vent));record,triangles=audit(key,blob);records.append(record)
        f=OUT/(key+'.glb')
        if args.check: assert f.read_bytes()==blob, f'regenerated differs: {f}'
        else: f.parent.mkdir(parents=True,exist_ok=True);f.write_bytes(blob)
        views.append((key,audit(key,f.read_bytes())[1]))
        print(f"{key}: {record['footprint_mm']}mm radius, {record['height_mm']}mm high, {record['triangles']} triangles, closed/wound/anchored, SHA256 {record['sha256']}")
    data=dict(schema_version=1,source=SOURCE,source_sha256_lf=hashlib.sha256((ROOT/SOURCE).read_text(encoding='utf-8').encode('utf-8')).hexdigest(),provenance='Original project artwork; procedural authored forms; no third-party mesh, texture or image. This manifest is an authored art contract, not an accepted native implementation.',native_acceptance='pending',models=records)
    manifest=json.dumps(data,indent=2,ensure_ascii=True)+'\n';f=OUT/'manifest.json'
    if args.check:
        assert f.read_text(encoding='utf-8')==manifest,'manifest differs'
        runtime=(ROOT/'src/planet/reaction_runtime.rs').read_text(encoding='utf-8')
        for model in records:
            scope=runtime.split('family_key: "'+model['family_key']+'",',1)[1].split('},',1)[0]
            assert 'path: "'+model['path']+'"' in scope
            hexdigits=re.search(r'asset_sha256:\s*\[(.*?)\]',scope,re.S).group(1)
            assert bytes(int(h,16) for h in re.findall(r'0x([0-9a-f]{2})',hexdigits)).hex()==model['sha256']
            assert 'footprint_mm: '+str(model['footprint_mm'])+',' in scope
            assert 'height_mm: '+str(model['height_mm'])+',' in scope
            # Anchor translation is physically measured, not a graphics offset.
            assert float(re.search(r'visible_source_height_m:\s*([0-9.]+),',scope).group(1))==model['environment_source_m'][1]
        print('PASS: actual original GLB bytes, manifest and Rust runtime art registry agree.')
    else: f.write_text(manifest,encoding='utf-8',newline='\n')
    if args.proof: proof(views,args.proof)

if __name__=='__main__':main()
