#!/usr/bin/env python3
"""Stage exact versioned source art for the isolated ForestSurfaceV1 playtest.

Usage: python tools/forest_preview_assets.py --out C:/path/to/runtime-assets
Works from a sparse worktree: reads blobs from Git, never changes source art.
"""

import argparse
import hashlib
import json
import posixpath
import re
import struct
import subprocess
from collections import Counter, deque
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urlsplit

from forest_weather_assets import WEATHER_PROFILE, WEATHER_ASSETS, check_weather_manifest
from forest_brand_assets import (BRAND_ROOT, BRAND_ART_NOTICE, APPROVED_LOGO, BRAND_PROFILE, BRAND_CATALOG_PORTRAITS,
    load_brand_manifest, verify_brand_bytes, check_brand_manifest, check_brand_namespace)
from forest_generator_assets import (GENERATOR_ASSETS, GENERATOR_PROFILE, GENERATOR_MODEL_SOURCE,
    GENERATOR_RUNTIME_PATHS, check_generator_manifest, verify_generator_sources, check_generator_document)
from forest_fieldbook_assets import FIELDBOOK_ROOT, FIELDBOOK_PROFILE, FIELDBOOK_ASSETS, FIELDBOOK_MARKER, FIELDBOOK_MARKER_BYTES, FIELDBOOK_MENU_AUDIO, FIELDBOOK_INDUSTRY_MODELS, FIELDBOOK_INDUSTRY_TEXTURES, FIELDBOOK_INDUSTRY_ASSETS, FIELDBOOK_JETPACK_MODELS, FIELDBOOK_JETPACK_ASSETS, FIELDBOOK_DRY_WEAR_ASSETS, FIELDBOOK_ENGINE_CABIN_AUDIO, FIELDBOOK_ENGINE_CABIN_PINS, verify_dry_wear_sources, check_fieldbook_manifest
from forest_owner_tree_bank import (
    OWNER_TREE_COMMIT, OWNER_TREE_STEMS, OWNER_TREE_SOURCE_LABEL,
    OWNER_TREE_RUNTIME, OWNER_TREE_MATERIAL_RUNTIME, ORIGINAL_TREE_SOURCES,
    plan_owner_trees, collect_tree_dependencies,
)

# Explicit development-only mode until measured E281 anchors and runtime
# verification permit the actual default to change.
OWNER_TREE_CANDIDATE = "owner-hd-candidate"


ROOTS = {"art/claude-cozy/": "forest/claude/", "art/vegetation/": "forest/nature/"}
# Both historical Claude alias banks are intentionally excluded. The
# original approved GLBs resolve their own relative texture dependencies.
CLAUDE_NATURE_ROOTS = ("art/claude-cozy/nature/", "art/claude-cozy/vegetation/")
CLAUDE_NATURE_RUNTIME = ("forest/claude/nature", "forest/claude/vegetation")
MAP_ICONS = {
    f"assets/studio/cozy/icons/status/raster/{name}.png"
    for name in ("nav-map-48", "nav-homebase-48", "ice-snow-48")
}
# Existing approved 48px HUD icon semantics used by the native FieldHudPlugin.
HUD_EQUIPMENT_ICONS = {
    f"assets/studio/cozy/icons/equipment/raster/{name}-48.png"
    for name in ("atem", "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
                 "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
                 "grosser_flammenwerfer", "lava_gun", "lavawerfer", "plasmapistole",
                 "plasmagewehr", "plasmawerfer", "cessna", "g_klasse", "hovercraft",
                 "raumschiff", "unimog")
}
# E263 uses the original named grip and emitter nodes, even on Low.
TOOL_MODELS = {
    f"assets/models/e226/{tool}_lod0.glb" for tool in (
        "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
        "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
        "grosser_flammenwerfer", "lava_gun", "lavawerfer",
        "plasmapistole", "plasmagewehr", "plasmawerfer",
    )
}
# Actual latest separated winter figures. The canonical runtime aliases stay
# under assets/models/player, with the exact relative material dependencies.
PLAYER_MODELS = {
    f"assets/models/player/{name}{lod}.glb"
    for name in ("host", "guest", "host_seated", "guest_seated")
    for lod in ("", "_lod1", "_lod2")
} | {
    f"assets/models/player/{name}.glb"
    for name in ("hand_l", "hand_r", "hand_l_gast", "hand_r_gast",
                 "schwimmring", "schwimmbauch", "schwimmbauch_gast")
}
PLAYER_TEXTURES = {
    f"assets/models/player/texturen/{name}_{channel}.png"
    for name in ("gewebe", "leder", "metall", "stoff")
    for channel in ("basecolor", "normal", "orm")
}
TOOL_ASSETS = TOOL_MODELS | {
    "assets/models/player/hand_l.glb", "assets/models/player/hand_r.glb",
    "assets/tool_vfx/frames.png", "assets/tool_vfx/paint.wesl",
}
# E290 additions deliberately use a different exact namespace. No legacy
# 44-family inventory or historical review record is widened.
DESERT_PROFILE = "E290-desert-original-v1"
DESERT_STEMS = {"desert/saguaro", "desert/sandstone_arch"}
DESERT_MODELS = {f"assets/forest/{stem}_lod{lod}.glb"
                 for stem in DESERT_STEMS for lod in range(3)}
