"""Explicit E268 original gas-generator asset closure; no stage or execution."""
from __future__ import annotations

import re

GENERATOR_CONTRACT = "normal-station-hd-tracks-gas-generator"
GENERATOR_PROFILE = "forest-stationary-gas-electric-v1"
GENERATOR_MODEL_SOURCE = "assets/models/supply/gasgenerator.glb"
GENERATOR_TERM_SOURCE = "assets/forest-gas-generator.toml"
GENERATOR_RECIPE_SOURCE = "art/claude-cozy/infrastructure/supply/gasgenerator.py"
GENERATOR_MODEL_COMMIT = "455837abcd774994a15808a9e39aec40dcbd86b2"
GENERATOR_TERMS_COMMIT = "769b7689d4661be2b1c1b5a39e8a35b022267da3"
# Original two exact runtime payloads, and one provenance-only editable source.
GENERATOR_PINS = {
    GENERATOR_MODEL_SOURCE: (GENERATOR_MODEL_COMMIT, "4d8b6525841088c7a97a086918f7ccc2dc4b0251", 354184),
    GENERATOR_TERM_SOURCE: (GENERATOR_TERMS_COMMIT, "316ff3a023bfbbf61d2a5cffebaca6fe404fcd14", 505),
    GENERATOR_RECIPE_SOURCE: (GENERATOR_MODEL_COMMIT, "abc05bbf7fadda68d1066b8445f7a556723a4cd9", 8151),
}
GENERATOR_ASSETS = frozenset((GENERATOR_MODEL_SOURCE, GENERATOR_TERM_SOURCE))
GENERATOR_RUNTIME_PATHS = frozenset(src.removeprefix("assets/") for src in GENERATOR_ASSETS)


def check_generator_manifest(manifest, enabled: bool) -> None:
    if not isinstance(manifest, dict):
        raise ValueError("Invalid asset manifest")
    files = manifest.get("files", {})
    if not isinstance(files, dict):
        raise ValueError("Invalid asset manifest files")
    known_source = {src.casefold() for src in GENERATOR_PINS}
    found = {src for src, row in files.items() if src.casefold() in known_source or
             (isinstance(row, dict) and isinstance(row.get("path"), str)
              and row["path"].casefold() in GENERATOR_RUNTIME_PATHS)}
    if not enabled:
        if "generator_profile" in manifest or found:
            raise ValueError("Gas-generator assets require explicit selected generator contract")
        return
    if manifest.get("generator_profile") != GENERATOR_PROFILE or found != GENERATOR_ASSETS:
        raise ValueError("Selected generator contract requires exactly the original GLB and terms, no alternate asset or editable recipe")
    for src in GENERATOR_ASSETS:
        row = files[src]
        _, oid, size = GENERATOR_PINS[src]
        if (not isinstance(row, dict) or row.get("path") != src.removeprefix("assets/")
                or row.get("git_blob") != oid or type(row.get("bytes")) is not int or row["bytes"] != size):
            raise ValueError(f"Missing or altered original generator runtime source: {src}")


def verify_generator_sources(repo, commit, git_read) -> list[dict]:
    """Both immutable authored origin and selected tracked tree must match."""
    def exact_blob(revision, src, oid, size):
        raw = git_read(repo, "ls-tree", "-l", "-z", revision, "--", src)
        records = raw.split(b"\0")
        if len(records) != 2 or records[1] or b"\t" not in records[0]:
            raise ValueError(f"Missing exact selected generator source: {src}")
        metadata, name = records[0].split(b"\t", 1)
        if (metadata.split() != [b"100644", b"blob", oid.encode("ascii"), str(size).encode("ascii")]
                or name.decode("utf-8", "strict") != src):
            raise ValueError(f"Selected generator differs from approved source pin: {src}")

    rows = []
    for src, (origin, oid, size) in sorted(GENERATOR_PINS.items()):
        exact_blob(origin, src, oid, size)
        exact_blob(commit, src, oid, size)
        rows.append({"source_path": src, "approved_source_commit": origin, "git_blob": oid,
                     "bytes": size, "runtime_payload": src in GENERATOR_ASSETS})

    # Also compare actual current Rust frozen model/terms paths. A package
    # marker cannot authorize a different native model, arbitrary terms or
    # implicit runtime activation.
    source = git_read(repo, "show", f"{commit}:src/forest_planet/global_industry_state.rs").decode("utf-8-sig", "strict")
    terms = git_read(repo, "show", f"{commit}:src/forest_planet/global_gas_generator.rs").decode("utf-8-sig", "strict")
    _, model_oid, model_size = GENERATOR_PINS[GENERATOR_MODEL_SOURCE]
    path = GENERATOR_MODEL_SOURCE.removeprefix("assets/")
    expected_literals = (
        (source, r'\bconst\s+GAS_GENERATOR_MODEL_PATH\s*:\s*&str\s*=\s*"([^"\r\n]+)"\s*;', path),
        (source, r'\bconst\s+GAS_GENERATOR_MODEL_GIT_BLOB\s*:\s*&str\s*=\s*"([0-9a-f]{40})"\s*;', model_oid),
        (source, r'\bconst\s+GAS_GENERATOR_MODEL_BYTES\s*:\s*u64\s*=\s*([0-9]+)\s*;', str(model_size)),
        (terms, r'\bconst\s+TERM_FILE\s*:\s*&str\s*=\s*"([^"\r\n]+)"\s*;', GENERATOR_TERM_SOURCE.removeprefix("assets/")),
    )
    for content, pattern, expected in expected_literals:
        if re.findall(pattern, content) != [expected]:
            raise ValueError("Current frozen native generator model/terms source differs from selected package pins")
    return rows


def check_generator_document(doc: dict) -> None:
    """Approved original is one self-contained GLB, no added textures/URI."""
    buffers = doc.get("buffers", [])
    nodes = doc.get("nodes", [])
    if (not isinstance(buffers, list) or len(buffers) != 1 or not isinstance(buffers[0], dict)
            or "uri" in buffers[0] or doc.get("images", [])
            or not isinstance(nodes, list) or len(nodes) != 32
            or len(doc.get("meshes", [])) != 14 or len(doc.get("materials", [])) != 11):
        raise ValueError("Original generator GLB closure or authored inventory differs")
    names = [node.get("name") for node in nodes if isinstance(node, dict)]
    actual_anchors = ("Ground", "GasInlet", "PowerOutlet", "Effect", "Generator cabinet", "Gas inlet manifold", "Power outlet boot")
    if any(names.count(name) != 1 for name in actual_anchors):
        raise ValueError("Original generator GLB named connector inventory differs")
