"""E271 read-only, explicit immutable Forest candidate asset contract.

This is not a packager, game launch, source build, licensing opinion or native
acceptance. The historical verifier remains a separate default. Reconstruct
the requested packager's source inventory and every ordinary GLB dependency
from the pinned Git tree and actual staged headers, rather than trusting an
incomplete manifest. HD pinned aliases are checked by the existing verifier.
A separate optional notice directory can be checked against exact original
source documents without modifying runtime assets or any existing package.
"""
from __future__ import annotations

from collections import deque
import hashlib
import json
from pathlib import Path, PurePosixPath
import posixpath
import re
import struct
from urllib.parse import unquote, urlsplit

import forest_preview_assets as preview
from forest_evening_package_check import (
    CheckError, git, git_tree, hashes, is_link, require, runtime_path,
    safe_file, safe_relative, unique_object,
)
from forest_fieldbook_assets import (
    FIELDBOOK_ASSETS, FIELDBOOK_INDUSTRY_MODELS, FIELDBOOK_INDUSTRY_TEXTURES, FIELDBOOK_JETPACK_MODELS,
)
from forest_fleet_assets import FLEET_MODELS, FLEET_ROOT, ENGINE_AUDIO, TOOL_AUDIO, FONTS
from forest_owner_tree_bank import OWNER_TREE_COMMIT, ORIGINAL_TREE_SOURCES, plan_owner_trees
from forest_weather_assets import WEATHER_ASSETS
from forest_brand_assets import (BRAND_ROOT, BRAND_MANIFEST, BRAND_NOTICE, BRAND_ART_NOTICE, BRAND_FONT_LICENSES, BRAND_ICON_ALIASES,
    load_brand_manifest, check_brand_manifest, check_brand_namespace)
from forest_generator_assets import (GENERATOR_CONTRACT, GENERATOR_ASSETS, GENERATOR_MODEL_SOURCE,
    GENERATOR_MODEL_COMMIT, GENERATOR_TERMS_COMMIT, check_generator_manifest,
    verify_generator_sources, check_generator_document)

PROFILES = ("fieldbook", "normal-station-hd", "hd-network-v16", "normal-station-hd-tracks", GENERATOR_CONTRACT)
MAX_GLB_JSON = 64 * 1024 * 1024
MAX_NOTICE_BYTES = 8 * 1024 * 1024
FORBIDDEN_COMPONENTS = {"review", "reviews", "proof", "proofs", "test", "tests", "fixtures", "private", "raw", "source", "sources", "preview", "previews", "probes"}
# Exact new local station routes, as opposed to historical Complete or rear
# station variants. Check actual native source literals against this policy.
STATION_PATHS = {
    ("Workshop", "Left"): "forest/claude/infrastructure/workshop/workshop_left_lod0.glb",
    ("Workshop", "Right"): "forest/claude/infrastructure/workshop/workshop_right_lod0.glb",
    ("Hangar", "Left"): "forest/claude/infrastructure/hangar/hangar_left.glb",
    ("Hangar", "Right"): "forest/claude/infrastructure/hangar/hangar_right.glb",
}
BASE_PATH = "forest/claude/infrastructure/base/models/homebase_lod0.glb"


def clean_payload_path(value: str) -> None:
    parts = safe_relative(value).parts
    require(not any(p.casefold() in FORBIDDEN_COMPONENTS for p in parts),
            f"Development/review or private asset in explicit candidate: {value}")


