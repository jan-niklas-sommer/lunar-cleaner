"""Derive smaller REAL visual LODs from the accepted hero GLBs.

The hierarchy, positions, animations and collider witnesses are copied exactly;
only visual decoration and axis-aligned bevel tessellation are reduced. The hero
GLBs are never modified. The production registry remains unchanged.
"""
from pathlib import Path
import copy, json, struct, hashlib, math, zlib
import verify as v

HERE=v.HERE

def omit(name,lod):
    if name.startswith("COL_"):return False
    if "flange bolt" in name or "Hatch hinge cap" in name:return True
    if "Vent rib" in name:
        last=int(name.rsplit(".",1)[-1])
        return lod==2 or last%2==1
    if lod==2:
        if "Weather seam" in name and name.endswith(".0"):return True
        if "badge storage cell" in name and not name.endswith("1"):return True
        if "machine icon eye" in name:return True
    return False

def simple(name,lod):
    if name.startswith("COL_"):return False
    # Keep chamfered silhouettes of the roof cassettes at middle distance.
    # Nearer LOD also retains rolled slat edges and sign caps.
    if lod==1 and any(x in name for x in ("Insulated roof cassette","Continuous insulated","nested door section",
                      "upper weather hood","fascia badge plate","main support","weather cover","cast foot")):
        return False
    # A true 12-triangle box for each selected rigid axis-aligned bevelled piece;
    # small profile loss at farther distance, unchanged local/geometric bounds.
    return True

def derive(path,lod):
    old,b=v.load(path); d=copy.deepcopy(old)
    d["asset"]["generator"]=f"Eisplanet Cozy hangar source LOD {lod}"
    d["meshes"]=[];d["accessors"]=[];d["bufferViews"]=[]
    out=bytearray();mapped={}
    def pack(data,meta,target=None):
        while len(out)%4:out.append(0)
        vi=len(d["bufferViews"]); view={"buffer":0,"byteOffset":len(out),"byteLength":len(data)}
        if target is not None:view["target"]=target
        d["bufferViews"].append(view);out.extend(data)
        a=copy.deepcopy(meta);a.pop("byteOffset",None);a["bufferView"]=vi
        i=len(d["accessors"]);d["accessors"].append(a);return i
    def oldacc(i):
        if i not in mapped:
            a=old["accessors"][i];vw=old["bufferViews"][a["bufferView"]]
            assert a.get("byteOffset",0)==0 and "byteStride" not in vw
            offset=vw.get("byteOffset",0)
            mapped[i]=pack(b[offset:offset+vw["byteLength"]],a,vw.get("target"))
        return mapped[i]
    def typed_float3(rs):
        return pack(struct.pack("<"+"f"*(len(rs)*3),*(x for t in rs for x in t)),
                    {"componentType":5126,"type":"VEC3","count":len(rs),
                     "min":[min(p[i] for p in rs) for i in range(3)],
                     "max":[max(p[i] for p in rs) for i in range(3)]},34962)
    def typed_indices(rs):
        return pack(struct.pack("<"+"I"*len(rs),*rs),
                    {"componentType":5125,"type":"SCALAR","count":len(rs)},34963)
    def boxprim(p):
        pts=v.accessor(old,b,p["attributes"]["POSITION"])
        lo,hi=v.bounds(pts); corners=[(x,y,z) for x in (lo[0],hi[0]) for z in (lo[2],hi[2]) for y in (lo[1],hi[1])]
        quads=((0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3))
        center=tuple((a+c)*.5 for a,c in zip(lo,hi))
        vertices=[]; normals=[]; indices=[]
        for q in quads:
            f=[corners[i] for i in q]
            n=v.ma.cross(v.ma.sub(f[1],f[0]),v.ma.sub(f[2],f[0]))
            mid=v.ma.mul(v.ma.add(f[0],f[2]),.5)
            if v.ma.dot(n,v.ma.sub(mid,center))<0:
                f=f[::-1];n=v.ma.mul(n,-1)
            normal=v.ma.unit(n); k=len(vertices)
            vertices.extend(f);normals.extend([normal]*4);indices.extend((k,k+1,k+2,k,k+2,k+3))
        return {"attributes":{"POSITION":typed_float3(vertices),"NORMAL":typed_float3(normals)},
                "indices":typed_indices(indices),"material":p["material"]}
    removed=[];reduced=[]
    for n in d["nodes"]:
        if "mesh" not in n:continue
        name=n["name"];src=old["meshes"][n["mesh"]]
        if omit(name,lod):
            n.pop("mesh");removed.append(name);continue
        m=copy.deepcopy(src);prims=[]
        for p in src["primitives"]:
            if simple(name,lod):new=boxprim(p);reduced.append(name)
            else:
                new=copy.deepcopy(p)
                new["attributes"]={k:oldacc(i) for k,i in p["attributes"].items()}
                new["indices"]=oldacc(p["indices"])
            prims.append(new)
        m["primitives"]=prims;n["mesh"]=len(d["meshes"]);d["meshes"].append(m)
    for anim in d["animations"]:
        for sp in anim["samplers"]:
            sp["input"]=oldacc(sp["input"]);sp["output"]=oldacc(sp["output"])
    d["buffers"]=[{"byteLength":len(out)}]
    js=json.dumps(d,separators=(",",":"),ensure_ascii=True).encode()
    js+=b" "*((-len(js))%4);data=bytes(out)+b"\0"*((-len(out))%4)
    dst=path.with_name(path.stem+f"_lod{lod}.glb")
    dst.write_bytes(struct.pack("<4sII",b"glTF",2,12+8+len(js)+8+len(data))
                    +struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(data),b"BIN\0")+data)
    # Check every hierarchy/transform/animation target is unchanged (mesh descriptor
    # indices are remapped; omitted decorative mesh nodes retain their local frame).
    dd,bb=v.load(dst)
    def without_mesh(nd):return {k:x for k,x in nd.items() if k!="mesh"}
    assert list(map(without_mesh,dd["nodes"]))==list(map(without_mesh,old["nodes"]))
    assert dd["scenes"]==old["scenes"]
    for a,c in zip(old["animations"],dd["animations"]):
        assert a["channels"]==c["channels"]
        for x,y in zip(a["samplers"],c["samplers"]):
            assert [v.accessor(old,b,x[k]) for k in ("input","output")]==[v.accessor(dd,bb,y[k]) for k in ("input","output")]
    return dst,removed,reduced

