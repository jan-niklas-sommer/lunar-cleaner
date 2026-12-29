"""Abnahme der sechs Roboter-GLBs. Aufruf und Grenzen siehe README.md."""

import argparse
import hashlib
import json
import struct
import sys
import tomllib
import zlib
from collections import defaultdict
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
BOTS = ROOT / "assets/models/bots"
E240 = ROOT / "art/claude-cozy/infrastructure"
sys.dont_write_bytecode = True
sys.path[:0] = [str(HERE), str(E240)]
from contact import Surface, disconnected, dot, parallel_faces, topology
from geo import acc, load, matrizen, welt
from motion import check_belts, sweep


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def read_glb(path):
    raw = path.read_bytes()
    magic, version, total, n, tag = struct.unpack_from("<4sIII4s", raw)
    need((magic, version, total, tag) == (b"glTF", 2, len(raw), b"JSON"), "GLB header")
    size, tag = struct.unpack_from("<I4s", raw, 20 + n)
    need(tag == b"BIN\0" and len(raw) == 28 + n + size and not (n % 4 or size % 4), "GLB binary length")
    doc = json.loads(raw[20 : 20 + n])
    need(doc.get("scene", 0) == 0 and len(doc["scenes"]) == 1, "Scene #0")
    need(len(doc["buffers"]) == 1 and "uri" not in doc["buffers"][0], "external buffers")
    need(not doc.get("skins") and not doc.get("extensionsRequired"), "unsupported GLB dependency")
    length = doc["buffers"][0]["byteLength"]
    need(0 <= size - length <= 3, "BIN padding")
    for v in doc["bufferViews"]:
        need(
            v["buffer"] == 0
            and v.get("byteOffset", 0) >= 0
            and v.get("byteOffset", 0) + v["byteLength"] <= length,
            "bufferView bounds",
        )
    for a in doc["accessors"]:
        view = doc["bufferViews"][a["bufferView"]]
        step = {5121: 1, 5123: 2, 5125: 4, 5126: 4}[a["componentType"]]
        width = step * {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        stride = view.get("byteStride", width)
        offset = a.get("byteOffset", 0)
        need(
            a["count"] > 0
            and width <= stride
            and offset >= 0
            and "sparse" not in a
            and (view.get("byteOffset", 0) + offset) % step == 0
            and offset + (a["count"] - 1) * stride + width <= view["byteLength"],
            "accessor bounds",
        )
    return doc, raw[28 + n :], hashlib.sha256(raw).hexdigest()


def model_info(path):
    d, b = load(str(path))
    t = np.concatenate([g for _, _, g in welt((d, b))]).reshape(-1, 3)
    return {
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "triangles": len(t) // 3,
        "radius_m": float(np.linalg.norm(t[:, [0, 2]], axis=1).max()),
        "y_min_m": float(t[:, 1].min()),
        "y_max_m": float(t[:, 1].max()),
    }


def anchors(d, original, size):
    nodes = d["nodes"]
    names = [n["name"] for n in nodes]
    parent, stack = {}, [(None, k) for k in d["scenes"][0]["nodes"]]
    while stack:
        p, i = stack.pop()
        need(0 <= i < len(nodes) and i not in parent, f"invalid graph at node {i}")
        parent[i] = p
        n = nodes[i]
        need("matrix" not in n, f"expected local TRS: {names[i]}")
        need(
            np.isfinite(n.get("translation", [0])).all()
            and np.allclose(n.get("rotation", [0, 0, 0, 1]), [0, 0, 0, 1])
            and np.allclose(n.get("scale", [1, 1, 1]), [1, 1, 1]),
            f"non-rest TRS: {names[i]}",
        )
        stack.extend((i, k) for k in n.get("children", []))
    need(len(parent) == len(nodes), "nodes outside Scene #0")
    pose = matrizen(d)

    def indexed(doc, world):
        result = defaultdict(list)
        for i, n in enumerate(doc["nodes"]):
            if (
                n["name"].startswith(
                    (
                        "Ground",
                        "WheelSpin_",
                        "Status signal_",
                        "NozzlePivot",
                        "Nozzle_",
                        "Joint_Signal",
                        "Effect",
                    )
                )
                or n["name"] == "Nozzle"
            ):
                result[n["name"]].append(tuple(world[i][:3, 3]))
        return {k: sorted(v) for k, v in result.items()}

    old, new = indexed(original, matrizen(original)), indexed(d, pose)
    need(set(old) == set(new), f"old/new anchor mismatch: {set(old) ^ set(new)}")
    for name in old:
        need(
            len(old[name]) == len(new[name]) and np.allclose(old[name], new[name], atol=1e-6, rtol=0),
            f"anchor: {name}",
        )
    centers = {}
    groups = {"Ground", "BodySpring", "Blink_L", "Blink_R"}
    groups.update(k for k in old if k.startswith("WheelSpin_"))

    def joint(k, root=None, at=None):
        need(names.count(k) == 1, f"missing or duplicate joint: {k}")
        i = names.index(k)
        actual = names[parent[i]] if parent[i] is not None else None
        need(actual == root, f"parent of {k}: {actual}, expected {root}")
        if at is not None:
            need(
                np.allclose(nodes[i].get("translation", [0] * 3), at, atol=1e-6, rtol=0),
                f"local translation: {k}",
            )
        centers[k] = pose[i][:3, 3] / size

    joint("Ground")
    joint("Effect", "Ground")
    joint("Joint_Signal", "Ground")
    joint("BodySpring", "Ground", np.array([0, 0.39, 0.04]) * size)
    for k in ("Blink_L", "Blink_R"):
        joint(k, "BodySpring")
    for k in sorted(groups):
        if k.startswith("WheelSpin_"):
            joint(k, "Ground")
    for s in ["", "_2", "_3"] if "NozzlePivot_2" in old else [""]:
        y, p = "NozzleYaw" + s, "NozzlePivot" + s
        joint(y, "Ground", old[p][0])
        joint(p, y, (0, 0, 0))
        joint("Nozzle" + s, p, (0, 0, -0.23 * size))
        joint("HeatOutlet" + s, p, (0, 0, -0.165 * size))
        groups.update((y, p))
    group = {}
    for i, n in enumerate(nodes):
        if names[i].startswith("Status signal_"):
            need(
                parent[i] is not None and names[parent[i]] == "BodySpring", f"unsprung status light: {names[i]}"
            )
        if "mesh" not in n:
            continue
        j = i
        while j is not None and names[j] not in groups:
            j = parent[j]
        need(j is not None, f"mesh outside robot root: {names[i]}")
        group[i] = names[j]
    need(set(group.values()) == groups, f"joint without geometry: {groups - set(group.values())}")
    return group, centers, pose, sum(map(len, old.values()))


def tread_textures(d, b, mats):
    """Die Kette wird in U angetrieben und muss in U wiederholen."""
    m = mats["Tread"]
    maps = {}
    for role, binding in (
        ("tint", m["pbrMetallicRoughness"]["baseColorTexture"]),
        ("normal", m["normalTexture"]),
    ):
        texture = d["textures"][binding["index"]]
        sampler = d["samplers"][texture["sampler"]]
        need(
            sampler.get("wrapS", 10497) == 10497 and binding.get("texCoord", 0) == 0,
            "tread needs repeating U on UV0",
        )
        image = d["images"][texture["source"]]
        need(image["mimeType"] == "image/png" and "uri" not in image, "tread image not embedded")
        v = d["bufferViews"][image["bufferView"]]
        start = v.get("byteOffset", 0)
        raw = b[start : start + v["byteLength"]]
        need(raw[:8] == b"\x89PNG\r\n\x1a\n", "PNG header")
        pos = 8
        chunks = []
        while pos < len(raw):
            length, kind = struct.unpack_from(">I4s", raw, pos)
            end = pos + 8 + length
            need(struct.unpack_from(">I", raw, end)[0] == zlib.crc32(raw[pos + 4 : end]), "PNG CRC")
            chunks.append(kind)
            pos = end + 4
        need(chunks[0] == b"IHDR" and b"IDAT" in chunks and chunks[-1] == b"IEND", "PNG chunks")
        maps[role] = hashlib.sha256(raw).hexdigest()
    need(maps["tint"] != maps["normal"], "tread color and normal map identical")
    return maps


def primitive(d, b, p, name):
    need(p.get("mode", 4) == 4, "expected triangles")
    attrs = p["attributes"]
    for k, kind in (("POSITION", "VEC3"), ("NORMAL", "VEC3"), ("TEXCOORD_0", "VEC2"), ("TANGENT", "VEC4")):
        a = d["accessors"][attrs[k]]
        need(a["type"] == kind and a["componentType"] == 5126, f"bad attribute format: {k}")
    x = acc(d, b, attrs["POSITION"]).astype(float)
    colors = d["accessors"][attrs["COLOR_0"]]
    need(
        colors["type"] == "VEC4" and colors["componentType"] == 5121 and colors["normalized"],
        "expected RGBA8 vertex paint",
    )
    for k, v in attrs.items():
        data = acc(d, b, v)
        need(len(data) == len(x) and np.isfinite(data).all(), f"bad stream: {k}")
    bounds = d["accessors"][attrs["POSITION"]]
    need(
        np.allclose(x.min(0), bounds["min"], atol=1e-6) and np.allclose(x.max(0), bounds["max"], atol=1e-6),
        "position bounds",
    )
    n = acc(d, b, attrs["NORMAL"]).astype(float)
    t = acc(d, b, attrs["TANGENT"]).astype(float)
    need(np.allclose(dot(n, n), 1, atol=0.001), "unit normals")
    need(
        np.allclose(dot(t[:, :3], t[:, :3]), 1, atol=0.001)
        and np.max(np.abs(dot(n, t[:, :3]))) < 0.001
        and (np.abs(t[:, 3]) == 1).all(),
        "orthonormal tangent frame",
    )
    ix = acc(d, b, p["indices"])
    need(ix.ndim == 1 and ix.dtype.kind == "u" and ix.max() < len(x) and len(ix) % 3 == 0, "indices")
    faces = ix.reshape(-1, 3)
    tri = x[faces]
    normals = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    need((np.linalg.norm(normals, axis=1) > 1e-10).all(), "collapsed triangles")
    need((dot(normals, n[faces].mean(1)) > 0).all(), "reversed normals")
    uv = acc(d, b, attrs["TEXCOORD_0"]).astype(float)[faces]
    u, v = (uv[:, 1:] - uv[:, :1]).transpose(1, 0, 2)
    area = u[:, 0] * v[:, 1] - u[:, 1] * v[:, 0]
    need((np.abs(area) > 1e-14).all(), "collapsed UVs")
    if name == "Tread":
        # UV-Ableitungen mit Tangentenrichtung und Händigkeit der
        # tatsächlich von der Normal Map benutzten Basis vergleichen.
        a, b = (tri[:, 1:] - tri[:, :1]).transpose(1, 0, 2)
        du = (v[:, 1:2] * a - u[:, 1:2] * b) / area[:, None]
        dv = (u[:, :1] * b - v[:, :1] * a) / area[:, None]
        frame = t[faces]
        bitan = frame[:, :, 3:] * np.cross(n[faces], frame[:, :, :3])
        need((dot(du[:, None], frame[:, :, :3]) > 0).all(), "tread tangent reversed")
        need((dot(dv[:, None], bitan) > 0).all(), "tread bitangent reversed")
        need(np.ptp(uv[:, :, 0], axis=1).max() < 0.5, "tread UV crosses the wrap seam")
    return tri, len(x)


def status_exposure(model, lamps, errors):
    """Von vorn und hinten muss jede der sechs Lampen einzeln erkennbar sein."""
    visible = 0
    for name, a, b in lamps:
        lens = model.tri[a:b]
        lo, hi = lens.min((0, 1)), lens.max((0, 1))
        target = 0.5 * (lo + hi)
        side = np.sign(target[2])
        target[2] = lo[2] if side < 0 else hi[2]
        for elevation in (15, 30, 45):
            angle = np.radians(elevation)
            view = np.array([0, np.sin(angle), side * np.cos(angle)])
            hit = model.tree.ray_cast(target + 3 * view, -view)[2]
            if hit is None or not a <= hit < b:
                errors.append(f"{name} bei {elevation}° verdeckt, Seite {side:g}")
            else:
                visible += 1
    return visible


def inspect(path, original, reference, size, errors):
    d, b, sha = read_glb(path)
    group, centers, pose, count = anchors(d, original, size)
    mats = {m["name"]: m for m in d["materials"]}
    textures = tread_textures(d, b, mats)
    need(len(mats) == len(d["materials"]), "duplicate material names")
    for m in mats.values():
        pbr = m["pbrMetallicRoughness"]
        factors = [
            *pbr.get("baseColorFactor", []),
            pbr.get("metallicFactor", 1),
            pbr.get("roughnessFactor", 1),
            *m.get("emissiveFactor", []),
        ]
        need(all(0 <= v <= 1 for v in factors), f"PBR values: {m['name']}")
    triangles, parts, labels = [], defaultdict(list), []
    primitives = vertices = 0
    status, lamps, belts = [], [], []
    for i, k in group.items():
        node = d["nodes"][i]
        for p in d["meshes"][node["mesh"]]["primitives"]:
            name = d["materials"][p["material"]]["name"]
            try:
                local, num = primitive(d, b, p, name)
            except (ValueError, KeyError) as e:
                raise ValueError(f"{node['name']} {name}: {e}") from e
            tri = (local + pose[i][:3, 3]) / size
            if name == "Status":
                status.append(node["name"])
                lamps.append((node["name"], len(labels), len(labels) + len(tri)))
            if name == "Tread":
                belts.append(tri)
            vertices += num
            primitives += 1
            triangles.append(tri)
            parts[k].append(tri)
            labels.extend([f"{k}/{name}"] * len(tri))
    need(0 < vertices <= 400000, "E268 vertex budget")
    need(
        sorted(status) == sorted([f"Status signal_{k}" for k in range(3)] * 2),
        "each status lens must carry its own Status primitive",
    )
    need(bool(belts), "missing Tread primitive")
    t = np.concatenate(triangles)
    model = Surface(t)
    exposed = status_exposure(model, lamps, errors)
    need(abs(t[:, :, 1].min()) < 2e-5, f"ground contact: {t[:, :, 1].min() * size:.6f} m")
    flat = t.reshape(-1, 3)
    soles = flat[np.abs(flat[:, 1]) < 2e-5]
    for sign_x in (-1, 1):
        for sign_z in (-1, 1):
            need(
                ((soles[:, 0] * sign_x > 0.2) & (soles[:, 2] * sign_z > 0.1)).any(),
                f"missing track footprint in quadrant {sign_x}/{sign_z}",
            )
    groups, defects = topology(t)
    for kind, n in defects.items():
        if n:
            errors.append(f"{kind}: {n}")
    islands = [Surface(t[groups == g]) for g in np.unique(groups)]
    floating = disconnected(islands)
    for cluster in floating[:10]:
        p = np.mean([0.5 * (s.lo + s.hi) for s in cluster], axis=0)
        selected = np.isin(groups, [islands.index(island) for island in cluster])
        parts_here = ", ".join(sorted(set(np.array(labels)[selected])))
        errors.append(f"getrennte Gruppe {parts_here} mit {len(cluster)} Teilen bei {(p * size).round(5)} m")
    coplanar = defaultdict(float)
    for m, n, area in parallel_faces(t, groups):
        loc = tuple((t[m].mean(0) * size).round(2))
        coplanar[labels[m], labels[n], loc] += area * size * size
    for (a, b, loc), area in sorted(coplanar.items(), key=lambda x: -x[1])[:10]:
        errors.append(f"Flächenüberdeckung: {a} / {b} bei {loc} m, {area * 1e6:.3f} mm²")
    # Der bisherige Import ist für Platzierung und gespeicherte Hülle
    # zuständig. BODY_PAD kommt aus forest_session_robots.rs.
    moving = {k: np.concatenate(v) for k, v in parts.items()}
    gaps, chassis = check_belts(t, groups, labels, size, moving, centers, errors)
    motion = sweep(
        moving, centers, size, reference["radius_m"] + 0.08, reference["y_max_m"] + 0.08, chassis, errors
    )
    stats = {
        "sha256": sha,
        "bytes": path.stat().st_size,
        "triangles": len(t),
        "tread_textures": textures,
        "belt_clearance_mm": gaps,
        "vertices": vertices,
        "primitives": primitives,
        "materials": len(mats),
        "e46_anchors": count,
        "welded_islands": len(islands),
        **defects,
        "status_visible_rays": exposed,
        "detached_groups": len(floating),
        "coplanar_findings": len(coplanar),
        "min_m": (size * t.min((0, 1))).round(6).tolist(),
        "max_m": (size * t.max((0, 1))).round(6).tolist(),
        **motion,
    }
    return stats, mats, centers, silhouettes(model)


def silhouettes(model):
    """Unbeleuchtete Abdeckung derselben vier orthografischen Kameras.

    Nur die Geometrie zählt. Die echte Bevy-Sichtprobe bewertet zusätzlich
    den Übergang, die Materialien und die Lesbarkeit im Raum.
    """
    f = (np.arange(160) + 0.5 - 80) * 0.0125
    xy = np.stack(np.meshgrid(f, f), axis=-1).reshape(-1, 2)
    masks = {}
    for name, direction in (
        ("front", (0, 0, 1)),
        ("side", (1, 0, 0)),
        ("top", (0, -1, 0)),
        ("work", (-1, -0.6, 1.5)),
    ):
        view = direction / np.linalg.norm(direction)
        across = np.cross(view, [0, 1, 0]) if name != "top" else np.array([1.0, 0, 0])
        across /= np.linalg.norm(across)
        rays = xy @ np.array([across, np.cross(across, view)]) + [0, 0.3, -0.14] - 3 * view
        masks[name] = np.array([model.tree.ray_cast(p, view)[0] is not None for p in rays])
        need(masks[name].any(), f"empty silhouette: {name}")
    return masks


def run(argv):
    flags = argparse.ArgumentParser(description=__doc__)
    flags.add_argument("--model", choices=("kleiner_roboter", "grosser_roboter"))
    flags.add_argument("--lod", type=int, choices=range(3))
    flags.add_argument("--report", type=Path)
    args = flags.parse_args(argv)
    results, failed = {}, False
    balance = tomllib.loads((ROOT / "assets/balancing.toml").read_text(encoding="utf-8"))
    for name in ("kleiner_roboter", "grosser_roboter"):
        if args.model and args.model != name:
            continue
        source = BOTS / (name + ".glb")
        spec = balance["eisschichten"]["fahrwerk"]["roboter"][name]
        size = spec["modell_breite_m"]
        original, _ = load(str(source))
        reference = model_info(source)
        rows = results[name] = {"original": reference, "lods": []}
        previous = None
        first_materials, first_anchors, first_masks = {}, {}, {}
        for lod in range(3):
            if args.lod is not None and args.lod != lod:
                continue
            path = BOTS / "arbeitsroboter" / f"{name}_lod{lod}.glb"
            errors = []
            row = {"file": path.relative_to(ROOT).as_posix(), "errors": errors}
            rows["lods"].append(row)
            try:
                values, mats, centers, masks = inspect(path, original, reference, size, errors)
                row.update(values)
                wheel_xz = sorted(
                    tuple(c[[0, 2]] * size) for k, c in centers.items() if k.startswith("WheelSpin_")
                )
                need(
                    len(wheel_xz) == len(spec["aufstand_m"]) == 6
                    and np.allclose(wheel_xz, sorted(spec["aufstand_m"]), atol=1e-6, rtol=0),
                    "wheel anchors differ from aufstand_m",
                )
                if previous is not None:
                    if row["triangles"] >= previous["triangles"]:
                        errors.append("LOD ohne Dreiecksreduktion")
                    if not mats.items() <= first_materials.items():
                        errors.append("Materialänderung gegenüber LOD0")
                    if row["tread_textures"] != previous["tread_textures"]:
                        errors.append("Abweichende Laufbandtexturen")
                    if set(centers) != set(first_anchors) or any(
                        not np.allclose(v, first_anchors[k], atol=1e-6, rtol=0) for k, v in centers.items()
                    ):
                        errors.append("Gelenkänderung gegenüber LOD0")
                    row["silhouette_iou_vs_lod0"] = {
                        k: round(float((m & first_masks[k]).sum() / (m | first_masks[k]).sum()), 5)
                        for k, m in masks.items()
                    }
                else:
                    first_materials, first_anchors, first_masks = mats, centers, masks
                previous = row
            except (ValueError, KeyError, IndexError, OSError, struct.error) as error:
                errors.append(str(error))
            failed |= bool(errors)
            print(path.name, "FAIL" if errors else "OK", row.get("triangles", "-"), "tris", flush=True)
            for error in errors:
                print("  " + error, flush=True)
    if args.report:
        args.report.write_text(json.dumps(results, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    if failed:
        raise RuntimeError("Roboterprüfung fehlgeschlagen")


if __name__ == "__main__":
    run(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
