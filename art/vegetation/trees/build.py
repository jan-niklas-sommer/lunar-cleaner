#!/usr/bin/env python3
"""Original Cozy broadleaf trees, deterministic GLB, Python 3.9 stdlib only.
All geometry comes from botanical branch/leaf constructions, not source meshes.
"""
import hashlib,json,math,random,struct
from pathlib import Path
OUT=Path(__file__).resolve().parent
TAU=math.tau

def add(a,b):return tuple(x+y for x,y in zip(a,b))
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def mul(a,k):return tuple(x*k for x in a)
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
    n=math.sqrt(dot(a,a));return mul(a,1/n) if n>1e-10 else (0.,1.,0.)
def mix(a,b,t):return add(mul(a,1-t),mul(b,t))
def frame(d):
    d=unit(d);v=unit(cross(d,(0.,1.,0.) if abs(d[1])<.9 else (1.,0.,0.)));return v,unit(cross(d,v))
def lin(v):return ((v/255+.055)/1.055)**2.4 if v/255>.04045 else v/255/12.92

# Muted cool E92/E226 foliage and earthy, warm bark; no external textures.
PALETTE={
 'birch_cream':(220,219,200),'birch_shade':(186,187,172),'birch_lichen':(170,178,151),'birch_mark':(78,83,80),'birch_amber':(181,167,134),
 'willow_bark':(133,118,100),'willow_bark_shade':(99,101,88),'willow_tip':(157,134,96),
 'oak_bark':(118,101,80),'oak_bark_shade':(88,84,71),'oak_tip':(152,126,91),
 'dead_bark':(154,137,116),'dead_shade':(124,111,97),'dead_worn':(180,161,137),'dead_cut':(213,186,141),
 'birch_deep':(78,111,101),'birch_mid':(105,143,122),'birch_leaf':(134,164,137),'birch_light':(163,184,147),'birch_gold':(191,178,115),
 'willow_deep':(112,155,150),'willow_mid':(142,182,174),'willow_leaf':(171,201,187),'willow_light':(201,221,208),'willow_gold':(219,192,132),
 'oak_deep':(71,108,93),'oak_mid':(98,143,113),'oak_leaf':(130,161,126),'oak_light':(166,181,130),'oak_gold':(191,166,106),
}

