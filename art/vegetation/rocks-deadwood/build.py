#!/usr/bin/env python3
"""Original hand-shaped Cozy geology and woodland floor models, in metres.
No external data or copied mesh/texture. Standard-library deterministic GLB export.
Run from anywhere: python3 -B build.py [stone_a ...].
"""
import argparse, hashlib, json, math, struct
from pathlib import Path

HERE=Path(__file__).resolve().parent
PALETTE={
    'granite':((142,157,153),.9), 'granite_dark':((119,136,137),.94),
    'granite_light':((170,181,170),.88),'granite_vein':((190,186,164),.93),
    'granite_moss':((135,157,122),.96),'granite_lichen':((166,181,138),.97),
    'slate':((125,145,151),.91),'slate_dark':((101,122,134),.96),
    'slate_light':((141,160,161),.91),'slate_vein':((167,173,155),.94),
    'basalt':((111,129,137),.9),'basalt_dark':((85,107,117),.94),
    'basalt_ash':((144,155,148),.96),'basalt_warm':((157,135,117),.95),
    'basalt_top':((132,149,141),.95),
    'bark':((147,116,88),.94),'bark_dark':((119,92,72),.97),
    'bark_light':((169,140,106),.94),'wood':((209,170,113),.89),
    'wood_ring':((164,128,86),.92),'wood_light':((226,190,135),.91),
    'wood_core':((184,139,92),.94),'twig':((141,112,81),.95),
    'glacial_blue':((126,151,154),.96),'glacial_shadow':((104,130,135),.98),
    'glacial_face':((153,171,168),.93),'moss_fern':((129,153,100),.98),
    'moss_sage':((158,179,128),.97),'moss_earth':((115,137,94),.99),
}
# Existing manifest's height means max_y, not total height (buried foot included).
OLD={
'stone_a':(.9771,.601,-.1054),'stone_b':(1.0034,.79,-.1214),
'stone_tall':(1.9434,.5676,-.2096),'stone_cluster':(1.5929,.9675,-.1017),
'basalt_spire':(2.1513,.7943,-.0293),'basalt_cluster':(1.1015,.8008,-.0292),
}
NEW={'fallen_log':(.64,1.42,-.07),'root_stump':(.82,.74,-.08),'twig_pebble_group':(.22,.58,-.025),'mossy_glacial_boulder':(.61,.97,-.08)}
NAMES=list(OLD)+list(NEW)

def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def mul(a,k):return tuple(x*k for x in a)
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):
    n=math.sqrt(dot(a,a))
    if n<1e-12:raise ValueError('zero normal')
    return mul(a,1/n)
def linear(x):
    x=x/255
    return x/12.92 if x<=.04045 else ((x+.055)/1.055)**2.4

def box(points):
    return [[min(p[i] for p in points) for i in range(3)],[max(p[i] for p in points) for i in range(3)]]

class Part:
    def __init__(self,name): self.name=name;self.tris=[]
    def tri(self,a,b,c,mat):
        if dot(cross(sub(b,a),sub(c,a)),cross(sub(b,a),sub(c,a)))<1e-16: raise ValueError(f'degenerate {self.name}')
        self.tris.append((a,b,c,mat))
    def quad(self,a,b,c,d,mat,flip=False):
        if flip: self.tri(a,b,d,mat);self.tri(b,c,d,mat)
        else: self.tri(a,b,c,mat);self.tri(a,c,d,mat)

# Ring profiles are actual contiguous geometry, including the shallow mineral band
# and bevel shoulders. Each profile is (height fraction, radius fraction).
ROCK_PROFILES=[(.0,.76),(.075,.94),(.22,1.),(.40,.98),(.46,.93),(.53,.96),(.69,.85),(.91,.62),(1.,.37)]
TALL_PROFILES=[(.0,.80),(.085,.91),(.22,.96),(.44,1.),(.49,.94),(.57,.91),(.77,.85),(.94,.56),(1.,.26)]
BASALT_PROFILES=[(.0,.87),(.07,1.),(.28,.99),(.46,.97),(.54,.955),(.75,.92),(.93,.88),(1.,.74)]