DESERT_SOURCE_MANIFEST = "art/desert/manifest.json"
RIPARIAN_SOURCE = "assets/audio/biomes/riparian_trickle.wav"
RIPARIAN_NOTICE = "assets/audio/biomes/CREDITS.md"
RIPARIAN_SHA256 = "672f2a48f393df75b8667d34086e6146ebef6aee6be9a78e69d67f44a3962cf1"
RIPARIAN_SIZE = 1857846
RIPARIAN_NATIVE = "examples/support/forest_session_audio.rs"

EXTRA_ROOTS = (
    BRAND_ROOT, BRAND_ART_NOTICE, APPROVED_LOGO,
    *sorted(BRAND_CATALOG_PORTRAITS),
    RIPARIAN_SOURCE,
    *sorted(DESERT_MODELS),
    *sorted(TOOL_ASSETS | MAP_ICONS | HUD_EQUIPMENT_ICONS | PLAYER_MODELS | PLAYER_TEXTURES),
    "assets/balancing.toml",
    "assets/audio/tools/",
    "assets/fonts/",
    "assets/audio/ice_layers/",
    "assets/audio/world/",
    "assets/studio/ambience/",
    "assets/studio/skybox-probe/",
    "assets/studio/cozy/hud/",
    FIELDBOOK_ROOT,
    *sorted(FIELDBOOK_MENU_AUDIO),
    *sorted(FIELDBOOK_INDUSTRY_ASSETS),
    *sorted(FIELDBOOK_JETPACK_ASSETS),
    *sorted(FIELDBOOK_DRY_WEAR_ASSETS),
    *sorted(FIELDBOOK_ENGINE_CABIN_AUDIO),
    *sorted(WEATHER_ASSETS),
    *sorted(GENERATOR_ASSETS),
    "assets/forest_preview/",
)
EXTRA_FILES = TOOL_ASSETS | MAP_ICONS | HUD_EQUIPMENT_ICONS | PLAYER_MODELS | PLAYER_TEXTURES | {
    "assets/balancing.toml",
    "assets/audio/tools/atem.wav",
    "assets/audio/tools/ice_hiss.wav",
    "assets/audio/tools/feuerstock.wav",
    "assets/audio/tools/feuerzeug.wav",
    "assets/audio/tools/feuerzeug_ignite.wav",
    "assets/audio/tools/sturmfeuerzeug.wav",
    "assets/audio/tools/bunsenbrenner.wav",
    "assets/audio/tools/unkrautbrenner.wav",
    "assets/audio/tools/doppel_unkrautbrenner.wav",
    "assets/audio/tools/flammenwerfer.wav",
    "assets/audio/tools/grosser_flammenwerfer.wav",
    "assets/audio/tools/lava_gun.wav",
    "assets/fonts/FiraSans-Regular.ttf",
    "assets/fonts/FiraSans-Bold.ttf",
    "assets/fonts/FiraMono-Medium.ttf",
    "assets/audio/ice_layers/forest_wind.wav",
    "assets/audio/ice_layers/forest_call_0.wav",
    "assets/audio/ice_layers/forest_call_1.wav",
    "assets/audio/ice_layers/forest_call_2.wav",
    "assets/audio/ice_layers/step_schnee.wav",
    "assets/audio/world/step_ground.wav",
    "assets/audio/world/step_ice.wav",
    "assets/audio/world/burner.wav",
    "assets/audio/world/wind.wav",
    "assets/studio/ambience/released_forest.wav",
    "assets/studio/ambience/ice_wind.wav",
    "assets/studio/skybox-probe/cloud-relief.png",
}


def run_git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def blob_inventory(repo, commit):
    tree = run_git(repo, "ls-tree", "-r", "-z", commit, "--", *ROOTS, *EXTRA_ROOTS)
    files = {}
    for entry in tree.split(b"\0"):
        if not entry:
            continue
        header, name = entry.split(b"\t", 1)
        mode, kind, oid = header.decode("ascii").split()
        if kind == "blob" and mode in ("100644", "100755"):
            files[name.decode("utf-8")] = oid
    return files


def runtime_path(source):
    for prefix, destination in ROOTS.items():
        if source.startswith(prefix):
            return destination + source[len(prefix):]
    if source.startswith("assets/"):
        return source[len("assets/"):]
    raise ValueError(f"Not a supported asset path: {source}")


def selected(path, *, fieldbook=False, weather=False, gas_generator=False):
    extension = PurePosixPath(path).suffix.lower()
    # Owner explicitly chose the overnight approved original nature package,
    # not Claude's rematerialization. Do not stage a second nature variant:
    # native playtests therefore cannot accidentally load that overlay.
    if path.startswith(CLAUDE_NATURE_ROOTS):
        return False
    if path.startswith(tuple(ROOTS)):
        return extension == ".glb" or (
            extension == ".png"
            and path.startswith(("art/claude-cozy/texturen/", "art/claude-cozy/effekte/"))
            and "/review/" not in path
        ) or (extension == ".wav" and path.startswith("art/claude-cozy/village_life/klang/"))
    if path.startswith("assets/forest/desert/"):
        return path in DESERT_MODELS
    if path == RIPARIAN_SOURCE:
        return weather
    return (path in EXTRA_FILES or (fieldbook and path in FIELDBOOK_ASSETS)
            or (weather and path in WEATHER_ASSETS)
            or (gas_generator and path in GENERATOR_ASSETS)
            or (path.startswith("assets/studio/cozy/hud/") and extension == ".png")
            or (path.startswith("assets/forest_preview/") and extension in (".wesl", ".wgsl")))


