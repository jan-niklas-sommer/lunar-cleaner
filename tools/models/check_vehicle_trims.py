"""Read-only validation of all authored vehicle GLBs against pre-trim geometry.
Usage: python tools/models/check_vehicle_trims.py --baseline <pre-ticket commit>
Requires NumPy for triangle comparison. No asset mutations.
"""
import argparse,json,struct,subprocess
from pathlib import Path
import numpy as np
from vehicle_trim import TRIM,PAINT
ROOT=Path(__file__).resolve().parents[2]
FILES=[f"assets/models/{family}/{key}{suffix}.glb"
       for family,key in (("transport","g_klasse"),("transport","cessna"),
                          ("work","unimog"),("work","hovercraft"),("work","raumschiff"))
       for suffix in ("","_lod")]
def glb(b):
 n,t=struct.unpack_from("<I4s",b,12);assert t==b"JSON"
 doc=json.loads(b[20:20+n]);size,t=struct.unpack_from("<I4s",b,20+n);assert t==b"BIN\0"
 return doc,b[28+n:28+n+size]
def accessor(d,b,i):
 a=d['accessors'][i];v=d['bufferViews'][a['bufferView']]
 width=dict(SCALAR=1,VEC2=2,VEC3=3,VEC4=4)[a['type']]
 dtype={5126:'<f4',5125:'<u4'}[a['componentType']]
 return np.frombuffer(b,dtype,count=a['count']*width,offset=v.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,width)
def examine(d,b,check):
 data={};metrics={};tris_total=0;ratios=[]
 for node in d['nodes']:
  if 'mesh' not in node:continue
  rows=[]
  for p in d['meshes'][node['mesh']]['primitives']:
   attrs=p['attributes'];mat=d['materials'][p['material']]['name']
   i=accessor(d,b,p['indices']).reshape(-1,3)
   pos=accessor(d,b,attrs['POSITION'])[i]
   normal=accessor(d,b,attrs['NORMAL'])[i]
   data.setdefault(node['name'],[]).extend(tuple(x) for x in np.round(np.concatenate((pos,normal),axis=-1).reshape(-1,18),6))
   tris_total+=len(i)
   if check and mat in TRIM:
    u=accessor(d,b,attrs['TEXCOORD_0'])[i];t=accessor(d,b,attrs['TANGENT'])[i]
    row=TRIM[mat][0]
    assert np.isfinite(u).all() and np.isfinite(t).all()
    assert u[:,:,1].min()>=(row*128+16.5)/512 and u[:,:,1].max()<=(row*128+111.5)/512
    assert np.max(abs(np.sum(normal*t[:,:,:3],axis=-1)))<1e-5
    assert np.max(abs(np.linalg.norm(t[:,:,:3],axis=-1)-1))<1e-5
    assert np.all(np.abs(t[:,:,3])==1)
    du=u[:,1]-u[:,0];dv=u[:,2]-u[:,0]
    det=du[:,0]*dv[:,1]-du[:,1]*dv[:,0];assert np.min(abs(det))>1e-10
    q=pos[:,1]-pos[:,0];r=pos[:,2]-pos[:,0]
    # Compare true world-plane and texture-space singular values. A
    # nondegenerate UV alone does not detect a badly stretched trim.
    l=np.linalg.norm(q,axis=1);axis=q/l[:,None]
    x=np.sum(r*axis,axis=1);y=np.linalg.norm(r-axis*x[:,None],axis=1)
    physical=np.stack((np.stack((l,x),axis=-1),np.stack((np.zeros(len(x)),y),axis=-1)),axis=1)
    mapped=np.stack((du,dv),axis=-1)*512
    sv=np.linalg.svd(mapped@np.linalg.inv(physical),compute_uv=False)
    distortion=sv[:,0]/sv[:,1]
    assert np.max(distortion)<1.40,(mat,np.max(distortion))
    ratios.extend(distortion.tolist())
    tang=(q*dv[:,1,None]-r*du[:,1,None])/det[:,None]
    bit=(r*du[:,0,None]-q*dv[:,0,None])/det[:,None]
    aligned=np.sum(tang*t[:,0,:3],axis=-1)/np.linalg.norm(tang,axis=-1)
    assert aligned.min()>.999
    expected_w=np.sign(np.sum(np.cross(normal[:,0,:],t[:,0,:3])*bit,axis=-1))
    assert np.array_equal(expected_w,t[:,0,3])
    metrics[mat]=metrics.get(mat,0)+len(i)
   elif check:
    assert 'TEXCOORD_0' not in attrs and 'TANGENT' not in attrs
 return {k:sorted(x) for k,x in data.items()},metrics,tris_total,ratios
