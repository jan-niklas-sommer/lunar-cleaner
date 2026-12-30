"""In-memory parser fixtures only. No rendered media or gameplay evidence."""
import json
import struct
import unittest
from unittest.mock import patch

import firesteel as fs


def sample(role="host"):
    host = role == "host"
    rows = ["CAMERA MARK clock=10 seed=42 radius=2000 keys=0 acts=0",
            f"DUO PROFILE role={role} clock=20 profile=V12 wallet=host_only",
            f"DUO PLAN role={role} clock=20 model=villages/haeuser/huette_fischer slot=3"]
    rows += [f"DUO TAKE role={role} clock={100 * n} cue={cue}" for n, cue in enumerate(fs.CUES, 1)]
    rows += [f"DUO START role={role} clock=900", "CAMERA SLATE 900", f"DUO END role={role} clock=1500"]
    for at, cue in [(800, "earned"), (1220, "doorway"), (1420, "window"), (1500, "final")]:
        early = at == 800
        wallet = (".40" if early else ".12") if host else "host_only"
        rows.append(f"DUO CHECK role={role} clock={at} cue={cue} world=0123456789abcdef "
                    f"mask={'a' * 16 if early else 'b' * 16} seq={2 if early else 3} "
                    f"area_m2={'.40' if early else '.42'} wallet={wallet} parka=true bearing_deg=12 gap_m=3 "
                    f"dir={'X' if host else 'Y'} peer={'Y' if host else 'X'}")
        if host and cue in fs.STILLS:
            rows.append(f"DUO RIG role=host clock={at} cue={cue} item=feuerstock mounted_with_gloves=true")
    if host:
        rows.extend([
            "DUO WORKBENCH clock=801 item=feuerstock cost=.30 balance=.40 area_m2=.40",
            "DUO REVIEW clock=830 item=feuerstock cost=.30 title_visible=true price_visible=true",
            "DUO ORDER clock=870 item=feuerstock catalog_visible=true",
            "DUO PURCHASE clock=890 item=feuerstock index=1 cost=.30 debit=.30 before=.40 balance=.10 "
            "area_m2=.40 source=2 owned=true selected=true",
            "CAMERA RECORD 60 15 true true false false 0 atem .0 .0 .01 false 0 0 0",
            "CAMERA RECORD 850 15 true true false false 2 atem .40 .40 .01 false 0 0 0",
            "CAMERA RECORD 1220 15 true true false false 3 feuerstock .42 .12 .31 false 0 0 0",
            "CAMERA RECORD 1420 15 true true false false 3 feuerstock .42 .12 .31 false 0 0 0",
            "BILL 150 1 0 Some(0) 0.21 0.21 0.21", "BILL 190 2 1 Some(0) 0.19 0.40 0.19",
            "BILL 930 3 0 Some(1) 0.02 0.42 0.02"])
    return rows


def examine(lines, frames=(850, 1220, 1420)):
    h = fs.side(lines, "host", frames)
    h["account"] = fs.account(h, frames)
    return h


