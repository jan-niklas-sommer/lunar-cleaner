#!/usr/bin/env python3
"""Independent geometry verification from emitted GLB bytes, no generator import.
Requires NumPy for triangle SAT and geometry checks. No Bevy acceptance claim.
"""
import argparse, collections, hashlib, json, pathlib, struct
import numpy as np

HERE=pathlib.Path(__file__).resolve().parent
EPS=1e-8

def read_glb(p):
    blob=p.read_bytes();magic,version,n=struct.unpack_from('<4sII',blob)
    assert (magic,version,n)==(b'glTF',2,len(blob))
    n,kind=struct.unpack_from('<I4s',blob,12);assert kind==b'JSON'
    doc=json.loads(blob[20:20+n]);off=20+n;ln,kind=struct.unpack_from('<I4s',blob,off);assert kind==b'BIN\0';bin=blob[off+8:off+8+ln]
    def acc(i):
        a=doc['accessors'][i];v=doc['bufferViews'][a['bufferView']];off=v.get('byteOffset',0)+a.get('byteOffset',0)
        n={'SCALAR':1,'VEC2':2,'VEC3':3}[a['type']]
        dtype={5125:'<u4',5126:'<f4'}[a['componentType']]
        return np.frombuffer(bin,dtype=dtype,count=a['count']*n,offset=off).reshape(-1,n)
    parts=[];normals=[]
    assert doc['scenes'][0]['nodes']==[0] and doc['nodes'][0]['name']=='Ground'
    assert all(k not in doc['nodes'][0] for k in ('matrix','translation','rotation','scale'))
    for node in doc['nodes'][0]['children']:
        m=doc['meshes'][doc['nodes'][node]['mesh']];ts=[];ns=[]
        assert all(k not in doc['nodes'][node] for k in ('matrix','translation','rotation','scale'))
        for q in m['primitives']:
            v=acc(q['attributes']['POSITION']);nv=acc(q['attributes']['NORMAL']);f=acc(q['indices']).reshape(-1,3)
            assert (f<v.shape[0]).all() and (f>=0).all()
            assert np.isfinite(v).all() and np.isfinite(nv).all()
            assert np.isfinite(acc(q['attributes']['TEXCOORD_0'])).all()
            ts.append(v[f]);ns.append(nv[f])
        parts.append((m['name'],np.concatenate(ts).astype('float64')));normals.append(np.concatenate(ns).astype('float64'))
    return doc,parts,normals

def edge_test(tri):
    pts=np.round(tri.reshape(-1,3),7)
    _,idx=np.unique(pts,axis=0,return_inverse=True);f=idx.reshape(-1,3)
    edges=collections.Counter();directed=collections.Counter()
    for face in f:
        for u,v in zip(face,np.roll(face,-1)):
            u,v=int(u),int(v);edges[tuple(sorted((u,v)))]+=1;directed[u,v]+=1
    bad=sum(n!=2 for n in edges.values())
    reverse=sum(directed[u,v]!=directed[v,u] for u,v in edges)
    return f,bad,reverse

def sat_intersects(t1,t2):
    e1=np.roll(t1,-1,axis=0)-t1;e2=np.roll(t2,-1,axis=0)-t2
    n1=np.cross(e1[0],e1[1]);n2=np.cross(e2[0],e2[1])
    axes=[n1,n2]+[np.cross(x,y) for x in e1 for y in e2]+[np.cross(n1,x) for x in e1]+[np.cross(n2,y) for y in e2]
    for a in axes:
        mag=np.linalg.norm(a)
        if mag<EPS:continue
        a=a/mag;p=t1@a;q=t2@a
        if p.max()<q.min()-EPS or q.max()<p.min()-EPS:return False
    return True

