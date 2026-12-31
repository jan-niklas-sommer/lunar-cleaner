"""Build the fieldbook snow globe with Python's standard library. Y up, +Z front."""
from math import sin, cos, pi, sqrt, radians
from ladeassets import ROOT, COZY, HOST, TOOL, anchors, parts
from ladeflamme import flame
from ladepose import _point
from ladespieler import MOUNT, PITCH
from functools import cache
import struct
import json


def add(a,b):
    return tuple(x+y for x,y in zip(a,b))

def cross(a,b):
    x,y,z=a
    u,v,w=b
    return y*w-z*v,z*u-x*w,x*v-y*u

class Model:
    def __init__(self):
        self.vertices=[]
        self.indices=[]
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
        self.indices.extend(range(len(self.vertices), len(self.vertices)+3))
        for point in (a,b,c):
            self.vertex(point,n,tuple((v/255)**2.2 for v in bytes.fromhex(color)))

    def vertex(self,point,n,color):
        key=max(0,-.48*n[0]+.72*n[1]+.50*n[2])
        light=.59+.16*n[1]+.46*key
        rgb=[round(255*min(1,max(0,v*(light+t*(1-key))))) for v,t in
             zip(color,(-.08,.02,.16))]
        self.vertices.append((*point,*n,*rgb,255))

    def original(self,path,yaw,offset=(0,0,0),*,snowy=False):
        a=radians(yaw)
        def turn(p):
            x,y,z=add(p,offset)
            return self.transform((x*cos(a)+z*sin(a),y,z*cos(a)-x*sin(a)))
        origin=turn((0,0,0))
        source = snow_load(path) if snowy else parts(path)
        for points,normals,colors,indices in source:
            points=list(map(turn,points))
            start=len(self.vertices)
            self.indices.extend(start+i for i in indices)
            if normals is None:
                # Skinning changes the fur silhouette. Average the posed face normals.
                normals=[(0,0,0)]*len(points)
                for i,j,k in zip(*[iter(indices)]*3):
                    a0,b,c=[points[v] for v in (i,j,k)]
                    n=cross([x-y for x,y in zip(b,a0)],[x-y for x,y in zip(c,a0)])
                    for v in (i,j,k):
                        normals[v]=add(normals[v],n)
            else:
                normals=[tuple(x-y for x,y in zip(turn(n),origin)) for n in normals]
            for point,n,color in zip(points,normals,colors,strict=True):
                length=sqrt(sum(v*v for v in n))
                unit=tuple(v/length for v in n) if length else (0,1,0)
                self.vertex(point,unit,color)

    def snow_surface(self, profile, segments, globe=False):
        """Share ring vertices across the seam and use one vertex per pole."""
        previous = None
        for y, rx, rz, lift in profile:
            ring = []
            for i in range(segments if rx else 1):
                angle = 2*pi*i/segments
                point = self.transform((rx*cos(angle), y, rz*sin(angle)))
                radial = unit(point)
                if globe:
                    normal = radial
                else:
                    # Ease the shading into the sphere where the snowbanks meet it.
                    up = unit(self.transform((0, 0, 0)))
                    normal = unit(mix(radial, up, lift))
                ring.append(len(self.vertices))
                self.vertex(point, normal, snow_color(radial, lift))
            if not rx:
                ring *= segments
            if previous:
                for i in range(segments):
                    a, b = previous[i-1], previous[i]
                    c, d = ring[i-1], ring[i]
                    if c != d:
                        self.indices.extend((a, c, d))
                    if a != b:
                        self.indices.extend((a, d, b))
            previous = ring

    def write(self,path):
        # Bounding sphere fits the portrait camera at every rotation.
        limit=sqrt(1.45**2+6.05**2)*sin(.56/2)
        assert all(sum(x*x for x in v[:3]) < limit**2 for v in self.vertices)
        assert len(self.indices)%3==0 and 0<=min(self.indices)<=max(self.indices)<len(self.vertices)
        verts=b''.join(struct.pack('<6f4B',*v) for v in self.vertices)
        indices=struct.pack(f'<{len(self.indices)}I',*self.indices)
        data=verts+indices
        coords=list(zip(*self.vertices))[:3]
        acc=[dict(bufferView=0,byteOffset=offset,componentType=5126,count=len(self.vertices),type=t)
             for offset,t in [(0,'VEC3'),(12,'VEC3'),(24,'VEC4')]]
        acc[2].update(componentType=5121,normalized=True)
        acc.append(dict(bufferView=1,componentType=5125,count=len(self.indices),type='SCALAR'))
        acc[0].update(min=list(map(min,coords)),max=list(map(max,coords)))
        doc=dict(asset=dict(version='2.0'),scene=0,scenes=[dict(nodes=[0])],
                 nodes=[dict(name='Winterwald',mesh=0)],
                 meshes=[dict(primitives=[dict(attributes=dict(POSITION=0,NORMAL=1,COLOR_0=2),indices=3,material=0)])],
                 materials=[dict(pbrMetallicRoughness=dict(metallicFactor=0,roughnessFactor=1))],
                 buffers=[dict(byteLength=len(data))],bufferViews=[dict(buffer=0,byteLength=len(verts),byteStride=28,target=34962),
                     dict(buffer=0,byteOffset=len(verts),byteLength=len(indices),target=34963)],accessors=acc)
        header=json.dumps(doc,separators=(',',':')).encode()
        header+=b' '*(-len(header)%4)
        path.write_bytes(struct.pack('<4sIII4s',b'glTF',2,28+len(header)+len(data),len(header),b'JSON')
                         +header+struct.pack('<I4s',len(data),b'BIN\0')+data)
        print(path,len(self.indices)//3,'triangles')

def unit(v):
    length = sqrt(sum(t*t for t in v))
    return tuple(t/length for t in v)


def mix(a, b, t):
    return tuple(x+(y-x)*t for x,y in zip(a,b))


def smooth(t):
    t = min(1., max(0., t))
    return t*t*(3-2*t)


def snow_color(direction, lift):
    # Linear RGB. Sample in 3D so the soft snow line wraps without a seam.
    x,y,z = direction
    wave = .093*sin(4*x+2*z) + .048*cos(6*z-3*y) + .025*sin(9*x-5*z)
    cover = smooth((y+.86+wave)/.83)
    base = mix((.32,.62,.77), (.84,.94,.98), cover)
    powder = smooth(.49+.24*y+.18*sin(5*z+2*y)+.12*cos(7*x-4*z)+.18*lift)
    return mix(base, (.975,.99,1.), powder*(.24+.76*cover))


@cache
def snow_load(path):
    """Raise the upper surfaces in local Y before orienting the tree on the globe."""
    source = parts(path)
    height = max(y for points,*_ in source for _,y,_ in points)
    wood = path.parent.name == 'rocks-deadwood'
    depth = height*(.105 if wood else .044)
    # Share displacement across material splits, including bark and cut end grain.
    lift = {}
    painted = []
    for points,normals,colors,indices in source:
        shades = []
        for p,n,color in zip(points,normals,colors,strict=True):
            x,y,z = p
            relief = .08*sin(14*x/height+5*z/height)+.04*cos(17*z/height)
            weight = smooth((n[1]+relief-.06)/.52)*smooth(y/(height*.22))
            lift[p] = max(lift.get(p,0),depth*weight)
            snow = mix((.68,.84,.96),(.97,.99,1.),smooth(n[1]))
            shades.append(mix(color,snow,weight))
        painted.append((points,normals,shades,indices))

    # Very small twigs can be thinner than the snow. Limit the lift locally
    # until all faces retain their original winding, without adding a shell.
    def face(a,b,c):
        return cross([x-y for x,y in zip(b,a)], [x-y for x,y in zip(c,a)])

    def raised(p):
        return (p[0],p[1]+lift[p],p[2])

    faces = []
    for points,_,_,indices in source:
        for i,j,k in zip(*[iter(indices)]*3):
            abc = (points[i],points[j],points[k])
            normal = face(*abc)
            faces.append((abc,normal,sum(t*t for t in normal)))
    for _ in range(24):
        limited = set()
        for abc,normal,area2 in faces:
            candidate = face(*(raised(p) for p in abc))
            if sum(a*b for a,b in zip(normal,candidate)) < .25*area2:
                limited.update(abc)
        if not limited:
            break
        for p in limited:
            lift[p] *= .5
    else:
        raise ValueError(f'Unstable snow surface on {path}')
    assert max(lift.values()) > depth*.9
    return [([raised(p) for p in pts],ns,rgb,idx) for pts,ns,rgb,idx in painted]


m=Model()
# Unit sphere with exact radial normals, including the two shared poles.
profile = [(sin(pi*j/96), cos(pi*j/96), cos(pi*j/96), 0) for j in range(-47,48)]
m.snow_surface([(-1,0,0,0), *profile, (1,0,0,0)], 192, globe=True)


def drift(rx,rz):
    # Keep the flat contact radius for boots, paws and foundations.
    profile = [(-.16,0,0,0), (-.09,rx,rz,0), (-.026,rx*1.03,rz*1.03,0)]
    for j in range(1,7):
        a = pi*j/12
        r = .94+.09*cos(a)
        profile.append((-.026*(1-sin(a)),rx*r,rz*r,smooth(j/6)))
    m.snow_surface([*profile, (0,0,0,1)], 72)


# Common ground plane for buildings and their separately authored frost layer.
for lon,lat,name,scale,yaw in [(-43,30,'foerster',.074,-145),
                               (140,36,'ausguck',.054,154),
                               (217,5,'kraeuter',.066,-159)]:
    m.place(lon,lat,base=1.002)
    drift(4.95*scale,5.25*scale)
    m.place(lon,lat,scale,base=1.002)
    for suffix in ('','_frost'):
        m.original(COZY/f'villages/haeuser/huette_{name}{suffix}_lod2.glb',yaw,(0,0,.72))

m.place(0,64,base=1.002)
drift(.276,.352)
m.place(0,64,1.25,base=1.002)
m.original(COZY/'tiere/katze_lod2.glb',166,(0,0,-.055))

for lon,lat,yaw in [(39,17,105),(267,-28,-105)]:
    m.place(lon,lat,base=1.002)
    drift(.352,.249)
    m.place(lon,lat,.096,base=1.002)
    m.original(ROOT/'assets/models/waldflotte/front/unimog_lod2.glb',yaw)

# Side-on vignette. Keep the boots and jet on the same flat part of the snow.
m.place(-63,-6,base=1.002)
drift(.206,.337)
m.place(-63,-6,.294,base=1.002)
surface=m.transform
yaw=radians(-166)
def player_space(point):
    x,y,z=add(point,(0,0,.49))
    return (x*cos(yaw)+z*sin(yaw),y,z*cos(yaw)-x*sin(yaw))

m.transform=lambda point: surface(player_space(point))
m.original(HOST,0)
m.original(TOOL,0)
nozzle=_point(MOUNT,anchors()['Nozzle'])
reach=-nozzle[1]/sin(PITCH)
impact=add(nozzle,(0,reach*sin(PITCH),-reach*cos(PITCH)))
assert reach>0 and abs(impact[1])<1e-6
feet=[p for points,*_ in parts(HOST) for p in points if abs(p[1])<.001]
assert feet
for contact in [impact,*feet]:
    x,_,z=player_space(contact)
    assert .294*sqrt((x/.206)**2+(z/.337)**2)<.94
flame(m,nozzle,impact)

# Mix tall, narrow crowns with low spreading ones. Leave the player and
# vehicle silhouettes clear and put one log in the opening view.
forest = [
    (70, [(141,'pine_b'),(236,'birch_a')]),
    (43, [(67,'pine_b'),(92,'birch_a'),(190,'pine_a'),(238,'mountain_birch'),(269,'pine_b')]),
    (17, [(2,'birch_a'),(76,'frost_willow_a'),(108,'pine_sparse'),(172,'pine_b'),(267,'pine_a')]),
    (-10,[(-16,'pine_a'),(66,'birch_b'),(119,'broadleaf_canopy'),(187,'pine_sparse'),(243,'pine_b')]),
    (-37,[(3,'frost_willow_b'),(43,'pine_b'),(86,'pine_sapling'),(129,'birch_a'),
          (195,'mountain_birch'),(232,'pine_a'),(318,'pine_b')]),
    (-65,[(60,'pine_a'),(164,'birch_b'),(258,'pine_sparse')]),
]
for lat,trees in forest:
    for lon,name in trees:
        family='conifers' if name.startswith('pine_') else 'trees'
        path=COZY/f'nature/{family}/{name}_lod2.glb'
        height=max(p[1] for vertices,*_ in parts(path) for p in vertices)
        size=.27+.004*((lon*13)%43)
        if name.startswith(('frost_willow','mountain_birch','broadleaf')):
            size=.226
        m.place(lon,lat,size/height)
        m.original(path,lon*7,snowy=True)

for lon,lat,yaw in [(11,-10,12),(155,-10,-14)]:
    m.place(lon,lat,base=1.002)
    drift(.266,.145)
    m.place(lon,lat,.157,base=1.002)
    m.original(COZY/'nature/rocks-deadwood/fallen_log_lod2.glb',yaw,snowy=True)
m.place(41,-9,.19)
m.original(COZY/'nature/rocks-deadwood/root_stump_lod2.glb',33,snowy=True)
m.write(ROOT/'assets/ui/winterwald.glb')
