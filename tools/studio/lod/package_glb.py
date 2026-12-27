"""Lossless GLB repack: reduce explicit primitive attributes, preserve material payloads."""
import copy,hashlib,json,struct
from pathlib import Path
from urllib.parse import unquote,urlsplit

def primitive_accessors(d):
    refs=[]
    for mesh in d["meshes"]:
        for pr in mesh["primitives"]:
            for name in pr["attributes"]:refs.append((pr["attributes"],name))
            if "indices" in pr:refs.append((pr,"indices"))
            for t in pr.get("targets",[]):
                for name in t:refs.append((t,name))
    for anim in d.get("animations",[]):
        for s in anim["samplers"]:
            for k in ("input","output"):refs.append((s,k))
    for skin in d.get("skins",[]):
        if "inverseBindMatrices" in skin:refs.append((skin,"inverseBindMatrices"))
    for n in d["nodes"]:
        for key in n.get("extensions",{}).get("EXT_mesh_gpu_instancing",{}).get("attributes",{}):
            refs.append((n["extensions"]["EXT_mesh_gpu_instancing"]["attributes"],key))
    return refs

def align(a):a.extend(b"\0"*((-len(a))%4))

def append_accessor(d,b,rows,kind,typ):
    align(b);start=len(b)
    fmt="<"+("f"*len(rows[0]) if kind==5126 else "H" if kind==5123 else "I")
    data=b"".join(struct.pack(fmt,*r) for r in rows);b.extend(data)
    vid=len(d["bufferViews"]);d["bufferViews"].append({"buffer":0,"byteOffset":start,"byteLength":len(data),"target":34963 if typ=="SCALAR" else 34962})
    info={"bufferView":vid,"componentType":kind,"count":len(rows),"type":typ}
    if typ=="VEC3":
        info["min"]=[min(r[i] for r in rows) for i in range(3)]
        info["max"]=[max(r[i] for r in rows) for i in range(3)]
    d["accessors"].append(info);return len(d["accessors"])-1

def install_primitive(d,b,mesh,pid,part):
    p=d["meshes"][mesh]["primitives"][pid]
    used=sorted(set(part["ids"]));mapping={k:i for i,k in enumerate(used)}
    attrs={}
    for semantic,key,typ in (("POSITION","pos","VEC3"),("NORMAL","normal","VEC3"),("TEXCOORD_0","uv","VEC2"),("TANGENT","tangent","VEC4")):
        if key in part:attrs[semantic]=append_accessor(d,b,[part[key][i] for i in used],5126,typ)
    p["attributes"]=attrs
    p["indices"]=append_accessor(d,b,[(mapping[i],) for i in part["ids"]],5123 if len(used)<=65536 else 5125,"SCALAR")

def compact(doc,bin_data):
    d=copy.deepcopy(doc);refs=primitive_accessors(d)
    ids=sorted({obj[k] for obj,k in refs});remap={old:i for i,old in enumerate(ids)}
    for obj,k in refs:obj[k]=remap[obj[k]]
    d["accessors"]=[d["accessors"][i] for i in ids];vr=[]
    for a in d["accessors"]:
        if "bufferView" in a:vr.append((a,"bufferView"))
        if "sparse" in a:
            for k in ("indices","values"):vr.append((a["sparse"][k],"bufferView"))
    for img in d.get("images",[]):
        if "bufferView" in img:vr.append((img,"bufferView"))
    vs=sorted({x[k] for x,k in vr});remap={old:i for i,old in enumerate(vs)}
    for obj,k in vr:obj[k]=remap[obj[k]]
    buf=bytearray();views=[]
    for i in vs:
        v=d["bufferViews"][i];off=v.get("byteOffset",0);n=v["byteLength"]
        if v.get("buffer",0)!=0 or off<0 or off+n>len(bin_data) or v.get("extensions"):raise ValueError("Unsupported or damaged buffer view")
        align(buf);start=len(buf);buf.extend(bin_data[off:off+n]);v["byteOffset"]=start;views.append(v)
    align(buf);d["bufferViews"]=views;d["buffers"]=[{"byteLength":len(buf)}]
    return d,bytes(buf)

def write_glb(path,d,b):
    js=json.dumps(d,separators=(",",":"),allow_nan=False).encode("utf-8")
    js+=b" "*((-len(js))%4); b=bytes(b)+b"\x00"*((-len(b))%4)
    content=struct.pack("<I4s",len(js),b"JSON")+js+struct.pack("<I4s",len(b),b"BIN\x00")+b
    with path.open("xb") as f:f.write(struct.pack("<4sII",b"glTF",2,12+len(content))+content)

def package_textures(d,source,asset_root,shared):
    """Reuse exact texture bytes, including original KTX2 mip chains."""
    shared.mkdir(exist_ok=True);records={}
    for im in d.get("images",[]):
        if "uri" not in im:continue
        uri=im["uri"];parsed=urlsplit(uri);rel=Path(unquote(parsed.path))
        if parsed.scheme or parsed.netloc or rel.is_absolute() or "\\" in uri:raise ValueError("Nonlocal image URI")
        src=(source.parent/rel).resolve(strict=True)
        if not src.is_relative_to(asset_root):raise ValueError("Texture outside source root")
        b=src.read_bytes();sha=hashlib.sha256(b).hexdigest();dest=shared/(sha+src.suffix.lower())
        if dest.exists():
            if dest.read_bytes()!=b:raise ValueError("Hash conflict")
        else:dest.write_bytes(b)
        im["uri"]="../textures/"+dest.name
        records[uri]={"shared":dest.name,"sha256":sha,"bytes":len(b)}
    return records

def mesh_bytes(d):
    ids=set()
    for mesh in d["meshes"]:
        for p in mesh["primitives"]:
            ids.update(p["attributes"].values())
            if "indices" in p:ids.add(p["indices"])
    views={d["accessors"][i]["bufferView"] for i in ids if "bufferView" in d["accessors"][i]}
    return sum(d["bufferViews"][i]["byteLength"] for i in views)