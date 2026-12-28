"""blender -b --factory-startup --python-exit-code 1 --python tools/studio/fleet_front/review.py -- [vorher|nachher|geraete|details]"""
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[3]
stage = sys.argv[sys.argv.index("--") + 1]
if stage not in ("vorher", "nachher", "geraete", "details"):
    raise ValueError(stage)
source = ROOT / "assets/models" / ("e226" if stage == "vorher" else "waldflotte/front")
dest = ROOT / "docs/abnahme" / ("E272" if stage == "vorher" else "E283")
dest.mkdir(parents=True, exist_ok=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = 4
scene.cycles.use_denoising = True
scene.cycles.max_bounces = 3
scene.render.resolution_x = 2400
scene.render.resolution_y = 1600
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "JPEG"
scene.render.image_settings.quality = 94
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"
scene.world = bpy.data.worlds.new("Winter")
scene.world.color = (.68, .795, .925)
for strength, angle, color in [(3.1, (.45, -.55, .4), (1., .87, .7)), (1.6, (-1, 1, 0), (.7, .85, 1.))]:
    bpy.ops.object.light_add(type="SUN", rotation=angle)
    sun = bpy.context.object.data
    sun.energy, sun.angle, sun.color = strength, .29, color
bpy.ops.object.camera_add(location=(0, 0, 22))
scene.camera = bpy.context.object
scene.camera.data.type = "ORTHO"
scene.camera.data.ortho_scale = 12

# Identical view angles and cells before/after. Fit each silhouette independently
# to the cell. Build copies from world transforms (never edit or save the GLBs).
crops = {
    # Focus (Blender XYZ), view direction and width in metres.
    "gelaendewagen": ((0, 2.19, .94), (-.50, 1, .30), 3.04),
    "buschflugzeug": ((0, 1.68, .69), (-.45, .55, -.43), 2.55),
    "unimog": ((0, -.26, 3.62), (-.86, 1, .28), 3.73),
    "hovercraft": ((1.56, -.37, 1.98), (.75, 1, .35), 2.31),
}
views = [(-.54, 1, .32), (0, 1, 0), (-1, 0, 0), (0, .66, -1)]
if stage == "details":
    scene.render.resolution_x = 1100
    scene.render.resolution_y = 825
    scene.cycles.samples = 6
for row, name in enumerate(crops):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(source / f"{name}_lod0.glb"))
    bpy.context.view_layer.update()
    loaded = set(bpy.data.objects) - before
    target, focus, span = crops[name]
    if stage == "geraete" and name == "buschflugzeug":
        views[3] = (-.43, .64, -.55)
    elif stage == "geraete":
        views[3] = (-.54, .74, .57)
    copies = []
    for col, eye in enumerate([focus] if stage == "details" else views):
        view = (-Vector(eye)).to_track_quat("-Z", "Y").inverted().to_matrix().to_4x4()
        transforms = {o: view @ o.matrix_world for o in loaded if o.type == "MESH"}
        points = [tr @ v.co for obj, tr in transforms.items() for v in obj.data.vertices]
        low, high = (Vector([op(p[k] for p in points) for k in range(3)]) for op in (min, max))
        size = high - low
        scale = min(2.91 / size.x, 1.9 / size.y)
        center = Matrix.Translation(Vector((col * 3 - 4.5, 3 - row * 2, 0)))
        place = center @ Matrix.Scale(scale, 4) @ Matrix.Translation(-(high + low) / 2)
        if stage == "details":
            cell = Vector((0, 0, 0))
            place = Matrix.Translation(cell) @ Matrix.Scale(12/span, 4) @ Matrix.Translation(-(view @ Vector(target)))
        for obj, tr in transforms.items():
            copy = bpy.data.objects.new(obj.name, obj.data)
            scene.collection.objects.link(copy)
            copy.matrix_world = place @ tr
            copies.append(copy)
    for obj in loaded:
        bpy.data.objects.remove(obj, do_unlink=True)
    if stage == "details":
        scene.render.filepath = str(dest / (name + ".jpg"))
        bpy.ops.render.render(write_still=True)
        for obj in copies:
            bpy.data.objects.remove(obj, do_unlink=True)
if stage != "details":
    scene.render.filepath = str(dest / (stage + ".jpg"))
    bpy.ops.render.render(write_still=True)
