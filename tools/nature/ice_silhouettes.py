#!/usr/bin/env python3
"""E227: compact true model-space alpha and depth impostor. Existing GLB
triangles + texture alpha, no generated art nor non-authoritative world data.
Each texel stores coverage and conservative upper quantized actual height in
one of six bands. Gameplay must still validate retained ice on the finite ray.
"""
from compression import zstd
from pathlib import Path
from import_nature import accessor,split_glb,sha
import argparse,json,struct,math,tomllib
import numpy as np
ROOT=Path(__file__).resolve().parents[2]
SIDE,BANDS,SSAA=48,6,2
KEYS=('basalt_cluster','basalt_spire','birch_a','birch_b','bush_a','bush_flowering','coastal_reed','dry_tuft','fungus_canopy','fungus_cluster','fungus_spire','grass_a','grass_sparse','moss_patch_a','pine_a','pine_b','pine_sapling','pine_sparse','plant_flowering','stone_a','stone_b','stone_cluster','stone_tall')
OUT=ROOT/'src/planet/nature_masks.bin'
MANIFEST=ROOT/'docs/abnahme/E227-original-nature-masks.json'

def alpha_image(path,known):
    b=path.read_bytes();p=path.relative_to(ROOT/'assets').as_posix();entry=known[p];assert sha(b)==entry['sha256']
    assert b[:12]==b'\xabKTX 20\xbb\r\n\x1a\n'
    vk,typ,w,h,d,l,f,m,c=struct.unpack_from('<9I',b,12);assert vk in (37,43) and typ==1 and d==l==0 and f==1 and m>=1 and c==2
    off,n,rawsize=struct.unpack_from('<3Q',b,80);raw=zstd.decompress(b[off:off+n]);assert len(raw)==rawsize==w*h*4
    return np.frombuffer(raw,dtype=np.uint8).reshape((h,w,4))[:,:,3].copy()

def alpha_at(im,uv):
    h,w=im.shape;x=uv[:,0]*w-.5;y=uv[:,1]*h-.5;i=np.floor(x).astype(np.int64);j=np.floor(y).astype(np.int64);fx=x-i;fy=y-j
    a=im[j%h,i%w].astype(float);b=im[j%h,(i+1)%w].astype(float);c=im[(j+1)%h,i%w].astype(float);d=im[(j+1)%h,(i+1)%w].astype(float)
    return ((a+(b-a)*fx)*(1-fy)+(c+(d-c)*fx)*fy)/255.

