"""E151 original decorative trim bindings on existing GLB primitives.

No geometry added; named, non-functional ornamental faces only. Existing vertex
positions, normals, topology, node hierarchy and anchors are preserved exactly.
The authored panel/ceramic/lens groups bind at real component/face boundaries.
"""
from pathlib import Path
import math, struct, json, os, copy, sys

ROOT=Path(__file__).resolve().parents[4]
COMMON="common"
TECH="tech"

def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def mul(a,x): return tuple(v*x for v in a)
def length(a): return math.sqrt(dot(a,a))
def unit(a):
    s=length(a)
    if s<1e-10: raise ValueError("Degenerate direction")
    return mul(a,1/s)
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def bounds(points):
    return tuple(min(v[i] for v in points) for i in range(3)),tuple(max(v[i] for v in points) for i in range(3))
def center(points):
    a,b=bounds(points);return tuple((a[i]+b[i])*.5 for i in range(3))

# (semantic name, atlas, stripe, chart, color role). None = original component.
def spec(family,key,name):
    role="Plasma" if key.startswith("plasma") else "Warm"
    if family in ("early","heavy"):
        if key in ("feuerstock","bunsenbrenner"): return None
        if name.endswith("Glyph") and name!="HeatGlyph": return ("E151_OpticalCore_"+role,None,None,"original",role)
        if name.endswith("Trim") and (name.startswith("LightGlyph") or name.startswith("WarmGlyph") or name.startswith("Glyph_")):
            return ("E151_OpticalRing_"+role,TECH,3,"torus",role)
        if name in ("RoundedHeater","Housing"):
            sheet=TECH if key=="sturmfeuerzeug" else COMMON
            return ("E154_SootExterior_"+sheet,sheet,0,"box",None)
        if name=="Shell": return ("E154_SootExterior_tech",TECH,0,"box",None)
        if name in ("TopShield","RearBlock"):
            return ("E151_Ceramic",TECH,2,"box",None)
        if name in ("ArtCap","FrontTrim") or name.startswith("ArtRail_"):
            return ("E154_HeatFinish",COMMON,3,"cylinder_z" if name.startswith("ArtRail_") else "box",None)
        if name in ("Badge","ColoredBadge","WeightBadge","FurnaceBadge","LongAccent","PulseCrown") or name.startswith("Graphic_"):
            # Existing colored lens or witness tab, never a new floating decal.
            return ("E151_OpticalStrip_"+role,TECH,1,"lens",role)
        if name.startswith("ArtSide_"): return ("E151_ExteriorPanel",TECH,0,"box",None)
    if family=="bots" and key in ("kleiner_roboter","grosser_roboter"):
        if name=="Maintenance panel": return ("E151_ExteriorPanel",TECH,0,"top",None)
        if name=="Insulated hull": return ("E151_Enamel",COMMON,0,"box",None)
        if name=="Heat module": return ("E154_SootExterior_tech",TECH,0,"box",None)
        if name=="Fictional glow outlet": return ("E151_OpticalRing_Warm",TECH,3,"cylinder_z","Warm")
        if name=="Module top collar": return ("E154_HeatFinish",COMMON,3,"cylinder_y",None)
    if family=="supply":
        if name in ("Pipe barrel","Protective riser","Connection sleeve"):
            return ("E154_CondensationOuter",None if key=="pipe" else TECH,0,"pipe_y" if key=="pipe" else ("coupling_y" if key=="coupling" else "cylinder_y"),None)
        if name in ("Flanged junction","Junction block","Control enclosure","Inset service panel"):
            return ("E151_ExteriorPanel",TECH,0,"box",None)
        if name in ("Embedded footing","Anchored base","Ground sled","Top cover","Control enclosure","Pivot clevis","Support clamp"):
            return ("E151_Industrial",COMMON,0,"top" if name=="Top cover" else "box",None)
        if name=="Insulated case":return ("E151_Ceramic",TECH,2,"box",None)
        if name in ("Recessed gauge","Status frame","Display surround"):
            # The existing UI glyph/display covers their central face. Keep the
            # original display separately; trim only this physical frame.
            return ("E151_OpticalStrip_Teal",TECH,1,"lens","Teal")
    return None

def read(path):
    raw=Path(path).read_bytes();n=struct.unpack_from("<I",raw,12)[0]
    return json.loads(raw[20:20+n]),bytearray(raw[28+n:])

