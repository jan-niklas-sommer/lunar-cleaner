"""E153 material fixture (not game acceptance). Blender background:
blender -b -t 4 --python preview_pbr.py
Generates two images of actual beveled panels with shared PBR atlases.
"""
import bpy
import math
from mathutils import Vector
from pathlib import Path
ROOT=Path(__file__).resolve().parent
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
def image(path,linear=False):
    im=bpy.data.images.load(str(path),check_existing=True)
    im.colorspace_settings.name='Non-Color' if linear else 'sRGB'
    return im

def material(name,folder):
    m=bpy.data.materials.new(name);m.use_nodes=True
    nd=m.node_tree.nodes; lk=m.node_tree.links
    bs=nd.get('Principled BSDF'); bs.inputs['Specular IOR Level'].default_value=.38
    maps={}
    for key in ('base_color','normal','orm'):
        n=nd.new('ShaderNodeTexImage');n.image=image(ROOT/folder/(key+'.png'),key!='base_color')
        n.extension='REPEAT'; n.interpolation='Linear';maps[key]=n
    lk.new(maps['base_color'].outputs['Color'],bs.inputs['Base Color'])
    orm=nd.new('ShaderNodeSeparateColor');lk.new(maps['orm'].outputs['Color'],orm.inputs['Color'])
    lk.new(orm.outputs['Green'],bs.inputs['Roughness']);lk.new(orm.outputs['Blue'],bs.inputs['Metallic'])
    # Blender UV V increases upwards; station mesh/Bevy's V grows downwards.
    sep=nd.new('ShaderNodeSeparateColor');lk.new(maps['normal'].outputs['Color'],sep.inputs['Color'])
    g=nd.new('ShaderNodeMath');g.operation='SUBTRACT';g.inputs[0].default_value=1;lk.new(sep.outputs['Green'],g.inputs[1])
    cmb=nd.new('ShaderNodeCombineColor');lk.new(sep.outputs['Red'],cmb.inputs['Red']);lk.new(g.outputs[0],cmb.inputs['Green']);lk.new(sep.outputs['Blue'],cmb.inputs['Blue'])
    nm=nd.new('ShaderNodeNormalMap');lk.new(cmb.outputs['Color'],nm.inputs['Color']);lk.new(nm.outputs['Normal'],bs.inputs['Normal'])
    return m

def plain(name,color,met=.2,r=.65):
    m=bpy.data.materials.new(name);m.diffuse_color=(*color,1);m.use_nodes=True
    p=m.node_tree.nodes['Principled BSDF'];p.inputs['Base Color'].default_value=(*color,1);p.inputs['Metallic'].default_value=met;p.inputs['Roughness'].default_value=r;return m
trim=material('E153 / station atlas',Path('.'))
dec=material('E153 / painted decals',Path('decals'))
dark=plain('Folded steel supports',(.075,.105,.125),.63,.43)
safety=plain('Signal enamel',(.77,.37,.075),.14,.6)
ground=plain('Worktop',(.056,.075,.087),.08,.7)
def box(name,loc,dimensions,mat,bevel=.012,row=None,mode='top'):
    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)
    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    ob.data.materials.append(mat)
    if row is not None:
        uv=ob.data.uv_layers.active.data
        # The intended face is metre-mapped along the physical long direction.
        # Side walls receive the frame material and thus no stretched primary pattern.
        ob.data.materials.append(dark)
        for p in ob.data.polygons:
            target=(p.normal.z>.5 if mode=='top' else p.normal.y<-.5)
            if not target:
                p.material_index=1
                continue
            for li in p.loop_indices:
                co=ob.data.vertices[ob.data.loops[li].vertex_index].co
                u=(co.x/dimensions[0]+.5) if mat==dec else co.x/1.6+.5
                t=co.y/dimensions[1]+.5 if mode=='top' else .5-co.z/dimensions[2]
                uv[li].uv=(u,1-(row*128+16.5+95*t)/512)
    mod=ob.modifiers.new('Physical folded edge','BEVEL');mod.width=bevel;mod.segments=3
    ob.modifiers.new('Face normal','WEIGHTED_NORMAL')
    return ob
