"""Build the scanner against the real E247 entry without editing any team file.

Only an exclusive, temporary Cargo example is written. The same three hooks
are documented for the owner. Never copy a save, rewrite a module, or reuse
an unrelated example if a second build is already in progress.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ENTRY = ROOT / "examples/forest_planet_global_play.rs"
NAME = "forest_planet_restscanner"
OUTPUT = ENTRY.with_name(NAME + ".rs")


def once(src: str, anchor: str, replacement: str) -> str:
    if src.count(anchor) != 1:
        raise ValueError(f"Native integration changed. Review hook {anchor!r}")
    return src.replace(anchor, replacement)


def compiler_adapters() -> dict[Path, bytes]:
    """Two scoped fixes required by 0249b81a. Corrected owner files prevail.

    These are *new, disposable* module files for the development example.
    No source file, selected profile, contact or payoff is changed in place.
    """
    fixes = [
        ("support/forest_session_industry_scene.rs",
         "world.get::<IndustryModels>().and_then(|b|b.part(world,p.model))",
         "world.get_resource::<IndustryModels>().and_then(|b|b.part(world,p.model))"),
        ("../src/forest_planet/global_materials.rs",
         'pigment.chart = stamp(local, mask.data.as_mut().expect("rewritable habitat"));',
         'pigment.chart = stamp(local, mask.data.as_mut().expect("rewritable habitat"));\n        drop(mask);'),
    ]
    outputs = {}
    for rel, old, new in fixes:
        source = (ENTRY.parent / rel).resolve()
        src = source.read_text(encoding="utf-8")
        if old not in src or new in src or ("global_materials" in rel and "drop(mask);" in src):
            continue
        fixed = once(src, old, new)
        # Keep child modules bound directly to the owner's source files.
        def child(match: re.Match) -> str:
            path = source.parent / match[1]
            if not path.is_file():
                raise ValueError(f"Unknown child module: {path.name}")
            return f'#[path = "{path.as_posix()}"]'
        fixed = re.sub(r'#\[path\s*=\s*"([^"]+)"\]', child, fixed)
        outputs[Path(rel)] = fixed.encode("utf-8")
    return outputs


def contact_sizes(src: str) -> tuple[str, str]:
    """Use the same non-HD contact sizes as E247's actual ordinary foot path."""
    found = re.findall(
        r"controls\.tick_scene\(bridge,\s*world,\s*&scene,\s*pilot\.frame,\s*&view\.terrain,\s*&view\.support,"
        r"\s*input,\s*dt,\s*\|foot,_\|\s*view\.woody\.iter\(\)\.any\(\|q\|arc\(\*q,foot\.normalize\(\)\)\s*<\s*([0-9]+\.[0-9]+)\)"
        r"\s*\|\|industry\.is_some_and\(\|p\|p\.blocks_ground\(foot,([0-9]+\.[0-9]+)\)\)"
        r"\|\|robots\.is_some_and\(\|p\|p\.blocks_ground\(foot,\2\)\)",
        src,
    )
    if len(found) != 1:
        raise ValueError("Check current E247 movement clearances before route integration")
    return found[0]


