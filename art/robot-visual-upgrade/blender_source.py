"""Generate and reopen editable Blender sources from profiles and Bevy joint captures.

Use Blender 4.5 LTS from the root of the checkout. See README.md for commands.
The animated studio platform is excluded from all runtime GLBs.
"""

import argparse
import csv
import math
import sys
import tempfile
from pathlib import Path

import bpy
from mathutils import Quaternion, Vector

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))
import build
import export_glb

import studio


def take(path, key):
    """Use only the measured local transforms. No second motion calculation."""
    rows = {}
    with path.open(encoding="utf-8", newline="") as stream:
        for record in csv.DictReader(stream):
            assert record["robot"] == key
            rows.setdefault(int(record["frame"]) + 1, {})[record["node"]] = record
    assert list(rows) == list(range(1, 169))
    assert all(r.keys() == rows[1].keys() for r in rows.values())
    return rows


def vec(record, base, directed=False):
    x, y, z = (float(record[base + a]) for a in "xyz")
    return Vector((x, -z if directed else z, y))


def quat(record):
    q = Quaternion((float(record["qw"]), *vec(record, "q", True)))
    return q.normalized()


def limit(obj, axis, low, high):
    stop = obj.constraints.new("LIMIT_ROTATION")
    stop.name = "Mechanischer Anschlag"
    stop.owner_space = "LOCAL"
    stop.use_transform_limit = True
    for letter in "xyz":
        setattr(stop, "use_limit_" + letter, True)
    setattr(stop, "min_" + axis, math.radians(low))
    setattr(stop, "max_" + axis, math.radians(high))
    obj.lock_location = (True,) * 3
    obj.lock_rotation = tuple(letter != axis for letter in "xyz")
    obj.lock_scale = (True,) * 3
    obj.rotation_mode = "XYZ"


def edit_parts(model, large, objects):
    """Recenter each separate pressing once, including linked copies."""
    offsets = {}
    for o in objects:
        if o.type == "MESH":
            mesh = o.data
            if mesh not in offsets:
                centre = sum((Vector(v) for v in o.bound_box), Vector()) / 8
                for vert in mesh.vertices:
                    vert.co -= centre
                mesh.update()
                offsets[mesh] = centre
            o.location += offsets[mesh]
            continue
        o.empty_display_size = 0.023 * model.unit
        o.empty_display_type = "PLAIN_AXES"
        if o.name.startswith("NozzleYaw"):
            angle = 16 if large else 30
            limit(o, "z", -angle, angle)
            o["Funktion"] = "Drehkranz mit Gabel und Schlauch"
        elif o.name.startswith("NozzlePivot"):
            limit(o, "x", -75, 9)
            o["Funktion"] = "Neigung des Brenners im Zapfenlager"
        elif o.name.startswith("HeatOutlet"):
            o.empty_display_type = "ARROWS"
            o["Funktion"] = "VFX an der Mündung, in Blender entlang der lokalen +Y-Achse"
        elif o.name == "Effect":
            o["Funktion"] = "Fester Referenzpunkt für den bestehenden Wirkbereich"
    assert len(offsets) > 60
    assert sum(len(o.data.polygons) for o in objects if o.type == "MESH") == sum(
        len(corners) // 3 for n in model.nodes.values() for corners in n["prims"].values()
    )


def belt_socket():
    """Scroll the same U coordinate for the colour and normal of both tracks."""
    tree = bpy.data.materials["Tread"].node_tree
    tex = [n for n in tree.nodes if n.type == "TEX_IMAGE"]
    assert len(tex) == 2
    # glTF uses REPEAT in U only. Keep the importer's per-map U wrap and
    # clamped V, otherwise the running track freezes at the last texel.
    splits = [n for n in tree.nodes if n.type == "SEPXYZ"]
    assert len(splits) == 2 and all(n.extension == "EXTEND" for n in tex)
    uv, duplicate = (n.inputs[0].links[0].from_node for n in splits)
    assert uv.type == duplicate.type == "UVMAP" and uv.uv_map == duplicate.uv_map
    tree.nodes.remove(duplicate)
    offset = tree.nodes.new("ShaderNodeVectorMath")
    offset.operation = "ADD"
    offset.label = "Kettenweg · gemeinsame U-Verschiebung"
    x = min(n.location.x for n in tree.nodes)
    y = sum(n.location.y for n in splits) / len(splits)
    uv.location = (x - 230, y)
    offset.location = (x, y)
    tree.links.new(uv.outputs["UV"], offset.inputs[0])
    for n in splits:
        tree.links.new(offset.outputs[0], n.inputs[0])
    return offset.inputs[1]


def add_key(obj, path, frame, i=-1):
    assert obj.keyframe_insert(data_path=path, frame=frame, index=i)


