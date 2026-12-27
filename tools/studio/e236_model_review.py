"""Read-only E236 review manifest. No builds, downloads, game launches, or file writes."""
import argparse
import hashlib
import json
import re
import struct
import sys
import subprocess
import zlib
from pathlib import Path

# Share E167 transform conventions and the E173/E174 full-hierarchy comparison.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from export.glb_manifest import IDENT, is_anchor, matrix, mul
from lint.attachments import compare_anchors

ROOT = Path(__file__).resolve().parents[2]
ART_REV = "731124ef960f86c834d2dbadca7f16e6727b71d1"
VEHICLES = {"g_klasse": "gelaendewagen", "cessna": "buschflugzeug",
            "unimog": "unimog", "hovercraft": "hovercraft", "raumschiff": "raumschiff"}
EARLY = "feuerstock feuerzeug sturmfeuerzeug bunsenbrenner unkrautbrenner doppel_unkrautbrenner".split()
HEAVY = "flammenwerfer grosser_flammenwerfer lava_gun lavawerfer plasmapistole plasmagewehr plasmawerfer".split()
BASE = {"g_klasse", "feuerstock", "feuerzeug"}
SHA = lambda data: hashlib.sha256(data).hexdigest()


def catalog(group):
    for key in [*VEHICLES, *EARLY, *HEAVY]:
        if (group == "base" and key not in BASE) or (group == "new" and key in BASE):
            continue
        model = VEHICLES.get(key, key)
        family = "vehicle" if key in VEHICLES else "tool"
        source = ("art/" if key in VEHICLES else "art/werkzeuge/") + f"{model}/{model}.glb"
        module = ("transport" if key in ("g_klasse", "cessna") else "work") if key in VEHICLES else (
            "early" if key in EARLY else "heavy")
        yield key, model, family, source, module


def unpack(data):
    if len(data) < 28:
        raise ValueError("short GLB")
    magic, version, length, n, typ = struct.unpack_from("<4sIII4s", data)
    if (magic, version, length, typ) != (b"glTF", 2, len(data), b"JSON") or n % 4 or 28+n > len(data):
        raise ValueError("invalid GLB 2.0 JSON header/length")
    count, kind = struct.unpack_from("<I4s", data, 20+n)
    if kind != b"BIN\0" or count <= 0 or count % 4 or 28+n+count != len(data):
        raise ValueError("missing/truncated/extra BIN chunk")
    return json.loads(data[20:20+n])


def scene_stats(doc):
    """Count what Scene0 actually reaches, not orphan meshes/accessors."""
    if doc.get("scene", 0) != 0:
        raise ValueError("default scene is not Scene0")
    nodes, meshes = doc["nodes"], doc["meshes"]
    visited, prims, tris, anchors = set(), 0, 0, set()
    todo = list(doc["scenes"][0]["nodes"])
    while todo:
        i = todo.pop()
        if i in visited or not 0 <= i < len(nodes):
            raise ValueError("cyclic/shared/invalid scene node")
        visited.add(i)
        node = nodes[i]
        todo.extend(node.get("children", []))
        if "mesh" not in node:
            if node.get("name"):
                anchors.add(node["name"])
            continue
        mesh = meshes[node["mesh"]]
        for prim in mesh["primitives"]:
            attributes = prim["attributes"]
            if prim.get("mode", 4) != 4 or not 0 <= prim["material"] < len(doc["materials"]):
                raise ValueError("primitive not material-backed triangles")
            if not all(name in attributes for name in ("POSITION", "NORMAL")):
                raise ValueError("missing positions/normals")
            acc = doc["accessors"][prim["indices"]]
            if acc.get("type") != "SCALAR" or acc["count"] < 3 or acc["count"] % 3:
                raise ValueError("invalid triangle indices")
            tris += acc["count"] // 3
            prims += 1
    if not tris or not prims:
        raise ValueError("Scene0 empty/no drawable primitives")
    return tris, prims, sorted(anchors)


