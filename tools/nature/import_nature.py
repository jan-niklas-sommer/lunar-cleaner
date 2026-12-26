#!/usr/bin/env python3
"""Deterministic, offline CC0 nature import. Python 3.14+ (stdlib zstd).
Inputs are the exact publisher files pinned in SOURCE below, not downloaded here.
GLBs use metre vertices, local Ground pivot and shared external mipmapped KTX2
images supported by this project's pinned Bevy 0.20.1. --portable uses PNG for
standard glTF viewers; specify a different --output folder for that mode.
"""
import argparse
import hashlib
import json
import math
import struct
import zipfile
import zlib
from compression import zstd
from pathlib import Path

SOURCE = {
    "PineTrees": ("2864d5b2294d0ea2941a2206aa5f22d6aa013d16fa0c7459912a7abb3b5e5218", "w8ZaiYjK8C", "42a2a958-040d-4ce3-bae5-2332c1282cb5"),
    "Bushes": ("fa263900752fa9e011e349b35d9b5feaf8d8e1c5fb3520f80e1fd0bdb5a3bc3c", "J2h3HrO356", "11bcb3a1-5901-402c-9863-75988b9e21d8"),
    "Grass": ("f773f5f46c688673482c0a13db231b6fca5ab12279ab5d1def805ceccc1b5aef", "UGTOzcO3P2", "99357ca2-6364-4990-8d4c-9bc5a1a5e859"),
    "Rocks": ("122f937f06b8e1d05d750a38a478196533925be515eded7ca0396b759058973f", "gYhoEOKItJ", "01671e28-0504-4db1-a5d5-af71ce0a6a1e"),
    "BirchTrees": ("f2e47d42052327adb2c232087fdfad06acf091acabad01abf180d342a5de03a8", "R7qMWzb7nk", "457b2397-4bfb-41c4-862d-82d1592b2a5f"),
    "Ice002_1K-PNG": ("3bf100bb50073abb1bb22d636ce6c174aeafef85a9b812cec1f9a260616fefa4", "", ""),
}
# stable key, type, family, exact source node
MODELS = [
    ("pine_a", "tree", "conifer", "PineTrees", "PineTree_1"),
    ("pine_b", "tree", "conifer", "PineTrees", "PineTree_2"),
    ("pine_sapling", "tree", "conifer", "PineTrees", "PineTree_3"),
    ("pine_sparse", "tree", "conifer", "PineTrees", "PineTree_5"),
    ("birch_a", "tree", "birch", "BirchTrees", "BirchTree_4"),
    ("birch_b", "tree", "birch", "BirchTrees", "BirchTree_5"),
    ("bush_a", "shrub", "bush", "Bushes", "Bush"),
    ("bush_flowering", "shrub", "bush", "Bushes", "Bush_Flowers"),
    ("plant_flowering", "groundcover", "grass", "Bushes", "Plant_1"),
    ("grass_a", "groundcover", "grass", "Grass", "Grass_Large_Extruded"),
    ("grass_sparse", "groundcover", "grass", "Grass", "Grass_Small"),
    ("moss_patch_a", "groundcover", "moss", "Grass", "Grass_Small"),
    ("stone_a", "rock", "stone", "Rocks", "Rock_1"),
    ("stone_b", "rock", "stone", "Rocks", "Rock_2"),
    ("stone_tall", "rock", "stone", "Rocks", "Rock_4"),
    ("stone_cluster", "rock", "stone", "Rocks", "Rock_5"),
]
CUTOFF = 0.45
COLOR_LINEAR = [x/255/12.92 if x/255 <= .04045 else ((x/255+.055)/1.055)**2.4 for x in range(256)]

def sha(data):
    return hashlib.sha256(data).hexdigest()

def verified(path, source):
    data = path.read_bytes()
    if sha(data) != SOURCE[source][0]:
        raise ValueError(f"{path}: publisher checksum mismatch")
    return data

