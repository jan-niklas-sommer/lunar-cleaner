#!/usr/bin/env python3
"""Offline verification of the committed E92 asset manifest, GLB and KTX2
payloads. No network, renderer or simulation changes."""
import argparse
import math
import struct
import tomllib
from pathlib import Path
from compression import zstd
from import_nature import accessor, coverage, cross, dot, sha, split_glb, sub

def read_path(assets, relative):
    f=(assets/relative).resolve()
    assert f.is_relative_to((assets/"nature").resolve()), relative
    return f,f.read_bytes()

def audit(assets):
    m=tomllib.loads((assets/"nature"/"manifest.toml").read_text(encoding="utf-8"))
    assert m["schema_version"]==1
    sources={x["id"]:x for x in m["sources"]}
    assert len(sources)==7 and all(s["license"]=="CC0-1.0" for s in sources.values())
    assert len({x["key"] for x in m["models"]})==len(m["models"])==23
    assert {x["kind"] for x in m["models"]}=={"tree","shrub","groundcover","rock"}
    assert {x["family"] for x in m["models"]}=={"conifer","birch","bush","grass","moss","stone","fungus_tree","fungus_shrub","basalt","dry_grass","reed"}
    original=sources["E107_original"]
    generator=assets.parent/"tools"/"nature"/"biome_models.py"
    assert sha(generator.read_bytes())==original["sha256"]
    tex_paths={t["path"] for t in m["textures"]}
    refs=set()
    tris=verts=0
    for model in m["models"]:
        f,b=read_path(assets,model["path"])
        assert sha(b)==model["sha256"] and model["source_id"] in sources
        j,d=split_glb(b)
        assert j["scene"]==0 and j["scenes"][0]["nodes"]==[0]
        anchor=j["nodes"][0]
        assert anchor["name"]==model["ground_anchor"]=="Ground" and not any(k in anchor for k in ("matrix","rotation","translation","scale"))
        assert len(j["meshes"])==1
        for img in j["images"]:
            ref=(f.parent/img["uri"]).resolve().relative_to(assets.resolve()).as_posix()
            assert ref in tex_paths,ref
            refs.add(ref)
        positions=[]
        count=0
        for p in j["meshes"][0]["primitives"]:
            assert p["mode"]==4
            attr=p["attributes"]
            ps=accessor(j,d,attr["POSITION"])
            ns=accessor(j,d,attr["NORMAL"])
            uv=accessor(j,d,attr["TEXCOORD_0"])
            ids=[v[0] for v in accessor(j,d,p["indices"])]
            assert len(ps)==len(ns)==len(uv) and len(ids)%3==0 and min(ids)>=0 and max(ids)<len(ps)
            assert all(math.isfinite(x) for v in ps+ns+uv for x in v)
            assert all(abs(dot(n,n)-1)<1e-4 for n in ns)
            mat=j["materials"][p["material"]]
            assert mat["pbrMetallicRoughness"]["metallicFactor"]==0
            assert mat["pbrMetallicRoughness"]["roughnessFactor"]>=.85
            if mat["alphaMode"]=="MASK":
                assert mat["doubleSided"] and mat["alphaCutoff"]==.45
            else:
                assert mat["alphaMode"]=="OPAQUE"
            if "normalTexture" in mat:
                tangents=accessor(j,d,attr["TANGENT"])
                assert len(tangents)==len(ns)
                for n,t in zip(ns,tangents):
                    assert abs(dot(t[:3],t[:3])-1)<1e-4 and abs(dot(n,t[:3]))<1e-4 and abs(t[3])==1
            for i,k,l in zip(ids[::3],ids[1::3],ids[2::3]):
                c=cross(sub(ps[k],ps[i]),sub(ps[l],ps[i]))
                assert dot(c,c)>1e-16,model["key"]
                assert dot(c,tuple(sum(ns[q][a] for q in (i,k,l)) for a in range(3)))>=-1e-7,model["key"]
            count+=len(ids)//3
            positions.extend(ps)
        assert count==model["triangles"]
        lo=[min(p[i] for p in positions) for i in range(3)]
        hi=[max(p[i] for p in positions) for i in range(3)]
        assert all(abs(a-b)<.00015 for a,b in zip(lo,model["bounds_min_m"]))
        assert all(abs(a-b)<.00015 for a,b in zip(hi,model["bounds_max_m"]))
        assert -.30<=lo[1]<.04 and hi[1]>0 and abs(hi[1]-model["height_m"])<.00015
        assert abs(max(math.hypot(p[0],p[2]) for p in positions)-model["footprint_radius_m"])<.00015
        tris+=count;verts+=len(positions)
    assert refs=={t["path"] for t in m["textures"] if t["source_id"]!="Ice002_1K-PNG"}
    gpu=compressed=0
    for t in m["textures"]:
        f,b=read_path(assets,t["path"])
        assert sha(b)==t["sha256"] and t["source_id"] in sources
        assert b[:12]==b"\xabKTX 20\xbb\r\n\x1a\n"
        vk,typesize,w,h,depth,layers,faces,count,compression,dfdo,dfdl,kvdo,kvdl,sgdo,sgdl=struct.unpack_from("<13I2Q",b,12)
        assert (vk,typesize,w,h,count)==(43 if t["color_space"]=="srgb" else 37,1,t["width"],t["height"],t["mip_levels"])
        assert depth==layers==kvdo==kvdl==sgdo==sgdl==0 and faces==1 and compression==2
        assert count==max(w,h).bit_length()
        assert dfdo==80+24*count and dfdl==92 and struct.unpack_from("<I",b,dfdo)[0]==dfdl
        gpu_t=0
        min_norm,max_norm=1.,1.
        cover=[]
        for i in range(count):
            start,length,uncompressed=struct.unpack_from("<3Q",b,80+i*24)
            assert start>=dfdo+dfdl and start+length<=len(b)
            raw=zstd.decompress(b[start:start+length])
            gpu_t+=len(raw)
            assert len(raw)==uncompressed==max(1,w>>i)*max(1,h>>i)*4
            if t["role"]=="mask": cover.append(round(coverage(raw),5))
            if t["role"]=="normal":
                for k in range(0,len(raw),4):
                    length=math.sqrt(sum((raw[k+c]/127.5-1)**2 for c in range(3)))
                    min_norm=min(min_norm,length);max_norm=max(max_norm,length)
        assert gpu_t==t["gpu_rgba8_bytes"]
        if cover:
            assert cover==t["mip_coverage"]
            # Ignore levels smaller than 8x8, where individual texels quantize
            # coverage. Fine mips must stay within 1.1 points of source.
            assert all(abs(a-t["alpha_coverage"])<.011 for i,a in enumerate(cover) if min(w>>i,h>>i)>=8)
            print(f"{f.name}: alpha {t['alpha_coverage']:.2%}, 8px mip {cover[count-4]:.2%}, 1px mip {cover[-1]:.2%}")
        if t["role"]=="normal":
            # 8-bit source and quantization allow modest length variations;
            # generated mip vectors have been decoded and renormalized.
            print(f"{f.name}: decoded normal lengths {min_norm:.4f}..{max_norm:.4f}")
            assert min_norm>.75 and max_norm<1.30
        gpu+=gpu_t;compressed+=len(b)
    assert gpu==m["unique_texture_gpu_bytes"]
    print(f"PASS: {len(m['models'])} GLBs, {tris:,} triangles, {verts:,} vertices; {len(m['textures'])} shared texture payloads, {compressed:,} encoded bytes, {gpu:,} RGBA8 GPU bytes.")
    print("All geometry checked: source and derived hashes, ground anchor, bounds, finite position/UV, normal/winding, tangents, no zero-area triangles, opaque/masked matte materials; full Zstd-decoded mip chains.")

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--assets",type=Path,default=Path(__file__).resolve().parents[2]/"assets")
    audit(p.parse_args().assets)
