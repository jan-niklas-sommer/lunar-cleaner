"""Audit E154 roof-only vehicle wear semantics against unchanged E152 export.
Read-only for source models; optional JSON catalog output.
Run from E154 worktree or point --repo-root at a repository with fd37c01.
"""
from pathlib import Path
import argparse,collections,subprocess,json
import numpy as np
from check_vehicle_trims import glb,accessor,FILES
from vehicle_weather import PAINT_PREFIX,FROST_SUFFIX,FROST_MIN_NY
ROOT=Path(__file__).resolve().parents[2]
def inv(d,b,check,family):
 faces=collections.defaultdict(list);catalog=[];prims=0;frost_area=0.;paint_area=0.;frost_prims=0;frost_tris=0;weighted_area=0.
 for node in d['nodes']:
  if 'mesh' not in node:continue
  name=node['name']
  for p in d['meshes'][node['mesh']]['primitives']:
   prims+=1;attrs=p['attributes'];material=d['materials'][p['material']]
   mat=material['name'];roof=mat.endswith(FROST_SUFFIX)
   ix=accessor(d,b,p['indices']).reshape(-1,3)
   xyz=accessor(d,b,attrs['POSITION'])[ix]
   n=accessor(d,b,attrs['NORMAL'])[ix]
   area=np.linalg.norm(np.cross(xyz[:,1]-xyz[:,0],xyz[:,2]-xyz[:,0]),axis=-1)*.5
   shape=np.concatenate((xyz,n),axis=-1)
   if 'TEXCOORD_0' in attrs:
    shape=np.concatenate((shape,accessor(d,b,attrs['TEXCOORD_0'])[ix],
                          accessor(d,b,attrs['TANGENT'])[ix]),axis=-1)
   oldmat=mat.removesuffix(FROST_SUFFIX)
   # Exactly the same geometry, normals, UVs and tangent components
   # must remain associated with the same original material family.
   faces[(name,oldmat)].extend(tuple(row) for row in shape.reshape(len(ix),-1))
   up=n[:,0,1]>.22;strict=n[:,0,1]>=.78
   cls=('frost-top' if roof else 'wear/dust' if mat.startswith(PAINT_PREFIX) or mat in ('Vehicle Exterior Trim Hem','Vehicle Exterior Trim Grille') else 'protected')
   if mat.startswith(PAINT_PREFIX):paint_area+=float(area.sum())
   if roof:
    assert check and oldmat.startswith(PAINT_PREFIX)
    assert name in ('Ground','Joint_Chassis'),('weather on moving mechanism',name,mat)
    assert np.min(n[:,:,1])>FROST_MIN_NY-1e-6,(name,mat,np.min(n[:,:,1]))
    assert 'TEXCOORD_0' not in attrs and 'emissiveFactor' not in material and material.get('alphaMode','OPAQUE')=='OPAQUE'
    # Conservative extra geometric guard for the mixed painted ground cab
    # primitive and the open hovercraft deck. These are known authored
    # construction volumes, not a generic runtime Y-position heuristic.
    if family=='g_klasse':
     roof_vol=(xyz[:,:,1]>2.20).all(axis=1)
     bonnet_vol=((xyz[:,:,2]<-1.05)&(xyz[:,:,1]>.95)).all(axis=1)
     assert np.all(roof_vol|bonnet_vol),(family,'protected cabin receives frost')
    if family=='hovercraft':
     assert not np.any((xyz[:,:,1]>.8295).all(axis=1)),(family,'open deck receives frost')
    u=np.clip((n[:,0,1]-.22)/(.78-.22),0.,1.)
    weighted_area+=float(np.sum(area*u*u*(3.-2.*u)))
    frost_area+=float(area.sum());frost_tris+=len(ix);frost_prims+=1
   catalog.append({
     'mesh_node':name,'material':mat,'wear_class':cls,'triangles':len(ix),
     'tri_upward_gt_point22':int(up.sum()),'tri_upward_ge_point78':int(strict.sum()),
     'area_m2':round(float(area.sum()),6),
     'bounds_local':[xyz.reshape(-1,3).min(0).round(5).tolist(),xyz.reshape(-1,3).max(0).round(5).tolist()]
   })
 return {k:sorted(x) for k,x in faces.items()},catalog,dict(primitives=prims,frost_primitives=frost_prims,
      frost_triangles=frost_tris,frost_area_m2=round(frost_area,6),weighted_frost_area_m2=round(weighted_area,6),
      paint_area_m2=round(paint_area,6),
      eligible_source_materials=len({r['material'] for r in catalog if r['wear_class']!='protected'}))
