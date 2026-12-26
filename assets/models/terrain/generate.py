"""Original procedural Lunex basalt cluster. Pure Python; no external assets.
GLB meters, Y-up, -Z forward, ground anchor y=0, buried contact foundations."""
from pathlib import Path
import math, json, struct, random, zlib
DIR=Path(__file__).parent
MATERIALS=[
 ("Basalt", [0.12,0.10,0.075],0.9),
 ("Weathered face",[0.205,0.17,0.135],0.86),
 ("Pale cold fracture",[0.29,0.35,0.37],0.73),
]
triangles=[]
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
 l=math.sqrt(dot(a,a));return tuple(x/l for x in a)
def emit(a,b,c,origin,mat):
 n=unit(cross(sub(b,a),sub(c,a)))
 mid=tuple((a[i]+b[i]+c[i])/3-origin[i] for i in range(3))
 if dot(n,mid)<0:b,c=c,b;n=tuple(-v for v in n)
 triangles.append((a,b,c,n,mat))
def rock(cx,cz,rx,rz,h,seed):
 rng=random.Random(seed);n=9 if h>.5 else 7
 angle0=rng.random()*math.tau
 angles=[angle0+i*math.tau/n+rng.uniform(-.09,.09) for i in range(n)]
 rings=[]
 for ring,(scale,yy) in enumerate([(0.78,-0.16),(1.0,0.19*h),(0.83,0.59*h),(0.51,0.86*h)]):
  row=[]
  for i,t in enumerate(angles):
   q=scale*rng.uniform(.78,1.08)
   y=yy if not ring else yy+rng.uniform(-.10*h,.085*h)
   row.append((cx+rx*q*math.cos(t)+ring*.018*rx,y,cz+rz*q*math.sin(t)-ring*.035*rz))
  rings.append(row)
 origin=(cx,h*.27,cz)
 for j in range(3):
  for i in range(n):
   k=(i+1)%n
   mat=0 if j==0 else (1 if rng.random()<.78 else 0)
   emit(rings[j][i],rings[j][k],rings[j+1][i],origin,mat)
   emit(rings[j][k],rings[j+1][k],rings[j+1][i],origin,mat)
 top=(cx-rx*.11,h*.91,cz+rz*.10)
 root=(cx,-.17,cz)
 for i in range(n):
  k=(i+1)%n
  emit(rings[-1][i],rings[-1][k],top,origin,2 if rng.random()<.48 else 1)
  emit(rings[0][i],rings[0][k],root,origin,0)
rock(-.22,-.05,.60,.48,.74,121)
rock(.64,.19,.30,.25,.35,87)
rock(-.51,.59,.22,.17,.22,249)

data=bytearray();views=[];accessors=[];primitives=[]
def accessor(values,position=False):
 start=len(data)
 for v in values:data.extend(struct.pack('<3f',*v))
 index=len(views);views.append({"buffer":0,"byteOffset":start,"byteLength":len(data)-start,"target":34962})
 a={"bufferView":index,"componentType":5126,"count":len(values),"type":"VEC3"}
 if position:
  a["min"]=[min(v[k] for v in values) for k in range(3)]
  a["max"]=[max(v[k] for v in values) for k in range(3)]
 accessors.append(a);return len(accessors)-1
for mat in range(len(MATERIALS)):
 p=[];norm=[]
 for a,b,c,n,m in triangles:
  if m==mat:p.extend([a,b,c]);norm.extend([n,n,n])
 primitives.append({"attributes":{"POSITION":accessor(p,True),"NORMAL":accessor(norm)},"material":mat,"mode":4})
g={
 "asset":{"version":"2.0","generator":"Lunex original basalt generator"},
 "scene":0,"scenes":[{"nodes":[0]}],
 "nodes":[{"name":"Ground","children":[1]},{"name":"BasaltCluster","mesh":0}],
 "meshes":[{"name":"BasaltCluster","primitives":primitives}],
 "materials":[{"name":n,"pbrMetallicRoughness":{"baseColorFactor":c+[1.0],"metallicFactor":0.0,"roughnessFactor":r}} for n,c,r in MATERIALS],
 "buffers":[{"byteLength":len(data)}],"bufferViews":views,"accessors":accessors
}
j=json.dumps(g,separators=(',',':')).encode();j+=b' '*(-len(j)%4)
data.extend(b'\0'*(-len(data)%4))
glb=struct.pack('<4sII','glTF'.encode(),2,12+8+len(j)+8+len(data))+struct.pack('<I4s',len(j),b'JSON')+j+struct.pack('<I4s',len(data),b'BIN\0')+data
(DIR/'basalt_cluster.glb').write_bytes(glb)
print(f"{len(triangles)} closed rock triangles, GLB {len(glb)} B")

# Independent orthographic topology/contact sheet using the exact same triangles.
# The images show the model above a flat datum, not a Bevy screenshot.
def render(out,angle,tilt,zoom=150,size=(450,340)):
 w,h=size;pixels=bytearray([26,38,53]*(w*h));zbuf=[float('inf')]*(w*h)
 cam=unit((math.sin(angle)*math.cos(tilt),math.sin(tilt),math.cos(angle)*math.cos(tilt)))
 right=unit(cross((0,1,0),cam));up=cross(cam,right);light=unit((-.6,1,.48))
 def proj(p):return (w/2+dot(p,right)*zoom,h*.64-dot(p,up)*zoom,-dot(p,cam))
 def paint(a,b,c,normal,base):
  a,b,c=map(proj,(a,b,c))
  den=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
  if abs(den)<1e-9:return
  lum=.25+.75*max(0,dot(normal,light))
  col=[round((max(0,min(1,v*lum))**(1/2.2))*255) for v in base]
  for y in range(max(0,int(min(a[1],b[1],c[1]))),min(h,int(max(a[1],b[1],c[1]))+1)):
   for x in range(max(0,int(min(a[0],b[0],c[0]))),min(w,int(max(a[0],b[0],c[0]))+1)):
    l=((b[1]-c[1])*(x+.5-c[0])+(c[0]-b[0])*(y+.5-c[1]))/den
    m=((c[1]-a[1])*(x+.5-c[0])+(a[0]-c[0])*(y+.5-c[1]))/den
    n=1-l-m
    if min(l,m,n)<0:continue
    z=l*a[2]+m*b[2]+n*c[2];i=y*w+x
    if z<zbuf[i]:
     zbuf[i]=z;pixels[3*i:3*i+3]=bytes(col)
 # Ground datum occludes below-ground closed geometry, like planet contact.
 datum=[(-1.6,0,-1.15),(-1.6,0,1.15),(1.6,0,1.15),(1.6,0,-1.15)]
 paint(datum[0],datum[1],datum[2],(0,1,0),(.145,.105,.085));paint(datum[0],datum[2],datum[3],(0,1,0),(.145,.105,.085))
 for a,b,c,n,m in triangles:paint(a,b,c,n,MATERIALS[m][1])
 return pixels
def png(path,w,h,p):
 def chunk(t,v):return struct.pack('>I',len(v))+t+v+struct.pack('>I',zlib.crc32(t+v)&0xffffffff)
 raw=b''.join(b'\0'+p[y*w*3:(y+1)*w*3] for y in range(h))
 path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>2I5B',w,h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))
a=render('a',.6,.45);b=render('b',2.4,.15,204)
sheet=bytearray()
for y in range(340):sheet.extend(a[y*1350:(y+1)*1350]);sheet.extend(b[y*1350:(y+1)*1350])
png(DIR/'terrain_geometry_contact.png',900,340,sheet)
