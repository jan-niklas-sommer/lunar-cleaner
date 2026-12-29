#!/usr/bin/env python3
"""E244/E281 fail-closed approved nature source + runtime provenance gate.

Read-only: compare actual Git blob bytes, owner gallery hash chains, runtime
loader strings, manifest records AND staged files. Never trust alias names or
manifest nature_sources alone. No packager execution, extraction, or GPU.
"""
from __future__ import annotations

import argparse
import ast
import collections
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile
import unittest
import wave

APPROVED = "art/vegetation/"
CLAUDE = "art/claude-cozy/nature/"
CLAUDE_OLD = "art/claude-cozy/vegetation/"
APPROVED_RUNTIME = "forest/nature/"
CLAUDE_RUNTIME = "forest/claude/nature/"
CLAUDE_OLD_RUNTIME = "forest/claude/vegetation/"
APPROVAL = APPROVED + "review/human-approval.json"
LODS = range(3)
LOD_RE = re.compile(r"(.*)_lod([0-2])\.glb$")
PATH_RE = re.compile(r"\bforest/(?:claude/)?nature/")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def revision(repo, rev):
    return git(repo, "rev-parse", "--verify", rev + "^{commit}").decode().strip()


def tree(repo, rev, *roots):
    rows = git(repo, "ls-tree", "-r", "-z", rev, "--", *roots).split(b"\0")
    entries = {}
    for row in rows:
        if row:
            header, raw = row.split(b"\t", 1)
            mode, kind, oid = header.decode().split()
            if kind == "blob" and mode in ("100644", "100755"):
                entries[raw.decode("utf-8")] = oid
    return entries


def object_no_duplicates(pairs):
    result = {}
    for k, v in pairs:
        require(k not in result, f"Duplicate JSON key: {k}")
        result[k] = v
    return result


def parse_json(raw):
    return json.loads(raw, object_pairs_hook=object_no_duplicates)


def source_text(repo, rev, path):
    return git(repo, "show", f"{rev}:{path}").decode("utf-8-sig")


