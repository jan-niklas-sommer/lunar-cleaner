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
    for name in ("hand_l", "hand_r", "hand_l_gast", "hand_r_gast")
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
EXTRA_ROOTS = (
    *sorted(TOOL_ASSETS | MAP_ICONS | HUD_EQUIPMENT_ICONS | PLAYER_MODELS | PLAYER_TEXTURES),
    "assets/balancing.toml",
    "assets/audio/tools/",
    "assets/fonts/",
    "assets/audio/ice_layers/",
    "assets/audio/world/",
    "assets/studio/ambience/",
    "assets/studio/skybox-probe/",
    "assets/studio/cozy/hud/",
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


def selected(path):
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
        )
    return (path in EXTRA_FILES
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
        if prefix is None or not dep.startswith(prefix):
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


def nature_family_report(files, dependencies, layout, global_picker, local_picker, read_source=None):
    """Prove the source, complete LOD chain and actual layout path selection.

    This is not a second catalog: the names are extracted from the three Rust
    placement constants at the requested revision. Every family must use the exact user-approved
    art/vegetation pack, not Claude's rematerialized variation or the older
    assets/nature/models runtime set.
    """
    choices = {}
    trees = tree_catalog_text(layout, read_source)
    for constant, source in (("TREES", "approved"), ("UNDERSTORY_ACCENTS", "approved"),
                             ("UNDERSTORY_APPROVED", "approved")):
        text = trees if constant == "TREES" else layout
        match = re.search(r"const " + constant + r"\s*:[^=]+?=\s*&\[(.*?)\n\];", text, re.S)
        if match is None:
            raise ValueError(f"Missing Rust vegetation catalog: {constant}")
        for stem in re.findall(r'"([^"\n]+)"', match.group(1)):
            if stem in choices:
                raise ValueError(f"Duplicate vegetation family: {stem}")
            choices[stem] = source
    if len(choices) != 44 or set(choices) != set(re.findall(r'species\(\s*"([^"\n]+)"', global_picker)):
        raise ValueError("Local and global approved vegetation catalogs differ")
    if '"forest/nature/{stem}_lod{lod}.glb"' not in local_picker or '"forest/nature/{}_lod{}.glb"' not in global_picker:
        raise ValueError("Native vegetation picker does not request the approved original runtime root")
    prefix = "art/vegetation/"
    delivered = {p[len(prefix):-len("_lod0.glb")] for p in files
                 if p.startswith(prefix) and p.endswith("_lod0.glb")}
    if delivered != choices.keys():
        raise ValueError(f"Approved vegetation inventory differs from layout: missing={sorted(choices.keys()-delivered)}, extra={sorted(delivered-choices.keys())}")
    if any(p.startswith(CLAUDE_NATURE_ROOTS) for p in files):
        raise ValueError("Unapproved Claude vegetation alias staged")
    report = {}
    for stem, selected_source in sorted(choices.items()):
        if selected_source != "approved" or stem not in delivered:
            raise ValueError(f"Unapproved layout nature selection: {stem}: {selected_source}")
        lods = []
        for lod in range(3):
            path = prefix + stem + f"_lod{lod}.glb"
            if path not in files:
                raise ValueError(f"Missing selected LOD{lod} for {stem}: {path}")
            refs = sorted(dependencies.get(path, set()))
            if files[path]["path"] != f"forest/nature/{stem}_lod{lod}.glb" or any(not ref.startswith(prefix) for ref in refs):
                raise ValueError(f"Approved vegetation GLB or dependencies mapped outside original bank: {path}")
            lods.append({"lod": lod, "source_path": path, "runtime_path": files[path]["path"],
                         "git_blob": files[path]["git_blob"], "sha256": files[path]["sha256"],
                         "texture_dependencies": refs})
        report[stem] = {"selected_source": selected_source, "lods": lods}
    return report


def destination_path(out, path):
    dest = (out / runtime_path(path)).resolve()
    if not dest.is_relative_to(out):
        raise ValueError(f"Destination escapes staging root: {path}")
    return dest


def stage(repo, commit, out, verify_only=False):
    # Never silently retain or erase alternate models in a previously staged
    # directory. Ask the caller to choose a fresh isolated output instead.
    for alias in CLAUDE_NATURE_RUNTIME:
        stale = out / alias
        if stale.exists() or stale.is_symlink():
            raise ValueError(f"Unapproved vegetation runtime alias exists: {stale}; choose a fresh output directory")
    inventory = blob_inventory(repo, commit)
    missing = EXTRA_FILES - inventory.keys()
    if missing:
        raise ValueError(f"Missing required ancillary assets: {sorted(missing)}")
    queue = deque(sorted(p for p in inventory if selected(p)))
    files = {}
    refs = []
    counts = Counter()
    with GitBlobs(repo) as blobs:
        while queue:
            source = queue.popleft()
            if source in files:
                continue
            if source.startswith(CLAUDE_NATURE_ROOTS):
                raise ValueError(f"Unapproved Claude vegetation dependency requested: {source}")
            oid = inventory.get(source)
            if oid is None:
                raise ValueError(f"Missing tracked dependency: {source}")
            data = blobs.read(oid)
            if source.endswith(".glb"):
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
            dest = destination_path(out, source)
            sha256 = hashlib.sha256(data).hexdigest()
            if dest.is_file() and hashlib.sha256(dest.read_bytes()).hexdigest() == sha256:
                pass
            elif verify_only:
                raise ValueError(f"Missing or altered staged file: {dest}")
            else:
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
                if hashlib.sha256(dest.read_bytes()).hexdigest() != sha256:
                    raise ValueError(f"Staged hash mismatch: {dest}")
            files[source] = {"path": runtime_path(source), "git_blob": oid, "sha256": sha256, "bytes": len(data)}
    for model, dep in refs:
        if dep not in files or not destination_path(out, dep).is_file():
            raise ValueError(f"Unclosed GLB dependency: {model}: {dep}")
    dependency_map = {}
    for model, dep in refs:
        dependency_map.setdefault(model, set()).add(dep)
    # All source/selector checks are bound to --rev, never a different
    # mutable checkout or the old local test branch.
    read_source = lambda path: run_git(repo, "show", f"{commit}:{path}").decode("utf-8-sig")
    selected_nature = nature_family_report(
        files, dependency_map,
        read_source("src/forest_planet/preview_layout.rs"),
        read_source("src/forest_planet/global_decor_render.rs"),
        read_source("src/forest_planet/preview_nature_lod.rs"),
        read_source=read_source,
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
    manifest = (out / "forest/asset-manifest.json").resolve()
    if not manifest.is_relative_to(out):
        raise ValueError("Manifest path escapes staging root")
    if verify_only:
        if not manifest.is_file():
            raise ValueError(f"Missing staged source manifest: {manifest}")
        stored = json.loads(manifest.read_text(encoding="utf-8"))
        # A fleet wrapper can stage ancillary assets in addition to the base
        # bank; the requested files and all nature picks must still match.
        if stored.get("source_commit") != commit or stored.get("nature_families") != selected_nature or stored.get("nature_sources") != report["nature_sources"] or any(stored.get("files", {}).get(p) != m for p,m in files.items()) or any(p.startswith(CLAUDE_NATURE_ROOTS) for p in stored.get("files", {})):
            raise ValueError("Staged source manifest does not prove exact approved vegetation and requested asset bytes")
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
    args = parser.parse_args()
    repo = Path(__file__).resolve().parent.parent
    commit = run_git(repo, "rev-parse", "--verify", args.rev + "^{commit}").decode("ascii").strip()
    stage(repo, commit, args.out.resolve(), args.verify_only)


if __name__ == "__main__":
    main()