class Workbench(unittest.TestCase):
    def test_archived_frame_digest_and_role(self):
        # Header sentinel only. Keep the fixture entirely in memory. Pixel
        # decoding and appearance are outside this ledger check.
        sentinel = b"\x89PNG\r\n\x1a\n" + bytes(8) + struct.pack(">II", 1920, 1080) + b"IEND\xaeB\x60\x82"
        numbers = range(840, 1430, 10)
        table = ("frame,bytes,sha256\n" +
                 "".join(f"{n},{len(sentinel)},{fs.sha(sentinel)}\n" for n in numbers)).encode()
        files = {}
        for role in ("host", "guest"):
            slug = "sample-" + role
            d = dict(MODE=role, HUD="off", DUO_FIRESTEEL="1", ON_SLATE="1", CONTINUE=0,
                     WIDTH=1920, HEIGHT=1080, FPS=30, FIRST=840, LAST=1420, EVERY=10)
            meta = json.dumps(dict(director=d, take=slug, internal=True, returncode=0, assets="wald", extra=[],
                                   profile=dict(FIELDBOOK_COMPACT_NETWORK=1, SESSION_NETWORK_SCOPE="local"),
                                   frames=len(numbers), request=dict(recipe=None), resumed=None,
                                   executable_sha256="1"*64, manifest_sha256="2"*64)).encode()
            index = dict(take=slug, images=len(numbers), source_sha256=fs.sha(meta),
                         frames_sha256=fs.sha(table), event_lines=len(sample(role)))
            files[slug] = {"take.json": meta, "index.json": json.dumps(index).encode(),
                           "frames.csv": table, "ereignisse.txt": "\n".join(sample(role)).encode(),
                           **{f"f-{n:07d}.png": sentinel for n in numbers}}

        def contents(path):
            return files[path.parent.name][path.name]

        with patch.object(fs.Path, "read_bytes", contents), patch.object(fs.Path, "is_file", return_value=True), \
                patch.object(fs.Path, "is_symlink", return_value=False):
            result = fs.check(fs.Path("."), "sample", 1220)
            self.assertEqual(result["requested_host_frame"], 1220)
            self.assertEqual(len(result["host"]["sampled_png_sha256"]), 3)
            files["sample-guest"]["f-0001220.png"] = sentinel + b"x"
            with self.assertRaises(fs.Missing):
                fs.check(fs.Path("."), "sample", 1220)

    def test_receipt_and_source_intersection(self):
        h = examine(sample())
        g = fs.side(sample("guest"), "guest", [1220, 1420])
        fs.paired(h, g)
        self.assertEqual(h["account"]["positive_breaths"], [1, 1])
        self.assertEqual(h["witnesses"], {"doorway": [1220], "window": [1420]})
        for result in (h, g):
            result.update(sources={}, events_sha256="")
        with patch.object(fs, "load", side_effect=[h, g]):
            with self.assertRaises(fs.Missing):
                fs.check(fs.Path("."), "sample", frame=1221)

    def test_absence_is_not_success(self):
        for prefix in ("DUO REVIEW ", "DUO ORDER ", "DUO PURCHASE ", "DUO RIG ", "CAMERA RECORD 60 ",
                       "CAMERA RECORD 1220 ", "BILL 190 ", "BILL 930 ", "DUO END "):
            with self.subTest(prefix=prefix), self.assertRaises(fs.Missing):
                examine([r for r in sample() if not r.startswith(prefix)])

    def test_unconfirmed_or_inconsistent(self):
        for before, after in (("price_visible=true", "price_visible=false"), ("catalog_visible=true", "catalog_visible=false"),
                              ("owned=true", "owned=false"), ("selected=true", "selected=false"),
                              ("debit=.30", "debit=.00"), (".31 false", ".30 false"),
                              ("parka=true", "parka=false"), ("gloves=true", "gloves=false"),
                              ("2 1 Some(0)", "2 0 Some(0)"), ("3 0 Some(1)", "3 0 Some(0)"),
                              ("0.42 0.02", "0.40 0.02"), ("keys=0", "keys=5")):
            with self.subTest(before=before), self.assertRaises(fs.Missing):
                examine([r.replace(before, after) for r in sample()])

    def test_missing_frame(self):
        for skip in (850, 1220, 1420):
            with self.subTest(skip=skip), self.assertRaises(fs.Missing):
                examine(sample(), {850, 1220, 1420} - {skip})

    def test_guest_must_match(self):
        swapped = [r.replace("peer=X", "peer=Z") if "cue=doorway" in r else r for r in sample("guest")]
        with self.assertRaises(fs.Missing):
            fs.paired(examine(sample()), fs.side(swapped, "guest", [1220, 1420]))
        for before, after in (("dir=Y", "dir=X"), ("b" * 16, "c" * 16), ("slot=3", "slot=4")):
            with self.subTest(before=before), self.assertRaises(fs.Missing):
                g = fs.side([r.replace(before, after) for r in sample("guest")], "guest", [1220, 1420])
                fs.paired(examine(sample()), g)


if __name__ == "__main__":
    unittest.main()
