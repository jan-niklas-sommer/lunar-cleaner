"""E200 original authored procedural geometry, Blender 5.2.
Run from repo: blender --background --factory-startup --threads 2 --python assets/studio/discoveries/build_models.py
Output canonical GLBs and top-projection masks under assets/models/discoveries; editable recipe, measured manifest and proof here. Optional CPU preview: -- --preview.
No external meshes/images/music, no stock assets, no modifications to Claude models.
"""
import bpy, bmesh, math, sys, json, struct, zlib, hashlib, random
from mathutils import Vector
from math import sin, cos, pi
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
SRC=ROOT/'assets/studio/discoveries'; OUT=ROOT/'assets/models/discoveries'
OUT.mkdir(parents=True,exist_ok=True)
M={}; current=None; objects=[]

def srgb(h):
 rgb=[int(h[i:i+2],16)/255 for i in [0,2,4]]
 return [x/12.92 if x<=.04045 else ((x+.055)/1.055)**2.4 for x in rgb]
def material(name,h,rough=.72,metal=0.,glow=0.):
 if name in M:return M[name]
 m=bpy.data.materials.new(name);c=srgb(h);m.diffuse_color=(*c,1);m.use_nodes=True
 node=m.node_tree.nodes.get('Principled BSDF');node.inputs['Base Color'].default_value=(*c,1);node.inputs['Roughness'].default_value=rough;node.inputs['Metallic'].default_value=metal
 if glow:
  node.inputs['Emission Color'].default_value=(*c,1);node.inputs['Emission Strength'].default_value=glow
 M[name]=m;return m
def palette():
 return dict(rock=material('Shale | dusty teal','738C8A'),rock2=material('Sediment | clay','A68B78'),rock3=material('Mineral | weathered slate','536E70'),sand=material('Soft ancient sand','BDAE8F'),bone=material('Old ivory','F0D9B3',.78),bone2=material('Fossil warm edge','CDAB83',.71),dark=material('Cavity | deep petrel','294C50',.84),mint=material('Glacial mint','A2CDBB'),lav=material('Cloverback lavender','827EAA',.64),purple=material('Cloverback fin','565D84',.76),belly=material('Soft almond belly','F0D9BD'),peach=material('Fins apricot','DBA67D'),paint=material('Polar enamel','E8DABB',.52),petrol=material('Petrol enamel','3E7776',.59),brass=material('Aged brass','D7A25F',.38,.35),wood=material('Chest cedar','936D50',.76),wood2=material('Chest oak','BB9369',.71),iron=material('Weathered steel','718582',.46,.35),copper=material('Oxidized copper','AC755C',.45,.32),glass=material('Survey dark glass','4A8188',.24,.15),teal=material('Alien jade','80D9BA',.34,.08,.28),amber=material('Signal amber','F5C47E',.38,.05,.22),pad=material('Soft frost-stone','DDE5D2',.81))

def clean():
 global objects,current
 bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
 for m in list(bpy.data.meshes):
  if m.users==0:bpy.data.meshes.remove(m)
 current=bpy.data.objects.new('Ground',None);bpy.context.collection.objects.link(current);objects=[]
 return current
def attach(o,name,mat,base=False):
 o.name=name;o.parent=current;o['proxy_include']=not base
 if mat:o.data.materials.append(mat)
 objects.append(o);return o
def mesh(name,verts,faces,mat,smooth=False,base=False):
 data=bpy.data.meshes.new(name);data.from_pydata(verts,[],faces);data.update()
 bm=bmesh.new();bm.from_mesh(data);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(data);bm.free()
 for p in data.polygons:p.use_smooth=smooth
 uv=data.uv_layers.new(name='SurfaceUV');mn=[min(v[i] for v in verts) for i in range(3)];mx=[max(v[i] for v in verts) for i in range(3)]
 for poly in data.polygons:
  for li in poly.loop_indices:
   v=data.vertices[data.loops[li].vertex_index].co;uv.data[li].uv=((v.x-mn[0])/max(mx[0]-mn[0],.001),(v.y-mn[1])/max(mx[1]-mn[1],.001))
 o=bpy.data.objects.new(name,data);bpy.context.collection.objects.link(o);return attach(o,name,mat,base)
