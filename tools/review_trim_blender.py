"""Inspection only, not a substitute for the Bevy game: blender -b -P this.py -- file.glb output-prefix."""
import bpy, sys
from pathlib import Path
from mathutils import Vector
model,out=sys.argv[sys.argv.index('--')+1:]
out=Path(out).resolve();out.parent.mkdir(parents=True,exist_ok=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str(Path(model).resolve()))
def aim(obj,target):
    obj.rotation_euler=(Vector(target)-obj.location).to_track_quat('-Z','Y').to_euler()
# Neutral studio rig, fixed in scene space for both GLBs. Blender glTF conversion:
# +Y up, -Z forward -> +Z up, +Y forward.
target=(0,.061,.03)
for pos,power,size,col in [((-.31,-.18,.49),7,.35,(.84,.93,1)),((.39,.38,.25),8,.20,(1,.84,.64)),((-.14,.54,.11),4,.27,(.65,.85,1))]:
    bpy.ops.object.light_add(type='AREA',location=pos);o=bpy.context.object;o.data.energy=power;o.data.shape='DISK';o.data.size=size;o.data.color=col;aim(o,target)
world=bpy.data.worlds.new('Studio');sc.world=world;world.use_nodes=True
world.node_tree.nodes['Background'].inputs[0].default_value=(.24,.30,.34,1);world.node_tree.nodes['Background'].inputs[1].default_value=.35
bpy.ops.object.camera_add(location=(.39,.37,.31)); cam=bpy.context.object;sc.camera=cam;cam.data.type='ORTHO';aim(cam,target)
cam.data.clip_start=.01;sc.render.engine='CYCLES';sc.cycles.samples=12;sc.cycles.use_denoising=True
sc.render.resolution_x=720;sc.render.resolution_y=480;sc.render.resolution_percentage=100
sc.render.image_settings.file_format='PNG';sc.render.film_transparent=False
for name,pos,focus,scale in [
    ('overview',(.39,.37,.31),target,.44),
    ('grazing',(-.48,-.10,.14),(0,.055,.05),.28),
    ('far',(.70,.66,.55),target,1.8)]:
    cam.location=pos;aim(cam,focus);cam.data.ortho_scale=scale
    sc.render.filepath=str(out.parent/(out.name+'-'+name+'.png'))
    bpy.ops.render.render(write_still=True)