def example(original: str, copies: dict[Path, bytes]) -> str:
    # Once production sources own the scanner, the isolated example uses
    # those exact hooks verbatim; never layer a second scanner or temporary
    # compiler substitutions over the integrated native entry.
    if "mod native_scanner;" in original or "mod restscanner;" in original or "scanner_external:" in original:
        for anchor in (
            "mod restscanner;", "mod native_scanner;", "mod global_cozy_hud;",
            "native_scanner::confirmed(world, &mut play, &tick.session)",
            "native_scanner::install(&mut app, Path::new(&root), !product_selected",
            "const TREE_CLEARANCE_M: f64 = 0.55;",
            "const BODY_CLEARANCE_M: f64 = 0.30;",
            "arc(*q,foot.normalize()) < TREE_CLEARANCE_M",
            "play.update_history(&tick, &stream)",
        ):
            if original.count(anchor) != 1:
                raise ValueError(f"Integrated scanner hook changed: {anchor}")
        if copies:
            raise ValueError("Integrated native scanner must compile without temporary owner adapters")
        return original
    trees, body = contact_sizes(original)
    for relative in copies:
        anchor = f'#[path = "{relative.as_posix()}"]'
        original = once(original, anchor, f'#[path = "../target/restscanner/{relative.name}"]')
    src = once(original, "mod global_cozy_hud;", f"""mod base_hud;
const TREE_CLEARANCE_M: f64 = {trees};
const BODY_CLEARANCE_M: f64 = {body};
#[path = "../src/forest_planet/restscanner/hud.rs"]
mod global_cozy_hud;
#[path = "../src/forest_planet/restscanner/mod.rs"]
mod restscanner;
#[path = "../src/forest_planet/restscanner/native.rs"]
mod native_scanner;""")
    # Only the development window uses QA dimensions. No change to a user's
    # display settings, persisted preferences or selected game profile.
    src = once(src, "resolution: (1280, 800).into(),",
               'resolution: if std::env::var_os("RESTSCANNER_WIDE").is_some() { (1720,720).into() } else { (1280,720).into() },')
    anchor = "if let Err(e) = play.update_history(&tick, &stream) {"
    src = once(src, anchor, """native_scanner::confirmed(world, &play.bridge, &tick.session);
                        """ + anchor)
    anchor = "\n    app.run()\n}"
    return once(src, anchor, """
    if fieldbook {
        native_scanner::install(&mut app, Path::new(&root))
            .expect("Waldplanet: Restscanner konnte nicht geladen werden");
    }""" + anchor)


def with_paged_tests(src: str) -> str:
    """Link the compatibility probe only on a checkout with the real E249 module."""
    if "mod paged_restscanner;" in src:
        return src
    folder = ROOT / "src/forest_planet"
    if not (folder / "global_paged_replica.rs").is_file():
        return src
    if not re.search(r"\bmod\s+global_paged_replica\s*;", (folder / "transport.rs").read_text("utf-8")):
        return src
    return src + (
        '\n#[cfg(test)]\n#[path = "../src/forest_planet/restscanner/paged_tests.rs"]\n'
        'mod paged_restscanner;\n'
    )


@contextlib.contextmanager
def generated(tests: bool = False):
    original = ENTRY.read_text(encoding="utf-8")
    copies = {} if "mod native_scanner;" in original else compiler_adapters()
    entry = example(original, copies)
    if tests:
        entry = with_paged_tests(entry)
    folder = ROOT / "target/restscanner"
    outputs = {folder / k.name: v for k, v in copies.items()}
    for path in outputs:
        print(f"Demo-only compiler adapter: {path.name}", flush=True)
    outputs[OUTPUT] = entry.encode("utf-8")
    made = []
    try:
        for path, data in outputs.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as file:
                file.write(data)
            made.append(path)
        yield
    finally:
        for path in reversed(made):
            if path.is_file() and not path.is_symlink() and path.read_bytes() == outputs[path]:
                path.unlink()
            else:
                print(f"Changed file preserved: {path}", file=sys.stderr)