class Tree:
    def __init__(self,key):self.key=key;self.faces={};self.attachments=[]
    def tri(self,a,b,c,mat,expect=None):
        n=cross(sub(b,a),sub(c,a));q=dot(n,n)
        if q<1e-16:return
        if expect and dot(n,expect)<0:b,c=c,b
        self.faces.setdefault(mat,[]).append((a,b,c))
    def tube(self,pts,radii,sides,kind,seed,main=False,cut=False):
        """Closed tapered bent rings, with bark patches integral to surface."""
        rng=random.Random(seed);rings=[]
        for i,(p,r) in enumerate(zip(pts,radii)):
            tang=(0.,1.,0.) if main and i==0 else unit(sub(pts[min(i+1,len(pts)-1)],pts[max(i-1,0)]));u,v=frame(tang)
            row=[]
            for k in range(sides):
                t=k*TAU/sides; rr=r*(1+.055*math.sin(3*t+seed*.31)+.03*math.sin(5*t-i*.4))
                row.append(add(p,add(mul(u,math.cos(t)*rr),mul(v,math.sin(t)*rr))))
            rings.append(row)
        if kind=='birch':base,shade,tip='birch_cream','birch_shade','birch_mark'
        elif kind=='willow':base,shade,tip='willow_bark','willow_bark_shade','willow_tip'
        elif kind=='oak':base,shade,tip='oak_bark','oak_bark_shade','oak_tip'
        else:base,shade,tip='dead_bark','dead_shade','dead_worn'
        for i,(a,b) in enumerate(zip(rings,rings[1:])):
            p=mix(pts[i],pts[i+1],.5)
            # Irregular short lenticels in the bark itself -- no overlay planes/z-fighting.
            scarrow=kind=='birch' and (i%3==1 or i%7==3) and i>0
            scarstart=rng.randrange(sides);scarwidth=1+rng.randrange(max(1,sides//4))
            for k in range(sides):
                j=(k+1)%sides;mat=base
                if scarrow and ((k-scarstart)%sides)<scarwidth:mat=tip
                elif (k+seed)%7==0 or (i==0 and k%3==0):mat=shade
                elif kind=='birch' and main and i%7==0 and k%3==2:mat='birch_lichen'
                elif kind!='birch' and (k+2*i+seed)%13==0:mat=tip
                outward=sub(mul(add(add(a[k],a[j]),add(b[k],b[j])),.25),p)
                self.tri(a[k],b[k],b[j],mat,outward);self.tri(a[k],b[j],a[j],mat,outward)
        bottom=mul(unit(sub(pts[1],pts[0])),-1);top=unit(sub(pts[-1],pts[-2]));
        for k in range(sides):
            j=(k+1)%sides;self.tri(pts[0],rings[0][j],rings[0][k],shade,bottom);self.tri(pts[-1],rings[-1][k],rings[-1][j],'dead_cut' if cut else tip,top)
    def leaf(self,base,d,length,width,kind,mat,twist,low=False):
        """Folded closed leaf with tapered rounded outline and a raised midrib."""
        d=unit(d);u,n=frame(d);side=add(mul(u,math.cos(twist)),mul(n,math.sin(twist)));normal=unit(cross(side,d));
        tip=add(base,mul(d,length));center=add(base,mul(d,length*.49));ridge=add(center,mul(normal,width*.13));back=add(center,mul(normal,-width*.04))
        if low:edge=[base,add(center,mul(side,width*.53)),tip,add(center,mul(side,-width*.53))]
        else:
            q1=add(base,mul(d,length*.29));q2=add(base,mul(d,length*.70));
            edge=[base,add(q1,mul(side,width*.38)),add(q2,mul(side,width*.50)),tip,add(q2,mul(side,-width*.50)),add(q1,mul(side,-width*.38))]
        # Midrib facet boundaries provide a sculpted leaf sheen, no intersecting planes.
        for i,a in enumerate(edge):
            b=edge[(i+1)%len(edge)];self.tri(a,b,ridge,mat,normal);self.tri(a,back,b,mat,mul(normal,-1))
    def export(self,filename):
        doc={'asset':{'version':'2.0','generator':'Lunar Cleaner original Cozy broadleaf authoring'},'scene':0,'scenes':[{'nodes':[0]}],'nodes':[{'name':'Ground','children':[1]},{'name':self.key,'mesh':0}],'meshes':[{'name':self.key,'primitives':[]}],'materials':[],'buffers':[{}],'bufferViews':[],'accessors':[]}
        data=bytearray();allp=[];nt=0
        def put(rows,fmt,typ,target):
            data.extend(b'\0'*((-len(data))%4));off=len(data);data.extend(b''.join(struct.pack('<'+fmt,*r) for r in rows));bv=len(doc['bufferViews']);doc['bufferViews'].append({'buffer':0,'byteOffset':off,'byteLength':len(data)-off,'target':target});acc={'bufferView':bv,'componentType':5125 if fmt=='I' else 5126,'count':len(rows),'type':typ}
            if typ=='VEC3':acc['min']=[min(r[i] for r in rows) for i in range(3)];acc['max']=[max(r[i] for r in rows) for i in range(3)]
            doc['accessors'].append(acc);return len(doc['accessors'])-1
        for mat,faces in sorted(self.faces.items()):
            if not faces:continue
            p=[];norms=[];uv=[]
            for a,b,c in faces:
                n=unit(cross(sub(b,a),sub(c,a)));p.extend((a,b,c));norms.extend((n,n,n));uv.extend(( (0.,0.),(1.,0.),(.5,1.) ))
            allp.extend(p);nt+=len(faces);mi=len(doc['materials']);doc['materials'].append({'name':mat,'alphaMode':'OPAQUE','doubleSided':False,'pbrMetallicRoughness':{'baseColorFactor':[lin(v) for v in PALETTE[mat]]+[1.],'metallicFactor':0.,'roughnessFactor':.91}})
            doc['meshes'][0]['primitives'].append({'attributes':{'POSITION':put(p,'3f','VEC3',34962),'NORMAL':put(norms,'3f','VEC3',34962),'TEXCOORD_0':put(uv,'2f','VEC2',34962)},'indices':put([(i,) for i in range(len(p))],'I','SCALAR',34963),'material':mi,'mode':4})
        doc['buffers'][0]['byteLength']=len(data);j=json.dumps(doc,separators=(',',':')).encode();j+=b' '*((-len(j))%4);blob=struct.pack('<5I',0x46546c67,2,len(j)+len(data)+28,len(j),0x4e4f534a)+j+struct.pack('<2I',len(data),0x004e4942)+data
        filename.write_bytes(blob);lo=[min(p[i] for p in allp) for i in range(3)];hi=[max(p[i] for p in allp) for i in range(3)];radius=max(math.hypot(p[0],p[2]) for p in allp)
        return {'file':filename.name,'sha256':hashlib.sha256(blob).hexdigest(),'triangles':nt,'bounds_min_m':lo,'bounds_max_m':hi,'height_m':hi[1],'footprint_radius_m':radius,'material_names':sorted(self.faces),'attachment_count':len(self.attachments)}
    def scale_to(self,H,R):
        p=[p for faces in self.faces.values() for tri in faces for p in tri];h=max(q[1] for q in p);r=max(math.hypot(q[0],q[2]) for q in p);sx=R/r;sy=H/h
        # All parts (roots/trunk/leaves) share same transform, Ground unchanged.
        for m,faces in self.faces.items():self.faces[m]=[tuple((x*sx,y*sy,z*sx) for x,y,z in tri) for tri in faces]

# (id, H, R, kind, seed, trunk normalized endpoint, lobe pattern [x/R,y/H,z/R, rx/R,ry/H,rz/R])
MODELS=[
 ('birch_a',4.2024,1.4302,'birch',301,.86,[(-.48,.67,.06,.33,.13,.33),(.39,.75,-.18,.27,.11,.30),(.06,.91,.12,.28,.10,.30)]),
 ('birch_b',5.5082,2.1417,'birch',302,.85,[(-.50,.61,.12,.28,.13,.27),(.40,.66,.28,.27,.13,.28),(.16,.76,-.38,.30,.13,.30),(-.30,.84,-.15,.28,.12,.30),(.12,.91,.14,.26,.10,.27)]),
 ('frost_willow_a',1.22,1.05,'willow',411,.65,[(-.45,.49,.10,.36,.15,.31),(.26,.65,-.27,.37,.15,.33),(.28,.76,.25,.31,.15,.29)]),
 ('frost_willow_b',1.76,1.28,'willow',412,.71,[(-.46,.60,-.15,.34,.18,.32),(.19,.62,-.28,.32,.20,.33),(.37,.72,.20,.32,.18,.33),(-.15,.82,.16,.31,.15,.28)]),
 ('frost_willow_c',2.42,1.57,'willow',413,.73,[(-.38,.56,.25,.36,.19,.32),(.35,.66,-.16,.31,.22,.33),(.22,.80,.23,.31,.14,.28),(-.18,.85,-.20,.32,.13,.32),(.02,.71,-.05,.26,.18,.29)]),
 ('broadleaf_canopy',5.25,3.10,'oak',501,.76,[(-.44,.63,.03,.35,.19,.38),(.42,.62,.06,.36,.19,.37),(.10,.71,-.38,.37,.17,.33),(-.14,.73,.38,.35,.17,.32),(-.15,.88,-.08,.38,.14,.38),(.28,.83,.10,.34,.15,.36)]),
 ('dead_tree',3.95,1.65,'dead',601,.96,[]),
 ('mountain_birch',1.88,1.42,'birch',713,.80,[(-.29,.55,.09,.26,.12,.25),(.30,.75,-.31,.29,.12,.25),(.58,.78,.08,.28,.12,.26),(.13,.90,.12,.27,.12,.25)]),
]

def distributed(i,N):
    # First six fixed witness directions shared by every LOD; more interior
    # directional samples augment detail without moving those silhouette tips.
    axes=[(1,0,0),(-1,0,0),(0,1,0),(0,-1,0),(0,0,1),(0,0,-1)]
    if i<6:return axes[i]
    j=i-6; y=1-2*((j+.5)/max(1,N-6));phi=j*2.3999632297;r=math.sqrt(max(0,1-y*y));return ((math.cos(phi)*r),y,math.sin(phi)*r)

def botanical(spec,lod):
    key,H,R,kind,seed,top,lobes=spec;tree=Tree(key);rng=random.Random(seed);trunk_r=H*({'birch':.038,'willow':.05,'oak':.061,'dead':.052}[kind]);branch_sides=(9,7,5)[lod]
    lean=((rng.random()-.5)*R*.28,(rng.random()-.5)*R*.20)
    N=(28,15,8)[lod] if kind=='birch' else (23,12,7)[lod];
    mountain=key=='mountain_birch'
    if mountain:trunk_r=H*.055
    controls=[]
    for i in range(N+1):
        t=i/N;y=top*H*t;cx=lean[0]*(.4*t+.6*t*t)+.055*R*math.sin(t*math.pi*1.35);cz=lean[1]*t+.045*R*math.sin(t*math.pi*1.8);
        if mountain:cx=R*(-.12*math.sin(math.pi*t)+.32*t*t+.06*math.sin(t*math.pi*2.7));cz=R*(.055*math.sin(math.pi*t*1.6)-.10*t*t)
        controls.append((cx,y,cz))
    radii=[trunk_r*((1-t)**.70*.88+.12)*(1+.25*math.exp(-t*28)) for t in (i/N for i in range(N+1))]
    tree.tube(controls,radii,branch_sides+2,kind,seed,main=True,cut=kind=='dead')
    def trunk_at(t):
        fi=t*N;i=min(int(fi),N-1);return mix(controls[i],controls[i+1],fi-i)
    # Ground-buttress roots curve outward from inside trunk; roots stop at y=0.
    for i in range(4 if lod<2 else 3):
        a=(i*TAU/4)+.3;d=(math.cos(a),0,math.sin(a));s=trunk_at(.035);m=add(mul(d,trunk_r*.93),(0,trunk_r*.20,0));e=add(mul(d,trunk_r*1.68),(0,trunk_r*.075,0));tree.tube([s,m,e],[trunk_r*.36,trunk_r*.21,trunk_r*.06],5,kind,seed+i+17)
    if kind=='dead':
        # Attached weathered broken boughs, irregular snapped faces, exposed wood.
        dead=[(.42,(-.63,.65,.12),(.25,.55,-.24)),(.60,(.56,.82,-.20),(.35,.86,.15)),(.79,(-.27,.91,-.33),(-.11,.98,-.25)),(.28,(.49,.42,.26),(.31,.50,.31))]
        for i,(f,end,fork) in enumerate(dead):
            a=trunk_at(f);b=(end[0]*R,end[1]*H,end[2]*R);mid=mix(a,b,.55);mid=add(mid,(0,H*.04,0));r=trunk_r*(.51-.065*i);tree.tube([a,mid,b],[r,r*.61,r*.22],branch_sides,kind,seed+i,cut=True);c=(fork[0]*R,fork[1]*H,fork[2]*R);tree.tube([mid,mix(mid,c,.55),c],[r*.54,r*.27,r*.12],branch_sides,kind,seed+i+40,cut=True)
        tree.scale_to(H,R);return tree
    if mountain:
        # Wind-sculpted secondary trunks emerge from the original root collar.
        # Hand-authored S-curves distinguish the alpine silhouette from willow.
        stems=[]
        for si,knots in enumerate([[(-.06,.08,.01),(-.21,.20,.09),(-.37,.37,.12),(-.36,.48,.10),(-.29,.55,.09)],[(.015,.13,-.02),(.12,.27,-.16),(.14,.43,-.24),(.22,.62,-.30),(.30,.75,-.31)]]):
            base=trunk_at(.035+si*.045);points=[base]+[(x*R,y*H,z*R) for x,y,z in knots];rs=[trunk_r*v*(.9 if si else 1) for v in (.73,.67,.52,.39,.27,.13)];tree.tube(points,rs,branch_sides+1,kind,seed+si*53);stems.append(points)
        # A low leafless spur shows weather pruning, not disconnected debris.
        a=stems[0][3];b=add(a,(-.13*R,.07*H,.05*R));c=add(b,(-.07*R,.1*H,-.035*R));tree.tube([a,b,c],[trunk_r*.27,trunk_r*.17,trunk_r*.045],branch_sides,kind,seed+101)
    # All lobe centers are linked to a real trunk or fork. No floating crowns.
    for li,(x,y,z,rx,ry,rz) in enumerate(lobes):
        ctr=(x*R,y*H,z*R);f=min(.93,max(.32,(y-.18)/top));start=trunk_at(f);m=mix(start,ctr,.57);m=add(m,(0,-.015*H,.012*R*math.sin(li)));rr=trunk_r*(.49 if kind!='willow' else .39)
        if mountain:
            if li<2:start=stems[li][-2]
            else:start=trunk_at(.84 if li==2 else .94)
            m=add(mix(start,ctr,.57),(-.04*R,-.018*H,.015*R))
            rr=trunk_r*(.25 if li<2 else .36)
        tree.tube([start,m,ctr],[rr,rr*.61,rr*.32],branch_sides,kind,seed+li*13);tree.attachments.append(('lobe',start,ctr))
        # Structural branch endpoints are inside volumetric crown. Shell leaves
        # attach to radial twigs, with sparse interior foliage for silhouette depth.
        num=(19,12,7)[lod] if kind!='willow' else (20,13,7)[lod]
        # Use fixed full-detail direction table then deterministic reduced subset;
        # first six cardinal witness rays retained at each tier.
        total=20 if kind=='willow' else 19
        # subset spans whole cloud instead of dropping a hemisphere; fixed extremal tufts.
        idxs=list(range(6))+[6+int(k*(total-6)/max(1,num-6)) for k in range(num-6)]
        # Six secondary boughs distribute actual support across each asymmetric
        # lobe. This avoids every small twig radiating from a single visible hub.
        twig_r=max(.0035,H*.0035);hubs=[]
        for k in range(6):
            direction=distributed(k,total);off=(direction[0]*rx*R*.20,direction[1]*ry*H*.20,direction[2]*rz*R*.20)
            hub=add(ctr,off);socket=add(ctr,mul(unit(off),twig_r*(.09+.025*k)))
            tree.tube([socket,hub],[twig_r*1.65,twig_r*1.16],(5,4,3)[lod],kind,seed+li*31+k);hubs.append(hub)
        for ti in idxs:
            d=distributed(ti,total);drng=random.Random(seed*10000+li*180+ti)
            # Different depth and hue per stem, but same deterministic anchors.
            scale=1 if ti<6 else drng.uniform(.68,.98);rad=(d[0]*rx*R*scale,d[1]*ry*H*scale,d[2]*rz*R*scale)
            base=add(ctr,mul(rad,.61));tip=add(ctr,mul(rad,.90));d0=unit(rad)
            # Tiny physical twig, connects from structural node and supports leaves.
            tside=(4,3,3)[lod];# Offset stem-cap sockets by a small, bounded distance within the
            # terminal bough volume; opposing cardinal twigs otherwise share
            # coplanar internal caps.
            hubidx=max(range(6),key=lambda k:dot(distributed(k,total),d));hub=hubs[hubidx]
            socket=add(hub,mul(unit(sub(tip,hub)),twig_r*(.08+.02*(ti%5))))
            tree.tube([socket,tip],[twig_r*1.2,twig_r*.43],tside,kind,seed+li+ti)
            tree.attachments.append(('twig',ctr,tip));u,v=frame(d0)
            leafnum=(5,4,4)[lod] if kind!='willow' else (5,4,4)[lod]
            # Low LOD longer/wider leaves replace omitted small leaves. Extremal
            # leaves share exact shape/anchor across levels for silhouette stability.
            for j in range(leafnum):
                lrng=random.Random(seed*100000+li*1500+ti*24+j);angle=j*2.399963+lrng.uniform(-.22,.22)+ti*.4
                side=add(mul(u,math.cos(angle)),mul(v,math.sin(angle)));dv=unit(add(mul(d0,.48 if j else .95),mul(side,.85 if j else .34)))
                if kind=='willow':dv=unit(add(dv,(0,-.64 if d[1]<.55 and j else -.22,0)))
                # Leaf petiole originates on twig, not floating offsets. Shapes
                # alternate in 3D with noncoplanar angles and length tapering.
                a=mix(socket,tip,.82+.16*((j%3)/2));unitr=max(rx*R,rz*R,ry*H*.85);ls=unitr*(.62 if kind=='willow' else .65)*lrng.uniform(.82,1.18)
                if j!=0:ls*= (1.0,1.29,1.62)[lod]
                width=ls*({'willow':.42,'birch':.76,'oak':.83}[kind])*(1 if j==0 else (1,1.36,1.66)[lod]);
                hue=lrng.random();mat=kind+('_gold' if hue<.035 else '_deep' if hue<.19 else '_mid' if hue<.45 else '_leaf' if hue<.79 else '_light')
                tree.leaf(a,dv,ls,width,kind,mat,lrng.uniform(-1.3,1.3),low=lod>0)
    tree.scale_to(H,R);return tree

def main():
    models=[]
    for spec in MODELS:
        entry={'id':spec[0],'replaces':spec[0] if spec[0] in ('birch_a','birch_b') else None,'kind':'tree','ground_anchor':'Ground','axis':'+Y up, +X right, -Z forward','target_height_m':spec[1],'target_footprint_radius_m':spec[2],'lods':[]}
        for lod in range(3):
            tree=botanical(spec,lod);entry['lods'].append(dict(lod=lod,**tree.export(OUT/f'{spec[0]}_lod{lod}.glb')))
        models.append(entry)
    (OUT/'manifest.json').write_text(json.dumps({'license':'Project-original (no third-party geometry or textures)','source':'original deterministic procedural botanic forms; existing E92 assets only visual/metric reference','version':1,'models':models},indent=2)+'\n')
if __name__=='__main__':main()
