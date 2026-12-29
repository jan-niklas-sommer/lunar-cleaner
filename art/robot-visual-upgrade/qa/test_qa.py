"""Fokussierte positive und negative Proben für die Geometrieprüfung."""

import sys
import unittest
from copy import deepcopy
from pathlib import Path

import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from check import (
    BOTS,
    anchors,
    model_info,
    primitive,
    read_glb,
    status_exposure,
    tread_textures,
)
from contact import Surface, disconnected, parallel_faces, topology
from motion import (
    belt_clearance,
    minimum_height,
    mount,
    outlet_radius,
    radial_bound,
    rear_z,
    rx,
    ry,
    sideways_radius,
)


def cube(offset=(0, 0, 0)):
    points = np.array([[x, y, z] for x in (0.0, 1.0) for y in (0.0, 1.0) for z in (0.0, 1.0)])
    faces = [
        [0, 1, 3],
        [3, 2, 0],
        [4, 6, 7],
        [7, 5, 4],
        [0, 4, 5],
        [5, 1, 0],
        [2, 3, 7],
        [7, 6, 2],
        [0, 2, 6],
        [6, 4, 0],
        [1, 5, 7],
        [7, 3, 1],
    ]
    return points[faces] + offset


class GeometryChecks(unittest.TestCase):
    def test_islands_and_winding(self):
        a = cube()
        groups, failures = topology(a)
        self.assertEqual(len(set(groups)), 1)
        self.assertFalse(any(failures.values()))
        self.assertGreater(topology(a[:-1])[1]["unmatched_edges"], 0)
        self.assertGreater(topology(a[:, ::-1])[1]["inverted_or_flat_islands"], 0)
        bad = topology(np.concatenate([a, a[:1]]))[1]
        self.assertGreater(bad["duplicate_triangles"], 0)
        self.assertGreater(bad["repeated_halfedges"], 0)

    def test_attachment_vs_penetration(self):
        a, b = Surface(cube()), Surface(cube([0.1, 0.2, 0.3]))
        self.assertTrue(a.attached(b))
        self.assertGreater(len(a.crossings(b)), 0)
        c = Surface(cube([1, 0, 0]))
        self.assertTrue(a.attached(c))
        self.assertEqual(len(a.crossings(c)), 0)
        self.assertFalse(a.attached(Surface(cube([1.001, 0, 0]))))
        far = Surface(cube([2.01, 0, 0]))
        self.assertEqual(len(disconnected([a, c, far])), 1)

    def test_coplanar_faces(self):
        a = cube()[:1]
        for offset, expected in (([0, 0.1, 0.1], 1), ([0, 2, 2], 0), ([0.001, 0, 0], 0)):
            p = np.concatenate([a, a + offset])
            self.assertEqual(len(list(parallel_faces(p, np.array([0, 1])))), expected)

    def test_isolated_bearing_permissions(self):
        for name, inside, outside in (
            ("hinge", [0.07, 0.01, 0], [0.07, 0.03, 0]),
            ("fork", [0, 0.14, 0.01], [0.08, 0.14, 0.01]),
            ("axle", [-0.34, 0, 0], [-0.34, 0, 0.05]),
            ("suspension", [0.1, 0.37, 0.1], [0.25, 0.37, 0.1]),
            ("eyelid", [0, 0.01, 0], [0, 0.01, 0.04]),
        ):
            self.assertEqual(mount(np.array([inside, outside]), name).tolist(), [True, False])

    def test_pitch_interior_extremum(self):
        # Am Anschlag frei, in der Mitte Bodendurchtritt.
        points = np.array([[0, -0.19, -0.151]])
        self.assertGreater((points @ rx(-75).T)[0, 1] + 0.24, 0)
        self.assertGreater((points @ rx(9).T)[0, 1] + 0.24, 0)
        self.assertLess(minimum_height(points) + 0.24, 0)

    def test_outlet_on_lip_axis(self):
        rim = np.array([[1.0, 1.0, 0], [-1.0, 1.0, 0], [-1.0, -1.0, 0], [1.0, -1.0, 0]])
        ring = np.concatenate([rim, 2 * rim])
        triangles = np.array([ring[[i, (i + 1) % 4, i + 4]] for i in range(4)])
        self.assertAlmostEqual(outlet_radius(triangles, [0, 0, 0]), 1.0)
        self.assertIsNone(outlet_radius(triangles, [0.002, 0, 0]))
        self.assertIsNone(outlet_radius(triangles, [0, 0, -0.002]))
        self.assertIsNone(outlet_radius(triangles @ rx(2).T, [0, 0, 0]))

    def test_covered_lamp(self):
        lamps = [("Status signal_0", 0, 12)]
        lens = cube([0, 0, 1])
        errors = []
        self.assertEqual(status_exposure(Surface(lens), lamps, errors), 3)
        self.assertFalse(errors)
        covered = Surface(np.concatenate([lens, cube([0, 0, 2.1])]))
        self.assertEqual(status_exposure(covered, lamps, errors), 0)
        self.assertEqual(len(errors), 3)

    def test_bad_tread_frame_and_texture(self):
        d, b, _ = read_glb(BOTS / "arbeitsroboter/kleiner_roboter_lod2.glb")
        mats = {m["name"]: m for m in d["materials"]}
        p = next(
            p for m in d["meshes"] for p in m["primitives"] if d["materials"][p["material"]]["name"] == "Tread"
        )
        primitive(d, b, p, "Tread")
        broken = bytearray(b)
        t = d["accessors"][p["attributes"]["TANGENT"]]
        start = d["bufferViews"][t["bufferView"]].get("byteOffset", 0) + t.get("byteOffset", 0)
        broken[start + 15] ^= 128  # Vorzeichen der Händigkeit ändern
        with self.assertRaisesRegex(ValueError, "bitangent"):
            primitive(d, broken, p, "Tread")
        texture = d["textures"][mats["Tread"]["normalTexture"]["index"]]
        img = d["images"][texture["source"]]
        broken[d["bufferViews"][img["bufferView"]].get("byteOffset", 0) + 18] ^= 1
        with self.assertRaisesRegex(ValueError, "CRC"):
            tread_textures(d, broken, mats)

    def test_tangent_belt(self):
        belt = np.array([[[0.0, 1.0, -1], [1.0, 1.0, 0], [0.0, 1.0, 1]]])
        wheel = np.array([[[0.0, 0.0, 1], [0.0, 1.0, 0], [1.0, 1.0, 0]]])
        center = np.zeros(3)
        self.assertAlmostEqual(belt_clearance(belt, center, wheel), 0)
        self.assertAlmostEqual(belt_clearance(belt - [0, 0.002, 0], center, wheel), -0.002)
        self.assertAlmostEqual(belt_clearance(belt + [0, 0.003, 0], center, wheel), 0.003)

    def test_independent_neighbors(self):
        p = np.array([[-0.05, -0.018, -0.165], [0.05, 0.02, -0.152]])
        bound = sideways_radius(p, 16, True)
        center = np.array([-0.8 / 3, 0.24, -0.63])
        outer = radial_bound(p, center, 16, True)
        back = rear_z(p, 16, True)
        for yaw in range(-16, 17):
            for pitch in range(-75, 10, 4):
                actual = p @ (ry(yaw) @ rx(pitch)).T
                self.assertLessEqual(abs(actual[:, 0]).max(), bound + 1e-10)
                self.assertLessEqual(actual[:, 2].max(), back + 1e-10)
                radius = np.linalg.norm((actual + center)[:, [0, 2]], axis=1).max()
                self.assertLessEqual(radius, outer + 1e-10)

    def test_original_is_not_accepted_as_rig(self):
        for name, scale in (("kleiner_roboter", 1), ("grosser_roboter", 3)):
            file = BOTS / (name + ".glb")
            d, _, _ = read_glb(file)
            self.assertGreater(model_info(file)["triangles"], 0)
            with self.assertRaises(ValueError):
                anchors(d, d, scale)
            moved = deepcopy(d)
            next(n for n in moved["nodes"] if n["name"] == "Effect")["translation"][0] += 0.001
            with self.assertRaisesRegex(ValueError, "Effect"):
                anchors(moved, d, scale)


if __name__ == "__main__":
    result = unittest.TextTestRunner(verbosity=2).run(
        unittest.defaultTestLoader.loadTestsFromTestCase(GeometryChecks)
    )
    if not result.wasSuccessful():
        raise RuntimeError("QA-Selbsttest fehlgeschlagen")
