"""Original vehicle trim chart and material helpers.
Coordinate convention: glTF image V down; tangent w preserves UV handedness.
Only tagged authored faces map to the atlas; paint remains independently tintable.
"""
from math import sqrt

PAINT={k:"Vehicle Exterior Paint "+k for k in ("sage","olive","orange","ochre","blue","navy","ivory","red","ship","shipdark")}
TRIM={
 "Vehicle Exterior Trim Seal": (0,"293C43",.62),
 "Vehicle Cabin Trim Seal": (0,"26373D",.54),
 "Vehicle Cabin Trim Composite": (1,"34434C",.37),
 "Vehicle Exterior Trim Grille": (2,"27373E",.66),
 "Vehicle Exterior Trim Hem": (3,"A7BABE",.49),
 "Vehicle Cabin Trim Hem": (3,"7C959F",.36),
}
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def mul(a,x):return tuple(t*x for t in a)
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def mag(a):return sqrt(dot(a,a))
def unit(a):
 l=mag(a)
 assert l>1e-10
 return mul(a,1/l)
def trim_spec(fallback,material,*axes):
 # Nonnegative axis 0,1,2 = both orientations, negative -(axis+1) = outward negative only.
 return fallback,material,tuple(pair for a in axes for pair in ((a,1),(a,-1)) if a>=0)+tuple((-a-1,-1) for a in axes if a<0)
def v_span(row,width):
 px=min(90.,max(2.,width*1024.))
 return ((row*128+64-px/2)/512.,(row*128+64+px/2)/512.)
def strip_chart(q,row,u0=None,u1=None,cross_width=None):
 """Quad ordered A0,A1,B1,B0. Arc/glazing U anchors shared, V across actual lip."""
 assert len(q)==4
 edge=sub(q[1],q[0]);along=unit(edge)
 l=(mag(edge)+mag(sub(q[2],q[3])))*.5
 joins=(sub(q[3],q[0]),sub(q[2],q[1]))
 shift=[dot(v,along) for v in joins]
 widths=[mag(sub(v,mul(along,d))) for v,d in zip(joins,shift)]
 width=sum(widths)/2
 # Select one longitudinal density per continuous real strip. Correct the
 # tangent-parallel shear of a tapered window surround rather than forcing
 # both rings into identical U. The top strip border cannot cross its guard.
 w=cross_width if cross_width is not None else width
 scale=min(2.,90./(512.*max(w,.001)))
 a=(u0 if u0 is not None else 0)*scale; b=(u1 if u1 is not None else l)*scale
 vmax=[min(90./512.,max(2./512.,w0*scale)) for w0 in widths]
 base=(row*128+64)/512.-max(vmax)*.5
 return [(a,base),(b,base),(b+shift[1]*scale,base+vmax[1]),(a+shift[0]*scale,base+vmax[0])]
def local_chart(ps,row,box=None):
 """One orthonormal chart for the entire polygon. No per-triangle resets.
 Project the most useful horizontal/long axis and use a guarded cross-strip.
 """
 e=sub(ps[1],ps[0]);f=sub(ps[2],ps[0]);n=unit(cross(e,f))
 candidates=[]
 for i,axis in enumerate(((1.,0.,0.),(0.,0.,1.),(0.,1.,0.))):
  v=sub(axis,mul(n,dot(n,axis)))
  if mag(v)<.5:continue
  u=unit(v);r=[dot(p,u) for p in ps]
  extent=sum(abs(t)*sz for t,sz in zip(u,box[1])) if box else max(r)-min(r)
  candidates.append((extent,-i,u))
 _,_,u=max(candidates)
 v=unit(cross(n,u))
 us=[dot(p,u) for p in ps];vs=[dot(p,v) for p in ps]
 if box:
  span=sum(abs(t)*sz for t,sz in zip(v,box[1]));start=dot(box[0],v)-span/2
 else:span=max(vs)-min(vs);start=min(vs)
 assert span>1e-9
 lo,hi=v_span(row,span)
 scale=(hi-lo)/span
 # Preserve local aspect wherever possible, but keep cooling slots intentionally
 # coarse and low contrast. A single physical pitch serves all full/LOD models.
 u_scale= max(scale,min(0.80,scale*1.35)) if row==2 else scale
 return [(x*u_scale,lo+(y-start)*scale) for x,y in zip(us,vs)]
def tangent(ps,uv,n):
 e,f=sub(ps[1],ps[0]),sub(ps[2],ps[0]);a,b=sub(uv[1],uv[0]),sub(uv[2],uv[0])
 det=a[0]*b[1]-a[1]*b[0];assert abs(det)>1e-12
 t=mul(sub(mul(e,b[1]),mul(f,a[1])),1/det)
 q=mul(sub(mul(f,a[0]),mul(e,b[0])),1/det)
 t=unit(sub(t,mul(n,dot(t,n))))
 return (*t,1. if dot(cross(n,t),q)>=0 else -1.)
def material_texture(m,key):
 row,_,scale=TRIM[key];p=m["pbrMetallicRoughness"]
 tint=.78 if row==2 else (.58 if "Cabin" in key else .67) if row==3 else 1.
 p.update(baseColorFactor=[tint,tint,tint,1.],metallicFactor=.66 if row==3 else 1.,roughnessFactor=1.,
          baseColorTexture={"index":0},metallicRoughnessTexture={"index":2})
 m.update(normalTexture={"index":1,"scale":1.},occlusionTexture={"index":2,"strength":.72})
