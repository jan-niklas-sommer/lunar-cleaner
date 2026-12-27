#!/usr/bin/env python3
"""Original Cozy groundcover. No source model geometry is loaded. Python 3.9+ stdlib.
The legacy E92/E107 manifest dimensions are a compatibility contract, not source geometry.
All shapes are constructed as closed swept cross-sections or continuous lobed surfaces.
"""
import json, math, random, sys, pathlib, hashlib, struct
from collections import Counter
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parents[1]))
from meshkit import Model, add, sub, mul, dot, cross, norm
TAU=math.tau
MATS={
 'grass_deep':('52766A',0,.87),'grass_jade':('70A188',0,.82),'grass_tip':('B3C896',0,.88),'grass_warm':('92AB79',0,.86),
 'sparse_dark':('628C75',0,.87),'sparse_light':('9DBF90',0,.82),'sparse_tip':('C9D29A',0,.87),
 'moss_deep':('557D6D',0,.94),'moss_green':('7AAB83',0,.94),'moss_soft':('9BBE92',0,.91),'moss_tip':('B3C59A',0,.91),
 'reed_stem':('A2AE76',0,.89),'reed_green':('6C9C85',0,.83),'reed_tips':('B7C991',0,.88),'reed_head':('B58A68',0,.93),'reed_top':('D5B18A',0,.9),
 'dry_base':('926B54',0,.91),'dry_gold':('BA9A70',0,.9),'dry_pale':('DFCC91',0,.88),'dry_seed':('B28361',0,.9),
 'lichen_edge':('8E9D7E',0,.98),'lichen_gold':('A9B38B',0,.96),'lichen_center':('BAC6A2',0,.96),'lichen_mint':('9CAF91',0,.96),
 'succulent_base':('739A8F',0,.75),'succulent_leaf':('93B6A1',0,.76),'succulent_tip':('C9B294',0,.81),'succulent_core':('BCD1AB',0,.77),
 'alpine_shadow':('5B8068',0,.93),'alpine_leaf':('7A9B70',0,.91),'alpine_light':('9DB58A',0,.90),'alpine_pad':('91AC82',0,.91),'alpine_pad_tip':('AEC69B',0,.89),'alpine_ivory':('E2D9AE',0,.89),'alpine_gold':('C9AE6C',0,.91),
 'marsh_base':('517F72',0,.86),'marsh_leaf':('78A69B',0,.82),'marsh_tip':('C1C9A0',0,.86),'marsh_seed':('D9C793',0,.9),
}
# y-top, radius in metres, lowest y. Existing references exactly assets/nature/manifest.toml.
CONTRACT={
 'grass_a': (0.5057,0.4808,-0.0032), 'grass_sparse':(0.3886,0.2786,-0.0055),
 'moss_patch_a':(0.0661,0.3699,-0.0009), 'coastal_reed':(0.4902,0.1881,-0.005), 'dry_tuft':(0.3268,0.1254,-0.005),
 'lichen_mat_a':(0.042,0.36,0.), 'succulent_rosette_a':(0.235,0.26,0.), 'marsh_plant_low_a':(0.30,0.23,0.), 'alpine_cushion_a':(0.205,0.28,-.001)}
OLD={k for k in ('grass_a','grass_sparse','moss_patch_a','coastal_reed','dry_tuft')}

def xy(r,a):return (r*math.cos(a),r*math.sin(a))
def root_model(key):
 m=Model();m.node('Ground');m.node(key,'Ground');return m