def animation(rows, platform, scene):
    """One local action per joint. Unwrap wheel turns and belt U at the seam."""
    scroll = belt_socket()
    last = {}
    old_u = 0.0
    for frame, poses in rows.items():
        for name, row in poses.items():
            obj = platform if name == "Root" else bpy.data.objects[name]
            if name.startswith("Blink_"):
                obj.scale = vec(row, "s")
                add_key(obj, "scale", frame, 2)
            elif name.startswith(("WheelSpin", "NozzleYaw", "NozzlePivot")):
                axis = 2 if name.startswith("NozzleYaw") else 0
                q = quat(row)
                angle = 2 * math.atan2(q[1 + axis], q.w)
                angle += math.tau * round((last.get(name, angle) - angle) / math.tau)
                last[name] = angle
                obj.rotation_mode = "XYZ"
                obj.rotation_euler[axis] = angle
                add_key(obj, "rotation_euler", frame, axis)
            else:
                assert name in ("Root", "BodySpring")
                obj.location = vec(row, "t", True)
                obj.rotation_mode = "QUATERNION"
                q = quat(row)
                if q.dot(last.get(name, q)) < 0:
                    q.negate()
                last[name] = q
                obj.rotation_quaternion = q
                add_key(obj, "location", frame)
                add_key(obj, "rotation_quaternion", frame)
        u = float(poses["Root"]["tread_u"])
        old_u = u + round(old_u - u)
        scroll.default_value[0] = old_u
        add_key(scroll, "default_value", frame, 0)
    for action in bpy.data.actions:
        for curve in action.fcurves:
            for point in curve.keyframe_points:
                point.interpolation = "LINEAR"
    scene.render.fps = 24
    scene.frame_start, scene.frame_end = 1, max(rows)
    for f, name in [
        (1, "Ruhe"),
        (16, "Anfahrt"),
        (49, "Heizen"),
        (121, "Abbremsen"),
        (127, "Aus"),
        (145, "Halt"),
    ]:
        scene.timeline_markers.new(name, frame=f)
    scene.frame_set(1)


def organize(name, objects, platform):
    """Collections isolate the undercarriage, moving heads, and the sprung body."""
    buckets = {}
    scene = bpy.context.scene
    for o in sorted(scene.objects, key=lambda x: x.name):
        names = [p.name for p in (o, o.parent, o.parent.parent if o.parent else None) if p]
        if o == platform:
            key = "00  •  Fahrweg der Aufnahme"
        elif o not in objects:
            key = "90  •  Kamera und Licht"
        elif "BodySpring" in names or any(x.startswith("Status signal") for x in names):
            key = "30  •  Kabine und Anzeigen"
        elif any(x.startswith(("Nozzle", "HeatOutlet")) for x in names):
            key = "20  •  Drehkranz und Brenner"
        elif o.type == "EMPTY" and not o.name.startswith("WheelSpin"):
            key = "01  •  Bezugspunkte"
        else:
            key = "10  •  Fahrwerk und Träger"
        if key not in buckets:
            group = bpy.data.collections.new(key)
            scene.collection.children.link(group)
            buckets[key] = group
        for collection in tuple(o.users_collection):
            collection.objects.unlink(o)
        buckets[key].objects.link(o)
    scene.name = name
    for collection in list(bpy.data.collections):
        if not collection.objects and not collection.children:
            bpy.data.collections.remove(collection)


def configure_view(scene, unit):
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type != "VIEW_3D":
                continue
            space = area.spaces.active
            showcase = screen.name == "Layout"
            space.overlay.show_overlays = not showcase
            space.shading.type = "MATERIAL" if showcase else "SOLID"
            space.shading.color_type = "VERTEX"
            space.shading.show_cavity = True
            space.shading.cavity_type = "BOTH"
            space.clip_start = 0.001
            view = space.region_3d
            view.view_location = (0, 0.08 * unit, 0.30 * unit)
            view.view_rotation = scene.camera.rotation_euler.to_quaternion()
            view.view_distance = 2.45 * unit
            view.view_perspective = "CAMERA" if showcase else "PERSP"
            view.view_camera_zoom = 11.0


