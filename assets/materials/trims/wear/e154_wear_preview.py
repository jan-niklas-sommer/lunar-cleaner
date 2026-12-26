"""E154 offline CPU-Cycles witness of the new PBR treatment.
This is not an ingame screenshot. It uses the same linear mask and weights.
blender -b --factory-startup -t 2 -P e154_wear_preview.py
"""
from pathlib import Path
import math
import bpy
from mathutils import Vector

folder=Path(__file__).parent
proof=folder.parents[3]/"docs"/"review"/"e154"
proof.mkdir(parents=True,exist_ok=True)
bpy.ops.object.select_all(action="SELECT");bpy.ops.object.delete(use_global=False)
tex=bpy.data.images.load(str(folder/"wear-mask.png"),check_existing=True)
tex.colorspace_settings.name="Non-Color";tex.alpha_mode="CHANNEL_PACKED"
def plain(label,c,r=.55,m=.0):
    mat=bpy.data.materials.new(label);mat.use_nodes=True
    p=mat.node_tree.nodes.get("Principled BSDF");p.inputs["Base Color"].default_value=(*c,1);p.inputs["Roughness"].default_value=r;p.inputs["Metallic"].default_value=m
    return mat
def wrap_material(label,base,roughness,metallic,state,wear=False,soot=False,frost=False,hot=False,wet=False):
    m=plain(label,base,roughness,metallic);nt=m.node_tree;p=nt.nodes.get("Principled BSDF")
    def put(v,socket):
        if isinstance(v,bpy.types.NodeSocket):nt.links.new(v,socket)
        else:socket.default_value=v
    def math_(op,a,b=0.):
        n=nt.nodes.new("ShaderNodeMath");n.operation=op;put(a,n.inputs[0]);put(b,n.inputs[1]);return n.outputs[0]
    def smooth(a,b,v):
        t=math_("DIVIDE",math_("SUBTRACT",v,a),b-a)
        t=math_("MINIMUM",math_("MAXIMUM",t,0.),1.)
        return math_("MULTIPLY",math_("MULTIPLY",t,t),math_("SUBTRACT",3.,math_("MULTIPLY",2.,t)))
    def flerp(a,b,t):
        return math_("ADD",math_("MULTIPLY",a,math_("SUBTRACT",1.,t)),math_("MULTIPLY",b,t))
    def mix(a,b,t):
        n=nt.nodes.new("ShaderNodeMixRGB");n.blend_type="MIX"
        put(t,n.inputs[0]);put(a,n.inputs[1]);put(b,n.inputs[2])
        return n.outputs[0]
    uv=nt.nodes.new("ShaderNodeTexCoord")
    img=nt.nodes.new("ShaderNodeTexImage");img.image=tex;img.interpolation="Linear";nt.links.new(uv.outputs["UV"],img.inputs["Vector"])
    sep=nt.nodes.new("ShaderNodeSeparateColor");nt.links.new(img.outputs["Color"],sep.inputs["Color"])
    scratch,chips,grime=sep.outputs["Red"],sep.outputs["Green"],sep.outputs["Blue"];alpha=img.outputs["Alpha"]
    geo=nt.nodes.new("ShaderNodeNewGeometry")
    nrm=nt.nodes.new("ShaderNodeSeparateXYZ");nt.links.new(geo.outputs["Normal"],nrm.inputs[0])
    generated=nt.nodes.new("ShaderNodeSeparateXYZ");nt.links.new(uv.outputs["Generated"],generated.inputs[0])
    color=(*base,1);r=roughness;metal=metallic
    if wear:
        scrape=math_("MULTIPLY",scratch,.46);chipping=math_("MULTIPLY",chips,.73)
        color=mix(color,(.25,.30,.33,1),chipping);color=mix(color,(.39,.46,.48,1),math_("MULTIPLY",scrape,.55))
        r=flerp(flerp(r,.39,scrape),.57,chipping);metal=flerp(metal,.68,chipping)
    if soot:
        sc=math_("MULTIPLY",state[2],smooth(.30,.82,grime))
        color=mix(color,(.018,.025,.029,1),math_("MULTIPLY",sc,.91))
        r=flerp(r,.84,math_("MULTIPLY",sc,.83));metal=flerp(metal,.08,math_("MULTIPLY",sc,.58))
    if frost:
        fs=math_("MULTIPLY",state[0],math_("MULTIPLY",smooth(.22,.78,nrm.outputs["Z"]),smooth(.30,.71,alpha)))
        color=mix(color,(.68,.79,.86,1),fs);r=flerp(r,.82,fs);metal=flerp(metal,0.,math_("MULTIPLY",fs,.92))
    if wet:
        wd=math_("MULTIPLY",state[3],math_("ADD",.32,math_("MULTIPLY",.68,smooth(.76,.97,alpha))))
        color=mix(color,(0.,0.,0.,1),math_("MULTIPLY",.28,wd));r=flerp(r,.13,wd);metal=math_("MULTIPLY",metal,math_("SUBTRACT",1.,math_("MULTIPLY",.24,wd)))
    if hot:
        # Geometrically analogous terminal lip (generated +X on the swatch,
        # equivalent to forward local -Z in tested game nozzles).
        heat=math_("MULTIPLY",state[1],smooth(.80,1.,generated.outputs["X"]));glow=math_("POWER",heat,3.)
        color=mix(color,(.38,.12,.03,1),math_("MULTIPLY",heat,.32))
        p.inputs["Emission Color"].default_value=(1,.158,.018,1);put(math_("MULTIPLY",3.1,glow),p.inputs["Emission Strength"])
    put(color,p.inputs["Base Color"]);put(r,p.inputs["Roughness"]);put(metal,p.inputs["Metallic"])
    return m

