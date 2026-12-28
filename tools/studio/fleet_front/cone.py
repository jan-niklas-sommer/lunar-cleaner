"""Measure unobstructed straight jet angles against the exported fleet.

Optional offline diagnostic, using Blender's bundled Python and NumPy:
python -B tools/studio/fleet_front/cone.py --unimog .24 --hovercraft .20

Arguments are transverse VFX radii in metres. This does not set gameplay
limits or account for later widening and bending of the particle plume.
"""
import argparse
import math

import numpy as np

from check import BUDGETS, OUT, geometry, lod


def profile(name, level, radius):
    source = lod.load(OUT / f"{name}_lod{level}.glb")
    doc = source[0]
    nodes, _ = geometry(source)
    pivot = np.array(nodes["Joint_HeatPitch"])
    # The full space between the two outlets also covers converging jets.
    half_width = radius + max(abs(v[0]) for k, v in nodes.items() if k.startswith("Heat_Aux"))
    triangles = []
    for node in doc["nodes"]:
        if "mesh" not in node or node["name"].startswith(("Aux_", "Joint_Heat")):
            continue
        for part in doc["meshes"][node["mesh"]]["primitives"]:
            positions = np.array(lod.read(source, part["attributes"]["POSITION"]))
            indices = np.array(lod.read(source, part["indices"])).reshape(-1, 3)
            triangles.append(positions[indices] + nodes[node["name"]] - pivot)
    body = np.concatenate(triangles)
    radial = np.hypot(body[:, :, 0], body[:, :, 2]).max(axis=1)
    # Reserve lateral and longitudinal drift to the nearest sampled heading.
    step = math.radians(.5)
    half_width += math.ceil(1000 * radial.max() * step) / 1000
    radius += math.ceil(1000 * half_width * step) / 1000
    # Ignore surfaces below even the steepest permitted trajectory.
    tilt = math.radians(42)
    body = body[-body[:, :, 1].max(axis=1) <= radial*math.tan(tilt) + radius/math.cos(tilt)]
    vertices = np.unique(body.reshape(-1, 3), axis=0)
    x, y, z = vertices.T
    start = body.reshape(-1, 3)
    sx, sy, sz = start.T
    dx, dy, dz = (np.roll(body, 1, axis=1).reshape(-1, 3) - start).T

    def minimum(below, ahead):
        angle = np.arctan2(below, ahead)
        pad = np.arcsin(np.minimum(1., radius / np.hypot(below, ahead)))
        return np.min(angle - pad, initial=np.pi/2)

    def limit(heading):
        s, c = math.sin(heading), math.cos(heading)
        inside = np.abs(x*c + z*s) <= half_width
        result = minimum(-y[inside], x[inside]*s - z[inside]*c)
        # A triangle may cross the corridor without a vertex inside it.
        # For a fixed elevation the separation is linear along each edge.
        offset, delta = sx*c + sz*s, dx*c + dz*s
        for edge in (-half_width, half_width):
            hit = (offset-edge)*(offset+delta-edge) < 0
            t = (edge-offset[hit]) / delta[hit]
            below = -(sy[hit] + dy[hit]*t)
            ahead = (sx[hit] + dx[hit]*t)*s - (sz[hit] + dz[hit]*t)*c
            result = min(result, minimum(below, ahead))
        return math.degrees(result)

    return [min(limit(a), limit(-a)) for a in np.radians(np.arange(181))]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--unimog", required=True, type=float)
    parser.add_argument("--hovercraft", required=True, type=float)
    for model, aperture in vars(parser.parse_args()).items():
        if not math.isfinite(aperture) or aperture <= 0:
            parser.error("Expected a finite positive radius in metres")
        angles = np.min([profile(model, i, aperture) for i in range(len(BUDGETS))], axis=0)
        print(model, "absolute yaw (deg), conservative depression (deg)")
        for i in range(0, 181, 5):
            print(f"{i:3}..{min(i+4, 180):3}: {np.min(angles[i:i+5]):.2f}")
