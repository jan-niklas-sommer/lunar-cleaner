"""Export the complete equipment catalogue with the pinned E145 tooling.
Run from any directory: python tools/export_equipment.py [--check].
The balancing tables define which IDs are required. No partial catalogue ships.
"""
from pathlib import Path
import sys
import tomllib

import svg_export


def main():
    if sys.argv[1:] not in ([], ["--check"]):
        raise SystemExit("usage: python tools/export_equipment.py [--check]")
    root = Path(__file__).resolve().parents[1]
    values = tomllib.loads((root / "assets/balancing.toml").read_text(encoding="utf-8-sig"))
    required = set(values["werkzeuge"]) | set(values["fahrzeuge"])
    base = root / "assets/ui/svg/equipment"
    for folder in (base, base / "optical16"):
        present = {path.stem for path in folder.glob("*.svg")}
        if present != required:
            raise SystemExit(f"{folder}: missing={sorted(required-present)}, orphan={sorted(present-required)}")
    sys.argv = ["svg_export", "--family", "equipment", *sys.argv[1:], "--expect", *sorted(required)]
    return svg_export.main()


if __name__ == "__main__":
    sys.exit(main())
