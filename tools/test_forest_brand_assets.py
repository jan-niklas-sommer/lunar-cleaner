"""Lightweight contract tests; no game build or rendering."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from forest_brand_assets import (
    BRAND_MANIFEST, BRAND_NOTICE, BRAND_ART_NOTICE, BRAND_PROFILE, BRAND_ROOT,
    APPROVED_LOGO, RUNTIME_LOGO, LOGO_SHA256, LOGO_BYTES, load_brand_manifest,
    check_brand_manifest, check_brand_namespace, verify_brand_bytes, BRAND_CATALOG_PORTRAITS, BRAND_FONT_LICENSES, BRAND_CURSOR_PATHS, BRAND_ICON_ALIASES, BRAND_ICON_RASTERS, BRAND_ICON_MASTERS,
)


class BrandAssetsTests(unittest.TestCase):
    def fixture(self):
        blob = "a" * 40
        tree = {BRAND_MANIFEST: "b"*40, BRAND_NOTICE: "c"*40,
                BRAND_ART_NOTICE: "d"*40, APPROVED_LOGO: blob, RUNTIME_LOGO: blob}
        rows = {RUNTIME_LOGO: {"git_blob": blob, "sha256": LOGO_SHA256, "bytes": LOGO_BYTES}}
        return tree, rows

    def read(self, rows):
        raw = json.dumps({"profile": BRAND_PROFILE, "files": rows}).encode()
        return lambda _: raw

    def test_legacy_and_manifest_required(self):
        self.assertEqual(load_brand_manifest({APPROVED_LOGO: "a"*40}, lambda _: None), ({}, None))
        with self.assertRaises(ValueError):
            load_brand_manifest({RUNTIME_LOGO: "a"*40}, lambda _: None)

    def test_exact_approved_logo(self):
        tree, rows = self.fixture()
        result, digest = load_brand_manifest(tree, self.read(rows))
        self.assertEqual(result, rows)
        self.assertEqual(len(digest), 64)
        tree[APPROVED_LOGO] = "e" * 40
        with self.assertRaises(ValueError):
            load_brand_manifest(tree, self.read(rows))

    def test_unsafe_path_and_digest(self):
        tree, rows = self.fixture()
        unsafe = BRAND_ROOT + "foundation/proof/contact.png"
        tree[unsafe] = "e"*40; rows[unsafe] = {"git_blob": tree[unsafe], "sha256": "e"*64, "bytes": 8}
        with self.assertRaises(ValueError):
            load_brand_manifest(tree, self.read(rows))
        del rows[unsafe]; path = BRAND_ROOT + "icons/raster/tool-64.png"
        tree[path] = "e"*40; rows[path] = {"git_blob": "f"*40, "sha256": "e"*64, "bytes": 8}
        with self.assertRaises(ValueError):
            load_brand_manifest(tree, self.read(rows))

    def test_exact_runtime_inventory_and_stale_file(self):
        tree, rows = self.fixture()
        _, digest = load_brand_manifest(tree, self.read(rows))
        report = {"branding_profile": BRAND_PROFILE, "branding_manifest_sha256": digest,
                  "files": {p: {"path":p[len("assets/"):], **r} for p,r in rows.items()}}
        check_brand_manifest(report, rows, digest)
        report["files"][BRAND_ROOT + "foundation/stale.png"] = {"path": "ui/alw/foundation/stale.png"}
        with self.assertRaises(ValueError):
            check_brand_manifest(report, rows, digest)
        with tempfile.TemporaryDirectory() as td:
            out = Path(td); path = out / RUNTIME_LOGO[len("assets/"):]; path.parent.mkdir(parents=True); path.write_bytes(b"png")
            check_brand_namespace(out, rows)
            (path.parent / "stale.png").write_bytes(b"stale")
            with self.assertRaises(ValueError):
                check_brand_namespace(out, rows)

    def test_existing_portrait_path_and_legacy_closure(self):
        tree, rows = self.fixture()
        portrait = "assets/ui/catalog/feuerzeug.png"
        self.assertIn(portrait, BRAND_CATALOG_PORTRAITS)
        rows[portrait] = {"git_blob": "e"*40, "sha256": "f"*64, "bytes": 12}
        tree[portrait] = "e"*40
        _, digest = load_brand_manifest(tree, self.read(rows))
        report = {"branding_profile": BRAND_PROFILE, "branding_manifest_sha256": digest,
                  "files": {p: {"path":p[len("assets/"):], **r} for p,r in rows.items()}}
        check_brand_manifest(report, rows, digest)
        del report["files"][portrait]
        with self.assertRaises(ValueError):
            check_brand_manifest(report, rows, digest)
        self.assertEqual(load_brand_manifest({portrait: "e"*40}, lambda _: None), ({}, None))
        with tempfile.TemporaryDirectory() as td:
            out=Path(td)
            logo=out/RUNTIME_LOGO[len("assets/"):]
            logo.parent.mkdir(parents=True)
            logo.write_bytes(b"fixture")
            check_brand_namespace(out, rows)
        rows["assets/ui/catalog/unapproved.png"]=rows[portrait]
        tree["assets/ui/catalog/unapproved.png"]="e"*40
        with self.assertRaises(ValueError):
            load_brand_manifest(tree, self.read(rows))

    def test_optional_exact_fonts_and_cursor(self):
        tree, rows = self.fixture()
        font = "assets/fonts/Fraunces-Bold.ttf"
        data = b"\x00\x01\x00\x00" + b"fixture"
        rows[font] = {"git_blob":"e"*40, "sha256":hashlib.sha256(data).hexdigest(), "bytes":len(data)}
        tree[font]="e"*40
        with self.assertRaises(ValueError):
            load_brand_manifest(tree, self.read(rows))
        tree[BRAND_FONT_LICENSES[font]]="f"*40
        load_brand_manifest(tree, self.read(rows))
        verify_brand_bytes(font,data,rows[font])
        with self.assertRaises(ValueError):
            verify_brand_bytes("asset.png",data,rows[font])
        cursor="assets/ui/alw/cursor/flame-32.png"
        self.assertIn(cursor, BRAND_CURSOR_PATHS)
        rows[cursor]={"git_blob":"a"*40,"sha256":"b"*64,"bytes":8}
        tree[cursor]="a"*40
        load_brand_manifest(tree,self.read(rows))
        cursor_other="assets/ui/alw/cursor/arbitrary.png"
        rows[cursor_other]=rows[cursor];tree[cursor_other]="a"*40
        with self.assertRaises(ValueError):
            load_brand_manifest(tree,self.read(rows))

    def test_exact_individually_approved_icon_inventory_only(self):
        tree, rows = self.fixture()
        tree[BRAND_ICON_ALIASES] = "b"*40
        master = BRAND_ICON_MASTERS + "feuerzeug.png"
        tree[master] = "f"*40
        for size in (64, 96, 128, 192, 512):
            path = f"{BRAND_ICON_RASTERS}feuerzeug-{size}.png"
            rows[path]={"git_blob": "e"*40, "sha256":"d"*64,"bytes":42}
            tree[path]="e"*40
        def read(path):
            return b"# actual review\nfeuerzeug=feuerzeug\n" if path == BRAND_ICON_ALIASES else self.read(rows)(path)
        load_brand_manifest(tree,read)
        # Rejected extra graphics cannot slip into the runtime manifest.
        unapproved=BRAND_ICON_RASTERS+"bulk-64.png"
        rows[unapproved]=rows[f"{BRAND_ICON_RASTERS}feuerzeug-64.png"]
        tree[unapproved]="e"*40
        with self.assertRaises(ValueError):
            load_brand_manifest(tree,read)
        del rows[unapproved]
        # An approved alias must provide all three actual raster sizes.
        del rows[f"{BRAND_ICON_RASTERS}feuerzeug-192.png"]
        with self.assertRaises(ValueError):
            load_brand_manifest(tree,read)

    def test_image_hash_and_header(self):
        data = b"\x89PNG\r\n\x1a\n" + b"fixture"
        row = {"sha256": hashlib.sha256(data).hexdigest(), "bytes":len(data)}
        verify_brand_bytes("fixture.png", data, row)
        with self.assertRaises(ValueError):
            verify_brand_bytes("fixture.png", data+b"no", row)

if __name__ == "__main__":
    unittest.main()
