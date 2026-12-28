"""blender -b --factory-startup --python-exit-code 1 --python tools/studio/fleet_front/review.py -- [vorher|nachher]"""
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[3]
stage = sys.argv[sys.argv.index("--") + 1]
source = ROOT / "assets/models" / {"vorher": "e226", "nachher": "waldflotte/front"}[stage]
dest = ROOT / "docs/abnahme/E272"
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
views = [(-.54, 1, .32), (0, 1, 0), (-1, 0, 0), (0, .66, -1)]
for row, name in enumerate(("gelaendewagen", "buschflugzeug", "unimog", "hovercraft")):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(source / f"{name}_lod0.glb"))
    bpy.context.view_layer.update()
    loaded = set(bpy.data.objects) - before
    for col, eye in enumerate(views):
        view = (-Vector(eye)).to_track_quat("-Z", "Y").inverted().to_matrix().to_4x4()
        transforms = {o: view @ o.matrix_world for o in loaded if o.type == "MESH"}
        points = [tr @ v.co for obj, tr in transforms.items() for v in obj.data.vertices]
        low, high = (Vector([op(p[k] for p in points) for k in range(3)]) for op in (min, max))
        size = high - low
        scale = min(2.91 / size.x, 1.9 / size.y)
        center = Matrix.Translation(Vector((col * 3 - 4.5, 3 - row * 2, 0)))
        place = center @ Matrix.Scale(scale, 4) @ Matrix.Translation(-(high + low) / 2)
        for obj, tr in transforms.items():
            copy = bpy.data.objects.new(obj.name, obj.data)
            scene.collection.objects.link(copy)
            copy.matrix_world = place @ tr
    for obj in loaded:
        bpy.data.objects.remove(obj, do_unlink=True)
scene.render.filepath = str(dest / (stage + ".jpg"))
bpy.ops.render.render(write_still=True)
