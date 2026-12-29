#!/usr/bin/env python3
"""Exact owner-selected E286 tree bank for E244 (pure packaging policy).

Owner decision and provenance: docs/abnahme/E286-tree-provenance.md.
The 18:23 tree bank is pinned to one Git revision, irrespective of HEAD.
The other 31 approved vegetation families are never selected for replacement.

Integration: pass the actual requested-revision original inventory and the
actual OWNER_TREE_COMMIT inventory (Git ls-tree path -> Git blob OID). Exclude
ORIGINAL_TREE_SOURCES from the ordinary stage queue. Plan the 54 pinned
payloads, parse actual Git-verified GLB JSON for tree_texture_dependencies
(or collect_tree_dependencies), and close all references before copying any
bytes. Verify each file with TreeAsset.manifest_record. The normal material
bank forest/claude/texturen remains independent of the extra aliases below.
Neither a self-reported manifest nor a renamed GLB is provenance evidence.
This helper doesn't stage files, import meshes, or assert visual acceptance.
"""

from dataclasses import dataclass
import hashlib
import posixpath
import re
from collections.abc import Mapping, Iterable


OWNER_TREE_COMMIT = "0f0f728d541ad001b0a14cc68d0cc58eb628e73f"
OWNER_TREE_SOURCE_LABEL = "owner-confirmed-high-detail-18-23"
ORIGINAL_NATURE_SOURCE = "art/vegetation/"
OWNER_TREE_SOURCE = "art/claude-cozy/nature/"
OWNER_TREE_RUNTIME = "forest/nature/"
OWNER_TREE_MATERIAL_SOURCE = "art/claude-cozy/texturen/"
OWNER_TREE_MATERIAL_RUNTIME = "forest/texturen/"
OWNER_TREE_STEMS = (
    "conifers/creeping_mountain_pine",
    "conifers/pine_a",
    "conifers/pine_b",
    "conifers/pine_sapling",
    "conifers/pine_sparse",
    "trees/birch_a",
    "trees/birch_b",
    "trees/broadleaf_canopy",
    "trees/dead_tree",
    "trees/frost_willow_a",
    "trees/frost_willow_b",
    "trees/frost_willow_c",
    "trees/mountain_birch",
)
# These are the exact, distinct relative PNG URIs in the 39 pinned GLBs.
# Other files in the original material directory are not eligible aliases.
OWNER_TREE_TEXTURE_FILES = tuple(
    f"{material}_{channel}.png"
    for material in ("hirnholz", "moos", "rinde_birke", "rinde_eiche", "rinde_kiefer")
    for channel in ("basecolor", "normal", "orm")
)
_TREE_GROUPS = ("conifers/", "trees/")
_LOD_SUFFIXES = frozenset(f"{stem}_lod{lod}.glb"
                          for stem in OWNER_TREE_STEMS for lod in range(3))
ORIGINAL_TREE_SOURCES = frozenset(ORIGINAL_NATURE_SOURCE + p for p in _LOD_SUFFIXES)
PINNED_TREE_SOURCES = frozenset(OWNER_TREE_SOURCE + p for p in _LOD_SUFFIXES)
_EXPECTED_MODELS = {OWNER_TREE_RUNTIME + p: OWNER_TREE_SOURCE + p for p in _LOD_SUFFIXES}
_EXPECTED_TEXTURES = {OWNER_TREE_MATERIAL_RUNTIME + p: OWNER_TREE_MATERIAL_SOURCE + p
                      for p in OWNER_TREE_TEXTURE_FILES}
_EXPECTED_ASSETS = _EXPECTED_MODELS | _EXPECTED_TEXTURES
_TEXTURE_URIS = {f"../../texturen/{name}": name for name in OWNER_TREE_TEXTURE_FILES}
_OID = re.compile(r"(?:[a-f0-9]{40}|[a-f0-9]{64})")
_LOD = re.compile(r"([a-z0-9_-]+(?:/[a-z0-9_-]+)+)_lod([0-2])\.glb")


def _require(condition, message):
    if not condition:
        raise ValueError(message)


def _safe_path(path):
    _require(isinstance(path, str) and path
             and all(part not in ("", ".", "..") and not part.endswith((".", " "))
                     for part in path.split("/"))
             and not any(c in path for c in '\\:<>"|?*')
             and not any(ord(c) < 32 or ord(c) == 127 for c in path),
             f"Unsafe or noncanonical asset path: {path!r}")