def leaf(m, base, angle, reach, height, width, thickness, bow, mats, lod, *, twist=0., low=False, succulent=False, lightweight=False, rounded=False):
 """Solid tapered sculpted lanceolate sweep. No overlapping duplicate planes.
 Each ring has a curved ridge; base, shoulder, apex topology identical across LODs.
 """
 d=(math.cos(angle),0.,math.sin(angle));side=(-d[2],0.,d[0]); up=(0,1,0)
 samples=(([0,.26,.65,1.],[0,.48,1.],[0,.48,1.]) if lightweight else ([0,.18,.43,.70,.9,1.],[0,.25,.6,1.],[0,.48,1.]))[lod]
 if rounded: samples=([0,.17,.36,.60,.82,1],[0,.25,.58,1],[0,.48,1])[lod]
 rings=[]
 for t in samples:
  # Upward rooted growth, radially bent over; leaves on succulent/marsh dip gently at tip.
  r=reach*(t**1.5)
  y=height*(t+bow*t*(1-t))
  if low:y=height*(.18*t+.82*math.sin(.5*math.pi*t))
  c=add(base,add(mul(d,r),mul(up,y)))
  tangent=norm(add(mul(d,reach*(1.5*max(t,.025)**.5)),mul(up,height*(1+bow*(1-2*t)) if not low else height*(.18+.82*.5*math.pi*math.cos(.5*math.pi*t)))))
  u=side;v=norm(cross(tangent,u))
  u,v=norm(add(mul(u,math.cos(twist*t)),mul(v,math.sin(twist*t)))),norm(add(mul(v,math.cos(twist*t)),mul(u,-math.sin(twist*t))))
  shape=(.13+.87*math.sin(math.pi*t)**.63)*(1-.36*t)
  if succulent:shape=(.24+.76*math.sin(math.pi*t)**.67)*(1-.18*t)
  if t==1:shape=.055
  if t==0:shape=.13 if not succulent else .24
  w=width*shape;h=thickness*shape
  # Diamond section with slight ridge. High LOD ring has rounded side shoulders for stronger volume.
  n=6 if lod==0 and (succulent or rounded) else 4
  rings.append([add(c,add(mul(u,w*math.cos(TAU*i/n)),mul(v,h*math.sin(TAU*i/n)))) for i in range(n)])
 def choose(k,i):
  if k>=len(samples)-2:return mats[2]
  return mats[(i+int(k>0))%2]
 m.loft(choose,rings,crease=72 if succulent or rounded else 42,caps=True)

def stem(m,base,angle,reach,height,r,mat,lod):
 d=(math.cos(angle),0.,math.sin(angle)); pts=[]; rings=[]; n=(6,4,4)[lod]
 for t in ((0,.45,1),(0,.55,1),(0,1))[lod]:
  c=add(base,add(mul(d,reach*t*t), (0,height*t,0)));pts.append(c)
  # near-vertical circular stem; modest radius taper
  rings.append([add(c,(r*(1-.45*t)*math.cos(TAU*i/n),0,r*(1-.45*t)*math.sin(TAU*i/n))) for i in range(n)])
 m.loft(mat,rings,crease=70,caps=True); return pts[-1]

def seedhead(m,base,angle,length,r,mats,lod):
 # A curved stem is socketed into a dense seed head; no detached caps.
 n=(6,4,4)[lod]; d=(math.cos(angle),0.,math.sin(angle)); rings=[]
 ts=([0,.33,.72,1],[0,.50,1],[0,.50,1])[lod]
 for t in ts:
  radius=r*(.17+.83*math.sin(math.pi*t)**.65)
  center=add(base,add(mul(d,length*.16*t*t),(0,length*t,0)))
  rings.append([add(center,(radius*math.cos(TAU*i/n),0,radius*math.sin(TAU*i/n))) for i in range(n)])
 m.loft(lambda k,i:mats[1] if k>=len(ts)-2 else mats[0],rings,crease=72,caps=True)

