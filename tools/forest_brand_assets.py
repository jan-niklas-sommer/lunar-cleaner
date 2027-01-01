"""Exact A Little Warmer presentation payload from a selected Git revision.

New assets are opt-in only via the tracked runtime manifest. Editable SVG,
proof/contact sheets, generated sources and notices never enter the runtime
asset namespace. An older revision without branding keeps its old inventory.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import PurePosixPath
import re

BRAND_ROOT = "assets/ui/alw/"
BRAND_MANIFEST = BRAND_ROOT + "runtime-manifest.json"
BRAND_NOTICE = BRAND_ROOT + "README.md"
BRAND_ART_NOTICE = "art/branding/README.md"
APPROVED_LOGO = "art/branding/a-little-warmer-logo-v1.png"
RUNTIME_LOGO = BRAND_ROOT + "foundation/logo.png"
BRAND_PROFILE = "a-little-warmer-ui-v1"
LOGO_SHA256 = "98961e90a50e9abee935fec6d460af6ab25a229bf1c4061336bf3a71164d51a3"
LOGO_BYTES = 1909668
MAX_MANIFEST = 512 * 1024
PATH = re.compile(r"assets/ui/alw/(?:foundation|menu|hud|shop|map_settings|icons/raster)/[a-z0-9][a-z0-9_-]*\.png\Z")

# Existing original model portraits are reused by the wide equipment shop while
# each new illustrated icon is individually approved. Explicit (not a glob):
# no other catalogue assets, proof files or old icon bank are staged.
BRAND_CATALOG_PORTRAITS = frozenset(
    f"assets/ui/catalog/{name}.png"
    for name in (
        "atem", "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
        "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
        "grosser_flammenwerfer", "lava_gun", "lavawerfer", "plasmapistole",
        "plasmagewehr", "plasmawerfer", "jetpack",
    )
)

# Additional ALW display fonts and cursor images are explicit, not broad
# directory patterns. Historical manifests remain valid without these assets.
BRAND_FONT_LICENSES = {
    "assets/fonts/Fraunces-Bold.ttf": "assets/fonts/Fraunces-License.txt",
    "assets/fonts/Nunito-Bold.ttf": "assets/fonts/Nunito-License.txt",
}
BRAND_CURSOR_PATHS = frozenset(
    f"assets/ui/alw/cursor/flame-{size}.png" for size in (32, 48, 64)
)
BRAND_ICON_ALIASES = BRAND_ROOT + "icons/approved-aliases.txt"
BRAND_ICON_RASTERS = BRAND_ROOT + "icons/raster/"
BRAND_ICON_MASTERS = BRAND_ROOT + "icons/masters/"
ICON_ID = re.compile(r"[a-z0-9][a-z0-9_-]*\Z")
ICON_SIZES = (64, 96, 128, 192, 512)


def approved_icon_rows(inventory, read_source):
    """Only explicit reviewed aliases may mint packageable icon rasters."""
    if BRAND_ICON_ALIASES not in inventory:
        return set()
    data = read_source(BRAND_ICON_ALIASES)
    if len(data) > 65536:
        raise ValueError("Oversized individual icon approval list")
    aliases = {}
    for raw in data.decode("utf-8-sig").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("=")
        if len(parts) != 2:
            raise ValueError(f"Invalid individual icon approval: {line}")
        alias, canonical = (p.strip() for p in parts)
        if not ICON_ID.fullmatch(alias) or not ICON_ID.fullmatch(canonical) or alias in aliases:
            raise ValueError(f"Invalid or duplicate individual icon approval: {line}")
        aliases[alias] = canonical
    masters = {BRAND_ICON_MASTERS + name + ".png" for name in aliases.values()}
    if not masters <= inventory.keys():
        raise ValueError("Missing original master for individually approved icon")
    return {f"{BRAND_ICON_RASTERS}{name}-{size}.png" for name in aliases.values() for size in ICON_SIZES}



def unique_object(items):
    out = {}
    for key, value in items:
        if key in out:
            raise ValueError(f"Duplicate branding manifest key: {key}")
        out[key] = value
    return out


def load_brand_manifest(inventory, read_source):
    """Return exact per-path records or empty legacy closure. read_source returns bytes."""
    if BRAND_MANIFEST not in inventory:
        if any(path.startswith(BRAND_ROOT) for path in inventory):
            raise ValueError("A Little Warmer presentation is present without exact runtime manifest")
        return {}, None
    if not {BRAND_NOTICE, BRAND_ART_NOTICE, APPROVED_LOGO, RUNTIME_LOGO} <= inventory.keys():
        raise ValueError("Incomplete A Little Warmer art, logo or notice source closure")
    raw = read_source(BRAND_MANIFEST)
    if len(raw) > MAX_MANIFEST:
        raise ValueError("Oversized branding runtime manifest")
    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object)
    if not isinstance(data, dict) or set(data) != {"profile", "files"} or data["profile"] != BRAND_PROFILE:
        raise ValueError("Invalid branded runtime profile")
    rows = data["files"]
    if not isinstance(rows, dict) or not 1 <= len(rows) <= 1024:
        raise ValueError("Invalid branded runtime file count")
    for path, row in rows.items():
        if (not PATH.fullmatch(path) and path not in BRAND_CATALOG_PORTRAITS and path not in BRAND_FONT_LICENSES and path not in BRAND_CURSOR_PATHS) or not isinstance(row, dict) or set(row) != {"git_blob", "sha256", "bytes"}:
            raise ValueError(f"Unsafe or invalid branded runtime record: {path}")
        if (not re.fullmatch(r"[0-9a-f]{40}", str(row["git_blob"])) or inventory.get(path) != row["git_blob"]
                or not re.fullmatch(r"[0-9a-f]{64}", str(row["sha256"])) or type(row["bytes"]) is not int
                or not 0 < row["bytes"] <= 16 * 1024 * 1024):
            raise ValueError(f"Missing or altered branded runtime source: {path}")
    resolved_icons = approved_icon_rows(inventory, read_source)
    actual_icons = {path for path in rows if path.startswith(BRAND_ICON_RASTERS)}
    if actual_icons != resolved_icons:
        raise ValueError("Packaged icons differ from exact individually approved aliases")
    for font, notice in BRAND_FONT_LICENSES.items():
        if font in rows and notice not in inventory:
            raise ValueError(f"Missing original branded font notice: {notice}")
    logo = rows.get(RUNTIME_LOGO)
    if (logo is None or logo["git_blob"] != inventory[APPROVED_LOGO] or logo["sha256"] != LOGO_SHA256
            or logo["bytes"] != LOGO_BYTES):
        raise ValueError("Runtime A Little Warmer logo differs from approved original")
    return rows, hashlib.sha256(raw).hexdigest()


def verify_brand_bytes(path, data, row):
    signature = b"\x00\x01\x00\x00" if path in BRAND_FONT_LICENSES else b"\x89PNG\r\n\x1a\n"
    if not data.startswith(signature) or len(data) != row["bytes"] or hashlib.sha256(data).hexdigest() != row["sha256"]:
        raise ValueError(f"Branded runtime asset bytes differ from selected manifest: {path}")


def check_brand_manifest(report, rows, digest):
    expected = {path: {"path": path[len("assets/"):], **row} for path, row in rows.items()}
    actual = {path: row for path, row in report.get("files", {}).items() if path.startswith(BRAND_ROOT) or path in rows}
    if actual != expected or report.get("branding_profile") != (BRAND_PROFILE if rows else None) or report.get("branding_manifest_sha256") != digest:
        raise ValueError("Staged A Little Warmer runtime closure differs from selected immutable inventory")


def check_brand_namespace(out, rows):
    """Reject stale, unlisted, indirect files even if absent from prior manifest."""
    wanted = {p[len("assets/"):] for p in rows if p.startswith(BRAND_ROOT)}
    root = out / "ui" / "alw"
    actual = set()
    if root.exists() or root.is_symlink():
        for path in (root, *root.rglob("*")):
            if path.is_symlink() or getattr(path.lstat(), "st_file_attributes", 0) & 0x400:
                raise ValueError(f"Indirect branding asset: {path}")
            if path.is_file():
                actual.add(path.relative_to(out).as_posix())
    if actual != wanted:
        raise ValueError(f"Missing or competing branding runtime files: {sorted(actual ^ wanted)[:10]}")
