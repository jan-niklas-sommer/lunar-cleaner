#!/usr/bin/env python3
"""Small synthetic E281 geometry contracts. No real assets, Git or GPU."""
import math
import re
import struct
import unittest
from unittest.mock import patch

import forest_owner_tree_geometry as geo


def box(label, x, z, bottom, top, half):
    v = [
        (x-half, bottom, z-half), (x+half, bottom, z-half),
        (x+half, bottom, z+half), (x-half, bottom, z+half),
        (x-half, top, z-half), (x+half, top, z-half),
        (x+half, top, z+half), (x-half, top, z+half),
    ]
    faces = (
        (0, 1, 2), (0, 2, 3), (4, 6, 5), (4, 7, 6),
        (0, 4, 5), (0, 5, 1), (1, 5, 6), (1, 6, 2),
        (2, 6, 7), (2, 7, 3), (3, 7, 4), (3, 4, 0),
    )
    return [(label, tuple(v[k] for k in face)) for face in faces]


def triangle_scene():
    """Root -> geometry ancestry, not material-name heuristics."""
    buf = struct.pack("<9f3H", 0., 1., 0., 1., 1., 0., 0., 1., 1., 0, 1, 2)
    primitive = {"attributes": {"POSITION": 0}, "indices": 1}
    doc = {
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"name": "Ground", "children": [1, 2]},
            {"name": "Holz", "children": [3]},
            {"name": "Laub", "children": [4]},
            {"name": "Art / Holz", "mesh": 0},
            {"name": "Art / Laub", "mesh": 1},
        ],
        "meshes": [{"primitives": [primitive]}, {"primitives": [primitive]}],
        "accessors": [
            {"type": "VEC3", "componentType": 5126, "bufferView": 0, "count": 3},
            {"type": "SCALAR", "componentType": 5123, "bufferView": 1, "count": 3},
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 6},
        ],
    }
    return doc, buf