def grass(key,lod,sparse=False,dry=False):
 m=root_model(key); rng=random.Random({'grass_a':271,'grass_sparse':293,'dry_tuft':311}[key])
 # All LODs preserve five boundary/height blades. Others occupy radial sectors and do not cross.
 count=(17,12,8)[lod] if not sparse and not dry else ((7,5,4)[lod] if sparse else (7,5,3)[lod]); total=17 if not sparse and not dry else 9 if dry else 8
 palette=('dry_base','dry_gold','dry_pale') if dry else ('sparse_dark','sparse_light','sparse_tip') if sparse else ('grass_deep','grass_jade','grass_tip')
 plan=[]
 for i in range(total):
  a=TAU*((i*.61803398875)%1)+rng.uniform(-.11,.11); radius=.035+.17*(i%3)/2
  x,z=xy(radius,a); h=rng.uniform(.36,.82); reach=rng.uniform(.23,.66); width=rng.uniform(.032,.062)
  if i==0:h=.99;reach=.19;radius=.02;x,z=xy(radius,a)
  if i in (1,2,3):reach=.79;h=.55+.05*i
  if dry:width*=.75
  plan.append(((x,.008,z),a,reach,h,width,width*.18,rng.uniform(.08,.38),rng.uniform(-.24,.24)))
 for base,a,r,h,w,t,b,tw in plan[:count]:leaf(m,base,a,r,h,w,t,b,palette,lod,twist=tw,lightweight=sparse or dry)
 if dry:
  # Broken rounded terminal panicle, rooted and visible in every LOD.
  for i in range((1,1,1)[lod]):
   a=.83+i*3.1;x,z=xy(.04+i*.07,a); b=(x,0.004,z)
   tip=stem(m,b,a,.18+.07*i,.75-.13*i,.012,'dry_base',lod)
   seedhead(m,add(tip,(0,-.015,0)),a,.16,.038,('dry_seed','dry_gold'),lod)
 return m

def mound(m,base,radius,aspect,height,phase,lod,mats,lichen=False,tuft=False):
 # Continuous closed surfaces. Scalloped outer contours, raised soft tufts and low layered crusts.
 n=((12,8,6)[lod] if tuft else ((32,20,12)[lod] if not lichen else (20,14,10)[lod]))
 if tuft: profiles=([(1,0),(.96,.30),(.72,.76),(.34,1.)],[(1,0),(.86,.48),(.34,1.)],[(1,0),(.42,.88)])[lod]
 elif lichen: profiles=([(1,0),(.99,.16),(.91,.34),(.79,.49),(.61,.35),(.38,.60),(.14,.66)],[(1,0),(.91,.25),(.67,.48),(.20,.62)],[(1,0),(.80,.30),(.25,.58)])[lod]
 else: profiles=([(1,0),(.99,.12),(.90,.32),(.72,.50),(.45,.58),(.17,.61)],[(1,0),(.94,.2),(.70,.47),(.34,.61)],[(1,0),(.92,.25),(.45,.58)])[lod]
 rings=[]
 for frac,h in profiles:
  rr=[]
  for i in range(n):
   a=TAU*i/n
   lobe=1+(.09 if tuft else .18)*math.sin((5 if not lichen else 7)*a+phase)+.055*math.sin(3*a-phase*.7)+.035*math.cos(9*a+.3)
   relief=1+(.18 if not lichen else .10)*math.sin(3*a+phase)*math.sin(math.pi*min(frac,.99))+.09*math.cos(7*a-phase)
   if not lichen and not tuft and h>0:
    px,pz=frac*math.cos(a),frac*math.sin(a)
    for cx,cz,amp,spread in [(-.32,.22,.35,.07),(.20,.35,.30,.055),(.45,-.20,.36,.06),(-.28,-.35,.27,.055),(.05,-.10,.24,.05)]:
     relief+=amp*math.exp(-((px-cx)**2+(pz-cz)**2)/spread)
   rr.append((base[0]+radius*frac*lobe*math.cos(a),base[1]+height*h*relief,base[2]+radius*frac*lobe*math.sin(a)*aspect))
  rings.append(rr)
 def mat(k,i):
  if k==0:return mats[0]
  if lichen:return mats[1 if k in (1,3) else (2 if (i%4!=0) else 3)]
  if tuft:return mats[1 if k==1 else 2+(i%5==0)]
  return mats[1 if k<2 else 2 if (i+k)%7==0 else 1]
 m.loft(mat,rings,crease=88,caps=True)