def main() -> int:
    p = argparse.ArgumentParser(description="Waldplanet · Frostspuren")
    modes = p.add_mutually_exclusive_group()
    for flag in ("build", "check", "test", "check-tests", "verify-hooks"):
        modes.add_argument("--" + flag, action="store_true")
    p.add_argument("--release", action="store_true")
    p.add_argument("--assets", type=Path, help="Pre-staged assets, verified before use")
    p.add_argument("--built", type=Path, help="Run an already-built scanner executable")
    p.add_argument("--proof", type=Path, help="New directory for an isolated native QA run")
    p.add_argument("--record", action="store_true", help="Also capture a timed, silent Bevy frame sequence during --proof")
    scene = p.add_mutually_exclusive_group()
    scene.add_argument("--contact", choices=("building", "plant"), help="Instead of the breath, walk to a loaded surface in --proof")
    scene.add_argument("--cell", action="store_true", help="Follow a selected lens cell with a second recorded input in --proof")
    p.add_argument("--wide", action="store_true", help="Ultrawide QA window")
    p.add_argument("--english", action="store_true", help="English QA run")
    p.add_argument("--filter", default="restscanner::", help="Cargo test filter")
    args = p.parse_args()
    if args.verify_hooks:
        original = ENTRY.read_text(encoding="utf-8")
        example(original, {} if "mod native_scanner;" in original else compiler_adapters())
        print("E247 hooks OK")
        return 0
    mode = "test" if args.test or args.check_tests else "check" if args.check else "build" if args.build else "run"
    cmd = ["cargo", "build" if mode == "run" else mode, "--locked", "--example", NAME]
    if args.release:
        cmd.append("--release")
    if mode == "test":
        if args.check_tests:
            cmd.append("--no-run")
        else:
            cmd += ["--", args.filter, "--test-threads=1", "--nocapture"]
    env = dict(os.environ)
    env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    env.setdefault("CARGO_BUILD_JOBS", "2")
    env.setdefault("CARGO_INCREMENTAL", "0")
    # Start a private fresh E247 development session, never select another
    # role/ticket, a product save or a historical profile from the environment.
    for key in list(env):
        if key.startswith(("FOREST_", "RESTSCANNER_")):
            del env[key]
    env["FOREST_ASSET_ROOT"] = str(ROOT / "assets")
    env["FOREST_FIELDBOOK"] = "1"
    env["FOREST_FIELDBOOK_COMPACT_SOLO"] = "1"
    if args.cell and not args.proof:
        p.error("--cell requires --proof")
    if args.contact and not args.proof:
        p.error("--contact requires --proof")
    if args.record and not args.proof:
        p.error("--record requires --proof")
    if mode != "run" and (args.proof or args.built):
        p.error("--proof and --built require run mode")
    if args.proof and (args.proof.exists() or not args.proof.parent.is_dir()):
        p.error("--proof requires a new directory inside an existing parent")
    if args.built and not args.built.is_file():
        p.error("--built requires an existing binary")
    if mode == "run":
        target_env = env.get("CARGO_TARGET_DIR")
        if target_env:
            target = (ROOT / target_env).resolve()
        else:
            metadata = subprocess.check_output(
                ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
                cwd=ROOT, env=env, text=True,
            )
            target = Path(json.loads(metadata)["target_directory"])
        # The staging manifest binds source_commit, not just asset bytes.
        source = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        stage = args.assets.resolve() if args.assets else target / ("restscanner-assets-" + source[:16])
        verify = ["--verify-only"] if args.assets or stage.exists() else []
        subprocess.run([sys.executable, "-B", "tools/forest_preview_assets.py", "--fieldbook",
                        "--weather", "--out", str(stage), *verify], check=True, cwd=ROOT)
        env["FOREST_ASSET_ROOT"] = str(stage)
        if not args.built:
            # Drop the exclusive generated files *before* opening the game.
            with generated():
                subprocess.run(cmd, check=True, cwd=ROOT, env=env)
        home = Path.home() / ".eisplanet-restscanner"
        home.mkdir(exist_ok=True)
        if home.is_symlink() or home.resolve().parent != Path.home().resolve():
            raise ValueError("A private directory below the home directory is required")
        private = Path(tempfile.mkdtemp(prefix="probe-" if args.proof else "spiel-", dir=home))
        slot = private / "frostspuren.forest-globe-compact-checkpoint"
        env["FOREST_BOOK_COMPACT_SOLO_SLOT"] = str(slot)
        if args.english:
            path = private / "ui.forest-language"
            path.write_bytes(b"FOREST_LOCAL_LANGUAGE_V1\nen\n")
            env["FOREST_BOOK_LANGUAGE_FILE"] = str(path)
        if args.wide:
            env["RESTSCANNER_WIDE"] = "1"
        if args.proof:
            env["RESTSCANNER_PROOF"] = str(args.proof.resolve())
            if args.contact:
                env["RESTSCANNER_CONTACT"] = args.contact
            if args.cell:
                env["RESTSCANNER_CELL"] = "1"
            if args.record:
                env["RESTSCANNER_RECORD"] = "1"
            if args.english:
                env["RESTSCANNER_ENGLISH"] = "1"
        exe = NAME + (".exe" if os.name == "nt" else "")
        binary = args.built or target / ("release" if args.release else "debug") / "examples" / exe
        result = subprocess.run([str(binary.resolve())], cwd=ROOT, env=env, check=False)
        if args.proof and not result.returncode and not (args.proof / "proof.txt").is_file():
            raise ValueError("Native run ended without a scanner report")
        return result.returncode
    with generated(tests=mode == "test"):
        return subprocess.run(cmd, cwd=ROOT, env=env, check=False).returncode


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Frostspuren: {error}", file=sys.stderr)
        raise SystemExit(1)