box('Base stage',(0,0,-.17),(4.5,3.8,.22),ground,.03)
# Real separated floor plates, not an overlapping secondary tile surface.
for i in range(5):
    box(f'Deck cassette {i+1}',(0,-1.03+i*.305,0),(3.48,.295,.12),trim,.008,0)
box('Rear load beam',(0,.52,.025),(3.56,.14,.18),trim,.009,1)
box('Apron front',(0,-1.25,-.005),(3.56,.14,.18),trim,.009,1)
for x in (-1.68,1.68):
    box('Post',(x,.65,.82),(.17,.18,1.68),dark,.018)
# Four independent roof/wall faces and visible utility rail.
for i in range(3):
    box(f'Wall cassette {i+1}',(0,.66,.32+i*.32),(3.15,.095,.309),trim,.008,2,'front')
box('Wall cable channel',(0,.59,.22),(3.13,.14,.12),trim,.01,3,'front')
box('Wall upper crossbar',(0,.65,1.42),(3.45,.17,.19),trim,.012,1,'front')
# Actual solid sign plate and three labelled modules; rear faces are dark steel.
box('Homebase enamel',(0,.545,1.68),(2.6,.045,.4875),dec,.008,0,'front')
box('Mounted hardware left',(-.81,.49,1.06),(1.05,.05,.197),dec,.004,1,'front')
box('Mounted hardware right',(.81,.49,1.06),(1.05,.05,.197),dec,.004,2,'front')
box('Thermal legend',(.72,.49,.59),(.95,.05,.178),dec,.005,3,'front')
def area(name,pt,target,power,color,size):
    data=bpy.data.lights.new(name,'AREA');data.energy=power;data.color=color;data.shape='DISK';data.size=size
    obj=bpy.data.objects.new(name,data);bpy.context.collection.objects.link(obj)
    obj.location=pt;obj.rotation_euler=(Vector(target)-obj.location).to_track_quat('-Z','Y').to_euler()
area('Low warm grazing key',(-4.2,-2.5,1.45),(0,.2,.6),650,(1,.82,.62),2.5)
area('Cold overhead softbox',(1.1,1.1,4.7),(0,0,.4),900,(.68,.84,1),3.0)
area('Readability fill',(1.6,-4,2.4),(0,.6,.75),180,(.82,.94,1),3)
world=bpy.context.scene.world;world.use_nodes=True
world.node_tree.nodes['Background'].inputs['Color'].default_value=(.24,.33,.41,1)
world.node_tree.nodes['Background'].inputs['Strength'].default_value=.25
bpy.ops.object.camera_add();cam=bpy.context.object; cam.data.lens=48;bpy.context.scene.camera=cam
scene=bpy.context.scene;scene.render.engine='CYCLES';scene.cycles.device='CPU';scene.cycles.samples=16;scene.cycles.use_denoising=True
scene.render.threads_mode='FIXED';scene.render.threads=4
scene.render.resolution_x=1240;scene.render.resolution_y=920;scene.render.resolution_percentage=100
scene.render.image_settings.file_format='JPEG';scene.render.image_settings.quality=93
scene.view_settings.view_transform='AgX'
for tag,pt,target,lens in [('grazing',(5.0,-6.0,3.4),(0,.0,.78),56),('detail',(2.55,-2.4,1.3),(.55,.28,.8),57)]:
    cam.location=pt; cam.rotation_euler=(Vector(target)-cam.location).to_track_quat('-Z','Y').to_euler();cam.data.lens=lens
    scene.render.filepath=str(ROOT/f'pbr_{tag}.jpg')
    bpy.ops.render.render(write_still=True)
