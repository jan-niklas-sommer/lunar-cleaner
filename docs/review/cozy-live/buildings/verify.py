"""Static source identity, actual measured GLB contract and LOD checks; no native acceptance."""
import hashlib,json,struct,tomllib,subprocess
from pathlib import Path
import numpy as np
import trimesh
ROOT=Path(__file__).resolve().parents[4]
def read_glb(p):
 b=p.read_bytes(); magic,version,length=struct.unpack_from('<4sII',b); assert (magic,version,length)==(b'glTF',2,len(b)); n,t=struct.unpack_from('<I4s',b,12); assert t==b'JSON'; return json.loads(b[20:20+n])
def names_world(d):
 out={}; nodes=d['nodes']
 def walk(i,parent):
  n=nodes[i]; m=np.eye(4)
  if 'matrix' in n: m=np.array(n['matrix']).reshape(4,4).T
  else:
   x,y,z,w=n.get('rotation',[0,0,0,1]); m[:3,:3]=np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]])@np.diag(n.get('scale',[1,1,1])); m[:3,3]=n.get('translation',[0,0,0])
  m=parent@m; out.setdefault(n.get('name',''),[]).append((i,m))
  for c in n.get('children',[]): walk(c,m)
 for i in d['scenes'][d.get('scene',0)]['nodes']: walk(i,np.eye(4))
 return out
manifest=json.loads((ROOT/'art/claude-cozy/infrastructure/manifest.json').read_text(encoding='utf-8'))
contracts={Path(c['asset_path']).stem:c for c in tomllib.loads((ROOT/'docs/abnahme/E129-E130-station-authoring.toml').read_text(encoding='utf-8'))['model_assets']}
results={}; totals=dict(files=0,markers=0,colliders=0,moving_joints=0)
for key, model in manifest['modelle'].items():
 if not key.startswith(('base/','workshop/','hangar/')): continue
 label=key.split('/')[-1]; counts=[]; hashes=[]; rec={}
 for lod,f in model['dateien'].items():
  p=ROOT/'assets/models/home_base'/(label+('' if lod=='lod0' else '_'+lod)+'.glb'); digest=hashlib.sha256(p.read_bytes()).hexdigest(); assert digest==f['sha256']; assert digest==hashlib.sha256((ROOT/f['pfad']).read_bytes()).hexdigest(); git_data=subprocess.check_output(['git','show','a4656873:'+f['pfad']],cwd=ROOT); assert hashlib.sha256(git_data).hexdigest()==digest; hashes.append(digest)
  d=read_glb(p); names=names_world(d); scene=trimesh.load(str(p),force='scene',process=False,skip_materials=True)
  # Count glTF primitive triangles as encoded; independent of manifest topology totals.
  tris=sum((d['accessors'][prim['indices']]['count'] if 'indices' in prim else d['accessors'][prim['attributes']['POSITION']]['count'])//3 for n in d['nodes'] if 'mesh' in n for prim in d['meshes'][n['mesh']]['primitives'] if prim.get('mode',4)==4)
  counts.append(tris); totals['files']+=1
  row={'source':f['pfad'],'sha256':digest,'actual_triangles':tris,'manifest_triangles':f['dreiecke'],'clips':[a['name'] for a in d.get('animations',[])],'collider_nodes':sorted(n for n in names if n.startswith('COL_'))}
  if label in contracts:
   c=contracts[label]; errors=[]; gaps=[]; corner_err=[]; volume_err=[]
   for name,value in c['marker_translations_xyz_m'].items():
    assert len(names.get(name,[]))==1,(p,name); gap=float(np.linalg.norm(names[name][0][1][:3,3]-value)); assert gap<=.02,(p,name,gap); gaps.append(gap)
   for collider in c['colliders']:
    name=collider['name']; assert len(names.get(name,[]))==1,(p,name); assert name in scene.graph.nodes_geometry,(p,name); mat,geom=scene.graph.get(name); mesh=scene.geometry[geom].copy(); mesh.apply_transform(mat); mesh.merge_vertices(digits_vertex=3); vertices=np.asarray(mesh.vertices)
    gap=max(float(np.min(np.linalg.norm(vertices-v,axis=1))) for v in np.asarray(collider['corners_xyz_m'])); assert gap<=.02,(p,name,gap); corner_err.append(gap); assert mesh.is_watertight,(p,name,'not watertight'); delta=float(abs(abs(mesh.volume)-collider['enclosed_volume_m3'])); assert delta<=collider['allowed_volume_error_m3'],(p,name,delta); volume_err.append(delta)
   for joint in c['moving_joints']: assert len(names.get(joint['name'],[]))==1,(p,joint['name'])
   row.update(markers=len(gaps),colliders=len(corner_err),moving_joints=len(c['moving_joints']),max_marker_error_m=max(gaps),max_corner_error_m=max(corner_err),max_volume_error_m3=max(volume_err)); totals['markers']+=len(gaps); totals['colliders']+=len(corner_err); totals['moving_joints']+=len(c['moving_joints'])
  else:
   assert {'Leben','Fortschritt'}<=set(row['clips']); assert row['collider_nodes']==['COL_Lavatopf']; assert all(n in names for n in ['Dach','Anzeige_Weltkugel','Anzeige_Weltkugel_Halle','Seitentuer_L_0','Seitentuer_L_1','Seitentuer_R_0','Seitentuer_R_1'])
   row['base_visual_only']=True
  rec[lod]=row
 assert counts[0]>counts[1]>counts[2],(label,counts); assert hashlib.sha256(''.join(hashes).encode()).hexdigest()==model['modell_sha256'],label
 results[key]=rec
report={'source_commit':'a4656873','static_only':True,'totals':totals,'models':results}
(ROOT/'docs/review/cozy-live/buildings/report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8'); print(totals)