def box(name,pos,size,mat,bevel=.025,rot=None,base=False):
 bpy.ops.mesh.primitive_cube_add(size=1,location=pos);o=bpy.context.object;o.scale=size;bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 if rot:o.rotation_euler=rot
 if bevel:
  mod=o.modifiers.new('Physical rounded edge','BEVEL');mod.width=min(bevel,min(size)*.42);mod.segments=3;mod.limit_method='ANGLE';mod.harden_normals=True
  norm=o.modifiers.new('Stable face normals','WEIGHTED_NORMAL');norm.keep_sharp=True
 return attach(o,name,mat,base)
def ell(name,pos,size,mat,seg=24,rings=12,rot=None,base=False):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=seg,ring_count=rings,radius=1,location=pos);o=bpy.context.object;o.scale=size
 bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 if rot:o.rotation_euler=rot
 for p in o.data.polygons:p.use_smooth=True
 return attach(o,name,mat,base)
def loft_x(name,sections,mat,sides=20,cap0=True,cap1=True,smooth=True):
 # x, y center, z center, y radius, z radius; real continuous silhouette
 verts=[];faces=[]
 for x,y,z,ry,rz in sections:
  for i in range(sides):
   t=2*pi*i/sides;verts.append((x,y+ry*cos(t),z+rz*sin(t)))
 for j in range(len(sections)-1):
  for i in range(sides):a=j*sides+i;b=j*sides+(i+1)%sides;faces.append((a,b,b+sides,a+sides))
 if cap0:faces.append(tuple(reversed(range(sides))))
 if cap1:faces.append(tuple((len(sections)-1)*sides+i for i in range(sides)))
 return mesh(name,verts,faces,mat,smooth)
def tube(name,pts,radii,mat,sides=10,aspect=1.,base=False):
 # Parallel transported-ish cross section; use Z as stable initial reference.
 verts=[];faces=[];pp=[Vector(p) for p in pts];prev=None
 closed=len(pp)>3 and (pp[0]-pp[-1]).length<1e-6
 if closed:pp=pp[:-1]
 for i,p in enumerate(pp):
  t=((pp[(i+1)%len(pp)]-pp[(i-1)%len(pp)]) if closed else (pp[min(i+1,len(pp)-1)]-pp[max(i-1,0)])).normalized();up=Vector((0,0,1));up=up-t*up.dot(t)
  if up.length<1e-5:up=Vector((0,1,0));up=up-t*up.dot(t)
  up.normalize();side=t.cross(up).normalized()
  if prev is not None and side.dot(prev)<0:side=-side;up=-up
  prev=side;r=radii[i] if isinstance(radii,(list,tuple)) else radii
  for j in range(sides):a=2*pi*j/sides;v=p+side*(r*cos(a))+up*(r*aspect*sin(a));verts.append(tuple(v))
 for i in range(len(pp) if closed else len(pp)-1):
  k=(i+1)%len(pp)
  for j in range(sides):a=i*sides+j;b=i*sides+(j+1)%sides;faces.append((a,b,k*sides+(j+1)%sides,k*sides+j))
 if not closed:faces.extend([tuple(reversed(range(sides))),tuple((len(pp)-1)*sides+j for j in range(sides))])
 return mesh(name,verts,faces,mat,True,base)
def arc(name,center,r,rr,mat,a0=0.,a1=2*pi,plane='xy',steps=38):
 cx,cy,cz=center;pts=[]
 for i in range(steps+1):
  a=a0+(a1-a0)*i/steps;u=r*cos(a);v=r*sin(a)
  pts.append((cx+u,cy+v,cz) if plane=='xy' else (cx+u,cy,cz+v) if plane=='xz' else (cx,cy+u,cz+v))
 return tube(name,pts,rr,mat,10)
