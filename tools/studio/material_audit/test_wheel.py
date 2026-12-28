"""Regression checks against the two original village handcart deliveries."""
import unittest

import numpy as np

from cart_wheel import measure, rows, triangles


class CartTests(unittest.TestCase):
    def test_jacobian_uses_metric_lengths_not_uv_bounding_boxes(self):
        points = np.array([[0., 0., 0.], [0., 0., 2.], [0., .5, 1.]])
        uv = np.array([[0., 0.], [0., 1.], [1., .5]])
        area, low, high, grain = measure(points, uv, 1024)
        self.assertAlmostEqual(area, .5)
        self.assertAlmostEqual(low, 512)
        self.assertAlmostEqual(high, 2048)
        np.testing.assert_allclose(grain, [0., 0., 1.])

    def test_existing_handoff_points_are_spokes_not_rims(self):
        for lod, index in [(0, 97), (1, 41)]:
            parts = {(key[1], item[0]): key[2:4] for key, item in triangles(lod)}
            self.assertEqual(parts[4, index], ('Holz2', 'spoke_barrel'))
            self.assertEqual(sum(prim == 4 for prim, _ in parts), [464, 384][lod])
            self.assertEqual(sum(prim == 1 for prim, _ in parts), [368, 240][lod])
            rim = [i for (prim, i) in parts if prim == 0]
            self.assertEqual(sorted(rim), list(range(*[(272, 832), (140, 476)][lod])))

    def test_only_spoke_barrels_exceed_four(self):
        for lod in (0, 1):
            parts = {row[3]: row for row in rows(lod)}
            self.assertEqual([name for name, row in parts.items() if row[14] > 4],
                             ['spoke_barrel'])
            self.assertEqual(parts['spoke_barrel'][15], 100.)
            self.assertLess(parts['spoke_barrel'][-1], 0.01)
            self.assertEqual(parts['rim_side_out'][2], 'Wood')
            self.assertEqual(parts['rim_side_out'][17], 1.)
            self.assertLess(parts['rim_outer'][-1], 0.01)
            self.assertAlmostEqual(parts['rim_side_out'][10], 1024/np.sqrt(.9*1.8), places=3)
            self.assertLess(parts['box_long'][-1], 0.01)
            self.assertLess(parts['box_cross'][-1], 0.01)
            area = sum(row[9] for row in parts.values() if row[2] == 'Holz2')
            self.assertAlmostEqual(parts['spoke_barrel'][9]/area*100,
                                   [67.74, 67.91][lod], places=2)


if __name__ == '__main__':
    unittest.main()
