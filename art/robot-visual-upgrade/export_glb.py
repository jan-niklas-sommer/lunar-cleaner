"""Self-contained glTF 2.0. One mesh per moving assembly. Standard library only."""

import functools
import json
import math
import struct
import zlib

from forge import FINISH, FINISHES, TAU, X, Y, Z, cross, dot, mul, norm, rgba, sub


def png(w, h, scanlines):
    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    header = struct.pack(">2I5B", w, h, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(b"".join(b"\x00" + line for line in scanlines), 9))
        + chunk(b"IEND", b"")
    )


@functools.lru_cache(None)
def tread_maps():
    """32 chevron shoes on a continuous, scrollable strip, including rolled edges."""
    w, h = 1024, 128

    def height(u, v):
        row = abs((u - 0.38 * abs(v - 0.5) + 0.5) % 1.0 - 0.5)
        shoulder = min(1.0, (min(v, 1.0 - v) - 0.025) * 23.0)
        pad = min(1.0, (0.418 - row) * 11.0)
        nick = min(1.0, (abs(row - 0.16) - 0.009) * 32.0) if 0.16 < v < 0.84 else 1.0
        return max(0.0, min(pad, shoulder)) * (0.88 + 0.12 * max(0.0, nick))

    diffuse, normals = [], []
    for j in range(h):
        d, n = bytearray(), bytearray()
        for i in range(w // 32):
            u, v = (i + 0.5) * 32 / w, (j + 0.5) / h
            f = height(u, v)
            col = [round(a + f * b) for a, b in zip((22, 28, 44), (28, 36, 44))]
            dx = height(u - 32 / w, v) - height(u + 32 / w, v)
            dy = height(u, v + 1 / h) - height(u, v - 1 / h)
            d.extend(col)
            n.extend(round(127.5 * (1 + x)) for x in norm((dx * 1.6, dy * 2.12, 1.0)))
        diffuse.append(bytes(d) * 32)
        normals.append(bytes(n) * 32)
    return png(w, h, diffuse), png(w, h, normals)


def mapped(p, n, axis):
    # Planar charts for non-textured enamel. Split at the projection seams.
    u, v = ((Z, Y), (X, Z), (X, Y))[axis]
    t = norm(sub(u, mul(n, dot(n, u))))
    if dot(t, t) < 0.99:
        t = norm(cross(n, v))
    w = 1 if dot(cross(n, t), v) >= 0 else -1
    return ((dot(p, u) + 1.0) * 0.5, (dot(p, v) + 1.0) * 0.5), t + (w,)


def belt_uv(p, n):
    # glTF U=0 is the front wheel's lowest support point. The texture must
    # never reverse at a seam, irrespective of the machine's side.
    x, y, z = p
    r, a = 0.17, 0.31
    length = 4 * a + TAU * r
    if z < -a - 1e-8:
        distance = 4 * a + math.pi * r + r * math.atan2(-z - a, y - r)
    elif z > a + 1e-8:
        distance = 2 * a + r * math.atan2(z - a, r - y)
    elif y > r:
        distance = 3 * a + math.pi * r - z
    else:
        distance = z + a
    return (distance / length, 0.5 + (abs(x) - 0.369) / 0.192), norm(cross(n, X)) + (-1.0 if x > 0 else 1.0,)


def attributes(model, node):
    buckets = {}
    for color, corners in model.nodes[node]["prims"].items():
        name = FINISH.get(color, "Enamel")
        if name not in buckets:
            buckets[name] = ({}, [])
        verts, indices = buckets[name]
        for j in range(0, len(corners), 3):
            tri = corners[j : j + 3]
            face = cross(sub(tri[1][0], tri[0][0]), sub(tri[2][0], tri[0][0]))
            axis = max(range(3), key=lambda k: round(abs(face[k]), 13))
            for p, n in tri:
                if color == "tread":
                    uv, tangent = belt_uv(p, n)
                    if uv[0] < 0.01 and sum(c[0][2] for c in tri) < -0.93 - 1e-7:
                        uv = (1.0 + uv[0], uv[1])
                else:
                    uv, tangent = mapped(sub(p, model.origins[node]), n, axis)
                local = mul(sub(p, model.origins[node]), model.unit)
                # Share roller and burner geometry across stations. Refer
                # directional pigment variation to that assembly, not to the
                # whole bar, otherwise instance colours defeat instancing.
                tint = rgba(color, (local[0] / model.unit, p[1], local[2] / model.unit), n)
                # Round only the lookup key: consistent seams without coordinate drift.
                key = tuple(round(v, 7) for v in (*local, *n, *tangent, *uv)) + tint
                index = verts.setdefault(key, len(verts))
                indices.append(index)
    return buckets


def write(model, path):
    """Same nodes and surfaces in Blender and Bevy. Instances share identical buffers."""
    bin_data = bytearray()
    accessors, views, nodes, meshes, mats = [], [], [], [], []
    keys = list(model.order)
    primitive_cache = {}
    mesh_cache = {}

    def block(data, target=None):
        bin_data.extend(b"\0" * (-len(bin_data) % 4))
        v = {"buffer": 0, "byteLength": len(data), "byteOffset": len(bin_data)}
        if target:
            v["target"] = target
        views.append(v)
        bin_data.extend(data)
        return len(views) - 1

    def accessor(data, size, fmt="f", *, bounds=False, target=34962):
        pack = struct.Struct("<" + str(size) + fmt).pack
        raw = b"".join(pack(*row) for row in data)
        a = {
            "bufferView": block(raw, target),
            "componentType": {"f": 5126, "B": 5121, "H": 5123, "I": 5125}[fmt],
            "type": "SCALAR" if size == 1 else "VEC" + str(size),
            "count": len(data),
        }
        if fmt == "B":
            a["normalized"] = True
        if bounds:
            values = list(zip(*struct.iter_unpack("<" + str(size) + fmt, raw)))
            a.update(min=list(map(min, values)), max=list(map(max, values)))
        accessors.append(a)
        return len(accessors) - 1

    def mat(name):
        for i, value in enumerate(mats):
            if name == value["name"]:
                return i
        metal, rough, emit = FINISHES[name]
        f = [0.34, 0.80, 0.68, 1.0] if name == "Status" else [1.0, 1.0, 1.0, 1.0]
        p = {"metallicFactor": metal, "roughnessFactor": rough, "baseColorFactor": f}
        row = {"name": name, "pbrMetallicRoughness": p}
        if emit:
            row["emissiveFactor"] = emit
        if name == "Tread":
            p["baseColorTexture"] = {"index": 0}
            row["normalTexture"] = {"index": 1}
        mats.append(row)
        return len(mats) - 1

    def primitive(name, vertices, indices):
        key = (name, tuple(vertices.keys()), tuple(indices))
        if key in primitive_cache:
            return primitive_cache[key]
        verts = list(vertices)

        def attr(a, b, fmt="f", bounds=False):
            return accessor([v[a:b] for v in verts], b - a, fmt, bounds=bounds)

        p = {
            "attributes": {
                "POSITION": attr(0, 3, bounds=True),
                "NORMAL": attr(3, 6),
                "TANGENT": attr(6, 10),
                "TEXCOORD_0": attr(10, 12),
                "COLOR_0": attr(12, 16, "B"),
            },
            "indices": accessor([(i,) for i in indices], 1, "H" if len(verts) < 65535 else "I", target=34963),
            "material": mat(name),
        }
        primitive_cache[key] = p
        return p

    for key in keys:
        src = model.nodes[key]
        node = {"name": model.labels[key]}
        if dot(src["at"], src["at"]) > 1e-16:
            node["translation"] = mul(src["at"], model.unit)
        children = [i for i, k in enumerate(keys) if model.nodes[k]["parent"] == key]
        if children:
            node["children"] = children
        parts = attributes(model, key)
        if parts:
            primitives = [primitive(k, *v) for k, v in parts.items()]
            desc = tuple(p["indices"] for p in primitives)
            if desc not in mesh_cache:
                mesh_cache[desc] = len(meshes)
                meshes.append({"name": "Casting_" + key, "primitives": primitives})
            node["mesh"] = mesh_cache[desc]
        nodes.append(node)
    images = [
        {"bufferView": block(data), "mimeType": "image/png", "name": name}
        for data, name in zip(tread_maps(), ("Laufprofil", "Lamellen"))
    ]
    binary_size = len(bin_data)
    bin_data.extend(b"\0" * (-binary_size % 4))
    gltf = {
        "asset": {
            "version": "2.0",
            "generator": "Eisplanet / art/robot-visual-upgrade",
            "copyright": "Eisplanet, originale Geometrie und Materialien",
        },
        "scene": 0,
        "scenes": [{"nodes": [0], "name": path.stem}],
        "nodes": nodes,
        "materials": mats,
        "meshes": meshes,
        "accessors": accessors,
        "images": images,
        "samplers": [{"wrapS": 10497, "wrapT": 33071, "minFilter": 9987, "magFilter": 9729}],
        "textures": [{"sampler": 0, "source": i} for i in range(len(images))],
        "bufferViews": views,
        "buffers": [{"byteLength": binary_size}],
    }
    data = json.dumps(gltf, separators=(",", ":"), allow_nan=False).encode()
    data += b" " * (-len(data) % 4)
    header = struct.pack("<4sIII4s", b"glTF", 2, len(data) + len(bin_data) + 28, len(data), b"JSON")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(header + data + struct.pack("<I4s", len(bin_data), b"BIN\0") + bin_data)
    count = sum(len(prim) // 3 for n in model.nodes.values() for prim in n["prims"].values())
    draws = sum(len(meshes[node["mesh"]]["primitives"]) for node in nodes if "mesh" in node)
    print(f"{path.name}: {count:,} triangles, {draws} primitives, {path.stat().st_size:,} bytes")