class OwnerTreeGeometryTests(unittest.TestCase):
    def test_exact_ancestry_classification_and_transform_guard(self):
        doc, buf = triangle_scene()
        self.assertEqual([label for label, _ in geo.geometry_triangles(doc, buf)],
                         [geo.WOOD, geo.FOLIAGE])
        doc["nodes"][2]["translation"] = [0, .1, 0]
        with self.assertRaisesRegex(ValueError, "transform"):
            geo.geometry_triangles(doc, buf)

    def test_dead_wood_has_no_canopy_not_a_fallback(self):
        doc, buf = triangle_scene()
        doc["nodes"][2].pop("children")
        doc["nodes"].pop()
        doc["meshes"].pop()
        triangles = geo.geometry_triangles(doc, buf)
        self.assertEqual([label for label, _ in triangles], [geo.WOOD])
        slots = geo.measure_slots(triangles, [[0., 1., 0.]])
        self.assertEqual([r["status"] for r in slots], ["unsupported_no_canopy"]*3)

    def test_preference_height_is_not_authoritative_and_fixed_lods_fail_closed(self):
        wood = box(geo.WOOD, 0, 0, -.2, 2., .1)
        foliage = box(geo.FOLIAGE, 1., 0, 1., 1.2, .23)
        slots = geo.measure_slots(wood + foliage, [[1., 99., 0.]])
        self.assertEqual(slots[0]["status"], "supported")
        self.assertEqual(slots[0]["base_xyz_m"], [1., 1.03, 0.])
        self.assertLess(slots[0]["radius_m"], .05)
        self.assertEqual(slots[1]["status"], "unsupported_no_author_preference")
        self.assertEqual(geo.verify_fixed_slots(wood + foliage, slots)[0]["status"], "supported")
        moved = box(geo.FOLIAGE, 1., 0, 1.4, 1.6, .23)
        self.assertEqual(geo.verify_fixed_slots(wood + moved, slots)[0]["status"],
                         "unsupported_same_base_at_lod")

    def test_real_wood_overlap_rejects_fixed_slot(self):
        foliage = box(geo.FOLIAGE, 1., 0, 1., 1.2, .23)
        slot = {"slot": 0, "status": "supported", "base_xyz_m": [1., 1.03, 0.],
                "radius_m": .039}
        wood = box(geo.WOOD, 1., 0, .7, .85, .08)
        self.assertEqual(geo.verify_fixed_slots(wood + foliage, [slot])[0]["status"],
                         "unsupported_same_base_at_lod")

    def test_grounded_open_bottom_no_unique_vertical_origin_ray(self):
        # The authored root can start at Ground itself, have no origin vertex,
        # and have no bottom cap. Positive closed sections still prove it.
        trunk = box(geo.WOOD, 0., 0., 0., 2.4, .15)[2:]
        canopy = box(geo.FOLIAGE, 1., 0., 1., 1.2, .23)
        result = geo.trunk_diagnostic(trunk + canopy, "conifers/pine_a")
        self.assertEqual(result["status"], "candidate_banded_collision_measured")
        support = result["ground_support"]
        self.assertTrue(support["origin_in_ground_support_hull"])
        self.assertAlmostEqual(support["basal_extent_m"], math.sqrt(2.)*.15)
        self.assertEqual(geo.trunk_diagnostic(canopy, "conifers/pine_a")["status"],
                         "unsupported_ground_support")

    def test_multi_root_and_branch_gap_keep_actual_separate_footprints(self):
        from forest_owner_tree_collision import CELL_M, cells_from
        # Two actual trunk shells, not a fictional central radius. A detached
        # low branch does not fill the empty XZ area between it and the trunk.
        roots = box(geo.WOOD,-.10,0.,0.,2.4,.15)[2:] + box(geo.WOOD,.10,0.,0.,2.4,.15)[2:]
        branch = box(geo.WOOD,1.50,0.,.85,1.20,.12)
        result = geo.trunk_diagnostic(roots+branch,"conifers/pine_sapling")
        self.assertEqual(result["status"],"candidate_banded_collision_measured")
        self.assertEqual(result["global_scale_min_max"],[.48,.48])
        self.assertEqual(result["ground_support"]["rooted_components"],2)
        band = next(b for b in result["bands"] if b["band"]==6)
        cells = cells_from(band["spans"])
        self.assertIn((0,0),cells)
        self.assertIn((math.floor(1.50/CELL_M),0),cells)
        self.assertNotIn((math.floor(.75/CELL_M),0),cells)
        united=geo.union_collision([result]*3)
        self.assertEqual(united["status"],"candidate_stable_lod_union_measured")
        self.assertTrue(all(b["union_extra_cells_vs_lod"]==[0,0,0] for b in united["bands"]))
        self.assertEqual(geo.union_collision([result,result,{"status":"unsupported"}])["status"],
                         "unsupported_one_or_more_lods")

    def test_ambiguous_open_branch_is_not_accepted_solid(self):
        trunk=box(geo.WOOD,0.,0.,-.2,2.4,.15)
        open_branch=box(geo.WOOD,1.5,0.,.85,1.2,.12)[4:10]
        result=geo.trunk_diagnostic(trunk+open_branch,"trees/frost_willow_b")
        self.assertEqual(result["global_scale_min_max"],[.54,.54])
        self.assertEqual(result["status"],"unsupported_open_sections")
        self.assertTrue(any(b["unclosed_boundary_components"] for b in result["bands"]))

    def test_scale_and_body_terms_match_native_global_sources(self):
        from forest_owner_tree_collision import GLOBAL_SCALE_CAP, STAND_BODY, CROUCH_BODY, STEP
        root=geo.ROOT
        species=(root/"src/forest_planet/global_decor_render.rs").read_text(encoding="utf-8")
        actual={stem:float(v) for stem,v in re.findall(r'species\("([^"]+)",\s*([0-9.]+)\)',species)}
        self.assertEqual({k:actual[k] for k in geo.OWNER_TREE_STEMS},GLOBAL_SCALE_CAP)
        layout=(root/"src/forest_planet/layout.rs").read_text(encoding="utf-8")
        self.assertIn("scale_hint: 0.80 + 0.45 *",layout)
        movement=(root/"examples/forest_planet_global_play.rs").read_text(encoding="utf-8")
        for name,value in (("stand_body_m",STAND_BODY),("crouch_body_m",CROUCH_BODY),("step_height_m",STEP)):
            self.assertEqual(float(re.search(name+r':\s*([0-9.]+)',movement)[1]),value)

    @patch.object(geo.subprocess, "check_output", side_effect=["a"*40, b"wrong bytes"])
    def test_pinned_payload_identity_rejects_unverified_blob(self, _mock):
        with self.assertRaisesRegex(ValueError, "payload mismatch"):
            geo.git_blob(geo.OWNER_TREE_SOURCE + "manifest.json")


if __name__ == "__main__":
    unittest.main()
