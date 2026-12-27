"""Create a separate animated project-derived .blend fixture (never overwrite)."""
import bpy
import sys
from pathlib import Path
src,dst=map(Path,sys.argv[sys.argv.index("--")+1:])
if dst.exists() or src.resolve()==dst.resolve():raise ValueError("New fixture path required")
bpy.ops.wm.open_mainfile(filepath=str(src),load_ui=False)
scene=bpy.context.scene
scene.frame_start=1
scene.frame_end=31
scene.render.fps=30
scene.render.fps_base=1
dial=bpy.data.objects["Joint_Dial"]
dial.rotation_mode="XYZ"
dial.keyframe_insert(data_path="rotation_euler",frame=1)
dial.rotation_euler.y+=0.1
dial.keyframe_insert(data_path="rotation_euler",frame=31)
dial.animation_data.action.name="E167_Dial_Check"
scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath=str(dst),copy=True)