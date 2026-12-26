
"""Original basalt landmarks. Meters, Y-up, -Z forward, buried contact.
No external assets. Coarse mesh samples the same angular/ring lattice.
"""
from pathlib import Path
import math, json, struct, random

HERE=Path(__file__).parent
MATERIALS=[
 ("Dark basalt", [.105,.092,.084],.91),
 ("Weathered broken face", [.185,.166,.149],.84),
 ("Cold pale fracture", [.28,.34,.36],.76),
]
# Each motif is a deliberate geological silhouette (x,z,rx,rz,height,seed,lean).
MOTIFS={
 "twin": [
    (-1.9,-.35,1.63,1.35,6.35,131,.26),
    (1.55,.65,1.48,1.18,4.55,264,-.11),
    (-3.35,1.68,.78,.72,1.46,59,-.3),
    (3.3,-1.45,.92,.78,1.80,44,.16),
    (.1,-2.36,1.05,.72,1.15,61,.10),
 ],
 "ridge": [
    (-4.2,-.4,1.38,1.1,1.66,110,.18),
    (-2.47,.08,1.5,1.34,2.77,125,.31),
    (-.40,.0,1.5,1.45,4.50,128,.34),
    (1.67,-.23,1.44,1.20,3.54,126,.29),
    (3.71,.38,1.58,1.35,1.95,127,.23),
    (-1.2,2.05,1.03,.82,1.04,98,-.10),
 ],
 "crescent": [
    (-3.6,.7,1.25,1.38,1.95,232,-.14),
    (-2.7,-1.68,1.50,1.60,2.82,233,-.08),
    (-.32,-3.0,1.52,1.48,3.30,234,.05),
    (2.12,-2.33,1.38,1.34,2.57,235,.10),
    (3.55,.10,1.22,1.41,1.73,236,.17),
    (3.25,2.14,.86,.92,1.02,237,.18),
 ],
}
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
    l=math.sqrt(dot(a,a))
    return tuple(x/l for x in a)
def emit(out,a,b,c,origin,mat):
    normal=unit(cross(sub(b,a),sub(c,a)))
    toward=tuple((a[i]+b[i]+c[i])/3-origin[i] for i in range(3))
    if dot(normal,toward)<0:
        b,c=c,b
        normal=tuple(-v for v in normal)
    out.append((a,b,c,normal,mat))

def rock(out,spec,coarse):
    cx,cz,rx,rz,h,seed,lean=spec
    rng=random.Random(seed)
    angle0=rng.random()*math.tau
    # Same 12 angular samples in both LODs; the coarse samples are every second.
    angles=[angle0+i*math.tau/12+rng.uniform(-.045,.045) for i in range(12)]
    radial=[rng.uniform(.88,1.06) for _ in angles]
    top_jitter=[rng.uniform(-.055,.052) for _ in angles]
    rings=[]
    # Shared contact/shoulder/crown. High LOD gets two additional fracture rings.
    for ri,(scale,y) in enumerate([(0.82,-.48),(1.,.17*h),(.97,.43*h),(.83,.69*h),(.60,.87*h)]):
        row=[]
        for i,t in enumerate(angles):
            jitter=random.Random(seed*97+ri*13+i).uniform(.95,1.035)
            factor=scale*radial[i]*jitter
            yy=y+top_jitter[i]*h*(ri/4) if ri else y
            row.append((cx+rx*factor*math.cos(t)+lean*(ri/4),yy,cz+rz*factor*math.sin(t)-.18*ri/4))
        rings.append(row)
    if coarse:
        rings=[rings[i][::2] for i in (0,1,4)]
    n=len(rings[0])
    origin=(cx,h*.40,cz)
    for j in range(len(rings)-1):
        for i in range(n):
            k=(i+1)%n
            # The rock body is one closed surface, material boundaries follow the facets.
            m=0 if j==0 else (1 if (i+j+seed)%5!=0 else 0)
            emit(out,rings[j][i],rings[j][k],rings[j+1][i],origin,m)
            emit(out,rings[j][k],rings[j+1][k],rings[j+1][i],origin,m)
    top=(cx+lean*.9-rx*.13,h*.94,cz-rz*.15)
    root=(cx,-.51,cz)
    for i in range(n):
        k=(i+1)%n
        emit(out,rings[-1][i],rings[-1][k],top,origin,2 if (i+seed)%3!=0 else 1)
        emit(out,rings[0][i],rings[0][k],root,origin,0)

def save(name,triangles):
    data=bytearray();views=[];accessors=[];primitives=[]
    def accessor(values,position=False):
        start=len(data)
        for v in values:data.extend(struct.pack('<3f',*v))
        idx=len(views);views.append({"buffer":0,"byteOffset":start,"byteLength":len(data)-start,"target":34962})
        a={"bufferView":idx,"componentType":5126,"count":len(values),"type":"VEC3"}
        if position:
            a["min"]=[min(v[k] for v in values) for k in range(3)]
            a["max"]=[max(v[k] for v in values) for k in range(3)]
        accessors.append(a)
        return len(accessors)-1
    for mat in range(len(MATERIALS)):
        positions=[];normals=[]
        for a,b,c,n,m in triangles:
            if m==mat:positions.extend([a,b,c]);normals.extend([n,n,n])
        primitives.append({"attributes":{"POSITION":accessor(positions,True),"NORMAL":accessor(normals)},"material":mat,"mode":4})
    g={"asset":{"version":"2.0","generator":"Eisplanet E71 original basalt formations"},
       "scene":0,"scenes":[{"nodes":[0]}],
       "nodes":[{"name":"Ground","children":[1]},{"name":"BasaltFormation","mesh":0}],
       "meshes":[{"name":name,"primitives":primitives}],
       "materials":[{"name":n,"pbrMetallicRoughness":{"baseColorFactor":c+[1.0],"metallicFactor":0.0,"roughnessFactor":r}} for n,c,r in MATERIALS],
       "buffers":[{"byteLength":len(data)}],"bufferViews":views,"accessors":accessors}
    j=json.dumps(g,separators=(',',':')).encode();j+=b' '*(-len(j)%4)
    data.extend(b'\0'*(-len(data)%4))
    glb=struct.pack('<4sII','glTF'.encode(),2,12+8+len(j)+8+len(data))+struct.pack('<I4s',len(j),b'JSON')+j+struct.pack('<I4s',len(data),b'BIN\0')+data
    (HERE/f'{name}.glb').write_bytes(glb)
    # Verify closed topology and buried anchor on the emitted triangles.
    edges={}
    for a,b,c,_,_ in triangles:
        for i,j in [(a,b),(b,c),(c,a)]:
            edge=tuple(sorted((i,j)))
            edges[edge]=edges.get(edge,0)+1
    assert all(v==2 for v in edges.values()), f'{name}: open edge'
    bounds=[p for a,b,c,_,_ in triangles for p in (a,b,c)]
    footprint=max(math.hypot(p[0],p[2]) for p in bounds)
    assert min(p[1] for p in bounds)<-.45
    assert footprint<6.5
    print(name,len(triangles),"triangles",len(glb),"bytes",f"footprint={footprint:.2f}m")

for motif,specs in MOTIFS.items():
    for coarse in (False,True):
        triangles=[]
        for spec in specs:rock(triangles,spec,coarse)
        save(motif+('_lod' if coarse else ''),triangles)