def protected(d,b,hovercraft=False):
 # Preserve all physical glazing, existing lights/instrument glyphs, seats,
 # control grips and actual tyres per node; only the real hovercraft skirt
 # shell (the Ground rubber group) is intentionally refinished as EPDM.
 out={}
 for node in d['nodes']:
  if 'mesh' not in node:continue
  for p in d['meshes'][node['mesh']]['primitives']:
   mat=d['materials'][p['material']]['name']
   if mat not in ('glass','dial_face','dial_tick','dial_label','dial_warn','screen',
                  'rubber','tread','seat','warm','teal','amber','violet'):continue
   if hovercraft and mat=='rubber' and node['name']=='Ground':continue
   pos=accessor(d,b,p['attributes']['POSITION'])[accessor(d,b,p['indices']).reshape(-1,3)]
   out.setdefault((node['name'],mat),[]).extend(tuple(x) for x in np.round(pos.reshape(-1,9),6))
 return {k:sorted(x) for k,x in out.items()}
def run():
 p=argparse.ArgumentParser(__doc__);p.add_argument('--baseline',required=True);a=p.parse_args()
 for path in FILES:
  before,bb=glb(subprocess.check_output(['git','show',a.baseline+':'+path],cwd=ROOT))
  after,ab=glb((ROOT/path).read_bytes())
  b,_,n,_=examine(before,bb,False);x,counts,nn,ratios=examine(after,ab,True)
  assert n==nn and b.keys()==x.keys()
  for k in b:
   assert b[k]==x[k],(path,k,"changed geometric triangle")
  assert protected(before,bb,'hovercraft' in path)==protected(after,ab,'hovercraft' in path),(path,'changed tyre/glass/instrument/seat material assignment')
  assert len(before['nodes'])==len(after['nodes'])
  for prior,current in zip(before['nodes'],after['nodes']):
   assert {k:v for k,v in prior.items() if k!='mesh'}=={k:v for k,v in current.items() if k!='mesh'}
  # The old materials remain byte-for-byte identical as definitions; only
  # explicitly coated faces were reassigned. Configurable paint has same factors.
  mats={m['name']:m for m in after['materials']}
  for mat in before['materials']:assert mats[mat['name']]==mat,(path,mat['name'])
  for base,name in PAINT.items():
   assert mats[base]['pbrMetallicRoughness']==mats[name]['pbrMetallicRoughness']
  assert all(set(mats[k]['pbrMetallicRoughness'])=={'baseColorFactor','roughnessFactor','metallicFactor'}
             for k in ('rubber','tread','glass','dial_face','dial_tick','dial_label','screen',*PAINT.values()))
  assert after['samplers']==[{'magFilter':9729,'minFilter':9987,'wrapS':10497,'wrapT':33071}]
  assert len(after['textures'])==3
  print(f"{Path(path).name}: {n} unchanged oriented triangles / {sum(counts.values())} mapped / {len(counts)} actual finish variants / {len(ab)-len(bb):+} bytes")
  print("  UV anisotropy median/p95/max:", " / ".join(f"{r:.3f}" for r in np.percentile(ratios,(50,95,100))))
  for k,v in sorted(counts.items()):print(" ",k,v)
if __name__=='__main__':run()
