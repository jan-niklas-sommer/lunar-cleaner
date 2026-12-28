"""Check traced texture roles and mip chains against the E259 GLB inventory."""
from pathlib import Path
import csv

ROOT = Path(__file__).parent

def check(inventory, trace):
    wanted = set()
    roles = dict(N="Normal", C="Color", E="Color", AO="Orm", MR="Orm")
    for row in csv.DictReader(inventory, delimiter="\t"):
        if row["status"] != "trace" or row["maps"] == "-":
            continue
        for binding in row["maps"].split(","):
            key, value = binding.split("=")
            name, width = value.split("@")
            wanted.add((name, int(width), roles[key]))
    seen = set()
    for line in trace:
        if not line.startswith("PREPARED "):
            continue
        _, path, levels, width, role = line.split()
        width = int(width)
        if width not in (512, 1024) or int(levels) != width.bit_length():
            raise ValueError(f"{path}: {levels} levels at width {width}")
        seen.add((Path(path.replace(chr(92), "/")).stem, width, role))
    if not wanted or wanted != seen:
        raise ValueError(f"missing {wanted-seen}, unexpected {seen-wanted}")
    return len(seen)

if __name__ == "__main__":
    import sys
    trace = Path(sys.argv[1]) if len(sys.argv)>1 else ROOT/"mips.txt"
    with (ROOT.parent/"E259/materials.tsv").open(encoding="utf-8") as inventory, trace.open(encoding="utf-8") as log:
        print(f"{check(inventory,log)} distinct map contracts matched")
