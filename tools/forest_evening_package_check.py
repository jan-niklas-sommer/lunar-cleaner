"""Read-only package/evidence gate for an isolated local Waldplanet preview.

Example (paths may be absolute or relative to the invocation directory):
  python -B tools/forest_evening_package_check.py --repo . --source-commit <asset-source>
    --manifest runtime-assets-evening/forest/asset-manifest.json
    --exe bin/forest_planet_play-evening-<sha>.exe
    --launcher Start-Waldplanet-Abend-Normal.cmd --mode normal
    --save-dir saves-evening/normal --protected-save-root saves-normal
    --protected-save-root saves-sandbox --protected-save-root <legacy-save-dir>
    --proof <native-proof-dir>

Records measured runtime asset bytes, their tracked Git blob identity, the EXE
SHA-256, launcher isolation relative to the supplied protected roots, and
native proof log witnesses. It cannot attest which source produced the EXE,
that the supplied proof ran that exact EXE, subjective visuals, or audio mix.
No writes to package files. A caller-authored run record is optional evidence,
not independent process provenance. --self-test uses temporary synthetic data.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import stat
import subprocess
import tempfile
import unittest
import wave
from pathlib import Path, PurePosixPath

import struct
import posixpath
from urllib.parse import unquote, urlsplit
from forest_weather_assets import check_weather_manifest
from forest_fieldbook_assets import FIELDBOOK_MARKER, FIELDBOOK_MARKER_BYTES, check_fieldbook_manifest
from forest_owner_tree_bank import (
    OWNER_TREE_COMMIT, OWNER_TREE_SOURCE_LABEL, OWNER_TREE_RUNTIME,
    OWNER_TREE_MATERIAL_RUNTIME, OWNER_TREE_STEMS, ORIGINAL_NATURE_SOURCE,
    ORIGINAL_TREE_SOURCES, plan_owner_trees, collect_tree_dependencies,
)

SHA = re.compile(r"[0-9a-f]{64}")
OID = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})")
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
FATAL = re.compile(r"(?<!\w)ERROR(?!\w)|\bpanicked at\b|\bAssetLoaderError\b|\bPath not found\b|"
                   r"\bshader.{0,80}(?:failed|error)\b|^\s*(?:fatal(?: error)?|error)\s*:|"
                   r"\bGPUValidationError\b|\bValidation Error\b|\bwgpu error\b|\bpanic in\b", re.I)
STEPS = {"19":"assets/audio/world/step_ice.wav", "20":"assets/audio/world/step_ground.wav"}
APPROVED_FOLEY_COMMIT = "8f0ffbaeab93ee12cc28031d883a89321d3db495"
LIMIT_RECORD = 16*1024*1024


class CheckError(Exception):
    pass


def require(ok: bool, message: str) -> None:
    if not ok:
        raise CheckError(message)


def unique_object(items):
    out = {}
    for key, value in items:
        require(key not in out, f"Duplicate JSON key: {key}")
        out[key] = value
    return out


def load_json(path: Path):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= LIMIT_RECORD,
            f"Missing or unbounded JSON file: {path}")
    obj = json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique_object)
    require(isinstance(obj, dict), f"Expected JSON object: {path}")
    return obj


def safe_relative(value: str) -> PurePosixPath:
    require(isinstance(value, str) and value and not any(c in value for c in ("\\", ":", "\0")),
            f"Unsafe relative file path: {value!r}")
    p = PurePosixPath(value)
    require(not p.is_absolute() and p.as_posix()==value and all(x not in ("..", ".") for x in p.parts),
            f"Unsafe relative file path: {value!r}")
    return p


def is_link(path: Path) -> bool:
    info=path.lstat()
    return path.is_symlink() or bool(getattr(info,"st_file_attributes",0) & 0x400)


def safe_file(root: Path, relative: str) -> Path:
    p=safe_relative(relative)
    cursor=root
    for part in p.parts:
        cursor=cursor/part
        require(cursor.exists(), f"Missing runtime file: {relative}")
        require(not is_link(cursor), f"Runtime link/reparse indirection rejected: {relative}")
    require(cursor.is_file() and cursor.resolve().is_relative_to(root.resolve()),
            f"Runtime file is nonregular or escaped root: {relative}")
    return cursor


def hashes(path: Path, *, blob_length: int|None=None) -> tuple[int,str,str|None]:
    require(path.is_file() and not is_link(path), f"Missing or nonregular file: {path}")
    before=path.stat(); total=0
    sha=hashlib.sha256()
    blob=hashlib.new("sha1" if blob_length==40 else "sha256") if blob_length else None
    if blob: blob.update(f"blob {before.st_size}\0".encode("ascii"))
    with path.open("rb") as f:
        while data:=f.read(1024*1024):
            sha.update(data);total+=len(data)
            if blob: blob.update(data)
    after=path.stat()
    require(total==before.st_size==after.st_size and before.st_mtime_ns==after.st_mtime_ns
            and before.st_ino==after.st_ino, f"File changed during verification: {path}")
    return total,sha.hexdigest(),blob.hexdigest() if blob else None


def git(repo: Path,*args: str) -> bytes:
    try:
        return subprocess.check_output(["git","-C",str(repo),*args],stderr=subprocess.PIPE,timeout=60)
    except (subprocess.CalledProcessError,subprocess.TimeoutExpired,OSError) as exc:
        raise CheckError(f"Git evidence unavailable: {' '.join(args)}") from exc


def git_tree(repo: Path,source: str) -> tuple[str,dict[str,str]]:
    require(not source.startswith("-"),"Invalid source commit identifier")
    commit=git(repo,"rev-parse","--verify",source+"^{commit}").decode("ascii").strip()
    require(OID.fullmatch(commit) is not None,"Git source commit identifier invalid")
    tree={}
    for raw in git(repo,"ls-tree","-r","-z",commit).split(b"\0"):
        if not raw: continue
        header,name=raw.split(b"\t",1)
        mode,kind,oid=header.decode("ascii").split()
        if kind=="blob" and mode in ("100644","100755"):
            tree[name.decode("utf-8")]=oid
    return commit,tree


def runtime_path(source: str) -> str:
    for prefix,dest in (("art/claude-cozy/","forest/claude/"),("art/vegetation/","forest/nature/")):
        if source.startswith(prefix): return dest+source[len(prefix):]
    require(source.startswith("assets/"),f"Unexpected tracked asset path: {source}")
    return source[len("assets/"):]


OWNER_TREE_CANDIDATE = "owner-hd-candidate"
_CLAUDE_NATURE_SOURCE = ("art/claude-cozy/nature/", "art/claude-cozy/vegetation/")
_CLAUDE_NATURE_RUNTIME = ("forest/claude/nature/", "forest/claude/vegetation/")


def candidate_mode(manifest, owner_trees):
    if owner_trees:
        require(manifest.get("nature_profile") == OWNER_TREE_CANDIDATE
                and manifest.get("tree_source_commit") == OWNER_TREE_COMMIT,
                "Explicit HD candidate profile or pinned revision mismatch")
    else:
        require("nature_profile" not in manifest and "tree_source_commit" not in manifest,
                "Non-default nature manifest requires explicit --owner-trees")


def verify_candidate_nature(repo, root, manifest, entries, tree, plan):
    """Independently derive the exact actual nature inventory and URI closure.

    The Git inventory/pinned plan came from the verifier, not manifest claims;
    all ordinary assets have already been checked against the requested Git
    revision and all candidate payloads against the exact pinned revision.
    """
    originals = {p for p in tree if p.startswith(ORIGINAL_NATURE_SOURCE) and p.endswith(".glb")}
    surviving = originals - ORIGINAL_TREE_SOURCES
    require(len(surviving) == 93
            and {p for p in entries if p.startswith(ORIGINAL_NATURE_SOURCE) and p.endswith(".glb")} == surviving,
            "Candidate must preserve the other 93 exact original nature LODs")
    approval = json.loads(git(repo, "show", manifest["source_commit"] + ":" +
                                    ORIGINAL_NATURE_SOURCE + "review/human-approval.json"),
                          object_pairs_hook=unique_object)
    require(approval["schema"] == 1 and len(approval["models"]) == 44,
            "Missing exact historical owner-approval ledger")
    reviewed, gallery_tree = git_tree(repo, approval["reviewed_gallery_source_commit"])
    require(all(gallery_tree.get(src) == tree[src] for src in surviving),
            "An original survivor no longer matches the reviewed-gallery Git blob")
    by_key = {asset.manifest_key: asset for asset in plan.values()}
    require(by_key.keys() <= entries.keys(), "Candidate manifest missing pinned models or textures")

    def read_doc(asset):
        data = safe_file(root, asset.runtime_path).read_bytes()
        require(asset.manifest_record(data) == entries[asset.manifest_key],
                f"Selected GLB changed during dependency verification: {asset.runtime_path}")
        require(len(data) >= 20, f"Truncated selected GLB: {asset.source_path}")
        magic, version, length, size, kind = struct.unpack_from("<4sIIII", data)
        require(magic == b"glTF" and version == 2 and length == len(data)
                and kind == 0x4E4F534A and 0 < size <= length - 20,
                f"Invalid selected GLB JSON/header: {asset.source_path}")
        doc = json.loads(data[20:20 + size], object_pairs_hook=unique_object)
        require(isinstance(doc, dict) and doc.get("scenes"), f"No selected GLB scene: {asset.source_path}")
        return doc

    deps = collect_tree_dependencies(
        plan, read_doc,
        occupied_runtime_paths=(row["path"] for src, row in entries.items() if src not in by_key),
    )
    for asset in plan.values():
        if asset.runtime_path.endswith(".png"):
            with safe_file(root, asset.runtime_path).open("rb") as stream:
                require(stream.read(8) == b"\x89PNG\r\n\x1a\n", f"Invalid pinned PNG: {asset.runtime_path}")

    # Also close the unchanged model bank from its actual GLB metadata. A
    # manifest must not use a fabricated dependency to hide leftover old art.
    original_refs = {}
    for src in sorted(surviving):
        path = safe_file(root, entries[src]["path"])
        with path.open("rb") as stream:
            header = stream.read(20)
            require(len(header) == 20, f"Truncated original GLB: {src}")
            magic, version, length, size, kind = struct.unpack("<4sIIII", header)
            require(magic == b"glTF" and version == 2 and length == entries[src]["bytes"]
                    and kind == 0x4E4F534A and 0 < size <= length - 20,
                    f"Malformed original GLB: {src}")
            doc = json.loads(stream.read(size), object_pairs_hook=unique_object)
        refs = set()
        for row in doc.get("images", []) + doc.get("buffers", []):
            uri = row.get("uri")
            if not uri or uri.startswith("data:"):
                continue
            parsed = urlsplit(uri)
            relative = unquote(parsed.path)
            require(not (parsed.scheme or parsed.netloc or parsed.query or parsed.fragment
                         or relative.startswith("/") or "\\" in relative),
                    f"Invalid original GLB dependency: {src}: {uri}")
            dep = posixpath.normpath(posixpath.join(posixpath.dirname(src), relative))
            require(dep.startswith(ORIGINAL_NATURE_SOURCE) and dep in entries
                    and dep not in ORIGINAL_TREE_SOURCES,
                    f"Unclosed original GLB dependency: {src}: {uri}")
            refs.add(dep)
        original_refs[src] = sorted(refs)
    expected_original_bank = surviving | {ref for refs in original_refs.values() for ref in refs}
    require({src for src in entries if src.startswith(ORIGINAL_NATURE_SOURCE)} == expected_original_bank,
            "Unreferenced or competing original nature asset")

    stems = {p[len(ORIGINAL_NATURE_SOURCE):-len("_lod0.glb")] for p in originals
             if p.endswith("_lod0.glb")}
    families = manifest.get("nature_families")
    require(isinstance(families, dict) and set(families) == stems and len(stems) == 44,
            "Candidate nature family catalog mismatch")
    require(manifest.get("nature_sources") ==
            {"approved": 31, "claude": 0, OWNER_TREE_SOURCE_LABEL: 13},
            "Candidate nature source counts mismatch")
    for stem, family in families.items():
        selected_tree = stem in OWNER_TREE_STEMS
        require(family["selected_source"] == (OWNER_TREE_SOURCE_LABEL if selected_tree else "approved"),
                f"Candidate source selection mismatch: {stem}")
        rows = family["lods"]
        require(isinstance(rows, list) and len(rows) == 3 and [row["lod"] for row in rows] == [0, 1, 2],
                f"Candidate nature LOD chain mismatch: {stem}")
        for row in rows:
            suffix = stem + f"_lod{row['lod']}.glb"
            runtime = OWNER_TREE_RUNTIME + suffix
            asset = plan[runtime] if selected_tree else None
            source = asset.source_path if asset else ORIGINAL_NATURE_SOURCE + suffix
            meta = entries[asset.manifest_key if asset else source]
            require(row["source_path"] == source and row["runtime_path"] == runtime
                    and row["git_blob"] == meta["git_blob"] and row["sha256"] == meta["sha256"],
                    f"Lying nature family record: {stem}:{row['lod']}")
            if selected_tree:
                require(row.get("source_commit") == OWNER_TREE_COMMIT
                        and row["texture_dependencies"] == list(deps[runtime]),
                        f"Pinned source/dependency record mismatch: {runtime}")
            else:
                refs = row["texture_dependencies"]
                require("source_commit" not in row and refs == original_refs[source],
                        f"Non-tree original dependency/provenance mismatch: {runtime}")
        if not selected_tree:
            # Payload SHA-256 values were checked against actual disk and Git
            # above. Reuse them rather than re-reading every gallery blob.
            key = stem.replace("groundcover/models/", "groundcover/", 1)
            owner_record = approval["models"][key]
            chain = "".join(entries[ORIGINAL_NATURE_SOURCE + stem + f"_lod{lod}.glb"]["sha256"]
                            for lod in range(3))
            require(owner_record["status"] == "approved"
                    and hashlib.sha256(chain.encode("ascii")).hexdigest() == owner_record["hash"],
                    f"Surviving original owner-approved hash chain mismatch: {stem}")
    return {"nature_profile": OWNER_TREE_CANDIDATE, "tree_source_commit": OWNER_TREE_COMMIT,
            "owner_tree_lods": 39, "owner_tree_texture_aliases": 15, "other_original_lods": 93,
            "original_survivor_gallery_commit": reviewed, "original_survivor_approved_chains": 31}


def verify_assets(manifest:Path, repo:Path, source:str, approved_audio_commit:str|None=None,
                  *, owner_trees=False, fieldbook=False, weather=False) -> tuple[Path,dict]:
    manifest=manifest.absolute()
    require(manifest.name=="asset-manifest.json" and manifest.parent.name=="forest",
            "Expected runtime-assets/forest/asset-manifest.json")
    root=manifest.parent.parent.resolve()
    require(not is_link(manifest.parent) and not is_link(manifest),"Manifest indirection rejected")
    m=load_json(manifest)
    candidate_mode(m, owner_trees)
    try:
        check_fieldbook_manifest(m, fieldbook)
        check_weather_manifest(m, weather)
    except ValueError as exc: raise CheckError(str(exc)) from exc
    commit,tree=git_tree(repo,source)
    plan = None
    if owner_trees:
        pinned_commit, pinned = git_tree(repo, OWNER_TREE_COMMIT)
        plan = plan_owner_trees(tree, pinned, source_commit=pinned_commit)
    by_key = {asset.manifest_key: asset for asset in plan.values()} if plan else {}
    audio_commit,audio_tree=git_tree(repo,approved_audio_commit) if approved_audio_commit else (None,None)
    require(m.get("source_commit")==commit,"Manifest source_commit disagrees with specified tracked commit")
    entries=m.get("files")
    require(isinstance(entries,dict) and bool(entries),"Manifest files missing or empty")
    seen=set();total=0;steps={}
    for src,entry in entries.items():
        safe_relative(src)
        require(isinstance(entry,dict),f"Invalid manifest record: {src}")
        rel=entry.get("path")
        asset = by_key.get(src)
        if asset:
            require(rel == asset.runtime_path and entry.get("source_path") == asset.source_path
                    and entry.get("source_commit") == OWNER_TREE_COMMIT,
                    f"Selected tree/texture provenance mismatch: {src}")
        else:
            require(rel==runtime_path(src),f"Source/runtime mapping mismatch: {src}")
            if owner_trees:
                require(src not in ORIGINAL_TREE_SOURCES
                        and not src.casefold().startswith(_CLAUDE_NATURE_SOURCE)
                        and not rel.casefold().startswith((*_CLAUDE_NATURE_RUNTIME, OWNER_TREE_MATERIAL_RUNTIME))
                        and (not rel.casefold().startswith(OWNER_TREE_RUNTIME) or src.startswith(ORIGINAL_NATURE_SOURCE))
                        and "source_commit" not in entry and "source_path" not in entry,
                        f"Competing tree bank/runtime alias: {src}")
        safe_relative(rel)
        require(rel.casefold() not in seen,f"Duplicate runtime path: {rel}")
        seen.add(rel.casefold())
        expected_bytes=entry.get("bytes");expected_sha=entry.get("sha256");blob=entry.get("git_blob")
        require(type(expected_bytes) is int and expected_bytes>0 and isinstance(expected_sha,str)
                and SHA.fullmatch(expected_sha) is not None and isinstance(blob,str)
                and OID.fullmatch(blob) is not None,f"Malformed asset digest: {src}")
        expected_oid = asset.git_blob if asset else tree.get(src)
        require(expected_oid==blob,f"Manifest Git blob differs from source commit: {src}")
        path=safe_file(root,rel)
        if src == FIELDBOOK_MARKER:
            require(expected_bytes == len(FIELDBOOK_MARKER_BYTES) and path.stat().st_size == len(FIELDBOOK_MARKER_BYTES) and path.read_bytes() == FIELDBOOK_MARKER_BYTES, "Invalid exact fieldbook marker bytes")
        n,sha,computed=hashes(path,blob_length=len(blob))
        require((n,sha,computed)==(expected_bytes,expected_sha,blob),f"Runtime asset bytes/digest mismatch: {rel}")
        total+=n
        for number,step in STEPS.items():
            if src!=step: continue
            require(audio_tree is None or audio_tree.get(src)==blob,
                    f"Step cue #{number} does not match approved Foley source commit")
            try:
                with wave.open(str(path),"rb") as wav:
                    require(wav.getnchannels()>0 and wav.getframerate()>0 and wav.getnframes()>0,
                            f"Empty approved step cue: #{number}")
                    duration=wav.getnframes()/wav.getframerate()
            except (wave.Error,EOFError) as exc:
                raise CheckError(f"Invalid step WAV #{number}") from exc
            steps[number]={"source":src,"path":rel,"bytes":n,"sha256":sha,"duration_seconds":duration}
    require(set(steps)==set(STEPS),"Missing approved step cues #19/#20")
    require(type(m.get("total_bytes")) is int and m["total_bytes"]==total,"Manifest byte total mismatch")
    # Fresh package only: stale extras may alter runtime asset lookup. The manifest
    # is intentionally the sole exception to the explicitly inventoried files.
    actual=set()
    for path in root.rglob("*"):
        require(not is_link(path),f"Runtime package contains link/reparse indirection: {path}")
        if path.is_file(): actual.add(path.relative_to(root).as_posix().casefold())
    require(actual==seen|{"forest/asset-manifest.json"},
            f"Unlisted or missing runtime sources: {sorted(actual-seen-{'forest/asset-manifest.json'})[:6]}")
    report={"source_commit":commit,"manifest_sha256":hashes(manifest)[1],"files":len(entries),
            "total_bytes":total,"tracked_blob_hashes_verified":True,"approved_foley_commit":audio_commit,
            "approved_step_cues":steps}
    if owner_trees:
        report.update(verify_candidate_nature(repo, root, m, entries, tree, plan))
    return root,report


def launcher_value(raw:str,parent:Path)->Path:
    raw=raw.strip().strip('"')
    if raw.lower().startswith("%~dp0"):
        path=parent/raw[5:]
    else:
        require("%" not in raw and not any(c in raw for c in "&|<>!"),"Dynamic launcher path rejected")
        path=Path(raw)
        require(path.is_absolute(),"Launcher path must be literal absolute or %~dp0-relative")
    require(not any(c in str(path) for c in "%&|<>!"),"Dynamic launcher path rejected")
    return path.resolve()


def overlap(a:Path,b:Path)->bool:
    return a==b or a.is_relative_to(b) or b.is_relative_to(a)


def verify_launcher(launcher:Path,exe:Path,assets:Path,save_dir:Path,protected:list[Path],mode:str)->dict:
    require(launcher.is_file() and not is_link(launcher),"Launcher missing or nonregular")
    require(protected,"At least one explicit protected save path required")
    save_dir=save_dir.resolve(); parent=launcher.parent.resolve()
    require(save_dir.is_relative_to(parent) and save_dir!=parent,"Save directory must stay in the isolated launcher package")
    for old in protected:
        require(not overlap(save_dir,old.resolve()),f"Evening save path overlaps protected prior/legacy path: {old}")
    require(not overlap(save_dir,assets) and not overlap(save_dir,exe.parent.resolve()),
            "Save directory overlaps staged assets or binaries")
    lines=launcher.read_text(encoding="utf-8-sig").splitlines()
    assigns={}; invocations=[]
    for line in (l.strip() for l in lines):
        if not line or line.startswith("::") or line.lower().startswith("rem "):continue
        m=re.fullmatch(r'set\s+"([A-Za-z_][A-Za-z0-9_]*)=(.*)"',line,re.I)
        if m:
            variable,value=m.groups(); variable=variable.upper()
            require(variable not in assigns,f"Duplicate launcher variable assignment: {variable}")
            assigns[variable]=value;continue
        cmd=re.fullmatch(r'"([^"\r\n]+\.exe)"',line,re.I)
        if cmd:invocations.append(launcher_value(cmd.group(1),parent));continue
        if line.lower() in ("@echo off","setlocal","endlocal",'cd /d "%~dp0"'):continue
        if re.fullmatch(r'if\s+exist\s+"%FOREST_SAVE_PATH%"\s+set\s+"FOREST_LOAD=1"',line,re.I):continue
        if re.fullmatch(r'if\s+not\s+exist\s+"[^"]+"\s+mkdir\s+"[^"]+"',line,re.I):
            paths=re.findall(r'"([^"]+)"',line)
            require(len(paths)==2 and all(launcher_value(p,parent)==save_dir for p in paths),
                    "Launcher creates a directory other than the isolated save directory")
            continue
        raise CheckError(f"Unrecognized dynamic/extra launcher command: {line[:160]}")
    require(invocations==[exe.resolve()],"Launcher does not invoke exactly the specified EXE")
    require("FOREST_ASSET_ROOT" in assigns and launcher_value(assigns["FOREST_ASSET_ROOT"],parent)==assets,
            "Launcher does not reference the verified staged asset root")
    require("FOREST_SAVE_PATH" in assigns,"Launcher has no explicit save path")
    save=launcher_value(assigns["FOREST_SAVE_PATH"],parent)
    require(save.parent==save_dir and save.suffix==".forest-preview","Launcher save is outside the isolated directory or has wrong extension")
    require(not save.exists() or (save.is_file() and not is_link(save)),"Launcher save is not a regular file")
    require(assigns.get("FOREST_PROOF")=="" and assigns.get("FOREST_LOAD")=="",
            "Launcher must clear proof and load modes (load only if save exists)")
    require(assigns.get("FOREST_SANDBOX")==("1" if mode=="sandbox" else ""),"Launcher gameplay mode incorrect")
    return {"path":str(launcher.resolve()),"mode":mode,"save_path":str(save),"save_directory":str(save_dir),
            "protected_save_roots":[str(p.resolve()) for p in protected],"isolation_vs_supplied_roots":True,
            "all_possible_legacy_saves_known":False,"sha256":hashes(launcher)[1]}


def proof_log(path:Path)->tuple[list[str],dict]:
    n,sha,_=hashes(path)
    require(0<n<=LIMIT_RECORD,f"Empty or oversized proof log: {path}")
    data=path.read_bytes()
    require(hashlib.sha256(data).hexdigest()==sha,"Proof log changed during read")
    return [ANSI.sub("",line) for line in data.decode("utf-8-sig","strict").splitlines()],{"path":str(path),"sha256":sha,"bytes":n}


def verify_proof(proof:Path,assets:Path,exe:Path,exe_sha:str,record:Path|None=None)->dict:
    out,oi=proof_log(proof/"stdout.log");err,ei=proof_log(proof/"stderr.log")
    failed=[line for line in out+err if FATAL.search(line)]
    require(not failed,f"Fatal native proof log line: {failed[0] if failed else ''}")
    markers=("FOREST_PREVIEW_START","FOREST_PREVIEW_WORLD_READY","E247_BREATH_PROOF","E247_BREATH_REPEAT",
             "E247_NORM_PROGRESSION","E247_NATIVE_CABIN_ENTERED","FOREST_PROOF_COMPLETE")
    results=[]
    for marker in markers:
        rows=[(idx,line) for idx,line in enumerate(out) if line.strip().startswith(marker+" ") or line.strip()==marker]
        require(len(rows)==1,f"Missing/duplicate actual local proof marker: {marker}")
        require(not any(line.strip().startswith(marker) for line in err),f"Proof marker unexpectedly in stderr: {marker}")
        results.append(rows[0])
    require(all(a[0]<b[0] for a,b in zip(results,results[1:])),"Local proof markers out of order")
    start=results[0][1]
    require("immutable_earth=true" in start,"Proof does not identify fixed earth")
    rootmatch=re.search(r"\basset_root=(.*?)\s+immutable_earth=true(?:\s|$)",start)
    source="native startup log" if rootmatch else "caller-authored run record"
    if rootmatch:
        require(Path(rootmatch.group(1).strip('"')).resolve()==assets,"Proof startup references a different staged asset root")
    else:
        require(record is not None,"Native startup has no asset root; provide an explicit caller run record")
    recorded_exit=None
    if record:
        data=load_json(record)
        require(Path(data.get("asset_root","")).resolve()==assets and Path(data.get("proof_dir","")).resolve()==proof.resolve()
                and Path(data.get("exe","")).resolve()==exe.resolve() and data.get("exe_sha256")==exe_sha,
                "Caller run record disagrees with package/log paths or EXE hash")
        require(type(data.get("exit_code")) is int and data["exit_code"]==0,"Caller run record did not report process exit 0")
        recorded_exit=0
    require(re.fullmatch(r"FOREST_PROOF_COMPLETE area=[0-9]+\.[0-9]+ balance=[0-9]+\.[0-9]+ revision=[0-9]+",results[-1][1].strip()) is not None,
            "Malformed native completion ledger marker")
    # Full existing proof harness checks actual receipt amounts, screenshots and
    # progression; this package checker additionally ties asset root and launcher.
    from forest_e247_probe import validate, ProofError
    try: detail=validate(proof)
    except (ProofError,OSError) as exc:raise CheckError(f"Native proof harness failed: {exc}") from exc
    require(detail.get("status")=="pass","Native proof harness did not pass")
    return {"directory":str(proof.resolve()),"complete_marker":results[-1][1],"fatal_log_errors":False,
            "asset_root_evidence":source,"caller_reported_process_exit_code":recorded_exit,
            "exe_process_identity_independently_verified":False,"receipt_and_original_png_checks":"pass",
            "logs":[oi,ei]}


def verify(args)->dict:
    root,assets=verify_assets(args.manifest,args.repo,args.source_commit,args.approved_audio_commit,
                              owner_trees=args.owner_trees, fieldbook=args.fieldbook, weather=args.weather)
    exe=args.exe.resolve();size,sha,_=hashes(exe)
    with exe.open("rb") as f:
        h=f.read(64)
        require(len(h)==64 and h[:2]==b"MZ","EXE does not have a DOS/PE header")
        offset=int.from_bytes(h[60:64],"little")
        require(64<=offset<=size-4,"EXE malformed PE signature offset")
        f.seek(offset);require(f.read(4)==b"PE\0\0","EXE missing PE signature")
    launcher=verify_launcher(args.launcher,exe,root,args.save_dir,args.protected_save_root,args.mode)
    proof=verify_proof(args.proof.resolve(),root,exe,sha,args.run_record)
    return {"status":"pass","assets":assets,"exe":{"path":str(exe),"bytes":size,"sha256":sha,
            "source_provenance_verified":False},"launcher":launcher,"proof":proof,
            "visual_acceptance":False,"audio_mix_acceptance":False,"production_release_accepted":False}


class SelfTests(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory(prefix="SYNTHETIC-E247-PACKAGE-");self.addCleanup(t.cleanup)
        self.root=Path(t.name);self.repo=self.root/"repo";self.repo.mkdir()
        self.assets=self.root/"runtime-assets";self.assets.mkdir();(self.assets/"forest").mkdir()
        self.manifest=self.assets/"forest/asset-manifest.json"
        subprocess.run(["git","init","-q",str(self.repo)],check=True)
        for path in STEPS.values():
            p=self.repo/path;p.parent.mkdir(parents=True,exist_ok=True)
            with wave.open(str(p),"wb") as w:w.setparams((1,2,48000,0,"NONE","NONE"));w.writeframes(b"\0\0"*50)
        git(self.repo,"add",".");subprocess.run(["git","-C",str(self.repo),"-c","user.name=Test","-c","user.email=test@example.invalid","commit","-q","-m","synthetic test"],check=True)
        self.commit,self.tree=git_tree(self.repo,"HEAD");records={}
        for path in STEPS.values():
            rel=runtime_path(path);dest=self.assets/rel;dest.parent.mkdir(parents=True,exist_ok=True)
            dest.write_bytes((self.repo/path).read_bytes());n,sha,blob=hashes(dest,blob_length=len(self.tree[path]))
            records[path]={"path":rel,"bytes":n,"sha256":sha,"git_blob":blob}
        self.data={"source_commit":self.commit,"files":records,"total_bytes":sum(x["bytes"] for x in records.values())}
        self.write_manifest()
        self.exe=self.root/"bin/game.exe";self.exe.parent.mkdir();self.exe.write_bytes(b"MZ"+bytes(58)+(64).to_bytes(4,"little")+b"PE\0\0")
        self.save=self.root/"saves-evening/normal"
        self.old=self.root/"saves-normal"
        self.launcher=self.root/"Start.cmd"
        self.launcher.write_text(r'''@echo off
setlocal
cd /d "%~dp0"
set "FOREST_ASSET_ROOT=%~dp0runtime-assets"
set "FOREST_SAVE_PATH=%~dp0saves-evening\normal\slot1.forest-preview"
set "FOREST_SANDBOX="
set "FOREST_PROOF="
set "FOREST_LOAD="
if not exist "%~dp0saves-evening\normal" mkdir "%~dp0saves-evening\normal"
if exist "%FOREST_SAVE_PATH%" set "FOREST_LOAD=1"
"%~dp0bin\game.exe"
''',encoding="utf-8")
    def write_manifest(self):self.manifest.write_text(json.dumps(self.data),encoding="utf-8")
    def test_exact_assets_and_launcher(self):
        _,result=verify_assets(self.manifest,self.repo,self.commit,self.commit)
        self.assertEqual(result["approved_foley_commit"],self.commit)
        self.assertEqual(set(result["approved_step_cues"]),{"19","20"})
        self.assertTrue(verify_launcher(self.launcher,self.exe,self.assets,self.save,[self.old],"normal")["isolation_vs_supplied_roots"])
    def test_candidate_requires_explicit_mode_and_exact_pin(self):
        with self.assertRaisesRegex(CheckError,"candidate profile"):
            verify_assets(self.manifest,self.repo,self.commit,owner_trees=True)
        self.data.update(nature_profile=OWNER_TREE_CANDIDATE,tree_source_commit=OWNER_TREE_COMMIT)
        self.write_manifest()
        with self.assertRaisesRegex(CheckError,"explicit --owner-trees"):
            verify_assets(self.manifest,self.repo,self.commit)
        self.data["tree_source_commit"]="0"*40
        self.write_manifest()
        with self.assertRaisesRegex(CheckError,"pinned revision mismatch"):
            verify_assets(self.manifest,self.repo,self.commit,owner_trees=True)

    def test_asset_corruption_and_wrong_git_identity(self):
        dst=self.assets/runtime_path(STEPS["19"]);dst.write_bytes(dst.read_bytes()+b"x")
        with self.assertRaisesRegex(CheckError,"bytes/digest mismatch"):verify_assets(self.manifest,self.repo,self.commit)
        dst.write_bytes((self.repo/STEPS["19"]).read_bytes());self.data["files"][STEPS["19"]]["git_blob"]="0"*40;self.write_manifest()
        with self.assertRaisesRegex(CheckError,"Git blob differs"):verify_assets(self.manifest,self.repo,self.commit)
    def test_unapproved_audio_bytes_fail_even_when_git_and_manifest_agree(self):
        path=self.repo/STEPS["19"]
        with wave.open(str(path),"wb") as w:w.setparams((1,2,48000,0,"NONE","NONE"));w.writeframes(b"\1\0"*50)
        git(self.repo,"add",str(path));subprocess.run(["git","-C",str(self.repo),"-c","user.name=Test","-c","user.email=test@example.invalid","commit","-q","-m","unapproved sound"],check=True)
        with self.assertRaisesRegex(CheckError,"approved Foley source"):
            verify_assets(self.manifest,self.repo,self.commit,"HEAD")
    def test_unlisted_stale_asset_and_missing_step(self):
        extra=self.assets/"stale.wav";extra.write_bytes(b"stale")
        with self.assertRaisesRegex(CheckError,"Unlisted"):verify_assets(self.manifest,self.repo,self.commit)
        extra.unlink();del self.data["files"][STEPS["19"]];self.write_manifest()
        with self.assertRaisesRegex(CheckError,"Missing approved step"):verify_assets(self.manifest,self.repo,self.commit)
    def test_launcher_protected_paths_and_wrong_exe(self):
        with self.assertRaisesRegex(CheckError,"overlaps protected"):verify_launcher(self.launcher,self.exe,self.assets,self.save,[self.save.parent],"normal")
        with self.assertRaisesRegex(CheckError,"specified EXE"):verify_launcher(self.launcher,self.exe.parent/"other.exe",self.assets,self.save,[self.old],"normal")
    def test_launcher_wrong_save_and_unsafe_command(self):
        text=self.launcher.read_text();self.launcher.write_text(text.replace(r"saves-evening\normal\slot1",r"saves-normal\slot1"))
        with self.assertRaisesRegex(CheckError,"outside the isolated"):verify_launcher(self.launcher,self.exe,self.assets,self.save,[self.old],"normal")
        self.launcher.write_text(text+"cmd /c echo extra\n")
        with self.assertRaisesRegex(CheckError,"Unrecognized"):verify_launcher(self.launcher,self.exe,self.assets,self.save,[self.old],"normal")
    def test_missing_proof_and_fatal_log(self):
        proof=self.root/"proof";proof.mkdir();(proof/"stdout.log").write_text("no actual native proof\n");(proof/"stderr.log").write_text("INFO adapter\n")
        with self.assertRaisesRegex(CheckError,"Missing/duplicate actual local proof marker"):verify_proof(proof,self.assets,self.exe,hashes(self.exe)[1])
        (proof/"stderr.log").write_text("ERROR invalid shader\n")
        with self.assertRaisesRegex(CheckError,"Fatal native proof"):verify_proof(proof,self.assets,self.exe,hashes(self.exe)[1])


def main()->int:
    p=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--self-test",action="store_true")
    p.add_argument("--repo",type=Path);p.add_argument("--source-commit");p.add_argument("--manifest",type=Path)
    p.add_argument("--exe",type=Path);p.add_argument("--launcher",type=Path);p.add_argument("--save-dir",type=Path)
    p.add_argument("--approved-audio-commit",default=APPROVED_FOLEY_COMMIT,
                   help="approved source of step #19/#20 (E225 Foley round 4 by default)")
    p.add_argument("--protected-save-root",type=Path,action="append",default=[])
    p.add_argument("--mode",choices=("normal","sandbox"),default="normal")
    p.add_argument("--proof",type=Path);p.add_argument("--run-record",type=Path)
    p.add_argument("--owner-trees",action="store_true",
                   help="Verify explicit pinned HD candidate and original survivor chains; E281/default all-44 gallery and native acceptance stay separate")
    p.add_argument("--fieldbook",action="store_true",help="Require exact original Lunex fieldbook closure (no native UI proof implied)")
    p.add_argument("--weather",action="store_true",help="Require original weather/visor/ambience asset additions")
    args=p.parse_args()
    if args.self_test:
        return 0 if unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(SelfTests)).wasSuccessful() else 1
    if not all((args.repo,args.source_commit,args.manifest,args.exe,args.launcher,args.save_dir,args.protected_save_root,args.proof)):
        p.error("--repo --source-commit --manifest --exe --launcher --save-dir --protected-save-root --proof required")
    try: report=verify(args)
    except (CheckError,OSError,ValueError,TypeError,KeyError,UnicodeError,json.JSONDecodeError) as exc:
        print(json.dumps({"status":"fail","error":str(exc)},ensure_ascii=False));return 1
    print(json.dumps(report,indent=2,ensure_ascii=False));return 0

if __name__=="__main__":raise SystemExit(main())
