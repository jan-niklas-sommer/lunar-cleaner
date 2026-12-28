"""Recheck camera correspondence, streaming, plant contact and frame samples."""
from collections import defaultdict
import csv
import json
from pathlib import Path
import struct
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


def check(test, why):
    if not test:
        raise ValueError(why)


def lines(name, token):
    text = (HERE / name).read_text(encoding="utf-8-sig")
    return [s for s in text.splitlines() if s.startswith(token + " ")]


def shots(name):
    result = {}
    for line in lines(name, "GLOBE_SHOT"):
        event, direction = line.split(" dir=")
        _, camera, index, *info = event.split()
        key = camera, int(index)
        check(key not in result, f"duplicate camera {key}")
        row = dict(kv.split("=") for kv in info)
        result[key] = dict(row, direction=direction)
    return result


def compare_cameras():
    before, after = shots("reference.txt"), shots("globe.log.txt")
    check(before.keys() == after.keys() and len(after) == 97, "camera inventory")
    for key in after:
        for field in ("direction", "walk", "cell", "reference", "lod"):
            check(after[key][field] == before[key][field], f"{key} {field}")
    for name, lod in zip(["path", "mid", "far", "reeds", "return"],
                         ["Some(Near)", "Some(Mid)", "Some(Far)", "None", "Some(Near)"]):
        row = after[name, 0]
        check(row["reference"] == "297" and row["lod"] == lod, f"streaming {name}")
    check(after["path", 0]["direction"] == after["return", 0]["direction"], "return position")
    check(after["seam", 15]["cell"] == "5152" and after["seam", 16]["cell"] == "11424",
          "cube edge crossing")
    for name, count, distance in [("walk", 32, 4.96), ("seam", 33, 5)]:
        track = [float(after[name, i]["walk"]) for i in range(count)]
        check(all(b > a for a, b in zip(track, track[1:]))
              and abs(track[-1] - track[0] - distance) < 0.001, name)
    changes = [r.split()[1:] for r in lines("globe.log.txt", "GLOBE_BANK")]
    expected = [("near", 0, "Near", "Near"), ("mixed", -117, "Mid", "Near"),
                ("medium", -130, "Mid", "Mid"), ("distant", -222, "Far", "Far"),
                ("restored", 0, "Near", "Near")]
    check(changes == [[name, f"observer={pos}", f"5152={a}", f"11424={b}"]
                       for name, pos, a, b in expected], "shore LOD pairs")
    check(len({after[s[0], 0]["direction"] for s in expected}) == 1, "fixed shore camera")
    check(lines("globe.log.txt", "GLOBAL_MATERIAL_DONE") == ["GLOBAL_MATERIAL_DONE models=6548"],
          "incomplete globe run")
    print(f"{len(after)} matching poses, 9.96 m, cube edge, reload and five fixed shore pairs OK")


def distance_run():
    captures = shots("distance.txt")
    check(len(captures) == 362 and len(lines("distance.txt", "GLOBAL_MATERIAL_DONE")) == 1,
          "incomplete distance run")
    for name, home in [("near", "restored"), ("rise", "home-near"), ("climb", "home-mid")]:
        check((HERE / f"{name}-000.png").read_bytes() == (HERE / f"{home}-000.png").read_bytes(),
              f"PNG return {home}")
    for outward, back, cell, level1, level2 in [
        ("out-near", "back-mid", "8193", "Near", "Mid"),
        ("out-mid", "back-far", "8986", "Mid", "Far")
    ]:
        check(captures[outward, 0]["direction"] == captures[back, 0]["direction"],
              "different observers")
        for camera, start, end in [(outward, level1, level2), (back, level2, level1)]:
            run = [captures[camera, i] for i in range(45)]
            check(all(r["reference"] == cell for r in run), camera)
            levels = [r["lod"] for r in run]
            steps = [i for i in range(1, 45) if levels[i-1] != levels[i]]
            check(levels[0] == f"Some({start})" and levels[-1] == f"Some({end})"
                  and len(steps) == 1, camera)
            print(f"{camera} cell {cell} {start} -> {end} at {steps[0]}")
    check(float(captures["home-mid", 0]["walk"]) == 88, "distance travelled")


def positions(path):
    """POSITION of the four groundcover witnesses, in authored plant space."""
    data = path.read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:20+size])
    for node in doc["nodes"]:
        check(node.get("translation", [0]*3) == [0]*3 and not
              {"scale", "rotation", "matrix"}.intersection(node), "unexpected transform")
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            name = doc["materials"][primitive["material"]]["name"]
            attr = doc["accessors"][primitive["attributes"]["POSITION"]]
            view = doc["bufferViews"][attr["bufferView"]]
            check(attr["type"] == "VEC3" and attr["componentType"] == 5126 and
                  view.get("buffer", 0) == 0 and "sparse" not in attr, "unexpected layout")
            off = 28 + size + view.get("byteOffset", 0) + attr.get("byteOffset", 0)
            for i in range(attr["count"]):
                yield name, struct.unpack_from("<fff", data, off + i*view.get("byteStride", 12))


