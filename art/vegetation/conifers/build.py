#!/usr/bin/env python3
"""Original sculpted conifer candidates, deterministic GLB generation; Python stdlib only.

Each whorl has actual swept woody forks and 3D tapered foliage sprays. LODs
reuse branch layouts, not three unrelated crowns. No alpha cards or external
textures. Existing nature keys/geometry remain untouched until integration.
"""
from pathlib import Path
import hashlib, json, math, random, sys
sys.path.insert(0,str(Path(__file__).resolve().parents[2]))
from meshkit import Model, add, sub, mul, dot, cross, norm

OUT=Path(__file__).resolve().parent
Y=(0.,1.,0.); X=(1.,0.,0.)
# Palette in sRGB; meshkit exports proper linear factors. Pale bud tips,
# blue-green upper needles, shaded inner needles, warm chestnut bark.
MATS={
 'bark':('795747',0.,.94), 'bark_light':('936b51',0.,.91), 'bark_shadow':('59443b',0.,.97),
 'needle_shadow':('4c7768',0.,.95), 'needle_deep':('578571',0.,.94),
 'needle_mid':('63917d',0.,.91), 'needle_light':('74a28d',0.,.90),
 'needle_tip':('86b39a',0.,.88), 'needle_warm':('7da083',0.,.92),
}
# Heights, radial footprint, old triangles and deterministic layouts.
SPEC={
 'pine_a':dict(h=4.5051,r=1.8001,old=2128,seed=182,whorls=[(.27,1.00,6),(.40,.91,6),(.53,.73,5),(.66,.59,5),(.79,.43,4),(.89,.28,4),(.95,.12,3)],trunk=.087,lean=.034,spray=.90),
 'pine_b':dict(h=6.9129,r=1.9737,old=2716,seed=391,whorls=[(.37,1.00,6),(.47,.93,6),(.58,.80,6),(.69,.64,5),(.80,.45,4),(.89,.27,4),(.95,.13,3)],trunk=.092,lean=.024,spray=.90),
 'pine_sapling':dict(h=2.3486,r=.9262,old=1998,seed=106,whorls=[(.19,1.00,5),(.34,.89,5),(.50,.73,5),(.66,.50,4),(.81,.36,4),(.91,.18,4),(.96,.082,3)],trunk=.065,lean=.019,spray=1.00),
 'pine_sparse':dict(h=4.3008,r=1.7275,old=838,seed=772,whorls=[(.36,1.00,3),(.50,.83,4),(.65,.65,3),(.78,.48,3),(.90,.23,3),(.955,.10,2)],trunk=.086,lean=.050,spray=.72),
}

def lerp(a,b,t): return add(a,mul(sub(b,a),t))
def vlen(v): return math.sqrt(dot(v,v))
def ring(c,axis,side,up,r1,r2,n,phase=0.):
    return [add(c,add(mul(side,r1*math.cos(2*math.pi*i/n+phase)),mul(up,r2*math.sin(2*math.pi*i/n+phase)))) for i in range(n)]
def frame(axis):
    a=norm(axis)
    side=norm(cross(Y,a)) if abs(dot(a,Y))<.96 else X
    up=norm(cross(a,side))
    return a,side,up

def tapered(m,points,radii,ns,material='bark',phase=0.):
    # Same cross-section frame follows curved centerline, caps are intentional
    # internal/ground contacts. Radius at endpoints strictly positive.
    rings=[]; forward=norm(sub(points[1],points[0])); side=frame(forward)[1]
    for i,c in enumerate(points):
        a=norm(sub(points[min(i+1,len(points)-1)],points[max(i-1,0)])); side=norm(sub(side,mul(a,dot(side,a))))
        if vlen(side)<.1: side=frame(a)[1]
        up=norm(cross(a,side)); r=radii[i]
        rings.append(ring(c,a,side,up,r,r*.94,ns,phase))
    def mat(k,i):
        if material!='bark': return material
        return 'bark_light' if (i+1)%5==0 else 'bark_shadow' if (i+2)%7==0 else 'bark'
    m.loft(mat,rings,crease=75,caps=True)