def bake(model,textures,cache):
    path=ROOT/'assets'/model['path'];data=path.read_bytes();assert sha(data)==model['sha256'];j,bin=split_glb(data)
    assert j['scene']==0 and j['scenes'][0]['nodes']==[0] and len(j['meshes'])==1
    root=j['nodes'][0];assert root['name']==model['ground_anchor']=='Ground' and root.get('children')==[1] and j['nodes'][1].get('mesh')==0 and len(j['nodes'])==2 and not any(k in node for node in j['nodes'] for k in ('matrix','rotation','translation','scale'))
    radius,height=model['footprint_radius_m'],model['height_m'];assert radius>0 and height>0
    hi=SIDE*SSAA;occ=np.zeros((BANDS,hi,hi),bool);upper=np.zeros((BANDS,hi,hi),np.uint8);used={};tris=masked=accepted=0
    for primitive in j['meshes'][0]['primitives']:
        assert primitive['mode']==4
        attr=primitive['attributes'];pos=np.array(accessor(j,bin,attr['POSITION']),float);uv=np.array(accessor(j,bin,attr['TEXCOORD_0']),float);ids=np.array(accessor(j,bin,primitive['indices']),np.int64).reshape(-1,3)
        assert np.isfinite(pos).all() and np.isfinite(uv).all() and np.max(np.hypot(pos[:,0],pos[:,2]))<=radius+.00015 and np.max(pos[:,1])<=height+.00015
        mat=j['materials'][primitive['material']];alpha=None;factor=mat['pbrMetallicRoughness'].get('baseColorFactor',[1,1,1,1])[3]
        if mat.get('alphaMode','OPAQUE')=='MASK':
            info=mat['pbrMetallicRoughness']['baseColorTexture'];assert info.get('texCoord',0)==0 and not info.get('extensions')
            tex=j['textures'][info['index']];s=j['samplers'][tex['sampler']];assert s['wrapS']==s['wrapT']==10497 and s['magFilter']==9729
            file=(path.parent/j['images'][tex['source']]['uri']).resolve();assert file.is_relative_to((ROOT/'assets/nature').resolve())
            if file not in cache:cache[file]=alpha_image(file,textures)
            alpha=cache[file];cutoff=mat.get('alphaCutoff',.5);rel=file.relative_to(ROOT/'assets').as_posix();used[rel]=textures[rel]['sha256'];masked+=len(ids)
        else:assert mat.get('alphaMode','OPAQUE')=='OPAQUE'
        points=(pos[:,[0,2]]/(2*radius)+.5)*hi
        for tri in ids:
            tris+=1;a,b,c=points[tri];e1=b-a;e2=c-a;det=e1[0]*e2[1]-e1[1]*e2[0]
            # Exact edge-on triangle has zero top-projected area; no artificial enlargement.
            if abs(det)<1e-10:continue
            p=points[tri];lo=np.maximum(0,np.ceil(p.min(axis=0)-.5).astype(int));high=np.minimum(hi-1,np.floor(p.max(axis=0)-.5).astype(int))
            if np.any(lo>high):continue
            xx,zz=np.meshgrid(np.arange(lo[0],high[0]+1),np.arange(lo[1],high[1]+1));q=np.column_stack((xx.ravel()+.5,zz.ravel()+.5))-a
            u=(q[:,0]*e2[1]-q[:,1]*e2[0])/det;v=(e1[0]*q[:,1]-e1[1]*q[:,0])/det;inside=(u>=-1e-10)&(v>=-1e-10)&(u+v<=1+1e-10)
            if not np.any(inside):continue
            x=xx.ravel()[inside];z=zz.ravel()[inside];u=u[inside];v=v[inside];w=1-u-v;y=w*pos[tri[0],1]+u*pos[tri[1],1]+v*pos[tri[2],1];good=(y>0)&(y<=height+.00015)
            if alpha is not None:good&=alpha_at(alpha,w[:,None]*uv[tri[0]]+u[:,None]*uv[tri[1]]+v[:,None]*uv[tri[2]])*factor>=cutoff
            if not np.any(good):continue
            x=x[good];z=z[good];y=np.minimum(1,y[good]/height);slabs=np.minimum(BANDS-1,np.floor(y*BANDS).astype(np.int64));quant=np.minimum(255,np.ceil(y*255).astype(np.uint8));occ[slabs,z,x]=True;np.maximum.at(upper,(slabs,z,x),quant);accepted+=len(x)
    assert tris==model['triangles'] and accepted>0
    cov=np.rint(occ.reshape(BANDS,SIDE,SSAA,SIDE,SSAA).mean(axis=(2,4))*255).astype(np.uint8);heights=upper.reshape(BANDS,SIDE,SSAA,SIDE,SSAA).max(axis=(2,4));assert np.array_equal(cov>0,heights>0)
    result=np.stack((cov,heights),axis=-1)
    assert np.any(cov) and np.max(heights)>0,(model['key'],np.max(heights)) # Alpha-tested tip may intentionally have no opaque texel.
    for i,band in enumerate(heights):
        samples=band[band>0]
        if len(samples):assert samples.min()>=math.floor(i*255/BANDS) and samples.max()<=math.ceil((i+1)*255/BANDS),(model['key'],i)
    return result,{'key':model['key'],'source_id':model['source_id'],'model_path':model['path'],'model_sha256':model['sha256'],'alpha_texture_sha256':used,'triangles':tris,'alpha_tested_triangles':masked,'accepted_projected_samples':accepted,'projected_union_coverage':round(float(occ.any(axis=0).mean()),6),'covered_data_pixels':int((cov>0).sum()),'max_height_quantized':int(heights.max()),'atlas_slot_sha256':sha(result.tobytes())}

def run(check):
    path=ROOT/'assets/nature/manifest.toml';m=tomllib.loads(path.read_text(encoding='utf-8'));models={x['key']:x for x in m['models']};assert tuple(sorted(models))==KEYS
    textures={x['path']:x for x in m['textures']};cache={};parts=[];records=[]
    for slot,key in enumerate(KEYS):
        data,info=bake(models[key],textures,cache);info['slot']=slot;records.append(info);parts.append(data.tobytes());print(f'{slot:02} {key:16} {info["triangles"]:5} triangles, actual coverage {info["projected_union_coverage"]:.1%}, {info["covered_data_pixels"]} alpha-height texels')
    atlas=b''.join(parts);assert len(atlas)==len(KEYS)*SIDE*SIDE*BANDS*2
    meta={'schema':1,'side':SIDE,'bands':BANDS,'ssaa':SSAA,'channels':['actual masked geometry projection coverage','actual normalized maximum sampled height (conservative ceiling)'],'source_manifest_sha256':sha(path.read_bytes()),'atlas_sha256':sha(atlas),'bytes':len(atlas),'records':records}
    if check:assert OUT.read_bytes()==atlas and json.loads(MANIFEST.read_bytes())==meta
    else:OUT.write_bytes(atlas);MANIFEST.write_bytes((json.dumps(meta,indent=2,ensure_ascii=False)+'\n').encode())
    print(f'PASS {len(KEYS)} original model projections, {sum(r["alpha_tested_triangles"] for r in records)} alpha-tested triangles, {len(atlas)} immutable bytes, SHA256={meta["atlas_sha256"]}; '+('byte-identical regeneration' if check else 'written'))
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--check',action='store_true');run(p.parse_args().check)
