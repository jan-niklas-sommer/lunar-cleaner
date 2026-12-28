"""Regression tests for honest feature-complete versus release acceptance."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import tickets

class AcceptanceTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        (self.root / "tickets").mkdir()
        self.mock = patch.object(tickets, "ROOT", self.root)
        self.mock.start()
        self.addCleanup(self.mock.stop)
        self.addCleanup(self.directory.cleanup)

    def card(self, key, status, deps="-", extra=""):
        (self.root / "tickets" / f"{key}.md").write_text(
            f"# {key} {chr(183)} Test\n- **Status** {status}\n- **Braucht** {deps}\n"
            f"- **Dateien** `{key}.rs`\n{extra}", encoding="utf-8")

    def deferred(self, key="E01", deps="-"):
        self.card(key, "abnahmebereit", deps,
                  "- **Sammelabnahme** E238\n- **Featurebeleg** verified local proof\n"
                  "- **Restnachweis** real two-PC comparison\n")

    def test_feature_releases_implementation_not_formal_acceptance(self):
        self.deferred()
        self.card("E02", "offen", "E01")
        self.card("E238", "offen")
        _, needs, states = tickets.load()
        self.assertIn(states["E01"], tickets.FEATURE_COMPLETE)
        self.assertNotEqual(states["E01"], "erledigt")
        self.assertEqual(needs["E238"], ["E01"])
        self.assertEqual(states["E238"], "offen")
        self.assertFalse([d for d in needs["E02"] if states[d] not in tickets.FEATURE_COMPLETE])

    def test_no_deferred_without_evidence(self):
        self.card("E01", "abnahmebereit", extra="- **Sammelabnahme** E238\n")
        self.card("E238", "offen")
        with self.assertRaises(SystemExit):
            tickets.load()

    def test_cannot_close_collection_early(self):
        self.deferred()
        self.card("E238", "erledigt")
        with self.assertRaises(SystemExit):
            tickets.load()

    def test_unimplemented_predecessor_remains_blocker(self):
        self.card("E01", "offen")
        self.card("E02", "offen", "E01")
        self.card("E238", "offen")
        _, needs, states = tickets.load()
        self.assertEqual([d for d in needs["E02"] if states[d] not in tickets.FEATURE_COMPLETE], ["E01"])

    def test_final_atomic_close(self):
        self.card("E01", "erledigt", extra="- **Sammelabnahme** E238\n- **Restnachweis** now verified\n")
        self.card("E238", "erledigt")
        _, _, states = tickets.load()
        self.assertTrue(all(s == "erledigt" for s in states.values()))

    def test_wald_collection_is_distinct_from_legacy(self):
        self.deferred()
        self.card("E238", "offen")
        self.card("E241", "erledigt")
        self.card("E250", "offen", "E241")
        self.card("E251", "abnahmebereit", "E241",
                  "- **Sammelabnahme** E250\n- **Featurebeleg** new local proof\n- **Restnachweis** real joint trial\n")
        _, needs, states = tickets.load()
        self.assertEqual(needs["E238"], ["E01"])
        self.assertEqual(needs["E250"], ["E241", "E251"])
        self.assertEqual(tickets.dependency_scope("E250", needs), {"E241","E250","E251"})

    def test_wald_cannot_depend_on_archived_ticket(self):
        self.card("E01", "erledigt")
        self.card("E241", "offen", "E01")
        with self.assertRaises(SystemExit):
            tickets.load()

    def test_archived_file_does_not_block_active_owner(self):
        self.card("E01", "offen")
        self.card("E241", "offen")
        p = self.root / "tickets/E241.md"
        p.write_text(p.read_text(encoding="utf-8").replace("E241.rs","E01.rs"), encoding="utf-8")
        tickets.load()
        self.card("E242", "offen")
        p = self.root / "tickets/E242.md"
        p.write_text(p.read_text(encoding="utf-8").replace("E242.rs","E01.rs"), encoding="utf-8")
        with self.assertRaises(SystemExit):
            tickets.load()

    def cli(self, *args):
        import io
        from contextlib import redirect_stdout
        self.card("E01", "offen")
        self.card("E241", "offen")
        self.card("E250", "offen", "E241")
        buf = io.StringIO()
        with patch.object(tickets.sys, "argv", ["tickets.py", *args]), patch.object(tickets,"active_worktrees",return_value=set()), redirect_stdout(buf):
            tickets.main()
        return buf.getvalue()

    def test_default_and_all_are_active_only(self):
        msg=self.cli()
        self.assertIn("Ziel E250",msg)
        self.assertIn("E241",msg)
        self.assertNotIn("E01",msg)
        msg=self.cli("--alle")
        self.assertIn("E250",msg)
        self.assertNotIn("E01",msg)

    def test_historical_target_and_single_lookup(self):
        msg=self.cli("--historisch")
        self.assertIn("KEINE ZUTEILUNG",msg)
        self.assertIn("E01",msg)
        self.assertNotIn("E241",msg)
        self.assertNotIn("bereit",msg)
        self.assertIn("HISTORISCH",self.cli("--ziel","E01"))
        self.assertIn("HISTORISCH",self.cli("E01"))
        self.assertIn("bereit",self.cli("E241"))

    def test_new_abnahmebereit_cannot_use_legacy_collection(self):
        self.card("E238","offen")
        self.card("E250","offen")
        self.deferred("E241")
        with self.assertRaises(SystemExit):
            tickets.load()

if __name__ == "__main__":
    unittest.main()