def intersections(parts):
    # Broadphase + full triangle separating axes. Shared vertices within one
    # closed shell are legitimate adjacency; independently grounded components
    # may not intersect. Detect non-adjacent self-crossings, too.
    hits=[]
    for k,(n1,t1) in enumerate(parts):
        low1=t1.min(axis=1);high1=t1.max(axis=1)
        for l,(n2,t2) in enumerate(parts[k:],start=k):
            low2=t2.min(axis=1);high2=t2.max(axis=1)
            for i,tri in enumerate(t1):
                cand=np.flatnonzero(((high2>=low1[i]-EPS)&(low2<=high1[i]+EPS)).all(axis=1))
                for j in cand:
                    if k==l:
                        if j<=i:continue
                        if (np.max(np.abs(tri[:,None,:]-t2[j][None,:,:]),axis=2)<1e-7).any():continue
                    if sat_intersects(tri,t2[j]):hits.append((n1,i,n2,int(j)))
                    if len(hits)>=20:return hits
    return hits

def run(key,lod,meta):
    p=HERE/meta['file'];doc,parts,ns=read_glb(p);tris=np.concatenate([t for n,t in parts]);pts=tris.reshape(-1,3);area=np.linalg.norm(np.cross(tris[:,1]-tris[:,0],tris[:,2]-tris[:,0]),axis=1);normal=np.concatenate(ns)
    calc=np.cross(tris[:,1]-tris[:,0],tris[:,2]-tris[:,0]);calc/=area[:,None]
    bad=[];detail=[]
    for name,t in parts:
        f,e,r=edge_test(t);vol=float(np.sum(np.einsum('ij,ij->i',t[:,0],np.cross(t[:,1],t[:,2])))/6)
        detail.append({'name':name,'volume_m3':vol,'unpaired_edges':e,'wrong_edge_winding':r,'min_y_m':float(t[:,:,1].min())})
        if e or r or vol<=0:bad.append(f'{name} bad edges or inward winding')
    clips=intersections(parts)
    if clips:bad.append('nonadjacent/intercomponent crossings')
    if np.min(area)<1e-9:bad.append('degenerate triangle')
    if np.max(np.abs(np.linalg.norm(normal,axis=2)-1))>2e-5:bad.append('normal lengths')
    if np.min(np.einsum('ijk,ik->ij',normal,calc))<.99999:bad.append('normal direction')
    if hashlib.sha256(p.read_bytes()).hexdigest()!=meta['sha256']:bad.append('sha mismatch')
    if len(tris)!=meta['triangles']:bad.append('tri mismatch')
    ymax=float(pts[:,1].max());ymin=float(pts[:,1].min());rad=float(np.linalg.norm(pts[:,[0,2]],axis=1).max())
    if abs(ymax-meta['height_m'])>1e-5 or abs(ymin-meta['min_y_m'])>1e-5 or abs(rad-meta['footprint_radius_m'])>1e-5:bad.append('bounds mismatch')
    return dict(model=key,lod=lod,triangles=len(tris),height_m=ymax,radius_m=rad,min_y_m=ymin,actual_ground_root=True,degenerate_triangles=int((area<1e-9).sum()),intersection_hits=clips,parts=detail,problems=bad)

def main():
    ap=argparse.ArgumentParser();ap.add_argument('--keys',nargs='*');ap.add_argument('--out',default='verification.json');a=ap.parse_args();d=json.loads((HERE/'manifest.json').read_text());rows=[]
    for model in d['models']:
        if a.keys and model['key'] not in a.keys:continue
        counts=[x['triangles'] for x in model['lods']];assert counts[0]>counts[1]>counts[2]
        for lod,meta in enumerate(model['lods']):
            row=run(model['key'],lod,meta);rows.append(row);print(model['key'],lod,'PASS' if not row['problems'] else row['problems'],len(row['intersection_hits']),flush=True)
    out=HERE/a.out;out.write_text(json.dumps({'validator':'GLB byte reader; closed edge pairs; oriented normal + positive per-shell volume; broadphase/full triangle SAT; non-adjacent self/intercomponent intersection test','not_bevy_acceptance':True,'models':rows},indent=2)+'\n')
    if any(r['problems'] for r in rows):raise SystemExit(1)
if __name__=='__main__':main()
