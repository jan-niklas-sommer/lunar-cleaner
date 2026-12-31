"""Independent actual original Station/Fleet GLB verification, no rendering or game authority.
Only the real verified original scene, binary POSITION/INDEX data and original authoring TOML
are accepted. TSV is input to actual production FoundationPlan CPU proof, not publishable support.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import tomllib
from collections import Counter, defaultdict

ROOT = Path(__file__).resolve().parents[3]
PINS = {
    "Workshop": ("forest/claude/infrastructure/workshop/workshop_right_lod0.glb", 6171100, "e4aa63914fc16d673f8294d978af8adf777f9d17", 0xe5efb902aca8ec42, "models/home_base/workshop_right.glb"),
    "Hangar": ("forest/claude/infrastructure/hangar/hangar_left.glb", 4088368, "10a4489e7238ad6694a74dc4e1afeb72f4c17e1d", 0xcd9f4f650a906e0a, "models/home_base/hangar_left.glb"),
    "Aircraft": ("models/waldflotte/front/buschflugzeug_lod0.glb", 1276292, "cfe849ce67193ae3cd583200874f5ec6639beb98", None, None),
}

def check(ok, err):
    if not ok:
        raise ValueError(err)

def dot(a,b): return sum(x*y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def matrix_mul(a,b): return tuple(tuple(sum(a[i][k]*b[k][j] for k in range(4)) for j in range(4)) for i in range(4))
IDENTITY=tuple(tuple(float(i==j) for j in range(4)) for i in range(4))
def node_matrix(n):
    if 'matrix' in n:
        m=n['matrix'];check(len(m)==16,'invalid node matrix')
        return tuple(tuple(m[j*4+i] for j in range(4)) for i in range(4))
    x,y,z,w=n.get('rotation',(0,0,0,1));sx,sy,sz=n.get('scale',(1,1,1));tx,ty,tz=n.get('translation',(0,0,0))
    check(abs(x*x+y*y+z*z+w*w-1)<1e-5,'nonunit node quaternion')
    return (((1-2*(y*y+z*z))*sx,2*(x*y-z*w)*sy,2*(x*z+y*w)*sz,tx),
            (2*(x*y+z*w)*sx,(1-2*(x*x+z*z))*sy,2*(y*z-x*w)*sz,ty),
            (2*(x*z-y*w)*sx,2*(y*z+x*w)*sy,(1-2*(x*x+y*y))*sz,tz),(0,0,0,1))
def transform(m,p): return tuple(dot(row,(*p,1.)) for row in m[:3])
def bounds(pts):
    check(bool(pts),'empty actual geometry')
    return tuple(map(min,zip(*pts))),tuple(map(max,zip(*pts)))
def fnv64(raw):
    v=0xcbf29ce484222325
    for b in raw:v=((v^b)*0x100000001b3)&((1<<64)-1)
    return v

class Glb:
    def __init__(self,path,pin):
        raw=path.read_bytes();_,size,oid,fnv,_=pin
        check(len(raw)==size and hashlib.sha1(f'blob {size}\0'.encode()+raw).hexdigest()==oid,f'{path}: foreign asset identity')
        if fnv is not None: check(fnv64(raw)==fnv,f'{path}: foreign native fnv64')
        magic,version,length=struct.unpack_from('<III',raw)
        check((magic,version,length)==(0x46546c67,2,len(raw)),f'{path}: invalid GLB header')
        n,kind=struct.unpack_from('<II',raw,12);check(kind==0x4e4f534a,'GLB missing JSON chunk')
        self.doc=json.loads(raw[20:20+n]);b,kind=struct.unpack_from('<II',raw,20+n)
        check(kind==0x004e4942 and 28+n+b==len(raw),'GLB invalid BIN chunk');self.bin=memoryview(raw)[28+n:]
        self.nodes=self.doc['nodes'];self.world={};self.parents={};self.names={}
        def visit(i,parent,m):
            check(i not in self.world,'duplicate/cyclic scene node')
            node=self.nodes[i];m=matrix_mul(m,node_matrix(node));self.world[i]=m;self.parents[i]=parent
            name=node.get('name','');self.names.setdefault(name,[]).append(i)
            for k in node.get('children',[]):visit(k,i,m)
        for i in self.doc['scenes'][0]['nodes']:visit(i,None,IDENTITY)
        check(len(self.world)==len(self.nodes),'foreign detached scene nodes')
    def node(self,name):
        ix=self.names.get(name,[]);check(len(ix)==1,f'actual GLB node not unique: {name}');return ix[0]
    def read(self,index,typ,component_types):
        a=self.doc['accessors'][index];check(a['type']==typ and a['componentType'] in component_types and 'sparse' not in a and not a.get('normalized',False),'unsupported actual accessor')
        v=self.doc['bufferViews'][a['bufferView']];check(v['buffer']==0,'foreign GLB buffer')
        fmt={5126:'f',5125:'I',5123:'H',5121:'B'}[a['componentType']];n={'VEC3':3,'SCALAR':1}[typ];fmt='<'+fmt*n;packed=struct.calcsize(fmt);stride=v.get('byteStride',packed);off=v.get('byteOffset',0)+a.get('byteOffset',0)
        check(stride>=packed and a['count']>0 and off+stride*(a['count']-1)+packed<=v.get('byteOffset',0)+v['byteLength']<=len(self.bin),'actual accessor out of bounds')
        rows=[struct.unpack_from(fmt,self.bin,off+i*stride) for i in range(a['count'])]
        check(all(math.isfinite(x) for r in rows for x in r),'nonfinite actual accessor')
        return rows
    def primitives(self,i):
        node=self.nodes[i]
        if 'mesh' not in node:return
        for prim in self.doc['meshes'][node['mesh']]['primitives']:
            check(prim.get('mode',4)==4,'nontriangle actual primitive')
            pos=[transform(self.world[i],p) for p in self.read(prim['attributes']['POSITION'],'VEC3',{5126})]
            indices=[r[0] for r in self.read(prim['indices'],'SCALAR',{5121,5123,5125})] if 'indices' in prim else list(range(len(pos)))
            check(len(indices)%3==0 and max(indices)<len(pos),'invalid actual triangle indices')
            yield pos,indices
    def ancestor(self,i,names):
        while i is not None:
            name=self.nodes[i].get('name','')
            if name in names:return name
            i=self.parents[i]

def vecstr(v): return '\t'.join(format(x,'.17g') for x in v)
def row(out,*parts):out.append('\t'.join(map(str,parts)))
def verify_station(g,ref,wing,pin,out):
    check(len(ref['marker_translations_xyz_m'])==(38 if wing=='Workshop' else 61),'foreign original marker count')
    markers={};max_marker_delta=0.
    for name,p in sorted(ref['marker_translations_xyz_m'].items()):
        measured=transform(g.world[g.node(name)],(0,0,0));delta=math.dist(p,measured);max_marker_delta=max(max_marker_delta,delta);check(delta<=.02,f'{wing}/{name} actual marker mismatch');markers[name]=measured;row(out,'MARKER',wing,name,vecstr(measured))
    rects=[];collider_names={c['name'] for c in ref['colliders']}
    check(collider_names=={n.get('name','') for n in g.nodes if n.get('name','').startswith('COL_')},'actual COL set differs')
    for c in ref['colliders']:
        name=c['name'];corners=c['corners_xyz_m'];lo=c['bounds']['min_xyz_m'];hi=c['bounds']['max_xyz_m'];ends=(lo[2],hi[2]);bottom=[];top=[]
        for z in ends:
            vals=[v[1] for v in corners if abs(v[2]-z)<1e-7];check(len(vals)==4,'reference corner defect');bottom.append(min(vals));top.append(max(vals))
        edges=defaultdict(lambda:[0,0]);volume=0.;triangles=0;seen=[False]*8;origin=tuple((a+b)*.5 for a,b in zip(lo,hi))
        for pos,ix in g.primitives(g.node(name)):
            for j in range(0,len(ix),3):
                tri=[pos[i] for i in ix[j:j+3]];keys=[tuple(round(v*1000) for v in p) for p in tri];check(len(set(keys))==3 and dot(cross(sub(tri[1],tri[0]),sub(tri[2],tri[0])),cross(sub(tri[1],tri[0]),sub(tri[2],tri[0])))>1e-14,f'{name} degenerate triangle')
                for p in tri:
                    u=max(0.,min(1.,(p[2]-lo[2])/(hi[2]-lo[2])));yl=bottom[0]+u*(bottom[1]-bottom[0]);yh=top[0]+u*(top[1]-top[0]);check(lo[0]-.02<=p[0]<=hi[0]+.02 and lo[2]-.02<=p[2]<=hi[2]+.02 and yl-.02<=p[1]<=yh+.02,f'{name} actual face leaves reference')
                    for i,k in enumerate(corners):seen[i]|=math.dist(k,p)<.02
                for a,b in zip(keys,keys[1:]+keys[:1]):
                    e=edges[tuple(sorted((a,b)))];e[0]+=1;e[1]+=1 if a<b else -1
                a,b,c0=map(lambda p:sub(p,origin),tri);volume+=dot(a,cross(b,c0))/6;triangles+=1
        check(12<=triangles<=50000 and all(seen) and all(e==[2,0] for e in edges.values()) and abs(abs(volume)-c['enclosed_volume_m3'])<=c['allowed_volume_error_m3'],f'{name} actual COL closed/oriented/volume proof failed')
        row(out,'SOLID',wing,name,vecstr(lo),vecstr(hi),vecstr(bottom),vecstr(top));rects.append((lo,hi))
        print(f'{wing} {name} triangles={triangles} volume_m3={abs(volume):.6f}')
    joints={j['name'] for j in ref['moving_joints']};counts=Counter()
    for i in g.world:
        name=g.ancestor(i,joints)
        if name:
            for pos,_ in g.primitives(i):
                lo,hi=bounds(pos);counts[name]+=1;row(out,'NEUTRAL',wing,name,vecstr(lo),vecstr(hi))
    expected={'Joint_Lift':6,'Joint_GarageDoor':8} if wing=='Workshop' else {'Joint_Door_Aircraft':14,'Joint_Door_RobotLeft':14,'Joint_Door_RobotRight':14}
    check(dict(counts)==expected,'actual neutral primitive counts differ')
    for name,z in sorted(ref['measured_zones'].items()):
        lo,hi=z['min_xyz_m'],z['max_xyz_m'];row(out,'ZONE',wing,name,vecstr(lo),vecstr(hi))
        if name!='Zone_Join':rects.append((lo,hi))
    lo=list(map(min,zip(*(r[0] for r in rects))));hi=list(map(max,zip(*(r[1] for r in rects))))
    if (lo[0]+hi[0])*.5<0:hi[0]=min(hi[0],-6.7)
    else:lo[0]=max(lo[0],6.7)
    row(out,'GROUND',wing,vecstr(lo),vecstr(hi));row(out,'DETAIL',wing,'lane_width_m',ref['details'].get('lane_width_m','-'));row(out,'DETAIL',wing,'aircraft_height_m',ref['details'].get('cessna_height_m','-'))
    row(out,'PIN',wing,pin[0],hex(pin[3]),pin[2]);print(f'{wing}: exact {len(markers)} markers, {len(collider_names)} COL solids, {sum(counts.values())} neutral primitive envelopes, max_marker_delta_m={max_marker_delta:.12g}')

def main():
    p=argparse.ArgumentParser();p.add_argument('--assets',type=Path,required=True);p.add_argument('--tsv',type=Path,required=True);p.add_argument('--reference',type=Path,default=ROOT/'docs/abnahme/E129-E130-station-authoring.toml');a=p.parse_args()
    ref=tomllib.loads(a.reference.read_text(encoding='utf-8-sig'));check(ref['schema_version']==1 and len(ref['model_assets'])==6,'foreign original authoring reference')
    out=['STATION_SOURCE_V1']
    for wing in ('Workshop','Hangar'):
        pin=PINS[wing];models=[r for r in ref['model_assets'] if r['asset_path']==pin[4]];check(len(models)==1,f'{wing} original TOML missing');verify_station(Glb(a.assets/pin[0],pin),models[0],wing,pin,out)
    pin=PINS['Aircraft'];air=Glb(a.assets/pin[0],pin);pts=[]
    for i in air.world:
        for pos,_ in air.primitives(i):pts.extend(pos)
    lo,hi=bounds(pts);row(out,'AIRCRAFT',vecstr(lo),vecstr(hi),pin[2]);print(f'Actual Aircraft original envelope min={lo}, max={hi}, dims={sub(hi,lo)}')
    # This file is a concrete independently measured input; no PASS for adapted station geometry yet.
    a.tsv.write_text('\n'.join(out)+'\n',encoding='utf-8');print('STATION_SOURCE_PASS actual bytes and original geometry verified; adaptive/native proof pending')
if __name__=='__main__':main()
