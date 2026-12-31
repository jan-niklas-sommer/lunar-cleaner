"""Kontaktboegen ueber den echten glTF-Import.  blender -b --factory-startup -t 4 -P schau.py -- auftrag.json
auftrag: {"aus": bild.jpg, "spalten": n, "kachel": [b, h], "schuesse": [{"glb","clip","t"(0..1),"az","el","ziel":[x,y,z],"weite","text"}]}  (glTF-Achsen, Meter)"""
import bpy, json, math, os, sys, tempfile
import numpy as np
from mathutils import Vector
auf = json.load(open(sys.argv[sys.argv.index('--')+1], encoding='utf-8'))
bpy.ops.wm.read_factory_settings(use_empty=True); S = bpy.context.scene
S.render.engine = 'BLENDER_EEVEE_NEXT'; S.eevee.taa_render_samples = auf.get('proben', 24); S.view_settings.view_transform = 'Standard'
B, H = auf.get('kachel', [480, 400]); S.render.resolution_x, S.render.resolution_y = B, H; S.render.image_settings.file_format = 'PNG'
S.eevee.use_shadows = True; S.eevee.use_raytracing = False
w = bpy.data.worlds.new('w'); S.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.62, .74, .86, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .75
def licht(e, rx, rz, c, winkel):
    l = bpy.data.lights.new('s', 'SUN'); l.energy = e; l.color = c; l.angle = winkel; o = bpy.data.objects.new('s', l); o.rotation_euler = (rx, 0, rz); S.collection.objects.link(o)
licht(3.0, math.radians(48), math.radians(148), (1, .93, .80), .06); licht(.5, math.radians(60), math.radians(-40), (.8, .88, 1), .5)
if auf.get('boden', True):
    m = bpy.data.materials.new('b'); m.use_nodes = True; b = m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (.27, .32, .17, 1); b.inputs['Roughness'].default_value = 1
    bpy.ops.mesh.primitive_plane_add(size=60); bpy.context.object.data.materials.append(m)
cam = bpy.data.cameras.new('c'); cam.lens = 85; C = bpy.data.objects.new('c', cam); S.collection.objects.link(C); S.camera = C; cam.clip_start = .01
txt = bpy.data.curves.new('t', 'FONT'); T = bpy.data.objects.new('t', txt); S.collection.objects.link(T); T.parent = C; T.location = (-.205, .205*H/B-.017, -1); txt.size = .018; T.visible_shadow = False
mt = bpy.data.materials.new('t'); mt.use_nodes = True; e = mt.node_tree.nodes['Principled BSDF']; e.inputs['Emission Color'].default_value = (1, 1, 1, 1); e.inputs['Emission Strength'].default_value = 1; e.inputs['Base Color'].default_value = (0, 0, 0, 1); txt.materials.append(mt)
if B < H: cam.sensor_fit = 'HORIZONTAL'
geladen = {}
def lade(p):
    if p in geladen: return geladen[p]
    alt = set(bpy.data.objects); a = set(bpy.data.actions); bpy.ops.import_scene.gltf(filepath=p); O = [o for o in bpy.data.objects if o not in alt]
    geladen[p] = (O, [x for x in bpy.data.actions if x not in a], [o for o in O if o.type == 'ARMATURE']); return geladen[p]
bilder = []; tmp = tempfile.mkdtemp()
for i, s in enumerate(auf['schuesse']):
    O, A, R = lade(s['glb'])
    for p, (o_, _, _) in geladen.items():
        for o in o_: o.hide_render = p != s['glb'] or o.name.startswith('Icosphere')
    for r in R:
        for o in [r]+[c for c in O if c.animation_data]:
            nla = [(st.action, st) for tr in o.animation_data.nla_tracks for st in tr.strips] if o.animation_data else []
            for tr in (o.animation_data.nla_tracks if o.animation_data else []): tr.mute = True
            z = [(a, st) for a, st in nla if a.name.split('_')[0] == s.get('clip') or a.name == s.get('clip')] or [(a, st) for a, st in nla if any(t.name == s.get('clip') for t in o.animation_data.nla_tracks for q in t.strips if q == st)]
            o.animation_data.action = None
            if z:
                a, st = z[0]; o.animation_data.action = a
                if hasattr(o.animation_data, 'action_slot') and st.action_slot: o.animation_data.action_slot = st.action_slot
                f = a.frame_range[0]+s.get('t', 0)*(a.frame_range[1]-a.frame_range[0]); S.frame_set(int(f), subframe=f-int(f))
            elif o == r:
                for b in r.pose.bones: b.matrix_basis.identity()
    x, y, z = s['ziel']; Z = Vector((x, -z, y)); az, el = math.radians(s.get('az', 0)), math.radians(s.get('el', 8)); d = s['weite']*cam.lens/cam.sensor_width
    # az 0 = von vorn, 90 = rechte Flanke
    v = Vector((math.sin(az)*math.cos(el), math.cos(az)*math.cos(el), math.sin(el))); C.location = Z+v*d; C.rotation_euler = (-v).to_track_quat('-Z', 'Y').to_euler(); txt.body = s.get('text', '')
    S.render.filepath = os.path.join(tmp, f'{i}.png'); bpy.ops.render.render(write_still=True); im = bpy.data.images.load(S.render.filepath); q = np.empty(B*H*4, np.float32); im.pixels.foreach_get(q); bilder.append(q.reshape(H, B, 4)[::-1]); bpy.data.images.remove(im)
n = auf.get('spalten', 4); z = -(-len(bilder)//n); G = np.ones((z*H, n*B, 4), np.float32)*.2; G[..., 3] = 1
for i, b in enumerate(bilder): G[i//n*H:(i//n+1)*H, i % n*B:(i % n+1)*B] = b
im = bpy.data.images.new('g', n*B, z*H); im.pixels.foreach_set(G[::-1].ravel()); im.file_format = 'JPEG' if auf['aus'].endswith('jpg') else 'PNG'; im.filepath_raw = auf['aus']; S.render.image_settings.file_format = 'JPEG' if auf['aus'].endswith('jpg') else 'PNG'; S.render.image_settings.quality = auf.get('guete', 88); im.save(filepath=auf['aus'], quality=auf.get('guete', 88)); print('OK', auf['aus'])
