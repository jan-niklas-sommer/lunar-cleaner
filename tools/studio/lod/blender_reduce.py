"""Run conservative primitive simplification inside Blender background."""
import argparse
import json
from pathlib import Path
import math
import sys
import bpy
import bmesh
sys.path.insert(0,str(Path(__file__).resolve().parent))
from measure import measure


def planar(p,angle):
    bm=bmesh.new()
    vertices=[];table={}
    has_uv="uv" in p
    values=p["pos"];normals=p["normal"];uv=p.get("uv")
    original_index=bm.verts.layers.int.new("source_index")
    for i,xyz in enumerate(values):
        key=tuple(round(x,7) for x in (*xyz,*normals[i],*(uv[i] if has_uv else [])))
        if key not in table:
            v=bm.verts.new(xyz);v[original_index]=i;table[key]=v
        vertices.append(table[key])
    uvlayer=bm.loops.layers.uv.new("UVMap") if has_uv else None
    original_faces=0
    for a,b,c in zip(p["ids"][::3],p["ids"][1::3],p["ids"][2::3]):
        try:
            face=bm.faces.new((vertices[a],vertices[b],vertices[c]))
        except ValueError:
            bm.free();raise ValueError("Degenerate/duplicate source triangle: do not simplify")
        face.smooth=True
        if has_uv:
            for loop in face.loops:loop[uvlayer].uv=uv[loop.vert[original_index]]
        original_faces+=1
    bm.normal_update()
    # Restrict to internal/manifold edges. Keep shape boundaries and pre-existing
    # split vertices at hard-normal/UV seams. Never dissolve across a material.
    edges=[e for e in bm.edges if e.is_manifold]
    verts=[v for v in bm.verts if not v.is_boundary]
    bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(angle),use_dissolve_boundaries=False,
                            verts=verts,edges=edges,delimit={"NORMAL","MATERIAL","SEAM","SHARP","UV"})
    bmesh.ops.triangulate(bm,faces=list(bm.faces),quad_method="BEAUTY",ngon_method="BEAUTY")
    bm.verts.index_update();bm.verts.ensure_lookup_table()
    coords=[tuple(v.co) for v in bm.verts]
    source_indices=[v[original_index] for v in bm.verts]
    ids=[v.index for face in bm.faces for v in face.verts]
    bm.free()
    return dict(pos=coords,normal=[normals[i] for i in source_indices],ids=ids,
                **({"uv":[uv[i] for i in source_indices]} if has_uv else {}),
                source_indices=source_indices,mode="planar",angle=angle)


def collapse(p,ratio):
    # Only non-textured static, nonrigged primitives enter this branch. Split
    # normal groups remain independent surfaces; connected identical vertex
    # records are shared. Source silhouette and pin/attachment tests happen
    # outside Blender before a candidate becomes reviewable.
    table={};coords=[];source=[];ids=[]
    for i,xyz in enumerate(p["pos"]):
        k=tuple(round(x,7) for x in (*xyz,*p["normal"][i]))
        if k not in table:
            table[k]=len(coords);coords.append(xyz)
        source.append(table[k])
    faces=[tuple(source[i] for i in ix) for ix in zip(p["ids"][::3],p["ids"][1::3],p["ids"][2::3])]
    if any(len(set(f))<3 for f in faces):
        raise ValueError("Degenerate source triangle: refuse collapse")
    mesh=bpy.data.meshes.new("E174_Part")
    mesh.from_pydata(coords,[],faces);mesh.update()
    if mesh.validate():raise ValueError("Invalid source geometry")
    obj=bpy.data.objects.new("E174_Part",mesh);bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active=obj;obj.select_set(True)
    mod=obj.modifiers.new(name="E174 Collapse",type="DECIMATE")
    mod.decimate_type="COLLAPSE";mod.ratio=ratio;mod.use_collapse_triangulate=True
    if bpy.ops.object.modifier_apply(modifier=mod.name)!={"FINISHED"}:raise RuntimeError("Decimate modifier did not finish")
    mesh=obj.data;mesh.calc_loop_triangles()
    coords=[tuple(v.co) for v in mesh.vertices]
    # Duplicate loop vertices where flat normals differ. No UVs are accepted here.
    positions=[];normals=[];out_ids=[];table={}
    for tri in mesh.loop_triangles:
        for index in tri.vertices:
            pt=coords[index];normal=tuple(tri.normal)
            k=(*pt,*normal)
            if k not in table:
                table[k]=len(positions);positions.append(pt);normals.append(normal)
            out_ids.append(table[k])
    bpy.data.objects.remove(obj,do_unlink=True)
    return dict(pos=positions,normal=normals,ids=out_ids,mode="collapse",ratio=ratio)


def main():
    q=argparse.ArgumentParser(description=__doc__);q.add_argument("input",type=Path);q.add_argument("output",type=Path)
    a=q.parse_args(sys.argv[sys.argv.index("--")+1:])
    if a.output.exists():raise ValueError("Output must be new")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    raw=json.loads(a.input.read_text(encoding="utf-8"))
    results=[]
    for p in raw["primitives"]:
        try:
            out=planar(p,p["angle"]) if p["mode"]=="planar" else collapse(p,p["ratio"])
            out["key"]=p["key"];out["source_triangles"]=len(p["ids"])//3;out["metrics"]=measure(p,out)
            results.append(out)
        except Exception as exc:
            results.append({"key":p["key"],"error":str(exc)})
    a.output.write_text(json.dumps({"blender":bpy.app.version_string,"primitives":results},allow_nan=False),encoding="utf-8")
    print("E174_BLENDER_OK",len(results),flush=True)

if __name__=="__main__":main()