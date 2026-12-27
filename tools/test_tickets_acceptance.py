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

if __name__ == "__main__":
    unittest.main()
