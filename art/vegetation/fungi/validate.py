#!/usr/bin/env python3
"""Independent GLB structure and conservative sampled volume clearance checks.
Closed meshes, actual serialized indices, finite normals; conservative 2D convex
hulls of body/plane intersections detect possible body crossings; deliberate
buried roots and base mat overlaps are excluded and documented.
"""
import argparse
import hashlib
import itertools
import json
import math
import struct
from pathlib import Path
from build import HERE, SPECS, make, unit, dot


def hull(points):
    p=sorted(set((round(x,8),round(z,8)) for x,z in points))
    if len(p)<3:return p
    def cross(a,b,c):return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    lo=[];hi=[]
    for x in p:
        while len(lo)>=2 and cross(lo[-2],lo[-1],x)<=0:lo.pop()
        lo.append(x)
    for x in reversed(p):
        while len(hi)>=2 and cross(hi[-2],hi[-1],x)<=0:hi.pop()
        hi.append(x)
    return lo[:-1]+hi[:-1]


def section(b,edges,y):
    pts=[]
    for i,j in edges:
        p,q=b.v[i],b.v[j]
        if abs(p[1]-y)<1e-8:pts.append((p[0],p[2]))
        if abs(q[1]-y)<1e-8:pts.append((q[0],q[2]))
        if min(p[1],q[1])<y<max(p[1],q[1]):
            t=(y-p[1])/(q[1]-p[1]);pts.append((p[0]+t*(q[0]-p[0]),p[2]+t*(q[2]-p[2])))
    return hull(pts)


def edges(b):return set(tuple(sorted((i,j))) for a,c,d in b.f for i,j in ((a,c),(c,d),(d,a)))


def gap(a,b):
    if len(a)<3 or len(b)<3:return None
    maxgap=-math.inf
    for p in (a,b):
        for i,j in zip(p,p[1:]+p[:1]):
            x,z=j[0]-i[0],j[1]-i[1];l=math.hypot(x,z)
            if l<1e-9:continue
            axis=(-z/l,x/l)
            ap=[u[0]*axis[0]+u[1]*axis[1] for u in a];bp=[u[0]*axis[0]+u[1]*axis[1] for u in b]
            maxgap=max(maxgap,max(min(ap)-max(bp),min(bp)-max(ap)))
    return maxgap


def clearance(bodies):
    result=[]
    for a,b in itertools.combinations(bodies,2):
        if 'mycelium_base' in (a.name,b.name):continue  # intentional rooted join
        lo=max(0.0001,min(v[1] for v in a.v),min(v[1] for v in b.v));hi=min(max(v[1] for v in a.v),max(v[1] for v in b.v))
        if hi<=lo:continue
        # All critical vertex heights plus uniform samples; hull catches possible
        # penetration conservatively, not an exact continuous collision proof.
        ys=sorted(set([lo+(hi-lo)*i/72 for i in range(1,72)]+[v[1] for v in a.v+b.v if lo<v[1]<hi]))
        ae,be=edges(a),edges(b);gaps=[]
        for y in ys:
            g=gap(section(a,ae,y),section(b,be,y))
            if g is not None:gaps.append((g,y))
        if gaps:
            g,y=min(gaps)
            result.append({'a':a.name,'b':b.name,'minimum_sampled_separation_m':round(g,6),'height_m':round(y,6),'samples':len(gaps)})
    return result


def inspect_file(row):
    path=HERE/row['path'];data=path.read_bytes()
    assert hashlib.sha256(data).hexdigest()==row['sha256']
    magic,version,length,jlen,jtype=struct.unpack_from('<5I',data)
    assert (magic,version,length,jtype)==(0x46546c67,2,len(data),0x4e4f534a)
    doc=json.loads(data[20:20+jlen]);blen,btype=struct.unpack_from('<2I',data,20+jlen);buf=data[28+jlen:]
    assert blen==len(buf) and btype==0x004e4942
    assert doc['nodes'][0]['name']=='Ground' and doc['nodes'][0].get('translation',(0,0,0))==(0,0,0)
    def read(idx):
        a=doc['accessors'][idx];v=doc['bufferViews'][a['bufferView']];n={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4}[a['type']]
        fmt='<'+('I' if a['componentType']==5125 else 'f')*n;size=struct.calcsize(fmt);offset=v.get('byteOffset',0)+a.get('byteOffset',0)
        return [struct.unpack_from(fmt,buf,offset+i*size) for i in range(a['count'])]
    attrs=doc['meshes'][0]['primitives'][0]['attributes'];verts=read(attrs['POSITION']);normals=read(attrs['NORMAL']);colors=read(attrs['COLOR_0']);assert len(verts)==len(normals)==len(colors)
    assert all(math.isfinite(x) for v in verts for x in v);assert all(abs(dot(n,n)-1)<1e-5 for n in normals);assert all(0<=x<=1 for c in colors for x in c)
    faces=[]
    for prim in doc['meshes'][0]['primitives']:
        idx=[v[0] for v in read(prim['indices'])];assert len(idx)%3==0 and max(idx)<len(verts)
        faces.extend(zip(idx[::3],idx[1::3],idx[2::3]))
    assert len(faces)==row['triangles']
    ec={}
    for i,j,k in faces:
        for a,b in ((i,j),(j,k),(k,i)):
            q=tuple(sorted((a,b)));ec[q]=ec.get(q,0)+1
    assert all(n==2 for n in ec.values())
    result={'serialized_triangles':len(faces),'serialized_vertices':len(verts),'closed_edges':len(ec),'sha256':row['sha256'],'normals_unit':True,'colors_finite':True}
    if row['path'].startswith('fungus_coral_cluster_'):
        adj={i:set() for i in range(len(verts))};direction={}
        for a,b,c in faces:
            for i,j in ((a,b),(b,c),(c,a)):
                adj[i].add(j);adj[j].add(i);key=tuple(sorted((i,j)));direction[key]=direction.get(key,0)+(1 if i<j else -1)
        seen={0};todo=[0]
        while todo:
            for n in adj[todo.pop()]-seen:seen.add(n);todo.append(n)
        chi=len(verts)-len(ec)+len(faces)
        assert len(seen)==len(verts) and chi==2 and all(v==0 for v in direction.values())
        result.update({'connected_components':1,'euler_characteristic':chi,'consistent_edge_orientation':True})
    return result


def main():
    p=argparse.ArgumentParser();p.add_argument('--only',choices=SPECS);args=p.parse_args()
    m=json.loads((HERE/'manifest.json').read_text());result={};fail=[]
    for key in [args.only] if args.only else list(SPECS):
        result[key]=[]
        for row in m['models'][key]['lods']:
            lod=row['lod'];r=inspect_file(row);r['lod']=lod
            bodies=make(key,lod);r['clearance']=clearance(bodies)
            for b in bodies:b.validate()
            for x in r['clearance']:
                if x['minimum_sampled_separation_m']<-.003:fail.append((key,lod,x))
            result[key].append(r)
            print(key,'lod',lod,r['serialized_triangles'],'tris, min sampled gap',min((x['minimum_sampled_separation_m'] for x in r['clearance']),default=None))
    dst=HERE/'review'/'validation.json';dst.parent.mkdir(exist_ok=True)
    old=json.loads(dst.read_text()) if args.only and dst.exists() else {}
    old.update(result);dst.write_text(json.dumps(old,indent=2,sort_keys=True)+'\n')
    if fail:
        print('POSSIBLE CLIPPING',json.dumps(fail,indent=1));raise SystemExit(1)

if __name__=='__main__':main()
