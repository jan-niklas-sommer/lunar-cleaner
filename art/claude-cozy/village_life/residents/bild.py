"""Bildboegen aus den echten GLBs mit Blender. blender -b --factory-startup -P bild.py -- auftrag.json
Auftrag: {ziel, w, h, spalten, bilder:[{szene:[{glb, clip, t, pos, gier, an, von}], kamera:[px,py,pz,tx,ty,tz,brennwinkel], text, boden}]}. Koordinaten wie glTF (+Y oben, -Z vorn)."""
import bpy, sys, json, math, os
import numpy as np
from mathutils import Matrix, Vector, Quaternion
B = lambda p: Vector((p[0], -p[2], p[1]))
def start(w, h):
    s = bpy.context.scene
    for o in list(bpy.data.objects): bpy.data.objects.remove(o)
    s.render.engine = 'BLENDER_EEVEE_NEXT'; s.eevee.taa_render_samples = 24; s.eevee.use_raytracing = False; s.render.resolution_x, s.render.resolution_y = w, h; s.view_settings.view_transform = 'Khronos PBR Neutral'; s.view_settings.exposure = 0; s.render.fps = 30; s.render.image_settings.file_format = 'PNG'
    W = bpy.data.worlds.new('w'); s.world = W; W.use_nodes = True; W.node_tree.nodes['Background'].inputs[0].default_value = (.62, .80, .92, 1); W.node_tree.nodes['Background'].inputs[1].default_value = .75
    for n, e, r, c, g in (('Sonne', 3.4, (math.radians(48), 0, math.radians(208-250)), (1, .93, .82), .02), ('Fuell', .7, (math.radians(65), 0, math.radians(100)), (.8, .9, 1), .3)): l = bpy.data.lights.new(n, 'SUN'); l.energy = e; l.color = c; l.angle = g; o = bpy.data.objects.new(n, l); o.rotation_euler = r; s.collection.objects.link(o)
    c = bpy.data.cameras.new('K'); o = bpy.data.objects.new('K', c); s.collection.objects.link(o); s.camera = o; c.clip_start = .01
    me = bpy.data.meshes.new('b'); me.from_pydata([(-40, -40, 0), (40, -40, 0), (40, 40, 0), (-40, 40, 0)], [], [(0, 1, 2, 3)]); g = bpy.data.objects.new('Boden', me); m = bpy.data.materials.new('b'); m.use_nodes = True; m.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (.42, .52, .30, 1); m.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = 1; me.materials.append(m); s.collection.objects.link(g); return s, o, g
geladen = {}
def lade(pfad, k):
    if (pfad, k) in geladen: return geladen[pfad, k]
    vor = set(bpy.data.objects); va = set(bpy.data.actions); bpy.ops.import_scene.gltf(filepath=os.path.abspath(pfad), disable_bone_shape=True); neu = [o for o in bpy.data.objects if o not in vor]; w = bpy.data.objects.new('W', None); bpy.context.scene.collection.objects.link(w)
    for o in neu:
        if o.parent is None: o.parent = w
    arm = next((o for o in neu if o.type == 'ARMATURE'), None); ak = {a.name.split('_'+(arm.name if arm else ''))[0].split('.')[0]: a for a in bpy.data.actions if a not in va}; geladen[pfad, k] = (w, neu, arm, ak); return geladen[pfad, k]
def haupt():
    a = json.load(open(sys.argv[sys.argv.index('--')+1], encoding='utf8')); a = a if isinstance(a, list) else [a]; w0 = h0 = None
    for J in a:
        w, h = J.get('w', 460), J.get('h', 520)
        if w0 is None: s, kam, boden = start(w, h); w0 = 1
        s.render.resolution_x, s.render.resolution_y = w, h; sp = J.get('spalten', 4); n = len(J['bilder']); ze = (n+sp-1)//sp; G = np.ones((ze*h, sp*w, 3), np.float32)
        for i, b in enumerate(J['bilder']):
            for v in geladen.values():
                for o in v[1]: o.hide_render = True
            zahl = {}; griffe = {}; bpy.context.scene.frame_set(0)
            for z in b['szene']:
                k = zahl.get(z['glb'], 0); zahl[z['glb']] = k+1; W, neu, arm, ak = lade(z['glb'], k)
                for o in neu: o.hide_render = False
                if arm:
                    arm.animation_data_create()
                    for t in list(arm.animation_data.nla_tracks): arm.animation_data.nla_tracks.remove(t)
                    if z.get('clip'):
                        ac = ak[z['clip']]
                        for o in neu:
                            sl = next((q for q in ac.slots if q.identifier == 'OB'+o.name), None)
                            if sl is None and o is not arm: continue
                            o.animation_data_create(); o.animation_data.action = ac; o.animation_data.action_slot = sl or ac.slots[0]
                    f = z.get('t', 0)*s.render.fps/s.render.fps_base; s.frame_set(int(f), subframe=f-int(f))
                W.matrix_world = Matrix.Translation(B(z.get('pos', (0, 0, 0)))) @ Matrix.Rotation(z.get('gier', 0), 4, 'Z')
            bpy.context.view_layer.update()
            for z in b['szene']:
                if z.get('an'):
                    W, neu, arm, ak = geladen[z['glb'], 0]; V = geladen[z['von'], 0]; g = next(o for o in V[1] if o.name.split('.')[0] == z['an']) if any(o.name.split('.')[0] == z['an'] for o in V[1]) else None
                    if g is not None: M = g.matrix_world
                    else: pb = V[2].pose.bones[z['an']]; M = V[2].matrix_world @ pb.matrix; M = M @ (pb.bone.matrix_local.inverted() @ pb.bone.matrix_local) 
                    W.matrix_world = M
            boden.hide_render = b.get('boden', 0) is None; boden.location.z = b.get('boden') or 0
            k = b['kamera']; p, t = B(k[:3]), B(k[3:6]); kam.location = p; kam.rotation_euler = (t-p).to_track_quat('-Z', 'Y').to_euler(); kam.data.angle = math.radians(k[6] if len(k) > 6 else 30)
            pf = os.path.join(bpy.app.tempdir, 'x.png'); s.render.filepath = pf; bpy.ops.render.render(write_still=True); im = bpy.data.images.load(pf); q = np.empty(w*h*4, np.float32); im.pixels.foreach_get(q); bpy.data.images.remove(im); q = q.reshape(h, w, 4)[..., :3]; y = (ze-1-i//sp)*h; x = (i % sp)*w; G[y:y+h, x:x+w] = q
        im = bpy.data.images.new('g', sp*w, ze*h); im.pixels.foreach_set(np.concatenate([G, np.ones((*G.shape[:2], 1), np.float32)], -1).ravel()); im.filepath_raw = os.path.abspath(J['ziel']); im.file_format = 'JPEG'; bpy.context.scene.render.image_settings.quality = 88; im.save(quality=J.get('q', 86)); bpy.data.images.remove(im); print('BOGEN', J['ziel'], flush=True)
haupt()
