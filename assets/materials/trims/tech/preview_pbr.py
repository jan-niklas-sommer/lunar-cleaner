"""E151 material proof on decorative art swatches, not in-game QA."""
from pathlib import Path
import math
import bpy
from mathutils import Vector
ROOT=Path(__file__).resolve().parent
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
def mat(name,light=(0,0,0),strength=0):
    m=bpy.data.materials.new(name);m.use_nodes=True;n=m.node_tree.nodes;l=m.node_tree.links;bs=n.get('Principled BSDF')
    maps={}
    for key in ('base_color','normal','orm','emissive'):
        src=n.new('ShaderNodeTexImage');src.image=bpy.data.images.load(str(ROOT/(key+'.png')),check_existing=True)
        src.image.colorspace_settings.name='Non-Color' if key in ('normal','orm') else 'sRGB'
        src.extension='REPEAT';maps[key]=src
    l.new(maps['base_color'].outputs['Color'],bs.inputs['Base Color'])
    orm=n.new('ShaderNodeSeparateColor');l.new(maps['orm'].outputs['Color'],orm.inputs['Color'])
    l.new(orm.outputs['Green'],bs.inputs['Roughness']);l.new(orm.outputs['Blue'],bs.inputs['Metallic'])
    sep=n.new('ShaderNodeSeparateColor');l.new(maps['normal'].outputs['Color'],sep.inputs['Color'])
    inv=n.new('ShaderNodeMath');inv.operation='SUBTRACT';inv.inputs[0].default_value=1;l.new(sep.outputs['Green'],inv.inputs[1])
    combine=n.new('ShaderNodeCombineColor');l.new(sep.outputs['Red'],combine.inputs['Red']);l.new(inv.outputs[0],combine.inputs['Green']);l.new(sep.outputs['Blue'],combine.inputs['Blue'])
    nm=n.new('ShaderNodeNormalMap');l.new(combine.outputs['Color'],nm.inputs['Color']);l.new(nm.outputs['Normal'],bs.inputs['Normal'])
    color=n.new('ShaderNodeMixRGB');color.blend_type='MULTIPLY';color.inputs[0].default_value=1;color.inputs[2].default_value=(*light,1);l.new(maps['emissive'].outputs['Color'],color.inputs[1]);l.new(color.outputs['Color'],bs.inputs['Emission Color']);bs.inputs['Emission Strength'].default_value=strength
    return m
def plain(name,rgb,m=.5,r=.5):
    x=bpy.data.materials.new(name);x.use_nodes=True;b=x.node_tree.nodes['Principled BSDF'];b.inputs['Base Color'].default_value=(*rgb,1);b.inputs['Metallic'].default_value=m;b.inputs['Roughness'].default_value=r;return x
off=mat('Atlas passive')
cyan=mat('Atlas telemetry',(.13,.75,.9),3.7)
violet=mat('Atlas marker',(.55,.22,1),3.4)
dark=plain('Actual structural support',(.04,.06,.085),.65,.43)
table=plain('Sample stage',(.045,.065,.09),.16,.65)
def box(name,loc,dimensions,material,row=None):
    bpy.ops.mesh.primitive_cube_add(size=1,location=loc);ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions;bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    ob.data.materials.append(material)
    if row is not None:
        ob.data.materials.append(dark)
        for p in ob.data.polygons:
            if p.normal.z<.5:p.material_index=1;continue
            for li in p.loop_indices:
                a=ob.data.vertices[ob.data.loops[li].vertex_index].co
                u=a.x/dimensions[0]+.5;v=.5+a.y/dimensions[1]
                ob.data.uv_layers.active.data[li].uv=(u,1-(row*128+16.5+95*v)/512)
    b=ob.modifiers.new('Physical edges','BEVEL');b.width=.012;b.segments=3;ob.modifiers.new('Normals','WEIGHTED_NORMAL');return ob
def ring(name,origin,material):
    # A purely ornamental continuous band backed by a dark display sample cylinder.
    n=64;r=.34;z0=.11;z1=.35;verts=[];polys=[]
    for i in range(n+1):
        a=2*math.pi*i/n
        verts.extend([(origin[0]+r*math.cos(a),origin[1]+r*math.sin(a),z) for z in (z0,z1)])
        if i<n:polys.append((2*i,2*i+2,2*i+3,2*i+1))
    mesh=bpy.data.meshes.new(name);mesh.from_pydata(verts,[],polys);mesh.update();ob=bpy.data.objects.new(name,mesh);bpy.context.collection.objects.link(ob);ob.data.materials.append(material)
    uv=mesh.uv_layers.new()
    for i,p in enumerate(mesh.polygons):
        p.use_smooth=True
        for li,(u,v) in zip(p.loop_indices,((i/n,1),((i+1)/n,1),((i+1)/n,0),(i/n,0))):uv.data[li].uv=(u,1-(3*128+16.5+95*v)/512)
    bpy.ops.mesh.primitive_cylinder_add(vertices=64,radius=r-.006,depth=.46,location=(*origin,.23))
    cap=bpy.context.object;cap.name='Solid backing for finish swatch';cap.data.materials.append(dark)
    mod=cap.modifiers.new('Rounded ends','BEVEL');mod.width=.028;mod.segments=3;cap.modifiers.new('Weighted normals','WEIGHTED_NORMAL')
box('Test plinth',(0,0,-.08),(3.25,2.25,.16),table)
box('Inspection plate',(-.2,.65,.075),(1.72,.34,.15),off,0)
box('Ceramic finish strip',(-.2,.28,.075),(1.72,.34,.15),off,2)
box('Inactive optical strip',(-.2,-.09,.075),(1.72,.34,.15),off,1)
box('Active optical strip',(-.2,-.46,.075),(1.72,.34,.15),cyan,1)
ring('Inactive art ring',(.99,.48),off);ring('Active art ring',(.99,-.48),violet)
def light(name,pt,target,power,c,size):
    data=bpy.data.lights.new(name,'AREA');data.energy=power;data.color=c;data.size=size;obj=bpy.data.objects.new(name,data);bpy.context.collection.objects.link(obj);obj.location=pt;obj.rotation_euler=(Vector(target)-obj.location).to_track_quat('-Z','Y').to_euler()
light('Cool key',(-2.2,-1.7,3.8),(0,0,0),570,(.73,.91,1),3.5)
light('Warm grazing edge',(3.7,0,1.3),(0,0,0),420,(1,.79,.60),1.6)
world=bpy.context.scene.world;world.use_nodes=True;world.node_tree.nodes['Background'].inputs['Color'].default_value=(.24,.32,.4,1);world.node_tree.nodes['Background'].inputs['Strength'].default_value=.22
bpy.ops.object.camera_add(location=(3.25,-4.4,4.35));cam=bpy.context.object;cam.rotation_euler=(Vector((0,0,.1))-cam.location).to_track_quat('-Z','Y').to_euler();cam.data.lens=55
s=bpy.context.scene;s.camera=cam;s.render.engine='CYCLES';s.cycles.samples=16;s.cycles.use_denoising=True;s.render.threads_mode='FIXED';s.render.threads=4;s.render.resolution_x=1180;s.render.resolution_y=920;s.render.resolution_percentage=100;s.render.image_settings.file_format='JPEG';s.render.image_settings.quality=93;s.view_settings.view_transform='AgX';s.render.filepath=str(ROOT/'pbr_grazing.jpg');bpy.ops.render.render(write_still=True)