def slab(name,rx,ry,h,mat,seed=12,base=True):
 rng=random.Random(seed);N=24;rad=[1.+rng.uniform(-.075,.075) for _ in range(N)];verts=[];faces=[]
 for z,scale in [(0.,.85),(.035,.98),(h*.64,1.),(h,.88)]:
  for i in range(N):a=2*pi*i/N;verts.append((rx*rad[i]*scale*cos(a),ry*rad[i]*scale*sin(a),z))
 for j in range(3):
  for i in range(N):a=j*N+i;b=j*N+(i+1)%N;faces.append((a,b,b+N,a+N))
 faces.append(tuple(reversed(range(N))));faces.append(tuple(3*N+i for i in range(N)))
 return mesh(name,verts,faces,mat,False,base)
def apply_bool(obj,cut_name,pos,scale):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=20,ring_count=14,radius=1,location=pos);c=bpy.context.object;c.name=cut_name;c.scale=scale;bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 # Both objects share identical Ground transform, cutter evaluated in world.
 mod=obj.modifiers.new('Sculpted cavity','BOOLEAN');mod.operation='DIFFERENCE';mod.solver='EXACT';mod.object=c
 bpy.context.view_layer.objects.active=obj
 try:bpy.ops.object.modifier_apply(modifier=mod.name)
 finally:bpy.data.objects.remove(c,do_unlink=True)
 return obj

def fossil(P):
 slab('Organic shale, beveled sediment strata',.83,.64,.19,P['rock'],11)
 # Broad warm shell inside eroded matrix, spiral integrated as thick actual relief.
 ell('Preserved ammonite shell, broad body',(0.02,-.025,.207),(.64,.51,.077),P['bone2'],32,16,base=True)
 pts=[];radii=[]
 for i in range(90):a=.15+i/89*4.65*pi;r=.035+.47*i/89;pts.append((r*cos(a),.84*r*sin(a),.258+.012*i/89));radii.append(.028+.060*i/89)
 tube('Continuous widening ammonite chambers',pts,radii,P['bone'],12,.53)
 for i in range(12):
  a=3.0*pi+i/11*1.6*pi;r=.035+.47*(a-.15)/(4.65*pi);p=(r*cos(a),.84*r*sin(a),.284)
  # Raised thin chamber ribs follow shell radial direction and have actual bases.
  dr=(cos(a),.84*sin(a),0);tube('Shell chamber ridge '+str(i),[(p[0]-.043*dr[0],p[1]-.043*dr[1],p[2]),(p[0],p[1],p[2]+.017),(p[0]+.043*dr[0],p[1]+.043*dr[1],p[2])],.011,P['bone2'],8)
 for pos,scale in [((-.57,.26,.18),(.10,.08,.03)),((.57,.22,.18),(.07,.08,.03)),((-.29,-.48,.16),(.055,.05,.024))]:ell('Stone grain',pos,scale,P['rock3'],12,6,base=True)

