"""Validate actual E200 GLB binary geometry, Ground anchor and authored masks.
Run `python assets/studio/discoveries/verify_models.py` (stdlib + Pillow).
No Blender or game import required; this is not a native Bevy import proof.
"""
from pathlib import Path
import hashlib, json, math, struct
from PIL import Image
ROOT=Path(__file__).resolve().parents[3]; SRC=ROOT/'assets/studio/discoveries'; ASSETS=ROOT/'assets'
FAMILIES=('fossil','dinosaur','giant_creature','treasure','wreck','research_station','alien_technology')

def matmul(a,b):
 return [[sum(a[i][k]*b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]
I=[[float(i==j) for j in range(4)] for i in range(4)]
def matrix(node):
 if 'matrix' in node:return [[node['matrix'][j*4+i] for j in range(4)] for i in range(4)]
 x,y,z,w=node.get('rotation',(0,0,0,1));sx,sy,sz=node.get('scale',(1,1,1));tx,ty,tz=node.get('translation',(0,0,0))
 return [[(1-2*y*y-2*z*z)*sx,2*(x*y-z*w)*sy,2*(x*z+y*w)*sz,tx],[2*(x*y+z*w)*sx,(1-2*x*x-2*z*z)*sy,2*(y*z-x*w)*sz,ty],[2*(x*z-y*w)*sx,2*(y*z+x*w)*sy,(1-2*x*x-2*y*y)*sz,tz],[0,0,0,1]]
def transformed(m,p):return tuple(sum(m[i][j]*p[j] for j in range(3))+m[i][3] for i in range(3))
def accession(g,buf,idx):
 a=g['accessors'][idx]; v=g['bufferViews'][a['bufferView']]; assert v['buffer']==0 and 'sparse' not in a
 size={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4}[a['type']]
 fmt={5121:'B',5123:'H',5125:'I',5126:'f'}[a['componentType']]; step=struct.calcsize('<'+fmt*size); stride=v.get('byteStride',step)
 start=v.get('byteOffset',0)+a.get('byteOffset',0); end=start+stride*(a['count']-1)+step
 assert 0<=start and end<=len(buf) and end<=v.get('byteOffset',0)+v['byteLength']
 return [struct.unpack_from('<'+fmt*size,buf,start+i*stride) for i in range(a['count'])]

def validate(row):
 data=(ASSETS/row['asset']).read_bytes(); assert hashlib.sha256(data).hexdigest()==row['sha256']
 magic,version,length=struct.unpack_from('<4sII',data); assert (magic,version,length)==(b'glTF',2,len(data))
 size,kind=struct.unpack_from('<I4s',data,12);assert kind==b'JSON';g=json.loads(data[20:20+size]);nxt=20+size
 n,kind=struct.unpack_from('<I4s',data,nxt);assert kind==b'BIN\0' and nxt+8+n==len(data);buf=data[nxt+8:]
 assert len(g['buffers'])==1 and 'uri' not in g['buffers'][0] and g['buffers'][0]['byteLength']<=len(buf) and 'images' not in g
 roots=g['scenes'][g['scene']]['nodes']; assert len(roots)==1 and g['nodes'][roots[0]]['name']=='Ground'
 assert matrix(g['nodes'][roots[0]])==I
 unique=set();points=[];tris=0;tiny=0;mesh_count=0;all_mat=set();
 def walk(idx,parent):
  nonlocal tris,tiny,mesh_count
  assert idx not in unique;unique.add(idx);node=g['nodes'][idx];m=matmul(parent,matrix(node));assert all(math.isfinite(x) for r in m for x in r)
  if 'mesh' in node:
   mesh_count+=1
   for p in g['meshes'][node['mesh']]['primitives']:
    assert p.get('mode',4)==4;assert 0<=p['material']<len(g['materials']);all_mat.add(p['material'])
    mat=g['materials'][p['material']]['pbrMetallicRoughness'];assert all(0<=c<=1 for c in mat['baseColorFactor']);assert 0<=mat.get('roughnessFactor',1)<=1
    at=p['attributes'];vs=[transformed(m,v) for v in accession(g,buf,at['POSITION'])];ns=accession(g,buf,at['NORMAL']);uv=accession(g,buf,at['TEXCOORD_0'])
    assert len(vs)==len(ns)==len(uv) and all(math.isfinite(x) for v in vs+ns+uv for x in v)
    assert all(abs(sum(x*x for x in normal)-1)<.01 for normal in ns)
    points.extend(vs);ix=[i[0] for i in accession(g,buf,p['indices'])];assert len(ix)%3==0 and min(ix)>=0 and max(ix)<len(vs)
    for i in range(0,len(ix),3):
     a,b,c=(vs[j] for j in ix[i:i+3]);u=[b[k]-a[k] for k in range(3)];v=[c[k]-a[k] for k in range(3)];area2=sum((u[(k+1)%3]*v[(k+2)%3]-u[(k+2)%3]*v[(k+1)%3])**2 for k in range(3))
     if area2<1e-20:tiny+=1
     tris+=1
  for child in node.get('children',[]):walk(child,m)
 walk(roots[0],I)
 lo=min(v[1] for v in points);hi=max(v[1] for v in points);radius=max(math.hypot(v[0],v[2]) for v in points)
 assert len(unique)==len(g['nodes']) and mesh_count==row['objects'] and tris==row['triangles']
 assert abs(lo)<1e-6 and abs(hi-row['actual_max_up_m'])<2e-6 and abs(radius-row['actual_max_rad_m'])<2e-6
 assert hi<row['model_height_m'] and radius<row['footprint_radius_m'] and tiny==0, (row["family"],hi,radius,tiny)
 im=Image.open(ASSETS/row['mask']);assert im.mode=='RGBA' and im.size==(256,256);alpha=im.getchannel('A'); box=alpha.getbbox();assert box and min(box[0],box[1],256-box[2],256-box[3])>=1;coverage=round(sum(alpha.get_flattened_data())/(255*256*256),5);assert .03<coverage<.85
 return dict(family=row['family'],bytes=len(data),triangles=tris,actual_min_up_m=lo,actual_max_up_m=hi,actual_radius_m=radius,material_count=len(all_mat),mask_coverage=coverage,mask_sha256=hashlib.sha256((ASSETS/row['mask']).read_bytes()).hexdigest(),degenerate_triangles=tiny)

if __name__=='__main__':
 manifest=json.loads((SRC/'manifest.json').read_text());assert tuple(r['family'] for r in manifest['models'])==FAMILIES
 results=[validate(r) for r in manifest['models']];assert len({r['mask_sha256'] for r in results})==7
 for row in results:print(row)
 print(f"PASS E200: {len(results)} authored GLBs, {sum(r['triangles'] for r in results):,} real indexed triangles, canonical Ground anchors, finite attributes, exact bounds, 7 distinct silhouette masks; {sum(r['bytes'] for r in results):,} bytes")