def split_glb(b):
    magic, version, length, n, typ = struct.unpack_from("<5I", b)
    assert magic == 0x46546c67 and version == 2 and length == len(b) and typ == 0x4e4f534a
    j = json.loads(b[20:20+n])
    bin_len, bin_typ = struct.unpack_from("<2I", b, 20+n)
    assert bin_typ == 0x004e4942
    return j, b[28+n:28+n+bin_len]

def png_decode(data):
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    i, chunks, meta = 8, [], None
    while i < len(data):
        size, typ = struct.unpack_from(">I4s", data, i)
        chunk = data[i+8:i+8+size]
        assert zlib.crc32(typ+chunk) == struct.unpack_from(">I",data,i+8+size)[0]
        if typ == b'IHDR': meta = struct.unpack(">2I5B",chunk)
        if typ == b'IDAT': chunks.append(chunk)
        i += size+12
    w,h,bits,ct,comp,filt,interlace = meta
    assert bits in (8,16) and comp == filt == interlace == 0 and ct in (0,2,4,6)
    channels = {0:1,2:3,4:2,6:4}[ct]
    step = bits//8
    stride = channels*step
    row_size = w*stride
    raw = zlib.decompress(b''.join(chunks))
    out = bytearray(w*h*4)
    prev = bytearray(row_size)
    for y in range(h):
        filter_kind = raw[y*(row_size+1)]
        row = bytearray(raw[y*(row_size+1)+1:(y+1)*(row_size+1)])
        for k in range(row_size):
            a = row[k-stride] if k >= stride else 0
            b = prev[k]
            c = prev[k-stride] if k >= stride else 0
            if filter_kind == 1: q = a
            elif filter_kind == 2: q = b
            elif filter_kind == 3: q = (a+b)//2
            elif filter_kind == 4:
                p = a+b-c
                pa,pb,pc = abs(p-a),abs(p-b),abs(p-c)
                q = a if pa <= pb and pa <= pc else b if pb <= pc else c
            else:
                assert filter_kind == 0
                q = 0
            row[k] = (row[k]+q)&255
        prev = row
        for x in range(w):
            p = row[x*stride:(x+1)*stride:step]
            v = (p[0],p[0],p[0],255) if ct == 0 else (p[0],p[1],p[2],255) if ct == 2 else (p[0],p[0],p[0],p[1]) if ct == 4 else p
            out[(y*w+x)*4:(y*w+x+1)*4] = bytes(v)
    return w,h,bytes(out)

def png_write(w,h,rgba):
    def ch(t,d): return struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d))
    return (b"\x89PNG\r\n\x1a\n"+ch(b"IHDR",struct.pack(">2I5B",w,h,8,6,0,0,0))
            +ch(b"IDAT",zlib.compress(b''.join(b'\0'+rgba[y*w*4:(y+1)*w*4] for y in range(h)),9))
            +ch(b"IEND",b""))

def srgb(x):
    x = max(0,min(1,x))
    return round(255*(12.92*x if x <= .0031308 else 1.055*x**(1/2.4)-.055))

def unit(v):
    l = math.sqrt(sum(x*x for x in v))
    return tuple(x/l for x in v) if l > 1e-10 else (0.,0.,1.)

