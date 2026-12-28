"""Blender 4.5 in background mode. Quick checks on the exported model."""
import sys
from pathlib import Path
import bpy
from mathutils import Vector

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "docs/abnahme/E274"
OUT.mkdir(parents=True, exist_ok=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = 4
scene.cycles.use_denoising = True
scene.cycles.max_bounces = 3
scene.render.resolution_x = 1024
scene.render.resolution_y = 625
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "JPEG"
scene.render.image_settings.quality = 94
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"
scene.world = bpy.data.worlds.new("Sky")
scene.world.use_nodes = True
nodes = scene.world.node_tree.nodes
nodes["Background"].inputs[0].default_value = (.20, .34, .49, 1)
nodes["Background"].inputs[1].default_value = .66
bpy.ops.import_scene.gltf(filepath=str(ROOT / "assets/models/waldflotte/ufo/ufo_lod0.glb"))

def point(obj, target=(0, 0, 1.65)):
    obj.rotation_euler = (Vector(target)-obj.location).to_track_quat("-Z", "Y").to_euler()


for at, watt, colour, size in [
        ((6, -7, 11), 2400, (1, .84, .64), 7),
        ((-6, -5, 6), 1450, (.72, .87, 1), 6),
        ((0, 6, 8), 2250, (1, .86, .59), 5),
        ((3, -6, -5), 960, (.88, .85, .91), 5),
        ((-2, 4, -6), 650, (1, .66, .32), 4)]:
    bpy.ops.object.light_add(type="AREA", location=at)
    obj = bpy.context.object
    point(obj)
    obj.data.energy = watt
    obj.data.size = size
    obj.data.color = colour

bpy.ops.object.camera_add()
cam = scene.camera = bpy.context.object
views = {
    "kanzel": ((6.3, 14.2, 6.55), (0, 0, 1.582), 44),
    "blende": ((-6, 12, -9.9), (0, 0, .86), 39),
    "einstieg": ((-5.8, -12.8, 9.22), (0, 0, 1.66), 40),
    "cockpit": ((-.56, .16, 2.86), (-.34, 1.60, 2.24), 17),
}
selection = sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else views
for view in selection:
    cam.location, target, cam.data.lens = views[view]
    point(cam, target)
    scene.render.filepath = str(OUT / (view+".jpg"))
    bpy.ops.render.render(write_still=True)
