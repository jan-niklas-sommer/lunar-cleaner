"""Blender 5.2 CPU comparison. Exact repository GLB is imported once, never saved or exported.
blender -b -t 3 -P tools/studio/cozy_trims_vehicles/review.py -- <temporary output directory>
"""
from pathlib import Path
import math,sys,json
import bpy
from mathutils import Vector
ROOT=Path(__file__).resolve().parents[3]
OLD=ROOT/"assets/materials/trims/vehicles"; NEW=ROOT/"assets/studio/cozy/trims/vehicles"
TARGET=Path(sys.argv[sys.argv.index("--")+1])
TARGET.mkdir(parents=True,exist_ok=True)
bpy.ops.object.select_all(action="SELECT");bpy.ops.object.delete(use_global=False)
scene=bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str(ROOT/"assets/models/transport/g_klasse.glb"))
glb_scene_objects=list(scene.objects)
for ob in glb_scene_objects:
    if ob.type=="EMPTY" and "Camera" in ob.name:
        print("GLB CAMERA ANCHOR",ob.name,tuple(ob.matrix_world.translation))
scene.render.engine="CYCLES";scene.cycles.device="CPU";scene.cycles.samples=6
scene.cycles.use_denoising=True;scene.cycles.seed=56;scene.cycles.use_animated_seed=False
scene.render.film_transparent=False;scene.render.resolution_percentage=100
scene.render.resolution_x=850;scene.render.resolution_y=480
scene.render.image_settings.file_format="PNG"
scene.render.threads_mode="FIXED";scene.render.threads=3
scene.view_settings.view_transform="AgX"
scene.world.use_nodes=True
bg=scene.world.node_tree.nodes.get('Background')
bg.inputs['Color'].default_value=(.62,.76,.81,1);bg.inputs['Strength'].default_value=.5

def floor():
    bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,-.011))
    m=bpy.data.materials.new("Photographic cyclorama only");m.use_nodes=True
    p=m.node_tree.nodes.get('Principled BSDF');p.inputs['Base Color'].default_value=(.38,.49,.50,1);p.inputs['Roughness'].default_value=.9
    bpy.context.object.data.materials.append(m)
floor()
def area(name,pt,energy,color,size,target):
    d=bpy.data.lights.new(name,"AREA");d.energy=energy;d.color=color;d.shape="DISK";d.size=size
    o=bpy.data.objects.new(name,d);scene.collection.objects.link(o);o.location=pt
    o.rotation_euler=(Vector(target)-o.location).to_track_quat("-Z","Y").to_euler()
area("Big northern window",(-4,3.8,6.0),680,(1,.91,.77),5.0,(0,0,1.1))
area("Sky card",(3,2,4),365,(.68,.88,1),3.7,(0,0,1.1))
area("Warm edge",(1,-4,4.5),460,(1,.85,.66),3.3,(0,0,1.1))
camd=bpy.data.cameras.new("Study");cam=bpy.data.objects.new("Proof camera",camd)
scene.collection.objects.link(cam);scene.camera=cam;camd.clip_start=.025

def view(label,pt,look,scale):
    cam.location=pt;cam.rotation_euler=(Vector(look)-cam.location).to_track_quat("-Z","Y").to_euler()
    camd.type="ORTHO" if scale>0 else "PERSP"
    if scale>0: camd.ortho_scale=scale
    else: camd.lens=abs(scale)
    scene.render.filepath=str(TARGET/(label+".png"));bpy.ops.render.render(write_still=True)

def standard(x): return x/12.92 if x<=.04045 else ((x+.055)/1.055)**2.4
def switch_profile():
    manifest=json.loads((NEW/"material-contract.json").read_text(encoding="utf-8"))
    swapped=set()
    for im in list(bpy.data.images):
        if im.source!="FILE":continue
        fname=Path(bpy.path.abspath(im.filepath)).name
        if fname not in manifest["images"]:continue
        if "trims/vehicles" not in bpy.path.abspath(im.filepath).replace(chr(92),"/"):
            continue
        new=bpy.data.images.load(str(NEW/fname),check_existing=False);new.colorspace_settings.name=im.colorspace_settings.name
        old_sample=tuple(im.pixels[4*1132:4*1132+3]);new_sample=tuple(new.pixels[4*1132:4*1132+3])
        print("Replace",fname,im.colorspace_settings.name,"material refs",im.users,old_sample,new_sample)
        im.user_remap(new);swapped.add(fname)
    assert swapped==set(manifest["images"]),swapped
    painted=0
    for m in bpy.data.materials:
        if not m.name.startswith("Vehicle Exterior Paint "):continue
        key=m.name[len("Vehicle Exterior Paint "):].split(" /")[0]
        if key not in manifest["optional_paint_srgb"]:continue
        rgb=bytes.fromhex(manifest["optional_paint_srgb"][key]);p=m.node_tree.nodes.get("Principled BSDF")
        assert p and not p.inputs["Base Color"].is_linked
        p.inputs["Base Color"].default_value=tuple(standard(v/255.) for v in rgb)+(1.,);painted+=1
    assert painted>=2,painted
    print("In-memory switched",swapped,"+",painted,"paint handles; original GLB untouched.")
def shots(label):
    view(label+"-outside",(-5.3,6.4,3.32),(0,-.05,1.24),6.8)
    view(label+"-detail",(-2.87,4.32,1.74),(-.42,1.38,1.16),2.50)
    # Look from across the bench towards driver-side instruments.
    anchor=next((ob for ob in glb_scene_objects if ob.name=="Camera"),None)
    eye=anchor.matrix_world.translation.copy() if anchor else Vector((-.46,.18,1.74))
    # glTF forward -Z maps to +Y in Blender.
    pos=eye+Vector((.29,-.13,-.02))
    view(label+"-cabin",pos,pos+Vector((-.20,.90,-.27)),-21.)
shots("old");switch_profile();shots("field")
