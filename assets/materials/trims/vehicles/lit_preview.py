"""CPU Cycles material witness for E152; only isolated prep output.
blender -b -t 2 -P lit_preview.py
"""
from pathlib import Path
import math
import bpy
from mathutils import Vector
out=Path(__file__).parent
repo=out.parents[3]
proof=repo/"docs"/"review"/"e152"
proof.mkdir(parents=True,exist_ok=True)
bpy.ops.object.select_all(action="SELECT");bpy.ops.object.delete(use_global=False)
def plain(name, color, rough=.5,metal=0.):
    m=bpy.data.materials.new(name);m.use_nodes=True
    p=m.node_tree.nodes.get("Principled BSDF")
    p.inputs["Base Color"].default_value=(*color,1);p.inputs["Roughness"].default_value=rough;p.inputs["Metallic"].default_value=metal
    return m
m=bpy.data.materials.new("E150-compatible vehicle trim / test");m.use_nodes=True
nt=m.node_tree;p=nt.nodes.get("Principled BSDF")
def tex(name,noncolor=False):
    n=nt.nodes.new("ShaderNodeTexImage");n.image=bpy.data.images.load(str(out/(name+".png")),check_existing=True)
    if noncolor:n.image.colorspace_settings.name="Non-Color"
    n.interpolation="Linear";return n
base=tex("base_color");normal=tex("normal",True);orm=tex("orm",True)
split=nt.nodes.new("ShaderNodeSeparateColor");nt.links.new(orm.outputs["Color"],split.inputs["Color"])
mul=nt.nodes.new("ShaderNodeMixRGB");mul.blend_type="MULTIPLY";mul.inputs["Fac"].default_value=.60;nt.links.new(base.outputs["Color"],mul.inputs[1]);nt.links.new(split.outputs["Red"],mul.inputs[2])
nt.links.new(mul.outputs[0],p.inputs["Base Color"]);nt.links.new(split.outputs["Green"],p.inputs["Roughness"]);nt.links.new(split.outputs["Blue"],p.inputs["Metallic"])
# glTF texture V downward; Blender UV is upward. Convert the preview ONLY,
# to keep a generated tangent-space normal pointed toward the same bevel.
sep=nt.nodes.new("ShaderNodeSeparateColor");nt.links.new(normal.outputs["Color"],sep.inputs["Color"])
inv=nt.nodes.new("ShaderNodeMath");inv.operation="SUBTRACT";inv.inputs[0].default_value=1;nt.links.new(sep.outputs["Green"],inv.inputs[1])
comb=nt.nodes.new("ShaderNodeCombineColor");nt.links.new(sep.outputs["Red"],comb.inputs["Red"]);nt.links.new(inv.outputs[0],comb.inputs["Green"]);nt.links.new(sep.outputs["Blue"],comb.inputs["Blue"])
n=nt.nodes.new("ShaderNodeNormalMap");n.inputs["Strength"].default_value=.65;nt.links.new(comb.outputs["Color"],n.inputs["Color"]);nt.links.new(n.outputs[0],p.inputs["Normal"])
base_mat=plain("Cold powder-coated backing",(.026,.049,.061),.47,.45)
floor_mat=plain("Neutral dark studio",(.032,.050,.065),.71,.12)
def cube(name,center,dim,mat):
    bpy.ops.mesh.primitive_cube_add(size=1,location=center);ob=bpy.context.object;ob.name=name;ob.dimensions=dim;bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    mod=ob.modifiers.new("Rolled perimeter","BEVEL");mod.width=.045;mod.segments=4
    ob.data.materials.append(mat)
    return ob
names=("EPDM COMPRESSION SEALS","WOVEN COMPOSITE","ROUNDED COOLING SLOTS","ROLLED SHEET EDGE")
for i,name in enumerate(names):
    yc=1.35-i*.88
    cube(name+" backing",(0,yc,.05),(4.25,.78,.28),base_mat)
    verts=[];faces=[];uvs=[]
    nx,ny=48,12
    for iy in range(ny+1):
        for ix in range(nx+1):
            u,v=ix/nx,iy/ny
            # Shallow formed surface, not a floating cutout. The edges are seated in backing.
            z=.195+.06*(math.sin(math.pi*v)**2)
            verts.append(((u-.5)*4.07,yc+(v-.5)*.59,z))
            uvs.append((u*2.15,1-(i*128+111.5-v*95)/512))
    for iy in range(ny):
        for ix in range(nx):
            a=iy*(nx+1)+ix;faces.append((a,a+1,a+nx+2,a+nx+1))
    mesh=bpy.data.meshes.new(name);mesh.from_pydata(verts,[],faces);mesh.update();mesh.materials.append(m)
    uv=mesh.uv_layers.new(name="E150 band UV")
    for poly in mesh.polygons:
        poly.use_smooth=True
        for li in poly.loop_indices:uv.data[li].uv=uvs[mesh.loops[li].vertex_index]
    obj=bpy.data.objects.new(name,mesh);bpy.context.collection.objects.link(obj)
    # Label on the display table physical, not texture
    cu=bpy.data.curves.new(name,"FONT");cu.body=name;cu.size=.11;cu.extrude=.0005;cu.align_x="LEFT";label=bpy.data.objects.new(name+" caption",cu);bpy.context.collection.objects.link(label);label.location=(-2.07,yc-.46,.001);label.data.materials.append(plain(name+" ink",(.43,.60,.63),.64))
cube("table",(0,0,-.17),(7,6,.30),floor_mat)
scene=bpy.context.scene
def light(name,position,energy,color,size,target=(0,0,0)):
    d=bpy.data.lights.new(name,"AREA");d.energy=energy;d.color=color;d.shape="DISK";d.size=size;ob=bpy.data.objects.new(name,d);bpy.context.collection.objects.link(ob);ob.location=position;ob.rotation_euler=(Vector(target)-ob.location).to_track_quat("-Z","Y").to_euler()
light("Long neutral grazing key",(-2.6,3.8,2.1),950,(1,.84,.67),2.7)
light("Cool overhead softbox",(2.8,-1.2,5.5),780,(.57,.79,1),3.7)
light("Edge reflection",(-5.3,-1.8,1.9),360,(.55,.8,1),2.5)
scene.world.color=(.14,.18,.23)
cam=bpy.data.cameras.new("Material inspection");ob=bpy.data.objects.new("Material inspection",cam);bpy.context.collection.objects.link(ob)
ob.location=(2.6,-4.5,6.6);ob.rotation_euler=(Vector((0,0,0))-ob.location).to_track_quat("-Z","Y").to_euler();cam.type="ORTHO";cam.ortho_scale=5.8;scene.camera=ob
scene.render.engine="CYCLES";scene.cycles.device="CPU";scene.cycles.samples=32;scene.cycles.use_denoising=True
scene.render.resolution_x=1000;scene.render.resolution_y=860;scene.render.resolution_percentage=100
scene.render.image_settings.file_format="PNG";scene.render.filepath=str(proof/"vehicle-trims-grazing.png")
scene.view_settings.view_transform="AgX"
bpy.ops.render.render(write_still=True)