def _oid(path, inventory):
    oid = inventory.get(path)
    _require(isinstance(oid, str) and _OID.fullmatch(oid) is not None,
             f"Missing or invalid tracked Git blob: {path}")
    return oid


@dataclass(frozen=True)
class TreeAsset:
    source_path: str
    source_commit: str
    runtime_path: str
    git_blob: str

    @property
    def manifest_key(self):
        # Trees have one true source path. A pinned material can also be
        # staged by the ordinary packager, so use its additional runtime
        # path as a unique, safe manifest key; source_path is the real origin.
        return (self.runtime_path if self.runtime_path in _EXPECTED_TEXTURES
                else self.source_path)

    def manifest_record(self, payload):
        """Prove actual payload Git identity before emitting SHA/byte metadata."""
        _validate_asset(self.runtime_path, self)
        digest = hashlib.new("sha1" if len(self.git_blob) == 40 else "sha256")
        digest.update(f"blob {len(payload)}\0".encode("ascii"))
        digest.update(payload)
        _require(digest.hexdigest() == self.git_blob,
                 f"Pinned source blob mismatch: {self.source_path}")
        return {"path": self.runtime_path, "source_path": self.source_path,
                "source_commit": self.source_commit, "git_blob": self.git_blob,
                "sha256": hashlib.sha256(payload).hexdigest(), "bytes": len(payload)}


def _validate_asset(runtime, asset):
    _safe_path(runtime)
    _require(isinstance(asset, TreeAsset) and asset.runtime_path == runtime
             and _EXPECTED_ASSETS.get(runtime) == asset.source_path
             and asset.source_commit == OWNER_TREE_COMMIT
             and isinstance(asset.git_blob, str) and _OID.fullmatch(asset.git_blob) is not None,
             f"Unknown or altered owner-tree selection: {runtime}")


def _validate_original_inventory(inventory):
    families = {}
    seen = set()
    for path in inventory:
        if not path.startswith(ORIGINAL_NATURE_SOURCE) or not path.lower().endswith(".glb"):
            continue
        _safe_path(path)
        _require(path.casefold() not in seen, f"Duplicate original model: {path}")
        seen.add(path.casefold())
        suffix = path[len(ORIGINAL_NATURE_SOURCE):]
        match = _LOD.fullmatch(suffix)
        _require(match is not None, f"Unexpected original model outside LOD chain: {path}")
        _oid(path, inventory)
        stem, lod = match.groups()
        families.setdefault(stem, set()).add(int(lod))
    _require(len(families) == 44 and all(v == {0, 1, 2} for v in families.values()),
             "Original vegetation inventory must contain exactly 44 complete LOD chains")
    actual_trees = {stem for stem in families if stem.startswith(_TREE_GROUPS)}
    _require(actual_trees == set(OWNER_TREE_STEMS),
             f"Original tree selection differs: {sorted(actual_trees ^ set(OWNER_TREE_STEMS))}")


def plan_owner_trees(original_inventory, pinned_inventory, *,
                     source_commit=OWNER_TREE_COMMIT):
    """Return one deterministic runtime->TreeAsset map (39 GLBs + 15 PNGs).

    Both inputs are actual Git inventories, not source-manifest declarations.
    This checks family parity and pinned mapping, not old non-tree byte
    approval; the existing gallery hash-chain gate still owns that proof.
    """
    _require(source_commit == OWNER_TREE_COMMIT, f"Wrong tree source revision: {source_commit}")
    _validate_original_inventory(original_inventory)
    actual_pinned = {
        p for p in pinned_inventory
        if p.startswith(tuple(OWNER_TREE_SOURCE + group for group in _TREE_GROUPS))
        and p.lower().endswith(".glb")
    }
    _require(actual_pinned == PINNED_TREE_SOURCES,
             f"Pinned tree LOD inventory differs: {sorted(actual_pinned ^ PINNED_TREE_SOURCES)}")
    return {
        runtime: TreeAsset(source, source_commit, runtime, _oid(source, pinned_inventory))
        for runtime, source in sorted(_EXPECTED_ASSETS.items())
    }


