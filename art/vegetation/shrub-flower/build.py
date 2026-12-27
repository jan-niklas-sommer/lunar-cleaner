#!/usr/bin/env python3
"""Original hand-shaped foliage candidates. Python 3.9 standard library only.
No external models or textures. This generator never changes the runtime registry.
"""
from pathlib import Path
import hashlib, json, math, random, struct
from collections import Counter, defaultdict

HERE = Path(__file__).resolve().parent
P = {
    'twig': ('786555', .94), 'twig_light': ('92806b', .93),
    'stem': ('58796a', .91), 'leaf_dark': ('4c7867', .86),
    'leaf_mid': ('62927e', .85), 'leaf_sage': ('84ae94', .86),
    'leaf_tip': ('a3bd96', .87), 'fern_dark': ('52877c', .87),
    'fern_mid': ('78ad9d', .87), 'fern_lime': ('87ac92', .90),
    'petal_rose': ('d49ca5', .85), 'petal_coral': ('ce897d', .88),
    'petal_cream': ('e6cc98', .84), 'petal_ivory': ('e3dbc6', .86),
    'petal_lilac': ('afa5c3', .87), 'pollen': ('c89655', .91),
    'calyx': ('496f61', .92),
    'berry_amber': ('d3a25d', .82), 'berry_coral': ('bd765e', .84), 'berry_russet': ('ab6254', .87), 'berry_scar': ('8e604d', .92),
}
TARGET = {
    # max Y, radius XZ, min Y match the existing manifest, not total height.
    'bush_a': (.6147, .5760, -.0769),
    'bush_flowering': (.6817, .5917, -.0769),
    'plant_flowering': (.5704, .6593, -.1158),
    'fern': (.62, .68, -.045),
    'alpine_flower_carpet': (.235, .62, -.035),
    'berry_bush': (.53, .49, -.065),
}
ORIGINAL = {'bush_a': 'bush_a','bush_flowering':'bush_flowering','plant_flowering':'plant_flowering'}

def add(a,b): return tuple(x+y for x,y in zip(a,b))
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def mul(a,k): return tuple(x*k for x in a)
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def norm(a): return math.sqrt(dot(a,a))
def unit(a): return mul(a,1/max(1e-14,norm(a)))
def lerp(a,b,t): return add(mul(a,1-t),mul(b,t))
def polar(theta,r=1.0,y=0): return (math.cos(theta)*r,y,math.sin(theta)*r)
def frame(d, up=(0,1,0)):
    d=unit(d); u=unit(cross(d,up))
    if norm(u)<.1: u=unit(cross(d,(0,0,1)))
    return u, unit(cross(u,d))
def col(s):
    v=[c/255 for c in bytes.fromhex(s)]
    return [((x+.055)/1.055)**2.4 if x>.04045 else x/12.92 for x in v]+[1.]