def dinosaur(P):
 slab('Exposed compact sediment pedestal',1.80,.84,.13,P['rock2'],21)
 skull=loft_x('Unified long dinosaur cranial bone',[(-1.61,0,.33,.13,.10),(-1.43,0,.43,.24,.22),(-1.21,0,.53,.31,.31),(-1.00,0,.56,.34,.33),(-.78,0,.48,.20,.24),(-.63,0,.36,.10,.10)],P['bone'],24)
 for sign in [-1,1]:apply_bool(skull,'real eye socket',(-1.07,sign*.285,.63),(.15,.16,.135));apply_bool(skull,'nostril cavity',(-1.48,sign*.19,.45),(.07,.085,.065))
 for sign in [-1,1]:
  jaw=[(-1.63,sign*.08,.22),(-1.46,sign*.23,.22),(-1.19,sign*.28,.23),(-.88,sign*.22,.27),(-.79,sign*.17,.32)]
  tube('Separate curved lower jaw '+str(sign),jaw,[.045,.060,.065,.060,.047],P['bone2'],12,.76)
  for i in range(5):
   x=-1.52+i*.105;y=sign*(.16+.018*i);tube('Rounded tooth',[(x,y,.323),(x+.014,y,.267)],[.026,.012],P['bone'],8)
 # One structural spine with connected vertebral discs. Ribs rise from it,
 # bow sideways and rest in dark sediment; tail curves organically.
 spine=[(-.70,0,.25),(-.43,0,.34),(-.16,.025,.42),(.18,.04,.45),(.52,.04,.42),(.82,0,.33),(1.1,-.04,.24),(1.38,-.16,.17),(1.57,-.29,.155)]
 tube('Connected vertebral spine',spine,[.075,.095,.105,.106,.10,.09,.075,.05,.027],P['bone2'],12)
 for j,(x,y,z) in enumerate(spine[:-1]):
  ell('Rounded vertebra '+str(j),(x,y,z),(.086,.126 if j<6 else .082,.112 if j<6 else .073),P['bone'],16,8)
  if 1<=j<=5:
   w=[.0,.38,.53,.57,.53,.37][j]
   for sign in [-1,1]:
    pts=[(x-.035,y,z+.04),(x+.03,y+sign*w*.43,z+.09),(x+.075,y+sign*w*.83,z-.025),(x+.09,y+sign*w,.22),(x+.04,y+sign*w*.94,.145)]
    tube('Curved rib '+str(j)+' '+str(sign),pts,[.045,.046,.039,.032,.022],P['bone'],10)
 # Two flared hip plates, laid flat, tied directly to main spine.
 for sign in [-1,1]:ell('Hip bone',(.66,sign*.17,.265),(.24,.18,.075),P['bone'],18,10,rot=(0,0,sign*.23))

def giant(P):
 # A single broad sleeping ancient clover-backed animal with tail and head
 # flowing into one closed continuous loft, rather than a pile of spheres.
 loft_x('Cloverback body and head',[(-1.85,0,.18,.055,.06),(-1.62,0,.25,.19,.15),(-1.28,0,.40,.48,.31),(-.92,0,.58,.76,.46),(-.35,0,.67,.91,.56),(.24,0,.66,.92,.55),(.78,0,.56,.75,.45),(1.18,0,.47,.54,.35),(1.43,0,.40,.32,.24),(1.56,0,.38,.10,.12)],P['lav'],32)
 # Belly is contiguous enough to touch ground through supported flippers.
 ell('Warm muzzle chest',(.98,0,.31),(.49,.54,.26),P['belly'],28,14)
 for sign in [-1,1]:
  pts=[(-.18,sign*.59,.37),(.02,sign*.9,.27),(.17,sign*1.16,.18),(.37,sign*1.36,.10),(.51,sign*1.40,.08)]
  tube('Layered broad front flipper '+str(sign),pts,[.30,.26,.19,.11,.032],P['purple'],14,.43)
  tube('Tail fin '+str(sign),[(-1.56,sign*.09,.18),(-1.72,sign*.34,.13),(-1.90,sign*.53,.08),(-2.01,sign*.60,.05)],[.12,.13,.09,.026],P['mint'],12,.48)
  # closed eye and tiny brow follow actual convex cheek, no loose eyeball.
  pts=[(.92,sign*.659,.61),(1.02,sign*.595,.57),(1.12,sign*.536,.56),(1.18,sign*.504,.59)]
  tube('Soft sleeping eyelid '+str(sign),pts,.022,P['dark'],10,.72)
  ell('Apricot cheek patch',(1.18,sign*.48,.445),(.12,.022,.07),P['peach'],18,8,rot=(0,0,sign*.22))
 # Layered clover-like dorsal shell scutes sit in a continuous ridge.
 for x,z,w in [(-.98,.93,.34),(-.55,1.11,.40),(-.06,1.18,.43),(.40,1.11,.34),(.78,.97,.25)]:
  ell('Mint dorsal scute',(x,0,z),(.25,w,.18),P['mint'],22,12,rot=(0,.13,0))
  ell('Warm scute center',(x+.015,0,z+.151),(.12,w*.42,.035),P['belly'],16,8)
 tube('Small curved smile',[(1.36,-.17,.302),(1.43,-.09,.282),(1.46,0,.28),(1.43,.09,.282),(1.36,.17,.302)],.014,P['dark'],10)