def attachment_contract(doc):
    records, seen = {}, set()
    todo = [(i, "", IDENT) for i in doc["scenes"][0]["nodes"]]
    while todo:
        i, parent, wm = todo.pop()
        if i in seen or not 0 <= i < len(doc["nodes"]):
            raise ValueError("invalid hierarchy in anchor contract")
        seen.add(i)
        n = doc["nodes"][i]
        name = n.get("name", f"node_{i}")
        path = f"{parent}/{name}"
        local = matrix(n)
        world = mul(wm, local)
        if is_anchor(name):
            if name in records:
                raise ValueError(f"duplicate contractual anchor: {name}")
            records[name] = [{"path":path, "local_matrix":local, "world_matrix":world}]
        todo.extend((c, path, world) for c in n.get("children", []))
    return {"anchors":records}


def regression(root):
    # Two synthetic parent frames around a *real* vehicle. Child locals stay unchanged.
    path = root/"art/gelaendewagen/gelaendewagen.glb"
    doc = unpack(path.read_bytes())
    roots = list(doc["scenes"][0]["nodes"])
    doc["scenes"][0]["nodes"] = [len(doc["nodes"])]
    parent = {"name":"FixtureParent", "children":roots, "translation":[0.,0.,0.]}
    doc["nodes"].append(parent)
    base = attachment_contract(doc)
    parent["translation"][0] = .125
    moved = attachment_contract(doc)
    key = "Seat_Driver"
    assert base["anchors"][key][0]["local_matrix"] == moved["anchors"][key][0]["local_matrix"]
    issues = compare_anchors(base, moved)
    assert len(issues) == len(base["anchors"]) and any(p.endswith("/"+key) for p,_ in issues)
    print(f'E174 displaced parent: {len(issues)} world-matrix deviations detected; local Seat_Driver unchanged.')
    parent["translation"][0] = 0.
    parent["name"] = "DifferentParent"
    assert compare_anchors(base, attachment_contract(doc))
    print("Different attachment hierarchy rejected even at identical position.")


