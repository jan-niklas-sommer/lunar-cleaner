"""Blender 5.2 CPU/Cycles: actual checked-in GLB geometry + UV; fixed A/B.
Run: blender -b --factory-startup -t 2 -P tools/studio/cozy_trims_tech/proof_blender.py -- <temporary-output-folder>
Swaps only the image references of imported temporary scene materials, never saves a model.
"""
from pathlib import Path
import bpy,sys,math
from mathutils import Vector
ROOT=Path(__file__).resolve().parents[3]
OUT=Path(sys.argv[sys.argv.index('--')+1]);OUT.mkdir(exist_ok=True,parents=True)
def aim(o,t):o.rotation_euler=(Vector(t)-o.location).to_track_quat('-Z','Y').to_euler()
for idx,rel in enumerate(('models/early/bunsenbrenner.glb','models/bots/kleiner_roboter.glb','models/supply/speicher.glb')):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    file=ROOT/'assets'/rel
    bpy.ops.import_scene.gltf(filepath=str(file),import_pack_images=False)
    obs=[o for o in bpy.context.scene.objects if o.type=='MESH']
    pts=[o.matrix_world @ Vector(pt) for o in obs for pt in o.bound_box]
    minp=Vector(map(min,zip(*pts)));maxp=Vector(map(max,zip(*pts)))
    center=(minp+maxp)*.5
    scale=max(maxp-minp);t=center
    if idx==0: t=center+Vector((0,0,.005))
    sc=bpy.context.scene
    bpy.ops.mesh.primitive_plane_add(size=scale*100,location=(center.x,center.y,minp.z-.001*scale))
    mat=bpy.data.materials.new('Studio neutral matte');mat.use_nodes=True;surf=mat.node_tree.nodes.get('Principled BSDF');surf.inputs['Base Color'].default_value=(.105,.15,.145,1);surf.inputs['Roughness'].default_value=.88
    bpy.context.object.data.materials.append(mat)
    for loc,power,size,col in [((-.7,-1.7,2.4),165,2.6,(.96,.98,1)),((1.5,.4,1.6),120,2,(1,.90,.76)),((-.4,1.5,1.1),60,1.5,(.75,.91,1))]:
        bpy.ops.object.light_add(type='AREA',location=center+Vector(loc)*scale);o=bpy.context.object
        o.data.energy=power*.36*scale**2;o.data.shape='DISK';o.data.size=size*scale;o.data.color=col;aim(o,t)
    w=bpy.data.worlds.new('Overcast workbench');sc.world=w;w.use_nodes=True
    nd=w.node_tree.nodes['Background'];nd.inputs[0].default_value=(.51,.59,.63,1);nd.inputs[1].default_value=.36
    direction=[(1.05,1.22,.86),(1.2,-1.7,1.0),(1.2,-1.5,.85)][idx]
    bpy.ops.object.camera_add(location=t+Vector(direction)*scale*2);cam=bpy.context.object;aim(cam,t)
    bpy.context.view_layer.update()
    local=[cam.matrix_world.inverted()@v for v in pts];xs,ys,zs=zip(*local)
    wspan=max(xs)-min(xs);hspan=max(ys)-min(ys)
    # Centre actual projected box, not asymmetric rotated AABB.
    cam.location+=cam.matrix_world.to_quaternion() @ Vector(((max(xs)+min(xs))*.5,(max(ys)+min(ys))*.5,0))
    cam.data.type='ORTHO';cam.data.ortho_scale=max(wspan,hspan*1.50)*1.12;cam.data.clip_start=.0008
    sc.camera=cam;sc.render.engine='CYCLES';sc.cycles.device='CPU';sc.cycles.samples=10;sc.cycles.use_denoising=True
    sc.render.resolution_x=660;sc.render.resolution_y=440;sc.render.resolution_percentage=100
    sc.render.threads_mode='FIXED';sc.render.threads=2;sc.cycles.seed=13;sc.view_settings.view_transform='Khronos PBR Neutral'
    sc.render.image_settings.file_format='PNG'
    def render(key):
        sc.render.filepath=str(OUT/(str(idx)+'-'+key+'.png'));bpy.ops.render.render(write_still=True)
    render('before')
    loaded={};touched=0
    for m in bpy.data.materials:
        if not m.use_nodes:continue
        for n in m.node_tree.nodes:
            if n.type!='TEX_IMAGE' or not n.image:continue
            src=Path(bpy.path.abspath(n.image.filepath)).resolve()
            if src.parent.parent!=(ROOT/'assets/materials/trims').resolve():continue
            family=src.parent.name
            if family not in ('common','tech'):continue
            dst=ROOT/'assets/studio/cozy/trims'/family/src.name
            assert dst.is_file(),dst
            cs=n.image.colorspace_settings.name
            key=(dst,cs)
            if key not in loaded:
                im=bpy.data.images.load(str(dst),check_existing=False);im.colorspace_settings.name=cs;loaded[key]=im
            n.image=loaded[key];touched+=1
    assert touched>=3,(rel,touched,[(im.name,im.filepath) for im in bpy.data.images])
    print('MATCH',rel,touched,len(loaded),flush=True);render('after')
