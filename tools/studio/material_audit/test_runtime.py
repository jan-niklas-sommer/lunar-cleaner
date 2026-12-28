"""Negative controls for the native E259 residency check."""
import unittest

from runtime import gpu_contract, mesh_contract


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
        spawned, candidates = mesh_contract(first + second + first + camera, expected)
        self.assertEqual((spawned[path], candidates[path]), (2, 1))
        for log in (first + camera, first + second, first + second + camera.replace('Mesh3', 'Mesh7')):
            with self.subTest(log=log), self.assertRaises(ValueError):
                mesh_contract(log, expected)


if __name__ == '__main__':
    unittest.main()