def mat_patch(key,lod,lichen=False):
 m=root_model(key)
 if lichen:
  # One larger organic encrusting growth and satellite flakes. Broad connected center
  # and fine ridges, not detached stones. Each island rests at ground.
  plans=[((-.12,0,-.05),.64,.81,.41,1.1),((.67,0,-.18),.18,.88,.25,2.1),((.50,0,.53),.16,.83,.21,3.8),((-.59,0,.52),.16,.70,.19,.2)]
  for base,r,asp,h,phase in plans:mound(m,base,r,asp,h,phase,lod,('lichen_edge','lichen_gold','lichen_center','lichen_mint'),True)
 else:
  mound(m,(0,0,0),.9,.78,.70,1.8,lod,('moss_deep','moss_green','moss_soft','moss_tip'))
  # Actual base surface is queried for every cushion center. Cushions are sunk
  # into base crown only, with their visible domes kept apart.
  surface=[tuple(v[i][0] for i in range(j,j+3)) for n in m.nodes.values() for v in n['prims'].values() for j in range(0,len(v),3)]
  def top_at(x,z):
   ys=[]
   for aa,bb,cc in surface:
    ux,uz=bb[0]-aa[0],bb[2]-aa[2];vx,vz=cc[0]-aa[0],cc[2]-aa[2];den=ux*vz-uz*vx
    if abs(den)<1e-12:continue
    dx,dz=x-aa[0],z-aa[2];b=(dx*vz-dz*vx)/den;c=(ux*dz-uz*dx)/den
    if min(b,c,1-b-c)>=-1e-7:ys.append(aa[1]+b*(bb[1]-aa[1])+c*(cc[1]-aa[1]))
   return max(ys) if ys else None
  plans=[(-.25,.18,.20,.27),(.17,.24,.16,.28),(.42,-.16,.18,.26),(-.28,-.28,.19,.27),(.05,-.08,.14,.33),(-.56,.02,.10,.18),(.05,.46,.10,.22),(.27,-.41,.10,.18),(.61,.14,.095,.16),(-.12,-.49,.085,.16),(-.40,.38,.085,.17)]
  for i,(x,z,r,h) in enumerate(plans[:(11,7,5)[lod]]):
   y=top_at(x,z);assert y is not None, 'Moss cushion lacks surface contact'
   mound(m,(x,y-.08,z),r,.85,h,i*1.72,lod,('moss_deep','moss_green','moss_soft','moss_tip'),tuft=True)
 return m

def reeds(key,lod,marsh=False):
 m=root_model(key)
 count=(3,3,2)[lod]; total=3
 pal=('marsh_base','marsh_leaf','marsh_tip') if marsh else ('reed_stem','reed_green','reed_tips')
 # Deterministic broad divergent shoots and their basal growth. Largest 2 kept at every LOD.
 for i in range(count):
  a=.39+TAU*i/total; x,z=xy(.08+.06*i,a); b=(x,.002,z)
  h=([.66,.58,.47,.42] if not marsh else [.50,.43,.31])[i]
  tip=stem(m,b,a,.12+.03*i,h,.017 if marsh else .013,pal[0],lod)
  seedhead(m,add(tip,(0,-.018,0)),a,.14 if marsh else .19,.045 if marsh else .038,(('marsh_seed','marsh_tip') if marsh else ('reed_head','reed_top')),lod)
  leaves=(2,1,1)[lod]
  for j in range(leaves):
   ang=a+(-.78,.65,.1)[j]; leaf(m,add(b,(0,.012,0)),ang,.31+.045*j,.33+.06*j,.075 if marsh else .052,.015 if marsh else .012,.34,pal,lod,twist=.14*(-1)**j,low=marsh,lightweight=True,rounded=marsh)
 return m

def succulent(key,lod):
 m=root_model(key); counts=(11,8,6); total=11; rng=random.Random(822)
 pal=('succulent_base','succulent_leaf','succulent_tip')
 for i in range(counts[lod]):
  a=TAU*((i*.61803398875)%1)+rng.uniform(-.06,.06)
  if i in (0,3):r=.31;h=.70;w=.11;t=.05
  elif i<8:r=.74;h=.33;w=.16;t=.072
  else:r=.53;h=.52;w=.135;t=.065
  x,z=xy(.04 if i in (0,3) or i>=8 else .08,a)
  leaf(m,(x,.027,z),a,r,h,w,t,.35,pal if i not in (0,3) else ('succulent_base','succulent_core','succulent_tip'),lod,twist=.08,low=True,succulent=True,lightweight=True)
 # Low central succulent bud connects to root, never leaves free-floating inner leaves.
 seedhead(m,(0,0,0),.3,.25,.14,('succulent_base','succulent_core'),lod)
 return m

