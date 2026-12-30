"""CPU contract for the native social tab, without staging a game or touching a save."""
import math
import re
import tomllib
import unittest
from pathlib import Path

import balancing
import forest_fieldbook_assets as book
import forest_preview_assets as preview


ROOT = Path(__file__).resolve().parents[1]


class WindowTests(unittest.TestCase):
    def setUp(self):
        with (ROOT / "assets/balancing.toml").open("rb") as stream:
            self.rules = tomllib.load(stream)

    def test_rounding_and_shortest_tick(self):
        self.rules["waldgesten"].update(winken_s=1 / 30, zeigen_s=1.001, jubel_s=600)
        ticks = balancing.waldgesten(self.rules)
        self.assertEqual((ticks["winken_s"], ticks["zeigen_s"], ticks["jubel_s"]), (1, 31, 18000))

    def test_all_limits_fail_with_their_key(self):
        for key in self.rules["waldgesten"]:
            for bad in (0, math.nan, True, 601, None):
                with self.subTest(key=key, bad=bad), self.assertRaisesRegex(ValueError, "waldgesten." + key):
                    balancing.waldgesten({**self.rules, "waldgesten": {**self.rules["waldgesten"], key: bad}})
        for key, bad in (("zeigen_s", .01), ("zielweite_m", 60.1), ("bewegung_m", .06), ("typo", 1)):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "waldgesten." + key):
                balancing.waldgesten({**self.rules, "waldgesten": {**self.rules["waldgesten"], key: bad}})
        with self.assertRaisesRegex(ValueError, "bewegung.interaktion_m"):
            balancing.waldgesten({**self.rules, "bewegung": {"interaktion_m": math.inf}})


class FieldbookTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.inventory = preview.blob_inventory(ROOT, "HEAD")

    def test_every_card_and_glove_is_an_original_in_the_player_package(self):
        source = (ROOT / "examples/support/forest_session_gestures/fieldbook.rs").read_text("utf-8")
        originals = set(re.findall(r'"((?:fonts|studio)/[^"]+\.(?:png|ttf))"', source))
        self.assertTrue(book.FIELDBOOK_COOP_ICONS <= {"assets/" + p for p in originals})
        originals.update("models/player/" + n + ".glb" for n in
                         ("host", "guest", "hand_l", "hand_r", "hand_l_gast", "hand_r_gast"))
        originals.update("audio/menu/" + n + ".wav" for n in ("focus", "activate", "back", "reject"))
        for path in originals:
            with self.subTest(path=path):
                key = "assets/" + path
                self.assertIn(key, self.inventory)
                self.assertTrue(preview.selected(key, fieldbook=True))
                self.assertEqual(preview.runtime_path(key), path)
                self.assertGreater((ROOT / key).stat().st_size, 0)
                if key in book.FIELDBOOK_COOP_ICONS:
                    self.assertFalse(preview.selected(key))
                    self.assertEqual((ROOT / key).read_bytes()[:8], b"\x89PNG\r\n\x1a\n")

    def test_manifest_and_missing_icons(self):
        files = {
            k: {"path": preview.runtime_path(k), "git_blob": self.inventory[k], "bytes": (ROOT / k).stat().st_size}
            for k in book.FIELDBOOK_ASSETS | book.FIELDBOOK_JETPACK_MODELS
        }
        manifest = {"files": files, "fieldbook_profile": book.FIELDBOOK_PROFILE}
        book.check_fieldbook_manifest(manifest, True)
        for key in book.FIELDBOOK_COOP_ICONS:
            with self.assertRaisesRegex(ValueError, "gesture icon"):
                book.check_fieldbook_manifest({**manifest, "files": {k: v for k, v in files.items() if k != key}}, True)
            with self.assertRaisesRegex(ValueError, "explicit --fieldbook"):
                book.check_fieldbook_manifest({"files": {key: files[key]}}, False)


if __name__ == "__main__":
    unittest.main()