def roots():
    # The sampled support plane is expressed in the *plant's* axes.
    # This extrapolates one local triangle, not a raycast at every vertex.
    for title, folder in [("original", "vegetation"), ("current", "claude-cozy/nature")]:
        for capture in ("before-roots.txt", "globe.log.txt"):
            rows = lines(capture, "GLOBE_ROOT")
            check({s.split()[1] for s in rows} == {"sand", "cove", "grass"} and len(rows) == 3,
                  "missing plant witnesses")
            for row in rows:
                _, shot, filename, _, *values = row.split()
                scale, gap, dx, dz = (float(k.split("=")[1]) for k in values)
                check(filename in {"coastal_reed_lod0.glb", "grass_a_lod0.glb"}, filename)
                mesh = ROOT / "art" / folder / "groundcover/models" / filename
                gaps = [gap + 1000*scale*(y - x*dx - z*dz)
                        for _, (x, y, z) in positions(mesh) if y < 0]
                check(gaps and min(gaps) < 0, f"detached {shot}")
                if capture == "globe.log.txt":
                    check(max(gaps) < 0, f"positive root clearance {shot} {max(gaps):.3f} mm")
                print(title, capture, shot, len(gaps), f"{min(gaps):.2f}..{max(gaps):.2f} mm")


def nature():
    def read_rows(name):
        with (HERE / name).open(encoding="utf-8-sig") as src:
            return list(csv.DictReader(src, delimiter="\t"))
    shots = [line.split() for line in (HERE / "route.txt").read_text(
        encoding="utf-8-sig").splitlines() if line.startswith("family-")]
    recorded = {parts[1]: parts[2] for parts in (line.split() for line in
                lines("local.log.txt", "NATURE_FRAME"))}
    rows = read_rows("pixels.tsv")
    check(len(shots) == len(rows) == len(recorded) == 132, "missing plant triplet")
    seen = set()
    for shot, row in zip(shots, rows):
        name, _, _, stem, level = shot[:5]
        check((row["shot"], row["family"], row["lod"]) == (name, stem, level), name)
        check(recorded[name] == f"forest/claude/nature/{stem}_lod{level}.glb", name)
        check((stem, level) not in seen, f"duplicate family/level {stem} {level}")
        seen.add((stem, level))
        check(16 <= int(row["center_px"]) <= min(128**2, int(row["affected_px"])), name)
        check(int(row["affected_px"]) + int(row["unstable_px"]) <= 1920*1080, name)
    check(seen == {(s, lod) for s, _ in seen for lod in "012"}, "incomplete plant family")
    hidden = {row["shot"] for row in read_rows("occlusion.tsv") if int(row["affected_px"]) == 0}
    check(hidden == {"family-02-2", "family-13-1", "family-13-2", "family-14-2"},
          "missing negative control")
    print("44 families x 3 levels, minimum stable center pixels",
          min(int(r["center_px"]) for r in rows), "and four negative controls")


def thaw():
    def event(key):
        hits = lines("thaw.txt", key)
        check(len(hits) == 1, key)
        return dict(field.split("=", 1) for field in hits[0].split()[1:])
    first = event("E247_BREATH_PROOF")
    budget = float(first["budget_m2"])
    check(0 < budget == 0.01 and 0.99*budget <= float(first["changed_m2"]) <= budget
          and first["unchanged_earth"] == "true", "breath budget")
    check(float(event("E247_BREATH_REPEAT")["new_area"]) == 0, "double credit")
    saved = event("E249_NATIVE_SAVE")
    loaded = event("FOREST_LOAD_OK")
    restored = event("E249_NATIVE_RESTORE")
    for field in ("area", "balance", "selected"):
        check(saved[field] == loaded[field] == restored[field], field)
    check(restored["identical_mask"] == "true" and float(restored["duplicate_m2"]) == 0,
          "second credit after loading")
    check(event("E247_NATIVE_CABIN_ENTERED")["verified"] == "true", "cabin")
    check(event("E247_NATIVE_SHOP_PROOF")["owned"] == saved["selected"], "purchase")
    check(event("FOREST_PROOF_COMPLETE")["revision"] == event("E247_NORM_PROGRESSION")["pulses"],
          "pulse revision")
    print("Standard breath, repeat, purchase, cabin and restore OK")


def profile():
    groups = defaultdict(list)
    with (HERE / "frames.csv").open(encoding="utf8") as f:
        for frame in csv.DictReader(f):
            groups[frame["build"], frame["shot"]].append(frame)
    builds = {"costbase", "costnew", "costfinal", "costpackage", "costnaturebase",
              "costnature", "idlebase", "idlefine", "betabase", "betafine"}
    check(set(groups) == {(b, s) for b in builds for s in ("walk", "seam")}, "paired profiles")
    for (build, shot), rows in groups.items():
        check([int(r["index"]) for r in rows] == list(range(120)), f"missing frame in {build}/{shot}")
        if build in ("costnature", "idlebase", "idlefine", "betabase", "betafine"):
            times = [float(r["frame_ms"]) for r in rows]
            print(build, shot, "max ms", max(times), "over 16.67 ms", sum(t > 16.67 for t in times))
    sys.path.insert(0, str(HERE.parent / "material-review"))
    from report import report
    report(HERE / "frames.csv")


if __name__ == "__main__":
    compare_cameras()
    distance_run()
    roots()
    nature()
    thaw()
    profile()
