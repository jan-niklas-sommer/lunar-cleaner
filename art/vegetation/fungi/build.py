#!/usr/bin/env python3
"""Original Cozy fungi: watertight stalk-to-cap surfaces and stable 3-level LODs.
All geometry is generated analytically (Python stdlib, no external assets).
"""
import argparse
import collections
import hashlib
import json
import math
import struct
from pathlib import Path

HERE = Path(__file__).resolve().parent
TAU = math.tau

# Muted sRGB authored palette (converted to linear glTF factors). Cap shoulder
# and rim tones create hand-painted depth, with tiny restrained luminous accents.
PALETTE = {
    'root': (157, 151, 127), 'stem_base': (194, 187, 157),
    'stem': (194, 187, 157), 'neck': (194, 187, 157),
    'gill': (212, 187, 141), 'gill_shadow': (157, 145, 118),
    'teal_rim': (147, 181, 159), 'teal_edge': (141, 181, 162),
    'teal_cap': (141, 181, 162), 'teal_high': (141, 181, 162),
    'plum_rim': (187, 164, 178), 'plum_edge': (178, 157, 182),
    'plum_cap': (178, 157, 182), 'plum_high': (178, 157, 182),
    'ochre_rim': (219, 184, 133), 'ochre_edge': (211, 169, 120),
    'ochre_cap': (211, 169, 120), 'ochre_high': (211, 169, 120),
    'glow_rim': (178, 200, 156), 'glow_edge': (151, 194, 148),
    'glow_cap': (151, 194, 148), 'glow_high': (151, 194, 148),
    'mat_root': (94, 112, 95), 'mat_mid': (121, 143, 111),
    'mat_top': (158, 167, 130), 'mat_light': (181, 185, 143),
    'coral_vertex_color': (255,255,255),
}


def linear(rgb):
    return [((x/255+.055)/1.055)**2.4 if x/255>.04045 else x/255/12.92 for x in rgb]


def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def unit(a):
    n=math.sqrt(dot(a,a))
    if n < 1e-12: raise ValueError('zero normal')
    return tuple(x/n for x in a)


class Body:
    def __init__(self, name):
        self.name=name
        self.v=[]; self.f=[]; self.m=[]; self.c=[]
    def add_ring(self, pts, colors=None):
        ids=list(range(len(self.v),len(self.v)+len(pts)));self.v.extend(pts);self.c.extend(colors or [(1.,1.,1.,1.)]*len(pts));return ids
    def tri(self,a,b,c,mat):
        self.f.append((a,b,c)); self.m.append(mat)
    def stitch(self, rings, materials):
        for k,(lo,hi) in enumerate(zip(rings,rings[1:])):
            mat=materials[k]
            n=max(len(lo),len(hi))
            for i in range(n):
                j=(i+1)%n
                material=mat(i,n) if callable(mat) else mat
                if len(lo)==1:
                    self.tri(lo[0],hi[i],hi[j],material)
                elif len(hi)==1:
                    self.tri(lo[i],hi[0],lo[j],material)
                else:
                    self.tri(lo[i],hi[i],hi[j],material);self.tri(lo[i],hi[j],lo[j],material)
    def validate(self):
        edges=collections.Counter();vol=0.
        for a,b,c in self.f:
            p,q,r=(self.v[i] for i in (a,b,c));cr=cross(sub(q,p),sub(r,p))
            if dot(cr,cr)<1e-16: raise ValueError(f'{self.name}: degenerate face')
            vol+=dot(p,cross(q,r))/6
            for u,v in ((a,b),(b,c),(c,a)):edges[tuple(sorted((u,v)))]+=1
        if any(v!=2 for v in edges.values()) or vol<=0:raise ValueError(f'{self.name}: open or inverted volume')
        return vol