def selected_inventory(tree: dict[str, str], owner_trees: bool, *, gas_generator: bool = False, brand_paths=()) -> set[str]:
    # The existing fleet wrapper adds this exact root/files before calling the
    # base selector. Do not mutate globals or run its staging/verification.
    required = (set(preview.EXTRA_FILES) | set(FLEET_MODELS) | set(ENGINE_AUDIO)
                | set(TOOL_AUDIO) | set(FONTS) | set(FIELDBOOK_ASSETS) | set(FIELDBOOK_JETPACK_MODELS) | set(WEATHER_ASSETS))
    if gas_generator:
        required.update(GENERATOR_ASSETS)
    required.update(brand_paths)
    if preview.RIPARIAN_SOURCE in tree or preview.RIPARIAN_NOTICE in tree:
        require({preview.RIPARIAN_SOURCE,preview.RIPARIAN_NOTICE} <= tree.keys(),
                "Incomplete E290 riparian original source/notice closure")
        required.add(preview.RIPARIAN_SOURCE)
    require(required <= tree.keys(), f"Missing selected source payloads: {sorted(required-tree.keys())[:12]}")
    roots = (*preview.ROOTS, *preview.EXTRA_ROOTS, FLEET_ROOT, *sorted(ENGINE_AUDIO))
    out = set(required)
    for path in tree:
        if not path.startswith(roots):
            continue
        if path.startswith(FLEET_ROOT) and PurePosixPath(path).suffix.lower() == ".glb":
            out.add(path)
        elif preview.selected(path, fieldbook=True, weather=True):
            out.add(path)
    if owner_trees:
        out.difference_update(ORIGINAL_TREE_SOURCES)
    return out


def actual_glb_header(root: Path, entry: dict) -> dict:
    file = safe_file(root, entry["path"])
    before = file.stat()
    require(before.st_size == entry["bytes"], f"GLB size changed: {entry['path']}")
    with file.open("rb") as stream:
        header = stream.read(20)
        require(len(header) == 20, f"Truncated actual GLB: {entry['path']}")
        magic, version, length, size, kind = struct.unpack("<4sIIII", header)
        require(magic == b"glTF" and version == 2 and length == before.st_size
                and kind == 0x4E4F534A and 0 < size <= min(MAX_GLB_JSON, length - 20),
                f"Invalid actual GLB JSON/header: {entry['path']}")
        raw = stream.read(size)
    after = file.stat()
    require(len(raw) == size and before.st_mtime_ns == after.st_mtime_ns
            and before.st_size == after.st_size and before.st_ino == after.st_ino,
            f"Actual GLB changed during dependency read: {entry['path']}")
    doc = json.loads(raw, object_pairs_hook=unique_object)
    require(isinstance(doc, dict) and isinstance(doc.get("scenes"), list) and bool(doc["scenes"]),
            f"No actual loadable GLB scene: {entry['path']}")
    return doc


def ordinary_dependencies(source: str, entry: dict, doc: dict) -> set[str]:
    out: set[str] = set()
    for category in ("images", "buffers"):
        rows = doc.get(category, [])
        require(isinstance(rows, list), f"Invalid GLB resource list: {source}:{category}")
        for row in rows:
            require(isinstance(row, dict), f"Invalid actual GLB resource: {source}:{category}")
            uri = row.get("uri")
            if uri is None:
                continue
            require(isinstance(uri, str) and bool(uri), f"Invalid actual GLB URI: {source}")
            if uri.startswith("data:"):
                continue
            parsed = urlsplit(uri)
            path = unquote(parsed.path)
            require(not (parsed.scheme or parsed.netloc or parsed.query or parsed.fragment
                         or path.startswith("/") or "\\" in path or ":" in path
                         or any(ord(c) < 32 for c in path)),
                    f"External/absolute/invalid actual GLB URI: {source}: {uri}")
            dep = posixpath.normpath(posixpath.join(posixpath.dirname(source), path))
            clean_payload_path(dep)
            if source in FIELDBOOK_INDUSTRY_MODELS:
                require(dep in FIELDBOOK_INDUSTRY_TEXTURES, f"Unexpected original industry trim: {source}: {dep}")
            else:
                prefix = next((p for p in (*preview.ROOTS, FLEET_ROOT, "assets/models/player/")
                               if source.startswith(p)), None)
                require(prefix is not None and dep.startswith(prefix), f"Actual GLB resource escapes approved source root: {source}: {dep}")
            if source in preview.PLAYER_MODELS:
                require(dep in preview.PLAYER_TEXTURES, f"Unexpected original player texture: {source}: {dep}")
            resolved = posixpath.normpath(posixpath.join(posixpath.dirname(entry["path"]), path))
            require(resolved == runtime_path(dep), f"Actual staged GLB URI maps to another runtime path: {source}: {dep}")
            out.add(dep)
    return out


