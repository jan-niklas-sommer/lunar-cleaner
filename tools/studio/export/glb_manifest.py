"""Read the actual exported GLB to build a stable studio interchange manifest."""
import hashlib
import json
import math
import struct
from pathlib import Path
from urllib.parse import urlsplit, unquote

IDENT = (1.,0.,0.,0., 0.,1.,0.,0., 0.,0.,1.,0., 0.,0.,0.,1.)


def digest(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def read_glb(path, allow_external=False):
    raw = Path(path).read_bytes()
    if len(raw)<20 or struct.unpack_from("<4sII",raw)!=(b"glTF",2,len(raw)):
        raise ValueError(f"Not a complete GLB 2.0: {path}")
    chunks={}
    offset=12
    while offset<len(raw):
        if offset+8>len(raw):
            raise ValueError("Truncated GLB chunk")
        length,kind=struct.unpack_from("<I4s",raw,offset)
        offset+=8
        if length%4 or offset+length>len(raw) or kind in chunks:
            raise ValueError(f"Invalid GLB chunk {kind}")
        chunks[kind]=raw[offset:offset+length]
        offset+=length
    doc=json.loads(chunks[b"JSON"])
    if doc["asset"]["version"]!="2.0":
        raise ValueError("Unsupported glTF asset version")
    bin_data=chunks.get(b"BIN\0",b"")
    for buf in doc.get("buffers",[]):
        if "uri" in buf or buf["byteLength"]>len(bin_data):
            raise ValueError("Export must be a self-contained GLB")
    for view in doc.get("bufferViews",[]):
        if view.get("byteOffset",0)+view["byteLength"]>len(bin_data):
            raise ValueError("GLB buffer view outside embedded payload")
    for image in doc.get("images",[]):
        if ("bufferView" not in image or "uri" in image) and not allow_external:
            raise ValueError("Export contains unembedded image")
    return doc,bin_data


def matrix(node):
    if "matrix" in node:
        return tuple(node["matrix"])
    x,y,z,w=node.get("rotation",[0,0,0,1])
    sx,sy,sz=node.get("scale",[1,1,1])
    tx,ty,tz=node.get("translation",[0,0,0])
    return ((1-2*(y*y+z*z))*sx, 2*(x*y+z*w)*sx, 2*(x*z-y*w)*sx,0.,
            2*(x*y-z*w)*sy,(1-2*(x*x+z*z))*sy,2*(y*z+x*w)*sy,0.,
            2*(x*z+y*w)*sz,2*(y*z-x*w)*sz,(1-2*(x*x+y*y))*sz,0.,
            tx,ty,tz,1.)


def mul(a,b):
    return tuple(sum(a[k*4+r]*b[c*4+k] for k in range(4)) for c in range(4) for r in range(4))


def is_anchor(name):
    return bool(name and (name in {"Ground","Camera","Effect","Nozzle","NozzlePivot","Grip_R","Grip_L"}
                         or name.startswith(("Joint_","Seat_","Grip_","ControlGrip_","Mount_","Anchor_"))))


def external_image_path(path, uri):
    parsed=urlsplit(uri)
    if parsed.scheme or parsed.netloc or parsed.query or parsed.fragment:
        raise ValueError(f"Only local image references accepted: {uri}")
    name=Path(unquote(parsed.path))
    if name.is_absolute() or "\\" in uri:
        raise ValueError(f"Expected relative glTF image URI: {uri}")
    return (Path(path).parent / name).resolve(strict=True)


def dependencies(path):
    if Path(path).suffix.lower()!=".glb":
        return {}
    doc,_=read_glb(path,True)
    return {image["uri"]:digest(external_image_path(path,image["uri"])) for image in doc.get("images",[]) if "uri" in image}

def inspect(path, allow_external=False):
    d,b=read_glb(path, allow_external)
    ns=d["nodes"]
    used=set()
    anchors={}
    geometry=0
    def visit(i,parent,world,stack):
        nonlocal geometry
        if i in stack:
            raise ValueError("Cyclic scene hierarchy")
        n=ns[i]
        name=n.get("name",f"node_{i}")
        local=matrix(n)
        world=mul(world,local)
        if not all(math.isfinite(v) for v in (*local,*world)):
            raise ValueError(f"Nonfinite transform on {name}")
        if is_anchor(name):
            if name in anchors:
                raise ValueError(f"Duplicate named contract anchor {name}")
            anchors[name]={"parent":parent,"local_matrix":list(local),"world_matrix":list(world),"node":i,
                           "world_translation":list(world[12:15])}
        if "mesh" in n:
            for p in d["meshes"][n["mesh"]]["primitives"]:
                if p.get("mode",4)!=4:
                    raise ValueError(f"{name}: expected triangle mesh")
                if "material" in p:
                    used.add(p["material"])
                geometry+=d["accessors"][p.get("indices",p["attributes"]["POSITION"])]["count"]//3
        for child in n.get("children",[]):
            visit(child,name,world,stack|{i})
    for i in d["scenes"][d.get("scene",0)]["nodes"]:
        visit(i,None,IDENT,set())
    if not geometry:
        raise ValueError("Empty triangle scene")
    materials=[]
    def tex(info):
        t=d["textures"][info["index"]]
        im=d["images"][t["source"]]
        if "uri" in im and allow_external:
            ext = external_image_path(path, im["uri"])
            sha = digest(ext)
            mime = {"png":"image/png","jpg":"image/jpeg","jpeg":"image/jpeg"}.get(ext.suffix[1:].lower(),"application/octet-stream")
        else:
            view=d["bufferViews"][im["bufferView"]]
            off=view.get("byteOffset",0)
            sha=hashlib.sha256(b[off:off+view["byteLength"]]).hexdigest()
            mime=im["mimeType"]
        return {"image":im.get("name",im.get("uri","")),"mime_type":mime,"sha256":sha,
                "texcoord":info.get("texCoord",0)}
    for index in sorted(used):
        m=d["materials"][index]
        p=m.get("pbrMetallicRoughness",{})
        roles={}
        for owner,role in [(p,"baseColorTexture"),(p,"metallicRoughnessTexture"),(m,"normalTexture"),(m,"occlusionTexture"),(m,"emissiveTexture")]:
            if role in owner:
                roles[role]=tex(owner[role])
        materials.append({"name":m.get("name",f"material_{index}"),"textures":roles,
                          "base_color":p.get("baseColorFactor",[1,1,1,1]),"metallic":p.get("metallicFactor",1.),
                          "roughness":p.get("roughnessFactor",1.), "emissive":m.get("emissiveFactor",[0,0,0]),
                          "alpha_mode":m.get("alphaMode","OPAQUE"),"double_sided":m.get("doubleSided",False)})
    animations=[]
    for a in d.get("animations",[]):
        targets=[{"node":ns[c["target"]["node"]].get("name"),"path":c["target"]["path"]} for c in a["channels"] if "node" in c["target"]]
        durations=[d["accessors"][s["input"]].get("max",[0])[0] for s in a["samplers"]]
        animations.append({"name":a.get("name",""),"channels":targets,"duration_s":max(durations,default=0)})
    return {"gltf_version":"2.0","generator":d["asset"].get("generator"),"triangle_count":geometry,"anchors":anchors,
            "materials":materials,"animations":animations,"image_count":len(d.get("images",[]))}