def verify(path, rows):
    """Reopen the delivered file. Compare every captured knot after constraints."""
    bpy.ops.wm.open_mainfile(filepath=str(path), load_ui=False)
    scene = bpy.context.scene
    for img in bpy.data.images:
        if img.type == "IMAGE" and img.source == "FILE":
            assert img.packed_file, img.name
    assert scene.render.fps == 24 and scene.frame_end == max(rows)
    nodes = bpy.data.materials["Tread"].node_tree.nodes
    scroll = next(n for n in nodes if n.type == "VECT_MATH" and n.label.startswith("Kettenweg"))
    textures = [n for n in nodes if n.type == "TEX_IMAGE"]
    assert len(textures) == 2
    for tex in textures:
        join = tex.inputs["Vector"].links[0].from_node
        assert join.type == "COMBXYZ" and tex.extension == "EXTEND"
        wrap = join.inputs[0].links[0].from_node
        split = join.inputs[1].links[0].from_node
        assert wrap.operation == "WRAP" and wrap.inputs[0].links[0].from_node == split
        assert split.inputs[0].links[0].from_node == scroll
    max_deviation = 0
    for frame, poses in rows.items():
        scene.frame_set(frame)
        delta_u = scroll.inputs[1].default_value[0] - float(poses["Root"]["tread_u"])
        assert abs(delta_u - round(delta_u)) < 0.00001, (path, frame, delta_u)
        for name, row in poses.items():
            obj = bpy.data.objects["Studiofahrt" if name == "Root" else name]
            p, q, scale = obj.matrix_local.decompose()
            target = quat(row)
            if q.dot(target) < 0:
                q.negate()
            err = max(
                (p - vec(row, "t", True)).length,
                (scale - vec(row, "s")).length,
                max(abs(a - b) for a, b in zip(q, target)),
            )
            assert err < 0.00001, (path, frame, name, err)
            max_deviation = max(err, max_deviation)
    print(f"REOPEN {path.name} · {len(rows)} poses · {len(poses)} nodes · max Δ {max_deviation:.3g}")


def create(key, rows, out):
    large = key == build.MODELS[1]
    model = build.assemble(key, 0, editable=True)
    studio.reset()
    bpy.context.preferences.filepaths.save_version = 0
    with tempfile.TemporaryDirectory() as tmp:
        glb = Path(tmp) / (key + ".glb")
        export_glb.write(model, glb)
        result = bpy.ops.import_scene.gltf(filepath=str(glb), merge_vertices=True, import_pack_images=True)
        assert "FINISHED" in result
    objects = set(bpy.data.objects)
    edit_parts(model, large, objects)
    unit = model.unit
    scene = studio.setup(1600, 32)
    platform = bpy.data.objects.new("Studiofahrt", None)
    scene.collection.objects.link(platform)
    platform.empty_display_size = 0.04 * unit
    bpy.data.objects["Ground"].parent = platform
    cam, aim, lens = studio.CAMERAS["front"]
    scene.render.resolution_y = 900
    scene.camera.data.lens = lens * (0.90 if large else 0.93)
    scene.camera.data.shift_y = -0.031 if large else -0.011
    scene.camera.location = Vector((-cam[0], -cam[1], cam[2])) * unit
    studio.point_at(scene.camera, Vector((-aim[0], -aim[1], aim[2])) * unit)
    scene.camera.parent = platform
    for obj in bpy.data.objects:
        if obj.type == "LIGHT":
            obj.parent = platform
            obj.location *= unit
            obj.data.energy *= unit**2
            obj.data.size *= unit
    organize("Großer Arbeitsroboter" if large else "Kleiner Arbeitsroboter", objects, platform)
    animation(rows, platform, scene)
    configure_view(scene, unit)
    text = bpy.data.texts.new("Lies mich")
    text.write(
        "WALDPLANET  /  " + scene.name + "\n\n"
        "Fahrt und Gelenke stammen aus der Arbeitsprobe des Bevy-Rigs.\n"
        "Leertaste spielt 168 Bilder bei 24 Bildern pro Sekunde ab.\n"
        "Kamera und Licht fahren mit. Die Fahrkurve liegt auf Studiofahrt.\n"
        "In den Sammlungen 10 bis 30 sind die Bauteile einzeln bearbeitbar.\n"
        "Die Gabel dreht lokal um Z, der Brenner lokal um X.\n"
        "Die Mündung trägt HeatOutlet. Das Spiel erzeugt den Wärmestrahl.\n"
        "Materialvorschau oder F12 zeigt Kettenprofil, Metall und Leuchten.\n"
        "Spiel-GLBs aller drei Detailstufen entstehen mit build.py.\n"
    )
    for image in bpy.data.images:
        if image.source == "FILE" and image.packed_file:
            image.filepath_raw = "//" + image.name + ".png"
    bpy.ops.file.pack_all()
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = bpy.data.objects["NozzlePivot"]
    scene.render.filepath = "//probe/"
    print(f"SOURCE {key} · {len(model.parts)} pressings · {len(bpy.data.actions)} actions")
    out.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(out), compress=True, relative_remap=False)
    verify(out, rows)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--klein", type=Path)
    parser.add_argument("--gross", type=Path)
    parser.add_argument("--out", type=Path, default=HERE)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    if not (args.klein or args.gross):
        parser.error("Provide --klein or --gross followed by the corresponding poses.csv")
    for key, path in zip(build.MODELS, (args.klein, args.gross)):
        if not path:
            continue
        rows = take(path, key)
        dest = args.out.resolve() / (key + ".blend")
        if args.verify_only:
            verify(dest, rows)
        else:
            create(key, rows, dest)


if __name__ == "__main__":
    main()