def exact_inventory(repo: Path, commit: str, tree: dict[str, str], root: Path,
                    entries: dict, owner_trees: bool, *, gas_generator: bool = False) -> tuple[dict, tuple[str, dict[str, str]] | None]:
    brand_rows, _ = load_brand_manifest(tree, lambda path: git(repo, "show", f"{commit}:{path}"))
    expected_roots = selected_inventory(tree, owner_trees, gas_generator=gas_generator, brand_paths=brand_rows)
    try:
        native_audio = source_text(repo,commit,preview.RIPARIAN_NATIVE)
    except CheckError:
        native_audio = ""
    require(preview.riparian_declared(native_audio) == (preview.RIPARIAN_SOURCE in expected_roots),
            "E290 riparian selected native/source closure differs")
    pinned = None
    aliases: set[str] = set()
    if owner_trees:
        pinned = git_tree(repo, OWNER_TREE_COMMIT)
        plan = plan_owner_trees(tree, pinned[1], source_commit=pinned[0])
        aliases = {asset.manifest_key for asset in plan.values()}
        require(len(aliases) == len(plan) and not (aliases & expected_roots), "Duplicate selected pinned asset key")
    queue = deque(sorted(expected_roots))
    actual: set[str] = set()
    dependency_edges: set[tuple[str, str]] = set()
    glbs = 0
    while queue:
        src = queue.popleft()
        if src in actual:
            continue
        clean_payload_path(src)
        require(src in tree and src not in aliases and not src.startswith(preview.CLAUDE_NATURE_ROOTS)
                and (not owner_trees or src not in ORIGINAL_TREE_SOURCES),
                f"Unapproved or replaced ordinary candidate source: {src}")
        entry = entries.get(src)
        require(isinstance(entry, dict), f"Missing independently selected/linked candidate asset: {src}")
        clean_payload_path(entry["path"])
        require(entry["git_blob"] == tree[src] and entry["path"] == runtime_path(src),
                f"Wrong immutable source or runtime destination: {src}")
        actual.add(src)
        if src == preview.RIPARIAN_SOURCE:
            require(entry["bytes"] == preview.RIPARIAN_SIZE and entry["sha256"] == preview.RIPARIAN_SHA256,
                    "Original E290 selected riparian PCM identity changed")
            riparian_file = safe_file(root,entry["path"])
            require(hashes(riparian_file,blob_length=len(tree[src])) == (entry["bytes"],entry["sha256"],tree[src]),
                    "Staged E290 actual CC0 riparian PCM differs from immutable source")
            preview.riparian_document(riparian_file.read_bytes())
        if src in GENERATOR_ASSETS:
            require(gas_generator and hashes(safe_file(root, entry["path"]), blob_length=len(tree[src]))
                    == (entry["bytes"], entry["sha256"], tree[src]), f"Actual selected generator payload mismatch: {src}")
        if src.endswith(".glb"):
            glbs += 1
            doc = actual_glb_header(root, entry)
            if src == GENERATOR_MODEL_SOURCE:
                check_generator_document(doc)
            deps = ordinary_dependencies(src, entry, doc)
            dependency_edges.update((src, dep) for dep in deps)
            queue.extend(sorted(deps))
    for key in aliases:
        clean_payload_path(key)
        require(key in entries, f"Missing exact selected HD source alias: {key}")
        clean_payload_path(entries[key]["path"])
    expected = actual | aliases
    require(expected == set(entries), f"Unexpected or incomplete explicit candidate inventory: missing={sorted(expected-set(entries))[:8]} extra={sorted(set(entries)-expected)[:8]}")
    return ({"source_commit": commit, "independent_selected_roots": len(expected_roots),
             "ordinary_glbs_checked_for_actual_uri_closure": glbs,
             "ordinary_dependency_edges": len(dependency_edges),
             "actual_unique_ordinary_dependencies": len({d for _, d in dependency_edges}),
             "pinned_aliases_previously_verified": len(aliases), "exact_payload_count": len(expected)}, pinned)


def source_text(repo: Path, commit: str, path: str) -> str:
    return git(repo, "show", f"{commit}:{path}").decode("utf-8-sig", "strict")