# Profiles (height fraction, relative radius, radius type, material, minimum LOD
# importance, gill corrugation strength). Single surface from buried root pole to
# the cap apex; the gills are folds inside this continuous underside, not cards.
# Detail ring importance 2 is kept by all LODs, 1 by 0/1, 0 only by LOD0.
STEM=[
 (-.012,0,'s','root',2,0),(-.012,.72,'s','root',2,0),
 (.021,1.08,'s','root',1,0),(.072,.91,'s','stem_base',2,0),
 (.19,.72,'s','stem_base',1,0),(.37,.63,'s','stem',2,0),
 (.55,.60,'s','stem',1,0),(.68,.70,'s','stem',2,0),
 (.735,.83,'s','neck',1,0),(.76,1.03,'s','gill',2,0),
]
CAPS={
 'spire':[
  (.756,.33,'r','gill',1,.35),(.731,.57,'r','gill',2,.95),(.706,.80,'r','gill',1,1.),
  (.687,.94,'r','gill',2,.45),(.697,1.,'r','rim',2,0),(.728,.99,'r','edge',1,0),
  (.79,.93,'r','edge',2,0),(.865,.77,'r','cap',1,0),(.93,.56,'r','cap',2,0),
  (.979,.31,'r','high',1,0),(1.003,.12,'r','high',0,0),(1.01,0,'r','high',2,0)],
 'canopy':[
  (.754,.32,'r','gill',1,.25),(.730,.58,'r','gill',2,.95),(.706,.84,'r','gill',1,1.),
  (.695,.96,'r','gill',2,.55),(.707,1.,'r','rim',2,0),(.739,.988,'r','edge',1,0),
  (.809,.934,'r','edge',2,0),(.874,.79,'r','cap',1,0),(.935,.55,'r','cap',2,0),
  (.985,.28,'r','high',1,0),(1.002,.11,'r','high',0,0),(1.007,0,'r','high',2,0)],
 'button':[
  (.754,.38,'r','gill',1,.20),(.718,.65,'r','gill',2,.7),(.688,.89,'r','gill',1,.55),
  (.688,.97,'r','gill',2,.30),(.717,1.,'r','rim',2,0),(.765,.98,'r','edge',1,0),
  (.837,.89,'r','edge',2,0),(.913,.68,'r','cap',1,0),(.967,.44,'r','cap',2,0),
  (1.,.20,'r','high',1,0),(1.01,0,'r','high',2,0)],
}


