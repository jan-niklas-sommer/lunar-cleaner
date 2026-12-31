import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import launch


class FleetLaunchTests(unittest.TestCase):
    def test_isolated_native_environment(self):
        root, slot = Path("E:/stage"), Path("E:/new-run/fleet" + ".forest-globe-paged-extended-solo-checkpoint")
        env = launch.frozen_env({"Forest_Fieldbook_Compact_Solo": "1", "FOREST_SANDBOX": "1",
                                 "FOREST_SESSION_ROLE": "host", "FOREST_GLOBAL_GAMEPLAY_PROOF": "fake",
                                 "FOREST_BOOK_COMPACT_SOLO_SLOT": "old", "KEEP": "yes"}, root, slot, "small")
        expected = {"FOREST_" + flag for flag in launch.FLAGS} | {
            "FOREST_ASSET_ROOT", "FOREST_BOOK_PAGED_SOLO_SLOT", "FOREST_PLANET_SIZE", "FOREST_SESSION_NETWORK_SCOPE"}
        self.assertEqual({k for k in env if k.upper().startswith("FOREST_")}, expected)
        self.assertEqual(len(expected), 19)
        self.assertEqual(env["KEEP"], "yes")
        self.assertEqual(env["FOREST_BOOK_PAGED_SOLO_SLOT"], str(slot))
        self.assertEqual(env["FOREST_SESSION_NETWORK_SCOPE"], "local")

    def test_budget_is_exact_one_literal(self):
        repo = Path(__file__).resolve().parents[3]
        baseline = launch.git(repo, "show", launch.REV + ":assets/balancing.toml")
        changed = launch.budget_bytes(baseline)
        self.assertNotEqual(baseline, changed)
        self.assertEqual(changed.replace(b"startgeld = 500000.0", b"startgeld = 0.01"), baseline)
        self.assertEqual(len(changed) - len(baseline), 4)
        with self.assertRaises(ValueError):
            launch.budget_bytes(changed)

    def test_old_stage_fails_closed(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            path = root / launch.MANIFEST
            path.parent.mkdir()
            path.write_text(json.dumps({"source_commit": "old", "nature_profile": "owner-hd-candidate", "tree_source_commit": launch.TREE}), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "needs 7613b688"):
                launch.preflight_manifest(root)
            with self.assertRaisesRegex(ValueError, "Invalid runtime asset path"):
                launch.safe_path(root, "../escape")

    def test_optical_exact_current_fingerprint_failures_are_reported(self):
        repo = Path(__file__).resolve().parents[3]
        bad = launch.optical_audit(repo)
        self.assertEqual(len(bad), 11)
        self.assertTrue(any(x.startswith("native-ice-contact:") for x in bad))

    def test_native_private_run_contract(self):
        with tempfile.TemporaryDirectory() as work:
            base = Path(work).resolve()
            home = base / "home"
            home.mkdir()
            parent = home / "private"
            parent.mkdir()
            root = base / "stage"
            outside = base / "outside"
            outside.mkdir()
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home)}
            good = parent / "new-run"
            self.assertEqual(launch.private_run_path(good, root, env), good)
            self.assertFalse(good.exists())
            with self.assertRaisesRegex(ValueError, "inside current user home"):
                launch.private_run_path(outside / "new-run", root, env)
            with self.assertRaisesRegex(ValueError, "parent must already exist"):
                launch.private_run_path(home / "missing" / "new-run", root, env)
            with self.assertRaisesRegex(ValueError, "absolute"):
                launch.private_run_path(Path("relative") / "run", root, env)
            good.mkdir()
            with self.assertRaisesRegex(ValueError, "must be absent"):
                launch.private_run_path(good, root, env)

    @unittest.skipUnless(os.name == "nt", "Windows native USERPROFILE contract")
    def test_real_external_e_drive_rejected(self):
        outside = Path(r"E:\lunar-cleaner-playtests")
        if not outside.is_dir():
            self.skipTest("E: playtest root not present")
        run = outside / "fleet-private-path-negative-test"
        with self.assertRaisesRegex(ValueError, "inside current user home"):
            launch.private_run_path(run, outside / "stage")
        self.assertFalse(run.exists())

    def test_wait_records_native_crash_without_ready_claim(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            home = root / "home"
            home.mkdir()
            run = home / "run"
            exe = root / "native.exe"
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home), "FOREST_ASSET_ROOT": str(root / "assets")}
            class FailedNative:
                pid = 123
                def wait(self):
                    return 101
            def fake_spawn(*args, **kwargs):
                kwargs["stdout"].write(b"native started\n")
                kwargs["stderr"].write(b"homebase panic\n")
                return FailedNative()
            with patch.object(launch.subprocess, "Popen", side_effect=fake_spawn):
                self.assertEqual(launch.launch_native(exe, run, env, wait=True), 101)
            self.assertIn(b"homebase panic", (run / "native-err.log").read_bytes())
            self.assertIn(b"native started", (run / "native.log").read_bytes())
            self.assertEqual(json.loads((run / "launch.json").read_text())["status"], "process_spawned_unverified")
            result = json.loads((run / "exit.json").read_text())
            self.assertEqual(result["exit_code"], 101)
            self.assertEqual(result["status"], "process_exited")
            self.assertFalse(result["window_ready_verified"])
            self.assertFalse(result["native_gameplay_proof"])

    def test_detach_never_fabricates_exit_or_window(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            home = root / "home"
            home.mkdir()
            run = home / "run"
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home), "FOREST_ASSET_ROOT": str(root / "assets")}
            with patch.object(launch.subprocess, "Popen") as popen:
                popen.return_value.pid = 456
                self.assertEqual(launch.launch_native(root / "native.exe", run, env, wait=False), 0)
                popen.return_value.wait.assert_not_called()
            self.assertFalse((run / "exit.json").exists())
            self.assertFalse(json.loads((run / "launch.json").read_text())["window_ready_verified"])

    def test_launch_cannot_start_on_bad_executable(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            repo = Path(__file__).resolve().parents[3]
            fake = root / "bad.exe"
            fake.write_bytes(b"not game")
            with patch.object(launch.subprocess, "Popen") as popen:
                # Git is separately verified so no subprocess mock accidentally
                # substitutes its actual result in this negative launch test.
                with patch.object(launch, "git", return_value=launch.REV.encode()):
                    result = launch.main(["--repo", str(repo), "--exe", str(fake),
                                          "--assets", str(root / "assets"), "--run-dir", str(root / "run"), "--launch"])
                self.assertEqual(result, 1)
                popen.assert_not_called()
            self.assertFalse((root / "run").exists())


if __name__ == "__main__":
    unittest.main()