def treasure(P):
 # Tapered chest body with real support bottom and distinct barrel lid.
 box('Cedar chest body',(0,0,.22),(1.10,.66,.39),P['wood'],.065)
 box('Deep reveal seam',(0,0,.408),(1.07,.62,.045),P['dark'],.012)
 N=16;verts=[];faces=[];X=.55;R=.322;z0=.405
 for x in [-X,X]:
  for i in range(N+1):a=i*pi/N;verts.append((x,R*cos(a),z0+.235*sin(a)))
 stride=N+1
 for i in range(N):faces.append((i,i+1,i+1+stride,i+stride))
 faces.append(tuple(range(stride)));faces.append(tuple(reversed(range(stride,stride*2))));faces.append((0,N,N+stride,stride))
 mesh('Arched lid, continuous barrel shell',verts,faces,P['wood2'],True)
 for x in [-.39,.39]:
  pts=[]
  for i in range(23):a=i*pi/22;pts.append((x,(R+.006)*cos(a),z0+.241*sin(a)))
  tube('Rounded brass lid hoop',pts,.036,P['brass'],10,.65)
  for y in [-.331,.331]:box('Body hoop',(x,y,.22),(.074,.043,.35),P['brass'],.015)
  box('Grounded brass foot',(x,0,.025),(.15,.54,.05),P['iron'],.013)
 for x in [-.35,.35]:
  box('Hinge seat',(x,.341,.407),(.13,.058,.10),P['brass'],.012);tube('Axial hinge pin',[(x-.065,.372,.42),(x+.065,.372,.42)],.020,P['iron'],10)
 box('Recessed lock plate',(0,-.353,.402),(.22,.055,.18),P['brass'],.035)
 box('Keyhole pocket',(0,-.384,.409),(.062,.014,.078),P['dark'],.014)
 tube('Front latch ring',[(-.045,-.392,.46),(-.05,-.406,.51),(0,-.416,.535),(.05,-.406,.51),(.045,-.392,.46)],.018,P['iron'],10)
 for x in [-.36,.36]:
  for y in [-.355,.355]:ell('Recess rivet',(x,y,.28),(.018,.012,.018),P['iron'],12,6)

def wreck(P):
 sections=[(-1.73,0,.36,.07,.07),(-1.59,0,.49,.28,.22),(-1.27,0,.65,.59,.48),(-.70,0,.68,.67,.57),(-.02,0,.60,.63,.54),(.43,0,.48,.58,.44),(.82,0,.39,.45,.32)]
 # Open aft shell with actual inner annular wall and visible framework.
 hull=loft_x('Crashed survey pod worn enamel hull',sections,P['paint'],24,True,False)
 rear=sections[-1];x,y,z,ry,rz=rear
 verts=[];faces=[];N=24
 for offset,scale in [(0.,1.),(.0,.79),(-.30,.75)]:
  for i in range(N):a=2*pi*i/N;verts.append((x+offset,y+ry*scale*cos(a),z+rz*scale*sin(a)))
 for k in range(2):
  for i in range(N):j=(i+1)%N;faces.append((k*N+i,k*N+j,(k+1)*N+j,(k+1)*N+i))
 mesh('Real open torn rear rim and inner return',verts,faces,P['iron'],True)
 for xx in [.49,.67,.79]:arc('Exposed internal support rib',(xx,0,.39),.25,.023,P['copper'],0,2*pi,'yz',30)
 tube('Broken interior cooling coil',[(.36,-.16,.35),(.55,-.15,.42),(.71,-.07,.48),(.82,.01,.42)],[.044,.044,.035,.02],P['copper'],12)
 # Opaque dark recessed viewport set into a bounded physical frame; this is
 # a broken relic, not a playable duplicate Claude spacecraft.
 ell('Indented dark survey viewport',(-.87,-.57,.77),(.35,.085,.22),P['glass'],24,12,rot=(0,0,.06))
 tube('Real window frame',[(-.87+.37*cos(a*2*pi/36),-.635,.77+.24*sin(a*2*pi/36)) for a in range(37)],.028,P['iron'],12)
 # Detached bent fin laid on ground with visible structural edge.
 pts=[(-.33,.41,.35),(.40,.56,.29),(.72,.93,.15),(.19,1.33,.056),(-.37,1.02,.08)]
 verts=pts+[(x,y,z-.045) for x,y,z in pts];faces=[(0,1,2,3,4),(9,8,7,6,5)]+[(i,(i+1)%5,(i+1)%5+5,i+5) for i in range(5)]
 mesh('Dented integrated landing fin',verts,faces,P['petrol'],False)
 box('Bent ground skid',(-.50,-.40,.065),(.74,.12,.13),P['iron'],.045,rot=(0,0,-.11))
 tube('Twisted copper tie',[(.32,-.33,.43),(.61,-.55,.29),(.83,-.65,.16),(.99,-.61,.045)],[.035,.035,.029,.016],P['copper'],10)
 for x,y in [(.87,.64),(.55,-.77),(-.60,.69)]:box('Broken panel offcut',(x,y,.065),(.22,.14,.10),P['petrol'],.025,rot=(0,0,.43))

