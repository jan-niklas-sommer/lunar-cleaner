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


# These are the authored attachment dimensions in metres. Runtime actuation
# limits and the effect footprint are separate from this construction check.
RIGS = {
    "buschflugzeug": ((0, .655, -1.605), -.195, (0, -.168, 0), 54),
    "unimog": ((0, 3.27, -1.15), 1.18, (0, 0, -.928), -42),
    "hovercraft": ((0, 2.85, -1.65), 1.12, (0, 0, -.73), -42),
}


def rig_clearance(name, graph, nodes, clouds):
    by_name = {n["name"]: n for n in graph}
    yaw, tilt_y, socket, stop = RIGS[name]

    def child(parent, label, offset):
        n = by_name[label]
        assert label in {graph[i]["name"] for i in by_name[parent]["children"]}
        assert tuple(n["translation"]) == offset, label
        assert not {"matrix", "rotation", "scale"} & n.keys(), label

    child("Ground", "Joint_HeatYaw", yaw)
    child("Joint_HeatYaw", "Joint_HeatPitch", (0, tilt_y, 0))
    sockets = {"Heat_Aux": socket}
    if name == "hovercraft":
        sockets.update(Heat_Aux_L=(-.61, 0, -.73), Heat_Aux_R=(.61, 0, -.73))
    assert {k for k in nodes if k.startswith("Heat_Aux")} == set(sockets)
    head, = [k for k in clouds if k.startswith("Aux_")]
    assert head in {graph[i]["name"] for i in by_name["Joint_HeatPitch"]["children"]}
    for key, outlet in sockets.items():
        child("Joint_HeatPitch", key, outlet)
        if name != "hovercraft" or key != "Heat_Aux":
            assert min(math.dist(nodes[key], p) for p in clouds[head]) < .24, (name, key)
    # Bound the entire yaw sweep by a circular envelope. Pitch is sampled at
    # one-degree steps, adding the possible travel to the nearest sample.
    pivot = nodes["Joint_HeatPitch"]
    moving = clouds[head] + clouds.get("Joint_HeatPitch", [])
    local = [(x, y-pivot[1], z-pivot[2]) for x, y, z in moving]
    bound = max(math.hypot(y, z) for x, y, z in local)*math.radians(.5)
    low, high, radius = float("inf"), -float("inf"), 0.
    for angle in range(min(stop, 0), max(0, stop)+1):
        a = math.radians(angle)
        c, s = math.cos(a), math.sin(a)
        for x, y, z in local:
            h, d = pivot[1]+y*c-z*s, z*c+y*s
            low, high = min(low, h), max(high, h)
            radius = max(radius, math.hypot(x, d))
    low, high, radius = low-bound, high+bound, radius+bound
    carrier = clouds["Joint_HeatYaw"]
    if name == "buschflugzeug":
        # The underside of the cradle runs at Y=.599. No part of the tilted
        # optic can enter the sole, move back into the luggage pod, or cross
        # the entire swept volume of the steerable nose gear.
        radius = max(radius, max(math.hypot(x, z-pivot[2]) for x, y, z in carrier))
        assert low > .274 and high < .599, (low, high)
        assert pivot[2] + radius < -1.12
        for key in ("Joint_Wheel_N", "Joint_Steer_N"):
            axle = nodes[key][2]
            r = max(math.hypot(x, z-axle) for x, y, z in clouds[key])
            assert pivot[2] - radius > axle + r
    else:
        assert low > (3.4 if name == "unimog" else 3.1), low
        # The return lines are attached to the fixed base, never the head.
        line, = [k for k in clouds if k.startswith("Feed_")]
        assert max(y for x, y, z in clouds[line]) < low
        assert pivot[2]+radius < 1.0
    print(f"  pitch {stop:+} deg, swept head height [{low:.3f}, {high:.3f}] m, radius {radius:.3f} m")
    return moving