def source_literal(pattern: str, content: str, label: str) -> str:
    hits = re.findall(pattern, content)
    require(len(hits) == 1, f"Current native {label} pin must be explicit and unique")
    return hits[0]


def base_model_spec(repo: Path, commit: str) -> tuple[str, str, int, str]:
    # Parse the exact constants in the compiled source revision; do not
    # accept arbitrary manifest rows, the working checkout or old art.
    base = source_text(repo, commit, "src/forest_planet/global_homebase.rs")
    path = source_literal(r'pub const HOMEBASE_MODEL_PATH\s*:\s*&str\s*=\s*"([^"\r\n]+)"\s*;', base, "Base path")
    require(path == BASE_PATH, "Explicit station asset contract needs review of new Base path")
    size = int(source_literal(r'pub const NORMAL_HOMEBASE_MODEL_BYTES\s*:\s*u64\s*=\s*([0-9_]+)\s*;', base, "Base bytes").replace("_", ""))
    oid = source_literal(r'pub const NORMAL_HOMEBASE_MODEL_GIT_BLOB\s*:\s*&str\s*=\s*"([0-9a-f]{40})"\s*;', base, "Base blob")
    return base, path, size, oid


def station_model_pins(repo: Path, commit: str, entries: dict) -> list[dict]:
    base, path, size, oid = base_model_spec(repo, commit)
    pins: dict[str, tuple[int, str]] = {path: (size, oid)}
    station = source_text(repo, commit, "src/forest_planet/global_station.rs")
    role_hits = re.findall(r'Normal(Workshop|Hangar)Side::(Left|Right)\s*=>\s*StationAssetPin\s*\{[^}]*?\bbytes\s*:\s*([0-9_]+)\s*,[^}]*?\bgit_blob\s*:\s*"([0-9a-f]{40})"\s*\}', station)
    require(len(role_hits) == 4 and {(a,b) for a,b,_,_ in role_hits} == set(STATION_PATHS), "Current native paid station pin inventory incomplete/ambiguous")
    for role, side, n, oid in role_hits:
        path = STATION_PATHS[(role, side)]
        require(base.count('"' + path + '"') == 1, f"Actual native selected original station path changed: {path}")
        pins[path] = (int(n.replace("_", "")), oid)
    fleet = source_text(repo, commit, "src/forest_planet/hd_fleet_model_bank.rs")
    hits = re.findall(r'ExpectedFile\s*\{\s*path\s*:\s*"([^"\r\n]+)"\s*,\s*bytes\s*:\s*([0-9_]+)\s*,\s*oid\s*:\s*"([0-9a-f]{40})"\s*\}', fleet)
    require(len(hits) == 15 and {"assets/"+path for path,_,_ in hits} == set(FLEET_MODELS), "Actual native HD Fleet original pin inventory incomplete/ambiguous")
    for path, n, oid in hits:
        require(path not in pins, "Duplicate actual native original model path")
        pins[path] = (int(n.replace("_", "")), oid)
    reports = original_model_pins(entries, pins)
    require(len(reports) == 20, "Expected one Base, four station sides and fifteen original Fleet GLBs")
    return reports


def original_model_pins(entries: dict, pins: dict[str, tuple[int, str]]) -> list[dict]:
    reports = []
    for path, (n, oid) in sorted(pins.items()):
        src = ("art/claude-cozy/"+path.removeprefix("forest/claude/")) if path.startswith("forest/claude/") else "assets/"+path
        row = entries.get(src)
        require(isinstance(row, dict) and row["path"] == path and row["bytes"] == n and row["git_blob"] == oid,
                f"Staged package differs from current actual frozen native original pin: {path}")
        reports.append({"path": path, "source_path": src, "bytes": n, "git_blob": oid})
    return reports


def hd_network_base_pin(repo: Path, commit: str, entries: dict) -> list[dict]:
    # This on-foot world selects the same authored Base but no paid Station
    # wings or HD Fleet. Their ordinary files remain in the common Fieldbook
    # inventory, not additional frozen/live capability pins.
    _, path, size, oid = base_model_spec(repo, commit)
    return original_model_pins(entries, {path: (size, oid)})