def fungus(name, x,z,h,r,lean,seed,theme,shape,lod,base=0,stout=1):
    body=Body(name)
    # Fewer segments in the small clusters, stable 5-lobed broad silhouette.
    n=([32,20,12] if h>2 else [16,10,6] if h<.42 else [24,16,10])[lod]
    s=min(.1*h,.27*r)*stout
    rings=[];mats=[]
    profile=STEM+CAPS[shape]
    for y,fac,which,mat,importance,gill in profile:
        if importance<lod or (h<.42 and (importance==0 or (which=='s' and y in (.021,.19,.55,.735)))):continue
        rad=fac*(s if which=='s' else r)
        t=max(0,min(1,y/.76));curve=t*t*(3-2*t)
        cx=x+lean[0]*curve;cz=z+lean[1]*curve
        if which=='s':
            # A slight S-curve keeps the weight over the footprint.
            cx+=.022*h*math.sin(math.pi*t)*math.sin(seed)
            cz+=.014*h*math.sin(math.pi*t)*math.cos(seed)
        pts=[]; colors=[]
        if fac==0:
            pts=[(cx,base+y*h,cz)];colors=[(.96,.96,.96,1.)]
        else:
            for i in range(n):
                a=TAU*i/n
                if which=='s':
                    fluting=(.055+.065*max(0,1-y/.2))*math.sin(5*a+seed)
                    radial=1+fluting+.025*math.cos(3*a+seed*.8)
                    yy=base+y*h+.006*h*math.sin(a+seed)*max(0,min(1,y/.2))
                    t=.60+.37*max(0,min(1,y/.76)); grain=.042*math.sin(5*a+seed+2*y)+.025*math.sin(9*a-seed+y)
                    shade=max(.48,min(1,t+grain)); colors.append((shade,min(1,shade+.025),max(.4,shade-.05),1.))
                else:
                    radial=1+(.065+.025*(1-fac))*math.cos(5*a+seed)+.039*math.sin(3*a+seed*.7)+.035*math.sin(2*a-seed)
                    # Underside fold geometry only; smooth envelope at hub and rim.
                    folds=max(4,n//2)
                    ridge=.014*r*gill*(.5+.5*math.cos(folds*a+seed*.1))
                    yy=base+y*h+rad*(.055*math.cos(a-seed)+.028*math.sin(5*a+seed)) - ridge
                    if mat=='gill':shade=.88+.08*math.cos(folds*a+seed*.1)
                    elif mat=='rim':shade=.91+.05*math.sin(3*a+seed)
                    else:
                        # Soft mottling and a highlight towards the crown: vertex
                        # colours are linear multipliers, not a coplanar decal.
                        gradient=.70+.28*max(0,min(1,(y-.69)/.32))
                        streak=.065*math.cos(5*a+seed+3*y)+.035*math.sin(3*a-seed-5*y)+.018*math.cos(9*a+.7)
                        shade=max(.58,min(1,gradient+streak))
                    colors.append((min(1,shade+.015),shade,max(.5,shade-.035),1.))
                pts.append((cx+rad*radial*math.cos(a),yy,cz+rad*radial*math.sin(a)))
        rings.append(body.add_ring(pts,colors))
        if mat=='gill':
            # Diffuse umber/ivory radial gill accents, coherent with real folds.
            mats.append(lambda i,n:'gill_shadow' if i%2==1 else 'gill')
        elif mat in ('rim','edge','cap','high'):mats.append(theme+'_'+mat)
        else:mats.append(mat)
    body.stitch(rings,mats)
    return body


def mat_body(lod):
    body=Body('mycelium_base');rings=[];mats=[];n=[36,20,12][lod]
    # A single shallow lobed substrate, buried edge and organic humps.
    rows=[(-.008,0,'mat_root',2),(-.008,.66,'mat_root',2),(.012,.98,'mat_mid',2),
          (.04,1.,'mat_mid',2),(.075,.86,'mat_top',1),(.097,.62,'mat_top',2),
          (.113,.32,'mat_light',1),(.119,0,'mat_light',2)]
    for y,rad,m,importance in rows:
        if importance<lod:continue
        pts=[(0,y,0)] if rad==0 else []
        if rad:
            for i in range(n):
                a=i*TAU/n;lobes=1+.09*math.sin(5*a+.3)+.04*math.sin(9*a+.9)
                pts.append((.64*rad*lobes*math.cos(a),y+.008*rad*math.sin(4*a),.47*rad*lobes*math.sin(a)))
        rings.append(body.add_ring(pts));mats.append(m)
    body.stitch(rings,mats);return body

# Geometry independent of LOD. Original variants preserve the key count, role,
# and bounding dimensions; the layout stagger keeps cap shells apart in 3D.
# (name,x,z,height,radius,lean-x,lean-z,seed,palette,profile,base,stout).
SPECS={
 'fungus_spire': {'original':'fungus_spire','height':3.8304,'radius':1.5962,'kind':'tree','body':[
  ('spire',-.11,0,3.8,1.28,.27,-.11,1.1,'teal','spire',0,1.0),
  ('young',.81,.36,1.47,.56,.11,.08,2.4,'plum','button',0,.95)]},
 'fungus_canopy': {'original':'fungus_canopy','height':3.1752,'radius':2.0282,'kind':'tree','body':[
  ('canopy',0,0,3.12,1.69,-.22,.14,.7,'plum','canopy',0,1.15),
  ('young',-1.10,.55,.99,.38,-.04,.06,3.6,'ochre','button',0,1.)]},
 'fungus_cluster': {'original':'fungus_cluster','height':.9072,'radius':.5675,'kind':'shrub','body':[
  ('chief',.01,.01,.90,.30,.02,-.025,1.6,'ochre','canopy',0,1.),
  ('mid',-.27,-.10,.56,.22,-.015,.01,.3,'plum','button',0,1.),
  ('side',.28,-.10,.50,.18,.01,-.01,2.4,'teal','spire',0,1.),
  ('little',-.11,.28,.36,.125,-.014,.015,4.2,'teal','button',0,1.),
  ('bud',.20,.26,.45,.135,.015,.015,5.5,'plum','button',0,1.)]},
 'fungus_luminous_group': {'original':None,'height':.58,'radius':.49,'kind':'shrub','body':[
  ('bright',-.04,.04,.57,.17,.028,.012,1.2,'glow','spire',0,.8),
  ('bright_little',.27,-.11,.41,.13,.025,-.03,2.1,'glow','spire',0,.82),
  ('warm',-.28,-.13,.34,.12,-.02,-.02,3.4,'ochre','button',0,.9),
  ('bud',.16,.27,.25,.085,.011,.015,4.7,'glow','button',0,.92)]},
 'fungus_low_mat': {'original':None,'height':.38,'radius':.71,'kind':'groundcover','mat':True,'body':[
  ('left',-.32,-.06,.25,.13,-.018,.012,.8,'teal','button',.045,1.15),
  ('main',.06,-.02,.34,.15,.025,.014,2.3,'ochre','spire',.052,1.),
  ('right',.32,-.16,.23,.105,.018,-.015,3.8,'plum','button',.045,1.15),
  ('front',.18,.27,.19,.09,.005,.012,4.2,'glow','button',.035,1.2),
  ('small',-.17,.25,.16,.08,-.012,.012,5.1,'teal','button',.032,1.1)]},
}


SPECS['fungus_coral_cluster']={'original':None,'height':.62,'radius':.44,'kind':'shrub','body':[]}

def make(key,lod):
    s=SPECS[key];bodies=[mat_body(lod)] if s.get('mat') else []
    if key=='fungus_coral_cluster':
        from coral import coral_body
        bodies=[coral_body(lod,Body,linear,dot,sub,cross)]
    for name,x,z,h,r,lx,lz,seed,theme,shape,base,stout in s['body']:
        bodies.append(fungus(name,x,z,h,r,(lx,lz),seed,theme,shape,lod,base,stout))
    # Same world scale and exact top/radial extent at every LOD. Root stays y=0.
    allv=[v for b in bodies for v in b.v]
    sy=s['height']/max(v[1] for v in allv); sx=s['radius']/max(math.hypot(v[0],v[2]) for v in allv)
    for b in bodies:
        b.v=[(x*sx,y*sy,z*sx) for x,y,z in b.v]
        if hasattr(b,'smooth_normals'):b.smooth_normals=[(x/sx,y/sy,z/sx) for x,y,z in b.smooth_normals]
    return bodies


def glb(key,lod,bodies):
    verts=[];normals=[];uv=[];colors=[];indices=collections.defaultdict(list);body_metrics=[]
    for b in bodies:
        volume=b.validate();offset=len(verts); verts.extend(b.v);colors.extend(b.c)
        accum=[[0.,0.,0.] for _ in b.v]
        for (i,j,k),mat in zip(b.f,b.m):
            norm=cross(sub(b.v[j],b.v[i]),sub(b.v[k],b.v[i]))
            for q in (i,j,k):
                for a in range(3):accum[q][a]+=norm[a]
            indices[mat].extend((offset+i,offset+j,offset+k))
        normals.extend(unit(x) for x in getattr(b,'smooth_normals',accum))
        uv.extend(((x*.2+.5,z*.2+.5) for x,y,z in b.v))
        body_metrics.append({'name':b.name,'vertices':len(b.v),'triangles':len(b.f),'closed_signed_volume_m3':round(volume,8)})
    if not all(math.isfinite(x) for v in verts for x in v):raise ValueError('nonfinite geometry')
    data=bytearray();views=[];accessors=[]
    def add(rows,fmt,typ,component=5126,target=34962,minimum=False):
        data.extend(b'\0'*((-len(data))%4));start=len(data)
        data.extend(b''.join(struct.pack('<'+fmt,*r) for r in rows))
        view=len(views);views.append({'buffer':0,'byteOffset':start,'byteLength':len(data)-start,'target':target})
        acc={'bufferView':view,'componentType':component,'count':len(rows),'type':typ}
        if minimum:
            acc['min']=[min(r[i] for r in rows) for i in range(len(rows[0]))];acc['max']=[max(r[i] for r in rows) for i in range(len(rows[0]))]
        accessors.append(acc);return len(accessors)-1
    at={'POSITION':add(verts,'3f','VEC3',minimum=True),'NORMAL':add(normals,'3f','VEC3'),'TEXCOORD_0':add(uv,'2f','VEC2'),'COLOR_0':add(colors,'4f','VEC4')}
    materials=[];primitives=[]
    for mat,ind in sorted(indices.items()):
        color=linear(PALETTE[mat]); m={'name':mat,'alphaMode':'OPAQUE','doubleSided':False,'pbrMetallicRoughness':{'baseColorFactor':color+[1.],'metallicFactor':0.,'roughnessFactor':.91 if mat.endswith(('cap','high')) else .97}}
        # Only the small luminous caps' narrow rim emits, no scene light.
        if mat=='glow_rim':m['emissiveFactor']=[.055,.09,.035]
        materials.append(m);primitives.append({'attributes':at,'indices':add([(i,) for i in ind],'I','SCALAR',5125,34963),'material':len(materials)-1,'mode':4})
    doc={'asset':{'version':'2.0','generator':'Eisplanet original Cozy fungi / E226 candidates'},'scene':0,'scenes':[{'nodes':[0]}],
         'nodes':[{'name':'Ground','children':[1]},{'name':key,'mesh':0}], 'meshes':[{'name':key,'primitives':primitives}],
         'materials':materials,'buffers':[{'byteLength':len(data)}],'bufferViews':views,'accessors':accessors}
    j=json.dumps(doc,separators=(',',':'),sort_keys=True).encode();j+=b' '*((-len(j))%4)
    raw=struct.pack('<5I',0x46546c67,2,28+len(j)+len(data),len(j),0x4e4f534a)+j+struct.pack('<2I',len(data),0x004e4942)+data
    outfile=HERE/(key+'_lod'+str(lod)+'.glb');outfile.write_bytes(raw)
    low=[min(v[i] for v in verts) for i in range(3)];high=[max(v[i] for v in verts) for i in range(3)]
    return {'path':outfile.name,'lod':lod,'sha256':hashlib.sha256(raw).hexdigest(),'bytes':len(raw),'triangles':sum(len(v)//3 for v in indices.values()),'unique_vertices':len(verts),'materials':sorted(indices),'bounds_min_m':low,'bounds_max_m':high,'height_m':high[1],'min_y_m':low[1],'footprint_radius_m':max(math.hypot(v[0],v[2]) for v in verts),'ground_anchor':'Ground','body_metrics':body_metrics}


def main():
    p=argparse.ArgumentParser();p.add_argument('--only',choices=SPECS);args=p.parse_args()
    keys=[args.only] if args.only else list(SPECS)
    manifest_path=HERE/'manifest.json'
    manifest=json.loads(manifest_path.read_text()) if args.only and manifest_path.exists() else {'schema':1,'package':'E226-VEG-FUNGI','candidate_only':True,'license':'CC0-1.0','source':'build.py','coordinate_system':'+Y up, metres, Ground origin','models':{}}
    for key in keys:
        s=SPECS[key];lods=[glb(key,lod,make(key,lod)) for lod in range(3)]
        assert lods[0]['triangles']>lods[1]['triangles']>lods[2]['triangles']
        manifest['models'][key]={'runtime_key_candidate':s['original'],'kind':s['kind'],'target_height_m':s['height'],'target_radius_m':s['radius'],'lods':lods}
        print(key,[(x['triangles'],round(x['height_m'],3),round(x['footprint_radius_m'],3)) for x in lods])
    manifest_path.write_text(json.dumps(manifest,indent=2,sort_keys=True)+'\n')

if __name__=='__main__':main()
