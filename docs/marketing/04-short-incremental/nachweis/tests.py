"""Regression checks against frozen E313 receipts. No writes or game process."""
from argparse import ArgumentParser
from decimal import Decimal as D
from pathlib import Path
import unittest

from pruefen import (BASE, PURCHASE_END, VILLAGE, VILLAGE_CAMERA, Invalid, Ledger,
                     examine, fields, read, saved_targets, source_link, village_setup)


class ReceiptTests(unittest.TestCase):
    def samples(self, slug):
        folder = ROOT / "raw" / slug
        lines = (folder / "ereignisse.txt").read_text(encoding="utf-8").splitlines()
        return lines, read(folder / "take.json")

    def first(self, old, new, label):
        lines, meta = self.samples("eisern02")
        text = "\n".join(lines)
        self.assertIn(old, text)
        with self.assertRaisesRegex(Invalid, label):
            examine(text.replace(old, new, 1).splitlines(), meta["director"], Ledger())

    def test_complete_ordered_history(self):
        state = Ledger()
        previous = checksum = None
        for slug in BASE+("eisern15", "eisern16"):
            lines, meta = self.samples(slug)
            checksum = source_link(meta, previous, checksum)
            examine(lines, meta["director"], state)
            previous = slug
        self.assertEqual((state.tool, state.sequence, state.ticks), (7, 7828, 8776))
        self.assertEqual(state.area, D("842.0783731671"))
        self.assertEqual(state.credited, D("842.0783731669"))
        self.assertEqual(state.paid, D("838.71"))
        self.assertEqual(state.balance, D("3.3783731671"))
        self.assertEqual(state.sim, D("1429.533333"))

    def test_wallet_series(self):
        def step(goal, *crossings):
            return dict(target=goal, crossings=[dict(goal=v) for v in crossings])

        first = step(1503, 1503)
        middle = step(3003, 3003)
        last = step(3603, 3603)
        for series in ([], [first], [first, middle], [first, middle, last],
                       [first, step(3603, 3003, 3603)]):
            self.assertEqual(saved_targets(series), tuple(r["target"] for r in series))

    def test_crossed_balance_requires_receipt(self):
        first = dict(target=1503, crossings=[dict(goal=1503)])
        second = dict(target=3603, crossings=[dict(goal=3603)])
        with self.assertRaisesRegex(Invalid, "missing or repeated"):
            saved_targets([first, second])
        with self.assertRaisesRegex(Invalid, "sequence"):
            saved_targets([second])
        with self.assertRaisesRegex(Invalid, "sequence"):
            saved_targets([first, first])

    def test_receipt_at_first_wallet_threshold(self):
        state = Ledger()
        for slug in BASE+("eisern15", "eisern16", "eisern17"):
            lines, meta = self.samples(slug)
            row = examine(lines, meta["director"], state)
        self.assertEqual(saved_targets([row]), (1503,))
        entry, = row["crossings"]
        self.assertEqual((entry["sequence"], entry["clock"]), (10828, 5335))
        self.assertEqual(entry["before"], D("1502.8776027439"))
        self.assertEqual(entry["after"], D("1503.3776024727"))
        self.assertEqual(state.balance, D("1503.8776024341"))
        self.assertEqual(len(row["details"]), 3001)
        self.assertEqual(state.ticks, 14141)
        self.assertEqual(state.sim, D("2488.866666"))

    def test_village_continues_the_tool_purchase(self):
        state = Ledger()
        previous = checksum = None
        village = []
        for slug in BASE + PURCHASE_END + tuple(VILLAGE):
            lines, meta = self.samples(slug)
            checksum = source_link(meta, previous, checksum)
            old_balance = state.balance
            row = examine(lines, meta["director"], state)
            previous = slug
            if slug in VILLAGE:
                village.append(row)
                self.assertEqual(row["capture_ticks"], VILLAGE[slug][1])
                self.assertEqual(len(row["details"]), row["count"])
                self.assertEqual(row["details"][0][-2], old_balance)
                self.assertEqual(row["details"][-1][-1], row["balance"])
                self.assertEqual(row["balance"] - old_balance, row["gain"])
                self.assertEqual((row["target"], row["purchase"], row["crossings"]), (0, None, []))
        self.assertEqual(sum(r["count"] for r in village), 1088)
        self.assertEqual(sum(r["gain"] for r in village), D("541.6860065600"))
        self.assertEqual((state.tool, state.sequence, state.ticks), (7, 8916, 11776))
        self.assertEqual(state.area, D("1383.7643797271"))
        self.assertEqual(state.credited, D("1383.7643797267"))
        self.assertEqual(state.balance, D("545.0643797271"))
        self.assertEqual(state.paid, D("838.71"))
        self.assertEqual(state.sim, D("2015.866666"))

    def test_different_branch_source(self):
        _, wallet = self.samples("eisern17")
        _, village = self.samples("angerdorf01")
        self.assertEqual(village["source_sha256"], wallet["source_sha256"])
        self.assertNotEqual(village["checkpoint_sha256"], wallet["checkpoint_sha256"])
        with self.assertRaisesRegex(Invalid, "save chain"):
            source_link(village, "eisern17", wallet["checkpoint_sha256"])

    def test_village_camera_must_match(self):
        lines, meta = self.samples("angerdorf01b")
        marker = fields(lines[0])
        village_setup("angerdorf01b", meta, marker, VILLAGE_CAMERA)
        with self.assertRaisesRegex(Invalid, "frame of reference"):
            village_setup("angerdorf01b", meta, marker, "0"*64)
        with self.assertRaisesRegex(Invalid, "recipe"):
            village_setup("angerdorf01c", meta, marker, VILLAGE_CAMERA)

    def test_village_hold_settings(self):
        lines, meta = self.samples("angerdorf03b")
        meta["director"]["APPROACH"] = 440
        with self.assertRaisesRegex(Invalid, "capture settings"):
            village_setup("angerdorf03b", meta, fields(lines[0]), VILLAGE_CAMERA)

    def test_missing_receipt(self):
        lines, meta = self.samples("eisern02")
        del lines[1]
        with self.assertRaisesRegex(Invalid, "receipt sequence"):
            examine(lines, meta["director"], Ledger())

    def test_duplicate_receipt(self):
        lines, meta = self.samples("eisern02")
        lines.insert(2, lines[1])
        with self.assertRaisesRegex(Invalid, "receipt sequence"):
            examine(lines, meta["director"], Ledger())

    def test_wrong_tool(self):
        self.first("Some(0)", "Some(1)", "receipt sequence or tool")

    def test_wrong_credit(self):
        self.first("0.0099769662\n", "0.0099769862\n", "credit")

    def test_wrong_total(self):
        self.first("0.0199524618", "0.0199524628", "balance increase|cumulative area")

    def test_wrong_price(self):
        self.first("paid=0.30000000", "paid=0.31000000", "purchase price")

    def test_area_changed_during_purchase(self):
        self.first("area_after=0.31923355", "area_after=0.32923355", "area after purchase")

    def test_debit_not_booked(self):
        self.first("spent=0.31000000", "spent=0.01000000", "purchase debit")

    def test_inventory_flag_missing(self):
        self.first("selected=true", "selected=false", "owned and selected")

    def test_world_time_error(self):
        self.first("sim=39.875000", "sim=39.975000", "world seconds")

    def test_world_tick_error(self):
        self.first("frame=319", "frame=320", "world ticks")

    def test_stale_checkpoint(self):
        _, old = self.samples("eisern13")
        _, current = self.samples("eisern14b")
        current["checkpoint_sha256"] = current["source_sha256"]
        with self.assertRaisesRegex(Invalid, "unchanged"):
            source_link(current, "eisern13", old["checkpoint_sha256"])

    def test_wrong_source_checkpoint(self):
        _, old = self.samples("eisern12")
        _, current = self.samples("eisern14b")
        with self.assertRaisesRegex(Invalid, "save chain"):
            source_link(current, "eisern13", old["checkpoint_sha256"])


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("archive", type=Path, help="Frozen 02-capture directory")
    ROOT = cli.parse_args().archive
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReceiptTests)
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    raise SystemExit(0 if result.wasSuccessful() else 1)
