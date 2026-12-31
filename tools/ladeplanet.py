"""Build the fieldbook snow globe with Python's standard library. Y up, +Z front."""
from math import sin, cos, pi, sqrt, radians
from pathlib import Path
import struct
import json
from lade_dorf import cabin, truck

def add(a,b):
    return tuple(x+y for x,y in zip(a,b))

def cross(a,b):
    x,y,z=a
    u,v,w=b
    return y*w-z*v,z*u-x*w,x*v-y*u

class Model:
    def __init__(self):
        self.vertices=[]
        self.place(0,0,base=0)

    def place(self,lon,lat,scale=1,base=.99):
        a,b=radians(lon),radians(lat)
        def transform(p):
            x,y,z=(v*scale for v in p)
            y+=base
            y,z=y*sin(b)-z*cos(b),y*cos(b)+z*sin(b)
            return x*cos(a)+z*sin(a),y,z*cos(a)-x*sin(a)
        self.transform=transform

    def tri(self,a,b,c,color):
        a,b,c=map(self.transform,(a,b,c))
        n=cross([x-y for x,y in zip(b,a)],[x-y for x,y in zip(c,a)])
        length=sqrt(sum(v*v for v in n))
        if length<1e-10:
            return
        n=tuple(v/length for v in n)
        # Bake cool skylight and a warm key into the little painted facets.
        key=max(0,-.48*n[0]+.72*n[1]+.50*n[2])
        light=.55+.19*n[1]+.47*key
        rgb=tuple(min(1,(v/255)**2.2*(light+t*(1-key))) for v,t in
                  zip(bytes.fromhex(color),(-.10,.02,.19)))
        self.vertices.extend((*p,*n,*rgb,1.) for p in (a,b,c))

    def quad(self,a,b,c,d,color):
        self.tri(a,b,c,color)
        self.tri(a,c,d,color)

    def box(self,p,size,color,rz=0):
        points=[]
        for i in range(8):
            x,y,z=[s*(.5 if i&(1<<k) else -.5) for k,s in enumerate(size)]
            points.append(add(p,(x*cos(rz)-y*sin(rz),x*sin(rz)+y*cos(rz),z)))
        for face in ('0132','4675','0451','2376','0264','1573'):
            self.quad(*(points[int(i)] for i in reversed(face)),color)

    def lathe(self,p,profile,color,count=10,axis='y'):
        def point(ring,i):
            y,rx,rz=ring
            a=2*pi*i/count
            x,z=rx*cos(a),rz*sin(a)
            return add(p,dict(y=(x,y,z),z=(x,-z,y),x=(y,-x,z))[axis])
        for j,(lo,hi) in enumerate(zip(profile,profile[1:])):
            for i in range(count):
                self.quad(point(lo,i),point(hi,i),point(hi,i+1),point(lo,i+1),
                          color(j,i) if callable(color) else color)

    def ball(self,p,r,color,count=10):
        rx,ry,rz=r
        angles=[pi*(i/(count//2)-.5) for i in range(count//2+1)]
        self.lathe(p,[(ry*sin(a),rx*cos(a),rz*cos(a)) for a in angles],color,count)

    def cyl(self,p,radius,h,color,axis='y'):
        r=radius
        self.lathe(p,[(-h/2,0,0),(-h/2,r,r),(h/2,r,r),(h/2,0,0)],color,12,axis)

    def write(self,path):
        data=b''.join(struct.pack('<10f',*v) for v in self.vertices)
        coords=list(zip(*self.vertices))[:3]
        acc=[dict(bufferView=0,byteOffset=offset,componentType=5126,count=len(self.vertices),type=t)
             for offset,t in [(0,'VEC3'),(12,'VEC3'),(24,'VEC4')]]
        acc[0].update(min=list(map(min,coords)),max=list(map(max,coords)))
        doc=dict(asset=dict(version='2.0'),scene=0,scenes=[dict(nodes=[0])],
                 nodes=[dict(name='Winterwald',mesh=0)],
                 meshes=[dict(primitives=[dict(attributes=dict(POSITION=0,NORMAL=1,COLOR_0=2),material=0)])],
                 materials=[dict(pbrMetallicRoughness=dict(metallicFactor=0,roughnessFactor=1))],
                 buffers=[dict(byteLength=len(data))],bufferViews=[dict(buffer=0,byteLength=len(data),byteStride=40,target=34962)],accessors=acc)
        header=json.dumps(doc,separators=(',',':')).encode()
        header+=b' '*(-len(header)%4)
        path.write_bytes(struct.pack('<4sIII4s',b'glTF',2,28+len(header)+len(data),len(header),b'JSON')
                         +header+struct.pack('<I4s',len(data),b'BIN\0')+data)
        print(path,len(self.vertices)//3,'triangles')

snow='f4fcff'
def fir(m):
    m.cyl((0,.10,0),.032,.22,'764635')
    for j in range(3):
        y=.07+j*.105
        r=.148-j*.028
        m.lathe((0,y,0),[(0,0,0),(0,r*.91,r*.91),(.025,r,r),(.175,0,0)],
                ['125157','196668','24827a'][j],8)
        m.lathe((0,y+.059,0),[(0,0,0),(0,r*.81,r*.81),(.021,r*.84,r*.84),(.138,0,0)],snow,8)

def cat(m):
    ginger,cream,ink='ed8031','fff0cd','322231'
    m.ball((0,.147,0),(.133,.169,.112),ginger)
    m.ball((0,.127,.067),(.081,.121,.064),cream)
    m.ball((0,.322,.032),(.186,.148,.148),ginger,18)
    for s in (-1,1):
        m.ball((s*.083,.032,.076),(.059,.047,.067),cream)
        m.lathe((s*.115,.39,.033),[(0,0,0),(0,.074,.069),(.151,.009,.009),(.153,0,0)],ginger,8)
        m.lathe((s*.115,.414,.061),[(0,0,0),(0,.044,.048),(.098,0,0)],'ef9983',8)
        m.ball((s*.077,.335,.164),(.026,.034,.021),ink)
        m.ball((s*.071,.346,.182),(.008,.009,.006),snow)
        m.ball((s*.033,.278,.165),(.047,.036,.027),cream)
    m.ball((0,.295,.19),(.018,.012,.009),ink)
    for i in (-1,0,1):
        m.ball((i*.038,.425,.116),(.012,.036,.014),'a44321')
    for i in range(9):
        a=i*pi/16
        m.ball((.085+.135*sin(a),.22-.151*cos(a),-.04),(.042,)*3,
               cream if i>=7 else ('ad4524' if i in (3,6) else ginger))

m=Model()
def ice(j,i):
    edge=5+round(1.3*sin(i*pi/6)+.7*cos(i*pi/3))
    return '78bccc' if j<edge else ('b2e0e9' if j==edge else 'e0f3f6')
m.ball((0,0,0),(1,1,1),ice,36)
for lon,lat,shape,scale in [(0,58,cat,1.14),(-41,24,cabin,1.18),(36,12,truck,1.24),
                             (139,38,cabin,1.1),(205,4,cabin,1),(276,-19,truck,1)]:
    m.place(lon,lat,scale)
    m.lathe((0,0,0),[(-.14,0,0),(-.08,.285,.232),(-.025,.302,.238),(0,.278,.215),(0,0,0)],snow,20)
    shape(m)
for lat,longitudes in [(73,[101,231]),(44,[52,82,187,238,270]),(18,[2,72,97,168,242,276]),
                       (-9,[-41,-16,9,65,112,150,178,232]),(-36,[4,43,86,127,196,239,319]),
                       (-65,[60,164,258])]:
    for lon in longitudes:
        m.place(lon,lat,.57+((lon*13)%43)/100)
        fir(m)
m.write(Path(__file__).resolve().parents[1]/'assets/ui/winterwald.glb')
