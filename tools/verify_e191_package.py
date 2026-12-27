#!/usr/bin/env python3
"""E191 exact added Studio runtime allowlist, NOT a ZIP builder or publisher.

Use after E171 Verify-Playtest on the final staged release directory.
Never extract, update, replace, write, upload, or recurse into user profiles.
"""
import argparse
import hashlib
import json
from pathlib import Path
import stat
import sys

PLAN = Path(__file__).with_name("e191_runtime_assets.json")
ROOT = PLAN.parent.parent


def expected_assets(ambience=False):
    plan = json.loads(PLAN.read_text(encoding="utf-8-sig"))
    if plan.get("schema") != "eisplanet.e191-runtime-assets/v1":
        raise ValueError("unexpected E191 allowlist schema")
    paths = plan["base"] + (plan["ambience"] if ambience else [])
    if any(not p.startswith("assets/studio/") or ".." in p.split("/") for p in paths):
        raise ValueError("invalid explicit Studio path")
    if len(set(paths)) != len(paths):
        raise ValueError("duplicate Studio allowlist entries")
    return frozenset(paths)


def exact_records(records, expected):
    studio = {}
    for row in records:
        name = row.get("path")
        if isinstance(name, str) and name.replace("\\", "/").lower().startswith("assets/studio/"):
            if name in studio:
                raise ValueError("duplicate Studio asset entry: " + name)
            studio[name] = row
    missing, extra = expected - studio.keys(), studio.keys() - expected
    if missing or extra:
        raise ValueError(f"missing: {sorted(missing)}; unexpected: {sorted(extra)}")
    return studio


def no_reparse_file(base, relative):
    path = base.joinpath(*relative.split("/"))
    for current in (path, *path.parents):
        if not current.is_relative_to(base):
            break
        info = current.lstat()
        if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
            raise ValueError("symlink/reparse refused: " + relative)
    if not path.is_file() or not path.resolve(strict=True).is_relative_to(base):
        raise ValueError("not a contained file: " + relative)
    return path


def verify_contents(root, rows):
    for relative, row in rows.items():
        path = no_reparse_file(root, relative)
        size = path.stat().st_size
        if size != row["bytes"]:
            raise ValueError("size changed: " + relative)
        with path.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        if digest.lower() != row["sha256"].lower():
            raise ValueError("hash changed: " + relative)


def verify(directory, expected):
    # The caller runs existing E171 complete package verifier first. This
    # supplement checks exact E191 extension and content hashes only.
    root = Path(directory).absolute()
    root_path = no_reparse_file(root, "manifest.json")
    manifest = json.loads(root_path.read_text(encoding="utf-8-sig"))
    if manifest.get("schema") != "eisplanet.local-playtest/v1" or manifest.get("profile") != "release":
        raise ValueError("expected a verified E171 release manifest")
    rows = exact_records(manifest["files"], expected)
    verify_contents(root, rows)
    print(f"E191 exact Studio extension PASS: {len(rows)} files, actual byte/SHA verification")
    print(f"Manifest version={manifest['version']} commit={manifest['commit']}")


def self_test():
    expected = expected_assets(True)
    records = [{"path": p} for p in sorted(expected)] + [{"path": "eisplanet.exe"}]
    assert set(exact_records(records, expected)) == expected
    for bad in (records[1:], records + [{"path": "assets/studio/e177/burner_reference.png"}], records + [records[0]]):
        try:
            exact_records(bad, expected)
        except ValueError:
            pass
        else:
            raise AssertionError("missing, extra or duplicate asset accepted")
    source_records = []
    root = ROOT.resolve()
    for p in sorted(expected):
        file = no_reparse_file(root, p)
        size = file.stat().st_size
        assert size > 0
        with file.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        source_records.append({"path": p, "bytes": size, "sha256": digest})
    verify_contents(root, exact_records(source_records, expected))
    wrong = [dict(row) for row in source_records]
    wrong[0]["sha256"] = "0" * 64
    try:
        verify_contents(root, exact_records(wrong, expected))
    except ValueError:
        pass
    else:
        raise AssertionError("tampered asset digest accepted")
    print(f"E191 source/manifest-plan regression PASS: {len(expected)} actual nonempty files with byte/SHA check; missing, extra, duplicate, tampered digest rejected")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--plan", action="store_true", help="print exact accepted inclusion paths")
    mode.add_argument("--verify", metavar="UNPACKED_RELEASE")
    mode.add_argument("--self-test", action="store_true")
    parser.add_argument("--ambience", action="store_true", help="only when E180 planner has an integrated actual mixer adapter")
    args = parser.parse_args()
    try:
        if args.self_test:
            self_test()
        elif args.plan:
            print("\n".join(sorted(expected_assets(args.ambience))))
        else:
            verify(args.verify, expected_assets(args.ambience))
    except (OSError, ValueError, KeyError) as err:
        print(f"E191 package extension refused: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
