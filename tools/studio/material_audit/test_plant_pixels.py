import unittest

import numpy as np

from nature_route import layout_obstacles
from plant_pixels import difference


class PlantVisibilityTests(unittest.TestCase):
    def test_signed_difference_stable_only(self):
        first = np.zeros((160, 160, 3), dtype=np.uint8)
        omitted = first.copy()
        restored = first.copy()
        omitted[80, 80, 0] = 255
        first[80, 81, 2] = 254
        restored[80, 81, 2] = 255
        omitted[80, 82, 0] = 9  # below threshold
        restored[80, 83, 1] = 2  # unsteady
        omitted[80, 83, 1] = 254
        omitted[15, 80] = 255  # outside the center
        self.assertEqual(difference(first, omitted, restored), (2, 3, 1))

    def test_obscured_or_changed_resolution(self):
        first = np.zeros((160, 160, 3), dtype=np.uint8)
        self.assertEqual(difference(first, first, first), (0, 0, 0))
        with self.assertRaisesRegex(ValueError, "dimensions"):
            difference(first, first[1:], first)

    def test_layout_uses_largest_rotated_footprint(self):
        src = ('Building { model: "hut", x: -9.5, z: 2., xmin: -3., '
               'xmax: 2., zmin: -1., zmax: 4., }')
        self.assertEqual(list(layout_obstacles(src)), [(-9.5, 2., 5.)])
        with self.assertRaisesRegex(ValueError, "bounds"):
            list(layout_obstacles(src.replace("zmin:", "unrecognized:")))


if __name__ == "__main__":
    unittest.main()