def write(path,d,b):
    b.extend(bytes(-len(b)%4));d["buffers"][0]["byteLength"]=len(b)
    data=json.dumps(d,separators=(",",":"),ensure_ascii=True).encode();data+=b" "*(-len(data)%4)
    Path(path).write_bytes(struct.pack("<4sII",b"glTF",2,28+len(data)+len(b))+struct.pack("<I4s",len(data),b"JSON")+data+struct.pack("<I4s",len(b),b"BIN\0")+b)

def process(path):
    path=Path(path);family,key=path.parent.name,path.stem
    doc,buf=read(path)
    if family=="early" and key in ("bunsenbrenner","feuerstock"):return 0
    if "textures" in doc or any(m.get("name", "").startswith(("E151_", "E154_")) for m in doc["materials"]):
        raise ValueError(f"{path}: only bind a freshly exported untextured model")
    matcache={}; imagecache={}; changed=0
    def load(i,count):
        a=doc['accessors'][i];v=doc['bufferViews'][a['bufferView']]
        assert a['componentType']==5126 and not v.get("byteStride")
        off=v.get('byteOffset',0)+a.get('byteOffset',0)
        return list(struct.iter_unpack('<'+'f'*count,buf[off:off+4*count*a['count']]))
    def add(data,n,limits=False):
        assert len(data)>0
        while len(buf)%4:buf.append(0)
        off=len(buf);buf.extend(b''.join(struct.pack('<'+'f'*n,*v) for v in data))
        vi=len(doc['bufferViews']);doc['bufferViews'].append(dict(buffer=0,byteOffset=off,byteLength=len(buf)-off,target=34962))
        a=dict(bufferView=vi,componentType=5126,count=len(data),type=f"VEC{n}")
        if limits:
            a['min']=[min(p[i] for p in data) for i in range(n)]
            a['max']=[max(p[i] for p in data) for i in range(n)]
        ai=len(doc['accessors']);doc['accessors'].append(a);return ai
    def tex(sheet,name):
        k=sheet,name
        if k not in imagecache:
            doc.setdefault('samplers',[dict(magFilter=9729,minFilter=9987,wrapS=10497,wrapT=33071)])
            images=doc.setdefault('images',[]);textures=doc.setdefault('textures',[])
            uri=os.path.relpath(ROOT/'assets/materials/trims'/sheet/f"{name}.png",path.parent).replace(os.sep,"/")
            assert (path.parent/uri).is_file()
            images.append(dict(uri=uri));imagecache[k]=len(textures);textures.append(dict(source=len(images)-1,sampler=0))
        return imagecache[k]
    def material(s,old,passive=False):
        semantic,sheet,row,chart,role=s
        ck=(semantic,sheet,role,old if sheet is None or passive else None,passive)
        if ck in matcache:return matcache[ck]
        if sheet is None or passive:
            m=copy.deepcopy(doc['materials'][old])
            m['name']=semantic if not passive else "E151_Passive_"+m['name']
            # No permanently glowing legacy face left behind an active optical part.
            if role:m['emissiveFactor']=[0,0,0]
        else:
            m=dict(name=semantic,pbrMetallicRoughness=dict(baseColorTexture=dict(index=tex(sheet,'base_color')),metallicRoughnessTexture=dict(index=tex(sheet,'orm')),metallicFactor=1,roughnessFactor=1),normalTexture=dict(index=tex(sheet,'normal'),scale=.65),occlusionTexture=dict(index=tex(sheet,'orm'),strength=.75))
            if role:
                m['emissiveTexture']=dict(index=tex(sheet,'emissive'))
                m['emissiveFactor']=[0,0,0]
        mid=len(doc['materials']);doc['materials'].append(m);matcache[ck]=mid
        return mid
    def planar_uv(points,n,row,sheet,chart):
        # Original plane normal and an orthonormal basis: no axis-foreshortening.
        axes=[(1,0,0),(0,1,0),(0,0,1)]
        choices=[]
        for a in axes:
            u=sub(a,mul(n,dot(a,n)))
            if length(u)<.01:continue
            u=unit(u);v=unit(cross(n,u))
            pu=[dot(p,u) for p in points];pv=[dot(p,v) for p in points]
            span=max(pu)-min(pu);short=max(pv)-min(pv)
            choices.append((span/max(short,1e-6),u,v,span,short,(min(pu)+max(pu))/2,(min(pv)+max(pv))/2))
        _,u,v,long,short,ox,oy=max(choices,key=lambda x:x[0])
        density=min(1024.,88./max(short,1e-6))
        if chart=='lens':
            # Lens panel fits one well-readable strip. Isotropic scale, not a squeezed rectangle.
            density=min(2048.,104./max(long,1e-6),86./max(short,1e-6))
            off=60
        elif row==0: off=57 if sheet==COMMON else 83
        elif row==1: off=26
        elif row==2: off=80
        else: off=144
        return [((off+(dot(p,u)-ox)*density)/512,(row*128+64+(dot(p,v)-oy)*density)/512) for p in points]
    def cyl_uv(tri,allpos,row,chart):
        c=center(allpos);axis=1 if chart.endswith('_y') else 2
        radial=[i for i in range(3) if i!=axis]
        def rel(p):return sub(p,c)
        a=[math.atan2(rel(p)[radial[1]],rel(p)[radial[0]])/math.tau for p in tri]
        a=[x+round(a[0]-x) for x in a]
        lo,hi=bounds(allpos);axlen=hi[axis]-lo[axis]
        rad=max((hi[j]-lo[j])/2 for j in radial)
        if chart=="pipe_y":
            # Barrel length is runtime-scaled 1-10m. Keep original plain coating
            # rather than stretching an ornamental image; UV marks the actual
            # outer surface for E154's local wear mask.
            return [(t,(row*128+16.5+95*(p[axis]-lo[axis])/max(axlen,1e-6))/512) for p,t in zip(tri,a)]
        physical_radius=rad*(.2 if chart=="coupling_y" else 1.)
        physical_axlen=axlen*(.2 if chart=="coupling_y" else 1.)
        circumference=physical_radius*math.tau
        period=64 if row==3 else 128
        if physical_axlen>circumference:
            # Long fixed riser: U follows the axial direction, V spans the
            # circumference exactly; single seam on the round jacket.
            phase=[x+.5 for x in a]
            if min(phase)<-1e-4:phase=[x+1 for x in phase]
            if max(phase)>1.0001:phase=[x-1 for x in phase]
            density=95/max(circumference,1e-6)
            return [((p[axis]-lo[axis])*physical_axlen/axlen*density/512,(row*128+16.5+95*max(0.,min(v,1.)))/512) for p,v in zip(tri,phase)]
        density=min(1024.,88./max(physical_axlen,1e-6))
        turns=max(1,round(circumference*density/period))*period/512
        return [(t*turns,(row*128+64+(p[axis]-c[axis])*physical_axlen/axlen*density)/512) for p,t in zip(tri,a)]
    def torus_uv(tri,allpos,row):
        c=center(allpos);p=[sub(v,c) for v in allpos];r=[math.hypot(v[0],v[1]) for v in p];R=(min(r)+max(r))/2
        q=[sub(v,c) for v in tri]
        a=[math.atan2(v[1],v[0])/math.tau for v in q];a=[x+round(a[0]-x) for x in a]
        # Map major circle periodically. Tube cross section has its own seam
        # at the back-facing inner notch; choose a per-triangle unwrap.
        th=[(math.atan2(v[2],math.hypot(v[0],v[1])-R)+math.pi)/math.tau for v in q]
        th=[x+round(th[0]-x) for x in th]
        # The mesh uses 10 radial positions incl. exact seam; shift as a group
        # into the local band, rather than wrapping/crossing other atlas rows.
        if min(th)<-1e-4:th=[x+1 for x in th]
        if max(th)>1.0001:th=[x-1 for x in th]
        assert min(th)>=-1e-4 and max(th)<=1.0001,(min(th),max(th))
        tube=max((max(r)-min(r))/2,1e-4)
        repeat=max(2,round(math.sqrt(max(R*R-tube*tube,1e-8))/tube*95/64))*64/512
        return [(u*repeat,(row*128+16.5+95*max(0.,min(v,1.)))/512) for u,v in zip(a,th)]
    for mesh in doc['meshes']:
        rule=spec(family,key,mesh['name'])
        if rule is None:continue
        sem,sheet,row,chart,role=rule
        new=[]
        for p in mesh['primitives']:
            a=p['attributes'];old=p['material']
            if chart=="original":
                p['material']=material(rule,old);new.append(p);changed+=1;continue
            pos=load(a['POSITION'],3);norms=load(a['NORMAL'],3)
            assert len(pos)==len(norms) and len(pos)%3==0
            if 'indices' in p:
                acc=doc['accessors'][p['indices']];v=doc['bufferViews'][acc['bufferView']]
                assert acc['componentType']==5125
                off=v.get("byteOffset",0)+acc.get("byteOffset",0)
                assert [v[0] for v in struct.iter_unpack('<I',buf[off:off+acc['count']*4])]==list(range(len(pos)))
            assert set(a)=={"POSITION","NORMAL"}, (mesh['name'],a)
            c=center(pos)
            # Binding by actual semantic surfaces. Keep hidden/inner cylindrical wall
            # and physical bevels on their own original finish; no overlapping triangles.
            groups={};rest=[]
            for i in range(0,len(pos),3):
                n=norms[i]
                if chart in ("cylinder_y","cylinder_z","pipe_y","coupling_y"):
                    axis=1 if chart.endswith('_y') else 2
                    rad=[j for j in range(3) if j!=axis]
                    q=tuple(sum(pos[i+k][j]-c[j] for k in range(3))/3 for j in rad)
                    valid=abs(n[axis])<.15 and sum(q[k]*n[j] for k,j in enumerate(rad))>0
                elif chart=="torus":valid=True
                elif chart=="top":valid=n[1]>.995
                else:
                    # Main physical faces only; decorative panel is not painted onto the lip.
                    valid=max(abs(x) for x in n)>.995
                    if chart=="lens":
                        # Only broad optical face; material on hidden edges remains passive.
                        _,hi=bounds(pos);lo,_=bounds(pos);thin=min(range(3),key=lambda j:hi[j]-lo[j])
                        valid=abs(n[thin])>.995
                if valid:
                    k=tuple(round(x,5) for x in n)
                    groups.setdefault(k,[]).append(i)
                else:rest.append(i)
            if not groups:
                if role:p["material"]=material(rule,old,True)
                new.append(p);continue
            cp=[];cn=[];uv=[];tans=[]
            for g,ids in groups.items():
                points=[v for i in ids for v in pos[i:i+3]]
                pu=None if chart in ("torus","cylinder_y","cylinder_z","pipe_y","coupling_y") else planar_uv(points,unit(g),row,sheet,chart)
                for j,i in enumerate(ids):
                    tri=pos[i:i+3];n=norms[i]
                    if chart=="torus":u=torus_uv(tri,pos,row)
                    elif chart in ("cylinder_y","cylinder_z","pipe_y","coupling_y"):u=cyl_uv(tri,pos,row,chart)
                    else:u=pu[j*3:j*3+3]
                    assert all(row*128+15.99<=v*512<=row*128+112.01 for _,v in u),(mesh['name'],u)
                    e0=sub(tri[1],tri[0]);e1=sub(tri[2],tri[0]);s0,t0=sub(u[1],u[0]);s1,t1=sub(u[2],u[0]);det=s0*t1-s1*t0
                    assert abs(det)>1e-12,(key,mesh['name'],chart,u)
                    t=unit(mul(sub(mul(e0,t1),mul(e1,t0)),1/det));bt=mul(sub(mul(e1,s0),mul(e0,s1)),1/det)
                    handed=1 if dot(cross(n,t),bt)>0 else -1
                    cp.extend(tri);cn.extend(norms[i:i+3]);uv.extend(u);tans.extend([(*t,handed)]*3)
            # Existing exact triangles are redistributed, never overdrawn. Each
            # original vertex of the selected/original subgroups remains exact.
            pa=dict(POSITION=add(cp,3,True),NORMAL=add(cn,3),TEXCOORD_0=add(uv,2),TANGENT=add(tans,4))
            new.append(dict(attributes=pa,mode=4,material=material(rule,old)))
            if rest:
                rp=[v for i in rest for v in pos[i:i+3]];rn=[v for i in rest for v in norms[i:i+3]]
                new.append(dict(attributes=dict(POSITION=add(rp,3,True),NORMAL=add(rn,3)),mode=4,material=material(rule,old,True) if role else old))
            changed+=1
        mesh['primitives']=new
    if changed:write(path,doc,buf)
    return changed

def main():
    paths=sorted((ROOT/'assets/models/early').glob('*.glb'))+sorted((ROOT/'assets/models/heavy').glob('*.glb'))+[ROOT/'assets/models/bots'/f'{k}.glb' for k in ('kleiner_roboter','grosser_roboter')]+sorted((ROOT/'assets/models/supply').glob('*.glb'))
    for p in paths:
        n=process(p)
        if n:print(f"{p.relative_to(ROOT)}: {n} original regions bound")
if __name__=="__main__":main()