def fan(m,p,q,w,th,roll,lod,palette,seed,bend=.055):
    """One closed elongated needle branch, not a flat billboard.
    Scalloped widths along a curved spine provide a chiseled silhouette;
    highest detail keeps ridge and shallow side lobes. Endpoint widths stay
    tiny but finite (no pole degeneracy), with warm/cool material progression.
    """
    v=sub(q,p); length=vlen(v); a,side,up=frame(v)
    # Roll needle shape gently around branch axis (varies per branch).
    side2=add(mul(side,math.cos(roll)),mul(up,math.sin(roll)))
    up2=add(mul(up,math.cos(roll)),mul(side,-math.sin(roll)))
    if lod==0: ts=[0.,.22,.49,.79,1.]; widths=[.12,.85,1.,.66,.10]; n=6
    elif lod==1: ts=[0.,.27,.62,.86,1.]; widths=[.12,.91,1.,.55,.10]; n=5
    elif lod==2: ts=[0.,.35,.76,1.]; widths=[.12,1.,.76,.10]; n=4
    else: ts=[0.,.28,.65,1.]; widths=[.12,.96,.93,.10]; n=5
    rings=[]
    for t,b in zip(ts,widths):
        c=add(lerp(p,q,t),mul(up2,bend*length*math.sin(math.pi*t)))
        # Narrow root, broad middle, sharply tapered but solid tip.
        rings.append(ring(c,a,side2,up2,w*b,th*(.13+.87*b)*(1-.27*t),n,.12*math.sin(seed+3*t)))
    def mat(k,i):
        # Palette variations on upper/lateral/bottom surfaces; no disconnected
        # overlaid paint meshes. Front edge warms as tips catch daylight.
        if k>=len(ts)-3 and (i in (0,1) or i==n-1): return 'needle_tip' if palette==2 else 'needle_light'
        if i in (0,1): return 'needle_light' if palette==1 else 'needle_mid' if palette==0 else 'needle_warm'
        if i==n-1: return 'needle_mid'
        if i==n//2: return 'needle_shadow'
        return 'needle_deep'
    m.loft(mat,rings,crease=105,caps=True)

def layout(s,key):
    rng=random.Random(s['seed']); layout=[]
    for k,(y,rad,count) in enumerate(s['whorls']):
        phase=rng.uniform(-.55,.55)+k*2.39996323
        for i in range(count):
            a=phase+2*math.pi*i/count+rng.uniform(-.20,.20)
            # Different tree gesture: sparse windswept, full pine softly lobed.
            l=rad*rng.uniform(.78,1.03)*(1+.065*math.sin(a+.7*k))
            yy=y+rng.uniform(-.023,.024)
            droop=rng.uniform(-.076,-.023) if k<3 else rng.uniform(-.035,.005)
            layout.append(dict(k=k,a=a,r=l,y=yy,drop=droop,turn=rng.uniform(-.20,.20),roll=rng.uniform(-.21,.21),p=rng.randrange(3),side=rng.choice((-1,1))))
    return layout

def trunk_pos(s,y):
    # Curve remains minimal and ground origin stays exact. Upper leader bends
    # just enough to break radial symmetry without changing canopy footprint.
    t=max(0.,(y-.05)/.95)
    return (s['lean']*s['h']*(t**1.55),s['h']*y,-s['lean']*s['h']*.37*t*t)