def robot_track_model_pins(repo: Path, commit: str, entries: dict) -> list[dict]:
    # The separately selected support-plane profile binds both actual original
    # robot GLB byte identities; the ordinary historical industry inventory
    # is not by itself the track support recipe. Read the actual Rust pins.
    source = source_text(repo, commit, "src/forest_planet/robot_contact_plane.rs")
    hits = re.findall(r'OriginalRobotPin\s*\{\s*path\s*:\s*"([^"\r\n]+)"\s*,\s*blob\s*:\s*"([0-9a-f]{40})"\s*,\s*bytes\s*:\s*([0-9_]+)\s*\}', source)
    expected = {"models/bots/kleiner_roboter.glb", "models/bots/grosser_roboter.glb"}
    require(len(hits) == 2 and {path for path, _, _ in hits} == expected
            and source.count('"forest-original-tracked-robot-support-v1"') == 1,
            "Current original robot track pin inventory/recipe incomplete or ambiguous")
    pins = {path: (int(size.replace("_", "")), oid) for path, oid, size in hits}
    return original_model_pins(entries, pins)


# Exact source-document closure for the staged families. These are provenance
# and original license documents, not a claim that every source has a license
# appropriate for commercial publication. Cargo license closure remains E171.
CURRENT_NOTICES = {
    "art/README.md", "assets/fonts/QUELLE.md", "assets/fonts/FiraSans-License.txt", "assets/fonts/FiraMono-License.txt",
    "assets/audio/CREDITS.md", "assets/audio/engines/CREDITS.md", "assets/audio/menu/CREDITS.md",
    "assets/audio/tools/CREDITS.md", "assets/audio/waldflotte/CREDITS.md", "assets/audio/world/CREDITS.md",
    "assets/audio/ice_layers/README.md", "assets/studio/ambience/CREDITS.md", "assets/studio/ambience/manifest.json",
    "tools/firing_order/upstream/LICENSE", "assets/models/player/README.md", "assets/models/e226/README.md",
    "assets/models/bots/README.md", "assets/models/supply/README.md", "assets/models/jetpack/README.md",
    "assets/ui/catalog/QUELLE.md", "assets/materials/trims/common/README.md",
    "assets/materials/trims/tech/README.md", "assets/studio/cozy/icons/manifest.json",
} | {f"art/vegetation/{family}/{name}" for family in ("conifers", "fungi", "groundcover", "rocks-deadwood", "shrub-flower", "trees")
     for name in ("README.md", "manifest.json")} | {f"art/claude-cozy/{family}/README.md" for family in
        ("discoveries", "effekte", "figur", "infrastructure", "landmarks", "texturen", "tiere", "villages")}
PINNED_TREE_NOTICES = {"art/README.md", "art/claude-cozy/nature/README.md", "art/claude-cozy/texturen/README.md"}
DESERT_NOTICES = {"art/desert/README.md", "art/desert/manifest.json"}
DESERT_RUNTIME_SOURCES = {f"assets/forest/desert/{stem}_lod{lod}.glb"
                          for stem in ("saguaro", "sandstone_arch") for lod in range(3)}


def current_notice_paths(tree):
    # Selected separate E290 assets do not change the historical 44-family
    # bank's exact notice count. Assert complete original source closure if
    # either the new asset bytes or the new source documents are present.
    notices = set(CURRENT_NOTICES)
    if BRAND_MANIFEST in tree:
        require({BRAND_NOTICE, BRAND_ART_NOTICE} <= tree.keys(), "Branding source notice closure missing")
        notices.update({BRAND_MANIFEST, BRAND_NOTICE, BRAND_ART_NOTICE})
        if BRAND_ICON_ALIASES in tree:
            notices.add(BRAND_ICON_ALIASES)
        for font, notice in BRAND_FONT_LICENSES.items():
            if font in tree:
                require(notice in tree, f"Original branded font notice missing: {notice}")
                notices.add(notice)
    if DESERT_RUNTIME_SOURCES & tree.keys() or DESERT_NOTICES & tree.keys():
        require(DESERT_RUNTIME_SOURCES <= tree.keys() and DESERT_NOTICES <= tree.keys(),
                "Incomplete original desert asset/notice source closure")
        notices.update(DESERT_NOTICES)
    if preview.RIPARIAN_SOURCE in tree or preview.RIPARIAN_NOTICE in tree:
        require({preview.RIPARIAN_SOURCE,preview.RIPARIAN_NOTICE} <= tree.keys(),
                "Incomplete E290 riparian original source/notice closure")
        notices.add(preview.RIPARIAN_NOTICE)
    return notices