class Form:
    def __init__(self,key,lod): self.key,self.lod=key,lod; self.tris=defaultdict(list); self.parts=[]; self.cur=-1
    def part(self,name,parent,joint):
        if parent is not None and not 0<=parent<len(self.parts): raise ValueError('bad parent')
        self.parts.append({'id':len(self.parts),'name':name,'parent':parent,'joint':list(joint)})
        self.cur=len(self.parts)-1
        return self.cur
    def tri(self,a,b,c,mat,away=None):
        n=cross(sub(b,a),sub(c,a)); l=norm(n)
        if l<1e-11: raise ValueError(f'degenerate {self.key} {self.parts[self.cur]["name"]}')
        if away is not None and dot(n,away)<0: b,c=c,b
        self.tris[mat].append((a,b,c,self.cur))
    def shell(self,rings,centers,colors):
        # Rings can be point endpoints; closed volumes and outward winding.
        for k in range(len(rings)-1):
            a,b=rings[k],rings[k+1]; mid=lerp(centers[k],centers[k+1],.5)
            n=max(len(a),len(b)); assert len(a) in (1,n) and len(b) in (1,n)
            for i in range(n):
                j=(i+1)%n; ma=colors(k,i)
                if len(a)==1:
                    t=(a[0],b[i],b[j]); self.tri(*t,ma,away=sub(mul(add(add(*t[:2]),t[2]),1/3),mid))
                elif len(b)==1:
                    t=(a[i],a[j],b[0]); self.tri(*t,ma,away=sub(mul(add(add(*t[:2]),t[2]),1/3),mid))
                else:
                    for t in ((a[i],a[j],b[j]),(a[i],b[j],b[i])):
                        self.tri(*t,ma,away=sub(mul(add(add(*t[:2]),t[2]),1/3),mid))
    def tube(self,name,path,radii,mat,parent=None,sides=None):
        idx=self.part(name,parent,path[0]); sides=sides or (7,5,4)[self.lod]
        # End caps extend only along first/last tangents, no floating plugs.
        rings=[]; centers=[]; prev=None
        for i,(p,r) in enumerate(zip(path,radii)):
            d=unit(sub(path[min(i+1,len(path)-1)],path[max(0,i-1)]))
            u=frame(d)[0] if prev is None else unit(sub(prev,mul(d,dot(prev,d))))
            if norm(u)<.1:u=frame(d)[0]
            v=unit(cross(u,d)); prev=u; centers.append(p)
            rings.append([add(p,add(mul(u,r*math.cos(j*math.tau/sides)),mul(v,r*math.sin(j*math.tau/sides)))) for j in range(sides)])
        self.shell(rings,centers,lambda k,i:mat)
        for k,away in ((0,sub(path[0],path[1])),(-1,sub(path[-1],path[-2]))):
            for i in range(sides): self.tri(path[k],rings[k][i],rings[k][(i+1)%sides],mat,away=away)
        return idx
    def leaf(self,name,base,tip,width,bow,mat,parent,roll=0,petal=False):
        """Closed tapered lenticular lamina with a sculpted central keel.
        width is half-width; curved edges and dorsal/ventral faces share vertices.
        """
        idx=self.part(name,parent,base); d=sub(tip,base); u,v=frame(d)
        u,v=add(mul(u,math.cos(roll)),mul(v,math.sin(roll))),add(mul(v,math.cos(roll)),mul(u,-math.sin(roll)))
        compact=('pinna' in name or 'cluster leaf' in name or name=='basal blade' and self.key=='alpine_flower_carpet')
        tt=([0,.18,.43,.70,.9,1],[0,.30,.68,.85,1],[0,.42,.77,1])[self.lod] if petal else (([0,.30,.63,.84,1],[0,.38,.72,1],[0,.5,1])[self.lod] if compact else ([0,.19,.41,.62,.82,1],[0,.30,.62,.84,1],[0,.46,.78,1])[self.lod])
        if 'cluster leaf' in name or name=='basal blade' and self.key=='alpine_flower_carpet':
            tt=([0,.30,.70,1],[0,.38,.72,1],[0,.5,1])[self.lod]
        if petal and self.key in ('bush_flowering','alpine_flower_carpet'):
            tt=([0,.30,.68,.85,1],[0,.42,.77,1],[0,.52,1])[self.lod]
        rings=[]; centers=[]
        for t in tt:
            c=add(lerp(base,tip,t),mul(v,bow*math.sin(math.pi*t)))
            centers.append(c)
            if t==0 or t==1: rings.append([c]); continue
            w=width*(math.sin(math.pi*t)**(.42 if petal else .80))*(.76+.50*t if petal else 1.10-.17*t)
            # Thin real volume, raised midrib, lower face continuous.
            k=max(.0012,w*(.16 if petal else .13))
            if self.lod==0 and not compact and not petal:
                # six curved longitudinal ridges retain a subtle convex lamina
                rings.append([add(c,mul(u,w)),add(c,add(mul(u,.60*w),mul(v,.77*k))),add(c,mul(v,k)),add(c,add(mul(u,-.60*w),mul(v,.77*k))),add(c,mul(u,-w)),add(c,mul(v,-k*.68))])
            else: rings.append([add(c,mul(u,w)),add(c,mul(v,k)),add(c,mul(u,-w)),add(c,mul(v,-k*.68))])
        self.shell(rings,centers,lambda k,i:mat)
        return idx
    def bud(self,name,c,rad,h,mat,parent):
        idx=self.part(name,parent,c); sides=(8,6,5)[self.lod]
        rings=[[c]]; centers=[c]
        for y,r in ((.22*h,rad*.86),(.60*h,rad),(.86*h,rad*.64)):
            p=add(c,(0,y,0));centers.append(p);rings.append([add(p,polar(i*math.tau/sides,r)) for i in range(sides)])
        p=add(c,(0,h,0));centers.append(p);rings.append([p]);self.shell(rings,centers,lambda k,i:mat)
        return idx
    def flower(self,base,size,mat,parent,theta):
        # Petals emerge from a calyx; tips curve upward; pollen integrated.
        cal=self.bud('calyx',sub(base,(0,.012*size,0)),.19*size,.19*size,'calyx',parent)
        n=5 if self.lod<2 else 4
        for i in range(n):
            a=theta+i*math.tau/n; start=add(base,polar(a,.10*size,.09*size)); end=add(base,polar(a,size,.25*size))
            self.leaf('petal',start,end,.30*size,-.11*size,mat,cal,0,True)
        self.bud('pollen',add(base,(0,.10*size,0)),.24*size,.27*size,'pollen',cal)
    def normalize(self):
        ps=[p for arr in self.tris.values() for tri in arr for p in tri[:3]]
        top,rad,low=TARGET[self.key];maxy=max(p[1] for p in ps);miny=min(p[1] for p in ps);rr=max(math.hypot(p[0],p[2]) for p in ps)
        sx=rad/rr; sy=top/maxy; sn=low/miny
        def f(p): return (p[0]*sx,p[1]*(sy if p[1]>=0 else sn),p[2]*sx)
        for mat,ar in self.tris.items(): self.tris[mat]=[(f(a),f(b),f(c),part) for a,b,c,part in ar]
        for part in self.parts: part['joint']=list(f(part['joint']))
        return sx,sy,sn
    def export(self):
        self.normalize(); data=bytearray(); doc={'asset':{'version':'2.0','generator':'Eisplanet original Cozy shrub-flower candidates'},'scene':0,'scenes':[{'nodes':[0]}],'nodes':[{'name':'Ground','children':[1]},{'name':self.key,'mesh':0}],'meshes':[{'name':self.key,'primitives':[]}],'materials':[],'buffers':[{}],'bufferViews':[],'accessors':[]}
        pos=[]; duplicates=set(); part_counts=Counter()
        def accessor(rows,fmt,typ,target,comp):
            data.extend(b'\0'*(-len(data)%4)); begin=len(data); data.extend(b''.join(struct.pack('<'+fmt,*r) for r in rows)); vi=len(doc['bufferViews']);doc['bufferViews'].append({'buffer':0,'byteOffset':begin,'byteLength':len(data)-begin,'target':target})
            q={'bufferView':vi,'componentType':comp,'count':len(rows),'type':typ}
            if typ=='VEC3':q.update(min=[min(x[j] for x in rows) for j in range(3)],max=[max(x[j] for x in rows) for j in range(3)])
            doc['accessors'].append(q);return len(doc['accessors'])-1
        for mat,arr in sorted(self.tris.items()):
            rgb,rough=P[mat]; mi=len(doc['materials']);doc['materials'].append({'name':mat,'pbrMetallicRoughness':{'baseColorFactor':col(rgb),'metallicFactor':0,'roughnessFactor':rough}})
            pts=[];ns=[];uv=[];idx=[];seen={}
            for a,b,c,part in arr:
                n=unit(cross(sub(b,a),sub(c,a)));assert norm(n)>.999
                k=tuple(sorted(tuple(round(x,6) for x in p) for p in (a,b,c)))
                if k in duplicates:raise ValueError(f'coincident face {self.key} part {part}')
                duplicates.add(k);part_counts[part]+=1
                for p in (a,b,c):
                    # Explicit UVs for future artist use; no textures supplied.
                    v=(.5+p[0],.5+p[2]); k=(p,n,v)
                    if k not in seen:seen[k]=len(pts);pts.append(p);ns.append(n);uv.append(v)
                    idx.append((seen[k],)); pos.append(p)
            attributes={'POSITION':accessor(pts,'3f','VEC3',34962,5126),'NORMAL':accessor(ns,'3f','VEC3',34962,5126),'TEXCOORD_0':accessor(uv,'2f','VEC2',34962,5126)}
            doc['meshes'][0]['primitives'].append({'attributes':attributes,'indices':accessor(idx,'I','SCALAR',34963,5125),'material':mi,'mode':4})
        doc['buffers'][0]['byteLength']=len(data); j=json.dumps(doc,separators=(',',':')).encode();j+=b' '*(-len(j)%4)
        blob=struct.pack('<5I',0x46546c67,2,len(j)+len(data)+28,len(j),0x4e4f534a)+j+struct.pack('<2I',len(data),0x004e4942)+data
        file=HERE/f'{self.key}_lod{self.lod}.glb';file.write_bytes(blob)
        return {'key':self.key,'original_key':ORIGINAL.get(self.key),'lod':self.lod,'file':file.name,'sha256':hashlib.sha256(blob).hexdigest(),'triangles':len(duplicates),'materials':list(sorted(self.tris)),'bounds_min_m':[round(min(p[i] for p in pos),6) for i in range(3)],'bounds_max_m':[round(max(p[i] for p in pos),6) for i in range(3)],'footprint_radius_m':round(max(math.hypot(p[0],p[2]) for p in pos),6),'ground_anchor':'Ground','components':len(self.parts),'component_triangles':list(sorted(part_counts.items()))}

