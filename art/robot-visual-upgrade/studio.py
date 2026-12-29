"""Blender 4.5 LTS: inspect serialized GLBs in identical studio lighting.

Run from the checkout root. The command line after -- is documented in README.md.
No source model or materials are modified in place.
"""

import argparse
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))
from build import ASSETS, hull_width
from build import MODELS as KEYS


def point_at(obj, point):
    obj.rotation_euler = (Vector(point) - obj.location).to_track_quat("-Z", "Y").to_euler()


def setup(width, samples):
    world = bpy.data.worlds.new("Winterhimmel")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.58, 0.77, 1.0, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.54
    s = bpy.context.scene
    s.world = world
    s.render.engine = "CYCLES"
    s.cycles.samples = samples
    s.cycles.max_bounces = 4
    s.cycles.use_denoising = True
    s.cycles.seed = 14
    s.view_settings.view_transform = "AgX"
    s.view_settings.look = "AgX - Medium High Contrast"
    s.render.resolution_percentage = 100
    s.render.resolution_x = width
    s.render.resolution_y = round(width * 0.6875)
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGB"
    bpy.ops.mesh.primitive_plane_add(size=200, location=(0, 0, -0.00002))
    floor = bpy.context.object
    floor.name = "Schneetisch"
    mat = bpy.data.materials.new("Firn")
    mat.diffuse_color = (0.57, 0.76, 0.86, 1)
    mat.roughness = 0.86
    floor.data.materials.append(mat)
    for name, pos, size, energy, color in [
        ("Morgensonne", (-2.4, -2.4, 3.7), 2.4, 255, (1.0, 0.82, 0.64)),
        ("Himmelsfenster", (3.0, -1.7, 1.9), 2.2, 118, (0.64, 0.81, 1.0)),
        ("Lichtsaum", (0.45, 2.4, 2.65), 1.45, 255, (1.0, 0.91, 0.73)),
    ]:
        light = bpy.data.lights.new(name, "AREA")
        light.energy = energy
        light.shape = "DISK"
        light.color = color
        light.size = size
        obj = bpy.data.objects.new(name, light)
        bpy.context.collection.objects.link(obj)
        obj.location = (-pos[0], -pos[1], pos[2])
        point_at(obj, (0, 0, 0.35))
    s.camera = bpy.data.objects.new("Prüfkamera", bpy.data.cameras.new("Prüfkamera"))
    bpy.context.collection.objects.link(s.camera)
    s.camera.data.clip_start = 0.01
    return s


CAMERAS = {
    # coordinates in the Blender inspection scene, normalized by model width
    "front": ((1.34, -2.23, 1.16), (0, -0.11, 0.288), 53),
    "kopffront": ((0.58, -1.39, 0.44), (0, -0.6, 0.283), 53),
    "kopf": ((0.70, -0.96, 0.29), (0, -0.62, 0.271), 53),
    "seite": ((2.5, -0.16, 0.64), (0, -0.145, 0.29), 52),
    "hinten": ((-1.42, 2.18, 1.11), (0, -0.075, 0.28), 54),
    "oben": ((-0.43, -1.32, 2.62), (0, -0.13, 0.18), 46),
    "laufwerk": ((1.21, -0.6, 0.31), (0.38, -0.01, 0.188), 41),
    "achsen": ((0, -2.55, 0.28), (0, -0.075, 0.29), 71),
    "heck": ((0.23, 2.22, 0.45), (0, -0.015, 0.30), 64),
}


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_file(path):
    if not path.is_file():
        raise FileNotFoundError(path)
    existing = set(bpy.data.objects)
    result = bpy.ops.import_scene.gltf(filepath=str(path))
    assert "FINISHED" in result, result
    objects = set(bpy.data.objects) - existing
    for o in objects:
        if o.animation_data:
            o.animation_data_clear()
    return objects


def render(opts, key):
    reset()
    model = ASSETS / (key + ".glb") if opts.alt else (ASSETS / "arbeitsroboter" / f"{key}_lod{opts.lod}.glb")
    objects = import_file(model)
    unit = hull_width(key)
    for o in objects:
        if not o.parent:
            o.scale /= unit
            o.location /= unit
        if o.name.startswith("NozzlePivot"):
            o.rotation_mode = "XYZ"
            o.rotation_euler.x = math.radians(opts.pitch)
        elif o.name.startswith("NozzleYaw"):
            o.rotation_mode = "XYZ"
            o.rotation_euler.z = math.radians(opts.yaw)
    s = setup(opts.width, opts.samples)
    out = Path(opts.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    for shot in opts.shots:
        cam, point, lens = CAMERAS[shot]
        s.camera.location = (-cam[0], -cam[1], cam[2])
        s.camera.data.lens = lens
        point_at(s.camera, (-point[0], -point[1], point[2]))
        name = f"{key}_{shot}.png"
        s.render.filepath = str(out / name)
        bpy.ops.render.render(write_still=True)
        print(f"Inspected {model.name} -> {out / name}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--alt", action="store_true")
    parser.add_argument("--lod", type=int, default=0, choices=range(3))
    parser.add_argument("--modell", choices=KEYS)
    parser.add_argument("--pitch", type=float, default=0)
    parser.add_argument("--yaw", type=float, default=0)
    parser.add_argument("--shots", nargs="+", choices=CAMERAS.keys(), default=["front"])
    parser.add_argument("--samples", type=int, default=8)
    parser.add_argument("--width", type=int, default=1008)
    parser.add_argument("--out", default="target/roboter/studio")
    options = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    for name in [options.modell] if options.modell else KEYS:
        render(options, name)


if __name__ == "__main__":
    main()