def alpine_cushion(key,lod):
 """Dense rocky-alpine pillow of tiny evergreen leaves, with sparse low ivory blooms."""
 m=root_model(key)
 n=(24,16,12)[lod]; rings=[]
 # The body is a high rounded organic pillow, not a combination of clipping spheres.
 profile=([(1,0),(1,.19),(.95,.44),(.78,.70),(.55,.88),(.22,.96)],[(1,0),(.98,.27),(.80,.68),(.48,.90),(.18,.96)],[(1,0),(.81,.43),(.31,.96)])[lod]
 for r,h in profile:
  ring=[]
  for i in range(n):
   a=TAU*i/n; rr=r*(1+.13*math.sin(5*a+.6)+.045*math.sin(3*a-1.2)+.04*math.sin(9*a-.3))
   y=h*.48*(1+.12*math.cos(3*a+.8)+.16*math.sin(7*a+.2)*r+.06*math.cos(11*a-3*r))
   ring.append((rr*math.cos(a),y,rr*.84*math.sin(a)))
  rings.append(ring)
 m.loft(lambda k,i:'alpine_shadow' if k==0 else ('alpine_light' if (i+2*k)%5==0 else 'alpine_leaf'),rings,crease=88,caps=True)
 surface=[tuple(v[i][0] for i in range(j,j+3)) for node in m.nodes.values() for v in node['prims'].values() for j in range(0,len(v),3)]
 def top_at(x,z):
  ys=[]
  for a,b,c in surface:
   ux,uz=b[0]-a[0],b[2]-a[2];vx,vz=c[0]-a[0],c[2]-a[2];det=ux*vz-uz*vx
   if abs(det)<1e-12:continue
   dx,dz=x-a[0],z-a[2];p=(dx*vz-dz*vx)/det;q=(ux*dz-uz*dx)/det
   if min(p,q,1-p-q)>=-1e-7:ys.append(a[1]+p*(b[1]-a[1])+q*(c[1]-a[1]))
  assert ys,'Alpine leaf or flower lacks crown contact';return max(ys)
 # Radial tiers of overlapping rounded leaflet lobes. The dark continuous
 # center is mostly obscured, so even side views read as foliage, not a boulder.
 rng=random.Random(1937); serial=0
 for tier,(radius,count) in enumerate(((.30,7),(.56,12),(.73,16))):
  # Keep the whole rim and inner crown represented at every distance, even when
  # micro leaf detail is reduced. Each leaf roots into the real core surface.
  counts=((7,12,16),(4,7,9),(3,4,6))[lod]
  for i in range(counts[tier]):
   j=round(i*count/counts[tier]);a=TAU*j/count+tier*.27; x,z=xy(radius,a);z*=.84
   orient=a+rng.uniform(-.24,.24);u=(math.cos(orient),math.sin(orient));v=(-u[1],u[0]);y=top_at(x,z)
   length=(.17,.19,.265)[tier]*rng.uniform(.91,1.08);width=(.115,.11,.13)[tier]*rng.uniform(.90,1.08)
   # Inner and middle cushion leaves stay entirely supported. Rim leaves arc
   # outward, with a buried proximal base and rounded free organic tips.
   nn=(6,5,4)[lod];pad=[];profile=((.64,-.035),(1,.042),(.58,.095)) if lod==0 and tier==2 else ((.94,-.028),(.40,.052)) if lod<=1 else ((.88,-.024),(.43,.066))
   for frac,dy in profile:
    ring=[]
    for k in range(nn):
     t=TAU*k/nn;xx=x+frac*(length*math.cos(t)*u[0]+width*math.sin(t)*v[0]);zz=z+frac*(length*math.cos(t)*u[1]+width*math.sin(t)*v[1])
     # Stable concentric tilted cross-sections prevent nonplanar cap winding.
     # Root is buried at its center, with actual sampled crown supporting it.
     slope=-.10 if tier==0 else -.25 if tier==1 else -.45
     yy=y+dy+slope*((xx-x)*u[0]+(zz-z)*u[1])
     ring.append((xx,yy,zz))
    pad.append(ring)
   color=('alpine_light','alpine_pad','alpine_leaf','alpine_pad_tip')[(serial*7+tier)%4]
   m.loft(lambda k,j:color if k==0 else ('alpine_pad_tip' if serial%4==0 else color),pad,crease=100,caps=True)
   serial+=1
 # Tiny flower heads: integral five-lobed corolla over a short compact stem;
 # ivory petals merge into the gold center, no floating petals or thin decals.
 for i,(x,z) in enumerate(((.04,.02),(-.32,.22),(.40,-.18),(.16,.40))[:(4,3,2)[lod]]):
  y=top_at(x,z);phase=i*.71; height=.15-.008*i; radius=.081-.004*i
  tip=stem(m,(x,y-.028,z),phase,.006,height,.013,'alpine_leaf',2)
  r0=radius; rr=[]; nn=(10,10,10)[lod]
  for frac,dy in ((.22,-.017),(1,.017),(.34,.012),(.15,.021)) if lod==0 else ((.20,-.017),(1,.017),(.30,.021)):
   ring=[]
   for j in range(nn):
    a=TAU*j/nn+phase; radial=r0*frac*(1+.19*math.cos(5*(a-phase))) if frac>=.75 else r0*frac
    ring.append((tip[0]+radial*math.cos(a),tip[1]+dy+(radial/r0)*.007*math.cos(5*(a-phase)),tip[2]+radial*math.sin(a)))
   rr.append(ring)
  m.loft(lambda k,j:'alpine_gold' if k>=len(rr)-2 else 'alpine_ivory',rr,crease=100,caps=True)
 return m

