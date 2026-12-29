#!/usr/bin/env python3
"""Tiny synthetic source-policy tests; no Git, assets, staging, or renderer."""
import hashlib
import unittest
from dataclasses import replace

import forest_owner_tree_bank as bank


def blob_oid(data):
    return hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest()


def inventories():
    original = {
        bank.ORIGINAL_NATURE_SOURCE + f"{stem}_lod{lod}.glb": "a" * 40
        for stem in (*bank.OWNER_TREE_STEMS, *(f"understory/family_{i:02}" for i in range(31)))
        for lod in range(3)
    }
    pinned = {path: blob_oid(path.encode("ascii")) for path in bank.PINNED_TREE_SOURCES}
    pinned.update({
        bank.OWNER_TREE_MATERIAL_SOURCE + name: blob_oid(name.encode("ascii"))
        for name in bank.OWNER_TREE_TEXTURE_FILES
    })
    # Real pin also includes non-tree art and additional materials.
    pinned[bank.OWNER_TREE_SOURCE + "groundcover/family_lod0.glb"] = "b" * 40
    pinned[bank.OWNER_TREE_MATERIAL_SOURCE + "unapproved.png"] = "c" * 40
    return original, pinned


class OwnerTreeBankTests(unittest.TestCase):
    def setUp(self):
        self.original, self.pinned = inventories()
        self.plan = bank.plan_owner_trees(self.original, self.pinned)
        self.model = self.plan[bank.OWNER_TREE_RUNTIME + "trees/birch_a_lod0.glb"]

    def document(self, _model):
        return {"buffers": [{"byteLength": 128}],
                "images": [{"uri": f"../../texturen/{name}"}
                           for name in bank.OWNER_TREE_TEXTURE_FILES]}

    def test_exact_plan_39_models_15_aliases_and_93_survivors(self):
        self.assertEqual(len(self.plan), 54)
        models = [a for a in self.plan.values() if a.runtime_path.endswith(".glb")]
        textures = [a for a in self.plan.values() if a.runtime_path.endswith(".png")]
        self.assertEqual(len(models), 39)
        self.assertEqual(len(textures), 15)
        self.assertEqual(len(self.original.keys() - bank.ORIGINAL_TREE_SOURCES), 93)
        self.assertTrue(all(a.source_commit == bank.OWNER_TREE_COMMIT for a in self.plan.values()))
        self.assertEqual(set(a.source_path for a in models), bank.PINNED_TREE_SOURCES)
        self.assertEqual([*self.plan], sorted(self.plan))
        self.assertTrue(all(a.manifest_key == a.runtime_path for a in textures))
        self.assertTrue(all(a.manifest_key == a.source_path for a in models))
        self.assertEqual(len({a.manifest_key.casefold() for a in self.plan.values()}), 54)
        self.assertEqual(self.plan, bank.plan_owner_trees(dict(reversed(list(self.original.items()))),
                                                         dict(reversed(list(self.pinned.items())))))

    def test_wrong_revision_and_missing_or_extra_pinned_assets(self):
        with self.assertRaisesRegex(ValueError, "Wrong tree source"):
            bank.plan_owner_trees(self.original, self.pinned, source_commit="HEAD")
        for path in (self.model.source_path, bank.OWNER_TREE_MATERIAL_SOURCE + "moos_orm.png"):
            altered = self.pinned.copy()
            del altered[path]
            with self.assertRaises(ValueError):
                bank.plan_owner_trees(self.original, altered)
        altered = self.pinned.copy()
        altered[bank.OWNER_TREE_SOURCE + "trees/unselected_lod0.glb"] = "d" * 40
        with self.assertRaisesRegex(ValueError, "LOD inventory differs"):
            bank.plan_owner_trees(self.original, altered)
        altered = self.original.copy()
        del altered[bank.ORIGINAL_NATURE_SOURCE + "understory/family_00_lod0.glb"]
        with self.assertRaisesRegex(ValueError, "44 complete LOD chains"):
            bank.plan_owner_trees(altered, self.pinned)

    def test_pinned_payload_provenance(self):
        payload = self.model.source_path.encode("ascii")
        entry = self.model.manifest_record(payload)
        self.assertEqual(entry["source_path"], self.model.source_path)
        self.assertEqual(entry["source_commit"], bank.OWNER_TREE_COMMIT)
        self.assertEqual(entry["git_blob"], blob_oid(payload))
        self.assertEqual(entry["sha256"], hashlib.sha256(payload).hexdigest())
        with self.assertRaisesRegex(ValueError, "blob mismatch"):
            self.model.manifest_record(payload + b"?")
        with self.assertRaisesRegex(ValueError, "altered owner-tree selection"):
            replace(self.model, source_commit="HEAD").manifest_record(payload)

    def test_actual_relative_uri_allowlist(self):
        valid = "../../texturen/moos_orm.png"
        document = {"images": [{"uri": valid}, {"uri": valid}]}
        self.assertEqual(bank.tree_texture_dependencies(self.model, document, self.plan),
                         (bank.OWNER_TREE_MATERIAL_RUNTIME + "moos_orm.png",))
        for uri in (
            "https://example.invalid/moos_orm.png", "data:image/png;base64,QQ==",
            "../../texturen/unapproved.png", "../../../texturen/moos_orm.png",
            "../../texturen/%6doos_orm.png", "../../texturen/moos_orm.png?x=1",
            "../../texturen/moos_orm.png#frag", "../../texturen/./moos_orm.png",
            "../../texturen//moos_orm.png", r"..\..\texturen\moos_orm.png",
            "/texturen/moos_orm.png", None,
        ):
            with self.subTest(uri=uri), self.assertRaisesRegex(ValueError, "Unapproved tree image URI"):
                bank.tree_texture_dependencies(self.model, {"images": [{"uri": uri}]}, self.plan)
        document["buffers"] = [{"uri": valid}]
        with self.assertRaisesRegex(ValueError, "external or malformed buffer"):
            bank.tree_texture_dependencies(self.model, document, self.plan)
        with self.assertRaisesRegex(ValueError, "No selected images"):
            bank.tree_texture_dependencies(self.model, {"images": []}, self.plan)

    def test_global_closure_and_casefold_collision(self):
        base_material = "forest/claude/texturen/moos_orm.png"
        deps = bank.collect_tree_dependencies(self.plan, self.document,
                                             occupied_runtime_paths=[base_material])
        self.assertEqual(len(deps), 39)
        self.assertEqual(len({x for refs in deps.values() for x in refs}), 15)
        corrupt = {k: v[:-1] for k, v in deps.items()}
        with self.assertRaisesRegex(ValueError, "texture closure differs"):
            bank.validate_tree_closure(self.plan, corrupt)
        with self.assertRaisesRegex(ValueError, "Runtime path collision"):
            bank.validate_tree_closure(self.plan, deps,
                                       occupied_runtime_paths=[self.model.runtime_path.upper()])
        with self.assertRaisesRegex(ValueError, "Unsafe"):
            bank.validate_tree_closure(self.plan, deps, occupied_runtime_paths=["forest/../oops"])
        altered = self.plan.copy()
        texture_path = bank.OWNER_TREE_MATERIAL_RUNTIME + "moos_orm.png"
        altered[texture_path] = replace(altered[texture_path], source_path="art/other/moos_orm.png")
        with self.assertRaises(ValueError):
            bank.collect_tree_dependencies(altered, self.document)


if __name__ == "__main__":
    unittest.main()