def station(P):
 # Ruined portable field survey kit – not a functional building replacement.
 box('Ground survey sled',(-.25,0,.075),(1.62,1.06,.15),P['petrol'],.075)
 box('Cream insulated equipment shell',(-.27,0,.40),(1.35,.91,.61),P['paint'],.115)
 box('Petrol recessed console frame',(-.31,-.457,.46),(.86,.06,.36),P['petrol'],.040)
 box('Deep display panel',(-.43,-.493,.49),(.51,.035,.23),P['dark'],.025)
 box('Faded embedded screen',(-.43,-.515,.495),(.45,.012,.17),P['glass'],.021)
 for x,z in [(-.14,.55),(-.14,.44),(.03,.55),(.03,.44)]:ell('Physical switch',(x,-.512,z),(.032,.016,.028),P['brass'],14,8)
 box('Fractured hinged top electronics cover',(-.21,.17,.77),(1.01,.60,.09),P['iron'],.028,rot=(.28,0,.03))
 # Pole has real flanged mount and collapsed mast pivot. Connect to tilted
 # parabolic dish; no unattached antenna discs or cables through walls.
 box('Antenna flanged bracket',(.48,.19,.26),(.30,.28,.27),P['iron'],.048)
 tube('Collapsed mast',[(.49,.20,.39),(.65,.23,.69),(.87,.28,.91),(1.08,.32,1.13)],[.06,.059,.054,.047],P['iron'],12)
 center=Vector((1.13,.34,1.13));axis=Vector((.65,-.23,.7)).normalized();u=axis.cross(Vector((0,1,0))).normalized();w=axis.cross(u).normalized()
 verts=[];faces=[];N=32;R=.37
 for k in range(5):
  r=max(.001,R*k/4);z=(r/R)**2*.14
  # dished cross section concavity forwards
  for j in range(N):a=2*pi*j/N;v=center+u*(r*cos(a))+w*(r*sin(a))+axis*z;verts.append(tuple(v))
 for k in range(4):
  for j in range(N):a=k*N+j;b=k*N+(j+1)%N;faces.append((a,b,b+N,a+N))
 dish=mesh('Actual concave sector survey dish',verts,faces,P['paint'],True);mod=dish.modifiers.new('Manufactured shell thickness','SOLIDIFY');mod.thickness=.025
 tube('Dish feed mount',[tuple(center),tuple(center+axis*.22),tuple(center+axis*.26)],[.042,.034,.022],P['brass'],10)
 # Spill of bundled conduit physically connects mount and panel through external bracket.
 tube('Twisted instrument conduit',[(.50,-.10,.55),(.58,-.38,.41),(.49,-.54,.20),(.30,-.46,.20),(.27,-.32,.29)],[.037,.039,.04,.039,.034],P['copper'],12)

