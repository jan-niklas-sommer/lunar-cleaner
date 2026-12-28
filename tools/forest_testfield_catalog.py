#!/usr/bin/env python3
"""Build the permanent E286 testfield from a verified runtime asset manifest.

One current representative per family; GLB scene bounds in world metres,
including exact rest-pose skinning for equipped/posed actors. Every manifest
payload is SHA256 verified; no working-copy model or guessed geometry.
"""
import argparse
import collections
import hashlib
import itertools
import json
import math
from pathlib import Path, PurePosixPath
import re
import struct

I = (1.,0.,0.,0., 0.,1.,0.,0., 0.,0.,1.,0., 0.,0.,0.,1.)
FLOAT_TYPES = {5121:'B',5123:'H',5125:'I',5126:'f'}
ARITY = {'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}


def mul(a,b):
    return tuple(sum(a[k*4+r]*b[c*4+k] for k in range(4)) for c in range(4) for r in range(4))


def point(m,x,y,z):
    return (m[0]*x+m[4]*y+m[8]*z+m[12],m[1]*x+m[5]*y+m[9]*z+m[13],m[2]*x+m[6]*y+m[10]*z+m[14])


def local(n):
    if 'matrix' in n: return tuple(n['matrix'])
    x,y,z,w=n.get('rotation',(0,0,0,1)); a,b,c=n.get('scale',(1,1,1));u,v,t=n.get('translation',(0,0,0))
    return ((1-2*(y*y+z*z))*a,2*(x*y+w*z)*a,2*(x*z-w*y)*a,0,
            2*(x*y-w*z)*b,(1-2*(x*x+z*z))*b,2*(y*z+w*x)*b,0,
            2*(x*z+w*y)*c,2*(y*z-w*x)*c,(1-2*(x*x+y*y))*c,0,u,v,t,1)


def glb_bounds(path):
    data=path.read_bytes()
    magic,version,length,json_len,json_type=struct.unpack_from('<4sIIII',data)
    if (magic,version,length,json_type)!=(b'glTF',2,len(data),0x4e4f534a):
        raise ValueError(f'Invalid GLB: {path}')
    g=json.loads(data[20:20+json_len]); n,typ=struct.unpack_from('<II',data,20+json_len)
    if typ!=0x004e4942 or 28+json_len+n!=len(data): raise ValueError(f'Invalid BIN: {path}')
    buf=memoryview(data)[28+json_len:]
    def accessor(idx):
        a=g['accessors'][idx]; v=g['bufferViews'][a['bufferView']]
        if a.get('sparse') or v.get('buffer',0)!=0 or a.get('normalized'):
            raise ValueError(f'Unsupported accessor in {path}: {idx}')
        fmt=struct.Struct('<'+FLOAT_TYPES[a['componentType']]*ARITY[a['type']]); start=v.get('byteOffset',0)+a.get('byteOffset',0)
        stride=v.get('byteStride',fmt.size)
        if start+(a['count']-1)*stride+fmt.size>len(buf): raise ValueError(f'Accessor escapes {path}')
        return (fmt.unpack_from(buf,start+i*stride) for i in range(a['count']))
    nodes=g['nodes']; matrices={}; seen=set()
    def walk(i,parent):
        if i in seen: raise ValueError(f'Non-tree scene: {path}')
        seen.add(i); matrices[i]=mul(parent,local(nodes[i]))
        for c in nodes[i].get('children',[]): walk(c,matrices[i])
    for i in g['scenes'][g.get('scene',0)]['nodes']:walk(i,I)
    lo=[math.inf]*3; hi=[-math.inf]*3
    def extend(p):
        x,y,z=p
        if not (math.isfinite(x) and math.isfinite(y) and math.isfinite(z)): raise ValueError(f'Nonfinite position: {path}')
        if x<lo[0]:lo[0]=x
        if y<lo[1]:lo[1]=y
        if z<lo[2]:lo[2]=z
        if x>hi[0]:hi[0]=x
        if y>hi[1]:hi[1]=y
        if z>hi[2]:hi[2]=z
    for i,m in matrices.items():
        node=nodes[i]
        if 'mesh' not in node: continue
        skin=None
        if 'skin' in node:
            s=g['skins'][node['skin']]; bind=list(accessor(s['inverseBindMatrices'])) if 'inverseBindMatrices' in s else [I]*len(s['joints'])
            skin=[mul(matrices[j],b) for j,b in zip(s['joints'],bind,strict=True)]
        for prim in g['meshes'][node['mesh']]['primitives']:
            attrs=prim['attributes'];a=g['accessors'][attrs['POSITION']]
            if skin is None:
                # Conservative-world AABB of actual decoded local accessor
                # extrema, not a generic radius; exact for axis-aligned nodes.
                for xyz in itertools.product(*zip(a['min'],a['max'])):extend(point(m,*xyz))
            else:
                # Actual posed skin vertices, not standing bind-pose bounds
                # for seated figures. This accounts for authored joint poses.
                for xyz,joints,weights in zip(accessor(attrs['POSITION']),accessor(attrs['JOINTS_0']),accessor(attrs['WEIGHTS_0']),strict=True):
                    out=[0.,0.,0.];total=sum(weights)
                    if total<=0:raise ValueError(f'Zero skin weights: {path}')
                    for j,w in zip(joints,weights):
                        if w:
                            p=point(skin[j],*xyz);w/=total
                            for k in range(3):out[k]+=p[k]*w
                    extend(out)
    if not all(math.isfinite(x) for x in lo+hi) or any(b<a for a,b in zip(lo,hi)): raise ValueError(f'No finite geometry: {path}')
    ground=[matrices[i][13] for i in matrices if nodes[i].get('name')=='Ground']
    if len(ground)>1:raise ValueError(f'Ambiguous Ground markers: {path}')
    return tuple(lo),tuple(hi),ground[0] if ground else None


def read_verified(stage):
    manifest=json.loads((stage/'forest/asset-manifest.json').read_text(encoding='utf-8'))
    if not re.fullmatch('[a-f0-9]{40}',manifest['source_commit']):raise ValueError('Invalid source commit')
    by_path={};fold=set()
    for row in manifest['files'].values():
        name=row['path'];parts=PurePosixPath(name)
        if parts.is_absolute() or '..' in parts.parts or '\\' in name or ':' in name or name.casefold() in fold:raise ValueError(f'Unsafe/duplicate runtime path {name}')
        fold.add(name.casefold());p=(stage/name).resolve()
        if not p.is_relative_to(stage):raise ValueError(f'Escapes stage {name}')
        b=p.read_bytes()
        if len(b)!=row['bytes'] or hashlib.sha256(b).hexdigest()!=row['sha256']:raise ValueError(f'Manifest SHA mismatch: {name}')
        by_path[name]=row
    return manifest,by_path

GROUPS = [
    ('Nadelbäume','forest/nature/conifers/'),('Laubbäume','forest/nature/trees/'),
    ('Sträucher & Blumen','forest/nature/shrub-flower/'),('Bodendecker','forest/nature/groundcover/'),
    ('Pilze','forest/nature/fungi/'),('Steine & Totholz','forest/nature/rocks-deadwood/'),
    ('Dorf – Häuser','forest/claude/villages/haeuser/'),('Dorf – Nebengebäude','forest/claude/villages/nebengebaeude/'),
    ('Dorf – Ausstattung','forest/claude/villages/details/'),('Homebase','forest/claude/infrastructure/base/'),
    ('Hangar','forest/claude/infrastructure/hangar/'),('Werkstatt','forest/claude/infrastructure/workshop/'),
    ('Roboter','forest/claude/infrastructure/robots/'),('Versorgung','forest/claude/infrastructure/supply/'),
    ('Fahrzeuge','models/waldflotte/'),('Winterfiguren & Hände','models/player/'),
    ('Spielerausrüstung','forest/claude/infrastructure/equipment/'),('Wärme-Werkzeuge','models/e226/'),
    ('Tiere','forest/claude/tiere/'),('Naturwunder','forest/claude/landmarks/'),('Entdeckungen','forest/claude/discoveries/'),
]
LABELS={'host':'Host – Winterfigur','guest':'Gast – Winterfigur','host_seated':'Host – Sitzfigur','guest_seated':'Gast – Sitzfigur',
        'hand_r':'Host – rechte Hand','hand_l':'Host – linke Hand','hand_r_gast':'Gast – rechte Hand','hand_l_gast':'Gast – linke Hand',
        'ruderboot':'Ruderboot','homebase':'Homebase','huette_foerster':'Försterhütte','huette_baecker':'Bäckerhütte','huette_kraeuter':'Kräuterhütte',
        'gelaendewagen':'Geländewagen','großer_roboter':'Großer Roboter','grosser_roboter':'Großer Roboter','koerbchen':'Körbchen', 'waescheleine':'Wäscheleine'}
BOAT='forest/claude/villages/details/ruderboot_lod0.glb'


def catalog(stage):
    manifest,all_paths=read_verified(stage)
    nature={}
    for family,record in manifest['nature_families'].items():
        lods=record['lods'];row=next(x for x in lods if x['lod']==0);p=row['runtime_path']
        if p not in all_paths or all_paths[p]['sha256']!=row['sha256'] or not p.startswith('forest/nature/') or not p.endswith('_lod0.glb'):raise ValueError(f'Unverified nature family {family}')
        nature[p]=family
    if len(nature)!=44:raise ValueError(f'Expected all 44 approved original families, got {len(nature)}')
    entries=[];zones=[];counts=collections.Counter();extent=[]; used=set(); z=13.; boat=None
    def make_row(p,category):
        stem=PurePosixPath(p).stem.removesuffix('_lod0');frost=p.replace('_lod0.glb','_frost_lod0.glb') if p.endswith('_lod0.glb') else None
        if frost not in all_paths:frost=None
        lo,hi,ground=glb_bounds(stage/p)
        if frost:
            a,b,_=glb_bounds(stage/frost);lo=tuple(min(x,y) for x,y in zip(lo,a));hi=tuple(max(x,y) for x,y in zip(hi,b))
        # Authored Ground marker keeps real ramp, wheels and soles aligned;
        # foundation geometry below ground must not float the entire asset.
        # Seat figures instead use actual posed skin minimum (stand-alone).
        if ground is None or 'seated' in stem:ground=lo[1]
        label=LABELS.get(stem,stem.replace('_',' ').capitalize())
        return {'path':p,'label':label,'category':category,'yaw':0.,'scale':1.,'frost':frost,'vegetation':p in nature,'_ground_y':ground},lo,hi
    def add(record,lo,hi,cx,cz,base=0.):
        record['position']=[round(cx-(lo[0]+hi[0])/2,5),round(base-record.pop('_ground_y'),5),round(cz-(lo[2]+hi[2])/2,5)]
        entries.append(record);counts[record['category']]+=1
        extent.append((cx-(hi[0]-lo[0])/2,cx+(hi[0]-lo[0])/2,cz-(hi[2]-lo[2])/2,cz+(hi[2]-lo[2])/2))
    def row(batch,category,index):
        nonlocal z
        widths=[max(1.0,hi[0]-lo[0])+4. for _,lo,hi in batch];depth=max(max(1.,hi[2]-lo[2]) for _,lo,hi in batch)
        x=-sum(widths)/2;center_z=z+depth/2
        zones.append({'label':category+(f' {index}' if index>1 else ''),'center':[0.,1.7,round(z-2.0,4)]})
        for (r,lo,hi),width in zip(batch,widths):
            cx=x+width/2;x+=width
            # Float picked-up tools and standalone gloves at inspectable height;
            # static structures and actual posed bodies remain grounded.
            float_base=0.85 if category=='Wärme-Werkzeuge' or PurePosixPath(r['path']).stem.startswith('hand_') else 0.
            add(r,lo,hi,cx,center_z,float_base)
        z+=depth+5.0
    for category,prefix in GROUPS:
        paths=[]
        for p in sorted(all_paths):
            if not p.startswith(prefix) or not p.endswith('.glb'):continue
            if prefix.startswith('forest/nature/'):
                if p not in nature:continue
            elif prefix=='models/player/':
                if PurePosixPath(p).stem not in LABELS:continue
            elif prefix=='forest/claude/infrastructure/hangar/':
                if '_lod' in p or '_frost' in p:continue
            elif not p.endswith('_lod0.glb') or '_frost_lod0' in p:continue
            if prefix=='forest/claude/infrastructure/equipment/' and '/hand_' in p:continue
            if p==BOAT:boat=make_row(p,'See');used.add(p);continue
            paths.append(p)
        batch=[];width=0.;index=1
        for p in paths:
            r,lo,hi=make_row(p,category);used.add(p);w=max(1.,hi[0]-lo[0])+4.
            if batch and width+w>100.:row(batch,category,index);index+=1;batch=[];width=0.
            batch.append((r,lo,hi));width+=w
        if batch:row(batch,category,index)
    if boat is None:raise ValueError('Missing actual boat')
    add(*boat,35.,-5.,-0.18)
    zones.extend([{'label':'Schneefeld','center':[-35.,1.7,-10.]},{'label':'See & Ruderboot','center':[35.,1.7,-12.]}])
    if set(nature)-used or counts['Wärme-Werkzeuge']!=13 or counts['Fahrzeuge']!=5 or counts['Winterfiguren & Hände']!=8:raise ValueError(f'Incomplete current assets: {counts}')
    if len({e['path'] for e in entries})!=len(entries):raise ValueError('Duplicate entry')
    for i,(a,b,c,d) in enumerate(extent):
        for e,f,g,h in extent[i+1:]:
            if a<f and e<b and c<h and g<d:raise ValueError('Overlapping catalog bounds')
    x=max(48.,max(max(abs(e[0]),abs(e[1])) for e in extent)+8.)
    return {'version':1,'asset_source_commit':manifest['source_commit'],'entries':entries,'zones':zones,
            'ground_bounds':[-round(x,3),round(x,3),-20.,round(z+8.,3)],'spawn':[0.,1.7,-10.],
            'snow_center':[-35.,-5.],'lake_center':[35.,-5.]},counts


def toml_text(data):
    def value(x): return json.dumps(x,ensure_ascii=False,allow_nan=False)
    lines=[f'{k} = {value(v)}' for k,v in data.items() if k not in ('entries','zones')]
    for group in ('entries','zones'):
        for row in data[group]:
            lines.extend(['',f'[[{group}]]']);lines.extend(f'{k} = {value(v)}' for k,v in row.items() if v is not None)
    return '\n'.join(lines)+'\n'


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--stage',required=True,type=Path);p.add_argument('--out',required=True,type=Path);args=p.parse_args()
    data,counts=catalog(args.stage.resolve());out=args.out.resolve();mirror=out.with_suffix('.toml')
    out.parent.mkdir(parents=True,exist_ok=True);out.write_text(json.dumps(data,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8');mirror.write_text(toml_text(data),encoding='utf-8')
    # Python standard TOML parser verifies same data. None is omitted by TOML.
    import tomllib
    actual=tomllib.loads(mirror.read_text(encoding='utf-8'))
    for row in actual['entries']:row.setdefault('frost',None)
    if actual!=data:raise ValueError('JSON/TOML mismatch')
    print(f'E286_CATALOG source={data["asset_source_commit"]} entries={len(data["entries"])} frost_pairs={sum(e["frost"] is not None for e in data["entries"])} vegetation={sum(e["vegetation"] for e in data["entries"])} zones={len(data["zones"])} bounds={data["ground_bounds"]} exact_json_toml=true')
    print(dict(counts));print(out);print(mirror)

if __name__=='__main__':main()