def make(key,s,lod):
    m=Model();m.node('Ground');m.node('Trunk','Ground')
    h,r=s['h'],s['r']; rt=r*s['trunk']; rr=[0.,.05,.18,.38,.57,.76,.9,.985]
    if lod==2: rr=[0.,.05,.38,.69,.9,.985]
    radii=[rt*(1.15 if t==0 else (1-t)**.82+.028) for t in rr]
    tapered(m,[trunk_pos(s,t) for t in rr],radii,(9,7,5)[lod],phase=.14)
    # Four short flared surface roots, intentionally buried in trunk; no below
    # ground geometry. Sizes scale naturally with original tree size.
    m.node('Root_flares','Ground');nr=(4,3,2)[lod]
    for i in range(nr):
        a=2*math.pi*i/nr+.29*s['seed']; d=(math.cos(a),0,math.sin(a)); A=(0.,rt*.60,0.); B=add(mul(d,rt*1.35),(0,rt*.40,0)); C=add(mul(d,rt*2.35),(0,rt*.16,0))
        tapered(m,[A,B,C],[rt*.54,rt*.32,rt*.045],(8,6,5)[lod],phase=.1)
    # Small upright branch fans fill the core between outer drooping whorls.
    # No solid central cylinder: each rising spray independently roots inside
    # the woody trunk, and the directional spray clusters overlap organically.
    m.node('Inner_needles','Ground')
    for k,(y,rad,count) in enumerate(s['whorls']):
        if key=='pine_sparse' and k<2:continue
        base_count=3 if key=='pine_sparse' or rad<.35 else 4
        for i in range(base_count if lod==0 else min(3,base_count) if lod==1 else 2):
            a=i*2*math.pi/base_count+k*2.39996323+.38
            d=(math.cos(a),0,math.sin(a)); A=trunk_pos(s,max(.04,y-.045))
            upper=min(.995,y+.074+(i%2)*.012)
            B=add(trunk_pos(s,upper),mul(d,r*rad*(.37+(i%2)*.07)))
            fan(m,A,B,r*rad*.20,r*rad*.20,(i-1)*.14,2 if lod<2 else 3,(i+k)%3,s['seed']+i+k*7,bend=.015)
    # Narrow inner sleeve is only the dark root mass of the needles and is
    # mostly covered by the actual rising and drooping 3D shoots. Unlike a
    # stack of thick cones, its small sculpted radius never owns the silhouette.
    m.node('Needle_roots','Ground'); n=(8,6,5)[lod]; rings=[]
    start=s['whorls'][0][0]-.025 if key!='pine_sparse' else s['whorls'][2][0]-.02
    levels=[(start,.025)]+[(y+.023,rad*.22) for y,rad,c in s['whorls'] if y+.023>start]+[(.982,.022),(.997,.002)]
    for t,rad in levels:
        c=trunk_pos(s,t); points=[]
        for j in range(n):
            v=2*math.pi*j/n+.12*math.sin(9*t+s['seed']); r2=r*rad*(1+.1*math.sin(3*v+4*t))
            points.append(add(c,(r2*math.cos(v),0.,r2*math.sin(v))))
        rings.append(points)
    m.loft(lambda k,i:'needle_deep' if i%3==2 else 'needle_mid',rings,crease=75,caps=True)
    # One terminal tapered spray, rather than coplanar duplicate leaders.
    m.node('Crown_leader','Ground')
    fan(m,trunk_pos(s,.91),trunk_pos(s,1.),r*.054,r*.052,.09,2 if lod<2 else 3,1,s['seed'],bend=.015)
    # Branch topology remains identical for all LODs. Side fans explicitly
    # rooted within the main geometric fan or woody fork.
    checks=[]
    for i,b in enumerate(layout(s,key)):
        k=b['k']; a=b['a']; u=(math.cos(a),0.,math.sin(a)); side=(-u[2],0.,u[0]); start=trunk_pos(s,b['y']); length=b['r']*r
        end=add(start,add(mul(u,length),add(mul(side,b['turn']*length),(0.,b['drop']*h,0.))))
        mid=add(lerp(start,end,.52),(0.,-.013*h,0.)); branch_radius=rt*(.29-.14*k/max(1,len(s['whorls'])-1))
        m.node(f'Whorl_{k:02d}_Branch_{i:02d}','Ground')
        # Tapered real wood extends into the foliage not through its outermost tip.
        wood_end=lerp(mid,end,.79)
        tapered(m,[start,mid,wood_end] if lod<2 else [start,wood_end],[branch_radius,branch_radius*.58,branch_radius*.12] if lod<2 else [branch_radius,branch_radius*.12],(4,4,3)[lod],phase=b['roll'])
        # Foliage embraces exposed branch; broad side-bearing silhouette with
        # taper toward both trunk and needle tips. Deep branch overlap is
        # intentional, but branch tips never penetrate beyond outer crown.
        fp=lerp(start,mid,.22); fq=end; w=length*.25*s['spray']; thick=length*.19*s['spray']
        fan(m,fp,fq,w,thick,b['roll'],lod,b['p'],s['seed']+i)
        # Secondary branch sprays splay outward from internal spine. Their
        # tips stay inside the radius implied by the main branch.
        if lod<2:
            shoots=[(b['side'],.12,.53),(-b['side'],.22,.61),(b['side'],.40,.84),(-b['side'],.52,.96),(b['side'],.66,.97)] if lod==0 and b['r']>.40 else [(b['side'],.24,.68),(-b['side'],.42,.84),(b['side'],.58,.96)] if lod==0 else [(b['side'],.27,.68),(-b['side'],.46,.92)]
            v=sub(fq,fp);a0,s0,u0=frame(v);up2=add(mul(u0,math.cos(b['roll'])),mul(s0,-math.sin(b['roll'])))
            for j,(sign,t,et) in enumerate(shoots):
                # Exact centerline of the parent spray: guaranteed embedded root
                # instead of a fixed world offset that can float at small tips.
                root=add(lerp(fp,fq,t),mul(up2,.055*vlen(v)*math.sin(math.pi*t)))
                q=add(lerp(fp,fq,et),add(mul(side,sign*w*(1.15 if j<2 else .85)),(0.,(.04 if j%2 else -.035)*length,0.)))
                fan(m,root,q,w*.62,thick*.79,b['roll']+sign*.10,3,(b['p']+j+1)%3,s['seed']+i)
        checks.append((start,end))
    # Scale radial footprint and upper bound exactly (same factors calculated
    # from LOD0 and used for all LODs, preserving world anchor and switches).
    return m,checks