def alien(P):
 slab('Ancient dark polished base',.82,.70,.14,P['rock3'],41)
 # Three curved basalt prongs support a grounded pale core and banded ring.
 for j in range(3):
  a=j*2*pi/3;pts=[]
  for r,z in [(.62,.10),(.62,.27),(.53,.57),(.39,.84),(.27,1.10)]:pts.append((r*cos(a),r*sin(a),z))
  tube('Sculpted basalt cradle '+str(j),pts,[.16,.17,.14,.11,.075],P['dark'],8,.88)
  trace=[((r+.014)*cos(a),(r+.014)*sin(a),z) for r,z in [(.63,.27),(.55,.55),(.43,.80),(.29,1.04)]]
  tube('Embedded jade channel '+str(j),trace,.035,P['teal'],8)
 ell('Cradled mysterious solid core',(0,0,.88),(.30,.30,.34),P['teal'],28,16)
 arc('Metallic interlocking physical equator band',(0,0,.88),.309,.047,P['brass'],0,2*pi,'xy',52)
 arc('Asymmetric upper bearing arc',(0,0,.88),.35,.037,P['iron'],-.28*pi,1.15*pi,'xz',40)
 for j in range(3):
  a=j*2*pi/3;ell('Embedded basal seal',(.46*cos(a),.46*sin(a),.153),(.073,.073,.03),P['amber'],14,8)

BUILD=[('fossil',fossil),('dinosaur',dinosaur),('giant_creature',giant),('treasure',treasure),('wreck',wreck),('research_station',station),('alien_technology',alien)]

def all_triangles(o):
 e=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=e.to_mesh();m.calc_loop_triangles();mw=e.matrix_world
 tri=[tuple(mw@m.vertices[i].co for i in t.vertices) for t in m.loop_triangles]
 e.to_mesh_clear();return tri

def png(path,w,h,pixels):
 def chunk(tag,data):return struct.pack('!I',len(data))+tag+data+struct.pack('!I',zlib.crc32(tag+data)&0xffffffff)
 raw=b''.join(b'\x00'+bytes(pixels[y*w*4:(y+1)*w*4]) for y in range(h))
 path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!2I5B',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw,9))+chunk(b'IEND',b''))
def mask(path,tri,r):
 # Genuine orthographic silhouette of actual visible authored pieces, no
 # slab padding, 2x antialias. R is the measured frozen footprint envelope.
 S=256;A=512;pix=bytearray(A*A)
 for t in tri:
  q=[((p.x/r*.5+.5)*(A-1),(.5-p.y/r*.5)*(A-1)) for p in t];a,b,c=q
  lo=max(0,int(min(x[0] for x in q)));hi=min(A-1,int(max(x[0] for x in q))+1);y0=max(0,int(min(x[1] for x in q)));y1=min(A-1,int(max(x[1] for x in q))+1)
  den=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
  if abs(den)<1e-10:continue
  for y in range(y0,y1+1):
   for x in range(lo,hi+1):
    u=((x+.5-a[0])*(c[1]-a[1])-(y+.5-a[1])*(c[0]-a[0]))/den;v=((b[0]-a[0])*(y+.5-a[1])-(b[1]-a[1])*(x+.5-a[0]))/den
    if u>=0 and v>=0 and u+v<=1:pix[y*A+x]=255
 rgba=bytearray(S*S*4)
 for y in range(S):
  for x in range(S):i=(2*y)*A+2*x;v=(pix[i]+pix[i+1]+pix[i+A]+pix[i+A+1])//4;j=(y*S+x)*4;rgba[j:j+4]=bytes((255,255,255,v))
 png(path,S,S,rgba)

