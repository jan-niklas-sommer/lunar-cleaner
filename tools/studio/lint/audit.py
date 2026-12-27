"""E173: static read-only validation of project models and E167 manifests."""
from collections import Counter,defaultdict
import hashlib
from io import BytesIO
import json
import math
from pathlib import Path
import sys
from urllib.parse import unquote,urlsplit

EXPORT=Path(__file__).resolve().parents[1]/"export"
sys.path.insert(0,str(EXPORT))
from glb_manifest import digest,inspect,read_glb,matrix,mul,IDENT,is_anchor
from accessors import Decoder,index,natural
from ktx2 import decode_ktx2,MAGIC

try:
    from PIL import Image
except ImportError:
    Image=None

TRIM_NAMES=("Vehicle Exterior Trim ","Vehicle Cabin Trim ","Iceworks / ","E151_","E154_")
TEX_ROLES=("baseColorTexture","metallicRoughnessTexture","normalTexture","occlusionTexture","emissiveTexture")
# Geometry authored in metres; these are named attachment contracts, not tuning/physics.
GEAR=("Grip_R","Nozzle","NozzlePivot","Effect")
CAR=("Ground","Seat_Driver","Seat_Helper","Camera","Nozzle","Effect","NozzlePivot","ControlGrip_L","ControlGrip_R")


def role_entries(m):
    p=m.get("pbrMetallicRoughness",{})
    return [(k,o[k]) for o,ks in ((p,TEX_ROLES[:2]),(m,TEX_ROLES[2:])) for k in ks if k in o]


def required_for(relative):
    parts=Path(relative).parts
    if len(parts)>=3 and parts[:2]==('nature','models'):return ('Ground',)
    if len(parts)<3 or parts[0]!="models":
        return ()
    family=parts[1];name=Path(relative).stem
    if family in ("early","heavy"):
        extra=("Grip_L",) if name in {"feuerstock","doppel_unkrautbrenner","flammenwerfer","grosser_flammenwerfer","lava_gun","lavawerfer","plasmagewehr","plasmawerfer"} else ()
        return GEAR+extra
    if family in ("transport","work"):return CAR
    if family in ("terrain","supply"):return ("Ground",)
    if family=="bots":
        return ("Joint_Head","Joint_Hand_L","Joint_Hand_R") if name=="helper" else ("Ground","Nozzle","NozzlePivot","Effect")
    if family=="jetpack":return ("Joint_Nozzle_R","Joint_Nozzle_L")
    if family=="player":
        if name.startswith("hand_"):return ("Grip_"+name[-1].upper(),)
        return ("Joint_Head","Joint_Hand_L","Joint_Hand_R") + (() if name.endswith("_seated") else ("Ground","Camera"))
    if family=="registry":
        return ("Ground","Seat_Driver","Seat_Helper","Camera") if name=="seat" else ("Ground","Grip_R","Grip_L","Nozzle","NozzlePivot","Effect")
    return ()


def finite(v):return all(math.isfinite(x) for x in v)

def xyz(m,p):
    return tuple(m[i]*p[0]+m[4+i]*p[1]+m[8+i]*p[2]+m[12+i] for i in range(3))


def validate_transform(n,local):
    if len(local)!=16 or not finite(local):
        raise ValueError("Nonfinite or malformed 4×4 transform")
    if "matrix" in n and any(k in n for k in ("rotation","scale","translation")):
        raise ValueError("Node mixes matrix and TRS")
    if "rotation" in n and abs(sum(x*x for x in n["rotation"])-1)>0.002:
        raise ValueError("Non-unit node quaternion")
    # Singular affine transforms are never useful for an attachment contract.
    a,b,c=local[:3],local[4:7],local[8:11]
    det=a[0]*(b[1]*c[2]-b[2]*c[1])-a[1]*(b[0]*c[2]-b[2]*c[0])+a[2]*(b[0]*c[1]-b[1]*c[0])
    if not math.isfinite(det) or abs(det)<1e-14:
        raise ValueError("Singular transform (zero scale)")
    if any(abs(local[i])>1e-5 for i in (3,7,11)) or abs(local[15]-1)>1e-5:
        raise ValueError("Expected affine node transform")


