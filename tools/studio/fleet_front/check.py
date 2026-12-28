"""Focused GLB contract check. Run python -B tools/studio/fleet_front/check.py."""
import math
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "art/waldflotte/front"))
from build import BUDGETS, OUT, lod, modules, verify_originals


def geometry(source):
    doc, _ = source
    nodes, clouds = {}, {}

    def visit(i, origin):
        node = doc["nodes"][i]
        label = node["name"]
        at = tuple(a + b for a, b in zip(origin, node["translation"]))
        assert label not in nodes, label
        nodes[label] = at
        if "mesh" in node:
            clouds[label] = [tuple(a + b for a, b in zip(at, pos))
                             for part in doc["meshes"][node["mesh"]]["primitives"]
                             for pos in lod.read(source, part["attributes"]["POSITION"])]
        for child in node.get("children", []):
            visit(child, at)

    for root in doc["scenes"][doc["scene"]]["nodes"]:
        visit(root, (0, 0, 0))
    return nodes, clouds


def check_model(name):
    _, (w, y, z), middle, aux = modules.FLEET[name]
    old = lod.load(ROOT / "assets/models/e226" / f"{name}_lod0.glb")
    old_nodes, _ = geometry(old)
    first = lod.load(OUT / f"{name}_lod0.glb")
    for level, budget in enumerate(BUDGETS):
        path = OUT / f"{name}_lod{level}.glb"
        lod.check(first, path, budget)
        nodes, clouds = geometry(lod.load(path))
        for key, original in old_nodes.items():
            if key.startswith(("Joint_Beam_", "Joint_Nozzle_")):
                assert key not in nodes, key
            elif key not in ("Nozzle", "Effect", "NozzlePivot", "Seat_Helper"):
                assert nodes[key] == original, key
        for key, expected in {
            "Heat_Front": (0, y, middle), "Heat_Front_L": (-w, y, z),
            "Heat_Front_R": (w, y, z), "Heat_Aux": aux,
        }.items():
            assert nodes[key] == expected, key
        assert nodes["Seat_Helper"][0] == -nodes["Seat_Driver"][0]
        front = clouds["Front_Heat"]
        device, = [points for key, points in clouds.items() if key.startswith("Aux_")]
        # Boiler insulation belongs on the tank behind the cab.
        fit = front + [v for v in device if v[2] < 0.]
        width = [v[0] for v in front]
        assert math.isclose(max(width), w, abs_tol=1e-6)
        assert math.isclose(min(width), -w, abs_tol=1e-6)
        assert max(abs(p[0]) for p in fit) <= w + 1e-6
        bottom, aft = min(p[1] for p in fit), max(p[2] for p in fit)
        floor = min(v[1] for points in clouds.values() for v in points)
        assert bottom > 0 and abs(round(floor - (-.39 if name == "hovercraft" else 0.), 6)) <= .005
        # Bound each wheel by its full roll + yaw envelope. A positive gap
        # on just one axis proves separation for every steering angle.
        clear = {}
        for key, points in clouds.items():
            if key.startswith(("Joint_Wheel_", "Joint_Steer_")):
                _, hub, axle = nodes[key]
                if key.startswith("Joint_Wheel_"):
                    assert abs(min(p[1] for p in points)) <= .005, (path, key)
                radius = max(math.dist(v, nodes[key]) for v in points)
                gap = max(axle - radius - aft, bottom - hub - radius)
                if key.startswith("Joint_Steer_"):
                    gap = axle - max(math.hypot(v[0]-nodes[key][0], v[2]-axle) for v in points) - aft
                clear[key] = gap
            elif key == "Joint_Propeller" and nodes[key][2] < 0:
                clear[key] = min(p[2] for p in fit) - max(p[2] for p in points)
        assert all(gap > 0 for gap in clear.values()), clear
        print(f"  width {max(width)-min(width):.3f}, bottom {bottom:.4f}, ground {floor:.4f} m",
              {k: round(v, 3) for k, v in clear.items()})


if __name__ == "__main__":
    verify_originals()
    for model in modules.FLEET:
        check_model(model)