def tree_texture_dependencies(model, glb_document, plan):
    """Resolve the actual GLB's strictly allowlisted relative image URIs.

    Caller must parse actual Git-verified GLB bytes, not a catalog report.
    No extra files, alternate spellings, URI schemes, external buffers,
    queries, fragments, percent-escapes, or other path traversal are allowed.
    Return canonical runtime paths; each is a real pinned plan entry.
    """
    _validate_asset(model.runtime_path, model)
    _require(model.runtime_path in _EXPECTED_MODELS and plan.get(model.runtime_path) == model,
             f"Unselected model for dependency walk: {model.runtime_path}")
    _require(isinstance(glb_document, Mapping), "Invalid GLB JSON document")
    buffers = glb_document.get("buffers", [])
    _require(isinstance(buffers, list)
             and all(isinstance(row, Mapping) and "uri" not in row for row in buffers),
             f"Unapproved external or malformed buffer: {model.source_path}")
    images = glb_document.get("images")
    _require(isinstance(images, list) and images, f"No selected images: {model.source_path}")
    dependencies = set()
    for image in images:
        uri = image.get("uri") if isinstance(image, Mapping) else None
        _require(isinstance(uri, str) and uri in _TEXTURE_URIS,
                 f"Unapproved tree image URI: {model.source_path}: {uri!r}")
        source = posixpath.normpath(posixpath.join(posixpath.dirname(model.source_path), uri))
        runtime = posixpath.normpath(posixpath.join(posixpath.dirname(model.runtime_path), uri))
        expected_name = _TEXTURE_URIS[uri]
        dep = plan.get(runtime)
        _require(runtime == OWNER_TREE_MATERIAL_RUNTIME + expected_name
                 and source == OWNER_TREE_MATERIAL_SOURCE + expected_name
                 and dep is not None and dep.source_path == source,
                 f"Unclosed pinned texture alias: {model.source_path}: {uri}")
        _validate_asset(runtime, dep)
        dependencies.add(runtime)
    return tuple(sorted(dependencies))


def validate_tree_closure(plan, dependencies, *, occupied_runtime_paths: Iterable[str] = ()):
    """Reject omitted/extra aliases and collisions with the surviving base queue.

    Dependency values must be the results of tree_texture_dependencies on
    real GLB JSON documents. This final union check alone is not GLB proof.
    Supply surviving runtime paths before writing any file; tree replacement
    paths must already have been intentionally excluded from that queue.
    """
    _require(set(plan) == set(_EXPECTED_ASSETS), "Owner-tree plan must contain exactly 54 paths")
    manifest_keys = set()
    for runtime, asset in plan.items():
        _validate_asset(runtime, asset)
        key = asset.manifest_key
        _safe_path(key)
        _require(key.casefold() not in manifest_keys, f"Duplicate owner-tree manifest key: {key}")
        manifest_keys.add(key.casefold())
    _require(set(dependencies) == set(_EXPECTED_MODELS),
             "Image closure must cover exactly the 39 selected GLBs")
    used = set()
    for model, references in dependencies.items():
        _require(isinstance(references, (tuple, list)) and references
                 and all(isinstance(r, str) and r in _EXPECTED_TEXTURES for r in references)
                 and tuple(references) == tuple(sorted(set(references))),
                 f"Invalid or duplicate texture aliases for {model}")
        used.update(references)
    _require(used == set(_EXPECTED_TEXTURES),
             f"Pinned texture closure differs: {sorted(used ^ set(_EXPECTED_TEXTURES))}")
    reserved = {path.casefold() for path in plan}
    for path in occupied_runtime_paths:
        _safe_path(path)
        # Also refuse duplicate base destinations; Windows path resolution
        # cannot safely distinguish differing case spellings.
        _require(path.casefold() not in reserved, f"Runtime path collision: {path}")
        reserved.add(path.casefold())


def collect_tree_dependencies(plan, read_glb_document, *, occupied_runtime_paths=()):
    """Build/validate closure using a callback: TreeAsset -> verified GLB JSON."""
    dependencies = {
        runtime: tree_texture_dependencies(plan[runtime], read_glb_document(plan[runtime]), plan)
        for runtime in sorted(_EXPECTED_MODELS)
    }
    validate_tree_closure(plan, dependencies, occupied_runtime_paths=occupied_runtime_paths)
    return dependencies
