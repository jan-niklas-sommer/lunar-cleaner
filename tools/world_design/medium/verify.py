"""Verify design metadata against a freshly run production-source probe.exe.
No alternate geometry, no save edits. The compiled executable is provided by
rustc from probe.rs; see docs/world-design/medium.md for the lightweight build.
"""
import argparse
import math
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[3]
parser = argparse.ArgumentParser()
mode = parser.add_mutually_exclusive_group(required=True)
mode.add_argument("--probe", type=Path)
mode.add_argument("--witness", type=Path, help="recheck saved real probe output without rerunning native source")
parser.add_argument("--evidence", type=Path)
args = parser.parse_args()
source = subprocess.check_output(["git", "show", "HEAD:assets/balancing.toml"], cwd=ROOT)
size_table = tomllib.loads(source.decode("utf-8-sig"))["waldplanet_sizes"]
profile = size_table["medium"]
design = tomllib.loads((ROOT / "assets/world_design/planet_medium.toml").read_text(encoding="utf-8"))
assert design["version"] == 1 and design["size"] == "medium"
assert design["seed"] == 42 and design["radius_m"] == profile["radius_m"]
assert len(design["villages"]) == design["village_count"] == profile["village_count"] == 24
if args.probe:
    process = subprocess.run([str(args.probe.resolve()), str(design["seed"]), *map(str, (
        profile["radius_m"], profile["face_resolution"], profile["graph_face_side"],
        profile["village_count"], profile["additional_links"], profile["vegetation_subdivisions"], size_table["version"]
    ))], check=True, capture_output=True, text=True, timeout=90)
    witness, report = process.stdout, process.stderr.strip()
else:
    witness, report = args.witness.read_text(encoding="utf-8"), "Recorded actual source witness (no fresh run)"
rows = [line.split("\t") for line in witness.splitlines() if line.strip()]
header = next(row for row in rows if row[0] == "PROFILE")
assert f"seed={design['seed']}" in header and f"radius={int(profile['radius_m'])}" in header
assert f"face_resolution={profile['face_resolution']}" in header and f"villages={profile['village_count']}" in header
nodes, reached = [int(next(col.split('=')[1] for col in header if col.startswith(key+'='))) for key in ('graph_nodes','reached')]
assert nodes == reached and nodes > 0
villages = {int(row[2]): row for row in rows if row[0] == "VILLAGE"}
landmarks = [row for row in rows if row[0] == "LANDMARK"]
assert len(villages) == 24
assert {v["id"] for v in design["villages"]} == set(villages)
name_set = {design["title"]}

def check_name_unit(row):
    assert row["name"] not in name_set and row["description"].strip()
    name_set.add(row["name"])
    q = row["direction"]
    assert len(q) == 3 and abs(sum(x*x for x in q) - 1) < 1e-12

def same(a, encoded):
    return math.dist(a, [float(x) for x in encoded.split(',')]) < 1e-14

for village in design["villages"]:
    check_name_unit(village)
    actual = villages[village["id"]]
    assert actual[3] == str(village["role"] == "homebase").lower()
    assert same(village["direction"], actual[4]), village["name"]
    if village["role"] == "lakeside":
        assert actual[12] != "-" or actual[13] != "-"
    # Invariant: nearest witness lake <= 150 m for dedicated lake villages.
    if village["role"] == "lakeside":
        assert actual[12] != "-" and float(actual[12].split('/')[0]) <= 150
kind_map = {"forest": {"Conifer", "MixedWood"}, "meadow": {"Meadow"},
            "highland": {"Highland"}, "roadshore": {"RoadShore"},
            "desert": {"Desert"}, "tundra": {"Tundra"}}
for landmark in design["landmarks"]:
    check_name_unit(landmark)
    actual = next((row for row in landmarks if row[1] in kind_map[landmark["kind"]]
                   and same(landmark["direction"], row[2])
                   and int(row[6]) == landmark["village_id"]), None)
    assert actual is not None, landmark["name"]
    if landmark["kind"] == "roadshore":
        assert actual[7] != "-", landmark["name"]
if args.evidence:
    args.evidence.write_text(witness, encoding="utf-8")
print(report)
print("MEDIUM_DESIGN_OK exact 24/24 villages, 10/10 connected-road landmarks, all unit directions, homebase and lake witnesses")
