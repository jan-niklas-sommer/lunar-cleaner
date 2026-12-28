"""blender -b --factory-startup --python-exit-code 1 --python tools/studio/fleet_front/review.py -- [vorher|nachher|geraete|details|linsen|flugtransport|schwenk ffmpeg]"""
import math
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[3]
stage = sys.argv[sys.argv.index("--") + 1]
if stage not in ("vorher", "nachher", "geraete", "details", "linsen", "flugtransport", "schwenk"):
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
    "buschflugzeug": ((0, 1.58, .92), (-.64, .25, -.31), 4.75),
    "unimog": ((0, .66, 3.79), (-1, .64, .53), 3.87),
    "hovercraft": ((0, 1.04, 3.26), (.78, .97, .68), 4.12),
}
# Render the real imported hierarchy, then join the two synchronized crops.
# No copied animation data or baked socket transforms enter the game files.
def motion():
    import subprocess
    from tempfile import TemporaryDirectory
    ffmpeg = sys.argv[sys.argv.index("--") + 2]
    frames, fps = 40, 12
    scene.render.resolution_x = 480
    scene.render.resolution_y = 360
    scene.cycles.samples = 2
    scene.cycles.max_bounces = 2
    scene.render.use_persistent_data = True
    models = ("unimog", "hovercraft")
    with TemporaryDirectory(prefix="E283-", dir=dest) as tmp:
        ff_args = []
        for model in models:
            before = set(bpy.data.objects)
            bpy.ops.import_scene.gltf(filepath=str(source / f"{model}_lod0.glb"))
            loaded = set(bpy.data.objects) - before
            # Frame the full upward stop as well as the fixed feed glands.
            if model == "hovercraft":
                target, focus, span = (0, 1.15, 3.49), (.67, .69, .50), 4.68
            else:
                target, focus, span = (0, .89, 4.02), (-1, .64, .53), 4.78
            camera = scene.camera
            camera.location = Vector(target) + Vector(focus).normalized()*12
            camera.rotation_euler = (-Vector(focus)).to_track_quat("-Z", "Y").to_euler()
            camera.data.ortho_scale = span
            yaw = next(o for o in loaded if o.name == "Joint_HeatYaw")
            pitch = next(o for o in loaded if o.name == "Joint_HeatPitch")
            yaw.rotation_mode = pitch.rotation_mode = "XYZ"
            for frame in range(frames):
                angle = math.tau*frame/frames
                yaw.rotation_euler.z = angle
                pitch.rotation_euler.x = math.radians(11.5-53.5*math.cos(2*angle))
                bpy.context.view_layer.update()
                scene.render.filepath = str(Path(tmp) / f"{model}-{frame:03}.jpg")
                bpy.ops.render.render(write_still=True)
            ff_args.extend(["-framerate", str(fps), "-i", str(Path(tmp) / (model + "-%03d.jpg"))])
            for obj in loaded:
                bpy.data.objects.remove(obj, do_unlink=True)
        subprocess.run([ffmpeg, "-y", "-loglevel", "error", *ff_args,
                        "-filter_complex", "hstack=inputs=2", "-an", "-pix_fmt", "yuv420p",
                        "-c:v", "libx264", "-crf", "16", "-movflags", "+faststart",
                        str(dest / "flugtransport-schwenk.mp4")], check=True)



def stills():
    views = [(-.54, 1, .32), (0, 1, 0), (-1, 0, 0), (0, .66, -1)]
    if stage in ("details", "linsen"):
        scene.render.resolution_x = 1100
        scene.render.resolution_y = 825
        scene.cycles.samples = 6
    for row, name in enumerate(crops):
        if stage == "linsen" and name not in ("unimog", "hovercraft"):
            continue
        if stage == "details" and name == "gelaendewagen":
            continue
        before = set(bpy.data.objects)
        bpy.ops.import_scene.gltf(filepath=str(source / f"{name}_lod0.glb"))
        bpy.context.view_layer.update()
        loaded = set(bpy.data.objects) - before
        target, focus, span = crops[name]
        if stage == "linsen":
            target = (0, 3.18, 1.18) if name == "unimog" else (0, 3.83, .665)
            focus = (-.405, 1, .213)
            span = 2.45 if name == "unimog" else 2.00
        if name in ("unimog", "hovercraft") and stage in ("details", "geraete", "flugtransport"):
            # Import maps Y-up to Blender Z-up. The local pitch axis remains +X.
            yaw = next(o for o in loaded if o.name == "Joint_HeatYaw")
            pitch = next(o for o in loaded if o.name == "Joint_HeatPitch")
            angle = {"unimog": 21, "hovercraft": -21}[name]
            yaw.rotation_mode = pitch.rotation_mode = "XYZ"
            yaw.rotation_euler.z = math.radians(angle if stage == "details" else 0)
            pitch.rotation_euler.x = math.radians(-19)
            bpy.context.view_layer.update()
        if stage == "flugtransport":
            views = [(-.59, 1, .34), (-1, 0, .04), (-.92, -.32, .20), (.74, .94, .61)]
            if name == "buschflugzeug":
                views = [(-.48, .93, .26), (-1, 0, -.024), (.52, .78, -.60), (0, .43, -1)]
        elif stage == "geraete" and name == "buschflugzeug":
            views[3] = (-.43, .64, -.55)
        elif stage == "geraete":
            views[3] = (-.54, .74, .57)
        copies = []
        for col, eye in enumerate([focus] if stage in ("details", "linsen") else views):
            if stage == "flugtransport" and name in ("unimog", "hovercraft"):
                # Forward and rear pitching stops plus both crosswise bearings.
                heading, elevation = [(0, -42), (180, 65), (90, 0), (270, 42)][col]
                yaw.rotation_euler.z = math.radians(heading)
                pitch.rotation_euler.x = math.radians(elevation)
                bpy.context.view_layer.update()
            view = (-Vector(eye)).to_track_quat("-Z", "Y").inverted().to_matrix().to_4x4()
            transforms = {o: view @ o.matrix_world for o in loaded if o.type == "MESH"}
            points = [tr @ v.co for obj, tr in transforms.items() for v in obj.data.vertices]
            low, high = (Vector([op(p[k] for p in points) for k in range(3)]) for op in (min, max))
            size = high - low
            scale = min(2.91 / size.x, 1.9 / size.y)
            center = Matrix.Translation(Vector((col * 3 - 4.5, 3 - row * 2, 0)))
            place = center @ Matrix.Scale(scale, 4) @ Matrix.Translation(-(high + low) / 2)
            if stage in ("details", "linsen"):
                place = Matrix.Scale(12/span, 4) @ Matrix.Translation(-(view @ Vector(target)))
            for obj, tr in transforms.items():
                copy = bpy.data.objects.new(obj.name, obj.data)
                scene.collection.objects.link(copy)
                copy.matrix_world = place @ tr
                copies.append(copy)
        for obj in loaded:
            bpy.data.objects.remove(obj, do_unlink=True)
        if stage in ("details", "linsen"):
            suffix = "-front" if stage == "linsen" else ""
            scene.render.filepath = str(dest / ("flugtransport-" + name + suffix + ".jpg"))
            bpy.ops.render.render(write_still=True)
            for obj in copies:
                bpy.data.objects.remove(obj, do_unlink=True)
    if stage not in ("details", "linsen"):
        stem = "flugtransport-geraete" if stage == "geraete" else stage
        scene.render.filepath = str(dest / (stem + ".jpg"))
        bpy.ops.render.render(write_still=True)


if stage == "schwenk":
    motion()
else:
    stills()
