"""Read-only E247 native evidence checker (does not start Bevy or a GPU).

python tools/forest_e247_probe.py --proof <native-proof-directory> [--json]
python tools/forest_e247_probe.py --self-test

Validates the specific E247 Atem reference and native machine-readable proof
contract. PNG integrity and log evidence are mechanical checks, NOT a visual
quality review, performance measurement, or final ticket acceptance.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import struct
import tempfile
import unittest
import zlib
from decimal import Decimal, InvalidOperation
from pathlib import Path


# Fixed reference EXPECTATIONS from the E247 acceptance gate and current normal
# reference progression (not parameters used by the game or a balancing owner).
BUDGET = Decimal("0.01")
BUDGET_TOLERANCE = Decimal("0.0001")  # 1% shortfall allowed, never overspend
MAX_REPEAT = Decimal("0.00015")
REACH = Decimal("0.5")
RADIUS = Decimal(str(math.sqrt(float(BUDGET) / math.pi)))
RADIUS_TOLERANCE = Decimal("0.00015")  # 0.15 mm, proof prints six decimals
FIRESTOCK_PRICE = Decimal("0.30")
TWO_LOG_UNITS = Decimal("0.000002")
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
SYNTHETIC = "SYNTHETIC_E247_TEST_FIXTURE"
SCREENS = (
    "01-breath-before.png",
    "02-breath-after.png",
    "03-shop-purchased.png",
    "04-cabin-exterior.png",
    "05-cabin-interior.png",
)
MARKERS = (
    "FOREST_PREVIEW_START",
    "FOREST_PREVIEW_WORLD_READY",
    "E247_BREATH_PROOF",
    "E247_BREATH_REPEAT",
    "E247_NORM_PROGRESSION",
    "FOREST_SHOP_ACTION",
    "E247_NATIVE_SHOP_PROOF",
    "E247_NATIVE_CABIN_ROUTE",
    "E247_NATIVE_CABIN_ENTERED",
    "FOREST_PROOF_COMPLETE",
)
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
FIELD = re.compile(r"(?<!\w)([A-Za-z][A-Za-z0-9_]*)=([^\s]+)")
LOG_ERROR = re.compile(r"(?<![A-Za-z0-9_])ERROR(?![A-Za-z0-9_])")
OTHER_FAILURE = re.compile(
    r"\bpanicked at\b|\bAssetLoaderError\b|\bPath not found\b|"
    r"^\s*(?:fatal(?: error)?|error)\s*:|\bGPUValidationError\b|"
    r"\bValidation Error\b|\bwgpu error\b|\bpanic in\b",
    re.IGNORECASE,
)


class ProofError(ValueError):
    """The evidence is missing, malformed, contradictory or outside a gate."""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ProofError(message)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_file(root: Path, name: str) -> bytes:
    path = root / name
    require(path.is_file(), f"Missing proof file: {name}")
    try:
        return path.read_bytes()
    except OSError as exc:
        raise ProofError(f"Cannot read proof file {name}: {exc}") from exc


def log_lines(data: bytes) -> list[str]:
    return [ANSI.sub("", line) for line in data.decode("utf-8-sig", "replace").splitlines()]


def read_markers(lines: list[str]) -> dict[str, tuple[int, str]]:
    """Each proof phase must occur exactly once and in the expected order."""
    rows: dict[str, tuple[int, str]] = {}
    for index, line in enumerate(lines):
        stripped = line.strip()
        marker = stripped.split(maxsplit=1)[0] if stripped else ""
        if marker in MARKERS:
            require(marker not in rows, f"Duplicate native marker: {marker}")
            rows[marker] = (index, stripped)
    missing = [marker for marker in MARKERS if marker not in rows]
    require(not missing, f"Missing native markers: {', '.join(missing)}")
    order = [rows[marker][0] for marker in MARKERS]
    require(order == sorted(order), "Native proof phases are out of sequence")
    return rows


def fields(line: str) -> dict[str, str]:
    pairs = FIELD.findall(line)
    out: dict[str, str] = {}
    for key, value in pairs:
        require(key not in out, f"Duplicate field {key}: {line}")
        out[key] = value
    return out


def value(row: dict[str, str], key: str) -> str:
    require(key in row, f"Missing field {key}: {row}")
    return row[key]


def number(row: dict[str, str], key: str) -> Decimal:
    raw = value(row, key)
    try:
        result = Decimal(raw)
    except InvalidOperation as exc:
        raise ProofError(f"Invalid number {key}={raw}") from exc
    require(result.is_finite(), f"Non-finite number {key}={raw}")
    return result


def integer(row: dict[str, str], key: str) -> int:
    result = number(row, key)
    require(result == result.to_integral_value(), f"Expected integer {key}={result}")
    # Restrict before int conversion (logs should never contain unbounded counts).
    require(0 <= result <= 100_000_000, f"Invalid count {key}={result}")
    return int(result)


def route_vec(line: str, name: str) -> tuple[Decimal, Decimal]:
    match = re.search(rf"\b{name}=Vec2\(\s*([^,()]+),\s*([^,()]+)\)", line)
    require(match is not None, f"Missing coordinate {name}: {line}")
    assert match is not None
    return tuple(number({"coord": raw.strip()}, "coord") for raw in match.groups())


def png_info(data: bytes, name: str) -> dict[str, object]:
    """Check full PNG container CRCs and exact non-interlaced image payload."""
    require(data.startswith(PNG_SIGNATURE), f"Invalid PNG signature: {name}")
    pos = len(PNG_SIGNATURE)
    header = None
    idat = []
    end = False
    closed_idat = False
    palette = False
    while pos < len(data):
        require(pos + 12 <= len(data), f"Truncated PNG chunk: {name}")
        length, tag = struct.unpack_from(">I4s", data, pos)
        finish = pos + 12 + length
        require(finish <= len(data), f"Truncated PNG {tag!r}: {name}")
        payload = data[pos + 8 : pos + 8 + length]
        crc = struct.unpack_from(">I", data, pos + 8 + length)[0]
        require(zlib.crc32(tag + payload) & 0xFFFFFFFF == crc, f"PNG CRC failed: {name} {tag!r}")
        if header is None:
            require(tag == b"IHDR" and length == 13, f"Missing first PNG IHDR: {name}")
            header = struct.unpack(">IIBBBBB", payload)
        elif tag == b"IHDR":
            raise ProofError(f"Duplicate PNG IHDR: {name}")
        elif tag == b"PLTE":
            require(not idat and 0 < length <= 768 and length % 3 == 0,
                    f"Malformed PNG palette: {name}")
            palette = True
        elif tag == b"IDAT":
            require(not closed_idat, f"Noncontiguous PNG image data: {name}")
            idat.append(payload)
        elif tag == b"IEND":
            require(length == 0 and bool(idat) and finish == len(data), f"Invalid PNG IEND: {name}")
            end = True
            break
        elif idat:
            closed_idat = True
        pos = finish
    require(header is not None and end and bool(idat), f"Incomplete PNG: {name}")
    assert header is not None
    width, height, depth, colour, compression, filtering, interlace = header
    require(320 <= width <= 8192 and 200 <= height <= 8192 and width * height <= 33_554_432,
            f"Unexpected proof screenshot dimensions: {name} {width}x{height}")
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    depths = {0: (1, 2, 4, 8, 16), 2: (8, 16), 3: (1, 2, 4, 8), 4: (8, 16), 6: (8, 16)}
    require(colour in channels and depth in depths[colour], f"Invalid PNG pixel format: {name}")
    require(colour != 3 or palette, f"Missing indexed PNG palette: {name}")
    require(compression == filtering == interlace == 0, f"Unexpected native PNG encoding: {name}")
    stride = 1 + (width * channels[colour] * depth + 7) // 8
    expected = stride * height
    try:
        decoder = zlib.decompressobj()
        pixels = decoder.decompress(b"".join(idat), expected + 1)
    except zlib.error as exc:
        raise ProofError(f"Invalid PNG compressed image: {name}: {exc}") from exc
    require(len(pixels) == expected and decoder.eof and
            not decoder.unused_data and not decoder.unconsumed_tail,
            f"Incorrect PNG image data size: {name}")
    require(all(pixels[i] <= 4 for i in range(0, expected, stride)),
            f"Invalid PNG row filter: {name}")
    return {
        "path": name,
        "width": width,
        "height": height,
        "bytes": len(data),
        "sha256": digest(data),
    }


def validate(proof: Path, *, allow_synthetic: bool = False) -> dict[str, object]:
    """Return deterministic mechanical evidence, fail closed on missing gates."""
    require(proof.is_dir(), f"Proof directory not found: {proof}")
    stdout = read_file(proof, "stdout.log")
    stderr = read_file(proof, "stderr.log")
    out_lines, err_lines = log_lines(stdout), log_lines(stderr)
    synthetic = any(SYNTHETIC in line for line in out_lines + err_lines)
    require(not synthetic or allow_synthetic, "Synthetic fixture is not native evidence")
    failures = [line for line in out_lines + err_lines
                if LOG_ERROR.search(line) or OTHER_FAILURE.search(line)]
    require(not failures, f"Native log reports a failure: {failures[0] if failures else ''}")

    rows = read_markers(out_lines)
    parsed = {marker: fields(line) for marker, (_, line) in rows.items()}
    require(value(parsed["FOREST_PREVIEW_START"], "immutable_earth") == "true",
            "Preview start did not declare immutable earth")
    breath = parsed["E247_BREATH_PROOF"]
    budget, changed = number(breath, "budget_m2"), number(breath, "changed_m2")
    radius, reach = number(breath, "radius_m"), number(breath, "reach_m")
    require(budget == BUDGET, f"Wrong E247 breath reference budget: {budget}")
    require(BUDGET - BUDGET_TOLERANCE <= changed <= BUDGET,
            f"Atem changed area {changed} m2 outside [{BUDGET - BUDGET_TOLERANCE}, {BUDGET}]")
    require(abs(radius - RADIUS) <= RADIUS_TOLERANCE, f"Wrong Atem radius: {radius} m")
    require(0 < reach <= REACH, f"Wrong Atem reach: {reach} m")
    require(value(breath, "unchanged_earth") == "true", "Breath changed earth relief")
    repeat = number(parsed["E247_BREATH_REPEAT"], "new_area")
    require(0 <= repeat <= MAX_REPEAT, f"Repeated breath credited too much area: {repeat} m2")

    progress = parsed["E247_NORM_PROGRESSION"]
    pulses = integer(progress, "pulses")
    area, balance = number(progress, "area"), number(progress, "balance")
    require(pulses >= 2, "Normal progression did not earn area from repeated pulses")
    require((BUDGET - BUDGET_TOLERANCE) * pulses <= area <= BUDGET * pulses + repeat + TWO_LOG_UNITS,
            f"Normal earning does not match the nonoverlapping proof pulses: {area} m2 / {pulses}")
    require(area > changed and abs(balance - area) <= TWO_LOG_UNITS,
            f"Normal progression balance was not earned from the thaw ledger: {balance} / {area}")
    require(balance >= FIRESTOCK_PRICE, "Normal progression could not afford the Feuerstock")

    action = parsed["FOREST_SHOP_ACTION"]
    shop = parsed["E247_NATIVE_SHOP_PROOF"]
    index, selected = integer(action, "index"), integer(action, "selected")
    shop_balance = number(shop, "balance")
    require(index > 0 and index == selected and value(action, "action") == "Buy"
            and value(action, "owned") == "true", f"Native shop action did not buy/select a new tool: {action}")
    require(value(shop, "owned") == "feuerstock" and value(shop, "selected") == "feuerstock",
            f"Native proof did not own and select the Feuerstock: {shop}")
    require(shop_balance >= 0 and abs(balance - shop_balance - FIRESTOCK_PRICE) <= TWO_LOG_UNITS,
            f"Feuerstock debit does not match the reference price: {balance} -> {shop_balance}")
    require(abs(number(action, "balance") - shop_balance) <= Decimal("0.005001"),
            "Native action balance and precise shop proof disagree")

    route = parsed["E247_NATIVE_CABIN_ROUTE"]
    entered = parsed["E247_NATIVE_CABIN_ENTERED"]
    steps = integer(route, "steps")
    walked = integer(entered, "steps")
    outside = route_vec(rows["E247_NATIVE_CABIN_ROUTE"][1], "outside")
    inside = route_vec(rows["E247_NATIVE_CABIN_ROUTE"][1], "inside")
    require(steps >= 2 and walked == steps - 1 and value(entered, "verified") == "true",
            f"Native route was not fully walked and verified: {walked}/{steps}")
    require(math.hypot(*(float(a - b) for a, b in zip(outside, inside))) > 0.1,
            "Cabin route has no meaningful outside-to-inside displacement")

    complete = parsed["FOREST_PROOF_COMPLETE"]
    final_area, final_balance = number(complete, "area"), number(complete, "balance")
    revision = integer(complete, "revision")
    require(abs(final_area - area) <= TWO_LOG_UNITS and abs(final_balance - shop_balance) <= TWO_LOG_UNITS,
            "Completion disagrees with earned area or purchased balance")
    require(revision >= pulses, f"Thaw revision counter is incomplete: {revision}/{pulses}")

    screenshots = []
    for name in SCREENS:
        save_lines = [line for line in err_lines + out_lines
                      if "Screenshot saved to " in line and line.rstrip().endswith(name)]
        require(len(save_lines) == 1, f"Missing or duplicate native screenshot save marker: {name}")
        screenshots.append(png_info(read_file(proof, name), name))
    require(len({(item["width"], item["height"]) for item in screenshots}) == 1,
            "Native screenshots have inconsistent viewport dimensions")
    require(len({item["sha256"] for item in screenshots}) == len(screenshots),
            "Native screenshot phases include identical files")

    # Stringify Decimal values without binary floating-point or timestamp
    # noise. All paths are relative to the supplied proof directory.
    return {
        "status": "pass",
        "scope": "synthetic self-test only" if synthetic else "supplied native log and PNG integrity",
        "visual_acceptance": False,
        "breath": {
            "budget_m2": str(budget), "changed_m2": str(changed), "radius_m": str(radius),
            "reach_m": str(reach), "unchanged_earth": True, "repeat_new_area_m2": str(repeat),
        },
        "progression": {"pulses": pulses, "area_m2": str(area), "balance": str(balance)},
        "shop": {"index": index, "owned": "feuerstock", "selected": "feuerstock",
                 "price": str(FIRESTOCK_PRICE), "balance": str(shop_balance)},
        "cabin": {"route_points": steps, "walked_steps": walked,
                  "outside_xz": list(map(str, outside)), "inside_xz": list(map(str, inside)),
                  "verified": True},
        "complete": {"area_m2": str(final_area), "balance": str(final_balance), "revision": revision},
        "logs": [
            {"path": "stdout.log", "bytes": len(stdout), "sha256": digest(stdout)},
            {"path": "stderr.log", "bytes": len(stderr), "sha256": digest(stderr)},
        ],
        "screenshots": screenshots,
    }


def synthetic_png(colour: int) -> bytes:
    """Small valid synthetic test image; never used to generate native proof."""
    width, height = 320, 200
    def chunk(tag: bytes, payload: bytes) -> bytes:
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", zlib.crc32(tag + payload))
    rows = (b"\x00" + bytes([colour, 120, 45, 255]) * width) * height
    return PNG_SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(
        b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def synthetic_fixture(root: Path) -> None:
    """Explicitly marked synthetic evidence for unit tests, not a playthrough."""
    lines = [
        SYNTHETIC,
        "FOREST_PREVIEW_START seed=42 immutable_earth=true",
        "FOREST_PREVIEW_WORLD_READY",
        "E247_BREATH_PROOF budget_m2=0.010000 changed_m2=0.009977 radius_m=0.056419 reach_m=0.3810 unchanged_earth=true",
        "E247_BREATH_REPEAT new_area=0.00000000",
        "E247_NORM_PROGRESSION pulses=34 area=0.339190 balance=0.339190",
        "FOREST_SHOP_ACTION index=1 action=Buy owned=true selected=1 balance=0.04",
        "E247_NATIVE_SHOP_PROOF owned=feuerstock selected=feuerstock balance=0.039190",
        "E247_NATIVE_CABIN_ROUTE steps=28 outside=Vec2(-4.62, -42.45) inside=Vec2(-8.65, -42.95)",
        "E247_NATIVE_CABIN_ENTERED steps=27 verified=true",
        "FOREST_PROOF_COMPLETE area=0.339190 balance=0.039190 revision=34",
    ]
    (root / "stdout.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (root / "stderr.log").write_text(
        "\n".join(["INFO local diagnostic tangential_error_m=0.0"] +
                  [f"INFO Screenshot saved to SYNTHETIC/{name}" for name in SCREENS]) + "\n",
        encoding="utf-8",
    )
    for i, name in enumerate(SCREENS):
        (root / name).write_bytes(synthetic_png(i + 10))


class ProbeSelfTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory(prefix="SYNTHETIC-E247-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        synthetic_fixture(self.root)

    def verify(self) -> dict[str, object]:
        return validate(self.root, allow_synthetic=True)

    def replace_log(self, old: str, new: str) -> None:
        path = self.root / "stdout.log"
        text = path.read_text(encoding="utf-8")
        self.assertIn(old, text)
        path.write_text(text.replace(old, new, 1), encoding="utf-8")

    def test_valid_synthetic_and_non_error_metric(self) -> None:
        result = self.verify()
        self.assertEqual(result["status"], "pass")
        self.assertEqual(result["scope"], "synthetic self-test only")
        self.assertFalse(result["visual_acceptance"])
        self.assertEqual(len(result["screenshots"]), 5)
        self.assertEqual(result, self.verify())

    def test_synthetic_rejected_as_native(self) -> None:
        with self.assertRaisesRegex(ProofError, "Synthetic"):
            validate(self.root)

    def test_over_budget(self) -> None:
        self.replace_log("changed_m2=0.009977", "changed_m2=0.010001")
        with self.assertRaisesRegex(ProofError, "outside"):
            self.verify()

    def test_under_budget_and_repeat_duplicate(self) -> None:
        self.replace_log("changed_m2=0.009977", "changed_m2=0.009899")
        with self.assertRaisesRegex(ProofError, "outside"):
            self.verify()
        synthetic_fixture(self.root)
        self.replace_log("new_area=0.00000000", "new_area=0.00015001")
        with self.assertRaisesRegex(ProofError, "Repeated"):
            self.verify()

    def test_actual_log_error(self) -> None:
        path = self.root / "stderr.log"
        path.write_text(path.read_text(encoding="utf-8") + "\nERROR bevy_asset: missing texture\n",
                        encoding="utf-8")
        with self.assertRaisesRegex(ProofError, "reports a failure"):
            self.verify()

    def test_false_shop_and_incomplete_route(self) -> None:
        self.replace_log("action=Buy", "action=Select")
        with self.assertRaisesRegex(ProofError, "did not buy"):
            self.verify()
        synthetic_fixture(self.root)
        self.replace_log("steps=27 verified=true", "steps=12 verified=true")
        with self.assertRaisesRegex(ProofError, "not fully walked"):
            self.verify()

    def test_missing_and_corrupt_png(self) -> None:
        path = self.root / SCREENS[0]
        path.unlink()
        with self.assertRaisesRegex(ProofError, "Missing proof file"):
            self.verify()
        path.write_bytes(b"not a PNG")
        with self.assertRaisesRegex(ProofError, "Invalid PNG signature"):
            self.verify()
        data = bytearray(synthetic_png(99))
        data[29] ^= 0x01  # IHDR CRC
        path.write_bytes(data)
        with self.assertRaisesRegex(ProofError, "PNG CRC"):
            self.verify()

    def test_identical_snapshots_and_missing_completion(self) -> None:
        (self.root / SCREENS[1]).write_bytes((self.root / SCREENS[0]).read_bytes())
        with self.assertRaisesRegex(ProofError, "identical"):
            self.verify()
        synthetic_fixture(self.root)
        self.replace_log("FOREST_PROOF_COMPLETE", "FOREST_PROOF_PENDING")
        with self.assertRaisesRegex(ProofError, "Missing native markers"):
            self.verify()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--proof", type=Path, help="directory with real native log files and five PNGs")
    source.add_argument("--self-test", action="store_true", help="run explicitly synthetic unit tests")
    parser.add_argument("--json", action="store_true", help="print deterministic detailed JSON")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(ProbeSelfTests)
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    try:
        report = validate(args.proof)
    except ProofError as exc:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(exc)}, sort_keys=True))
        else:
            print(f"E247_PROBE_FAIL {exc}")
        return 1
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print("E247_PROBE_PASS mechanical checks only; visual acceptance pending")
        print(f"Atem: {report['breath']['changed_m2']} m2; repeated: {report['breath']['repeat_new_area_m2']} m2")
        print(f"Normal progression: {report['progression']['pulses']} pulses; Feuerstock bought; "
              f"cabin route {report['cabin']['walked_steps']} verified steps")
        for item in report["screenshots"]:
            print(f"{item['path']} {item['width']}x{item['height']} sha256={item['sha256']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