# Same neutral automotive paint on A and B; wear itself causes the difference.
paint=(.33,.16,.055)
neutral=wrap_material("Cold enamel",paint,.43,.24,(0,0,0,0))
worn=wrap_material("Worn enamel",paint,.43,.24,(0,0,0,0),wear=True)
frost=wrap_material("Frost on upper panel",(.06,.13,.18),.45,.29,(.82,0,0,0),wear=True,frost=True)
soot=wrap_material("Soot buildup",(.32,.20,.10),.41,.4,(0,0,.8,0),wear=True,soot=True)
hot=wrap_material("Heated nozzle terminal",(.19,.24,.25),.38,.72,(0,1,.30,0),wear=True,soot=True,hot=True)
wet=wrap_material("Condensing utility pipe",(.13,.21,.23),.53,.61,(0,0,0,.90),wear=True,wet=True)
backing=plain("Graphite display plate",(.018,.034,.045),.6,.27)
steel=plain("Cold machined coupling",(.145,.195,.205),.35,.76)
inside=plain("Deep bore",(.013,.020,.023),.81,.20)
table=plain("Dark studio",(.032,.050,.062),.73,.12)
ink=plain("Caption ink",(.68,.77,.81),.83,.0)
def cube(label,c,size,mat,bevel=.06):
    bpy.ops.mesh.primitive_cube_add(size=1,location=c);o=bpy.context.object;o.name=label;o.dimensions=size
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    b=o.modifiers.new("Physical rolled corners","BEVEL");b.width=bevel;b.segments=4
    o.data.materials.append(mat)
    # Use one coherent UV chart for the test panel top; no face overlap.
    uv=o.data.uv_layers.active
    for poly in o.data.polygons:
        for i in poly.loop_indices:
            p=o.data.vertices[o.data.loops[i].vertex_index].co
            if abs(poly.normal.z)>.4:uv.data[i].uv=((p.x/size[0])+.5,(p.y/size[1])+.5)
    return o
