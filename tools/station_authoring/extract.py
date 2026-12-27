"""Extract the marked, typed contract from the actual Rust authoring test.

Does not generate an asset, approve an asset, or write over an existing file.
Python 3.11+ standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import math
from pathlib import Path
import tomllib

BEGIN = "E129_E130_AUTHORING_TOML_BEGIN"
END = "E129_E130_AUTHORING_TOML_END"
PATHS = {
    "models/home_base/workshop_right.glb",
    "models/home_base/workshop_left.glb",
    "models/home_base/hangar_left.glb",
    "models/home_base/hangar_right.glb",
    "models/home_base/hangar_rear_left.glb",
    "models/home_base/hangar_rear_right.glb",
}
LIMIT = 16 * 1024 * 1024


def block(raw: bytes) -> str:
    if len(raw) > LIMIT:
        raise ValueError("test transcript exceeds 16 MiB")
    codec = "utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    lines = raw.decode(codec).splitlines()
    start = [i for i, line in enumerate(lines) if line == BEGIN]
    stop = [i for i, line in enumerate(lines) if line == END]
    if len(start) != 1 or len(stop) != 1 or stop[0] <= start[0] + 1:
        raise ValueError("expected exactly one complete marked authoring result")
    return "\n".join(lines[start[0] + 1 : stop[0]]) + "\n"


def point(value: object) -> tuple[float, float, float]:
    if not isinstance(value, list) or len(value) != 3:
        raise ValueError("coordinate is not XYZ")
    if not all(type(v) in (float, int) and math.isfinite(v) for v in value):
        raise ValueError("coordinate contains invalid number")
    return tuple(value)  # type: ignore[return-value]


def envelope(value: dict) -> tuple[tuple, tuple]:
    lo, hi = point(value["min_xyz_m"]), point(value["max_xyz_m"])
    if any(a >= b for a, b in zip(lo, hi)):
        raise ValueError("empty or inverted bounds")
    return lo, hi


def validate(text: str, *, allow_partial: bool = False) -> dict:
    data = tomllib.loads(text)
    if data["schema_version"] != 1 or data["metadata"]["seed_decimal"] != "42":
        raise ValueError("unexpected authoring schema or seed")
    assets = data["model_assets"]
    names = [a["asset_path"] for a in assets]
    if not names or len(set(names)) != len(names) or not set(names) <= PATHS:
        raise ValueError("empty, duplicate or unrecognized runtime asset path")
    missing = PATHS - set(names)
    if missing != set(data["missing_variants"]) or (missing and not allow_partial):
        raise ValueError(f"missing actual layout variants: {sorted(missing)}")
    surveys = {r["authored_asset_path"]: r for r in data["surveys"]}
    if set(surveys) != set(names) or len(surveys) != len(data["surveys"]):
        raise ValueError("survey provenance must match every actual asset exactly once")
    for asset in assets:
        name = asset["asset_path"]
        w = "workshop_" in name
        markers = {k: point(v) for k, v in asset["marker_translations_xyz_m"].items()}
        zones = asset["measured_zones"]
        colliders = asset["colliders"]
        joints = asset["moving_joints"]
        expected = (38, 7, 8, 2, 0) if w else (61, 14, 9, 3, 5)
        observed = (len(markers), len(zones), len(colliders), len(joints), len(asset["hangar_lanes"]))
        if observed != expected:
            raise ValueError(f"wrong canonical marker/sweep/collider/joint count for {name}: {observed}")
        if asset["source_case"] != surveys[name]["case"]:
            raise ValueError("asset and survey case disagree")
        for zone, bounds in zones.items():
            lo, hi = envelope(bounds)
            if markers[zone + "_Min"] != lo or markers[zone + "_Max"] != hi:
                raise ValueError(f"zone marker mismatch: {zone}")
        collider_names = set()
        for c in colliders:
            if c["name"] in collider_names or not c["name"].startswith("COL_"):
                raise ValueError("duplicate or noncanonical collider name")
            collider_names.add(c["name"])
            lo, hi = envelope(c["bounds"])
            ramp = c.get("ramp_slope_intercept_thickness")
            slope, intercept, thickness = point(ramp) if ramp is not None else (0.0, hi[1], hi[1] - lo[1])
            if thickness <= 0:
                raise ValueError("nonpositive collider thickness")
            expected_corners = [(x, y, z) for x in (lo[0], hi[0]) for z in (lo[2], hi[2])
                                for y in (intercept + slope * z - thickness, intercept + slope * z)]
            corners = [point(v) for v in c["corners_xyz_m"]]
            if len(corners) != 8 or any(math.dist(a, b) > 1e-8 for a, b in zip(corners, expected_corners)):
                raise ValueError(f"canonical collider corners disagree: {c['name']}")
            v = (hi[0] - lo[0]) * (hi[2] - lo[2]) * thickness
            if not math.isclose(v, c["enclosed_volume_m3"], rel_tol=1e-10, abs_tol=1e-10):
                raise ValueError(f"collider volume disagree: {c['name']}")
            if not math.isclose(v * 0.03 + 0.001, c["allowed_volume_error_m3"], rel_tol=1e-10):
                raise ValueError("collider volume tolerance disagree")
        joint_names = set()
        for j in joints:
            if j["name"] in joint_names or not j["name"].startswith("Joint_"):
                raise ValueError("duplicate or invalid moving joint")
            joint_names.add(j["name"])
            envelope(j["movement_envelope"])
            for k, coord in (("low_anchor", "low_xyz_m"), ("upper_anchor", "upper_xyz_m"),
                             ("recommended_pivot_marker", "recommended_pivot_xyz_m")):
                if point(j[coord]) != markers[j[k]]:
                    raise ValueError("joint-marker identity mismatch")
    return data


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("transcript", type=Path)
    parser.add_argument("--out", required=True, type=Path, help="new .toml path, never overwritten")
    parser.add_argument("--allow-partial", action="store_true", help="explicitly preserve missing-variant result as partial")
    args = parser.parse_args()
    if args.out.suffix.lower() != ".toml" or not args.transcript.is_file() or args.transcript.stat().st_size > LIMIT:
        parser.error("a bounded actual transcript and new .toml output are required")
    try:
        encoded = block(args.transcript.read_bytes())
        data = validate(encoded, allow_partial=args.allow_partial)
        with args.out.open("x", encoding="utf-8", newline="\n") as out:
            out.write(encoded)
    except (OSError, UnicodeError, KeyError, TypeError, ValueError, tomllib.TOMLDecodeError) as err:
        parser.exit(1, f"Rejecting export: {err}\n")
    digest = hashlib.sha256(encoded.encode()).hexdigest()
    print(f"Authoring-only contract: {len(data['model_assets'])}/6 actual layouts, sha256={digest}")
    if data["missing_variants"]:
        print(f"PARTIAL, missing: {data['missing_variants']}")


if __name__ == "__main__":
    main()
