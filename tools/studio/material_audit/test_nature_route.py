import unittest

from nature_route import plan
from runtime import plant_contract


class NatureTests(unittest.TestCase):
    def setUp(self):
        self.stem = "groundcover/models/fern"
        self.path = "forest/claude/nature/" + self.stem + "_lod0.glb"
        self.inventory = {self.path: [{"status": "trace"}]}
        self.record = f"NATURE_FRAME family-00-0 {self.path} total=2 candidates=2\n"

    def test_requires_complete_placed_instance(self):
        counts = {self.path: 2}
        self.assertEqual(plant_contract(self.record, self.inventory, counts), 1)
        for log in ["", self.record * 2, self.record.replace("candidates=2", "candidates=1"),
                    self.record.replace("family-00-0", "family-00-1"),
                    self.record.replace("lod0", "lod1")]:
            with self.subTest(log=log), self.assertRaises(ValueError):
                plant_contract(log, self.inventory, counts)

    def test_reserve_does_not_hide_unvisited_layout_plant(self):
        self.inventory["forest/claude/nature/fern_lod1.glb"] = [{"status": "layout"}]
        with self.assertRaisesRegex(ValueError, "Missing nature witnesses"):
            plant_contract(self.record, self.inventory, {self.path: 2})

    def test_three_distances_even_for_small_tall_mushrooms(self):
        models = {self.stem: {"hoehe_radius_fuss": [[3.83, 1.59, -0.02]]}}
        site = f"NATURE_SITE {self.stem} false 2 0 1 0.1"
        with self.assertRaisesRegex(ValueError, "Unmatched plant sites"):
            list(plan("", models))
        route = list(plan(site, models))
        self.assertEqual([int(row.split()[4]) for row in route], [2, 1, 0])
        x, y, z, tx, _, tz = map(float, route[-1].split()[5:11])
        self.assertLess(((x-tx)**2 + (z-tz)**2 + y*y)**0.5 / 0.1, 7.5)


if __name__ == "__main__":
    unittest.main()