class BlobHashes:
    """Stream actual Git bytes once per OID with both SHA-256 and Git identity."""
    def __init__(self, repo):
        self.proc = subprocess.Popen(["git", "-C", str(repo), "cat-file", "--batch"],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.cache = {}

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.proc.stdin.close()
        self.proc.stdout.close()
        self.proc.wait()

    def get(self, oid):
        if oid in self.cache:
            return self.cache[oid]
        self.proc.stdin.write((oid + "\n").encode("ascii")); self.proc.stdin.flush()
        header = self.proc.stdout.readline().decode("ascii").split()
        require(len(header) == 3 and header[:2] == [oid, "blob"], f"Invalid Git object: {oid}")
        n = int(header[2]); left = n
        sha = hashlib.sha256(); obj = hashlib.new("sha1" if len(oid) == 40 else "sha256")
        obj.update(f"blob {n}\0".encode("ascii"))
        first = b""
        while left:
            chunk = self.proc.stdout.read(min(left, 1024 * 1024))
            require(bool(chunk), f"Short Git blob: {oid}")
            if not first:
                first = chunk[:12]
            sha.update(chunk); obj.update(chunk); left -= len(chunk)
        require(self.proc.stdout.read(1) == b"\n" and obj.hexdigest() == oid,
                f"Git object digest mismatch: {oid}")
        check_glb(first, n, oid)
        result = (n, sha.hexdigest(), oid)
        self.cache[oid] = result
        return result


def check_glb(header, n, name):
    require(len(header) == 12 and header[:4] == b"glTF"
            and int.from_bytes(header[4:8], "little") == 2
            and int.from_bytes(header[8:12], "little") == n,
            f"Invalid GLB header/length: {name}")


def safe_file(root, rel):
    name = PurePosixPath(rel)
    require(not name.is_absolute() and "\\" not in rel and ".." not in name.parts
            and ":" not in rel and bool(name.parts), f"Unsafe stage path: {rel}")
    p = root
    for part in name.parts:
        p = p / part
        require(not p.is_symlink() and not (hasattr(p, "is_junction") and p.is_junction()),
                f"Refusing stage indirection: {p}")
    require(p.resolve(strict=True).is_relative_to(root) and p.is_file(), f"Missing or escaped file: {rel}")
    return p


def disk_hash(path, oid_len):
    n = path.stat().st_size
    sha = hashlib.sha256(); obj = hashlib.new("sha1" if oid_len == 40 else "sha256")
    obj.update(f"blob {n}\0".encode("ascii")); count = 0
    with path.open("rb") as f:
        first = f.read(12); check_glb(first, n, path)
        sha.update(first); obj.update(first); count += len(first)
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            sha.update(chunk); obj.update(chunk); count += len(chunk)
    require(count == n and path.stat().st_size == n, f"Stage changed during read: {path}")
    return n, sha.hexdigest(), obj.hexdigest()


def families(entries, prefix):
    result = collections.defaultdict(dict)
    for path, oid in entries.items():
        if path.startswith(prefix) and path.endswith(".glb"):
            match = LOD_RE.fullmatch(path[len(prefix):])
            require(match is not None, f"Unexpected nature GLB outside LOD chain: {path}")
            stem, lod = match.group(1), int(match.group(2))
            require(lod not in result[stem], f"Duplicate LOD: {path}")
            result[stem][lod] = (path, oid)
    for stem, chain in result.items():
        require(set(chain) == set(LODS), f"Incomplete LODs: {prefix}{stem}")
    return dict(result)


def owner_key(stem):
    return stem.replace("groundcover/models/", "groundcover/", 1)


def approval_hash(shas):
    require(len(shas) == 3 and all(re.fullmatch(r"[0-9a-f]{64}", x) for x in shas),
            "Approval hash requires precisely three SHA-256 values")
    return hashlib.sha256("".join(shas).encode("ascii")).hexdigest()


def local_catalog(text, read_source=None):
    # Independent proof of the local entry actually importing the one shared
    # source at this revision. A historical *real* local table still works;
    # never silently read a current working-tree file or accept both tables.
    old = re.search(r"\bconst TREES\s*:", text)
    shared = list(re.finditer(
        r'^\s*#\[path\s*=\s*"vegetation_icicle_anchors\.rs"\]\s*'
        r'mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;', text, re.M))
    if old:
        require(not shared, "Ambiguous historical and imported local TREES")
        tree_text = text
    else:
        require(len(shared) == 1, "Missing exact shared TREES module in local entry")
        alias = re.escape(shared[0].group(1))
        require(re.search(r"^\s*use\s+" + alias + r"::TREES\s*;", text, re.M)
                and re.search(r"\bTREES\s*\[", text), "Local entry does not consume shared TREES")
        require(read_source is not None, "Missing tracked same-revision shared tree source reader")
        tree_text = read_source("src/forest_planet/vegetation_icicle_anchors.rs")
    stems = []
    for name in ("TREES", "UNDERSTORY_ACCENTS", "UNDERSTORY_APPROVED"):
        source = tree_text if name == "TREES" else text
        m = re.search(r"const " + name + r"\s*:[^=]+?=\s*&\[(.*?)\n\];", source, re.S)
        require(m is not None, f"Missing local Rust catalogue: {name}")
        stems += re.findall(r'"([^"\n]+)"', m.group(1))
    require(len(stems) == len(set(stems)), "Duplicate local nature stem")
    return set(stems)


def global_catalog(text):
    stems = re.findall(r'\bspecies\(\s*"([^"\n]+)"\s*,', text)
    require(stems and len(stems) == len(set(stems)), "Missing or duplicate globe nature stems")
    return set(stems)


def function_body(text, name):
    m = re.search(r"\bfn\s+" + name + r"\s*\(", text)
    require(m is not None, f"Cannot inspect Rust function: {name}")
    start = text.index("{", m.end()); depth = 1
    # The known Rust function bodies only contain balanced braces within format
    # strings. Counting all braces also fails closed if future syntax differs.
    for end in range(start + 1, len(text)):
        if text[end] == "{": depth += 1
        elif text[end] == "}":
            depth -= 1
            if depth == 0: return text[start:end + 1]
    raise ValueError(f"Unterminated Rust function: {name}")


def loader_prefix(body, name):
    paths = set(PATH_RE.findall(body))
    require(len(paths) == 1, f"Cannot prove unique runtime path for {name}: {sorted(paths)}")
    return next(iter(paths))


def paths_at(repo, rev):
    globe = source_text(repo, rev, "src/forest_planet/global_decor_render.rs")
    local = source_text(repo, rev, "src/forest_planet/preview_nature_lod.rs")
    legacy = source_text(repo, rev, "examples/forest_planet_global_play.rs")
    # The old example may be removed later; if function is present, inspect its
    # actual direct texture/scene path rather than relying on its comments.
    direct = set(re.findall(r'"(forest/(?:claude/)?nature/)\{[^"\n]*_lod[^"\n]*\.glb"', legacy))
    return {
        "global": loader_prefix(function_body(globe, "nature_path"), "global nature_path"),
        "local": loader_prefix(function_body(local, "path"), "local nature_lod::path"),
        "prototype": next(iter(direct)) if len(direct) == 1 else None if not direct else "AMBIGUOUS",
    }


def selected_exclusions(text):
    """Inspect explicit fail-closed prefix exclusions without importing packager."""
    module = ast.parse(text)
    selected = next((f for f in module.body if isinstance(f, ast.FunctionDef) and f.name == "selected"), None)
    require(selected is not None, "Missing preview selected() packager filter")
    constants = {}
    for node in module.body:
        if isinstance(node, ast.Assign):
            try: value = ast.literal_eval(node.value)
            except (ValueError, SyntaxError): continue
            for name in node.targets:
                if isinstance(name, ast.Name): constants[name.id] = value
    result = set()
    for node in selected.body:
        if not isinstance(node, ast.If) or not any(isinstance(x, ast.Return) and isinstance(x.value, ast.Constant)
                                                   and x.value.value is False for x in node.body):
            continue
        for call in ast.walk(node.test):
            if isinstance(call, ast.Call) and isinstance(call.func, ast.Attribute) and call.func.attr == "startswith" and call.args:
                arg = call.args[0]
                try: value = constants[arg.id] if isinstance(arg, ast.Name) else ast.literal_eval(arg)
                except (ValueError, SyntaxError, KeyError): continue
                if isinstance(value, str): result.add(value)
                elif isinstance(value, tuple): result.update(x for x in value if isinstance(x,str))
    return result


def runtime_for(source):
    for src, dst in ((APPROVED, APPROVED_RUNTIME), (CLAUDE, CLAUDE_RUNTIME), (CLAUDE_OLD, CLAUDE_OLD_RUNTIME)):
        if source.startswith(src): return dst + source[len(src):]
    raise ValueError(f"Unknown nature source: {source}")


FLEET_MODELS = {f"assets/models/waldflotte/{stem}_lod{lod}.glb"
                for stem in ("front/gelaendewagen", "front/buschflugzeug", "front/unimog", "front/hovercraft", "ufo/ufo")
                for lod in LODS}
MAP_ICONS = {f"assets/studio/cozy/icons/status/raster/{name}-48.png" for name in ("nav-map", "nav-homebase", "ice-snow")}
FLEET_AUDIO = {f"assets/audio/engines/{family}_{state}_outside.wav"
               for family in ("road/g_klasse", "air/cessna", "road/unimog", "air/hovercraft") for state in ("idle", "load")}
FLEET_AUDIO |= {f"assets/audio/waldflotte/ufo_{voice}.wav" for voice in ("hover", "flight", "beam")}
FLEET_AUDIO |= {f"assets/audio/tools/{stem}.wav" for stem in ("bunsenbrenner", "grosser_flammenwerfer", "lava_gun", "ice_hiss")}


def verify_fleet_ancillary(repo, stage_rev, root, files):
    """Optional exact release-package checks for actual fleet, icon and WAV bytes."""
    inv=tree(repo,stage_rev,"assets/models/waldflotte/","assets/studio/cozy/icons/status/raster/","assets/studio/ambience/","assets/audio/")
    all_audio={src for src in files if src.startswith("assets/") and src.endswith(".wav")}
    require(FLEET_MODELS | MAP_ICONS | FLEET_AUDIO <= files.keys(), "Missing required fleet/icon/audio assets")
    require({"assets/audio/world/step_ice.wav","assets/audio/world/step_ground.wav"} <= all_audio, "Missing canonical footstep audio")
    for src in sorted(FLEET_MODELS | MAP_ICONS | all_audio):
        entry=files[src]; rel=src[len("assets/"):]; oid=inv.get(src)
        require(entry["path"]==rel and oid==entry["git_blob"],f"Fleet/icon/audio manifest source mismatch: {src}")
        path=safe_file(root,rel); data=path.read_bytes()
        obj=hashlib.new("sha1" if len(oid)==40 else "sha256")
        obj.update(f"blob {len(data)}\0".encode("ascii"));obj.update(data)
        require((len(data),hashlib.sha256(data).hexdigest(),obj.hexdigest())==(entry["bytes"],entry["sha256"],oid),f"Fleet/icon/audio bytes mismatch: {src}")
        if src in FLEET_MODELS: check_glb(data[:12],len(data),src)
        elif src in MAP_ICONS:
            require(data[:8]==b"\x89PNG\r\n\x1a\n" and data[12:16]==b"IHDR" and int.from_bytes(data[16:20],"big")==48 and int.from_bytes(data[20:24],"big")==48,f"Invalid exact 48px status PNG: {src}")
        else:
            with wave.open(str(path),"rb") as wav:
                require(wav.getnframes()>0 and wav.getframerate()>0 and wav.getnchannels()>0,f"Invalid WAV: {src}")
    print(f"FLEET_ANCILLARY_OK models={len(FLEET_MODELS)}/15 map_icons={len(MAP_ICONS)}/3 fleet_audio={len(FLEET_AUDIO)}/15 all_wav={len(all_audio)} exact_git_manifest_disk=true")


def hash_stage(repo, target, root, source_data, blobhash, errors, fleet=False):
    root = root.resolve(strict=True)
    manifest_file = safe_file(root, "forest/asset-manifest.json")
    manifest = parse_json(manifest_file.read_text(encoding="utf-8-sig"))
    require("nature_profile" not in manifest and "tree_source_commit" not in manifest,
            "HD candidate is not the default approved nature bank; use the explicit "
            "forest_evening_package_check.py --owner-trees evidence gate. E281 remains separate.")
    stage_rev = revision(repo, manifest["source_commit"])
    stage_tree = tree(repo, stage_rev, APPROVED, CLAUDE, CLAUDE_OLD)
    stage_paths = paths_at(repo, stage_rev)
    files = manifest["files"]
    require(isinstance(files, dict) and files, "Missing actual stage file manifest")
    disk = {}
    counts = collections.Counter()
    manifest_nature = {}
    for source, entry in sorted(files.items()):
        if not source.startswith((APPROVED, CLAUDE, CLAUDE_OLD)) or not source.endswith(".glb"):
            continue
        rel = runtime_for(source)
        require(entry["path"] == rel and rel.casefold() not in manifest_nature,
                f"Wrong/duplicate source-to-runtime mapping: {root}: {source}")
        manifest_nature[rel.casefold()] = source
        oid = stage_tree.get(source)
        require(oid == entry["git_blob"], f"Manifest not from recorded Git revision: {source}")
        actual = disk_hash(safe_file(root, rel), len(oid))
        require(actual == (entry["bytes"], entry["sha256"], oid) == blobhash.get(oid),
                f"Actual runtime bytes differ from Git/manifest: {root}: {rel}")
        disk[rel] = actual
        bank = "approved" if source.startswith(APPROVED) else "claude"
        counts[bank] += 1
        latest = source_data.get(source)
        if latest == actual: counts[bank + "_matches_latest"] += 1
    physical = set()
    for prefix in (APPROVED_RUNTIME, CLAUDE_RUNTIME, CLAUDE_OLD_RUNTIME):
        base = root / prefix
        if base.exists():
            for f in base.rglob("*.glb"):
                rel = f.relative_to(root).as_posix()
                safe_file(root, rel)
                physical.add(rel)
    require(physical == set(disk), f"Unmanifested or missing actual nature GLBs: {sorted(physical ^ set(disk))}")
    selected = manifest.get("nature_families", {})
    require(set(selected) == set(source_data["__stems__"]), "Manifest approved family list mismatch")
    for stem, item in selected.items():
        require(item["selected_source"] == "approved", f"Manifest selected source not approved: {stem}")
        lods = {lod["lod"]: lod for lod in item["lods"]}
        require(set(lods) == set(LODS) and len(item["lods"]) == 3, f"LOD manifest mismatch: {stem}")
        for lod, record in lods.items():
            rel = APPROVED_RUNTIME + stem + f"_lod{lod}.glb"
            require(record["runtime_path"] == rel and record["source_path"] == APPROVED+stem+f"_lod{lod}.glb"
                    and disk[rel][1:] == (record["sha256"], record["git_blob"]), f"Lying family manifest: {stem} LOD{lod}")
    print(f"STAGE {root.name} source={stage_rev} fleet_models={sum(k.startswith('assets/models/waldflotte/') for k in files)} "
          f"approved={counts['approved']} claude={counts['claude']} actual_hashes={len(disk)} "
          f"approved_matches_latest={counts['approved_matches_latest']} claude_matches_latest={counts['claude_matches_latest']} "
          f"manifest_claim={manifest.get('nature_sources')}")
    for loader, prefix in stage_paths.items():
        if prefix is None: continue
        stems = source_data["__stems__"]
        if loader == "prototype":
            body = function_body(source_text(repo, stage_rev, "examples/forest_planet_global_play.rs"), "vegetation_stem")
            stems = sorted(set(re.findall(r'"([^"\n]+/[^"\n]+)"', body)))
            require(stems and set(stems) <= set(source_data["__stems__"]), "Prototype uses nonapproved or unknown family")
        expected = 3 * len(stems)
        matches = sum(disk.get(prefix + s + f"_lod{lod}.glb") == source_data[APPROVED + s + f"_lod{lod}.glb"]
                      for s in stems for lod in LODS)
        print(f"  {loader} historical_runtime={prefix} actual_approved_matches={matches}/{expected}")
        if prefix != APPROVED_RUNTIME or matches != expected:
            errors.append(f"{root.name}: {loader} selected {prefix}, approved byte matches {matches}/{expected}")
    if counts["approved"] != 132 or counts["approved_matches_latest"] != 132 or counts["claude"] != 0:
        errors.append(f"{root.name}: expected exactly current approved 132 GLBs and no competing Claude bank")
    if stage_rev != target:
        errors.append(f"{root.name}: historical source {stage_rev[:8]} != requested {target[:8]}; rebuild for release")
    if fleet:
        verify_fleet_ancillary(repo,stage_rev,root,files)


def audit(repo, rev, stages, fleet=False):
    target = revision(repo, rev)
    approval = parse_json(source_text(repo, target, APPROVAL))
    require(approval["schema"] == 1 and len(approval["models"]) == 44, "Owner approval ledger not exactly 44 chains")
    inv = tree(repo, target, APPROVED, CLAUDE, CLAUDE_OLD)
    approved = families(inv, APPROVED); claude = families(inv, CLAUDE); alternate = families(inv, CLAUDE_OLD)
    require(len(approved) == 44 and {owner_key(s) for s in approved} == set(approval["models"]), "Owner-approved family identity mismatch")
    require(local_catalog(source_text(repo,target,"src/forest_planet/preview_layout.rs"),
                          lambda path: source_text(repo,target,path)) == set(approved), "Local catalogue != owner-approved bank")
    require(global_catalog(source_text(repo,target,"src/forest_planet/global_decor_render.rs")) == set(approved), "Global catalogue != owner-approved bank")
    reviewed = revision(repo, approval["reviewed_gallery_source_commit"])
    reviewed_tree = tree(repo, reviewed, APPROVED)
    data = {"__stems__": sorted(approved)}; errors = []
    with BlobHashes(repo) as blobs:
        for stem, chain in sorted(approved.items()):
            record = approval["models"][owner_key(stem)]
            require(record["status"] == "approved", f"Not owner-approved: {stem}")
            shas = []
            for lod in LODS:
                src, oid = chain[lod]; require(reviewed_tree.get(src) == oid, f"Asset changed since reviewed gallery: {src}")
                data[src] = blobs.get(oid); shas.append(data[src][1])
            require(approval_hash(shas) == record["hash"], f"Stale owner approval hash chain: {stem}")
        for bank in (claude, alternate):
            for chain in bank.values():
                for src, oid in chain.values(): data[src] = blobs.get(oid)
        equal = sum(data[approved[s][lod][0]] == data[claude[s][lod][0]] for s in approved.keys() & claude.keys() for lod in LODS)
        print(f"SOURCE {target} gallery={reviewed} owner_approval=44/44 exact_chains=132/132 "
              f"claude_families={len(claude)} claude_alternate={len(alternate)} same_bytes={equal} "
              f"local_selected=44 globe_selected=44")
        for stem in ("trees/birch_a", "conifers/pine_a", "groundcover/models/grass_a"):
            if stem in approved and stem in claude:
                print(f"  {stem} LOD0 approved={data[approved[stem][0][0]][1]} claude={data[claude[stem][0][0]][1]}")
        loaders = paths_at(repo, target)
        print("LOADERS", loaders)
        for name, prefix in loaders.items():
            if prefix is not None and prefix != APPROVED_RUNTIME: errors.append(f"{name} requested loader not canonical approved path: {prefix}")
        classifier = function_body(source_text(repo,target,"src/forest_planet/preview_local_frost.rs"),"contact_asset")
        if APPROVED_RUNTIME not in classifier: errors.append("local frost classifier does not recognise approved nature prefix")
        exclusions = selected_exclusions(source_text(repo,target,"tools/forest_preview_assets.py"))
        print("PREVIEW_EXCLUSIONS", sorted(exclusions))
        for prefix in (CLAUDE, CLAUDE_OLD):
            if not any(prefix.startswith(x) for x in exclusions): errors.append(f"Preview packager still permits competing bank {prefix}")
        fleet_source = source_text(repo,target,"tools/forest_fleet_assets.py")
        require("import forest_preview_assets as base" in fleet_source and "base.main()" in fleet_source, "Fleet no longer delegates audited preview packager")
        for stage in stages:
            hash_stage(repo,target,stage,data,blobs,errors,fleet)
    try:
        refs = git(repo,"grep","-n","-I","-e",CLAUDE_RUNTIME,"-e",CLAUDE_OLD,"-e",CLAUDE,target,"--","src","examples","tools").decode("utf-8",errors="replace")
    except subprocess.CalledProcessError as e:
        if e.returncode != 1: raise
        refs = ""
    print("ALIAS_REFERENCES audit-only (tests, negatives, and studio tools included):")
    for line in refs.splitlines(): print("  "+line)
    for error in errors: print("FAIL:",error,file=sys.stderr)
    print(f"FOREST_APPROVED_NATURE_{'FAIL' if errors else 'OK'} errors={len(errors)}")
    return 1 if errors else 0


class SelfTest(unittest.TestCase):
    def test_owner_hash_and_key(self):
        self.assertEqual(owner_key("groundcover/models/grass_a"), "groundcover/grass_a")
        hashes = ["a"*64,"b"*64,"c"*64]
        self.assertNotEqual(approval_hash(hashes),approval_hash(hashes[::-1]))
        with self.assertRaises(ValueError): approval_hash(hashes[:2])
    def test_paths_and_exclusions(self):
        self.assertEqual(loader_prefix('format!("forest/nature/{}_lod{}.glb", a,b)',"test"),APPROVED_RUNTIME)
        with self.assertRaises(ValueError): loader_prefix('"forest/nature/" "forest/claude/nature/"',"test")
        self.assertEqual(selected_exclusions('def selected(path):\n if path.startswith(("art/claude-cozy/nature/", "art/claude-cozy/vegetation/")):\n  return False\n return True\n'),{CLAUDE,CLAUDE_OLD})
        self.assertEqual(selected_exclusions('ROOTS = ("art/claude-cozy/nature/", "art/claude-cozy/vegetation/")\ndef selected(path):\n if path.startswith(ROOTS):\n  return False\n return True\n'),{CLAUDE,CLAUDE_OLD})
    def test_revision_bound_shared_tree_catalog(self):
        import forest_preview_assets as packager
        def table(name, stem):
            return f'const {name}: &[&str] = &[\n    "{stem}",\n];\n'
        understory = table("UNDERSTORY_ACCENTS", "grass") + table("UNDERSTORY_APPROVED", "moss")
        original = table("TREES", "pine")
        old = original + understory
        shared = '#[path = "vegetation_icicle_anchors.rs"]\nmod tree_ice;\nuse tree_ice::TREES;\nlet tree = TREES[idx];\n' + understory
        seen = []
        def read(path):
            seen.append(path)
            self.assertEqual(path, "src/forest_planet/vegetation_icicle_anchors.rs")
            return original
        self.assertEqual(local_catalog(old, read), {"pine", "grass", "moss"})
        self.assertEqual(packager.tree_catalog_text(old, read), old)
        self.assertEqual(seen, [])  # legacy revision never reads absent shared source
        self.assertEqual(local_catalog(shared, read), {"pine", "grass", "moss"})
        self.assertEqual(packager.tree_catalog_text(shared, read), original)
        self.assertEqual(len(seen), 2)
        for malformed in (understory, shared.replace("vegetation_icicle_anchors.rs", "elsewhere.rs"),
                          shared.replace("use tree_ice::TREES;", ""), shared.replace("TREES[idx]", "OTHER[idx]"),
                          shared + original):
            with self.assertRaises(ValueError): local_catalog(malformed, read)
            with self.assertRaises(ValueError): packager.tree_catalog_text(malformed, read)
        with self.assertRaises(ValueError): local_catalog(shared)
        with self.assertRaises(ValueError): packager.tree_catalog_text(shared, None)
        with self.assertRaises(ValueError): local_catalog(shared, lambda _: "")

    def test_path_escape_and_duplicate_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d).resolve(); (root/"ok.glb").write_bytes(b"glTF"+b"\x02\0\0\0"+b"\x0c\0\0\0")
            self.assertEqual(disk_hash(safe_file(root,"ok.glb"),40)[0],12)
            for bad in ("../ok.glb","/ok.glb","C:/ok.glb","..\\ok.glb"):
                with self.assertRaises(ValueError): safe_file(root,bad)
        with self.assertRaises(ValueError): parse_json('{"x":1,"x":2}')


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,default=Path(__file__).resolve().parents[1]);p.add_argument("--rev",default="HEAD")
    p.add_argument("--stage",type=Path,action="append",default=[]);p.add_argument("--self-test",action="store_true")
    p.add_argument("--fleet",action="store_true",help="Also require exact actual staged fleet GLBs, map PNGs and WAV bank")
    args=p.parse_args()
    if args.fleet and not args.stage: p.error("--fleet requires --stage")
    if args.self_test:
        return 0 if unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(SelfTest)).wasSuccessful() else 1
    try: return audit(args.repo,args.rev,args.stage,args.fleet)
    except (ValueError,KeyError,OSError,subprocess.CalledProcessError) as e:
        print(f"FOREST_APPROVED_NATURE_FAIL: {e}",file=sys.stderr); return 1


if __name__ == "__main__":
    sys.exit(main())