class GitBlobs:
    """One cat-file process, avoiding a subprocess for every texture/model."""

    def __init__(self, repo):
        self.proc = subprocess.Popen(["git", "-C", str(repo), "cat-file", "--batch"],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def __enter__(self):
        return self

    def read(self, oid):
        self.proc.stdin.write(oid.encode("ascii") + b"\n")
        self.proc.stdin.flush()
        header = self.proc.stdout.readline().decode("ascii").strip().split()
        if len(header) != 3 or header[:2] != [oid, "blob"]:
            raise ValueError(f"Git blob read failed: {oid}: {header}")
        size = int(header[2])
        blob = self.proc.stdout.read(size)
        if len(blob) != size or self.proc.stdout.read(1) != b"\n":
            raise ValueError(f"Incomplete git blob: {oid}")
        digest = hashlib.new("sha256" if len(oid) == 64 else "sha1")
        digest.update(f"blob {size}\0".encode("ascii"))
        digest.update(blob)
        if digest.hexdigest() != oid:
            raise ValueError(f"Git object digest mismatch: {oid}")
        return blob

    def __exit__(self, exc_type, exc_value, traceback):
        self.proc.stdin.close()
        self.proc.stdout.close()
        result = self.proc.wait()
        if exc_type is None and result:
            raise RuntimeError(f"git cat-file failed: {result}")


def glb_document(blob, source):
    if len(blob) < 20:
        raise ValueError(f"Truncated GLB: {source}")
    magic, version, length, json_size, json_type = struct.unpack_from("<4sIIII", blob)
    if magic != b"glTF" or version != 2 or length != len(blob) or json_type != 0x4E4F534A or json_size > length - 20:
        raise ValueError(f"Invalid GLB header: {source}")
    doc = json.loads(blob[20:20 + json_size])
    if not doc.get("scenes"):
        raise ValueError(f"No loadable scene: {source}")
    return doc


def glb_dependencies(blob, source):
    doc = glb_document(blob, source)
    for resource in doc.get("images", []) + doc.get("buffers", []):
        uri = resource.get("uri")
        if not uri or uri.startswith("data:"):
            continue
        parsed = urlsplit(uri)
        path = unquote(parsed.path)
        if parsed.scheme or parsed.netloc or parsed.query or parsed.fragment or path.startswith("/") or "\\" in path:
            raise ValueError(f"Non-local GLB dependency: {source}: {uri}")
        dep = posixpath.normpath(posixpath.join(posixpath.dirname(source), path))
        prefix = next((root for root in (*ROOTS, "assets/models/player/") if source.startswith(root)), None)
        if source in FIELDBOOK_INDUSTRY_MODELS:
            if dep not in FIELDBOOK_INDUSTRY_TEXTURES:
                raise ValueError(f"Unexpected original industry trim dependency: {source}: {uri}")
        elif prefix is None or not dep.startswith(prefix):
            raise ValueError(f"GLB dependency escapes the art source root: {source}: {uri}")
        if source in PLAYER_MODELS and dep not in PLAYER_TEXTURES:
            raise ValueError(f"Unexpected latest player material dependency: {source}: {uri}")
        # Prove the same URI resolves under the staged asset root as in source.
        resolved = posixpath.normpath(posixpath.join(posixpath.dirname(runtime_path(source)), path))
        if resolved != runtime_path(dep):
            raise ValueError(f"Staged relative path mismatch: {source}: {uri}")
        yield dep


SHARED_TREE_CATALOG = "src/forest_planet/vegetation_icicle_anchors.rs"
TREE_CATALOG_IMPORT = re.compile(
    r'^\s*#\[path\s*=\s*"vegetation_icicle_anchors\.rs"\]\s*'
    r'mod\s+(?P<module>[A-Za-z_][A-Za-z0-9_]*)\s*;', re.M)


def tree_catalog_text(layout, read_source):
    """Resolve the tree table from the *same* tracked revision as the layout.

    Historic entries may keep their actual local constant. Current layout
    must import and use the exact audited shared source; no working-file or
    guessed fallback is ever eligible.
    """
    old = re.search(r"\bconst TREES\s*:", layout)
    imports = list(TREE_CATALOG_IMPORT.finditer(layout))
    if old:
        if imports:
            raise ValueError("Ambiguous local and shared Rust tree catalog")
        return layout
    if len(imports) != 1:
        raise ValueError("Missing exact shared Rust tree catalog import")
    module = re.escape(imports[0].group("module"))
    if (not re.search(r"^\s*use\s+" + module + r"::TREES\s*;", layout, re.M)
            or not re.search(r"\bTREES\s*\[", layout)):
        raise ValueError("Local entry does not use imported shared TREES")
    if read_source is None:
        raise ValueError("Revision-aware shared Rust tree source unavailable")
    return read_source(SHARED_TREE_CATALOG)


def nature_family_report(files, dependencies, layout, global_picker, local_picker,
                         read_source=None, owner_plan=None):
    """Prove the revision-bound Rust catalog and one canonical runtime bank."""
    choices = {}
    trees = tree_catalog_text(layout, read_source)
    for constant in ("TREES", "UNDERSTORY_ACCENTS", "UNDERSTORY_APPROVED"):
        text = trees if constant == "TREES" else layout
        match = re.search(r"const " + constant + r"\s*:[^=]+?=\s*&\[(.*?)\n\];", text, re.S)
        if match is None:
            raise ValueError(f"Missing Rust vegetation catalog: {constant}")
        for stem in re.findall(r'"([^"\n]+)"', match.group(1)):
            if stem in choices:
                raise ValueError(f"Duplicate vegetation family: {stem}")
            choices[stem] = (OWNER_TREE_SOURCE_LABEL
                             if owner_plan is not None and stem in OWNER_TREE_STEMS else "approved")
    if len(choices) != 44 or set(choices) != set(re.findall(r'species\(\s*"([^"\n]+)"', global_picker)):
        raise ValueError("Local and global approved vegetation catalogs differ")
    if '"forest/nature/{stem}_lod{lod}.glb"' not in local_picker or '"forest/nature/{}_lod{}.glb"' not in global_picker:
        raise ValueError("Native vegetation picker does not request the canonical nature runtime root")
    prefix = "art/vegetation/"
    delivered = {entry["path"][len(OWNER_TREE_RUNTIME):-len("_lod0.glb")]
                 for entry in files.values()
                 if entry["path"].startswith(OWNER_TREE_RUNTIME) and entry["path"].endswith("_lod0.glb")}
    if delivered != choices.keys():
        raise ValueError(f"Nature inventory differs from layout: missing={sorted(choices.keys()-delivered)}, extra={sorted(delivered-choices.keys())}")
    allowed = {asset.manifest_key for asset in owner_plan.values()} if owner_plan else set()
    if any(p.startswith(CLAUDE_NATURE_ROOTS) and p not in allowed for p in files):
        raise ValueError("Unapproved Claude vegetation alias staged")
    report = {}
    for stem, selected_source in sorted(choices.items()):
        lods = []
        for lod in range(3):
            suffix = stem + f"_lod{lod}.glb"
            runtime = OWNER_TREE_RUNTIME + suffix
            asset = owner_plan[runtime] if selected_source == OWNER_TREE_SOURCE_LABEL else None
            path = asset.manifest_key if asset else prefix + suffix
            if path not in files:
                raise ValueError(f"Missing selected LOD{lod} for {stem}: {path}")
            refs = sorted(dependencies.get(path, set()))
            if files[path]["path"] != runtime:
                raise ValueError(f"Wrong canonical nature path: {path}")
            if asset:
                if prefix + suffix in files or any(
                    not ref.startswith(OWNER_TREE_MATERIAL_RUNTIME) or ref not in owner_plan
                    for ref in refs
                ):
                    raise ValueError(f"Competing tree or invalid selected texture alias: {path}")
            elif any(not ref.startswith(prefix) for ref in refs):
                raise ValueError(f"Approved vegetation dependencies outside original bank: {path}")
            row = {"lod": lod, "source_path": asset.source_path if asset else path,
                   "runtime_path": runtime, "git_blob": files[path]["git_blob"],
                   "sha256": files[path]["sha256"], "texture_dependencies": refs}
            if asset:
                row["source_commit"] = asset.source_commit
            lods.append(row)
        report[stem] = {"selected_source": selected_source, "lods": lods}
    return report


def riparian_declared(native_audio):
    if "RIPARIAN_PATH" not in native_audio:
        return False
    exact = re.findall(r'const RIPARIAN_PATH\s*:\s*&str\s*=\s*"([^"\n]+)"', native_audio)
    if exact != [runtime_path(RIPARIAN_SOURCE)]:
        raise ValueError("Foreign E290 riparian PCM native selection")
    return True


def riparian_document(data):
    if len(data) != RIPARIAN_SIZE or hashlib.sha256(data).hexdigest() != RIPARIAN_SHA256:
        raise ValueError("Original E290 CC0 riparian loop bytes changed")
    if struct.unpack_from("<4sI4s4sIHHIIHH4sI",data) != (
        b"RIFF",RIPARIAN_SIZE-8,b"WAVE",b"fmt ",16,1,1,32000,64000,2,16,b"data",1857802):
        raise ValueError("Invalid E290 riparian canonical PCM header")


def desert_declared(global_picker):
    # Old tracked revisions may have no selected desert runtime support. New
    # versions must name the exact two families and explicit separate path.
    choices=set(re.findall(r'const (?:SAGUARO|SANDSTONE_ARCH): NatureSpecies\s*=\s*NatureSpecies\s*\{\s*stem:\s*"([^"\n]+)"',global_picker))
    if not choices and "selected_biome_species" not in global_picker:
        return False
    if choices!=DESERT_STEMS or '"forest/{}_lod{}.glb"' not in global_picker:
        raise ValueError("Invalid selected E290 desert runtime family closure")
    return True


def desert_document(doc,source):
    # Metadata-only contract: exact Ground root, local opaque original mesh,
    # no external material or second scene. Native geometry proof is separate.
    nodes=doc.get("nodes",[]);scenes=doc.get("scenes",[])
    if len(scenes)!=1 or len(nodes)!=2 or scenes[0].get("nodes")!=[0]:
        raise ValueError(f"Invalid E290 desert scene root: {source}")
    ground=nodes[0]
    if ground.get("name")!="Ground" or ground.get("children")!=[1] or any(k in ground for k in ("translation","rotation","scale","matrix","mesh")):
        raise ValueError(f"Foreign E290 Ground transform: {source}")
    meshes=doc.get("meshes",[]);materials=doc.get("materials",[])
    if len(meshes)!=1 or len(materials)!=1 or nodes[1].get("mesh")!=0:
        raise ValueError(f"Foreign E290 original mesh/material: {source}")
    prims=meshes[0].get("primitives",[])
    if len(prims)!=1 or set(prims[0].get("attributes",{}))!={"POSITION","NORMAL","COLOR_0"} or prims[0].get("mode")!=4 or prims[0].get("material")!=0 or "indices" not in prims[0]:
        raise ValueError(f"Invalid E290 closed original triangle source: {source}")
    material=materials[0];pbr=material.get("pbrMetallicRoughness",{})
    if material.get("alphaMode")!="OPAQUE" or material.get("doubleSided")!=False or pbr.get("metallicFactor")!=0 or not .7<=pbr.get("roughnessFactor",-1)<=1:
        raise ValueError(f"Invalid original E290 nonmetal opaque pigment: {source}")
    if any(row.get("uri") for row in doc.get("images",[])+doc.get("buffers",[])):
        raise ValueError(f"Unexpected E290 external art dependency: {source}")


def desert_family_report(files, dependencies, global_picker, read_source):
    present={p for p in files if p.startswith("assets/forest/desert/")}
    if not desert_declared(global_picker):
        if present:
            raise ValueError("Legacy world selector cannot stage new desert assets")
        return None
    if present!=DESERT_MODELS:
        raise ValueError(f"Incomplete E290 desert bank: {sorted(present ^ DESERT_MODELS)}")
    source_text=read_source(DESERT_SOURCE_MANIFEST)
    manifest=json.loads(source_text,object_pairs_hook=reject_duplicate_keys)
    models=manifest.get("models",{})
    if manifest.get("schema")!=1 or manifest.get("profile")!=DESERT_PROFILE or manifest.get("license")!="CC0-1.0" or set(models)!=DESERT_STEMS:
        raise ValueError("Invalid original E290 source manifest")
    families={}
    for stem,rows in sorted(models.items()):
        if len(rows)!=3 or [r.get("lod") for r in rows]!=[0,1,2]:
            raise ValueError(f"Missing E290 authored LOD metadata: {stem}")
        lods=[]
        for r in rows:
            lod=r["lod"];name=f"{stem}_lod{lod}.glb";source="assets/forest/"+name
            row=files[source]
            if r.get("file")!=PurePosixPath(name).name or row["path"]!="forest/"+name or row["sha256"]!=r.get("sha256") or row["bytes"]!=r.get("bytes") or dependencies.get(source):
                raise ValueError(f"E290 original authored asset identity mismatch: {source}")
            lods.append({"lod":lod,"source_path":source,"runtime_path":row["path"],"git_blob":row["git_blob"],"sha256":row["sha256"],"texture_dependencies":[]})
        families[stem]={"selected_source":"original-e290","lods":lods}
    return {"desert_profile":DESERT_PROFILE,"desert_families":families,
            "desert_manifest_sha256":hashlib.sha256(source_text.encode("utf-8")).hexdigest()}


def runtime_destination(out, runtime):
    dest = (out / runtime).resolve()
    if not dest.is_relative_to(out):
        raise ValueError(f"Destination escapes staging root: {runtime}")
    return dest


def candidate_namespace(out, files):
    # Reuse of a tree package must not hide alternative model/texture files,
    # even if those files are omitted from its manifest. Reject indirections.
    forest = out / "forest"
    if forest.is_symlink() or getattr(forest.lstat(), "st_file_attributes", 0) & 0x400:
        raise ValueError(f"Indirect candidate asset parent: {forest}")
    for prefix in (OWNER_TREE_RUNTIME, OWNER_TREE_MATERIAL_RUNTIME, "forest/desert/"):
        root = out / prefix
        expected = {entry["path"] for entry in files.values() if entry["path"].startswith(prefix)}
        actual = set()
        for path in (root, *root.rglob("*")):
            if not path.exists() and not path.is_symlink():
                continue
            if path.is_symlink() or getattr(path.lstat(), "st_file_attributes", 0) & 0x400:
                raise ValueError(f"Indirect candidate asset: {path}")
            if path.is_file():
                actual.add(path.relative_to(out).as_posix())
        if actual != expected:
            raise ValueError(f"Missing or competing candidate nature files: {sorted(actual ^ expected)}")


def reject_duplicate_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"Duplicate manifest key: {key}")
        result[key] = value
    return result