def coverage(data):
    return sum(a >= round(CUTOFF*255) for a in data[3::4])/(len(data)//4)

def preserve_coverage(data,target):
    # Match the cutoff area as closely as one discrete texel allows. Only alpha
    # changes; premultiplied filtering prevents dark fringe from transparent RGB.
    hist = [0]*256
    for a in data[3::4]: hist[a] += 1
    n = len(data)//4
    best, cost, count = 115, float("inf"), 0
    for k in range(255,0,-1):
        count += hist[k]
        error = abs(count/n-target) + abs(k-115)*1e-9
        if error < cost: cost,best = error,k
    scale = min(4,max(.25,115/best))
    for k in range(3,len(data),4):
        data[k] = min(255,round(data[k]*scale))
    return bytes(data)

def half(w,h,rgba,mode,cov=None):
    nw,nh = max(1,w//2),max(1,h//2)
    dst = bytearray(nw*nh*4)
    for y in range(nh):
        for x in range(nw):
            coords = [((min(h-1,y*2+dy)*w)+min(w-1,x*2+dx))*4 for dy in (0,1) for dx in (0,1)]
            a = tuple(rgba[k+3] for k in coords)
            if mode == "normal":
                n = unit(tuple(sum(rgba[k+c]/127.5-1 for k in coords) for c in range(3)))
                val = [round((v+1)*127.5) for v in n]
            elif mode in ("color","mask"):
                # sRGB gamma-aware box filter; alpha is linear and premultiplied.
                weights = a if sum(a) else (1,1,1,1)
                val = [srgb(sum(COLOR_LINEAR[rgba[k+c]]*u for k,u in zip(coords,weights))/sum(weights)) for c in range(3)]
            else:
                val = [round(sum(rgba[k+c] for k in coords)/4) for c in range(3)]
            k = (y*nw+x)*4
            dst[k:k+4] = bytes((*val,round(sum(a)/4)))
    return nw,nh,preserve_coverage(dst,cov) if cov is not None else bytes(dst)

def ktx2(levels,srgb_flag):
    # VK_FORMAT_R8G8B8A8_[SRGB|UNORM]; per-level lossless Zstandard.
    # KHR_DF basic descriptor, U8 normalized samples, alpha linear.
    desc = struct.pack("<IHH4B4B8B",0,2,88,1,1,2 if srgb_flag else 1,0,0,0,0,0,4,0,0,0,0,0,0,0)
    desc += b''.join(struct.pack("<HBB4BII",8*i,7,(0x1f if srgb_flag else 15) if i == 3 else i,0,0,0,0,0,255) for i in range(4))
    dfd = struct.pack("<I",len(desc)+4)+desc
    count = len(levels)
    offset = 80+24*count
    encoded = [zstd.compress(data,level=5) for _,_,data in levels]
    body = bytearray(dfd)
    index = [None]*count
    for i in reversed(range(count)):
        pad = (-(offset+len(body)))%8
        body.extend(b'\0'*pad)
        index[i] = (offset+len(body),len(encoded[i]),len(levels[i][2]))
        body.extend(encoded[i])
    w,h,_ = levels[0]
    header = b"\xabKTX 20\xbb\r\n\x1a\n"+struct.pack("<13I2Q",43 if srgb_flag else 37,1,w,h,0,0,1,count,2,offset,len(dfd),0,0,0,0)
    assert len(header) == 80
    result = header+b''.join(struct.pack("<3Q",*row) for row in index)+body
    for idx,(_,_,raw) in zip(index,levels):
        start,length,uncompressed = idx
        assert uncompressed == len(raw) and zstd.decompress(result[start:start+length]) == raw
    return result

def texture(out, name, original, source, member, mode, size, portable, ice_kind=None):
    w,h,data = png_decode(original)
    # The published CC0 pine/birch/bush atlas uses yellow/neon-green
    # foliage (almost no blue). Preserve its authored luminance pattern and
    # alpha, but bring the chroma into the project's muted cool nature palette.
    foliage_palette = {
        "pinetree_leaves": ((171,173,66),(91,125,107)),
        "birchtree_leaves": ((231,198,0),(119,151,108)),
        "bush_leaves": ((124,205,0),(105,141,96)),
    }
    if name in foliage_palette:
        mean, target = foliage_palette[name]
        ref = (54*mean[0]+183*mean[1]+19*mean[2])/256
        d=bytearray(data)
        for k in range(0,len(d),4):
            light=(54*d[k]+183*d[k+1]+19*d[k+2])/256-ref
            for c in range(3):
                d[k+c]=round(max(0,min(255,target[c]+.68*light+.10*(d[k+c]-mean[c]))))
        data=bytes(d)
    if ice_kind == "color":
        # Cool, pale ice palette retains scanned luminance/texture, suppresses
        # the source lake's green cast. This is a material test, not climate.
        d=bytearray(data)
        for k in range(0,len(d),4):
            y=(54*d[k]+183*d[k+1]+19*d[k+2])/256
            detail=(y-128)*.46
            d[k:k+4]=bytes((round(max(0,min(255,120+detail))),round(max(0,min(255,156+detail))),round(max(0,min(255,184+detail))),255))
        data=bytes(d)
    if ice_kind == "roughness":
        data=b''.join(bytes((255,a,0,255)) for a in data[::4])
    if mode == "normal":
        # Some scanned source vectors are shorter than unit length at full
        # resolution. Renormalize the base as well as each filtered mip.
        d=bytearray(data)
        for k in range(0,len(d),4):
            normal=unit(tuple(d[k+c]/127.5-1 for c in range(3)))
            d[k:k+4]=bytes((*[round((v+1)*127.5) for v in normal],255))
        data=bytes(d)
    cov = coverage(data) if mode == "mask" else None
    while max(w,h)>size:
        w,h,data=half(w,h,data,mode,cov)
    levels=[(w,h,data)]
    while w>1 or h>1:
        w,h,data=half(w,h,data,mode,cov)
        levels.append((w,h,data))
    srgb_flag=mode in ("color","mask")
    path=out.with_name(name+(".png" if portable else ".ktx2"))
    path.parent.mkdir(parents=True,exist_ok=True)
    b=png_write(*levels[0]) if portable else ktx2(levels,srgb_flag)
    path.write_bytes(b)
    item=dict(path=path.as_posix(),source_id=source,source_member=member,source_sha256=sha(original),sha256=sha(b),role=mode,
              color_space="srgb" if srgb_flag else "linear",width=levels[0][0],height=levels[0][1],
              mip_levels=1 if portable else len(levels),gpu_rgba8_bytes=sum(len(r) for _,_,r in levels[:1] if portable) if portable else sum(len(r) for _,_,r in levels))
    if cov is not None:
        item.update(alpha_cutoff=CUTOFF,alpha_coverage=round(cov,5),mip_coverage=[round(coverage(d),5) for _,_,d in levels])
    return path.name,item

def accessor(j,b,i):
    a=j["accessors"][i]; v=j["bufferViews"][a["bufferView"]]
    n={"SCALAR":1,"VEC2":2,"VEC3":3,"VEC4":4}[a["type"]]
    fmt="<"+{5121:"B",5123:"H",5125:"I",5126:"f"}[a["componentType"]]*n
    s=v.get("byteStride",struct.calcsize(fmt))
    start=v.get("byteOffset",0)+a.get("byteOffset",0)
    return [struct.unpack_from(fmt,b,start+k*s) for k in range(a["count"])]

def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def rotate(v,q):
    xyz=q[:3]
    t=tuple(2*x for x in cross(xyz,v))
    return tuple(a+q[3]*b+c for a,b,c in zip(v,t,cross(xyz,t)))

def tangents(p,n,uv,ids):
    acc=[[0.,0.,0.] for _ in p]; bit=[[0.,0.,0.] for _ in p]
    for i,j,k in zip(ids[::3],ids[1::3],ids[2::3]):
        e,f=sub(p[j],p[i]),sub(p[k],p[i])
        a,b=sub(uv[j],uv[i]),sub(uv[k],uv[i])
        d=a[0]*b[1]-a[1]*b[0]
        if abs(d)<1e-12: continue
        t=tuple((u*b[1]-v*a[1])/d for u,v in zip(e,f))
        bt=tuple((v*a[0]-u*b[0])/d for u,v in zip(e,f))
        for idx in (i,j,k):
            for c in range(3): acc[idx][c]+=t[c]; bit[idx][c]+=bt[c]
    result=[]
    for normal,t,bt in zip(n,acc,bit):
        t=sub(t,tuple(x*dot(normal,t) for x in normal))
        if dot(t,t)<1e-15:
            t=cross(normal,(1,0,0) if abs(normal[0])<.9 else (0,1,0))
        t=unit(t)
        result.append((*t,-1. if dot(cross(normal,t),bt)<0 else 1.))
    return result

def build_model(j,b,key,node_name,textures):
    src=next(n for n in j["nodes"] if n.get("name")==node_name)
    scale=src.get("scale",[1,1,1]); q=src.get("rotation",[0,0,0,1])
    assert not src.get("children") and "matrix" not in src and min(scale)>0
    doc={"asset":{"version":"2.0","generator":"Eisplanet CC0 nature importer"},
         "scene":0,"scenes":[{"nodes":[0]}],
         "nodes":[{"name":"Ground","children":[1]},{"name":node_name,"mesh":0}],
         "meshes":[{"name":key,"primitives":[]}],"materials":[],"buffers":[{}],"bufferViews":[],"accessors":[],
         "images":[],"textures":[],"samplers":[{"magFilter":9729,"minFilter":9987,"wrapS":10497,"wrapT":10497}]}
    blob=bytearray()
    def append(rows,fmt,typ,target):
        blob.extend(b'\0'*((-len(blob))%4))
        start=len(blob)
        blob.extend(b''.join(struct.pack("<"+fmt,*row) for row in rows))
        bv=len(doc["bufferViews"]); doc["bufferViews"].append({"buffer":0,"byteOffset":start,"byteLength":len(blob)-start,"target":target})
        a={"bufferView":bv,"componentType":5126 if fmt.endswith("f") else 5125,"count":len(rows),"type":typ}
        if typ=="VEC3" and target==34962 and fmt=="3f":
            a["min"]=[min(r[i] for r in rows) for i in range(3)]
            a["max"]=[max(r[i] for r in rows) for i in range(3)]
        doc["accessors"].append(a)
        return len(doc["accessors"])-1
    def tex(source_texture):
        uri="textures/"+textures[j["textures"][source_texture]["source"]]
        for idx,t in enumerate(doc["images"]):
            if t["uri"]==uri: return idx
        i=len(doc["images"])
        doc["images"].append({"uri":uri})
        doc["textures"].append({"source":i,"sampler":0})
        return i
    material_indices={}
    positions=[]
    tri_count=0
    # Low, uneven patch made by flattening sixteen original CC0 blade clumps, not
    # a species claim. Skip all source object arrangement translations.
    moss = key.startswith("moss")
    replicas=[
        (-.24,-.08,.42,.12,.1),(-.17,-.18,.34,.10,1.2),(-.03,-.21,.35,.10,2.8),
        (.13,-.17,.41,.13,3.8),(.23,-.09,.34,.12,4.7),(-.26,.06,.37,.11,5.6),
        (-.15,-.02,.45,.16,2.1),(-.03,-.06,.48,.15,.8),(.10,-.04,.47,.14,4.3),
        (.24,.04,.39,.11,1.5),(-.20,.14,.42,.10,2.6),(-.07,.08,.51,.17,3.1),
        (.06,.10,.46,.15,.5),(.18,.15,.40,.12,5.1),(-.07,.21,.29,.09,1.1),
        (.06,.23,.30,.09,3.4),
    ] if moss else [(0,0,1,1,0)]
    for primitive in j["meshes"][src["mesh"]]["primitives"]:
        attributes=primitive["attributes"]
        p0=[rotate(tuple(x*s for x,s in zip(v,scale)),q) for v in accessor(j,b,attributes["POSITION"])]
        n0=[unit(rotate(tuple(x/s for x,s in zip(v,scale)),q)) for v in accessor(j,b,attributes["NORMAL"])]
        uv0=accessor(j,b,attributes["TEXCOORD_0"])
        original_ids=[v[0] for v in accessor(j,b,primitive["indices"])]
        p,n,uv,ids=[],[],[],[]
        for dx,dz,sxz,sy,yaw in replicas:
            sn,cs=math.sin(yaw),math.cos(yaw)
            ids.extend(len(p)+i for i in original_ids)
            for x,y,z in p0: p.append((sxz*(cs*x+sn*z)+dx,y*sy,sxz*(-sn*x+cs*z)+dz))
            for x,y,z in n0: n.append(unit(((cs*x+sn*z)/sxz,y/sy,(-sn*x+cs*z)/sxz)))
            uv.extend(uv0)
        positions.extend(p)
        tri_count+=len(ids)//3
        oldmat=primitive["material"]
        if oldmat not in material_indices:
            m=j["materials"][oldmat]
            name=m["name"]; mask=m["alphaMode"]=="BLEND"
            tint = (.48,.67,.49) if moss else (.74,.86,.77) if ("Leaves" in name or name=="Grass") else (.90,.91,.94) if name=="Rock" else (.88,.9,.93)
            pbr=m["pbrMetallicRoughness"]
            mat={"name":name+" / matte cool palette","pbrMetallicRoughness":{"baseColorTexture":{"index":tex(pbr["baseColorTexture"]["index"])},
                   "baseColorFactor":[*tint,1.],"metallicFactor":0.,"roughnessFactor":.91},"alphaMode":"MASK" if mask else "OPAQUE"}
            if mask:
                mat.update(alphaCutoff=CUTOFF,doubleSided=True)
            elif name=="Grass": mat["doubleSided"]=True
            if "normalTexture" in m:
                mat["normalTexture"]={"index":tex(m["normalTexture"]["index"])}
            material_indices[oldmat]=len(doc["materials"]); doc["materials"].append(mat)
        att={"POSITION":append(p,"3f","VEC3",34962),"NORMAL":append(n,"3f","VEC3",34962),"TEXCOORD_0":append(uv,"2f","VEC2",34962)}
        if "normalTexture" in j["materials"][oldmat]:
            att["TANGENT"]=append(tangents(p,n,uv,ids),"4f","VEC4",34962)
        doc["meshes"][0]["primitives"].append({"attributes":att,"indices":append([(i,) for i in ids],"I","SCALAR",34963),"material":material_indices[oldmat],"mode":4})
    doc["buffers"][0]["byteLength"]=len(blob)
    json_bytes=json.dumps(doc,separators=(",",":"),ensure_ascii=True).encode()
    json_bytes+=b" "*((-len(json_bytes))%4)
    blob.extend(b"\0"*((-len(blob))%4))
    model=struct.pack("<5I",0x46546c67,2,28+len(json_bytes)+len(blob),len(json_bytes),0x4e4f534a)+json_bytes+struct.pack("<2I",len(blob),0x004e4942)+blob
    lo=[min(p[i] for p in positions) for i in range(3)]
    hi=[max(p[i] for p in positions) for i in range(3)]
    return model,tri_count,lo,hi,max(math.hypot(p[0],p[2]) for p in positions)

def quote(v):
    if isinstance(v,str):return json.dumps(v,ensure_ascii=True)
    if isinstance(v,list):return "["+", ".join(quote(x) for x in v)+"]"
    return repr(v)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources",required=True,type=Path)
    parser.add_argument("--output",type=Path,default=Path(__file__).resolve().parents[2]/"assets"/"nature")
    parser.add_argument("--portable",action="store_true")
    args=parser.parse_args()
    default_out=Path(__file__).resolve().parents[2]/"assets"/"nature"
    assert not args.portable or args.output.resolve()!=default_out.resolve(), "Use a separate output for portable PNG GLBs."
    out=args.output.resolve()
    out.mkdir(parents=True,exist_ok=True)
    models,texture_items,sources=[],[],[]
    def relative(item):
        item["path"]="nature/"+Path(item["path"]).relative_to(out).as_posix()
        return item
    for source,(digest,page,asset) in SOURCE.items():
        ice=not asset
        name=source+(".zip" if ice else ".glb")
        data=verified(args.sources/name,source)
        sources.append(dict(id=source,creator="ambientCG" if ice else "Quaternius",license="CC0-1.0",release="Ice 002 / 2018-09-05" if ice else "Ultimate Stylized Nature / May 2022",
            page="https://ambientcg.com/view?id=Ice002" if ice else "https://poly.pizza/m/"+page,
            download="https://ambientcg.com/get?file=Ice002_1K-PNG.zip" if ice else "https://static.poly.pizza/"+asset+".glb",
            license_evidence="https://docs.ambientcg.com/license/" if ice else "https://quaternius.com/packs/ultimatestylizednature.html",
            source_file=name,source_bytes=len(data),sha256=digest))
        if ice:
            with zipfile.ZipFile(args.sources/name) as z:
                for kind,member,mode,size in [("color","Color","color",512),("normal","NormalGL","normal",1024),("metallic_roughness","Roughness","linear",512)]:
                    member=f"Ice002_1K-PNG_{member}.png"
                    _,item=texture(out/"textures"/"unused",f"ice_{kind}",z.read(member),source,member,mode,size,args.portable,ice_kind="roughness" if kind=="metallic_roughness" else kind)
                    texture_items.append(relative(item))
                    print(item["path"],item["width"],item["mip_levels"],flush=True)
            continue
        j,b=split_glb(data)
        names={}
        for idx,img in enumerate(j["images"]):
            name=img["name"]
            v=j["bufferViews"][img["bufferView"]]
            original=b[v.get("byteOffset",0):v.get("byteOffset",0)+v["byteLength"]]
            mode="normal" if "_Normal" in name else "mask" if ("Leaves" in name or "Flowers" in name) else "color"
            size=1024 if ("Tree_Leaves" in name or name=="Rocks.png") else 512
            filename,item=texture(out/"models"/"textures"/"unused",Path(name).stem.lower(),original,source,name,mode,size,args.portable)
            names[idx]=filename
            texture_items.append(relative(item))
            print(item["path"],item["width"],item["mip_levels"],flush=True)
        for key,kind,family,s,n in MODELS:
            if source!=s:continue
            model,tri,lo,hi,r=build_model(j,b,key,n,names)
            path=out/"models"/(key+".glb")
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(model)
            row=relative(dict(key=key,kind=kind,family=family,path=path.as_posix(),ground_anchor="Ground",height_m=round(hi[1],4),footprint_radius_m=round(r,4),min_y_m=round(lo[1],4),
                bounds_min_m=[round(x,4) for x in lo],bounds_max_m=[round(x,4) for x in hi],triangles=tri,source_id=s,source_node=n,sha256=sha(model)))
            if key.startswith("moss"): row["adaptation"]="Sixteen flattened and rotated source Grass_Small clumps; stylized moss-like groundcover."
            models.append(row)
            print(row["key"],tri,row["height_m"],row["footprint_radius_m"],flush=True)
    # Stable manifest independent of staging path and source directory.
    header='# E92 Nature: visual assets only, placement/density belongs to game systems.\nschema_version = 1\ntexture_pipeline = '+quote("portable PNG" if args.portable else "RGBA8 KTX2 Zstandard full mip chains / Bevy 0.20.1")+'\n'
    header+='unique_texture_gpu_bytes = '+str(sum(t["gpu_rgba8_bytes"] for t in texture_items))+'\n'
    for title,items in [("sources",sources),("models",models),("textures",texture_items)]:
        for item in items:
            header+="\n[["+title+"]]\n"+"\n".join(f"{k} = {quote(v)}" for k,v in item.items())+"\n"
    (out/"manifest.toml").write_text(header,encoding="utf-8",newline="\n")
    # E107 original forms are part of the one canonical nature manifest.
    from biome_models import append_originals
    append_originals(out)
    print("Imported",len(models),"models,",len(texture_items),"distinct textures;",sum(t["gpu_rgba8_bytes"] for t in texture_items),"RGBA8 GPU bytes",flush=True)

if __name__=="__main__":
    main()