def raw_bounds(m):
 verts=[p for n in m.nodes.values() for prim in n['prims'].values() for p,_ in prim]
 return [[min(p[k] for p in verts) for k in range(3)],[max(p[k] for p in verts) for k in range(3)]],max(math.hypot(p[0],p[2]) for p in verts)

def scale(m,key):
 bounds,r=raw_bounds(m); top,radius,min_y=CONTRACT[key]; xz=radius/r; sy=(top-min_y)/(bounds[1][1]-bounds[0][1]); dy=min_y-bounds[0][1]*sy
 for node in m.nodes.values():
  for mat,v in node['prims'].items():
   node['prims'][mat]=[((p[0]*xz,p[1]*sy+dy,p[2]*xz),norm((n[0]/xz,n[1]/sy,n[2]/xz))) for p,n in v]

BUILDERS={ 'grass_a':lambda k,l:grass(k,l), 'grass_sparse':lambda k,l:grass(k,l,sparse=True), 'dry_tuft':lambda k,l:grass(k,l,dry=True), 'moss_patch_a':mat_patch, 'lichen_mat_a':lambda k,l:mat_patch(k,l,lichen=True), 'coastal_reed':reeds, 'marsh_plant_low_a':lambda k,l:reeds(k,l,marsh=True), 'succulent_rosette_a':succulent, 'alpine_cushion_a':alpine_cushion}

def build():
 rows=[]
 out=HERE/'models';out.mkdir(exist_ok=True)
 for key,fn in BUILDERS.items():
  lodrows=[]
  for lod in range(3):
   m=fn(key,lod);scale(m,key);p=out/f'{key}_lod{lod}.glb';m.save(p,MATS);bounds,r=raw_bounds(m)
   mats=sorted({mat for n in m.nodes.values() for mat in n['prims']}); lodrows.append({'lod':lod,'path':str(p.relative_to(HERE)),'triangles':m.tris(),'materials':mats,'bounds_min_m':[round(x,6) for x in bounds[0]],'bounds_max_m':[round(x,6) for x in bounds[1]],'footprint_radius_m':round(r,6),'height_m':round(bounds[1][1],6),'sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
  rows.append({'key':key,'variant':'replacement_candidate' if key in OLD else 'new_original_candidate','legacy_reference':f'assets/nature/models/{key}.glb' if key in OLD else None,'ground_anchor':'Ground','units':'m','up_axis':'+Y','lods':lodrows})
 (HERE/'manifest.json').write_text(json.dumps({'schema':1,'authoring':'Original deterministic geometry. Legacy files unchanged.','models':rows},indent=2)+'\n')
if __name__=='__main__':build()
