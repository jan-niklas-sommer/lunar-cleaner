#!/usr/bin/env python3
"""Independent GLB structural/mesh audit (not a Bevy or all-intersections proof)."""
import collections,hashlib,json,math,struct,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parent

def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def load(p):
 b=p.read_bytes(); magic,ver,total,n,t=struct.unpack_from('<5I',b)
 assert (magic,ver,total,t)==(0x46546c67,2,len(b),0x4e4f534a),p
 d=json.loads(b[20:20+n]);size,typ=struct.unpack_from('<2I',b,20+n);raw=b[28+n:]
 assert typ==0x004e4942 and size==len(raw)==d['buffers'][0]['byteLength']
 def acc(i):
  a=d['accessors'][i];v=d['bufferViews'][a['bufferView']];off=v.get('byteOffset',0)+a.get('byteOffset',0);fmt={('VEC3',5126):'3f',('VEC2',5126):'2f',('SCALAR',5125):'I'}[(a['type'],a['componentType'])];stride=struct.calcsize('<'+fmt);size=a['count']*stride
  assert off+size<=v['byteOffset']+v['byteLength']<=len(raw);return list(struct.iter_unpack('<'+fmt,raw[off:off+size]))
 assert d['scenes'][0]['nodes']==[0] and d['nodes'][0]=={'name':'Ground','children':[1]},p
 assert 'translation' not in d['nodes'][1] and 'scale' not in d['nodes'][1] and 'rotation' not in d['nodes'][1],p
 seen=set();vertices=[];num=0;bad=[];dup=0
 for pr in d['meshes'][0]['primitives']:
  assert pr['mode']==4
  P=acc(pr['attributes']['POSITION']);N=acc(pr['attributes']['NORMAL']);UV=acc(pr['attributes']['TEXCOORD_0']);I=[x[0] for x in acc(pr['indices'])];assert len(P)==len(N)==len(UV) and len(I)%3==0
  assert all(math.isfinite(x) for a in P+N+UV for x in a),p
  assert all(abs(dot(n,n)-1)<2e-6 for n in N),p
  assert all(0<=i<len(P) for i in I),p
  mat=d['materials'][pr['material']];assert mat['alphaMode']=='OPAQUE' and mat['pbrMetallicRoughness']['metallicFactor']==0.
  for i in range(0,len(I),3):
   idx=I[i:i+3];a,b,c=[P[j] for j in idx];n=cross(sub(b,a),sub(c,a));q=dot(n,n)
   if q<1e-14:bad.append('degenerate')
   else:
    n=tuple(x/math.sqrt(q) for x in n)
    if any(dot(n,N[j])<.999 for j in idx):bad.append('winding/normal')
   key=tuple(sorted(tuple(round(x,6) for x in p) for p in (a,b,c)))
   if key in seen:dup+=1
   seen.add(key)
  num+=len(I)//3;vertices.extend(P)
 lo=[min(p[i] for p in vertices) for i in range(3)];hi=[max(p[i] for p in vertices) for i in range(3)];radius=max(math.hypot(p[0],p[2]) for p in vertices)
 return dict(file=p.name,triangles=num,min_y_m=lo[1],height_m=hi[1],footprint_radius_m=radius,duplicate_faces=dup,invalid_faces=len(bad),sha256=hashlib.sha256(p.read_bytes()).hexdigest())

def main():
 manifest=json.loads((ROOT/'manifest.json').read_text());results=[];errors=[]
 for model in manifest['models']:
  counts=[]
  for lod in model['lods']:
   p=ROOT/lod['file'];r=load(p);results.append(r);counts.append(r['triangles']);
   for field,val in [('triangles',lod['triangles']),('sha256',lod['sha256'])]:
    if r[field]!=val:errors.append(f'{p.name}: {field} mismatch')
   for field,val in [('height_m',model['target_height_m']),('footprint_radius_m',model['target_footprint_radius_m'])]:
    if abs(r[field]-val)>.002:errors.append(f'{p.name}: {field} {r[field]:.6f} != {val}')
   if r['min_y_m']<-.003:errors.append(f'{p.name}: unintended ground clipping')
   if r['invalid_faces'] or r['duplicate_faces']:errors.append(f'{p.name}: {r["invalid_faces"]} invalid {r["duplicate_faces"]} duplicate faces')
  if not counts[0]>counts[1]>counts[2]:errors.append(model['id']+' LOD budget')
  if counts[1]>.75*counts[0] or counts[2]>.75*counts[1]:errors.append(model['id']+' insufficient LOD reduction')
 report={'model_count':len(manifest['models']),'glb_count':len(results),'checks':'GLB header/accessors, finite, Ground identity, normals, winding, duplicate triangular faces, exact manifest bounds/SHA256, LOD reduction; deliberate branch/leaf joints can overlap; no blanket mesh-intersection clearance','errors':errors,'models':results}
 (ROOT/'validation.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'models':len(manifest['models']),'glbs':len(results),'total_triangles':sum(r['triangles'] for r in results),'errors':errors},indent=2));sys.exit(bool(errors))
if __name__=='__main__':main()