def run():
 p=argparse.ArgumentParser(__doc__)
 p.add_argument('--repo-root',type=Path,default=ROOT)
 p.add_argument('--before-ref',default='fd37c01')
 p.add_argument('--catalog',type=Path)
 a=p.parse_args()
 result={};areas={};weighted={};prims=[]
 for path in FILES:
  before,bb=glb(subprocess.check_output(['git','show',a.before_ref+':'+path],cwd=a.repo_root))
  after,ab=glb((ROOT/path).read_bytes())
  family=Path(path).stem.removesuffix('_lod')
  b,bc,bm=inv(before,bb,False,family);x,xc,xm=inv(after,ab,True,family)
  assert before['buffers']==after['buffers'],(path,'changed binary buffer size')
  for key in ('textures','samplers','images'):
   assert before[key]==after[key],(path,'changed E152 trim texture references')
  assert len(before['nodes'])==len(after['nodes'])
  for prior,current in zip(before['nodes'],after['nodes']):
   assert {k:v for k,v in prior.items() if k!='mesh'}=={k:v for k,v in current.items() if k!='mesh'}
  assert b.keys()==x.keys()
  for k in b:assert b[k]==x[k],(path,k,'changed original geometry/attributes/material family')
  mats={m['name']:m for m in after['materials']}
  for old in before['materials']:assert old==mats[old['name']]
  for name,mat in mats.items():
   if name.endswith(FROST_SUFFIX):
    assert dict(mat,name=name.removesuffix(FROST_SUFFIX))==mats[name.removesuffix(FROST_SUFFIX)]
  assert xm['frost_triangles']>0
  used=[item for item in xc if item['wear_class']=='frost-top']
  family=Path(path).stem.removesuffix('_lod')
  for item in used:
   mat=item['material'];bounds=item['bounds_local'];n=item['mesh_node'];lo,hi=bounds
   if family=='hovercraft':
    # Only exterior blue shoulder slope. No open cockpit deck in this class.
    assert mat=='Vehicle Exterior Paint blue / FrostTop' and .39-1e-5<=lo[1]<.83-1e-5 and hi[1]<=.83+1e-5,(path,item)
   if family=='unimog' and 'orange' in mat:assert lo[1]>=2.84-1e-5,(path,item)
   if family=='unimog' and 'ochre' in mat:assert lo[2]>=-.35-1e-5 and hi[2]<=2.48+1e-5,(path,item)
   if family=='g_klasse':assert 'sage' in mat or 'olive' in mat,(path,item)
  result[path]={'before':bm,'after':xm,'before_catalog':bc,'after_catalog':xc}
  prims.append(xm['primitives']-bm['primitives'])
  areas.setdefault(family,[]).append(xm['frost_area_m2'])
  weighted.setdefault(family,[]).append(xm['weighted_frost_area_m2'])
  print(f"{Path(path).name}: {xm['frost_triangles']} FrostTop tris / {xm['frost_area_m2']:.3f} m², {xm['frost_primitives']} frost prims; +{prims[-1]} total prims; {xm['eligible_source_materials']} baseline-material cache candidates; all geometry/UV/material factors retained")
  for item in used:
   print(" ",item['mesh_node'],item['material'],item['triangles'],item['bounds_local'])
 for family,(high,low) in areas.items():
  delta=abs(high-low)/high
  assert delta<.18,(family,delta)
  a0,a1=weighted[family];dw=abs(a0-a1)/a0
  assert dw<.12,(family,'normal weighted frost area',dw)
  print(f"{family}: full/LOD FrostTop area deviation {100*delta:.2f}%; shader orientation weighted deviation {100*dw:.2f}%")
 print('Total extra primitives across all ten authored levels:',sum(prims))
 if a.catalog:a.catalog.write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n','utf8')
if __name__=='__main__':run()