def notice_rows(repo: Path, commit: str, tree: dict[str, str], paths: set[str]) -> list[dict]:
    require(paths <= tree.keys(), f"Required original asset notice/provenance missing in {commit}: {sorted(paths-tree.keys())}")
    rows = []
    for src in sorted(paths):
        oid = tree[src]
        n = int(git(repo, "cat-file", "-s", oid).decode("ascii").strip())
        require(0 < n <= MAX_NOTICE_BYTES, f"Invalid original notice size: {src}")
        data = git(repo, "cat-file", "blob", oid)
        require(len(data) == n, f"Original notice size changed: {src}")
        blob = hashlib.new("sha1" if len(oid) == 40 else "sha256")
        blob.update(f"blob {n}\0".encode("ascii")); blob.update(data)
        require(blob.hexdigest() == oid, f"Original notice blob differs from immutable source: {src}")
        rows.append({"source_commit": commit, "source_path": src, "git_blob": oid,
                     "bytes": n, "sha256": hashlib.sha256(data).hexdigest(),
                     "notice_relative_path": f"{commit}/{src}"})
    return rows


def generator_notice_rows(repo: Path) -> list[dict]:
    # Original authored model/terms notes only in the distinct selection;
    # no editable model script or additional file in the runtime root.
    rows = []
    for origin, paths in (
        (GENERATOR_MODEL_COMMIT, {"docs/abnahme/E268-gas-generator.md"}),
        (GENERATOR_TERMS_COMMIT, {"docs/abnahme/E268-gas-generator-terms.md"}),
    ):
        pinned, tree = git_tree(repo, origin)
        require(pinned == origin, "Original generator provenance commit mismatch")
        rows.extend(notice_rows(repo, pinned, tree, paths))
    return rows


def verify_notices(notice_root: Path | None, runtime_root: Path, rows: list[dict]) -> dict:
    report = {"planned_original_asset_notice_files": len(rows), "original_asset_notice_rows": rows,
              "packaged_asset_notices_verified": False, "actual_dependency_license_closure_verified": False,
              "commercial_license_approval": False}
    if notice_root is None:
        return report
    require(notice_root.is_dir() and not is_link(notice_root), "Explicit separate notice root must be a regular directory")
    root = notice_root.resolve(); runtime = runtime_root.resolve()
    require(not (root == runtime or root.is_relative_to(runtime) or runtime.is_relative_to(root)),
            "Notice root overlaps immutable staged runtime assets")
    expected = {row["notice_relative_path"] for row in rows}
    require(len(expected) == len(rows), "Duplicate explicit notice destination")
    for row in rows:
        p = safe_file(root, row["notice_relative_path"])
        require(hashes(p, blob_length=len(row["git_blob"])) == (row["bytes"], row["sha256"], row["git_blob"]),
                f"Actual packaged original asset notice bytes differ: {row['notice_relative_path']}")
    found = set()
    for p in root.rglob("*"):
        require(not is_link(p), f"Explicit notice root link/reparse indirection: {p}")
        if p.is_file():
            found.add(p.relative_to(root).as_posix())
    require(found == expected, "Explicit notice directory missing or contains unlisted files")
    report.update(packaged_asset_notices_verified=True, packaged_notice_root=str(root))
    return report


