"""E188 compares the actual export with canonical source, independent of vertex/order changes."""
import collections,copy,itertools,math,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'export'),str(ROOT/'lint'),str(ROOT/'lod')]
from compare import compare
from glb_manifest import inspect,read_glb
from generate import all_parts,point
from portable import images_by_hash


def normalized_materials(path):
    info=inspect(path,True);mapping=images_by_hash(path)
    for mat in info['materials']:
        for tex in mat['textures'].values():tex['sha256']=mapping[tex['sha256']]
    return info


def material_scalars(path):
    d,_=read_glb(path,True); result={}
    for m in d.get('materials',[]):
        roles={};p=m.get('pbrMetallicRoughness',{})
        for owner,role in ((p,'baseColorTexture'),(p,'metallicRoughnessTexture'),(m,'normalTexture'),(m,'occlusionTexture'),(m,'emissiveTexture')):
            if role in owner:
                info=owner[role];tex=d['textures'][info['index']];sampler=d.get('samplers',[])[tex['sampler']] if 'sampler' in tex else {}
                roles[role]={'texCoord':info.get('texCoord',0),'transform':info.get('extensions',{}).get('KHR_texture_transform',{}),'sampler':[sampler.get('magFilter',9729),sampler.get('minFilter',9987),sampler.get('wrapS',10497),sampler.get('wrapT',10497)],'strength':round(info.get('scale',info.get('strength',1.0)),6)}
        result[m['name']]={'alpha_cutoff':round(m.get('alphaCutoff',0.5),6) if m.get('alphaMode','OPAQUE')=='MASK' else None,'roles':roles}
    return result


def records(path):
    d,b=read_glb(path,True)
    for ni,_,w,p,q in all_parts(d,b):
        m=d['materials'][q['material']]; name=d['nodes'][ni].get('name','');mat=m['name'];pbr=m.get('pbrMetallicRoughness',{})
        textured=any(k.endswith('Texture') for k in (*pbr,*m)); positions=[point(w,v) for v in p['pos']]
        # normal local vertex vectors: E167's named local frame inspected separately.
        for ids in zip(p['ids'][::3],p['ids'][1::3],p['ids'][2::3]):
            v=tuple(positions[i] for i in ids);n=tuple(p['normal'][i] for i in ids);uv=tuple(p['uv'][i] for i in ids) if textured else None
            c=tuple(sum(v[j][k] for j in range(3))/3 for k in range(3));yield (name,mat),v,n,uv,c


def diff(a,b):return max(abs(x-y) for av,bv in zip(a,b) for x,y in zip(av,bv))


def geometry(source,export,tol=5e-5):
    buckets=collections.defaultdict(list); totals=collections.Counter(); binsize=tol*2
    for key,v,n,uv,c in records(source):
        cell=tuple(math.floor(x/binsize) for x in c);buckets[(key,cell)].append((v,n,uv));totals['source']+=1
    max_pos=max_norm=max_uv=0.;miss=[];unmatched=0
    for key,v,n,uv,c in records(export):
        totals['export']+=1;cell=tuple(math.floor(x/binsize) for x in c);choice=None
        for off in itertools.product((-1,0,1),repeat=3):
            k=(key,tuple(x+y for x,y in zip(cell,off)))
            for i,(bv,bn,bu) in enumerate(buckets.get(k,[])):
                for shift in range(3):
                    rot=lambda t:t[shift:]+t[:shift]
                    pd=diff(v,rot(bv))
                    if pd>tol:continue
                    nd=diff(n,rot(bn));ud=0. if uv is None and bu is None else diff(uv,rot(bu)) if uv is not None and bu is not None else math.inf
                    score=(pd+min(nd,1.)*tol+min(ud,1.)*tol,pd,nd,ud,k,i)
                    if choice is None or score[:4]<choice[:4]:choice=score
        if choice is None:
            unmatched+=1
            if len(miss)<8:miss.append({'node':key[0],'material':key[1],'centroid':c})
            continue
        _,pd,nd,ud,k,i=choice;max_pos=max(max_pos,pd);max_norm=max(max_norm,nd);max_uv=max(max_uv,ud);buckets[k].pop(i)
    return {'source_triangles':totals['source'],'export_triangles':totals['export'],'unmatched_export':unmatched,'unmatched_source':sum(map(len,buckets.values())),'sample_unmatched':miss,'max_position_delta_m':max_pos,'max_corner_normal_delta':max_norm,'max_used_uv_delta':max_uv if math.isfinite(max_uv) else 'missing','tolerance_m':tol}


def contract(source,export):
    messages=[];delta=None
    a,b=normalized_materials(source),normalized_materials(export)
    try:delta=compare(a,b)
    except ValueError as exc:messages.append(str(exc))
    sm,em=material_scalars(source),material_scalars(export)
    for name in {m['name'] for m in a['materials']}:
        if sm.get(name)!=em.get(name):messages.append(f'{name}: scalar/alpha/sampler contract differs')
    geo=geometry(source,export)
    if geo['unmatched_source'] or geo['unmatched_export']:messages.append('oriented world triangle correspondence not complete')
    if geo['max_used_uv_delta']=='missing' or geo['max_used_uv_delta']>0.00005:messages.append('used UV coordinates changed')
    if geo['max_corner_normal_delta']>0.001:messages.append('corner normals changed')
    return {'passed':not messages,'issues':messages,'anchor_delta_m':delta,'geometry':geo,'material_count':len(a['materials']),'texture_roles':sum(len(m['textures']) for m in a['materials'])}
