"""Blender-side worker. Invoked by export.py, not as ordinary Python."""
import argparse
import json
from pathlib import Path
import sys

import bpy

AXES = {"source_up": "+Z", "source_forward": "+Y", "glb_up": "+Y", "glb_forward": "-Z",
        "handedness": "right", "blender_to_glb": ["x", "z", "-y"]}


def selection(scene, collection, names):
    allowed = {"MESH", "CURVE", "SURFACE", "FONT", "META", "EMPTY", "ARMATURE"}
    available = {o.name: o for o in scene.objects if o.type in allowed}
    chosen = set(available.values()) if not collection and not names else set()
    if collection:
        coll = bpy.data.collections.get(collection)
        if coll is None:
            raise ValueError(f"Unknown collection: {collection}")
        chosen.update(o for o in coll.all_objects if o.name in available)
    for name in names:
        if name not in available:
            raise ValueError(f"Unknown export object: {name}")
        obj = available[name]
        chosen.add(obj)
        chosen.update(o for o in obj.children_recursive if o.name in available)
    for o in tuple(chosen):
        parent = o.parent
        while parent:
            if parent.name not in available:
                raise ValueError(f"Unsupported parent for {o.name}: {parent.name}")
            chosen.add(parent)
            parent = parent.parent
        for mod in o.modifiers:
            if mod.type == "ARMATURE" and mod.object not in chosen:
                if mod.object is None or mod.object.name not in available:
                    raise ValueError(f"Missing rig for {o.name}")
                chosen.add(mod.object)
    if not chosen or not any(o.type in {"MESH","CURVE","SURFACE","FONT","META"} for o in chosen):
        raise ValueError("Selection contains no exportable geometry")
    return sorted(chosen, key=lambda o: o.name)


def serial_matrix(matrix):
    return [[float(v) for v in row] for row in matrix]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--collection")
    parser.add_argument("--object", action="append", default=[])
    parser.add_argument("--animation", choices=("all","none"), default="all")
    parser.add_argument("--scene")
    parser.add_argument("--snapshot-blend", action="store_true")
    a = parser.parse_args(sys.argv[sys.argv.index("--")+1:])
    if a.source.suffix.lower() == ".blend":
        bpy.ops.wm.open_mainfile(filepath=str(a.source), load_ui=False)
    elif a.source.suffix.lower() == ".glb":
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(a.source))
        bpy.context.scene.unit_settings.system = "METRIC"
        bpy.context.scene.unit_settings.scale_length = 1.0
    else:
        raise ValueError("Expected authoring .blend or existing GLB")
    if a.scene:
        scene = bpy.data.scenes.get(a.scene)
        if scene is None:
            raise ValueError(f"Scene not found: {a.scene}")
        bpy.context.window.scene = scene
    scene = bpy.context.scene
    units = scene.unit_settings
    if abs(units.scale_length - 1.0) > 1e-8:
        raise ValueError(f"Scene {scene.name}: unit scale {units.scale_length}; use 1 Blender unit = 1 metre before export")
    if units.system == "IMPERIAL":
        raise ValueError(f"Scene {scene.name}: imperial authoring units are not accepted")
    chosen = selection(scene, a.collection, a.object)
    view = bpy.context.view_layer
    view.update()
    actual = []
    for o in view.objects:
        o.select_set(False)
    for o in chosen:
        if o.name not in view.objects:
            raise ValueError(f"Object excluded from active view layer: {o.name}")
        o.hide_set(False)
        o.select_set(True)
        if not o.select_get():
            raise ValueError(f"Could not select editable export object: {o.name}")
        actual.append({"name":o.name,"type":o.type,"parent":o.parent.name if o.parent else None,
                       "matrix_world_blender":serial_matrix(o.matrix_world)})
    # A missing file texture must not silently become an untextured material.
    # Check only materials reachable from the selected geometry.
    materials = {s.material for o in chosen for s in o.material_slots if s.material}
    checked_materials = set()
    def verify_image_tree(tree):
        if tree is None or tree in checked_materials:
            return
        checked_materials.add(tree)
        for node in tree.nodes:
            if node.type == "TEX_IMAGE" and node.image and node.image.source == "FILE":
                img = node.image
                path = Path(bpy.path.abspath(img.filepath, library=img.library))
                if not img.packed_file and not path.is_file():
                    raise ValueError(f"Missing texture {img.name}: {path}")
            if node.type == "GROUP":
                verify_image_tree(node.node_tree)
    for material in materials:
        verify_image_tree(material.node_tree)
    if a.snapshot_blend:
        # Optional migration convenience, never overwrites source.
        bpy.ops.file.pack_all()
        bpy.ops.wm.save_as_mainfile(filepath=str(a.out / "authoring_snapshot.blend"), copy=True)
    settings = dict(
        filepath=str(a.out/"asset.glb"), export_format="GLB",
        use_selection=True, use_active_scene=True, export_yup=True,
        export_cameras=False, export_lights=False, export_extras=True,
        export_texcoords=True, export_normals=True, export_tangents=True,
        export_materials="EXPORT", export_animations=a.animation=="all",
    )
    fields = set(bpy.ops.export_scene.gltf.get_rna_type().properties.keys())
    if not set(settings).issubset(fields):
        raise RuntimeError(f"Incompatible Blender glTF exporter: missing {sorted(set(settings)-fields)}")
    if bpy.ops.export_scene.gltf(**settings) != {"FINISHED"}:
        raise RuntimeError("Blender glTF export did not finish")
    report = {"blender_version": bpy.app.version_string, "blender_version_tuple": list(bpy.app.version),
              "scene": scene.name, "selection": actual, "units":{"name":"metre","scale_length":units.scale_length,"authoring":units.system},
              "axes":AXES, "source_unit_policy":"reject non-unit scale or imperial scene",
              "material_names_authoring": sorted(m.name for m in materials),
              "animation_policy":a.animation,"fps":scene.render.fps/scene.render.fps_base,
              "export_settings":{k:v for k,v in settings.items() if k!="filepath"}}
    (a.out / "authoring.json").write_text(json.dumps(report,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    print("E167_BLENDER_EXPORT_OK", a.source)


if __name__ == "__main__":
    main()