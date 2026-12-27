"""Structural extraction tests. No invented measurements or game claim."""
import unittest
from extract import BEGIN, END, block, validate


class ExtractChecks(unittest.TestCase):
    def test_exact_marked_payload_and_windows_newlines(self):
        raw = f"test output\r\n{BEGIN}\r\nschema_version = 1\r\n{END}\r\nsummary\r\n"
        self.assertEqual(block(raw.encode("utf-8")), "schema_version = 1\n")
        self.assertEqual(block(raw.encode("utf-16")), "schema_version = 1\n")

    def test_duplicate_truncated_and_unmarked_are_rejected(self):
        for raw in (f"{BEGIN}\nfoo\n{END}\n{BEGIN}\nbar\n{END}\n", f"{BEGIN}\nfoo\n", "foo"):
            with self.assertRaises(ValueError):
                block(raw.encode())

    def test_no_fake_measurement_can_be_accepted(self):
        with self.assertRaises(ValueError):
            validate('schema_version=1\nmodel_assets=[]\nmissing_variants=[]\n[metadata]\nseed_decimal="42"\n', allow_partial=True)
        with self.assertRaises(ValueError):
            validate('schema_version=1\nmodel_assets=[{asset_path="bad.glb"}]\nmissing_variants=[]\n[metadata]\nseed_decimal="42"\n')


if __name__ == "__main__":
    unittest.main()
