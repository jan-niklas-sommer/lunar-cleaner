import unittest

from decisions import review


class DecisionTests(unittest.TestCase):
    def group(self, name, material):
        return {"GLB": f"art/claude-cozy/{name}_lod0.glb", "material": material,
                "source": "maps", "alpha": "OPAQUE"}

    def test_only_transparent_collider_is_omitted(self):
        item = self.group("infrastructure/base/models/homebase", "collider_hidden")
        item.update(alpha="BLEND", RGBA="1,1,1,0")
        self.assertEqual(review(item, None, {})[0], "unsichtbar")
        for field, value in [("alpha", "OPAQUE"), ("RGBA", "1,1,1,0.2")]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                review({**item, field: value}, None, {})

    def test_spoke_uv_flag_is_not_the_rim_or_a_boat_seat(self):
        for part, material, action in [
            ("handkarren", "Holz2", "behalten"), ("handkarren", "Wood", "Übergabe Claude"),
            ("ruderboot", "Wood", "behalten"), ("ruderboot", "Tank", "Übergabe Claude"),
        ]:
            item = self.group(f"villages/details/{part}", material)
            with self.subTest(part=part, material=material):
                self.assertEqual(review(item, None, {})[0], action)

    def test_nature_requires_exact_lod_witness(self):
        item = self.group("nature/trees/birch_b", "Birke")
        with self.assertRaises(KeyError):
            review(item, None, {("trees/birch_b", "1"): "family-37-1"})
        sites = {("trees/birch_b", "0"): "family-37-0"}
        self.assertEqual(review(item, None, sites)[3], "nature-0.jpg#family-37-0")


if __name__ == "__main__":
    unittest.main()