def selected(profiles,lod):
    ids={0:list(range(len(profiles))),1:[0,1,3,5,len(profiles)-2,len(profiles)-1],2:[0,2,len(profiles)-3,len(profiles)-1]}[lod]
    return [(i,profiles[i]) for i in sorted(set(ids))]

def rock(part,cx,cz,ry,rx,rz,seed,lod,style='granite',y0=-.06,tall=False):
    prof=BASALT_PROFILES if style=='basalt' else (TALL_PROFILES if tall else ROCK_PROFILES)
    n=([12,6,6] if style=='basalt' else [12,8,6])[lod]
    # Slightly bowed and skewed bulk; original parameters are independent of LOD.
    rings=[];indices=[]
    ir=.045 if style=='basalt' else .23
    for j,(f,r) in selected(prof,lod):
        row=[]
        for i in range(n):
            # Six long basalt faces with narrow genuinely bevelled corner faces at LOD0.
            if style=='basalt' and lod==0:
                theta=(i//2)*math.tau/6+(-.085 if i%2==0 else .085)+seed*.29
            else:
                theta=i*math.tau/n+seed*.29
            if style!='basalt':theta+=.13*math.sin(3*theta+seed)*(.45+.55*f)
            wave=math.sin(3*theta+seed)*.52+math.cos(5*theta-seed*.6)*.31+math.sin(2*theta+seed*.9)*.17
            corr=1+ir*(wave*(.72+.28*math.sin(math.pi*f))+(0 if style=='basalt' else .28*math.sin(2*theta+seed+f*3.1)*f))
            # Consistently raked bedding, local chipped shoulder and slanted cap.
            # Height warp derivative stays <1 so no rings turn through one another.
            rake=(.038 if style=='basalt' else .085)*math.sin(theta+seed*.4)
            chip=(.028 if style=='basalt' else .055)*math.cos(3*theta+seed)*f*f
            pitch=ry*(rake*f+chip)*min(1,f*3)
            if style!='basalt':corr*=1-.14*max(0,math.cos(theta-seed*.8))**3*f*f
            driftx=rx*((.15 if style=='basalt' else .28)*math.sin(seed)*f + .07*math.sin(math.pi*f+seed)*f)
            driftz=rz*((.13 if style=='basalt' else .24)*math.cos(seed*.8)*f+.05*math.sin(math.pi*f+seed)*f)
            row.append((cx+driftx+rx*r*corr*math.cos(theta),y0+ry*f+pitch,cz+driftz+rz*r*corr*math.sin(theta)))
        rings.append(row);indices.append(j)
    for j,(low,high) in enumerate(zip(rings,rings[1:])):
        k=indices[j];k2=indices[j+1]
        for i in range(n):
            v=(i+1)%n;theta=math.tau*(i+.5)/n+seed*.29
            # Material belongs to the existing surface; no duplicate overlay faces.
            wave=math.cos(theta+seed)+.4*math.cos(2*theta-seed)
            if style=='basalt':
                mat='basalt_dark' if wave<-.55 else 'basalt'
                # Exposed ash and oxidation patches terminate naturally along faces.
                if k==3 and k2==4 and math.sin(theta*2+seed)>.18:mat='basalt_ash'
                if k>=5:mat='basalt_top' if wave>.05 else mat
                if k==4 and wave>.93:mat='basalt_warm'
            else:
                base='slate' if style=='slate' else 'granite'
                field=math.cos(theta*1.7+seed+k*.22)+.38*math.sin(theta*3-seed*k*.12)
                mat=base+'_dark' if field<-.72 else base
                if k>=6 and field>-.33:mat=base+'_light'
                # Mineral vein appears as a discontinuous raked seam instead of a paint stripe.
                if k==4 and k2==5 and math.cos(theta*1.4+seed)>.18:mat=base+'_vein'
                if style=='granite' and k>=5 and math.sin(theta*1.9+seed+k*.24)>.57:mat='granite_moss' if k<7 else 'granite_lichen'
            part.quad(low[i],high[i],high[v],low[v],mat, bool((i+j)%2))
    # Top and bottom cap connect actual ring. No duplicate or coplanar shell.
    for r,top in ((rings[0],False),(rings[-1],True)):
        center=tuple(sum(q[i] for q in r)/len(r) for i in range(3))
        if top:center=add(center,(ry*.012*math.sin(seed),ry*.012,ry*.009*math.cos(seed)))
        mat=('basalt_top' if top else 'basalt_dark') if style=='basalt' else ((('slate' if style=='slate' else 'granite')+'_light') if top else (('slate' if style=='slate' else 'granite')+'_dark'))
        for i in range(n):
            v=(i+1)%n
            part.tri(center,r[v],r[i],mat) if top else part.tri(center,r[i],r[v],mat)

def boulder(key,lod):
    # Authored irregular eight-sided contours, with broad near-planar fracture faces,
    # squared lower corners and asymmetrical tilted shoulder. Keep major corners at every LOD.
    block=key=='stone_a'; p=Part(key+'_mass_01')
    contour=[(-.83,-.53),(-.32,-.82),(.53,-.75),(.88,-.27),(.77,.54),(.16,.76),(-.66,.58),(-.94,.04)] if block else [(-.93,-.33),(-.45,-.66),(.45,-.59),(.95,-.22),(.64,.39),(.11,.77),(-.62,.65),(-.91,.16)]
    # Counterclockwise in XZ viewed from below; cap heights include a sloped broken crown.
    profiles=[(0,.84),(.09,1),(.26,1),(.52,.98),(.58,.93),(.78,.89),(1,.72)] if block else [(0,.86),(.10,1),(.27,.98),(.49,.92),(.54,.87),(.77,.68),(1,.45)]
    keep=[[0,1,2,3,4,5,6],[0,1,3,5,6],[0,1,5,6]][lod]; rings=[]
    for k in keep:
        f,r=profiles[k];row=[]
        for i,(x,z) in enumerate(contour):
            shear=(.08 if block else .42)*f; chip= (.14 if i in (2,3) else 0)*f*f if block else (.20 if i in (5,6) else 0)*f*f
            xx=x*r+shear-chip; zz=z*r+(-.12 if block else -.17)*f
            y=f+(f**2)*((-.11*x+.08*z) if block else (.26*x-.15*z))
            y+=.028*math.sin(1.7*i+2.6*f)*min(1,f*4)
            row.append((xx,y,zz))
        rings.append(row)
    for j,(lo,hi) in enumerate(zip(rings,rings[1:])):
        k=keep[j];k2=keep[j+1]
        for i in range(8):
            v=(i+1)%8; m=['granite_dark','granite','granite_light','granite','granite_dark','granite_moss','granite','granite_dark'][i] if block else ['slate_dark','slate','slate_light','slate_light','slate','slate_dark','slate','slate_dark'][i]
            # Breaks terminate on two unrelated facets, never a circumferential stripe.
            vein=k==3 and k2==4 and i in ((1,5) if block else (2,))
            if j==len(rings)-2 and i in (4,5,6):m='granite_moss' if block else 'slate_light'
            if vein:
                # Triangular exposed fragments, no straight across-face painted band.
                p.tri(lo[i],hi[i],hi[v],'granite_vein' if block else 'slate_vein');p.tri(lo[i],hi[v],lo[v],m)
            else:p.quad(lo[i],hi[i],hi[v],lo[v],m,bool((i+j)%2))
    for ring,top in ((rings[0],False),(rings[-1],True)):
        c=tuple(sum(x[i] for x in ring)/8 for i in range(3)); c=add(c,(.06,.02,.03)) if top else c
        for i in range(8):
            v=(i+1)%8;m=('granite_light' if i in (0,1,2,3) else 'granite_moss') if block else ('slate_light' if i in (1,2,3) else 'slate')
            p.tri(c,ring[v],ring[i],m) if top else p.tri(c,ring[i],ring[v],'granite_dark' if block else 'slate_dark')
    return [p]

def rock_set(key,lod):
    if key in ('stone_a','stone_b'):return boulder(key,lod)
    specs={
        'stone_a':[(0,0,1.,.36,.40,1.32,'granite',False)],
        'stone_b':[(0,0,1.,.55,.46,5.1,'granite',False)],
        'stone_tall':[(0,0,1.94,.37,.31,3.8,'slate',True)],
        # Distinct resting stones with deliberate tiny gaps; no geological interpenetration.
        'stone_cluster':[(-.30,-.10,1.56,.31,.32,4.4,'granite',True),(.43,.11,.73,.30,.27,2.1,'granite',False),(-.20,.61,.45,.24,.25,6.1,'granite',False)],
        'basalt_spire':[(-.37,.02,1.17,.23,.23,1.2,'basalt',True),(.12,-.17,2.15,.24,.24,2.8,'basalt',True),(.52,.27,.87,.24,.22,4.2,'basalt',True),(-.13,.53,1.43,.22,.21,5.5,'basalt',True)],
        'basalt_cluster':[(-.44,-.13,.66,.28,.26,1.2,'basalt',True),(.17,-.27,1.10,.28,.26,3.2,'basalt',True),(.50,.32,.61,.25,.25,4.6,'basalt',True),(-.22,.47,.44,.23,.24,6.4,'basalt',True)],
    }[key]
    parts=[]
    for i,(x,z,h,rx,rz,seed,style,tall) in enumerate(specs):
        p=Part(f'{key}_mass_{i+1:02}');rock(p,x,z,h,rx,rz,seed,lod,style,y0=-.07 if style!='basalt' else -.03,tall=tall);parts.append(p)
    return parts

def wood_tube(part,centers,radii,lod,seed,orientation='x',stump=False,organic=False):
    """Bark skin and mathematically shared annular end grain, one closed surface."""
    n=[20,12,8][lod] if stump else [18,12,8][lod]
    if len(centers)>4 and lod:
        keep=[0]+list(range(1,len(centers)-1,2 if lod==1 else 3))+[len(centers)-1]
        centers=[centers[i] for i in keep];radii=[radii[i] for i in keep]
    rings=[]
    for k,(c,r) in enumerate(zip(centers,radii)):
        row=[]
        axis=unit(sub(centers[min(k+1,len(centers)-1)],centers[max(0,k-1)]))
        # Project fixed vector to local cross-section frame for stable LOD alignment.
        guide=(1,0,0) if orientation=='y' else (0,1,0)
        u=unit(sub(guide,mul(axis,dot(guide,axis))));v=unit(cross(u,axis))
        for i in range(n):
            t=i*math.tau/n+seed*.23
            wave=.09*math.sin(3*t+seed)+.045*math.cos(5*t-seed)
            if stump:
                root=(max(0,math.cos(5*t+seed+.24*math.sin(2*t)))**3)*([.30,.16,.06]+[0]*len(centers))[k]
            else:root=0
            # Wide, shallow bark ribs are real continuous surface detail.
            wave+=.035*math.cos(7*t+seed+.30*k)+.035*math.sin(3*t+seed+.47*k)
            if not stump and len(centers)>=6:
                wave+=.16*max(0,math.cos(t-seed*.4))**6*math.exp(-((k-3.1)/.9)**2)
            rad=r*(1+wave+root)
            p=add(c,add(mul(u,rad*math.cos(t)),mul(v,rad*math.sin(t))))
            if stump and k==len(centers)-1:p=add(p,mul(axis,.028*math.cos(3*t+seed)))
            if organic and (k==0 or k==len(centers)-1):
                # Uneven fracture lip: a few jagged bark lobes, not a planar saw cut.
                amp=.085 if stump else (.115 if k==0 else .085)
                fracture=amp*(.52*math.sin(3*t+seed)+.26*math.sin(5*t-seed)+.18*math.cos(t+seed))
                p=add(p,mul(axis,fracture))
            row.append(p)
        rings.append(row)
    for j,(lo,hi) in enumerate(zip(rings,rings[1:])):
        for i in range(n):
            v=(i+1)%n;w=math.sin(math.tau*(i+.5)/n*5+seed+j*.18)+.22*math.sin(math.tau*(i+.5)/n*2-j*.85)
            mat='bark_dark' if w<-.76 else ('bark_light' if w>.83 else 'bark')
            if not stump and len(centers)>=6 and j==2 and math.cos(math.tau*(i+.5)/n-seed*.4)>.96:mat='wood_core'
            part.quad(lo[i],hi[i],hi[v],lo[v],mat,bool((j+i)%2))
    # Ring annuli tessellate the cut face. No overlay discs: each colored ring
    # is contiguous with the outer skin and other rings. Lower LODs combine bands.
    for j,top in ((0,False),(len(rings)-1,True)):
        outer=rings[j];c=centers[j]
        if stump and not top:
            for i in range(n):part.tri(c,outer[i],outer[(i+1)%n],'bark_dark')
            continue
        fractions=[1.,.89,.77,.71,.58,.52,.36,.30,.12] if lod==0 else ([1.,.84,.70,.46,.23] if lod==1 else [1.,.79,.44])
        old=outer
        for k,r in enumerate(fractions[1:]):
            new=[add(c,mul(sub(p,c),r)) for p in outer]
            if organic:
                # Eccentric, uneven early/late wood rings on a fractured continuous end face.
                # Radial perturbation smaller than narrowest annulus to preserve topology.
                new=[add(add(c,mul(sub(point,c),r+.028*math.sin(i*math.tau/n*3+seed+k*.65)*r*(1-r)*4)),mul(sub(outer[(i+2)%n],c),.055*(1-r))) for i,point in enumerate(outer)]
            mat='bark_light' if k==0 else ('wood_ring' if k%2==0 else ('wood_light' if k%3==0 else 'wood'))
            for i in range(n):
                v=(i+1)%n
                shade=mat
                if organic and k in (0,2,4,6) and math.sin(i*math.tau/n*2+seed+.6*k)>.45:shade='wood_core' if k else 'bark_dark'
                if top:part.quad(old[i],new[i],new[v],old[v],shade)
                else:part.quad(old[v],new[v],new[i],old[i],shade)
            old=new
        for i in range(n):
            v=(i+1)%n
            if top:part.tri(c,old[v],old[i],'wood_core')
            else:part.tri(c,old[i],old[v],'wood_core')

def moss_boulder(lod):
    """Glacial abrasion and patchy moss on one connected closed shell."""
    p=Part('mossy_glacial_boulder_integrated_crown')
    # Wider than high, asymmetric footprint with broken facets and gentle terrace.
    contour=[(-.98,-.19),(-.83,-.47),(-.46,-.64),(.08,-.57),(.54,-.58),(.89,-.35),(1.00,-.04),(.79,.33),(.45,.55),(-.08,.64),(-.57,.51),(-.91,.27)]
    profiles=[(0,.82),(.10,.96),(.29,1.0),(.56,.91),(.79,.76),(1,.54)]
    layers=[[0,1,2,3,4,5],[0,2,4,5],[0,2,5]][lod];n=len(contour);rings=[]
    for k in layers:
        f,r=profiles[k];row=[]
        for i,(x,z) in enumerate(contour):
            # Moss follows the underlying softened fracture relief, not a second shell.
            mound=max(0,math.cos(i*math.tau/n*3+.6))*f*f*.085
            y=f+f*f*(-.12*x+.10*z)+mound
            xx=x*r-.17*f+.07*math.sin(1.7*i+.5)*f*f
            zz=z*r+.13*f+.04*math.sin(i*1.1+f*2)*f
            row.append((xx,y,zz))
        rings.append(row)
    moss_segments={0,1,2,7,8,9,10}
    for j,(lo,hi) in enumerate(zip(rings,rings[1:])):
        k=layers[j];top=layers[j+1]
        for i in range(n):
            v=(i+1)%n
            base='glacial_shadow' if i in (0,1,10,11) else ('glacial_face' if i in (4,5,6,7) else 'glacial_blue')
            moss='moss_earth' if i in (1,9) else ('moss_sage' if i in (2,7) else 'moss_fern')
            if top>=4 and i in moss_segments:
                # Irregular triangular edge creeping down the upper rock faces.
                if k>=4 or i in (0,1,7,9):p.quad(lo[i],hi[i],hi[v],lo[v],moss,bool((i+j)%2))
                else:p.tri(lo[i],hi[i],hi[v],moss);p.tri(lo[i],hi[v],lo[v],base)
            elif k==2 and top==3 and i in (5,10):
                p.tri(lo[i],hi[i],hi[v],'glacial_face');p.tri(lo[i],hi[v],lo[v],base)
            else:p.quad(lo[i],hi[i],hi[v],lo[v],base,bool((i+j)%2))
    bottom=rings[0];bc=tuple(sum(q[i] for q in bottom)/n for i in range(3))
    for i in range(n):p.tri(bc,bottom[i],bottom[(i+1)%n],'glacial_shadow')
    rim=rings[-1];c=tuple(sum(q[i] for q in rim)/n for i in range(3));c=add(c,(.09,.025,-.03))
    if lod==0:
        inside=[]
        for i,q in enumerate(rim):
            r=.52+.08*math.sin(i*1.36)
            v=add(c,mul(sub(q,c),r));inside.append(add(v,(0,.022*math.cos(3*i+.4),0)))
        for i in range(n):
            v=(i+1)%n;m='moss_fern' if i<4 or i>8 else 'moss_sage'
            if i in (4,5):m='glacial_face'
            p.quad(rim[i],inside[i],inside[v],rim[v],m,bool(i%2))
        rim=inside
    for i in range(n):
        m='moss_earth' if i in (0,3,8) else ('glacial_face' if i in (5,6) else ('moss_sage' if i in (1,2,9) else 'moss_fern'))
        p.tri(c,rim[(i+1)%n],rim[i],m)
    return [p]

def wood_set(key,lod):
    if key=='mossy_glacial_boulder':return moss_boulder(lod)
    if key=='fallen_log':
        p=Part('fallen_log_bark_and_endgrain');
        # Slightly bent log lying on its actual bark circumference. No floating branches.
        wood_tube(p,[(-1.28,.21,-.11),(-.95,.238,-.07),(-.47,.263,.015),(.04,.258,.12),(.54,.230,.145),(1.0,.184,.12),(1.26,.155,.06)],[.24,.27,.30,.29,.267,.218,.19],lod,1.3,organic=True)
        return [p]
    if key=='root_stump':
        p=Part('root_stump_integrated_root_flare');wood_tube(p,[(0,-.07,0),(.01,.08,.01),(.04,.23,.015),(.065,.42,.02),(.10,.62,.045),(.10,.80,.03)],[.47,.39,.29,.24,.22,.245],lod,2.8,orientation='y',stump=True,organic=True);return [p]
    if key=='twig_pebble_group':
        p=Part('twig_floor_contact');wood_tube(p,[(-.42,.032,-.18),(-.21,.044,-.12),(.03,.057,-.09),(.22,.048,-.14),(.42,.03,-.12)],[.031,.038,.042,.034,.029],lod,4.4)
        parts=[p]
        for i,(x,z,h,rx,rz,s) in enumerate([(-.32,.19,.16,.13,.11,2.4),(.05,.29,.21,.15,.13,4.4),(.37,.14,.12,.10,.09,6.0)]):
            q=Part(f'pebble_{i+1:02}');rock(q,x,z,h,rx,rz,s,max(lod,1),'granite',y0=-.018);parts.append(q)
        return parts
    raise ValueError(key)

def normalize(parts,targets):
    h,r,y0=targets
    pts=[x for p in parts for a,b,c,m in p.tris for x in (a,b,c)]
    lo,hi=box(pts);maxrad=max(math.hypot(p[0],p[2]) for p in pts);hs=(h-y0)/(hi[1]-lo[1]);rs=r/maxrad
    def fn(p):return (p[0]*rs,(p[1]-lo[1])*hs+y0,p[2]*rs)
    for part in parts:part.tris=[(fn(a),fn(b),fn(c),m) for a,b,c,m in part.tris]
    return parts

def write_glb(parts,key,lod):
    doc={'asset':{'version':'2.0','generator':'Eisplanet original Cozy rock/deadwood candidate'},'scene':0,'scenes':[{'nodes':[0]}],
         'nodes':[{'name':'Ground','children':[]}],'meshes':[],'materials':[],'buffers':[{}],'bufferViews':[],'accessors':[]}
    data=bytearray(); material_ids={};allpos=[];count=0
    def add_rows(rows,fmt,typ,target):
        data.extend(b'\0'*((-len(data))%4));off=len(data)
        data.extend(b''.join(struct.pack('<'+fmt,*r) for r in rows));v=len(doc['bufferViews']);doc['bufferViews'].append({'buffer':0,'byteOffset':off,'byteLength':len(data)-off,'target':target})
        x={'bufferView':v,'componentType':5125 if fmt=='I' else 5126,'count':len(rows),'type':typ}
        if typ=='VEC3':x.update(min=[min(r[i] for r in rows) for i in range(3)],max=[max(r[i] for r in rows) for i in range(3)])
        doc['accessors'].append(x);return len(doc['accessors'])-1
    for part in parts:
        mesh={'name':part.name,'primitives':[]};node=len(doc['nodes']);doc['nodes'][0]['children'].append(node);doc['nodes'].append({'name':part.name,'mesh':len(doc['meshes'])})
        grouped={}
        for a,b,c,m in part.tris:
            n=unit(cross(sub(b,a),sub(c,a)));grouped.setdefault(m,[]).extend([(a,n),(b,n),(c,n)]);allpos.extend([a,b,c]);count+=1
        for m,rows in grouped.items():
            if m not in material_ids:
                rgb,rough=PALETTE[m];material_ids[m]=len(doc['materials']);doc['materials'].append({'name':m,'alphaMode':'OPAQUE','doubleSided':False,'pbrMetallicRoughness':{'baseColorFactor':[linear(v) for v in rgb]+[1.],'metallicFactor':0.,'roughnessFactor':rough}})
            pos=[r[0] for r in rows];normal=[r[1] for r in rows];uv=[(p[0]*.37+.5,p[1]*.37+p[2]*.08+.5) for p in pos]
            mesh['primitives'].append({'attributes':{'POSITION':add_rows(pos,'fff','VEC3',34962),'NORMAL':add_rows(normal,'fff','VEC3',34962),'TEXCOORD_0':add_rows(uv,'ff','VEC2',34962)},'indices':add_rows([(i,) for i in range(len(rows))],'I','SCALAR',34963),'material':material_ids[m],'mode':4})
        doc['meshes'].append(mesh)
    doc['buffers'][0]['byteLength']=len(data);j=json.dumps(doc,separators=(',',':'),ensure_ascii=True).encode();j+=b' '*((-len(j))%4);data.extend(b'\0'*((-len(data))%4));raw=struct.pack('<4sII',b'glTF',2,12+8+len(j)+8+len(data))+struct.pack('<I4s',len(j),b'JSON')+j+struct.pack('<I4s',len(data),b'BIN\0')+data
    file=HERE/f'{key}_lod{lod}.glb';file.write_bytes(raw);lo,hi=box(allpos)
    return dict(file=file.name,sha256=hashlib.sha256(raw).hexdigest(),bytes=len(raw),triangles=count,vertices=3*count,materials=sorted(material_ids),mesh_parts=len(parts),bounds_min_m=lo,bounds_max_m=hi,height_m=hi[1],footprint_radius_m=max(math.hypot(p[0],p[2]) for p in allpos),min_y_m=lo[1],ground_anchor='Ground')

def generate(key):
    target=OLD.get(key) or NEW[key]
    row={'key':key,'existing_candidate':key in OLD,'reference':f'assets/nature/models/{key}.glb' if key in OLD else None,'targets':{'height_m':target[0],'footprint_radius_m':target[1],'min_y_m':target[2]},'lods':[]}
    for i in range(3):
        parts=rock_set(key,i) if key in OLD else wood_set(key,i);normalize(parts,target);row['lods'].append(write_glb(parts,key,i))
    return row

def main():
    ap=argparse.ArgumentParser();ap.add_argument('keys',nargs='*',choices=None);args=ap.parse_args();rows=[]
    for key in args.keys or NAMES:
        if key not in NAMES:ap.error(f'unknown: {key}')
        row=generate(key);rows.append(row);print(key,[x['triangles'] for x in row['lods']])
    m=HERE/'manifest.json';old={}
    if m.exists() and args.keys:old={x['key']:x for x in json.loads(m.read_text()).get('models',[])}
    old.update({x['key']:x for x in rows});manifest={'schema':1,'package':'rocks-deadwood','license':'CC0-1.0','generator':'build.py (original, no external inputs)','status':'candidate-not-runtime-registered','models':[old[k] for k in NAMES if k in old]};m.write_text(json.dumps(manifest,indent=2)+'\n')
if __name__=='__main__':main()
