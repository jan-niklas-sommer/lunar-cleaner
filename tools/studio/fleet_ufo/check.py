"""E274 • Fast structural check of the shipped glTF binary, standard library only."""
import json
from math import cos, dist, hypot, isclose, pi
from pathlib import Path
from struct import iter_unpack, unpack_from


ROOT = Path(__file__).resolve().parents[3]
ASSETS = ROOT / "assets/models/waldflotte/ufo"
ANCHORS = {
    "Heat_Down": [0, 0, 0],
    "Seat_Driver": [-.56, 2.08, 0],
    "Seat_Helper": [.56, 2.08, 0],
    "Camera": [-.56, 2.86, -.16],
    "Joint_Halo": [0, .27, 0],
}


def check(path):
    data = path.read_bytes()
    assert unpack_from("<4sII", data) == (b"glTF", 2, len(data))
    size, kind = unpack_from("<I4s", data, 12)
    assert kind == b"JSON"
    doc = json.loads(data[20:20+size])
    assert not doc.get("images") and len(doc["buffers"]) == 1
    buf = memoryview(data)[28+size:]
    assert unpack_from("<I4s", data, 20+size) == (len(buf), b"BIN\0")

    def read(index, fmt):
        accessor = doc["accessors"][index]
        view = doc["bufferViews"][accessor["bufferView"]]
        start = view["byteOffset"]
        result = list(iter_unpack(fmt, buf[start:start+view["byteLength"]]))
        assert len(result) == accessor["count"]
        return result

    nodes = doc["nodes"]
    assert doc["scenes"][doc["scene"]]["nodes"] == [0]
    assert nodes[0]["name"] == "Ground" and nodes[0]["translation"] == [0, 0, 0]
    assert {nodes[i]["name"]: nodes[i]["translation"] for i in nodes[0]["children"]} == ANCHORS
    assert all(not set(n).intersection(("matrix", "scale", "rotation")) for n in nodes)
    materials = {m["name"] for m in doc["materials"]}
    assert {"Glass", "Amber", "Aqua", "Heat_Lens"}.issubset(materials)
    triangles = 0
    bounds = []
    moving = []
    socket = []
    for node in nodes:
        if "mesh" not in node:
            continue
        mesh = doc["meshes"][node["mesh"]]
        for prim in mesh["primitives"]:
            positions = read(prim["attributes"]["POSITION"], "<3f")
            normals = read(prim["attributes"]["NORMAL"], "<3f")
            assert len(normals) == len(positions)
            assert all(isclose(hypot(*v), 1., abs_tol=.0001) for v in normals)
            indices = [i for i, in read(prim["indices"], "<I")]
            assert max(indices) < len(positions) and len(indices) % 3 == 0
            triangles += len(indices)//3
            for i in range(0, len(indices), 3):
                a, b, c = (positions[j] for j in indices[i:i+3])
                assert min(dist(a, b), dist(b, c), dist(c, a)) > 1e-6
            for x, y, z in positions:
                y += node["translation"][1]
                radius = hypot(x, z)
                assert radius <= 5.20001 and -.00001 <= y <= 3.74001
                bounds.append((radius, y))
                if node["name"] == "Joint_Halo":
                    moving.append((radius, y))
                elif y <= .501:
                    socket.append((radius, y))
    assert isclose(max(bounds)[0], 5.2, abs_tol=.00001)
    assert isclose(max(h for _, h in bounds), 3.74, abs_tol=.00001)
    assert (0, 0) in bounds
    assert any(dist(p, (1.2, .174)) < .00001 for p in socket)
    # Minimum angular tessellation is 48. Include its chord sagitta at any
    # relative yaw, rather than sampling a few rotor angles at rest.
    sag = cos(pi/48)
    inner = min(r for r, _ in moving)*sag - max(r for r, _ in socket if r < 1.8)
    outer = min(r for r, _ in socket if r > 1.8)*sag - max(r for r, _ in moving)
    axial = min(y for r, y in socket if abs(y-.5) < .001) - max(y for _, y in moving)
    assert min(inner, outer) > .035 and axial > .0099
    print(f"{path.name}: {triangles} triangles, {len(materials)} materials, "
          f"radial clearance >= {1000*min(inner, outer):.1f} mm, axial {1000*axial:.1f} mm")
    return triangles


if __name__ == "__main__":
    counts = [check(ASSETS / f"ufo_lod{i}.glb") for i in range(3)]
    assert counts[0] > counts[1] > counts[2]