def audit(root, item):
    key, model, family, source, module = item
    case = f"{family}:{key}"
    result = {"key": key, "case": case, "source": source, "module": f"src/models/{module}.rs",
              "levels": [], "errors": [], "native": "UNREVIEWED"}
    errors = result["errors"]
    try:
        raw = (root/source).read_bytes()
        original = subprocess.run(["git", "cat-file", "blob", f"{ART_REV}:{source}"], cwd=root,
                                  check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout
        result["sha256"] = SHA(raw)
        if raw != original:
            errors.append("author GLB differs from pinned delivery")
        doc = unpack(original)
        _, _, anchors = scene_stats(doc)
        result["anchors_and_joints"] = anchors
        reference = attachment_contract(doc)
        required = {"Seat_Driver", "Camera"} if family == "vehicle" else {"Grip_R"}
        if not required <= set(anchors):
            errors.append("required named anchor absent from source: " + ", ".join(sorted(required-set(anchors))))
        # This is static corroboration only. A matching string alone cannot prove dispatch.
        path = root/result["module"]
        rust = path.read_text(encoding="utf-8").split("#[cfg(test)]\nmod tests", 1)[0]
        if f'"{key}"' not in rust:
            errors.append("stable key absent from production module (verify selector)")
        caps = (45000, 12000, 3000) if family == "vehicle" else (15000, 4000, 1000)
        for level, cap in enumerate(caps):
            rel = f"models/e226/{model}_lod{level}.glb"
            row = {"level": level, "path": rel, "limit": cap, "literal_in_selector": f'"{rel}"' in rust}
            result["levels"].append(row)
            if not row["literal_in_selector"]:
                errors.append(f"LOD{level}: live module lacks explicit production path")
            localized = root/"assets"/rel
            if not localized.is_file():
                errors.append(f"LOD{level}: missing {rel}")
                continue
            try:
                content = localized.read_bytes()
                d = unpack(content)
                t, p, a = scene_stats(d)
                row.update(sha256=SHA(content), triangles=t, primitives=p)
                deviations = compare_anchors(reference, attachment_contract(d))
                row["compared_local_world_anchor_count"] = len(reference["anchors"])
                for anchor, detail in deviations:
                    errors.append(f"LOD{level}: {anchor}: {detail}")
                for k in ("scenes", "nodes", "materials"):
                    if d[k] != doc[k]:
                        errors.append(f"LOD{level}: {k} differ from pinned source")
                if a != anchors or t > cap:
                    errors.append(f"LOD{level}: anchor or triangle-budget failure")
            except (ValueError, KeyError, IndexError, TypeError, struct.error) as exc:
                errors.append(f"LOD{level}: {exc}")
        sizes = [r["triangles"] for r in result["levels"] if "triangles" in r]
        if len(sizes) == 3 and not sizes[0] > sizes[1] > sizes[2] > 0:
            errors.append("LOD triangle counts not strictly decreasing")
    except (OSError, ValueError, KeyError, IndexError, TypeError, subprocess.SubprocessError, struct.error) as exc:
        errors.append(str(exc))
    return result


def png_dimensions(data):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, dims, image = 8, None, False
    while pos + 12 <= len(data):
        size, kind = struct.unpack_from(">I4s", data, pos)
        end = pos+12+size
        if end > len(data):
            raise ValueError("truncated PNG chunk")
        payload = data[pos+8:end-4]
        if zlib.crc32(kind+payload) != struct.unpack_from(">I",data,end-4)[0]:
            raise ValueError("bad PNG CRC")
        if pos == 8:
            if kind != b"IHDR" or size != 13:
                raise ValueError("bad PNG header")
            dims = struct.unpack_from(">II", payload)
        if kind == b"IDAT" and size:
            image = True
        if kind == b"IEND":
            if size or end != len(data) or not image:
                raise ValueError("invalid or empty PNG ending")
            return dims
        pos = end
    raise ValueError("incomplete PNG")


def read_receipt(root, row, allow_eos=False):
    """Inspect an isolated capture produced with the protocol in E236-qa-doti.md."""
    case = row["case"]
    folder = root/case.replace(":", "-")
    try:
        image = (folder/"view.png").read_bytes()
        if png_dimensions(image) != (1280,720):
            raise ValueError("expected 1280x720")
        if (folder/"exit.txt").read_text(encoding="utf-8-sig").strip() != "0":
            raise ValueError("game process did not exit successfully")
        log = "\n".join((folder/f).read_text(encoding="utf-8", errors="replace") for f in ("stdout.log","stderr.log"))
        log = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", log)
        key = re.escape(row["key"])
        if case.startswith("tool-partner:"):
            s = fr"REVIEW: tool frame=\d+ actor=PlayerId\(1\) equipped={key}\s"
        else:
            s = fr"REVIEW: player tool={key}\s" if case.startswith("tool:") else fr"REVIEW: vehicle={key}\s"
        if not re.search(fr"REVIEW: case={re.escape(case)}\s+frames=\d+\b",log) or not re.search(s,log):
            raise ValueError("wrong/missing case or final player/fleet receipt")
        # On the Windows review host only, an installed but missing Epic EOS
        # implicit-overlay JSON emits this exact startup block before successful
        # Vulkan adapter initialization. Retain the raw log; never hide another
        # graphics, asset, or runtime error and never classify it automatically.
        if allow_eos:
            pattern = (r"(?m)^[^\n]*\bERROR wgpu_hal::vulkan::instance: GENERAL \[Loader Message \(0x0\)\]\r?\n"
                       r"\s*loader_get_json: Failed to open JSON file [A-Z]:\\Program Files \(x86\)\\Epic Games\\"
                       r"Epic Online Services\\managedArtifacts\\[0-9a-f]{24,64}\\EOSOverlayVkLayer-Win64\.json\r?\n"
                       r"^[^\n]*\bERROR wgpu_hal::vulkan::instance:\s+objects: \(type: INSTANCE, hndl: 0x[0-9a-f]+, name: \?\)\r?$")
            adapter = log.find("bevy_render::renderer: AdapterInfo")
            if adapter >= 0:
                # Only a preceding startup message is ignorable, not a later GPU error.
                prefix, count = re.subn(pattern, "", log[:adapter])
                log = prefix + log[adapter:]
                if count:
                    row["environmental_warning"] = "Known missing Epic EOS implicit-overlay Vulkan JSON; successful Vulkan adapter afterwards; raw log preserved."
        if re.search(r"\bERROR\b|panicked at|retaining fallback|failed to load|unable to load", log, re.I):
            raise ValueError("error/fallback in log; inspect before accepting")
        row["capture_sha256"] = SHA(image)
        row["native"] = "SELECTION_AND_CAPTURE_PRESENT: inspect actual pixels and matching frozen assets"
    except (OSError, ValueError, struct.error) as exc:
        row["errors"].append(f"capture: {exc}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--group", choices=("all","new","base"), default="new")
    parser.add_argument("--only", action="append", metavar="KEY", help="limit to one or more stable keys in group")
    parser.add_argument("--frozen-assets", type=Path, help="byte-compare deployed assets/ against checkout")
    parser.add_argument("--self-test", action="store_true", help="real vehicle attachment regression, no writes")
    parser.add_argument("--cases", action="store_true", help="only list native cases; no checks")
    parser.add_argument("--allow-eos-overlay-warning", action="store_true", help="explicitly acknowledge exact pre-render Windows EOS loader block only")
    parser.add_argument("--partner",action="store_true",help="interpret tool receipts as synthetic partner views, not real co-op")
    parser.add_argument("--receipts", type=Path, help="optionally check previously captured native PNG/log triplets")
    parser.add_argument("--json", action="store_true", help="full provenance, level hashes and anchor names")
    opt = parser.parse_args()
    if opt.self_test:
        regression(opt.root.resolve())
        return 0
    items = list(catalog(opt.group))
    if opt.only:
        bad = set(opt.only)-{r[0] for r in items}
        if bad:
            parser.error("unknown stable key for group: "+", ".join(sorted(bad)))
        items = [r for r in items if r[0] in opt.only]
    if opt.cases:
        print("\n".join(f"{row[2]}:{row[0]}" for row in items))
        return 0
    rows = [audit(opt.root.resolve(), i) for i in items]
    if opt.frozen_assets:
        for row in rows:
            for level in row["levels"]:
                try:
                    if SHA((opt.frozen_assets/level["path"]).read_bytes()) != level.get("sha256"):
                        raise ValueError("differs from checkout")
                except (OSError, ValueError) as exc:
                    row["errors"].append(f'frozen {level["path"]}: {exc}')
    if opt.receipts:
        for row in rows:
            if opt.partner and row["case"].startswith("tool:"):
                row["case"] = row["case"].replace("tool:","tool-partner:",1)
            read_receipt(opt.receipts.resolve(), row, opt.allow_eos_overlay_warning)
        observed = [r.get("capture_sha256") for r in rows if "capture_sha256" in r]
        for row in rows:
            if row.get("capture_sha256") and observed.count(row["capture_sha256"]) > 1:
                row["errors"].append("identical PNG reused across distinct model cases")
    if opt.json:
        print(json.dumps({"art_revision": ART_REV, "rows": rows}, indent=2))
    else:
        for r in rows:
            msg = "; ".join(r["errors"]) if r["errors"] else (
                "/".join(str(s["triangles"]) for s in r["levels"]) +
                f' tris; path literals {sum(s["literal_in_selector"] for s in r["levels"])}/3; {r["native"]}')
            print(f'{r["case"]}: {msg}')
        print(f'{sum(not r["errors"] for r in rows)}/{len(rows)} CPU checks passed. Not a visual acceptance.')
    return int(any(r["errors"] for r in rows))


if __name__ == "__main__":
    raise SystemExit(main())
