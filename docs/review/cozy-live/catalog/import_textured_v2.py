"""Import Claude's inspected textured delivery into this isolated review asset tree.

Every source GLB/PNG is checked against the authored manifest. Only the GLB
JSON image URIs change; the BIN chunk and every other JSON value stay exact.
Run from anywhere: python -B docs/review/cozy-live/catalog/import_textured_v2.py
"""
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import os
import re
import struct
import tomllib

ROOT = Path(__file__).resolve().parents[4]
ASSETS = ROOT / "assets"
TEXTURES = ASSETS / "claude_cozy/textures"
MANIFEST = ROOT / "art/claude-cozy/texturen/manifest.json"
SOURCE_MAP = Path(__file__).with_name("source-map.json")
NATURE = ASSETS / "nature/manifest.toml"


def digest(data: bytes) -> str:
    return sha256(data).hexdigest()


def glb_parts(data: bytes):
    magic, version, total = struct.unpack_from("<4sII", data)
    assert (magic, version, total) == (b"glTF", 2, len(data))
    size, kind = struct.unpack_from("<I4s", data, 12)
    assert kind == b"JSON" and size % 4 == 0
    assert 20 + size < len(data)
    return json.loads(data[20:20+size]), data[20+size:]


def repath(data, source_path, destination, manifest_uris, texture_files):
    src, remainder = glb_parts(data)
    doc = deepcopy(src)
    assert set(i["uri"] for i in doc["images"]) == set(manifest_uris)
    for i in doc["images"]:
        origin = (source_path.parent / i["uri"]).resolve()
        assert origin in texture_files
        expected, target = texture_files[origin]
        i["uri"] = os.path.relpath(target, destination.parent).replace("\\", "/")
        assert (destination.parent / i["uri"]).resolve() == target
        assert target.is_relative_to(TEXTURES) and digest(target.read_bytes()) == expected
    assert doc["images"]
    body = json.dumps(doc, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    body += b" " * (-len(body) % 4)
    result = struct.pack("<4sIII4s", b"glTF", 2, 20 + len(body) + len(remainder), len(body), b"JSON") + body + remainder
    checked, actual_bin = glb_parts(result)
    assert checked == doc and actual_bin == remainder
    for a, b in zip(checked["images"], src["images"]):
        a["uri"] = b["uri"]
    assert checked == src
    return result


def main():
    delivery = json.loads(MANIFEST.read_text(encoding="utf-8"))
    mapping = json.loads(SOURCE_MAP.read_text(encoding="utf-8"))
    TEXTURES.mkdir(parents=True, exist_ok=True)
    textures = {}
    for group in delivery["texturen"].values():
        for tex in group["dateien"].values():
            source = (ROOT / tex["pfad"]).resolve()
            target = TEXTURES / source.name
            data = source.read_bytes()
            assert digest(data) == tex["sha256"] and data[:8] == b"\x89PNG\r\n\x1a\n"
            assert source not in textures and target not in (v[1] for v in textures.values())
            target.write_bytes(data)
            assert digest(target.read_bytes()) == tex["sha256"]
            textures[source] = (tex["sha256"], target)
    assert len(textures) == 70
    seen = set()
    runtime_nature = {}
    texture_refs = set()
    for entry in mapping:
        sources = list(entry["source_paths"])
        candidates = [s.replace("art/vegetation/", "art/claude-cozy/vegetation/") if s else None for s in sources]
        if not any(s in delivery["modelle"] for s in candidates):
            continue
        assert len(candidates) == 3 and all(s in delivery["modelle"] for s in candidates)
        entry.setdefault("previous_source_paths", sources)
        entry.setdefault("previous_source_sha256", list(entry["source_sha256"]))
        entry["source_paths"] = candidates
        entry["source_sha256"] = []
        entry["canonical_sha256"] = []
        entry["source_conversion"] = "GLB JSON image URIs relative to one shared authored PNG directory; BIN and other JSON values unchanged"
        entry["canonical_texture_uris"] = []
        for i, path in enumerate(candidates):
            assert path not in seen; seen.add(path)
            model = delivery["modelle"][path]
            source = ROOT / path
            dst = ASSETS / entry["paths"][i]
            assert dst.is_relative_to(ASSETS) and dst.exists()
            assert dst.parent in (ASSETS/"nature/models", ASSETS/"models/home_base", ASSETS/"models/supply")
            src = source.read_bytes()
            assert len(src) == model["bytes"] and digest(src) == model["sha256"]
            data = repath(src, source, dst, model["texturen"], textures)
            dst.write_bytes(data)
            assert dst.read_bytes() == data
            entry["source_sha256"].append(model["sha256"])
            entry["canonical_sha256"].append(digest(data))
            uris = [item["uri"] for item in glb_parts(data)[0]["images"]]
            entry["canonical_texture_uris"].append(uris)
            texture_refs.update((dst.parent / uri).resolve() for uri in uris)
        if entry["paths"][0].startswith("nature/models/"):
            runtime_nature[entry["label"]] = entry["canonical_sha256"]
    assert seen == set(delivery["modelle"]) and len(seen) == 90
    assert len(runtime_nature) == 15 and len(texture_refs) == 70
    SOURCE_MAP.write_text(json.dumps(mapping, indent=2, ensure_ascii=False)+"\n", encoding="utf-8")

    nature = NATURE.read_text(encoding="utf-8")
    old = tomllib.loads(nature)
    note = "# Runtime hashes for the 15 textured families refer to URI-rebased Claude GLBs; approved_lod_set_sha256 and source_id retain the previous owner-approved geometry provenance (visual texture acceptance separate).\n"
    if note not in nature:
        nature = nature.replace("# E92 Nature: visual assets only, placement/density belongs to game systems.\n", "# E92 Nature: visual assets only, placement/density belongs to game systems.\n" + note, 1)
    for key, hashes in runtime_nature.items():
        match = re.search(r'(?ms)^\[\[models\]\]\nkey = "' + re.escape(key) + r'"\n.*?(?=^\[\[|\Z)', nature)
        assert match is not None, key
        section = match.group()
        for prop, hash_value in zip(["sha256", "lod1_sha256", "lod2_sha256"], hashes):
            section, count = re.subn(r'(?m)^' + prop + r' = "[a-f0-9]{64}"$', prop + ' = "' + hash_value + '"', section)
            assert count == 1, (key, prop)
        nature = nature[:match.start()] + section + nature[match.end():]
    new = tomllib.loads(nature)
    expected = deepcopy(old)
    for model in expected["models"]:
        if model["key"] in runtime_nature:
            model.update(zip(["sha256", "lod1_sha256", "lod2_sha256"], runtime_nature[model["key"]]))
    assert new == expected
    NATURE.write_text(nature, encoding="utf-8")
    print(f"Verified {len(seen)} exact GLB sources/rebased canonical GLBs; {len(textures)} exact shared PNGs; {len(runtime_nature)} nature families/45 LOD hashes, unchanged physical/model metadata; {len(texture_refs)} resolved distinct references.")

if __name__ == "__main__":
    main()