def verify_release_asset_contract(repo: Path, commit: str, root: Path, manifest: dict, *,
                                  profile: str, owner_trees: bool, notice_root: Path | None = None) -> dict:
    require(profile in PROFILES, "Unknown explicit candidate asset contract")
    require(profile not in ("normal-station-hd", "hd-network-v16", "normal-station-hd-tracks", GENERATOR_CONTRACT) or owner_trees,
            "Selected original HD world requires explicit approved HD trees")
    gas_generator = profile == GENERATOR_CONTRACT
    check_generator_manifest(manifest, gas_generator)
    pinned_commit, tree = git_tree(repo, commit)
    require(pinned_commit == commit == manifest.get("source_commit"), "Candidate contract requires exact immutable selected commit")
    brand_rows, digest = load_brand_manifest(tree, lambda path: git(repo, "show", f"{commit}:{path}"))
    check_brand_manifest(manifest, brand_rows, digest)
    check_brand_namespace(root, brand_rows)
    entries = manifest.get("files")
    require(isinstance(entries, dict) and bool(entries), "Candidate source inventory missing")
    generator_pins = verify_generator_sources(repo, commit, git) if gas_generator else []
    inventory, pinned = exact_inventory(repo, commit, tree, root, entries, owner_trees, gas_generator=gas_generator)
    if profile in ("normal-station-hd", "normal-station-hd-tracks", GENERATOR_CONTRACT):
        pins = station_model_pins(repo, commit, entries)
    elif profile == "hd-network-v16":
        require(inventory["pinned_aliases_previously_verified"] == 54, "V16 requires the exact 39 GLB + 15 texture HD aliases")
        pins = hd_network_base_pin(repo, commit, entries)
    else:
        pins = []
    notice_plan = notice_rows(repo, commit, tree, current_notice_paths(tree))
    if pinned:
        notice_plan.extend(notice_rows(repo, pinned[0], pinned[1], PINNED_TREE_NOTICES))
    if gas_generator:
        notice_plan.extend(generator_notice_rows(repo))
    result = {"schema": "forest-release-asset-contract/1", "selected_contract": profile,
              "exact_asset_inventory_verified": True, "ordinary_glb_uri_closure_verified": True,
              "immutable_original_station_fleet_pins": pins, "inventory": inventory,
              "notices": verify_notices(notice_root, root, notice_plan),
              "native_gameplay_proof": False, "release_approved": False}
    if profile in ("normal-station-hd-tracks", GENERATOR_CONTRACT):
        require(inventory["pinned_aliases_previously_verified"] == 54, "Selected original tracked Solo needs the exact HD bank")
        result["immutable_original_robot_track_pins"] = robot_track_model_pins(repo, commit, entries)
    if gas_generator:
        result["immutable_original_generator_pins"] = generator_pins
    return result


def main(argv=None):
    """Independent original notice-directory check only; no runtime rehash.

    This is used after a previously verified asset contract has supplied its
    immutable notice plan to the local candidate packager. Re-derive the exact
    notice list from Git, rather than trusting a caller-authored plan.
    """
    import argparse
    cli = argparse.ArgumentParser(description=main.__doc__)
    cli.add_argument("--repo", type=Path, required=True)
    cli.add_argument("--source-commit", required=True)
    cli.add_argument("--runtime-root", type=Path, required=True)
    cli.add_argument("--notice-root", type=Path, required=True)
    cli.add_argument("--owner-trees", action="store_true")
    cli.add_argument("--gas-generator", action="store_true", help="Include only the selected original generator provenance documents")
    args = cli.parse_args(argv)
    try:
        commit, tree = git_tree(args.repo, args.source_commit)
        require(commit == args.source_commit, "Explicit notice check requires exact immutable selected commit")
        rows = notice_rows(args.repo, commit, tree, current_notice_paths(tree))
        if args.owner_trees:
            pinned, pinned_tree = git_tree(args.repo, OWNER_TREE_COMMIT)
            rows.extend(notice_rows(args.repo, pinned, pinned_tree, PINNED_TREE_NOTICES))
        if args.gas_generator:
            require(args.owner_trees, "Generator notices require the selected approved HD asset contract")
            verify_generator_sources(args.repo, commit, git)
            rows.extend(generator_notice_rows(args.repo))
        result = {"schema": "forest-candidate-asset-notices/1", "source_commit": commit,
                  "owner_trees_candidate": args.owner_trees,
                  "notices": verify_notices(args.notice_root, args.runtime_root, rows),
                  "runtime_asset_contract_rechecked": False, "release_approved": False}
    except (OSError, ValueError, TypeError, KeyError, CheckError) as exc:
        print(json.dumps({"schema": "forest-candidate-asset-notices/1", "status": "failed", "error": str(exc)}))
        return 1
    print(json.dumps(result, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