class Audit:
    def __init__(self,path,root,manifest=None,required=(),profile=True,span_range=None,trim_names=(),image_cache=None):
        self.path=Path(path).resolve();self.root=Path(root).resolve()
        self.name=self.path.relative_to(self.root).as_posix() if self.path.is_relative_to(self.root) else self.path.name
        self.manifest=manifest;self.required=set(required)|set(required_for(self.name) if profile else ())
        self.span_range=span_range;self.trim_names=set(trim_names);self.image_cache=image_cache if image_cache is not None else {}
        self.diagnostics=[];self.nodes=[];self.anchors=defaultdict(list);self.textures={}
        self.meshes=0;self.triangles=0;self.trim_stacks=0;self.used_materials=set();self.bounds=[[math.inf]*3,[-math.inf]*3]
        self.manifest_status="not supplied"
        self.sha=None

    def emit(self,severity,code,detail,obj="-",mat="-",primitive=None):
        self.diagnostics.append(dict(severity=severity,code=code,file=self.name,object=obj,material=mat,primitive=primitive,detail=detail))

    def error(self,code,detail,obj="-",mat="-",primitive=None):
        self.emit("error",code,detail,obj,mat,primitive)

    def visit(self,i,parent,world,stack,seen):
        node=index(self.doc.get("nodes",[]),i,"scene node")
        if i in stack:raise ValueError(f"Cycle at node {i}")
        if i in seen:raise ValueError(f"Node {i} has multiple parents in scene")
        seen.add(i)
        name=node.get("name",f"node_{i}")
        current=parent+"/"+name if parent else name
        local=matrix(node);validate_transform(node,local);world=mul(world,local)
        if not finite(world):raise ValueError(f"Invalid accumulated transform at {current}")
        self.nodes.append((name,current,node,world,local))
        if is_anchor(name) or name in self.required:
            self.anchors[name].append((current,world,local))
        for child in node.get("children",[]):self.visit(child,current,world,stack|{i},seen)

    def load_manifest(self):
        if not self.manifest:return None
        self.manifest_status="checked"
        try:
            m=json.loads(Path(self.manifest).read_text(encoding="utf-8"))
            if m.get("schema")!="eisplanet.studio.export" or m.get("schema_version")!=1:raise ValueError("Expected E167 schema_version 1")
            if m["artifact"]["file"]!=self.path.name or m["artifact"]["sha256"]!=self.sha or m["artifact"]["bytes"]!=self.path.stat().st_size:
                self.error("MANIFEST_ARTIFACT","Stale/mismatched artifact filename, size or SHA-256")
            units=m["authoring"]["units"];axes=m["authoring"]["axes"]
            if units.get("name")!="metre" or units.get("scale_length")!=1.0 or units.get("authoring")=="IMPERIAL":
                self.error("UNITS_MANIFEST",f"Expected metre, scale 1.0 and non-imperial source; got {units!r}")
            if axes.get("glb_up")!="+Y" or axes.get("glb_forward")!="-Z" or axes.get("handedness")!="right":
                self.error("AXES_MANIFEST",f"Wrong Bevy axes: {axes!r}")
            req=m["request"]["required_anchors"]
            declared=m["glb"]["anchors"]
            if not isinstance(req,list) or not all(isinstance(n,str) and n for n in req):
                raise ValueError("required_anchors must be a list of nonempty names")
            if not isinstance(declared,dict):
                raise ValueError("glb.anchors must be a name-keyed object")
            source_sha=m["source"]["sha256"]
            if not isinstance(source_sha,str) or len(source_sha)!=64 or any(c not in "0123456789abcdef" for c in source_sha.lower()):
                raise ValueError("Missing or malformed source SHA-256")
            self.required.update(req)
            self.required.update(declared)
            return m
        except (ValueError,TypeError,KeyError,OSError,AttributeError) as exc:
            self.error("MANIFEST_SCHEMA",str(exc));return None

    def image_data(self,im):
        if "uri" in im:
            uri=im["uri"];parts=urlsplit(uri)
            rel=Path(unquote(parts.path))
            if parts.scheme or parts.netloc or parts.query or parts.fragment or rel.is_absolute() or "\\" in uri:
                raise ValueError(f"External image URI not permitted: {uri}")
            p=(self.path.parent/rel).resolve()
            if not p.is_relative_to(self.root):
                raise ValueError(f"Image outside declared asset root: {uri}")
            if not p.is_file():raise ValueError(f"Missing texture image {uri}")
            # Never include arbitrary private path contents in reports.
            if p.stat().st_size>64*1024*1024:raise ValueError("Image exceeds audit size limit")
            raw=p.read_bytes()
            return raw,uri,("image/png" if p.suffix.lower()==".png" else "image/jpeg" if p.suffix.lower() in (".jpg",".jpeg") else "image/ktx2" if p.suffix.lower()==".ktx2" else "")
        view=index(self.doc.get("bufferViews",[]),im.get("bufferView"),"image.bufferView")
        off=natural(view.get("byteOffset",0),"image offset");n=natural(view.get("byteLength"),"image length")
        if off+n>len(self.bin) or n>64*1024*1024 or view.get("buffer",0)!=0:raise ValueError("Embedded image buffer outside permitted bounds")
        return self.bin[off:off+n],im.get("name","<embedded>"),im.get("mimeType","")

    def texture(self,info):
        t=index(self.doc.get("textures",[]),info.get("index"),"texture")
        if "extensions" in t and "source" not in t:
            raise ValueError("Unsupported texture compression/source extension")
        i=t.get("source")
        if i in self.textures:
            ok,result=self.textures[i]
            if ok:return result
            raise ValueError(result)
        try:
            raw,name,mime=self.image_data(index(self.doc.get("images",[]),i,"image"))
            h=hashlib.sha256(raw).hexdigest()
            if h not in self.image_cache:
                if Image is None:raise ValueError("Pillow required for actual image decoding")
                if raw.startswith(MAGIC) or mime=="image/ktx2":
                    fmt=decode_ktx2(raw)
                else:
                    try:
                        with Image.open(BytesIO(raw)) as im:
                            if im.width>16384 or im.height>16384 or im.width*im.height>64_000_000:raise ValueError("Texture dimensions exceed audit safety limit")
                            fmt=im.format;im.verify()
                        with Image.open(BytesIO(raw)) as im:im.load()
                    except Exception as exc:
                        raise ValueError(f"Image decode failed for {name}: {type(exc).__name__}") from exc
                self.image_cache[h]=fmt
            fmt=self.image_cache[h]
            if fmt not in ("PNG","JPEG","KTX2"):raise ValueError(f"Unsupported decoded image format {fmt}")
            if mime and mime != {"PNG":"image/png","JPEG":"image/jpeg","KTX2":"image/ktx2"}.get(fmt,""):
                raise ValueError(f"Image mime={mime} does not match decoded {fmt}")
            result=(name,h)
            self.textures[i]=(True,result)
            return result
        except Exception as exc:
            result=str(exc);self.textures[i]=(False,result);raise ValueError(result) from exc

    def check_primitive(self,p,obj,world,pid):
        attrs=p.get("attributes",{})
        m=None;mat="<default>"
        if "material" in p:
            try:
                m=index(self.doc.get("materials",[]),p["material"],"material");mat=m.get("name",f"material_{p['material']}")
                self.used_materials.add(p["material"])
                if not m.get("name"):self.emit("warning","MATERIAL_UNNAMED","Material has no stable name",obj,mat,pid)
            except ValueError as exc:self.error("MATERIAL_REF",str(exc),obj,f"#{p['material']}",pid)
        else:
            self.emit("warning","MATERIAL_DEFAULT","Primitive uses glTF default material instead of a named project material",obj,mat,pid)
        if "KHR_draco_mesh_compression" in p.get("extensions",{}):
            self.error("COMPRESSED_PRIMITIVE","Audit requires decoded Draco geometry",obj,mat,pid);return
        if p.get("mode",4)!=4:
            self.error("TOPOLOGY","Project models require triangle primitives",obj,mat,pid);return
        try:
            pos=self.decode.read(attrs["POSITION"])
            if self.decode.entry(attrs["POSITION"])["type"]!="VEC3" or not all(finite(row) for row in pos):
                raise ValueError("POSITION expected finite VEC3")
            if "indices" in p:
                acc=self.decode.entry(p["indices"])
                if acc["type"]!="SCALAR" or acc["componentType"] not in (5121,5123,5125) or acc.get("normalized"):
                    raise ValueError("Invalid triangle index accessor")
                ids=[r[0] for r in self.decode.read(p["indices"])]
            else:ids=list(range(len(pos)))
            if len(ids)%3 or any(not 0<=i<len(pos) for i in ids):
                raise ValueError("Triangle index count/range invalid")
            self.triangles+=len(ids)//3
            # World bounds from actual positions, not untrusted accessor metadata.
            for pnt in pos:
                point=xyz(world,pnt)
                for j,v in enumerate(point):
                    self.bounds[0][j]=min(self.bounds[0][j],v);self.bounds[1][j]=max(self.bounds[1][j],v)
        except (KeyError,IndexError,ValueError,TypeError,struct_error) as exc:
            self.error("GEOMETRY_ACCESSOR",str(exc),obj,mat,pid);return
        try:
            norm=self.decode.read(attrs["NORMAL"])
            if self.decode.entry(attrs["NORMAL"])["type"]!="VEC3" or len(norm)!=len(pos):
                raise ValueError("NORMAL count/type differs from POSITION")
            bad=sum(not finite(n) or abs(sum(x*x for x in n)-1.0)>0.04 for n in norm)
            if bad:self.error("NORMAL_INVALID",f"{bad}/{len(norm)} zero/nonfinite/non-unit normals",obj,mat,pid)
        except (KeyError,IndexError,ValueError,TypeError,struct_error) as exc:
            self.error("NORMAL_MISSING_OR_INVALID",str(exc),obj,mat,pid)
        if "TANGENT" in attrs:
            try:
                t=self.decode.read(attrs["TANGENT"])
                if len(t)!=len(pos) or self.decode.entry(attrs["TANGENT"])["type"]!="VEC4":raise ValueError("TANGENT count/type mismatch")
                bad=sum(not finite(v) or abs(sum(x*x for x in v[:3])-1)>0.04 or abs(abs(v[3])-1)>0.01 for v in t)
                if bad:self.error("TANGENT_INVALID",f"{bad}/{len(t)} malformed tangent frames",obj,mat,pid)
            except (KeyError,IndexError,ValueError,TypeError,struct_error) as exc:
                self.error("TANGENT_INVALID",str(exc),obj,mat,pid)
        roles=role_entries(m) if m is not None else []
        channels=set()
        trim=mat in self.trim_names or mat.startswith(TRIM_NAMES)
        for role,info in roles:
            try:
                name,_=self.texture(info)
                trim|="/materials/trims/" in name.replace("\\","/") or name.replace("\\","/").startswith("../../materials/trims/")
            except (KeyError,IndexError,ValueError,TypeError) as exc:
                self.error("TEXTURE_INVALID",f"{role}: {exc}",obj,mat,pid)
            uv=info.get("texCoord",0)
            transform=info.get("extensions",{}).get("KHR_texture_transform",{})
            uv=transform.get("texCoord",uv)
            if type(uv) is not int or uv<0:
                self.error("UV_CHANNEL",f"{role}: invalid texCoord {uv!r}",obj,mat,pid)
            else:channels.add(uv)
        for chan in sorted(channels|{int(k[9:]) for k in attrs if k.startswith("TEXCOORD_") and k[9:].isdigit()}):
            semantic=f"TEXCOORD_{chan}"
            try:
                uv=self.decode.read(attrs[semantic])
                if self.decode.entry(attrs[semantic])["type"]!="VEC2" or len(uv)!=len(pos):raise ValueError("UV type/count mismatch")
                if not all(finite(r) for r in uv):raise ValueError("Nonfinite UV coordinates")
                if chan not in channels:continue
                # UV overlap by exact stacked triangle islands is not in itself a defect.
                # Degenerate UVs on nondegenerate triangles are still detected independently.
                collapsed=total=0;seen_uv=set();stacked=0
                for a,b,c in zip(ids[::3],ids[1::3],ids[2::3]):
                    A,B,C=pos[a],pos[b],pos[c]
                    x=[B[i]-A[i] for i in range(3)];y=[C[i]-A[i] for i in range(3)]
                    cross=(x[1]*y[2]-x[2]*y[1],x[2]*y[0]-x[0]*y[2],x[0]*y[1]-x[1]*y[0])
                    if sum(v*v for v in cross)<1e-24:continue
                    A,B,C=uv[a],uv[b],uv[c];total+=1
                    if abs((B[0]-A[0])*(C[1]-A[1])-(B[1]-A[1])*(C[0]-A[0]))<1e-12:
                        collapsed+=1;continue
                    key=tuple(sorted((round(r[0],6),round(r[1],6)) for r in (A,B,C)))
                    if key in seen_uv:stacked+=1
                    seen_uv.add(key)
                if not total or collapsed==total:
                    self.error("UV_EMPTY",f"{semantic}: all {total} usable mesh triangles have collapsed/empty UVs",obj,mat,pid)
                elif collapsed:
                    self.emit("warning","UV_PARTIAL_COLLAPSE",f"{semantic}: {collapsed}/{total} nondegenerate mesh triangles have collapsed UV",obj,mat,pid)
                if stacked:
                    if trim:self.trim_stacks+=stacked
                    else:self.emit("visual","UV_STACK_REVIEW",f"{stacked} exact repeated UV triangles; symmetry/trim overlap may be intentional",obj,mat,pid)
            except (KeyError,IndexError,ValueError,TypeError,struct_error) as exc:
                self.error("UV_MISSING_OR_INVALID",f"{semantic}: {exc}",obj,mat,pid)
        if m is not None:
            factors=m.get("pbrMetallicRoughness",{})
            for n,val in [("metallicFactor",factors.get("metallicFactor",1)),("roughnessFactor",factors.get("roughnessFactor",1))]:
                if type(val) not in (int,float) or not math.isfinite(val) or not 0<=val<=1:self.error("MATERIAL_FACTOR",f"{n}={val!r} outside [0,1]",obj,mat,pid)
            rgba=factors.get("baseColorFactor",[1,1,1,1])
            if not isinstance(rgba,list) or len(rgba)!=4 or not all(isinstance(v,(int,float)) and math.isfinite(v) and 0<=v<=1 for v in rgba):
                self.error("MATERIAL_FACTOR","Malformed baseColorFactor",obj,mat,pid)

    def run(self):
        try:
            self.sha=digest(self.path)
            self.doc,self.bin=read_glb(self.path,True)
            self.decode=Decoder(self.doc,self.bin)
            manifest=self.load_manifest()
            scene=index(self.doc.get("scenes",[]),self.doc.get("scene",0),"default scene")
            seen=set()
            for i in scene.get("nodes",[]):self.visit(i,"",IDENT,set(),seen)
            for name,obj,node,world,local in self.nodes:
                if "mesh" not in node:continue
                self.meshes+=1
                mesh=index(self.doc.get("meshes",[]),node["mesh"],"mesh")
                for i,p in enumerate(mesh.get("primitives",[])):
                    self.check_primitive(p,obj,world,i)
            if not self.triangles:self.error("NO_TRIANGLES","No usable triangle geometry in active scene")
            for key in sorted(self.required):
                anchors=self.anchors.get(key,[])
                if len(anchors)!=1:self.error("ANCHOR_REQUIRED",f"Required exact attachment {key!r}: {len(anchors)} occurrences",key)
            if "Ground" in self.required and len(self.anchors.get("Ground",[]))==1:
                obj,mat,_=self.anchors["Ground"][0]
                if max(abs(x) for x in mat[12:15])>0.001:self.error("GROUND_ORIGIN","Ground anchor is not at model contact origin within 1 mm",obj)
            if all(finite(b) for b in self.bounds):
                span=max(b-a for a,b in zip(*self.bounds))
                if self.span_range is not None and not self.span_range[0]<=span<=self.span_range[1]:
                    self.error("UNITS_DIMENSION",f"Measured max world span {span:.6g} m outside contract {self.span_range}")
                if not manifest and self.span_range is None:
                    self.emit("warning","UNITS_UNVERIFIED","glTF defines metres but no authoring manifest or explicit dimension contract; physical scale cannot be inferred")
            if self.trim_stacks:self.emit("info","TRIM_STACK_ALLOWED",f"{self.trim_stacks} repeated exact UV triangles on documented/policy trim materials; overlap is not an error")
            if manifest and not any(d["severity"]=="error" for d in self.diagnostics):
                # All referenced texture paths have been validated by this point.
                # E167 inspection may follow declared unused texture URIs, so fence those too.
                for im in self.doc.get("images",[]):
                    if "uri" in im:self.image_data(im)
                actual=inspect(self.path,True)
                if actual!=manifest["glb"]:self.error("MANIFEST_GLB","Actual GLB geometry/anchor/material/animation metadata differs from manifest")
        except (KeyError,IndexError,ValueError,TypeError,OSError,struct_error,OverflowError,RecursionError,AttributeError) as exc:
            self.error("GLB_STRUCTURE",str(exc))
        self.emit("visual","VISUAL_REQUIRED","Inspect actual Bevy view and movement: clipping, z-fighting, seating/contact, seams, silhouette and materials are not proven by this static audit")
        counts=Counter(x["severity"] for x in self.diagnostics)
        return {"file":self.name,"sha256":self.sha,"meshes":self.meshes,"triangles":self.triangles,"used_materials":len(self.used_materials),
                "anchors":{k:[{"path":p,"world_translation":list(w[12:15]),"world_matrix":list(w),"local_matrix":list(l)} for p,w,l in v] for k,v in sorted(self.anchors.items())},
                "bounds_m":self.bounds if all(finite(b) for b in self.bounds) else None,"manifest":self.manifest_status,
                "required_anchors":sorted(self.required),"trim_stacked_triangles":self.trim_stacks,"static_pass":not counts["error"],
                "counts":dict(counts),"diagnostics":self.diagnostics}


# struct.error occurs when a malformed numeric layout cannot be decoded.
from struct import error as struct_error