def check_model(name):
    old = lod.load(ROOT / "assets/models/e226" / f"{name}_lod0.glb")
    old_nodes, _ = geometry(old)
    first = lod.load(OUT / f"{name}_lod0.glb")
    for level, budget in enumerate(BUDGETS):
        path = OUT / f"{name}_lod{level}.glb"
        lod.check(first, path, budget)
        source = lod.load(path)
        nodes, clouds = geometry(source)
        assert nodes["Seat_Helper"][0] == -nodes["Seat_Driver"][0]
        for key, points in clouds.items():
            if key.startswith("Joint_Wheel_"):
                assert abs(min(p[1] for p in points)) <= .005, (path, key)
        for key, original in old_nodes.items():
            if key.startswith(("Joint_Beam_", "Joint_Nozzle_")):
                assert key not in nodes, key
            elif key not in ("Nozzle", "Effect", "NozzlePivot", "Seat_Helper"):
                assert nodes[key] == original, key
        if name == "gelaendewagen":
            assert not any(key.startswith(("Heat_", "Front_", "Aux_", "Nozzle", "Effect", "Feed_", "Joint_Heat"))
                           for key in nodes)
            continue
        _, middle, _ = modules.FLEET[name]
        graph = source[0]["nodes"]
        ground = next(n for n in graph if n["name"] == "Ground")
        attached = {graph[i]["name"] for i in ground["children"]}
        expected = {"Heat_Front": middle}
        if name == "buschflugzeug":
            w, y, z = modules.PLANE_TIP
            expected.update(Heat_Front_L=(-w, y, z), Heat_Front_R=(w, y, z))
        assert {k for k in nodes if k.startswith("Heat_Front")} == set(expected)
        for key, at in expected.items():
            n = next(n for n in graph if n["name"] == key)
            assert key in attached and nodes[key] == at, key
            assert not {"matrix", "rotation", "scale"} & n.keys(), key
        front = clouds["Front_Heat"]
        device = rig_clearance(name, graph, nodes, clouds)
        fit = [v for key, cloud in clouds.items() if key.startswith("Front_") for v in cloud]
        width = [v[0] for v in front]
        if name == "buschflugzeug":
            assert math.isclose(max(width), w, abs_tol=1e-6)
            assert math.isclose(min(width), -w, abs_tol=1e-6)
            assert max(abs(p[0]) for p in fit) <= w + 1e-6
        else:
            # One central glazing, narrower than the tow eyes and set back
            # from the leading edge of the bumper hardware or rubber apron.
            assert len(front) == len(fit) and max(map(abs, width)) < .28
            assert min(math.dist(middle, p) for p in front) < .045
            assert min(p[2] for p in front) > middle[2]
            assert max(p[2] for p in front if p[1] < .74 or name == "unimog") > (
                -3.21 if name == "unimog" else -3.80)
            assert min(p[1] for p in front) > (.9 if name == "unimog" else .4)
        bottom, aft = min(p[1] for p in fit), max(p[2] for p in fit)
        floor = min(v[1] for points in clouds.values() for v in points)
        assert bottom > 0 and abs(round(floor - (-.39 if name == "hovercraft" else 0.), 6)) <= .005
        # Bound each wheel by its full roll + yaw envelope. A positive gap
        # on just one axis proves separation for every steering angle.
        clear = {}
        for key, points in clouds.items():
            if key.startswith(("Joint_Wheel_", "Joint_Steer_")):
                _, hub, axle = nodes[key]
                radius = max(math.dist(v, nodes[key]) for v in points)
                gap = max(axle - radius - aft, bottom - hub - radius)
                if key.startswith("Joint_Steer_"):
                    gap = axle - max(math.hypot(v[0]-nodes[key][0], v[2]-axle) for v in points) - aft
                clear[key] = gap
                # Include the entire swept wheel envelope when checking the
                # separate elevated device or the pod between the wheels.
                clearance = min(math.dist(p, nodes[key]) for p in device) - radius
                if key.startswith("Joint_Steer_"):
                    clearance = min(math.hypot(p[0]-nodes[key][0], p[2]-axle) for p in device) - max(
                        math.hypot(p[0]-nodes[key][0], p[2]-axle) for p in points)
                clear[key + "/aux"] = clearance
            elif key == "Joint_Propeller" and nodes[key][2] < 0:
                clear[key] = min(p[2] for p in fit) - max(p[2] for p in points)
        assert all(gap > 0 for gap in clear.values()), clear
        print(f"  width {max(width)-min(width):.3f}, bottom {bottom:.4f}, ground {floor:.4f} m",
              {k: round(v, 3) for k, v in clear.items()})


if __name__ == "__main__":
    verify_originals()
    for model in modules.FLEET:
        check_model(model)
