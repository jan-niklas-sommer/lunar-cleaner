#!/usr/bin/env python3
"""E290 original editable procedural desert forms. No Blender/third-party assets.

The cactus is one implicit smooth union of ribbed curved stems; the sandstone
arch is one capped, asymmetric, continuously swept shell with an actual hole.
Geometry, materials, colours, controls and all LODs are deterministic.
CC0-1.0. Run python -B build.py in this directory. Native acceptance is separate.
"""
from pathlib import Path
from math import atan2, cos, sin, sqrt, pi, ceil
import hashlib
import json
import struct

SOURCE=Path(__file__).resolve().parent
OUT=SOURCE.parents[1] / "assets" / "forest" / "desert"
TAU=2*pi

def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,k): return tuple(x*k for x in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def norm(a):
    n=sqrt(dot(a,a))
    return mul(a,1/n) if n>1e-14 else (0.,1.,0.)
def mix(a,b,t): return a+(b-a)*t
def lerp(a,b,t): return tuple(mix(x,y,t) for x,y in zip(a,b))
def clamp(x,a=0.,b=1.): return min(b,max(a,x))
def smooth(a,b,x):
    t=clamp((x-a)/(b-a)); return t*t*(3-2*t)
def smin(a,b,k):
    h=clamp(.5+.5*(b-a)/k)
    return mix(b,a,h)-k*h*(1-h)

def catmull(points,t):
    # Parameter includes both authored endpoint samples exactly.
    seg=min(len(points)-2,int(t*(len(points)-1)));f=t*(len(points)-1)-seg
    a,b,c,d=(points[max(0,seg-1)],points[seg],points[seg+1],points[min(len(points)-1,seg+2)])
    return tuple(.5*((2*y)+(-x+z)*f+(2*x-5*y+4*z-w)*f*f+(-x+3*y-3*z+w)*f*f*f)
                 for x,y,z,w in zip(a,b,c,d))

# metre +Y up, root Ground=(0,0,0). Curves contain x/y/z and rib centre radius.
# Slightly different arm heights, bending before turning upright.
STEMS=[
    [(0.,-.18,0.,.20),(-.035,.25,.005,.265),(-.028,.77,.018,.255),(.014,1.31,.024,.237),(-.017,1.84,.008,.201),(-.010,2.14,-.008,.105)],
    [(-.055,.79,.045,.147),(-.278,.84,.062,.157),(-.461,.99,.085,.152),(-.573,1.26,.105,.139),(-.557,1.56,.101,.118),(-.535,1.80,.077,.068)],
    [(.081,1.06,-.045,.139),(.286,1.09,-.060,.147),(.491,1.24,-.085,.137),(.580,1.46,-.105,.125),(.562,1.79,-.105,.105),(.529,1.96,-.094,.056)],
]

def cactus_segments():
    result=[]
    for curve in STEMS:
        pts=[catmull(curve,i/12) for i in range(13)]
        rows=[]
        for a,b in zip(pts,pts[1:]):
            v=sub(b[:3],a[:3]); inv=1/dot(v,v); tangent=norm(v)
            u=norm(cross(tangent,(0.,0.,1.)));w=cross(tangent,u)
            rows.append((a[:3],v,inv,a[3],b[3],u,w))
        result.append(rows)
    return result
SEGMENTS=cactus_segments()

def cactus_field(x,y,z,amplitude,full=False):
    p=(x,y,z); distances=[]; strongest=(1e9,0.)
    for curve in SEGMENTS:
        closest=1e9; ridge=0.
        for a,v,inv,r0,r1,u,w in curve:
            ax,ay,az=x-a[0],y-a[1],z-a[2]
            t=clamp((ax*v[0]+ay*v[1]+az*v[2])*inv)
            rx,ry,rz=ax-v[0]*t,ay-v[1]*t,az-v[2]*t
            d=sqrt(rx*rx+ry*ry+rz*rz)-mix(r0,r1,t)
            # Nearest capsule segment supplies one stable rib frame; evaluate
            # periodic detail once per stem, not per every grid segment.
            if d<closest:
                closest=d
                best=(rx,ry,rz,u,w,mix(r0,r1,t))
        rx,ry,rz,u,w,r=best
        angle=atan2(rx*w[0]+ry*w[1]+rz*w[2],rx*u[0]+ry*u[1]+rz*u[2])
        ridge=cos(9*angle+.085*y)
        closest-=r*amplitude*ridge
        if closest<strongest[0]: strongest=(closest,ridge)
        distances.append(closest)
    d=smin(smin(distances[0],distances[1],.105),distances[2],.095)
    # A true closed buried stump, not an open cylinder or floating disk.
    d=max(d,-.16-y)
    return (d,strongest[1]) if full else d

def cactus_colour(p,lod):
    x,y,z=p
    _,ridge=cactus_field(x,y,z,.085,True)
    t=clamp(y/2.24)
    base=lerp((.113,.286,.110),(.236,.490,.205),t)
    variation=.96+.11*ridge+.045*sin(x*9.3+z*13.7+y*2.7)
    rgb=mul(base,variation)
    # Restrained warm areole marks baked into the surface, never floating
    # cones or painful photoreal needles. Lower LODs retain the broad ribs.
    if lod==0:
        areole=smooth(.72,.99,ridge)*smooth(.91,.995,cos(y*TAU/.145+x*.53+z*.3))
        rgb=lerp(rgb,(.42,.51,.245),.65*areole)
    return (*tuple(clamp(c) for c in rgb),1.)

def implicit_cactus(lod):
    step=[.060,.108,.174][lod];amp=[.086,.053,.021][lod]
    lo=(-.91,-.247,-.515);hi=(.91,2.48,.515)
    n=tuple(ceil((b-a)/step)+1 for a,b in zip(lo,hi));nx,ny,nz=n
    pts=[];values=[]
    for k in range(nz):
      z=lo[2]+k*step
      for j in range(ny):
        y=lo[1]+j*step
        for i in range(nx):
          x=lo[0]+i*step
          pts.append((x,y,z));d=cactus_field(x,y,z,amp)
          values.append(d if abs(d)>1e-9 else 1e-9)
    verts=[];faces=[];edge_cache={}
    def crossing(a,b):
        key=(min(a,b),max(a,b))
        if key not in edge_cache:
            t=values[a]/(values[a]-values[b]);edge_cache[key]=len(verts)
            verts.append(lerp(pts[a],pts[b],t))
        return edge_cache[key]
    def tri(ids,dir):
        a,b,c=ids
        if dot(cross(sub(verts[b],verts[a]),sub(verts[c],verts[a])),dir)<0:
            b,c=c,b
        faces.append((a,b,c))
    # Consistent 0->6 cube diagonal; shared cell-face diagonals match.
    tets=((0,1,2,6),(0,2,3,6),(0,3,7,6),(0,7,4,6),(0,4,5,6),(0,5,1,6))
    dz=nx*ny
    for k in range(nz-1):
      for j in range(ny-1):
        for i in range(nx-1):
          a=(k*ny+j)*nx+i
          cube=(a,a+1,a+1+nx,a+nx,a+dz,a+1+dz,a+1+nx+dz,a+nx+dz)
          signs=[values[q]<0 for q in cube]
          if all(signs) or not any(signs): continue
          for tet in tets:
            inside=[cube[v] for v in tet if signs[v]];outside=[cube[v] for v in tet if not signs[v]]
            if not inside or not outside: continue
            ci=mul(tuple(map(sum,zip(*(pts[q] for q in inside)))),1/len(inside))
            co=mul(tuple(map(sum,zip(*(pts[q] for q in outside)))),1/len(outside));d=sub(co,ci)
            if len(inside)==2:
                a,b,c,e=(crossing(inside[x],outside[y]) for x,y in ((0,0),(0,1),(1,0),(1,1)))
                tri((a,b,e),d);tri((a,e,c),d)
            else:
                ids=[crossing(q,r) for q in inside for r in outside]
                tri(ids,d)
    # Match conservative design envelopes across LODs without changing root.
    # Lowest feet embed .16m; silhouette width<1.46m before scale cap .90.
    verts=fit_bounds(verts,(-.74,-.16,-.32),(.74,2.25,.32))
    return verts,faces,[cactus_colour(p,lod) for p in verts]

# Asymmetric eroded rock ribbon; centerline and two cross-section radii.
# Wider buttresses on the ground, narrower crown, not a row of primitives.
ARCH=[(-1.35,-.32,-.06,.40,.42),(-1.29,.21,-.055,.42,.42),(-1.10,.93,-.02,.37,.38),
      (-.64,1.77,.035,.29,.30),(.02,2.12,.070,.255,.27),(.78,1.80,-.045,.33,.32),
      (1.20,.91,-.105,.47,.40),(1.38,.22,-.035,.455,.44),(1.43,-.32,.035,.405,.41)]

def arch_colour(p):
    x,y,z=p; height=y+.09*x+.035*sin(x*3.1+z*4.4)
    # Warm quiet sandstone stratum palette, broad bands with interrupted
    # erosion, warm polished shoulders and iron-rich cracks, not bright stripes.
    c=lerp((.39,.139,.054),(.66,.302,.111),smooth(-.1,.65,height))
    c=lerp(c,(.56,.219,.087),smooth(.64,.82,height)* (1-smooth(1.02,1.35,height)))
    c=lerp(c,(.72,.386,.168),smooth(1.28,1.82,height))
    c=lerp(c,(.52,.203,.081),smooth(1.84,2.09,height)* (1-smooth(2.23,2.51,height)))
    broad=.97+.06*sin(x*3.9+z*5.2+y*.6)+.035*cos(y*6.4+x*2.6)
    c=mul(c,broad)
    return (*tuple(clamp(v) for v in c),1.)

def sandstone_arch(lod):
    sections=[44,24,12][lod];sides=[16,10,8][lod]
    verts=[];faces=[]
    for i in range(sections+1):
        t=i/sections;c=catmull(ARCH,t);p=c[:3]
        a=catmull(ARCH,max(0.,t-.0005))[:3];b=catmull(ARCH,min(1.,t+.0005))[:3]
        v=norm(sub(b,a));u=norm(cross((0.,0.,1.),v));w=norm(cross(v,u))
        for j in range(sides):
            theta=TAU*j/sides
            wobble=1+.065*sin(theta*3+t*4.7)+.043*cos(theta*5-t*7.8)+.035*sin(t*19+theta*2)
            q=add(p,add(mul(u,c[3]*cos(theta)*wobble),mul(w,c[4]*sin(theta)*(1+.06*sin(theta*3-t*4.1)))))
            # Differential erosion follows nearly horizontal geological bands.
            fleck=.025*sin(q[1]*24+q[0]*2.1)*(.4+.6*sin(theta*2+t*8)**2)
            q=add(q,mul(add(mul(u,cos(theta)),mul(w,sin(theta))),fleck))
            if i in (0,sections):q=(q[0],-.32,q[2])
            verts.append(q)
    def quad(a,b,c,d,out):
        for ids in ((a,b,c),(a,c,d)):
            i,j,k=ids
            if dot(cross(sub(verts[j],verts[i]),sub(verts[k],verts[i])),out)<0:j,k=k,j
            faces.append((i,j,k))
    for i in range(sections):
        for j in range(sides):
            a=i*sides+j;b=i*sides+(j+1)%sides;c=(i+1)*sides+(j+1)%sides;d=(i+1)*sides+j
            center=catmull(ARCH,(i+.5)/sections)[:3]
            out=sub(mul(add(add(verts[a],verts[b]),add(verts[c],verts[d])),.25),center)
            quad(a,b,c,d,out)
    # Both feet are real flat buried faces: no open tubes or detached plinths.
    for i in (0,sections):
        ring=list(range(i*sides,(i+1)*sides));c=len(verts)
        verts.append(mul(tuple(map(sum,zip(*(verts[j] for j in ring)))),1/sides))
        for j in range(sides):
            a=ring[j];b=ring[(j+1)%sides]
            if cross(sub(verts[a],verts[c]),sub(verts[b],verts[c]))[1]>0:a,b=b,a
            faces.append((c,a,b))
    verts=fit_bounds(verts,(-1.83,-.32,-.49),(1.83,2.46,.49))
    return verts,faces,[arch_colour(p) for p in verts]

def fit_bounds(verts,low,high):
    a=tuple(min(p[i] for p in verts) for i in range(3));b=tuple(max(p[i] for p in verts) for i in range(3))
    return [tuple(low[i]+(p[i]-a[i])/(b[i]-a[i])*(high[i]-low[i]) for i in range(3)) for p in verts]

def normals(verts,faces):
    sums=[(0.,0.,0.) for _ in verts]
    for i,j,k in faces:
        n=cross(sub(verts[j],verts[i]),sub(verts[k],verts[i]))
        for q in (i,j,k):sums[q]=add(sums[q],n)
    return [norm(n) for n in sums]

def glb(file,model,lod,verts,faces,colours,roughness):
    ns=normals(verts,faces);buf=bytearray();views=[];access=[]
    lo=[min(p[i] for p in verts) for i in range(3)];hi=[max(p[i] for p in verts) for i in range(3)]
    def accessor(data,kind,component,target,lanes,bounds=None):
        offset=len(buf);code='f' if component==5126 else 'I'
        flat=[x for row in data for x in row] if lanes>1 else list(data)
        buf.extend(struct.pack('<'+str(len(flat))+code,*flat));length=len(buf)-offset
        while len(buf)%4:buf.append(0)
        view=len(views);views.append({'buffer':0,'byteOffset':offset,'byteLength':length,'target':target})
        a={'bufferView':view,'componentType':component,'count':len(data),'type':kind}
        if bounds:a.update(min=bounds[0],max=bounds[1])
        access.append(a);return len(access)-1
    p=accessor(verts,'VEC3',5126,34962,3,(lo,hi));n=accessor(ns,'VEC3',5126,34962,3)
    c=accessor(colours,'VEC4',5126,34962,4)
    idx=accessor([i for f in faces for i in f],'SCALAR',5125,34963,1)
    doc={'asset':{'version':'2.0','generator':'E290 original procedural desert (CC0-1.0)'},
         'scene':0,'scenes':[{'nodes':[0]}],
         'nodes':[{'name':'Ground','children':[1]},{'name':model+'_solid','mesh':0}],
         'meshes':[{'name':model,'primitives':[{'attributes':{'POSITION':p,'NORMAL':n,'COLOR_0':c},'indices':idx,'material':0,'mode':4}]}],
         'materials':[{'name':model+'_paint','alphaMode':'OPAQUE','doubleSided':False,'pbrMetallicRoughness':{'baseColorFactor':[1,1,1,1],'metallicFactor':0,'roughnessFactor':roughness}}],
         'buffers':[{'byteLength':len(buf)}],'bufferViews':views,'accessors':access,
         'extras':{'license':'CC0-1.0','lod':lod,'metres':True,'groundAnchor':[0,0,0]}}
    js=json.dumps(doc,separators=(',',':'),sort_keys=True).encode();js+=b' '*((-len(js))%4)
    blob=struct.pack('<4sII',b'glTF',2,12+8+len(js)+8+len(buf))+struct.pack('<II',len(js),0x4e4f534a)+js+struct.pack('<II',len(buf),0x004e4942)+buf
    file.write_bytes(blob)
    return {'lod':lod,'file':file.name,'sha256':hashlib.sha256(blob).hexdigest(),'bytes':len(blob),'vertices':len(verts),'triangles':len(faces),'min_m':lo,'max_m':hi}

def main():
    OUT.mkdir(parents=True,exist_ok=True)
    models={}
    for stem,generate,rough in [('saguaro',implicit_cactus,.80),('sandstone_arch',sandstone_arch,.94)]:
        rows=[]
        for lod in range(3):
            vertices,triangles,colours=generate(lod)
            rows.append(glb(OUT/f'{stem}_lod{lod}.glb',stem,lod,vertices,triangles,colours,rough))
        models['desert/'+stem]=rows
    (SOURCE/'manifest.json').write_text(json.dumps({'schema':1,'profile':'E290-desert-original-v1','license':'CC0-1.0','source':'build.py','models':models,'native_acceptance':'pending'},indent=2,sort_keys=True)+'\n',encoding='utf-8')
    for stem,rows in models.items(): print(stem,[(r['lod'],r['vertices'],r['triangles'],r['bytes']) for r in rows])

if __name__=='__main__':main()
