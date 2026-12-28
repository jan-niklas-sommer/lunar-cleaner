"""Read-only mechanical verifier for the E244 native spherical world proof.

python tools/forest_global_probe.py --proof <native-proof-directory> [--json]
python tools/forest_global_probe.py --gameplay <directory> --exit-code 0 [--json]
python tools/forest_global_probe.py --self-test

Checks actual supplied runtime markers, camera displacement, local residency,
and screenshot container/pixel integrity. It neither launches the game nor
certifies subjective visuals, independent native process exit, GPU performance,
E247 or E244 final acceptance. The gameplay mode requires the actual exit code
from the external launcher and explicitly records its provenance. Reference
expectations match the current E244/E247 proof configurations, not final quality
settings.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import stat
import struct
import tempfile
import unittest
import zlib
from decimal import Decimal, InvalidOperation
from pathlib import Path, PurePosixPath

RADIUS_M = 2000.0
MIN_WALK_M = Decimal("5")
MAX_WALK_M = Decimal("200")
ARC_TOLERANCE_M = 0.005  # marker prints 0.001 m; direct great-circle proof
MIN_ACTIVE = 21
MAX_RESIDENT = 240  # StreamingSettings::default in this native proof
MAX_VILLAGES = 24
MAX_STRUCTURES_PER_VILLAGE = 16
MAX_LOCAL_VEGETATION = 500
MAX_LOCAL_SOURCE_CELLS = 512  # conservative for the 280 m local decor patch
MAX_LOCAL_ROADS = 1024
MAX_LOG_BYTES = 16 * 1024 * 1024
MAX_PNG_BYTES = 64 * 1024 * 1024
MAX_PIXEL_COUNT = 8_388_608
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
SYNTHETIC = "SYNTHETIC_E244_GLOBAL_TEST_FIXTURE"
SCREENS = ("01-world-village.png", "02-world-road.png")
GAMEPLAY_SCREENS = ("01-frozen-globe.png", "02-before-breath.png", "03-first-thaw.png", "04-walk-thaw-buy.png")
GAMEPLAY_MARKERS = ("E247_GLOBE_BREATH_RECEIPT", "E247_GLOBE_FIRST", "E247_GLOBE_DUPLICATE", "E247_GLOBE_PLAY")
# Actual E247 proof uses held standard Atem (0.01 m² / 1 s) until right
# before the first normal Feuerstock purchase; start €0.01 is spent on Atem.
BREATH_BUDGET_M2 = Decimal("0.01")
BREATH_MIN_M2 = Decimal("0.0099")
BREATH_REACH_M = Decimal("0.50")
REACH_TOL_M = Decimal("0.000000100")
FEUERSTOCK_PRICE = Decimal("0.30")
PRINTED_AREA_TOL = Decimal("0.000000001")
GAMEPLAY_MIN_DISTANCE = Decimal("0.400")  # actual > 0.4, prints 3 decimals
GAMEPLAY_MAX_DISTANCE = Decimal("200")   # crouch 1.5 m/s, 110 s proof timeout
GAMEPLAY_MAX_RECEIPTS = 110
MARKERS = ("E244_NATIVE_DECOR", "E244_GLOBAL_NATIVE_START", "E244_GLOBAL_NATIVE_WALK")
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
LOG_ERROR = re.compile(r"(?<![A-Za-z0-9_])(?:ERROR|FATAL)(?![A-Za-z0-9_])")
OTHER_FAILURE = re.compile(
    r"\bpanicked at\b|\bpanic(?:\s+in\b|:)|\bAssetLoaderError\b|\bShaderError\b|"
    r"\bGPUValidationError\b|\bValidation Error\b|\bwgpu error\b|"
    r"\bdevice lost\b|\bunhandled exception\b|\bstack backtrace\b|"
    r"^\s*(?:fatal(?: error)?|error)\s*[:\[]|"
    r"\b(?:asset|shader|texture|gltf|glb|material|image|pipeline|file|path)\b"
    r"[^\r\n]{0,180}\b(?:not found|missing|failed|failure|invalid|error)\b|"
    r"\b(?:failed|unable|could not)\s+(?:to\s+)?(?:load|read|compile|decode|create)"
    r"[^\r\n]{0,180}\b(?:asset|shader|texture|gltf|glb|material|image|pipeline)\b",
    re.IGNORECASE,
)
N = r"[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?"
I = r"[0-9]{1,8}"
V = rf"DVec3\(\s*({N})\s*,\s*({N})\s*,\s*({N})\s*\)"
DECOR_RE = re.compile(
    rf"E244_NATIVE_DECOR villages=({I}) homes_and_outbuildings=({I}) "
    rf"vegetation=({I}) roads=({I}) source_cells=({I})"
)
START_RE = re.compile(rf"E244_GLOBAL_NATIVE_START active=({I}) buildings=({I}) camera_dir={V}")
WALK_RE = re.compile(rf"E244_GLOBAL_NATIVE_WALK distance_m=({N}) active=({I}) staged=({I}) camera_dir={V}")
D9 = r"[0-9]{1,6}\.[0-9]{9}"  # Rust {:.9} fields, bounded before Decimal
D3 = r"[0-9]{1,6}\.[0-9]{3}"  # Rust {:.3} distance
GAMEPLAY_BREATH_RE = re.compile(
    rf"E247_GLOBE_BREATH_RECEIPT newly_thawed_m2=({D9}) budget_m2=({D9}) distance_m=({D9})"
)
GAMEPLAY_DUPLICATE_RE = re.compile(
    rf"E247_GLOBE_DUPLICATE area_before=({D9}) area_after=({D9}) zero_receipts=({I}) "
    r"new_area=0 ledger_unchanged=true"
)
GAMEPLAY_FIRST_RE = re.compile(
    rf"E247_GLOBE_FIRST area=({D9}) receipts=({I}) refined_triangles=({I})"
)
GAMEPLAY_PLAY_RE = re.compile(
    rf"E247_GLOBE_PLAY area=({D9}) cash=({D9}) tool=([a-z0-9_]+) distance=({D3}) "
    rf"receipts=({I}) snow_chunks=({I}) earth_unchanged=true"
)


class ProofError(ValueError):
    """Missing, malformed, contradictory, interrupted or out-of-gate evidence."""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ProofError(message)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def file_stamp(path: Path) -> tuple[int, int, int]:
    info = path.stat()
    require(stat.S_ISREG(info.st_mode), f"Proof file is not a regular file: {path.name}")
    return info.st_size, info.st_mtime_ns, info.st_ino


def read_file(root: Path, name: str, limit: int, stamps: dict[str, tuple[int, int, int]]) -> bytes:
    path = root / name
    require(path.is_file() and not path.is_symlink(), f"Missing or nonregular proof file: {name}")
    require(path.resolve().parent == root.resolve(), f"Proof file escapes directory: {name}")
    before = file_stamp(path)
    require(0 < before[0] <= limit, f"Unexpected proof file size: {name} ({before[0]})")
    with path.open("rb") as reader:
        data = reader.read(limit + 1)
    after = file_stamp(path)
    require(before == after and len(data) == before[0], f"Proof file still changing: {name}")
    stamps[name] = before
    return data


def log_lines(data: bytes, name: str) -> list[str]:
    try:
        text = data.decode("utf-8-sig", "strict")
    except UnicodeError as exc:
        raise ProofError(f"Native log is not valid UTF-8: {name}") from exc
    require("\0" not in text, f"NUL in native log: {name}")
    return [ANSI.sub("", s) for s in text.splitlines()]


def read_camera(raw: tuple[str, str, str]) -> tuple[float, float, float]:
    try:
        direction = tuple(float(v) for v in raw)
    except ValueError as exc:
        raise ProofError("Malformed native camera vector") from exc
    require(all(math.isfinite(v) for v in direction), "Nonfinite native camera direction")
    require(abs(math.hypot(*direction) - 1.0) <= 1e-8, f"Camera direction is not unit length: {direction}")
    return direction


def spherical_displacement(a: tuple[float, float, float], b: tuple[float, float, float]) -> float:
    cross = (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
    dot = sum(x*y for x,y in zip(a,b))
    return RADIUS_M * math.atan2(math.hypot(*cross), dot)


def native_rows(lines: list[str], err: list[str]) -> tuple[dict, list[dict], dict]:
    """START/WALK strictly once; DECOR can legitimately refresh while walking."""
    starts = []
    walks = []
    decors = []
    require(not any(line.strip().startswith(MARKERS) for line in err),
            "Native proof marker unexpectedly present in stderr")
    for idx, raw in enumerate(lines):
        line = raw.strip()
        marker = line.split(maxsplit=1)[0] if line else ""
        if any(m in line for m in MARKERS):
            require(marker in MARKERS,f"Malformed native marker prefix: {line}")
        if marker == MARKERS[0]:
            m = DECOR_RE.fullmatch(line)
            require(m is not None, f"Malformed E244_NATIVE_DECOR: {line}")
            village, homes, vegetation, roads, source = map(int, m.groups())
            require(0 <= village <= MAX_VILLAGES and 0 <= homes <= village * MAX_STRUCTURES_PER_VILLAGE,
                    "Decoration has impossible/unbounded settlement count")
            require((village == 0) == (homes == 0), "Decoration settlement/building counts disagree")
            require(0 <= vegetation <= MAX_LOCAL_VEGETATION and 0 <= roads <= MAX_LOCAL_ROADS
                    and 1 <= source <= MAX_LOCAL_SOURCE_CELLS, "Decoration exceeds local presentation budget")
            decors.append({"line": idx, "villages": village, "homes_and_outbuildings": homes,
                           "vegetation": vegetation, "roads": roads, "source_cells": source})
        elif marker == MARKERS[1]:
            m = START_RE.fullmatch(line)
            require(m is not None, f"Malformed E244_GLOBAL_NATIVE_START: {line}")
            active, homes = map(int, m.groups()[:2])
            require(MIN_ACTIVE <= active <= MAX_RESIDENT, "Start active chunks outside native residency gate")
            require(homes > 0, "Start has no native village buildings")
            starts.append({"line": idx, "active": active, "buildings": homes,
                           "camera_dir": read_camera(m.groups()[2:])})
        elif marker == MARKERS[2]:
            m = WALK_RE.fullmatch(line)
            require(m is not None, f"Malformed E244_GLOBAL_NATIVE_WALK: {line}")
            try:
                distance = Decimal(m.group(1))
            except InvalidOperation as exc:
                raise ProofError("Malformed native walk distance") from exc
            active, staged = map(int, m.groups()[1:3])
            require(distance.is_finite() and MIN_WALK_M < distance <= MAX_WALK_M,
                    f"Native walk outside expected actual-movement range: {distance}")
            require(MIN_ACTIVE <= active <= MAX_RESIDENT and 0 <= staged <= MAX_RESIDENT,
                    "Walk active or staged chunks outside local residency gate")
            walks.append({"line": idx, "distance_m": str(distance), "active": active,
                          "staged": staged, "camera_dir": read_camera(m.groups()[3:])})
    require(len(starts) == 1, "Missing or duplicate E244_GLOBAL_NATIVE_START marker")
    require(len(walks) == 1, "Missing or duplicate E244_GLOBAL_NATIVE_WALK marker")
    require(bool(decors), "Missing E244_NATIVE_DECOR marker")
    start, walk = starts[0], walks[0]
    require(start["line"] < walk["line"], "Native START/WALK phases out of order")
    before = [d for d in decors if d["line"] < start["line"]]
    require(bool(before), "No native decor before village capture")
    start_decor = before[-1]
    require(start_decor["villages"] > 0 and start_decor["homes_and_outbuildings"] == start["buildings"]
            and start_decor["vegetation"] > 0 and start_decor["roads"] > 0,
            "Initial capture does not prove a populated, road-linked native settlement")
    at_walk = [d for d in decors if d["line"] <= walk["line"]][-1]
    require(at_walk["roads"] > 0,"Native road capture has no roads in the latest reported local decor")
    arc = spherical_displacement(start["camera_dir"], walk["camera_dir"])
    distance = float(Decimal(walk["distance_m"]))
    require(arc > float(MIN_WALK_M), "Camera did not meaningfully displace on the sphere")
    require(abs(arc-distance) <= ARC_TOLERANCE_M,
            f"Reported straight native walk and spherical displacement disagree: {distance:.3f} versus {arc:.6f} m")
    walk["independent_spherical_displacement_m"] = round(arc, 9)
    walk["distance_disagreement_m"] = round(abs(arc-distance), 9)
    return start, decors, walk


def native_runtime_markers(out_lines: list[str], err_lines: list[str],
                           screens: tuple[str, ...] = SCREENS) -> dict[str, object]:
    """Bevy runtime/adapter/window/save log witnesses, not a GPU benchmark."""
    all_lines = out_lines + err_lines
    adapters = [line for line in all_lines if "bevy_render::renderer: AdapterInfo" in line]
    require(len(adapters) == 1, "Missing or duplicate native Bevy renderer adapter marker")
    adapter = adapters[0]
    adapter_name = re.search(r'\bname:\s*"([^"]+)"', adapter)
    backend = re.search(r"\bbackend:\s*([A-Za-z0-9_]+)", adapter)
    device = re.search(r"\bdevice_type:\s*([A-Za-z0-9_]+)", adapter)
    require(adapter_name is not None and backend is not None and device is not None,
            "Malformed native Bevy renderer adapter marker")
    require(device.group(1) in ("DiscreteGpu", "IntegratedGpu"), "Native proof lacks hardware GPU adapter marker")
    windows = [line for line in all_lines if "bevy_winit::system: Creating new window" in line
               and "Waldplanet" in line and "E244" in line]
    require(len(windows) == 1, "Missing or duplicate native E244 game window marker")

    save_rows = []
    for stream_name, lines in (("stdout", out_lines), ("stderr", err_lines)):
        for idx, line in enumerate(lines):
            if "Screenshot saved to " not in line:
                continue
            path = line.split("Screenshot saved to ", 1)[1].strip().strip('"')
            normalized = PurePosixPath(path.replace("\\", "/"))
            if normalized.name in screens:
                save_rows.append((stream_name, idx, normalized))
    for name in screens:
        require(sum(p.name == name for _, _, p in save_rows) == 1,
                f"Missing or duplicate native screenshot save marker: {name}")
    require(len(save_rows) == len(screens), "Unexpected native screenshot save markers")
    ordered = [next(r for r in save_rows if r[2].name == name) for name in screens]
    require(all(a[0] == b[0] and a[1] < b[1] for a,b in zip(ordered,ordered[1:])),
            "Native screenshot saves out of sequence")
    require(len({r[2].parent for r in ordered}) == 1,
            "Native screenshot saves point to different proof directories")
    return {"adapter_name": adapter_name.group(1),
            "backend": backend.group(1), "device_type": device.group(1), "native_window_marker": True,
            "screenshot_save_markers": list(screens)}


def paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p-a), abs(p-b), abs(p-c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def png_info(data: bytes, name: str) -> dict[str, object]:
    """Full native truecolour PNG integrity + decoded pixel digest.

    No optional imaging packages and no file writes. Full CRC and bounded
    zlib decode; actual scanline reconstruction defeats different metadata or
    compression/filter choices masquerading as distinct screenshot pixels.
    """
    require(data.startswith(PNG_SIGNATURE), f"Invalid PNG signature: {name}")
    pos = len(PNG_SIGNATURE)
    header = None
    idat: list[bytes] = []
    got_palette = False
    closed_idat = False
    ended = False
    while pos < len(data):
        require(pos + 12 <= len(data), f"Truncated PNG chunk: {name}")
        length, tag = struct.unpack_from(">I4s", data, pos)
        finish = pos + 12 + length
        require(finish <= len(data), f"Truncated PNG {tag!r}: {name}")
        require(all(65 <= c <= 90 or 97 <= c <= 122 for c in tag) and 65 <= tag[2] <= 90,
                f"Invalid PNG chunk type: {name} {tag!r}")
        payload = data[pos+8:pos+8+length]
        crc = struct.unpack_from(">I", data, pos+8+length)[0]
        require(zlib.crc32(tag+payload) & 0xFFFFFFFF == crc, f"PNG CRC failed: {name} {tag!r}")
        if header is None:
            require(tag == b"IHDR" and length == 13, f"Missing first PNG IHDR: {name}")
            header = struct.unpack(">IIBBBBB", payload)
        elif tag == b"IHDR":
            raise ProofError(f"Duplicate PNG IHDR: {name}")
        elif tag == b"PLTE":
            require(not got_palette and not idat and 0 < length <= 768 and length % 3 == 0,
                    f"Malformed PNG palette: {name}")
            got_palette = True
        elif tag == b"IDAT":
            require(not closed_idat, f"Noncontiguous PNG image data: {name}")
            idat.append(payload)
        elif tag == b"IEND":
            require(length == 0 and bool(idat) and finish == len(data), f"Invalid PNG IEND: {name}")
            ended = True
            break
        else:
            require(97 <= tag[0] <= 122, f"Unknown critical PNG chunk: {name} {tag!r}")
            if idat:
                closed_idat = True
        pos = finish
    require(header is not None and ended and bool(idat), f"Incomplete PNG: {name}")
    width, height, depth, colour, compression, filtering, interlace = header
    require(320 <= width <= 8192 and 200 <= height <= 8192 and width*height <= MAX_PIXEL_COUNT,
            f"Unexpected native screenshot dimensions: {name} {width}x{height}")
    require(depth == 8 and colour in (2, 6), f"Unexpected native RGB/RGBA screenshot encoding: {name}")
    require(compression == filtering == interlace == 0, f"Unexpected native PNG encoding: {name}")
    channels = 3 if colour == 2 else 4
    row_size = width*channels
    stride = row_size+1
    expected = stride*height
    try:
        decoder = zlib.decompressobj()
        packed = decoder.decompress(b"".join(idat), expected+1)
    except zlib.error as exc:
        raise ProofError(f"Invalid PNG compressed image: {name}: {exc}") from exc
    require(len(packed) == expected and decoder.eof and
            not decoder.unused_data and not decoder.unconsumed_tail,
            f"Incorrect PNG image data size: {name}")

    pixel_hash = hashlib.sha256()
    previous = bytearray(row_size)
    first_pixel: bytes | None = None
    different_pixels = False
    for y in range(height):
        offset = y*stride
        mode = packed[offset]
        require(mode <= 4, f"Invalid PNG row filter: {name}")
        row = bytearray(packed[offset+1:offset+stride])
        if mode == 1:  # Sub
            for i in range(channels,row_size):
                row[i] = (row[i]+row[i-channels]) & 255
        elif mode == 2:  # Up
            row = bytearray((v+up) & 255 for v,up in zip(row,previous))
        elif mode == 3:  # Average
            for i in range(row_size):
                left = row[i-channels] if i >= channels else 0
                row[i] = (row[i]+((left+previous[i])//2)) & 255
        elif mode == 4:  # Paeth
            for i in range(row_size):
                left = row[i-channels] if i >= channels else 0
                up_left = previous[i-channels] if i >= channels else 0
                row[i] = (row[i]+paeth(left,previous[i],up_left)) & 255
        pixel_hash.update(row)
        if first_pixel is None:
            first_pixel = bytes(row[:channels])
        # A uniformly coloured framebuffer is not evidence of a native scene.
        if not different_pixels and row != first_pixel*width:
            different_pixels = True
        previous = row
    require(different_pixels, f"Native screenshot has uniform/blank decoded pixels: {name}")
    return {"path": name, "width": width, "height": height,
            "pixel_encoding": "RGB8" if colour == 2 else "RGBA8",
            "bytes": len(data), "sha256": digest(data), "decoded_pixel_sha256": pixel_hash.hexdigest()}


def validate(proof: Path, *, allow_synthetic: bool = False) -> dict[str, object]:
    """Deterministic mechanical result; missing/inconsistent evidence fails."""
    require(proof.is_dir(), f"Proof directory not found: {proof}")
    stamps: dict[str, tuple[int,int,int]] = {}
    stdout = read_file(proof, "stdout.log", MAX_LOG_BYTES, stamps)
    stderr = read_file(proof, "stderr.log", MAX_LOG_BYTES, stamps)
    out_lines, err_lines = log_lines(stdout,"stdout.log"), log_lines(stderr,"stderr.log")
    synthetic = any(SYNTHETIC in line for line in out_lines+err_lines)
    require(not synthetic or allow_synthetic, "Synthetic fixture is not native evidence")
    failures = [line for line in out_lines+err_lines if LOG_ERROR.search(line) or OTHER_FAILURE.search(line)]
    require(not failures, f"Native log reports a failure: {failures[0] if failures else ''}")
    start, decors, walk = native_rows(out_lines,err_lines)
    runtime = native_runtime_markers(out_lines,err_lines)
    screenshots = [png_info(read_file(proof,n,MAX_PNG_BYTES,stamps),n) for n in SCREENS]
    require(len({(p["width"],p["height"],p["pixel_encoding"]) for p in screenshots})==1,
            "Native screenshot viewport dimensions or encoding changed")
    require(len({p["sha256"] for p in screenshots})==len(screenshots),
            "Native screenshot files are identical")
    require(len({p["decoded_pixel_sha256"] for p in screenshots})==len(screenshots),
            "Native screenshot decoded pixels are identical")
    for name,before in stamps.items():
        require(file_stamp(proof/name)==before, f"Proof changed during verification: {name}")
    # Deliberately report only mechanical evidence. The current native marker
    # is emitted before AppExit; external launcher must verify process exit.
    return {
        "status":"pass",
        "scope":"synthetic self-test only" if synthetic else "supplied native log and PNG integrity",
        "visual_acceptance":False,
        "gpu_performance_measured":False,
        "process_exit_verified":False,
        "runtime":runtime,
        "reference":{"planet_radius_m":RADIUS_M,"max_resident_chunks":MAX_RESIDENT,
                     "minimum_walk_m":str(MIN_WALK_M),"arc_tolerance_m":ARC_TOLERANCE_M},
        "start":start,"decor":decors,"walk":walk,
        "logs":[{"path":"stdout.log","bytes":len(stdout),"sha256":digest(stdout)},
                {"path":"stderr.log","bytes":len(stderr),"sha256":digest(stderr)}],
        "screenshots":screenshots,
    }


def gameplay_rows(out_lines: list[str], err_lines: list[str]) -> tuple[dict, list[dict], dict, dict, dict]:
    """Strictly verify the committed E247 gameplay proof's exact stdout grammar.

    Witness the first single receipt separately from the stationary area after
    further caps move as the snow surface recedes. The later repeated fully
    cleared contact must issue at least one zero receipt with unchanged ledger.
    No independent camera vector or whole-earth hash is emitted.
    """
    breaths, firsts, duplicates, plays, decors = [], [], [], [], []
    all_markers = GAMEPLAY_MARKERS + MARKERS
    require(not any(any(marker in line for marker in all_markers) for line in err_lines),
            "Native proof marker unexpectedly present in stderr")
    for idx, raw in enumerate(out_lines):
        line = raw.strip()
        marker = line.split(maxsplit=1)[0] if line else ""
        if any(m in line for m in all_markers):
            require(marker in (MARKERS[0],) + GAMEPLAY_MARKERS,
                    f"Malformed or mixed E244/E247 proof marker: {line}")
        if marker == MARKERS[0]:
            match = DECOR_RE.fullmatch(line)
            require(match is not None, f"Malformed E244_NATIVE_DECOR: {line}")
            village, homes, vegetation, roads, source = map(int, match.groups())
            require(0 <= village <= MAX_VILLAGES and 0 <= homes <= village * MAX_STRUCTURES_PER_VILLAGE
                    and (village == 0) == (homes == 0), "Decoration settlement/building counts disagree")
            require(0 <= vegetation <= MAX_LOCAL_VEGETATION and 0 <= roads <= MAX_LOCAL_ROADS
                    and 1 <= source <= MAX_LOCAL_SOURCE_CELLS, "Decoration exceeds local presentation budget")
            decors.append({"line":idx,"villages":village,"homes_and_outbuildings":homes,
                           "vegetation":vegetation,"roads":roads,"source_cells":source})
        elif marker == GAMEPLAY_MARKERS[0]:
            match=GAMEPLAY_BREATH_RE.fullmatch(line)
            require(match is not None,f"Malformed E247_GLOBE_BREATH_RECEIPT: {line}")
            area,budget,distance=map(Decimal,match.groups())
            require(budget == BREATH_BUDGET_M2,"First breath budget is not the regular 0.01 m²")
            require(BREATH_MIN_M2 <= area <= budget + PRINTED_AREA_TOL,
                    f"First breath outside one 0.01 m² budget: {area}")
            require(Decimal(0) < distance <= BREATH_REACH_M + REACH_TOL_M,
                    f"First breath contact outside regular 0.5 m reach: {distance}")
            breaths.append({"line":idx,"newly_thawed_m2":str(area),"budget_m2":str(budget),
                            "contact_distance_m":str(distance)})
        elif marker == GAMEPLAY_MARKERS[1]:
            match = GAMEPLAY_FIRST_RE.fullmatch(line)
            require(match is not None, f"Malformed E247_GLOBE_FIRST: {line}")
            area = Decimal(match.group(1))
            receipts, triangles = map(int,match.groups()[1:])
            require(1 <= receipts <= 4 and BREATH_MIN_M2 <= area <= receipts*BREATH_BUDGET_M2 + PRINTED_AREA_TOL,
                    "Stationary first-thaw area exceeds its early canonical receipt budget")
            require(0 < triangles <= 8_388_608, "First thaw lacks a bounded visible exact contour mesh")
            firsts.append({"line":idx,"area_m2":str(area),"receipts":receipts,"refined_triangles":triangles})
        elif marker == GAMEPLAY_MARKERS[2]:
            match=GAMEPLAY_DUPLICATE_RE.fullmatch(line)
            require(match is not None,f"Malformed E247_GLOBE_DUPLICATE or missing explicit zero-area assertion: {line}")
            before,after=map(Decimal,match.groups()[:2]);zero=int(match.group(3))
            require(before == after and before >= BREATH_MIN_M2,
                    "Duplicate increased stationary thaw ledger")
            require(1 <= zero <= GAMEPLAY_MAX_RECEIPTS,
                    "Duplicate phase did not report an actual zero-area receipt")
            duplicates.append({"line":idx,"area_before_m2":str(before),"area_after_m2":str(after),
                               "zero_receipts":zero,"new_area_m2":"0","reported_ledger_unchanged":True})
        elif marker == GAMEPLAY_MARKERS[3]:
            match = GAMEPLAY_PLAY_RE.fullmatch(line)
            require(match is not None, f"Malformed E247_GLOBE_PLAY or missing unchanged-earth assertion: {line}")
            area,cash,distance = map(Decimal,(match.group(1),match.group(2),match.group(4)))
            tool = match.group(3)
            receipts,snow = map(int,match.groups()[4:])
            require(area.is_finite() and FEUERSTOCK_PRICE <= area <= GAMEPLAY_MAX_RECEIPTS * BREATH_BUDGET_M2,
                    f"Final thaw does not cover the regular first upgrade or exceeds proof budget: {area}")
            require(30 <= receipts <= GAMEPLAY_MAX_RECEIPTS
                    and area <= receipts*BREATH_BUDGET_M2 + PRINTED_AREA_TOL,
                    "Final canonical receipt count/budget contradicts thawed area")
            require(tool == "feuerstock", f"Expected purchased and selected Feuerstock, got {tool}")
            require(cash.is_finite() and Decimal(0) <= cash <= area + PRINTED_AREA_TOL
                    and abs(cash - (area - FEUERSTOCK_PRICE)) <= PRINTED_AREA_TOL,
                    "Regular wallet balance does not equal earned m² minus €0.30 purchase (free/sandbox or incorrect debit)")
            require(distance.is_finite() and GAMEPLAY_MIN_DISTANCE <= distance <= GAMEPLAY_MAX_DISTANCE,
                    f"Native reported travel distance outside gameplay range: {distance}")
            require(20 <= snow <= MAX_RESIDENT, "Snow chunk count outside bounded native residency")
            plays.append({"line":idx,"area_m2":str(area),"cash_eur":str(cash),"tool":tool,
                          "distance_m":str(distance),"receipts":receipts,"snow_chunks":snow,
                          "reported_first_ground_unchanged":True})
    require(len(breaths) == 1, "Missing or duplicate E247_GLOBE_BREATH_RECEIPT marker")
    require(len(firsts) == 1, "Missing or duplicate E247_GLOBE_FIRST marker")
    require(len(duplicates) == 1, "Missing or duplicate E247_GLOBE_DUPLICATE marker")
    require(len(plays) == 1, "Missing or duplicate E247_GLOBE_PLAY marker")
    breath,first,duplicate,play = breaths[0],firsts[0],duplicates[0],plays[0]
    require(breath["line"] < first["line"] < duplicate["line"] < play["line"],
            "Native gameplay BREATH/FIRST/DUPLICATE/PLAY phases out of order")
    first_area=Decimal(first["area_m2"]);breath_area=Decimal(breath["newly_thawed_m2"])
    require(first_area >= breath_area and (first["receipts"]>1 or first_area==breath_area),
            "Stationary first-thaw area contradicts actual first receipt")
    require(Decimal(duplicate["area_before_m2"]) == first_area,
            "Duplicate baseline does not equal stationary first-thaw ledger")
    before = [d for d in decors if d["line"] < breath["line"]]
    require(bool(before), "No native decor before first breath")
    require(before[-1]["vegetation"] > 0 and before[-1]["roads"] > 0,
            "Initial gameplay capture lacks native vegetation or roads")
    require(Decimal(play["area_m2"]) > Decimal(first["area_m2"])
            and play["receipts"] > first["receipts"], "No progression after first breath")
    return breath,decors,first,duplicate,play


def validate_gameplay(proof: Path, *, exit_code: int | None, allow_synthetic: bool = False) -> dict[str, object]:
    """Require launcher success and the actual four-capture gameplay proof.

    The caller must pass the exit code obtained by waiting for the real game
    process. We cannot independently prove the provenance of a CLI argument.
    """
    require(type(exit_code) is int and exit_code == 0,
            f"Missing or nonzero actual native launcher exit code: {exit_code}")
    require(proof.is_dir(), f"Proof directory not found: {proof}")
    stamps: dict[str, tuple[int,int,int]] = {}
    stdout = read_file(proof,"stdout.log",MAX_LOG_BYTES,stamps)
    stderr = read_file(proof,"stderr.log",MAX_LOG_BYTES,stamps)
    out_lines,err_lines = log_lines(stdout,"stdout.log"),log_lines(stderr,"stderr.log")
    synthetic = any(SYNTHETIC in line for line in out_lines+err_lines)
    require(not synthetic or allow_synthetic,"Synthetic fixture is not native evidence")
    failures = [line for line in out_lines+err_lines if LOG_ERROR.search(line) or OTHER_FAILURE.search(line)]
    require(not failures, f"Native log reports a failure: {failures[0] if failures else ''}")
    breath,decors,first,duplicate,play=gameplay_rows(out_lines,err_lines)
    runtime=native_runtime_markers(out_lines,err_lines,GAMEPLAY_SCREENS)
    shots=[png_info(read_file(proof,n,MAX_PNG_BYTES,stamps),n) for n in GAMEPLAY_SCREENS]
    require(len({(p["width"],p["height"],p["pixel_encoding"]) for p in shots})==1,
            "Native screenshot viewport dimensions or encoding changed")
    require(len({p["sha256"] for p in shots})==len(shots),"Native screenshot files are identical")
    require(len({p["decoded_pixel_sha256"] for p in shots})==len(shots),
            "Native screenshot decoded pixels are identical")
    for name,before in stamps.items():
        require(file_stamp(proof/name)==before,f"Proof changed during verification: {name}")
    return {
        "status":"pass",
        "scope":"synthetic self-test only" if synthetic else "supplied native gameplay log and four PNG captures",
        "visual_acceptance":False,"gpu_performance_measured":False,
        "process_exit_verified":False,"launcher_supplied_exit_code":exit_code,
        "duplicate_receipt_witnessed":True,"independent_spherical_displacement_verified":False,
        "entire_earth_geometry_verified":False,"save_rejoin_verified":False,"coop_verified":False,
        "runtime":runtime,"breath_receipt":breath,"first":first,"duplicate":duplicate,"decor":decors,"play":play,
        "reference":{"breath_budget_m2":str(BREATH_BUDGET_M2),
                     "first_upgrade_eur":str(FEUERSTOCK_PRICE),"max_resident_snow_chunks":MAX_RESIDENT},
        "logs":[{"path":"stdout.log","bytes":len(stdout),"sha256":digest(stdout)},
                {"path":"stderr.log","bytes":len(stderr),"sha256":digest(stderr)}],
        "screenshots":shots,
    }


def png_chunk(tag: bytes, payload: bytes) -> bytes:
    return struct.pack(">I",len(payload))+tag+payload+struct.pack(">I",zlib.crc32(tag+payload)&0xFFFFFFFF)


def synthetic_png(seed: int, *, mode: int=0, metadata: bytes=b"", blank: bool=False) -> bytes:
    """Synthetic unit fixture only: visibly distinct gradient-free multicolour rows."""
    width,height,channels=320,200,3
    previous=bytes(width*channels)
    packed=bytearray()
    for y in range(height):
        if blank:
            row=bytes([seed,120,45])*width
        else:
            row=bytes([seed,120,y%256])*(width//2)+bytes([(seed+30)%256,90,45])*(width-width//2)
        out=bytearray()
        for i,v in enumerate(row):
            a=row[i-channels] if i>=channels else 0
            b=previous[i]
            c=previous[i-channels] if i>=channels else 0
            predicted=(0,a,b,(a+b)//2,paeth(a,b,c))[mode] if mode<=4 else 0
            out.append((v-predicted)&255)
        packed.append(mode)
        packed.extend(out)
        previous=row
    header=struct.pack(">IIBBBBB",width,height,8,2,0,0,0)
    ancillary=png_chunk(b"tEXt",b"fixture\0"+metadata) if metadata else b""
    return PNG_SIGNATURE+png_chunk(b"IHDR",header)+ancillary+png_chunk(b"IDAT",zlib.compress(packed))+png_chunk(b"IEND",b"")


def synthetic_fixture(root: Path) -> None:
    theta=20.002/RADIUS_M
    (root/"stdout.log").write_text(
        "\n".join([
            SYNTHETIC,
            "E244_NATIVE_DECOR villages=1 homes_and_outbuildings=4 vegetation=500 roads=14 source_cells=53",
            "E244_GLOBAL_NATIVE_START active=195 buildings=4 camera_dir=DVec3(1.0, 0.0, 0.0)",
            f"E244_GLOBAL_NATIVE_WALK distance_m=20.002 active=207 staged=0 camera_dir=DVec3({math.cos(theta)}, 0.0, {math.sin(theta)})",
        ])+"\n",encoding="utf-8"
    )
    (root/"stderr.log").write_text(
        "\n".join([
            'INFO bevy_render::renderer: AdapterInfo { name: "SyntheticTestGPU", device_type: DiscreteGpu, backend: Vulkan }',
            "INFO bevy_winit::system: Creating new window Eisplanet - Waldplanet / Kugel-Streamingprobe (E244)",
            "WARN gilrs::gamepad: No mapping found for UUID test",
            "INFO diagnostic tangential_error_m=0.0",
            "INFO bevy_render::view::window::screenshot: Screenshot saved to SYNTHETIC/01-world-village.png",
            "INFO bevy_render::view::window::screenshot: Screenshot saved to SYNTHETIC/02-world-road.png",
        ])+"\n",encoding="utf-8"
    )
    for i,name in enumerate(SCREENS):
        (root/name).write_bytes(synthetic_png(20+i,mode=i+1))


class ProbeSelfTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp=tempfile.TemporaryDirectory(prefix="SYNTHETIC-E244-GLOBAL-")
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        synthetic_fixture(self.root)

    def verify(self)->dict[str,object]:
        return validate(self.root,allow_synthetic=True)

    def change(self, file: str, old: str, new: str) -> None:
        path=self.root/file
        text=path.read_text(encoding="utf-8")
        self.assertIn(old,text)
        path.write_text(text.replace(old,new,1),encoding="utf-8")

    def test_valid_synthetic_deterministic_never_visual_acceptance(self)->None:
        report=self.verify()
        self.assertEqual(report["status"],"pass")
        self.assertEqual(report["scope"],"synthetic self-test only")
        self.assertFalse(report["visual_acceptance"])
        self.assertFalse(report["process_exit_verified"])
        self.assertFalse(report["gpu_performance_measured"])
        self.assertEqual(report["runtime"]["adapter_name"],"SyntheticTestGPU")
        self.assertAlmostEqual(report["walk"]["independent_spherical_displacement_m"],20.002,places=8)
        self.assertEqual(report,self.verify())

    def test_synthetic_not_native_evidence(self)->None:
        with self.assertRaisesRegex(ProofError,"Synthetic"):
            validate(self.root)

    def test_marker_missing_duplicate_or_malformed(self)->None:
        self.change("stdout.log","E244_GLOBAL_NATIVE_WALK","E244_PENDING")
        with self.assertRaisesRegex(ProofError,"Missing or duplicate"):
            self.verify()
        synthetic_fixture(self.root)
        log=self.root/"stdout.log"
        text=log.read_text(encoding="utf-8")
        start=next(x for x in text.splitlines() if x.startswith("E244_GLOBAL_NATIVE_START"))
        log.write_text(text+start+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"Missing or duplicate"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stdout.log","active=195 buildings=4","active=195 active=195 buildings=4")
        with self.assertRaisesRegex(ProofError,"Malformed"):
            self.verify()

    def test_missing_decor_order_and_inconsistent_buildings(self)->None:
        log=self.root/"stdout.log"
        lines=log.read_text(encoding="utf-8").splitlines()
        lines[1],lines[2]=lines[2],lines[1]
        log.write_text("\n".join(lines)+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"before village"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stdout.log","active=195 buildings=4","active=195 buildings=3")
        with self.assertRaisesRegex(ProofError,"populated"):
            self.verify()

    def test_repeated_decor_permitted_only_if_valid_at_walk(self)->None:
        log=self.root/"stdout.log"
        lines=log.read_text(encoding="utf-8").splitlines()
        lines.insert(3,"E244_NATIVE_DECOR villages=0 homes_and_outbuildings=0 vegetation=444 roads=8 source_cells=50")
        log.write_text("\n".join(lines)+"\n",encoding="utf-8")
        self.assertEqual(len(self.verify()["decor"]),2)
        self.change("stdout.log","vegetation=444 roads=8","vegetation=444 roads=0")
        with self.assertRaisesRegex(ProofError,"road capture"):
            self.verify()

    def test_bounded_active_staged_and_decoration(self)->None:
        for old,new in (("active=195","active=241"),("active=207","active=0"),
                            ("staged=0","staged=241"),("vegetation=500","vegetation=501"),
                            ("source_cells=53","source_cells=18816")):
            synthetic_fixture(self.root)
            self.change("stdout.log",old,new)
            with self.assertRaisesRegex(ProofError,"budget|residency"):
                self.verify()

    def test_actual_movement_check(self)->None:
        self.change("stdout.log","distance_m=20.002","distance_m=120.002")
        with self.assertRaisesRegex(ProofError,"displacement disagree"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stdout.log","distance_m=20.002","distance_m=4.000")
        with self.assertRaisesRegex(ProofError,"movement range"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stdout.log","DVec3(1.0, 0.0, 0.0)","DVec3(0.5, 0.0, 0.0)")
        with self.assertRaisesRegex(ProofError,"unit length"):
            self.verify()

    def test_native_error_markers_fail_in_either_log(self)->None:
        for error in (
            "ERROR bevy_asset: texture reference not found",
            "WARN render: shader compilation failed",
            "WARN worker: Failed to load asset world.glb",
            "thread 'main' panicked at src/main.rs:123",
            "GPUValidationError: invalid bind group",
            "fatal error: native render initialization",
        ):
            synthetic_fixture(self.root)
            log=self.root/"stderr.log"
            log.write_text(log.read_text(encoding="utf-8")+error+"\n",encoding="utf-8")
            with self.assertRaisesRegex(ProofError,"reports a failure"):
                self.verify()

    def test_runtime_adapter_window_and_save_log_required(self)->None:
        self.change("stderr.log","bevy_render::renderer: AdapterInfo","test unrelated renderer")
        with self.assertRaisesRegex(ProofError,"adapter marker"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stderr.log","device_type: DiscreteGpu","device_type: Cpu")
        with self.assertRaisesRegex(ProofError,"hardware GPU"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stderr.log","bevy_winit::system: Creating new window","unrelated process")
        with self.assertRaisesRegex(ProofError,"window marker"):
            self.verify()
        synthetic_fixture(self.root)
        self.change("stderr.log","SYNTHETIC/02-world-road.png","OTHER/02-world-road.png")
        with self.assertRaisesRegex(ProofError,"different proof"):
            self.verify()

    def test_missing_corrupt_and_blank_png(self)->None:
        path=self.root/SCREENS[0]
        path.unlink()
        with self.assertRaisesRegex(ProofError,"Missing or nonregular"):
            self.verify()
        path.write_bytes(b"not a PNG")
        with self.assertRaisesRegex(ProofError,"Invalid PNG signature"):
            self.verify()
        damaged=bytearray(synthetic_png(50));damaged[29]^=0x1
        path.write_bytes(damaged)
        with self.assertRaisesRegex(ProofError,"PNG CRC"):
            self.verify()
        path.write_bytes(synthetic_png(50,blank=True))
        with self.assertRaisesRegex(ProofError,"uniform/blank"):
            self.verify()

    def test_decode_filters_and_reject_duplicate_pixels_despite_metadata(self)->None:
        decoded={png_info(synthetic_png(77,mode=m),f"filter {m}")["decoded_pixel_sha256"]
                 for m in range(5)}
        self.assertEqual(len(decoded),1)
        (self.root/SCREENS[0]).write_bytes(synthetic_png(42,mode=0,metadata=b"first"))
        (self.root/SCREENS[1]).write_bytes(synthetic_png(42,mode=4,metadata=b"second"))
        with self.assertRaisesRegex(ProofError,"decoded pixels are identical"):
            self.verify()

    def test_trailing_or_unknown_critical_png_chunk_rejected(self)->None:
        path=self.root/SCREENS[0]
        valid=synthetic_png(49)
        path.write_bytes(valid+b"trailing")
        with self.assertRaisesRegex(ProofError,"IEND"):
            self.verify()
        path.write_bytes(valid[:33]+png_chunk(b"ABCD",b"unknown")+valid[33:])
        with self.assertRaisesRegex(ProofError,"Unknown critical"):
            self.verify()
        path.write_bytes(synthetic_png(49,mode=5))
        with self.assertRaisesRegex(ProofError,"row filter"):
            self.verify()


def synthetic_gameplay_fixture(root: Path) -> None:
    (root/"stdout.log").write_text("\n".join([
        SYNTHETIC,
        "E244_NATIVE_DECOR villages=1 homes_and_outbuildings=4 vegetation=500 roads=14 source_cells=53",
        "E247_GLOBE_BREATH_RECEIPT newly_thawed_m2=0.009977955 budget_m2=0.010000000 distance_m=0.377000000",
        "E247_GLOBE_FIRST area=0.013846742 receipts=2 refined_triangles=8",
        "E247_GLOBE_DUPLICATE area_before=0.013846742 area_after=0.013846742 zero_receipts=2 new_area=0 ledger_unchanged=true",
        "E247_GLOBE_PLAY area=0.309286178 cash=0.009286178 tool=feuerstock distance=43.700 receipts=31 snow_chunks=195 earth_unchanged=true",
    ])+"\n",encoding="utf-8")
    (root/"stderr.log").write_text("\n".join([
        'INFO bevy_render::renderer: AdapterInfo { name: "SyntheticTestGPU", device_type: DiscreteGpu, backend: Vulkan }',
        "INFO bevy_winit::system: Creating new window Eisplanet - Waldplanet / Kugel-Streamingprobe (E244)",
        *[f"INFO bevy_render::view::window::screenshot: Screenshot saved to SYNTHETIC/{name}" for name in GAMEPLAY_SCREENS],
    ])+"\n",encoding="utf-8")
    for i,name in enumerate(GAMEPLAY_SCREENS):
        (root/name).write_bytes(synthetic_png(31+i,mode=i+1))


class GameplaySelfTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp=tempfile.TemporaryDirectory(prefix="SYNTHETIC-E247-GLOBE-")
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        synthetic_gameplay_fixture(self.root)

    def verify(self,code: int | None=0)->dict[str,object]:
        return validate_gameplay(self.root,exit_code=code,allow_synthetic=True)

    def change(self,old:str,new:str,file:str="stdout.log")->None:
        path=self.root/file
        raw=path.read_text(encoding="utf-8")
        self.assertIn(old,raw)
        path.write_text(raw.replace(old,new,1),encoding="utf-8")

    def test_gameplay_mechanical_witness_only(self)->None:
        result=self.verify()
        self.assertEqual(result["status"],"pass")
        self.assertEqual(result["breath_receipt"]["newly_thawed_m2"],"0.009977955")
        self.assertEqual(result["first"]["area_m2"],"0.013846742")
        self.assertTrue(result["duplicate_receipt_witnessed"])
        self.assertEqual(result["duplicate"]["zero_receipts"],2)
        self.assertEqual(result["play"]["tool"],"feuerstock")
        self.assertEqual(result["launcher_supplied_exit_code"],0)
        self.assertTrue(result["play"]["reported_first_ground_unchanged"])
        for field in ("visual_acceptance","gpu_performance_measured","process_exit_verified",
                      "independent_spherical_displacement_verified",
                      "entire_earth_geometry_verified","save_rejoin_verified","coop_verified"):
            self.assertFalse(result[field],field)
        self.assertEqual(result,self.verify())
        with self.assertRaisesRegex(ProofError,"Synthetic"):
            validate_gameplay(self.root,exit_code=0)

    def test_launcher_exit_must_be_supplied_success(self)->None:
        for code in (None,1,-1,False):
            with self.assertRaisesRegex(ProofError,"launcher exit code"):
                self.verify(code)

    def test_first_breath_budget_and_mesh(self)->None:
        for old,new in (("0.009977955","0.010500000"),("0.009977955","0.001000000"),
                        ("receipts=2 refined","receipts=1 refined"),
                        ("budget_m2=0.010000000","budget_m2=0.020000000"),
                        ("distance_m=0.377000000","distance_m=0.501000000"),
                        ("refined_triangles=8","refined_triangles=0")):
            synthetic_gameplay_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,"budget|receipt|contour|reach"):
                self.verify()

    def test_malformed_numeric_fields_fail_as_proof_errors(self)->None:
        for malformed in ("NaN","1e99999999999999999999999","-0.009977955","0.01","0.0099779559"):
            synthetic_gameplay_fixture(self.root);self.change("0.009977955",malformed)
            with self.assertRaisesRegex(ProofError,"Malformed E247_GLOBE_BREATH_RECEIPT"):
                self.verify()

    def test_duplicate_zero_receipt_and_exact_ledger_required(self)->None:
        for old,new in (("E247_GLOBE_DUPLICATE","DUPLICATE"),
                        ("area_after=0.013846742","area_after=0.013846743"),
                        ("zero_receipts=2","zero_receipts=0"),("new_area=0","new_area=1"),
                        ("ledger_unchanged=true","ledger_unchanged=false"),
                        ("area=0.013846742 receipts=2","area=0.014846742 receipts=2")):
            synthetic_gameplay_fixture(self.root);self.change(old,new)
            with self.subTest(new=new),self.assertRaises(ProofError):
                self.verify()

    def test_final_earned_purchase_ledger_and_travel(self)->None:
        for old,new in (("area=0.309286178","area=0.290000000"),("receipts=31","receipts=30"),
                        ("cash=0.009286178","cash=0.309286178"),("tool=feuerstock","tool=atem"),
                        ("distance=43.700","distance=0.399"),("snow_chunks=195","snow_chunks=0"),
                        ("earth_unchanged=true","earth_unchanged=false")):
            synthetic_gameplay_fixture(self.root);self.change(old,new)
            with self.subTest(new=new),self.assertRaises(ProofError):
                self.verify()

    def test_markers_required_once_ordered_and_no_mixed_walking_run(self)->None:
        self.change("E247_GLOBE_FIRST","GLOBE_FIRST")
        with self.assertRaisesRegex(ProofError,"Missing or duplicate"):
            self.verify()
        synthetic_gameplay_fixture(self.root)
        path=self.root/"stdout.log";lines=path.read_text(encoding="utf-8").splitlines()
        path.write_text("\n".join(lines+[lines[-1]])+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"Missing or duplicate"):
            self.verify()
        path.write_text("\n".join(lines[:2]+[lines[3],lines[2]]+lines[4:])+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"out of order"):
            self.verify()
        synthetic_gameplay_fixture(self.root)
        path.write_text(path.read_text(encoding="utf-8")+"E244_GLOBAL_NATIVE_WALK distance_m=20.0 active=195 staged=0 camera_dir=DVec3(1.0,0.0,0.0)\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"mixed"):
            self.verify()

    def test_gameplay_screenshot_and_runtime_markers(self)->None:
        self.change("SYNTHETIC/04-walk-thaw-buy.png","OTHER/04-walk-thaw-buy.png","stderr.log")
        with self.assertRaisesRegex(ProofError,"different proof directories"):
            self.verify()
        synthetic_gameplay_fixture(self.root)
        (self.root/GAMEPLAY_SCREENS[2]).unlink()
        with self.assertRaisesRegex(ProofError,"Missing or nonregular"):
            self.verify()
        synthetic_gameplay_fixture(self.root)
        (self.root/GAMEPLAY_SCREENS[1]).write_bytes(synthetic_png(31,mode=4,metadata=b"changed encoding only"))
        with self.assertRaisesRegex(ProofError,"decoded pixels are identical"):
            self.verify()
        synthetic_gameplay_fixture(self.root)
        (self.root/GAMEPLAY_SCREENS[1]).write_bytes(synthetic_png(32,blank=True))
        with self.assertRaisesRegex(ProofError,"uniform/blank"):
            self.verify()

    def test_native_error_after_complete_marker_fails(self)->None:
        path=self.root/"stderr.log"
        path.write_text(path.read_text(encoding="utf-8")+"thread 'main' panicked at src/main.rs:123\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"reports a failure"):
            self.verify()


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    source=parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--proof",type=Path,help="directory with real native stdout/stderr and two PNGs")
    source.add_argument("--gameplay",type=Path,help="directory with native E247 gameplay stdout/stderr and four PNGs")
    source.add_argument("--self-test",action="store_true",help="run explicitly synthetic unit tests")
    parser.add_argument("--exit-code",type=int,help="actual native process exit code from launcher (required in gameplay mode)")
    parser.add_argument("--json",action="store_true",help="print deterministic detailed JSON")
    args=parser.parse_args()
    if args.self_test:
        suite=unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromTestCase(cls)
                                 for cls in (ProbeSelfTests,GameplaySelfTests))
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    try:
        report=(validate_gameplay(args.gameplay,exit_code=args.exit_code) if args.gameplay
                else validate(args.proof))
    except (ProofError,OSError) as exc:
        if args.json:
            print(json.dumps({"status":"fail","error":str(exc)},sort_keys=True))
        else:
            print(f"{'E247_GLOBE_GAMEPLAY_PROBE' if args.gameplay else 'E244_GLOBAL_PROBE'}_FAIL {exc}")
        return 1
    if args.json:
        print(json.dumps(report,indent=2,sort_keys=True))
    elif args.gameplay:
        print("E247_GLOBE_GAMEPLAY_PROBE_PASS mechanical checks only; visual/performance and independent exit approval separate")
        breath,first,duplicate,play=report["breath_receipt"],report["first"],report["duplicate"],report["play"]
        print(f"Native {report['runtime']['adapter_name']} ({report['runtime']['backend']}); launcher exit={report['launcher_supplied_exit_code']}; first breath {breath['newly_thawed_m2']} m² within {breath['contact_distance_m']} m reach")
        print(f"Stationary thaw {first['area_m2']} m² from {first['receipts']} nonempty receipts and {first['refined_triangles']} refined triangles; {duplicate['zero_receipts']} repeated zero-area receipts, ledger unchanged asserted")
        print(f"Earned {play['area_m2']} m² / €{play['cash_eur']} remaining after Feuerstock; reported travel {play['distance_m']} m; {play['receipts']} receipts, {play['snow_chunks']} snow chunks; first ground unchanged asserted")
        for item in report["screenshots"]:
            print(f"{item['path']} {item['width']}x{item['height']} sha256={item['sha256']}")
    else:
        print("E244_GLOBAL_PROBE_PASS mechanical checks only; visual/performance/exit approval separate")
        print(f"Native {report['runtime']['adapter_name']} ({report['runtime']['backend']}); "
              f"chunks {report['start']['active']} -> {report['walk']['active']} active, {report['walk']['staged']} staged")
        print(f"Walk {report['walk']['distance_m']} m; independent sphere displacement "
              f"{report['walk']['independent_spherical_displacement_m']:.6f} m")
        for item in report["screenshots"]:
            print(f"{item['path']} {item['width']}x{item['height']} sha256={item['sha256']}")
    return 0


if __name__=="__main__":
    raise SystemExit(main())
