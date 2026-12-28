"""Negative controls for the native E259 residency check."""
import unittest

from runtime import gpu_contract, mesh_contract, primitive_inventory


class ResidencyTests(unittest.TestCase):
    def test_only_complete_uploads_are_allowed_even_before_a_correct_reload(self):
        maps = {'forest/claude/texturen/stein_normal.png': (512, 'Normal')}
        brush = 'GPU_TEXTURE brushes Rgba8Unorm 512 512 10 10\n'
        base = brush + 'GPU_TEXTURE habitat Rgba8Unorm 1024 1024 1 1\n'
        stone = 'GPU_TEXTURE forest/claude/texturen/stein_normal.png Rgba8Unorm 512 512 1 10\n'
        uploads = gpu_contract(base + stone + stone.replace('/', '\\'), maps, False)
        self.assertEqual(uploads[next(iter(maps))], 2)
        for log in (base, stone, base + stone.replace('1 10', '1 1') + stone,
                    base + stone.replace('Unorm', 'UnormSrgb'),
                    base.replace('10 10', '1 10') + stone):
            with self.subTest(log=log), self.assertRaises(ValueError):
                gpu_contract(log, maps, False)

    def test_culling_does_not_replace_scene_instantiation(self):
        path = 'forest/nature/conifers/pine_a_lod1.glb'
        expected = {(path, 3, 0), (path, 3, 1)}
        first = f'GLB_MESH {path}#Mesh3/Primitive0\n'
        second = first.replace('Primitive0', 'Primitive1')
        camera = first.replace('MESH', 'CANDIDATE')
        with self.assertRaisesRegex(ValueError, r'Missing GLB_CANDIDATE.*Mesh3/Primitive\[1\]'):
            mesh_contract(first + second + first + camera, expected)
        both = camera + camera.replace('Primitive0', 'Primitive1')
        spawned, candidates = mesh_contract(first + second + first + both, expected)
        self.assertEqual((spawned[path], candidates[path]), (2, 2))
        for log in (first + camera, first + second, first + second + camera.replace('Mesh3', 'Mesh7')):
            with self.subTest(log=log), self.assertRaises(ValueError):
                mesh_contract(log, expected)

    def test_dynamic_lods_and_foliage_have_independent_proof(self):
        tree = 'forest/claude/nature/conifers/pine_a_lod2.glb'
        near = tree.replace('lod2', 'lod0')
        expected = {(tree, 0, 0), (near, 0, 0), (near, 1, 0)}
        first = f'GLB_MESH {tree}#Mesh0/Primitive0\n'
        wood = first.replace(tree, near)
        leaves = wood.replace('Mesh0', 'Mesh1')
        hidden = first + wood + leaves + (first + wood).replace('MESH', 'CANDIDATE')
        with self.assertRaisesRegex(ValueError, 'Missing GLB_CANDIDATE.*lod0.glb#Mesh1'):
            mesh_contract(hidden, expected)
        complete = hidden + leaves.replace('MESH', 'CANDIDATE').replace('/', '\\', 4)
        counts, visible = mesh_contract(complete + first, expected)
        self.assertEqual(counts, {tree: 1, near: 2})
        self.assertEqual(counts, visible)
        with self.assertRaisesRegex(ValueError, 'Missing GLB_MESH.*lod0.glb#Mesh1'):
            mesh_contract(complete.replace(leaves, ''), expected)

    def test_nested_scene_reuses_mesh_indices_and_groups_by_material_and_attributes(self):
        doc = {
            'scenes': [{'nodes': [0]}],
            'nodes': [{'children': [1, 2]}, {'mesh': 1}, {'children': [3, 4]},
                      {'mesh': 0}, {'mesh': 1}],
            'materials': [{'name': 'Wood'}, {'name': 'Leaf'}],
            'meshes': [{'primitives': [{'attributes': {}, 'material': 0}]},
                       {'primitives': [{'attributes': {'COLOR_0': 1}, 'material': 1},
                                       {'attributes': {}, 'material': 1}]}],
        }
        rows = [dict(material=name, maps='-', source=kind, tangent='0')
                for name, kind in [('Wood', 'factor'), ('Leaf', 'factor'), ('Leaf', 'vertex')]]
        def inspect():
            return primitive_inventory(doc, 'test.glb', set(), rows, {})

        self.assertEqual(inspect(), {(0, 0), (1, 0), (1, 1)})
        rows[1]['source'] = 'vertex'
        with self.assertRaisesRegex(ValueError, 'Stale material groups'):
            inspect()
        doc['nodes'][0]['children'] = [1]
        with self.assertRaisesRegex(ValueError, 'detached'):
            inspect()


if __name__ == '__main__':
    unittest.main()
