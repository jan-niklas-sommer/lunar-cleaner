"""Read-only real-Git regression for the branded preview inventory.

Set FOREST_BRAND_INVENTORY_REV to an exact branded candidate to repeat its
closure proof. No asset stage, build, native render, or worktree mutation.
"""
import itertools
import os
from pathlib import Path
import unittest
from unittest.mock import patch

import forest_preview_assets as preview
from forest_brand_assets import (
    BRAND_CATALOG_PORTRAITS, BRAND_FONT_LICENSES, BRAND_MANIFEST,
    load_brand_manifest, verify_brand_bytes,
)
from forest_evening_package_check import git_tree
from forest_release_asset_contract import selected_inventory


class PreviewBrandInventoryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.repo = Path(__file__).resolve().parent.parent
        cls.commit, cls.full_tree = git_tree(
            cls.repo, os.environ.get("FOREST_BRAND_INVENTORY_REV", "HEAD")
        )
        cls.inventory = preview.blob_inventory(cls.repo, cls.commit)

    def test_exact_brand_manifest_closes_with_actual_git_blob_inventory(self):
        self.assertIn(BRAND_MANIFEST, self.full_tree, "Use a real branded candidate revision")
        def read(path):
            return preview.run_git(self.repo, "show", f"{self.commit}:{path}")

        rows, digest = load_brand_manifest(self.inventory, read)
        self.assertTrue(BRAND_CATALOG_PORTRAITS & rows.keys(), "Exercise the actual catalog pathspec")
        self.assertIsNotNone(digest)
        self.assertEqual(rows, load_brand_manifest(self.full_tree, read)[0])
        with preview.GitBlobs(self.repo) as blobs:
            for path, row in rows.items():
                self.assertEqual(self.inventory[path], self.full_tree[path], path)
                self.assertEqual(self.inventory[path], row["git_blob"], path)
                verify_brand_bytes(path, blobs.read(row["git_blob"]), row)
        for font, notice in BRAND_FONT_LICENSES.items():
            if font in rows:
                self.assertEqual(self.inventory[notice], self.full_tree[notice])
        self.assertTrue(rows.keys() <= selected_inventory(self.full_tree, False, brand_paths=rows))

    def test_extra_inventory_paths_do_not_widen_historical_selection(self):
        # Remove only the new explicit occurrences from the previous selector's
        # pathspec. Jetpack already has a separate original fieldbook entry.
        previous_roots = list(preview.EXTRA_ROOTS)
        for path in BRAND_CATALOG_PORTRAITS:
            previous_roots.remove(path)
        with patch.object(preview, "EXTRA_ROOTS", tuple(previous_roots)):
            previous = preview.blob_inventory(self.repo, self.commit)
        self.assertTrue(previous.keys() <= self.inventory.keys())
        self.assertTrue(self.inventory.keys() - previous.keys() <= BRAND_CATALOG_PORTRAITS)
        self.assertFalse(any(path.startswith("assets/ui/catalog/") and path not in BRAND_CATALOG_PORTRAITS
                             for path in self.inventory.keys() - previous.keys()))
        for fieldbook, weather, gas_generator in itertools.product((False, True), repeat=3):
            def selected(inventory):
                return {path for path in inventory if preview.selected(
                    path, fieldbook=fieldbook, weather=weather, gas_generator=gas_generator
                )}
            # Without the tracked manifest, no new payload becomes eligible.
            self.assertEqual(selected(self.inventory), selected(previous))


if __name__ == "__main__":
    unittest.main()