def compare_png(paths,out):
    # These are actual RGB8 filter-0 images emitted by the shared CPU renderer.
    rows=[];dims=[]
    for p in paths:
        raw=p.read_bytes();cursor=8; chunks=[]
        while cursor<len(raw):
            n,kind=struct.unpack_from(">I4s",raw,cursor); data=raw[cursor+8:cursor+8+n]
            if kind==b"IHDR":
                w,h,depth,color,*_=struct.unpack(">IIBBBBB",data)
                assert depth==8 and color==2;dims.append((w,h))
            if kind==b"IDAT":chunks.append(data)
            cursor+=12+n
        pix=zlib.decompress(b"".join(chunks));stride=1+w*3
        assert len(pix)==h*stride and all(pix[i*stride]==0 for i in range(h))
        rows.append([pix[i*stride+1:(i+1)*stride] for i in range(h)])
    assert len(set(dims))==1
    w,h=dims[0]; width=w*len(paths)
    def chunk(name,data):return struct.pack(">I",len(data))+name+data+struct.pack(">I",zlib.crc32(name+data)&0xffffffff)
    payload=b"".join(bytes([0])+b"".join(r[i] for r in rows) for i in range(h))
    out.write_bytes(bytes.fromhex("89504e470d0a1a0a")+chunk(b"IHDR",struct.pack(">IIBBBBB",width,h,8,2,0,0,0))
                    +chunk(b"IDAT",zlib.compress(payload,8))+chunk(b"IEND",b""))

if __name__=="__main__":
    report={}
    heroes=json.loads((HERE/"manifest.json").read_text())
    for a in v.LAYOUTS:
        path=HERE/Path(a["asset_path"]).name; hero=heroes[path.stem]
        original=hashlib.sha256(path.read_bytes()).hexdigest();assert original==hero["hash"]
        last=hero["triangle_count"]
        for lod in (1,2):
            new,removed,reduced=derive(path,lod)
            rec=v.verify(new,a)
            assert rec["triangle_count"]<last
            last=rec["triangle_count"]
            rec.update(source_hero_hash=original,lod=lod,removed_visual_mesh_count=len(removed),
                       retessellated_visual_mesh_count=len(reduced),triangle_ratio=last/hero["triangle_count"])
            report[new.stem]=rec
            print(new.stem,rec["triangle_count"],rec["size_bytes"],"passed exact checks",flush=True)
            v.render(new,0.,(.95,.50,1.9),HERE/"review"/(new.stem+"_overview.png"))
            v.render(new,1.,(.70,.13,1.9),HERE/"review"/(new.stem+"_doors_closed.png"))
        assert hashlib.sha256(path.read_bytes()).hexdigest()==original
        overview=[HERE/"review"/(path.stem+suffix+"_overview.png") for suffix in ("","_lod1","_lod2")]
        compare_png(overview,HERE/"review"/(path.stem+"_lod_compare.png"))
    (HERE/"lod_manifest.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
