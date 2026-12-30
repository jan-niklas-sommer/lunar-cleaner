"""Lightweight tests for the disposable E247 example. No build or real slot."""
from __future__ import annotations

import contextlib
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import play


class Integration(unittest.TestCase):
    def test_exact_native_hooks_and_extracted_contact_sizes(self):
        src = play.ENTRY.read_text(encoding="utf-8")
        if "mod native_scanner;" in src:
            generated = play.example(src, {})
            self.assertEqual(generated, src)
            self.assertEqual(generated.count("native_scanner::install("), 1)
            self.assertEqual(generated.count("native_scanner::confirmed("), 1)
            self.assertEqual(play.with_paged_tests(generated), generated)
            self.assertNotIn("mod base_hud;", generated)
            return
        generated = play.example(src, play.compiler_adapters())
        trees, capsule = play.contact_sizes(src)
        for anchor in (
            "native_scanner::confirmed(world, &play.bridge, &tick.session)",
            "native_scanner::install(&mut app, Path::new(&root))",
            "mod restscanner;",
            "mod base_hud;",
            "mod global_cozy_hud;",
            f"const TREE_CLEARANCE_M: f64 = {trees};",
            f"const BODY_CLEARANCE_M: f64 = {capsule};",
        ):
            self.assertEqual(generated.count(anchor), 1)
        self.assertIn("mod native_book;", generated)
        self.assertEqual(src.count("app.run()"), generated.count("app.run()"))
        self.assertEqual(src.count("play.update_history"), generated.count("play.update_history"))
        self.assertEqual(src.count("apply_budgeted_disc"), generated.count("apply_budgeted_disc"))

    def test_optional_probe_requires_the_real_owner_module(self):
        with tempfile.TemporaryDirectory() as name, mock.patch.object(play, "ROOT", Path(name)):
            folder = Path(name) / "src/forest_planet"
            folder.mkdir(parents=True)
            self.assertEqual(play.with_paged_tests("source"), "source")
            (folder / "global_paged_replica.rs").touch()
            transport = folder / "transport.rs"
            transport.write_text("mod other;", encoding="ascii")
            self.assertEqual(play.with_paged_tests("source"), "source")
            transport.write_text("pub(crate) mod global_paged_replica;", encoding="ascii")
            linked = play.with_paged_tests("source")
            self.assertIn("#[cfg(test)]", linked)
            self.assertEqual(linked.count("mod paged_restscanner;"), 1)

    def test_fail_closed_after_owner_change(self):
        src = play.ENTRY.read_text(encoding="utf-8")
        for changed in (
            src.replace("mod global_cozy_hud;", ""),
            src + "\nmod global_cozy_hud;\n",
            src.replace("play.update_history", "owner.process_history"),
            src.replace("foot.normalize()", "another.direction()"),
        ):
            with self.assertRaises(ValueError):
                play.example(changed, {})

    @contextlib.contextmanager
    def example_files(self):
        # Only the temporary directory may be written by these tests.
        with tempfile.TemporaryDirectory() as name:
            folder = Path(name)
            output = folder / "examples" / "test.rs"
            fixture = {Path("support/probe.rs"): b"// isolated copy\n"}
            historical_entry = folder / "historical.rs"
            historical_entry.write_text("// no native scanner hook on the historical source", encoding="utf-8")
            with (mock.patch.object(play, "ENTRY", historical_entry),
                  mock.patch.object(play, "ROOT", folder),
                  mock.patch.object(play, "OUTPUT", output),
                  mock.patch.object(play, "compiler_adapters", return_value=fixture),
                  mock.patch.object(play, "example", return_value="// generated\n"),
                  contextlib.redirect_stdout(io.StringIO())):
                yield output, folder / "target/restscanner/probe.rs"

    def test_existing_example_or_adapter_is_never_overwritten(self):
        for index in (0, 1):
            with self.example_files() as files:
                keep = files[index]
                keep.parent.mkdir(parents=True)
                keep.write_bytes(b"other writer")
                with self.assertRaises(FileExistsError):
                    with play.generated():
                        self.fail("unexpected launch")
                self.assertEqual(keep.read_bytes(), b"other writer")
                self.assertFalse(files[1-index].exists())

    def test_cleanup_even_on_failure_preserves_changed_files(self):
        with self.example_files() as (output, adapter):
            with self.assertRaises(RuntimeError), contextlib.redirect_stderr(io.StringIO()):
                with play.generated():
                    self.assertTrue(output.exists() and adapter.exists())
                    output.write_bytes(b"edited")
                    raise RuntimeError("interrupted build")
            self.assertEqual(output.read_bytes(), b"edited")
            self.assertFalse(adapter.exists())

    def test_cell_followup_requires_a_dedicated_ground_proof(self):
        for flags in (["--cell"], ["--cell", "--contact", "plant", "--proof", "unused"]):
            with (self.subTest(flags=flags), mock.patch("sys.argv", ["play.py", *flags]),
                  mock.patch.object(play.subprocess, "run") as call, contextlib.redirect_stderr(io.StringIO()),
                  self.assertRaises(SystemExit) as exc):
                play.main()
            self.assertEqual(exc.exception.code, 2)
            call.assert_not_called()

    def test_record_and_contact_motion_are_only_available_during_explicit_qa(self):
        for flags in (["--contact", "building"], ["--contact", "plant"], ["--record"]):
            with (self.subTest(flags=flags), mock.patch("sys.argv", ["play.py", *flags]),
                  mock.patch.object(play.subprocess, "run") as call, contextlib.redirect_stderr(io.StringIO()),
                  self.assertRaises(SystemExit) as exc):
                play.main()
            self.assertEqual(exc.exception.code, 2)
            call.assert_not_called()

    def test_play_uses_a_new_private_slot_without_inheriting_session_flags(self):
        with (tempfile.TemporaryDirectory() as name,
              mock.patch("pathlib.Path.home", return_value=Path(name)),
              mock.patch.dict(os.environ, {"FOREST_SESSION_ROLE": "guest",
                                          "FOREST_SESSION_RESUME": "foreign",
                                          "RESTSCANNER_PROOF": "unexpected",
                                          "RESTSCANNER_CONTACT": "plant",
                                          "RESTSCANNER_RECORD": "1",
                                          "RESTSCANNER_CELL": "1",
                                          "CARGO_TARGET_DIR": name}),
              mock.patch.object(play.subprocess, "check_output", return_value="9"*40),
              mock.patch.object(play.subprocess, "run") as call):
            exe = Path(name) / "game"
            exe.touch()
            call.return_value.returncode = 0
            seen = set()
            for _ in range(2):
                with mock.patch("sys.argv", ["play.py", "--built", str(exe), "--english"]):
                    self.assertEqual(play.main(), 0)
                env = call.call_args.kwargs["env"]
                self.assertNotIn("FOREST_SESSION_RESUME", env)
                self.assertNotIn("FOREST_SESSION_ROLE", env)
                self.assertNotIn("RESTSCANNER_PROOF", env)
                self.assertNotIn("RESTSCANNER_RECORD", env)
                self.assertNotIn("RESTSCANNER_CONTACT", env)
                self.assertNotIn("RESTSCANNER_CELL", env)
                self.assertEqual(env["FOREST_FIELDBOOK_COMPACT_SOLO"], "1")
                slot = Path(env["FOREST_BOOK_COMPACT_SOLO_SLOT"])
                self.assertFalse(slot.exists())
                self.assertTrue(slot.is_relative_to(Path(name)))
                self.assertNotIn(slot, seen)
                seen.add(slot)
                self.assertEqual(Path(env["FOREST_BOOK_LANGUAGE_FILE"]).read_bytes(),
                                 b"FOREST_LOCAL_LANGUAGE_V1\nen\n")


if __name__ == "__main__":
    unittest.main()