def bounds(m):
    p=[v for n in m.nodes.values() for tri in n['prims'].values() for v,_ in tri]
    return [min(v[i] for v in p) for i in range(3)],[max(v[i] for v in p) for i in range(3)],max(math.hypot(v[0],v[2]) for v in p)

def rescale(m,fac):
    sx,sy,sz=fac
    for n in m.nodes.values():
        for mat,vs in n['prims'].items():
            n['prims'][mat]=[((p[0]*sx,p[1]*sy,p[2]*sz),norm((q[0]/sx,q[1]/sy,q[2]/sz))) for p,q in vs]
    m.parts=[(node,mat,[tuple(tuple(p[i]*fac[i] for i in range(3)) for p in t) for t in faces]) for node,mat,faces in m.parts]

def combine(m):
    # One geometry node / one primitive per material; preserve Ground and
    # exact vertex normals, avoiding hundreds of scene draw primitives.
    result=Model();result.node('Ground');result.node('Canopy','Ground')
    for n in m.nodes.values():
        assert n['at']==(0,0,0)
        for mat,vs in n['prims'].items():
            result.nodes['Canopy']['prims'].setdefault(mat,[]).extend(vs)
    return result

def inspect(m,path,key,lod,ref):
    lo,hi,rad=bounds(m); positions=[]; faces=0; seen=set(); dup=0; deg=0; bad_norm=0
    for n in m.nodes.values():
        for mat,vs in n['prims'].items():
            for i in range(0,len(vs),3):
                p=[v[0] for v in vs[i:i+3]];q=[v[1] for v in vs[i:i+3]]; faces+=1
                tri=tuple(sorted(tuple(round(x,6) for x in v) for v in p));dup+=tri in seen;seen.add(tri)
                normv=cross(sub(p[1],p[0]),sub(p[2],p[0]));deg+=vlen(normv)<1e-10
                bad_norm+=sum(abs(vlen(x)-1)>1e-5 for x in q)
                positions.extend(p)
    finite=all(math.isfinite(x) for p in positions for x in p)
    assert finite and not dup and not deg and not bad_norm,(key,lod,dup,deg,bad_norm)
    assert lo[1]>=-.001 and abs(hi[1]-ref['h'])<=ref['h']*.05 and abs(rad-ref['r'])<=ref['r']*.05,(key,lod,lo,hi,rad)
    return dict(key=key,lod=lod,file=path.name,source_reference=f'assets/nature/models/{key}.glb',ground_anchor='Ground',axis='+Y up; meters; +X right; -Z front',triangles=faces,bounds_min_m=[round(x,6) for x in lo],bounds_max_m=[round(x,6) for x in hi],height_m=round(hi[1],6),footprint_radius_m=round(rad,6),finite=finite,duplicate_faces=dup,degenerate_faces=deg,nonunit_normals=bad_norm,materials=sorted({mat for n in m.nodes.values() for mat in n['prims']}),sha256=hashlib.sha256(path.read_bytes()).hexdigest())

def main():
    records=[]
    for key,s in SPEC.items():
        a,_=make(key,s,0); lo,hi,rad=bounds(a)
        f=(s['r']/rad,s['h']/hi[1],s['r']/rad)
        for lod in (0,1,2):
            m=a if lod==0 else make(key,s,lod)[0];rescale(m,f)
            path=OUT/f'{key}_lod{lod}.glb';combine(m).save(path,MATS); row=inspect(m,path,key,lod,s);records.append(row)
            print(key,lod,row['triangles'],row['height_m'],row['footprint_radius_m'])
        assert records[-2]['triangles']<=.73*records[-3]['triangles'];assert records[-1]['triangles']<=.40*records[-3]['triangles']
    manifest={'package':'E226-VEG-CONIFERS','license':'CC0-1.0','generator':'build.py (stdlib Python, repository art/meshkit.py)','reference':'Existing E92/E107 assets + actual docs/review/e92/sun-overview.png and shade-overview.png; new candidate authored independently','runtime_activation':False,'materials_srgb':{k:v[0] for k,v in MATS.items()},'models':records}
    (OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
if __name__=='__main__':main()