def tube(label,loc,mat,outer=.32,inner=.245,length=1.62):
    # Four rings, annular end caps, real hollow bore; outer has coherent U
    # along length and V around the circumference.
    seg=64;vertices=[];faces=[];kinds=[];uvfaces=[]
    for xx,r in ((-length/2,outer),(length/2,outer),(length/2,inner),(-length/2,inner)):
        for i in range(seg):
            theta=2*math.pi*i/seg;vertices.append((xx,r*math.cos(theta),r*math.sin(theta)))
    for ring in range(4):
        nxt=(ring+1)%4
        for i in range(seg):
            j=(i+1)%seg
            faces.append((ring*seg+i,ring*seg+j,nxt*seg+j,nxt*seg+i))
            kinds.append(0 if ring in (0,1) else 1 if ring==2 else 2)
            v0=i/seg;v1=(i+1)/seg
            if ring==0:uvfaces.append(((0,v0),(0,v1),(1,v1),(1,v0)))
            else:uvfaces.append(((.78,v0),(.78,v1),(1,v1),(1,v0)))
    mesh=bpy.data.meshes.new(label);mesh.from_pydata(vertices,[],faces);mesh.update()
    mesh.materials.append(mat);mesh.materials.append(inside);mesh.materials.append(steel)
    uv=mesh.uv_layers.new(name="UV")
    for p,idx,coords in zip(mesh.polygons,kinds,uvfaces):
        p.material_index=idx;p.use_smooth=idx in (0,1)
        for li,xy in zip(p.loop_indices,coords):uv.data[li].uv=xy
    ob=bpy.data.objects.new(label,mesh);bpy.context.collection.objects.link(ob);ob.location=loc
    return ob
labels=("01 · COLD ENAMEL","02 · ABRADED PAINT","03 · UPPER FROST",
        "04 · SOOT DEPOSIT","05 · HOT TERMINAL LIP","06 · CONDENSATION")
for i,mat in enumerate((neutral,worn,frost,soot,hot,wet)):
    cx=(i%3-1)*2.34;cy=1.12-(i//3)*2.13
    cube(labels[i]+" plinth",(cx,cy,.04),(2.14,1.66,.15),backing,.06)
    if i<4:
        cube(labels[i],(cx,cy,.25),(1.72,1.10,.30),mat,.12)
    else:
        tube(labels[i],(cx,cy,.50),mat,outer=.35,inner=.255,length=1.65)
        # actual separate support saddles; no intersection over face
        for k in (-.55,.55):
            cube("Tube saddle",(cx+k,cy,.15),(.20,.60,.25),steel,.05)
    text=bpy.data.curves.new(labels[i],"FONT");text.body=labels[i];text.size=.117;text.extrude=.0003;text.align_x="LEFT"
    ob=bpy.data.objects.new(labels[i]+" caption",text);bpy.context.collection.objects.link(ob)
    ob.location=(cx-1.0,cy-.72,.122);ob.data.materials.append(ink)
cube("Review tabletop",(0,0,-.17),(8.2,6.6,.30),table,.08)
def light(label,pos,power,tint,size):
    data=bpy.data.lights.new(label,"AREA");data.shape="DISK";data.size=size;data.energy=power;data.color=tint
    ob=bpy.data.objects.new(label,data);bpy.context.collection.objects.link(ob);ob.location=pos;ob.rotation_euler=(Vector((0,0,0))-ob.location).to_track_quat("-Z","Y").to_euler()
light("Long neutral grazing light",(-4.3,1.2,3.8),850,(1,.84,.68),3.)
light("Cold fill",(2.9,-2.5,6.2),550,(.59,.78,1),4.4)
light("Rim reflection",(4.6,3.8,1.8),360,(.71,.86,1),3.)
scene=bpy.context.scene
scene.world.color=(.12,.14,.18)
cam=bpy.data.cameras.new("PBR comparison");ob=bpy.data.objects.new("PBR comparison",cam);bpy.context.collection.objects.link(ob)
ob.location=(2.3,-4.4,8.6);ob.rotation_euler=(Vector((0,0,0))-ob.location).to_track_quat("-Z","Y").to_euler();cam.type="ORTHO";cam.ortho_scale=7.65;scene.camera=ob
scene.render.engine="CYCLES";scene.cycles.device="CPU";scene.cycles.samples=36;scene.cycles.use_denoising=True
scene.render.resolution_x=1280;scene.render.resolution_y=900;scene.render.resolution_percentage=100
scene.render.image_settings.file_format="PNG";scene.render.filepath=str(proof/"wear-pbr-witness.png")
scene.view_settings.view_transform="AgX"
bpy.ops.render.render(write_still=True)