def shrub(f,flowering):
    # Broad compact mound: low spreading shoots, a smaller middle tier,
    # and three raised inner shoots. Staggered branch lengths and curved
    # leaves preserve a rounded silhouette without uniform spherical blobs.
    root=f.tube('root',[(0,-.045,0),(0,.035,0),(.01,.13,.01)], [.031,.029,.024],'twig')
    for i in range(13):
        theta=i*2.399963; tier=0 if i<6 else 1 if i<10 else 2
        r=(.35,.32,.20)[tier]*(.91+.09*math.sin(i*2.31))
        h=(.20,.29,.38)[tier]*(.95+.10*math.cos(i*1.83))
        a=lerp((0,-.045,0),(0,.035,0),.88) if tier==0 else lerp((0,.035,0),(.01,.13,.01),.24+.12*(i%4))
        b=polar(theta,r*.46,h*(.22 if tier==0 else .54));c=polar(theta,r*.87,h*(.57 if tier==0 else .87));end=polar(theta,r,h)
        branch=f.tube('woody shoot',[a,b,c,end],[.013,.011,.007,.004],'twig_light' if i%3==0 else 'twig',root,sides=(5,4,4)[f.lod])
        # Alternate pairs rather than planar rings; small compact leaves
        # thicken the canopy around the end of each actual branch segment.
        for j,(t0,t1) in enumerate(((a,b),(b,c),(c,end))):
            for k in range(4):
                if f.lod==1 and k==1:continue
                if f.lod==2 and (k==1 or (k==3 and j<2)):continue
                u=.35+.16*k
                p=lerp(t0,t1,u)
                aa=theta+(-1 if k%2 else 1)*(.78+.36*(k//2))+.13*math.sin(i+j+k)
                if k==2 and j>=1 and tier>=1:aa=theta+2.52
                if tier==0 and j==0:aa=theta+(-1 if k%2 else 1)*.52
                length=(.125+.024*math.sin(i*1.2+j*2.4+k*3.1))*(1+.06*f.lod)
                y=(.025+.021*math.cos(i+k*1.7+j)) if tier<2 else (.038+.021*math.cos(i+k*1.7+j))
                if tier==0 and j==0:y=-.018+.016*k
                if tier==1 and j>0:y+=.045
                tip=add(p,polar(aa,length,y))
                color='leaf_dark' if j==0 else ('leaf_sage' if (i+j+k)%4==0 else 'leaf_mid')
                f.leaf('cluster leaf',p,tip,(.058+.008*math.cos(i+k))* (1+.06*f.lod),.022,color,branch,(-1)**k*.32)
        tip=add(end,polar(theta,.11,.08 if tier==2 else .025))
        f.leaf('cluster leaf tip',end,tip,.06,.025,'leaf_tip' if i%4==0 else 'leaf_sage',branch)
        if flowering and i in (0,2,4,6,9,10,12):
            center=add(end,polar(theta+.56,.052,.065 if tier<2 else .055))
            stalk=f.tube('flower stem',[end,lerp(end,center,.55),center],[.006,.005,.0035],'stem',branch,sides=(5,4,4)[f.lod])
            f.flower(center,.052+.006*(i%3),('petal_rose','petal_coral','petal_cream')[i%3],stalk,theta)

def berry_bush(f):
    # Low, rounded cold-climate fruiting shrub. Branches spread nearly to the
    # ground; narrow elliptical foliage contrasts with the broad bush leaves.
    rootpath=[(0,-.045,0),(0,.028,0),(.012,.085,.008)]
    root=f.tube('root',rootpath,[.026,.025,.018],'twig')
    for i in range(12):
        theta=i*2.399963; tier=0 if i<6 else 1 if i<10 else 2
        r=(.32,.26,.12)[tier]*(.92+.10*math.sin(i*1.93)); h=(.155,.24,.31)[tier]*(.96+.07*math.cos(i*1.64))
        a=lerp(rootpath[0],rootpath[1],.91) if tier==0 else lerp(rootpath[1],rootpath[2],.28+.09*(i%3))
        b=polar(theta,r*.43,h*(.28 if tier==0 else .52)); c=polar(theta,r*.78,h*.74); end=polar(theta+.12,r,h)
        branch=f.tube('berry shoot',[a,b,c,end],[.011,.010,.006,.0035],'twig_light' if i%4==0 else 'twig',root,sides=(5,4,4)[f.lod])
        for j,(aa,bb) in enumerate(((a,b),(b,c),(c,end))):
            for k in range(4):
                if f.lod==1 and k==1:continue
                if f.lod==2 and (k==1 or (k==3 and j<2)):continue
                p=lerp(aa,bb,.30+.17*k)
                th=theta+(-1 if k%2 else 1)*(.64+.46*(k//2))+.13*math.cos(i+j+k)
                if k==2 and tier>=1 and j>0:th=theta+2.42
                dy=-.016+.015*k if tier==0 and j==0 else .025+.019*math.sin(j+k+i)
                if tier==1 and j>0:dy+=.025
                L=(.10+.014*math.cos(i+j*2-k))*(1+.07*f.lod)
                f.leaf('berry cluster leaf',p,add(p,polar(th,L,dy)),(.041+.004*math.sin(i+k))*(1+.07*f.lod),.020,'leaf_dark' if j==0 else 'leaf_sage' if (i+j+k)%5==0 else 'leaf_mid',branch,(-1)**k*.30)
        f.leaf('berry cluster leaf tip',end,add(end,polar(theta,.085,.053 if tier==2 else .025)),.043,.021,'leaf_tip' if i%3==0 else 'leaf_sage',branch)
        if i not in (0,1,3,5,6,8,10,11):continue
        # Fruit peduncle is attached to actual woody shoot. Each fruit is
        # suspended by its own small neck, with faceted rounded volume.
        start=lerp(c,end,.73); fork=add(start,polar(theta+.35,.044,.040))
        ped=f.tube('fruit peduncle',[start,lerp(start,fork,.55),fork],[.0042,.0034,.0027],'stem',branch,sides=(5,4,4)[f.lod])
        count=3 if f.lod==0 else 2
        for k in range(count):
            angle=theta+(k-.6)*1.97+.16*i
            rad=.021+.0025*math.sin(i+k*3.1)
            seat=add(fork,polar(angle,.030+.006*k,-.004-.011*k))
            stalk=f.tube('fruit pedicel',[fork,seat],[.0028,.0022],'stem',ped,sides=4)
            idx=f.part('rounded hanging berry',stalk,seat)
            n=(7,6,5)[f.lod]
            rings=[[seat]];centers=[seat]
            tiers=([(.21,.76),(.48,1),(.76,.83)],[(.28,.88),(.66,1)],[(.33,.82),(.69,.90)])[f.lod]
            height=rad*1.87
            for u,rr in tiers:
                q=add(seat,polar(angle,.003*u,-u*height));centers.append(q)
                rings.append([add(q,polar(j*math.tau/n,rad*rr)) for j in range(n)])
            bottom=add(seat,polar(angle,.003,-height));rings.append([bottom]);centers.append(bottom)
            color=('berry_coral','berry_amber','berry_russet')[(i+k)%3]
            f.shell(rings,centers,lambda j,k: 'berry_scar' if j==len(rings)-2 and f.lod==0 and k%3==0 else color)

def plant(f,alpine=False):
    rng=random.Random(519 if alpine else 412)
    sites=[(0,0,1.0)] if not alpine else [(0,0,1),(-.19,.07,.84),(.18,.16,.78),(.12,-.19,.91),(-.19,-.17,.70),(.00,.32,.71),(-.25,-.06,.76)]
    for n,(x,z,scale) in enumerate(sites):
        base=(x,-.06*scale,z); hub=(x,(.045 if not alpine else .022)*scale,z)
        root=f.tube('root rosette',[base,hub],[.021*scale,.016*scale],'stem')
        count=9 if not alpine else 6
        for j in range(count):
            if f.lod==2 and j%2 and j not in (1,):continue
            theta=j*math.tau/count+n*.91+.18; L=(.44 if not alpine else .172)*scale*(.78+.22*math.sin(j*3.1+n))
            tip=add(hub,polar(theta,L,(.15 if not alpine else .031)*scale*(.8+.35*(j%3))))
            f.leaf('basal blade',hub,tip,(.12 if not alpine else .062)*scale*(1+.08*f.lod),(.055 if not alpine else .022)*scale,'leaf_sage' if j%3==0 else 'leaf_mid' if j%3==1 else 'leaf_dark',root,(-1)**j*.18)
        for j in range(3 if not alpine else 1):
            th=j*2.399963+n*.7; r=(.12+.05*j if not alpine else .015)*scale;H=(.43+.06*j if not alpine else .118)*scale
            c=add(hub,polar(th,r,H)); mid=lerp(hub,c,.52)
            stalk=f.tube('curved flower stalk',[hub,mid,c],[.014*scale,.008*scale,.0045*scale],'stem',root)
            if f.lod<2 or j==0:f.leaf('stem leaf',mid,add(mid,polar(th+.9,.15*scale,.05*scale)),.044*scale,.015*scale,'leaf_tip',stalk)
            f.flower(c,(.088 if not alpine else .060)*scale,('petal_coral','petal_cream','petal_lilac','petal_ivory','petal_rose')[(j+n)%5],stalk,th)

def fern(f):
    root=f.tube('rhizome',[(0,-.04,0),(0,.035,0)], [.029,.024],'twig')
    for i in range(8):
        theta=i*2.399963; h=.43+.19*math.sin(i*2.1+1); r=.42+.10*math.cos(i*1.83);end=polar(theta,r,h*.68)
        # Shared curve from base to arched tip; pinnae attached in paired fan.
        def ctr(t):return polar(theta,r*t**1.25,.02+h*(math.sin(t*math.pi*.71)-.25*t))
        ts=(0,.18,.37,.57,.76,.9,1)
        path=[ctr(t) for t in ts]
        stem=f.tube('frond rachis',path,[.010-.006*t for t in ts],'stem',root,sides=(6,5,4)[f.lod])
        for j,t in enumerate((.20,.29,.38,.47,.56,.65,.74,.83,.91)):
            if f.lod==2 and j in (1,3,5,7):continue
            if f.lod==1 and j in (1,5):continue
            p=ctr(t)
            # Interpolate center from actual straight segment, not analytic curve.
            k=next(k for k in range(len(ts)-1) if ts[k]<=t<=ts[k+1]);p=lerp(path[k],path[k+1],(t-ts[k])/(ts[k+1]-ts[k]))
            length=.27*(1-.72*t)
            for side in (-1,1):
                # paired spines are offset and bend slightly upward along tip.
                tip=add(p,polar(theta+side*(1.17-.38*t),length,.035*(1-t)))
                f.leaf('paired pinna',p,tip,.040*(1-.45*t)*(1+.1*f.lod),.017,'fern_dark' if j<2 else ('fern_mid' if (i+j)%3 else 'fern_lime'),stem,side*.14)
        f.leaf('terminal pinna',path[-1],add(path[-1],polar(theta,.07,.025)),.026,.009,'fern_lime',stem)

def build():
    reports=[]
    for key in TARGET:
        for lod in range(3):
            f=Form(key,lod)
            if key.startswith('bush'):shrub(f,key=='bush_flowering')
            elif key=='fern':fern(f)
            elif key=='berry_bush':berry_bush(f)
            else:plant(f,key=='alpine_flower_carpet')
            row=f.export();reports.append(row);print(row['file'],row['triangles'],row['bounds_max_m'],row['footprint_radius_m'])
    (HERE/'manifest.json').write_text(json.dumps({'schema':1,'original_art':True,'runtime_registry_changed':False,'units':'m','up':'+Y','ground_anchor':'Ground','models':reports},indent=2)+'\n')
if __name__=='__main__':build()