def nature_related(key, entry):
    return (key.casefold().startswith(("art/vegetation/", "assets/forest/desert/", *CLAUDE_NATURE_ROOTS, OWNER_TREE_MATERIAL_RUNTIME))
            or entry.get("path", "").casefold().startswith((OWNER_TREE_RUNTIME, OWNER_TREE_MATERIAL_RUNTIME, "forest/desert/",
                                                 "forest/claude/nature/", "forest/claude/vegetation/")))


def check_nature_mode(manifest, owner_trees):
    if owner_trees:
        if (manifest.get("nature_profile") != OWNER_TREE_CANDIDATE
                or manifest.get("tree_source_commit") != OWNER_TREE_COMMIT):
            raise ValueError("--owner-trees requires exact pinned candidate mode and source commit")
    elif "nature_profile" in manifest or "tree_source_commit" in manifest:
        raise ValueError("Non-default nature manifest; select the explicit candidate mode in a fresh package")


def write_or_verify(out, runtime, data, sha256, verify_only):
    dest = runtime_destination(out, runtime)
    if dest.is_file() and hashlib.sha256(dest.read_bytes()).hexdigest() == sha256:
        return
    if verify_only:
        raise ValueError(f"Missing or altered staged file: {dest}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(data)
    if hashlib.sha256(dest.read_bytes()).hexdigest() != sha256:
        raise ValueError(f"Staged hash mismatch: {dest}")


def stage(repo, commit, out, verify_only=False, *, owner_trees=False, fieldbook=False, weather=False, gas_generator=False):
    if gas_generator and not (owner_trees and fieldbook and weather):
        raise ValueError("--gas-generator requires explicit --owner-trees --fieldbook --weather")
    if not gas_generator:
        for path in GENERATOR_RUNTIME_PATHS:
            stale = out / path
            if stale.exists() or stale.is_symlink():
                raise ValueError("Generator runtime payload requires explicit --gas-generator in an isolated root")
    # Never silently retain or erase alternate models in a previously staged
    # directory. The opt-in candidate starts from an empty output root.
    for alias in CLAUDE_NATURE_RUNTIME:
        stale = out / alias
        if stale.exists() or stale.is_symlink():
            raise ValueError(f"Unapproved vegetation runtime alias exists: {stale}; choose a fresh output directory")
    manifest = runtime_destination(out, "forest/asset-manifest.json")
    stored = None
    if manifest.is_file():
        stored = json.loads(manifest.read_text(encoding="utf-8"), object_pairs_hook=reject_duplicate_keys)
        check_nature_mode(stored, owner_trees)
        check_fieldbook_manifest(stored, fieldbook)
        check_weather_manifest(stored, weather)
        check_generator_manifest(stored, gas_generator)
    if verify_only and stored is None:
        raise ValueError(f"Missing staged source manifest: {manifest}")
    if weather and not verify_only and out.exists() and any(out.iterdir()):
        raise ValueError("--weather must use a fresh, empty output directory")
    if fieldbook and not verify_only and out.exists() and any(out.iterdir()):
        raise ValueError("--fieldbook must use a fresh, empty output directory")
    if owner_trees and not verify_only and out.exists() and any(out.iterdir()):
        raise ValueError("--owner-trees must use a fresh, empty output directory")
    if not owner_trees and (out / OWNER_TREE_MATERIAL_RUNTIME).exists():
        raise ValueError("Candidate texture aliases are not allowed in the default nature package")
    if fieldbook:
        # Before staging: exact compiled-mask source + original shader.
        # The mask has no staging root or runtime manifest row.
        verify_dry_wear_sources(repo, commit, run_git)
    if gas_generator:
        verify_generator_sources(repo, commit, run_git)
    inventory = blob_inventory(repo, commit)
    brand_rows, brand_digest = load_brand_manifest(inventory, lambda path: run_git(repo, "show", f"{commit}:{path}"))
    if stored is not None:
        check_brand_manifest(stored, brand_rows, brand_digest)
    read_source = lambda path: run_git(repo, "show", f"{commit}:{path}").decode("utf-8-sig")
    global_picker = read_source("src/forest_planet/global_decor_render.rs")
    desert_required = DESERT_MODELS if desert_declared(global_picker) else set()
    try:
        native_audio = read_source(RIPARIAN_NATIVE)
    except subprocess.CalledProcessError:
        native_audio = "" # Historical source revisions before the session owner existed.
    riparian = riparian_declared(native_audio)
    if riparian != (RIPARIAN_SOURCE in inventory):
        raise ValueError("E290 riparian native/source revision closure differs")
    if riparian and "CC0-1.0" not in read_source(RIPARIAN_NOTICE):
        raise ValueError("E290 riparian original field recording notice missing")
    if fieldbook:
        for path, oid in FIELDBOOK_ENGINE_CABIN_PINS.items():
            if inventory.get(path) != oid:
                raise ValueError(f"Original Firing Order cabin source differs from approved Git pin: {path}")
    required = EXTRA_FILES | ((FIELDBOOK_ASSETS | FIELDBOOK_JETPACK_MODELS) if fieldbook else set()) | (WEATHER_ASSETS if weather else set()) | (GENERATOR_ASSETS if gas_generator else set())
    required |= desert_required
    required.update(brand_rows)
    if weather and riparian:
        required.add(RIPARIAN_SOURCE)
    missing = required - inventory.keys()
    if missing:
        raise ValueError(f"Missing required ancillary assets: {sorted(missing)}")
    queue = deque(sorted(p for p in inventory if (p in brand_rows or selected(p, fieldbook=fieldbook, weather=weather, gas_generator=gas_generator))
                         and not (owner_trees and p in ORIGINAL_TREE_SOURCES)))
    files = {}
    refs = []
    counts = Counter()
    owner_plan = None
    with GitBlobs(repo) as blobs:
        if owner_trees:
            owner_plan = plan_owner_trees(inventory, blob_inventory(repo, OWNER_TREE_COMMIT))
            pinned_data = {}

            def read_pinned_doc(asset):
                data = blobs.read(asset.git_blob)
                pinned_data[asset.runtime_path] = data
                return glb_document(data, asset.source_path)

            owner_deps = collect_tree_dependencies(
                owner_plan, read_pinned_doc,
                occupied_runtime_paths=(runtime_path(path) for path in queue),
            )
            # Do not let an ordinary transitive dependency resurrect a replaced
            # tree or write to any pinned path, even after the initial preflight.
            occupied = {path.casefold(): asset.manifest_key for path, asset in owner_plan.items()}
        else:
            occupied = {}
        while queue:
            source = queue.popleft()
            if source in files:
                continue
            if source.startswith(CLAUDE_NATURE_ROOTS) or (owner_trees and source in ORIGINAL_TREE_SOURCES):
                raise ValueError(f"Unapproved vegetation dependency requested: {source}")
            runtime = runtime_path(source)
            if owner_trees:
                key = runtime.casefold()
                if key in occupied:
                    raise ValueError(f"Duplicate runtime path: {occupied[key]} and {source}")
                occupied[key] = source
            oid = inventory.get(source)
            if oid is None:
                raise ValueError(f"Missing tracked dependency: {source}")
            data = blobs.read(oid)
            if source in brand_rows:
                verify_brand_bytes(source, data, brand_rows[source])
            if source == RIPARIAN_SOURCE:
                riparian_document(data)
            if source == FIELDBOOK_MARKER and data != FIELDBOOK_MARKER_BYTES:
                raise ValueError("Invalid exact fieldbook marker bytes")
            if source.endswith(".glb"):
                if source in DESERT_MODELS:
                    desert_document(glb_document(data,source),source)
                if source == GENERATOR_MODEL_SOURCE:
                    check_generator_document(glb_document(data, source))
                if source in TOOL_MODELS:
                    names = {node.get("name") for node in glb_document(data, source)["nodes"]}
                    required = {"Effect", "Grip_R"}
                    if source.endswith("/doppel_unkrautbrenner_lod0.glb"):
                        required.update(("Effect_L", "Grip_L"))
                    if required - names:
                        raise ValueError(f"{source}: missing anchors {sorted(required - names)}")
                dependencies = sorted(set(glb_dependencies(data, source)))
                refs.extend((source, dep) for dep in dependencies)
                queue.extend(dependencies)
                counts["glb"] += 1
                if dependencies:
                    counts["glb_external_textures"] += 1
            else:
                counts[PurePosixPath(source).suffix.lower().lstrip(".")] += 1
            sha256 = hashlib.sha256(data).hexdigest()
            write_or_verify(out, runtime, data, sha256, verify_only)
            files[source] = {"path": runtime, "git_blob": oid, "sha256": sha256, "bytes": len(data)}
        if owner_plan:
            for runtime, asset in owner_plan.items():
                data = pinned_data.pop(runtime) if runtime in pinned_data else blobs.read(asset.git_blob)
                meta = asset.manifest_record(data)
                if runtime.endswith(".png"):
                    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
                        raise ValueError(f"Invalid pinned PNG: {asset.source_path}")
                    counts["png"] += 1
                else:
                    counts["glb"] += 1
                    dependencies = owner_deps[runtime]
                    refs.extend((asset.manifest_key, owner_plan[dep].manifest_key) for dep in dependencies)
                    counts["glb_external_textures"] += 1
                write_or_verify(out, runtime, data, meta["sha256"], verify_only)
                files[asset.manifest_key] = meta
    for model, dep in refs:
        if dep not in files or not runtime_destination(out, files[dep]["path"]).is_file():
            raise ValueError(f"Unclosed GLB dependency: {model}: {dep}")
    if owner_plan:
        candidate_namespace(out, files)
    dependency_map = {}
    for model, dep in refs:
        dependency_map.setdefault(model, set()).add(dep)
    # All source/selector checks are bound to --rev, never a different
    # mutable checkout or the old local test branch.
    selected_nature = nature_family_report(
        files, dependency_map,
        read_source("src/forest_planet/preview_layout.rs"),
        global_picker,
        read_source("src/forest_planet/preview_nature_lod.rs"),
        read_source=read_source, owner_plan=owner_plan,
    )
    nature_sources = Counter(family["selected_source"] for family in selected_nature.values())
    nature_sources.setdefault("claude", 0)
    report = {
        "source_commit": commit,
        "nature_families": selected_nature,
        "nature_sources": dict(sorted(nature_sources.items())),
        "files": files,
        "summary": dict(sorted(counts.items())),
        "external_dependencies": len(refs),
        "unique_dependencies": len({d for _, d in refs}),
        "total_bytes": sum(file["bytes"] for file in files.values()),
        "notes": "Exact tracked bytes, including source relative GLB image references. Stage/verify only; native rendering and all model visual gates are separate.",
    }
    desert=desert_family_report(files,dependency_map,global_picker,read_source)
    if desert:
        report.update(desert)
    # A default package also must not retain an unlisted/old competing desert
    # file. The pinned owner-tree package already applies full namespace check.
    desert_root=out/"forest/desert"
    expected={row["path"] for row in files.values() if row["path"].startswith("forest/desert/")}
    actual=set()
    if desert_root.exists() or desert_root.is_symlink():
        for path in (desert_root,*desert_root.rglob("*")):
            if path.is_symlink() or getattr(path.lstat(),"st_file_attributes",0)&0x400:
                raise ValueError(f"Indirect original desert asset: {path}")
            if path.is_file(): actual.add(path.relative_to(out).as_posix())
    if actual!=expected:
        raise ValueError(f"Missing or competing E290 desert files: {sorted(actual ^ expected)}")
    if riparian and weather:
        report["riparian_profile"] = "E290-cc0-riparian-v1"
    stale_riparian = out / runtime_path(RIPARIAN_SOURCE)
    if (stale_riparian.exists() or stale_riparian.is_symlink()) != (riparian and weather):
        raise ValueError("Missing or competing selected E290 riparian PCM")
    if fieldbook:
        report["fieldbook_profile"] = FIELDBOOK_PROFILE
    check_fieldbook_manifest(report, fieldbook)
    if brand_rows:
        report.update(branding_profile=BRAND_PROFILE, branding_manifest_sha256=brand_digest)
    check_brand_manifest(report, brand_rows, brand_digest)
    check_brand_namespace(out, brand_rows)
    if weather:
        report["weather_profile"] = WEATHER_PROFILE
    check_weather_manifest(report, weather)
    if gas_generator:
        report["generator_profile"] = GENERATOR_PROFILE
        report["notes"] += " Explicit original generator assets only; no native authority or activation."
    check_generator_manifest(report, gas_generator)
    if owner_plan:
        report.update(nature_profile=OWNER_TREE_CANDIDATE, tree_source_commit=OWNER_TREE_COMMIT)
        report["notes"] += (" Explicit owner-selected HD tree candidate; remaining 93 nature LODs from requested Git revision."
                            " Historical all-44 gallery and E281 geometry/native acceptance remain separate.")
    if verify_only:
        # A fleet wrapper can stage ancillary assets in addition to the base
        # bank; the requested files and all nature picks must still match.
        stored_files = stored.get("files", {})
        if (stored.get("source_commit") != commit
                or stored.get("nature_families") != selected_nature
                or stored.get("nature_sources") != report["nature_sources"]
                or any(stored.get(k)!=report.get(k) for k in ("desert_profile","desert_families","desert_manifest_sha256","riparian_profile"))
                or any(stored_files.get(p) != m for p, m in files.items())
                or any(nature_related(p, m) and p not in files for p, m in stored_files.items())):
            raise ValueError("Staged source manifest does not prove exact selected vegetation and requested asset bytes")
        if owner_plan:
            paths = [entry["path"].casefold() for entry in stored_files.values()]
            if len(set(paths)) != len(paths):
                raise ValueError("Duplicate runtime destinations in candidate manifest")
    else:
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"FOREST_NATURE_SELECTION_OK families={len(selected_nature)} sources={dict(nature_sources)} exact_lods={len(selected_nature) * 3}")
    print(f"FOREST_ASSET_{'VERIFY' if verify_only else 'STAGE'}_OK files={len(files)} bytes={report['total_bytes']} {dict(counts)} external_refs={len(refs)} unique={report['unique_dependencies']} source={commit}")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path, help="Isolated Bevy asset root")
    parser.add_argument("--rev", default="HEAD", help="Tracked source revision (default HEAD)")
    parser.add_argument("--verify-only", action="store_true", help="Verify staged bytes and dependencies without writes")
    parser.add_argument("--owner-trees", action="store_true",
                        help="Stage/verify explicit pinned HD tree candidate (default stays approved original; E281 and historical gallery gates separate)")
    parser.add_argument("--fieldbook", action="store_true", help="Stage/verify exact original Lunex menu asset closure in a fresh root")
    parser.add_argument("--weather", action="store_true", help="Stage/verify exact original weather/visor/ambience additions")
    parser.add_argument("--gas-generator", action="store_true", help="Stage/verify explicitly selected original generator GLB and terms; native activation not implied")
    args = parser.parse_args()
    repo = Path(__file__).resolve().parent.parent
    commit = run_git(repo, "rev-parse", "--verify", args.rev + "^{commit}").decode("ascii").strip()
    stage(repo, commit, args.out.resolve(), args.verify_only, owner_trees=args.owner_trees, fieldbook=args.fieldbook, weather=args.weather, gas_generator=args.gas_generator)


if __name__ == "__main__":
    main()
