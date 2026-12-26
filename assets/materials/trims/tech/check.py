"""Verify E151's actual exported UVs, anchored primitive geometry and PBR sources.
python assets/materials/trims/tech/check.py --against 23e3b33
Requires NumPy; --against is optional exact pre-E151 geometry proof.
"""
import argparse, json, struct, pathlib, collections, subprocess
import numpy as np
ROOT=pathlib.Path(__file__).resolve().parents[4]
def read(raw):
    n=struct.unpack_from("<I",raw,12)[0]
    return json.loads(raw[20:20+n]),raw[28+n:]
def vals(d,b,i,n):
    a=d['accessors'][i];v=d['bufferViews'][a['bufferView']]
    return np.frombuffer(b,dtype='<f4',count=a['count']*n,offset=v.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,n)
def tri(d,b,m):
    out=collections.Counter()
    for p in m['primitives']:
        a=p['attributes']
        pos=vals(d,b,a['POSITION'],3);norms=vals(d,b,a['NORMAL'],3)
        for t in np.concatenate([pos,norms],axis=1).reshape(-1,18):
            out[t.tobytes()]+=1
    return out
def main():
    parser=argparse.ArgumentParser(__doc__);parser.add_argument("--against");args=parser.parse_args()
    paths=[]
    for f in ('early','heavy','bots','supply'):
        for p in (ROOT/'assets/models'/f).glob('*.glb'):
            d,b=read(p.read_bytes())
            if any(m.get('name','').startswith(('E151_','E154_')) for m in d.get('materials',[])):
                paths.append(p)
    prims=0;worst=0.;triangles=0
    for p in sorted(paths):
        d,b=read(p.read_bytes())
        if args.against:
            old,ob=read(subprocess.check_output(['git','show',f'{args.against}:{p.relative_to(ROOT).as_posix()}'],cwd=ROOT))
            assert old['nodes']==d['nodes'] and len(old['meshes'])==len(d['meshes']),p
            for x,m in zip(old['meshes'],d['meshes']):
                assert tri(old,ob,x)==tri(d,b,m),(p,m['name'],'original triangles altered')
        for image in d.get('images',[]):
            assert (p.parent/image['uri']).is_file(),(p,image)
        if 'samplers' in d:
            assert d['samplers']==[dict(magFilter=9729,minFilter=9987,wrapS=10497,wrapT=33071)]
        local_worst=0.
        for m in d['meshes']:
            for q in m['primitives']:
                a=q['attributes'];mat=d['materials'][q['material']]
                if mat.get('name','').startswith('E151_Optical'):
                    assert mat.get('emissiveFactor')==[0,0,0],(p,m['name'],'source not passive')
                if 'TEXCOORD_0' not in a:continue
                prims+=1;pos=vals(d,b,a['POSITION'],3).reshape(-1,3,3);norm=vals(d,b,a['NORMAL'],3);t=vals(d,b,a['TANGENT'],4)
                triangles+=len(pos)
                assert np.allclose(np.linalg.norm(t[:,:3],axis=1),1,atol=1e-5)
                assert np.max(np.abs((t[:,:3]*norm).sum(axis=1)))<1e-5
                assert (abs(t[:,3])==1).all()
                uv=vals(d,b,a['TEXCOORD_0'],2).reshape(-1,3,2)*512
                rows=np.floor(uv[:,:,1]/128)
                assert (rows==rows[:,:1]).all() and (rows>=0).all() and (rows<4).all()
                guard=np.minimum(uv[:,:,1]%128,128-uv[:,:,1]%128)
                assert guard.min()>15.9
                duv=uv[:,1:,:]-uv[:,:1,:]
                assert abs(np.linalg.det(duv)).min()>1e-6
                if p.stem=='coupling':pos=pos*.2 # actual nominal scene scale
                sv=1/np.linalg.svd(np.linalg.solve(duv.astype(float),(pos[:,1:,:]-pos[:,:1,:]).astype(float)),compute_uv=False)
                ratio=(sv.max(axis=1)/sv.min(axis=1)).max()
                local_worst=max(ratio,local_worst)
        print(f'{p.relative_to(ROOT)}: max local UV anisotropy {local_worst:.3f}, original topology -> PASS')
        worst=max(worst,local_worst)
    assert len(paths)==19,("expected E151 assets",len(paths))
    print(f'{len(paths)} original GLBs, {prims} UV primitives, {triangles} triangles; maximum local chart ratio {worst:.3f}')
if __name__=='__main__':main()