def preview(name,r,h):
 # CPU single frame product proof under same gentle cool/warm studio light,
 # no other repo renderer or game activity. Model geometry is unchanged.
 scene=bpy.context.scene
 scene.render.engine='CYCLES';scene.cycles.device='CPU';scene.cycles.samples=12;scene.cycles.use_denoising=True
 scene.render.resolution_x=600;scene.render.resolution_y=480;scene.render.resolution_percentage=100
 scene.render.threads_mode='FIXED';scene.render.threads=2
 scene.world.color=(.24,.29,.30)
 scene.world.use_nodes=True;scene.world.node_tree.nodes.get('Background').inputs[0].default_value=(.32,.42,.45,1);scene.world.node_tree.nodes.get('Background').inputs[1].default_value=.5
 floor=material('Review neutral floor','ABC7BC',.9)
 bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,-.006));bpy.context.object.data.materials.append(floor)
 for position,energy,color,size in [((3,-4,6),540,(1,.84,.68),5),((-4,1,4),310,(.67,.88,1),4),((1,5,6),450,(.94,.97,1),3)]:
  ld=bpy.data.lights.new('Soft studio','AREA');ld.energy=energy;ld.color=color;ld.shape='DISK';ld.size=size;o=bpy.data.objects.new('Soft studio',ld);bpy.context.collection.objects.link(o);o.location=position;o.rotation_euler=(Vector((0,0,h*.4))-o.location).to_track_quat('-Z','Y').to_euler()
 cam=bpy.data.cameras.new('Review camera');cam.type='ORTHO';cam.ortho_scale=max(2.2*r,1.35*h)*1.12;o=bpy.data.objects.new('Review camera',cam);bpy.context.collection.objects.link(o);o.location=(3.5,-5.7,4.0);target=Vector((0,0,h*.43));o.rotation_euler=(target-o.location).to_track_quat('-Z','Y').to_euler();scene.camera=o
 scene.render.image_settings.file_format='PNG';scene.render.filepath=str(SRC/'proof'/f'{name}.png');scene.render.film_transparent=False
 try:scene.view_settings.view_transform='AgX';scene.view_settings.look='AgX - Medium High Contrast'
 except Exception:pass
 bpy.ops.render.render(write_still=True)

if __name__=='__main__':
 P=palette();run_preview='--preview' in sys.argv;meta=[]
 if run_preview:(SRC/'proof').mkdir(exist_ok=True)
 for name,build in BUILD:
  clean();build(P);bpy.context.view_layer.update()
  alltri=[t for o in objects for t in all_triangles(o)];p=[v for t in alltri for v in t];low=min(v.z for v in p)
  # All assets share exact Ground=0, including an underside that reaches the
  # plane; adjust the complete assembly as one, never individual parts.
  for o in objects:o.location.z-=low
  bpy.context.view_layer.update();alltri=[t for o in objects for t in all_triangles(o)];p=[v for t in alltri for v in t]
  radius=math.ceil((max(math.hypot(v.x,v.y) for v in p)+.02)*20)/20;height=math.ceil((max(v.z for v in p)+.02)*20)/20
  bpy.ops.object.select_all(action='DESELECT');current.select_set(True)
  for o in objects:o.select_set(True)
  bpy.context.view_layer.objects.active=current
  dst=OUT/f'{name}.glb';bpy.ops.export_scene.gltf(filepath=str(dst),export_format='GLB',use_selection=True,export_apply=True,export_yup=True)
  proxy=[t for o in objects if o['proxy_include'] for t in all_triangles(o)];mask(OUT/f'{name}_silhouette.png',proxy,radius)
  data=dst.read_bytes();meta.append(dict(family=name,footprint_radius_m=radius,model_height_m=height,actual_min_up_m=min(v.z for v in p),actual_max_up_m=max(v.z for v in p),actual_max_rad_m=max(math.hypot(v.x,v.y) for v in p),triangles=len(alltri),asset=f'models/discoveries/{name}.glb',mask=f'models/discoveries/{name}_silhouette.png',sha256=hashlib.sha256(data).hexdigest(),objects=len(objects)))
  print('E200 ASSET',meta[-1],flush=True)
  if run_preview:preview(name,radius,height)
 (SRC/'manifest.json').write_text(json.dumps({'version':1,'ground':'Ground','up':'gltf +Y, forward -Z','models':meta},indent=2)+'\n')
