"""Run with python -B -m unittest discover -s tools/studio/material_audit."""
import unittest

from global_trace import check_trace, catalog
from texture_contract import TEXTURES, bindings, check_maps, stone_maps


class MaterialProofTests(unittest.TestCase):
    def setUp(self):
        self.paths, self.pairs = catalog()
        self.dry, self.snow = next(iter(self.pairs.items()))
        self.log = (f'GLOBAL_MODEL {self.dry}\nGLOBAL_MODEL {self.snow}\n'
                    'GLOBAL_MATERIAL_DONE models=2\n')
        self.maps = stone_maps()
        self.uploads = ''.join(f'PREPARED {key} {size.bit_length()} {size} {kind}\n'
                               for key, (size, kind) in self.maps.items())

    def test_complete_pairs_and_repeated_uploads(self):
        self.assertEqual(len(check_trace(self.log, self.paths, self.pairs)), 2)
        self.assertEqual(len(self.maps), 3)
        mixed = self.uploads + self.uploads.replace('/', '\\')
        self.assertEqual(check_maps(mixed, self.maps), 3)

    def test_invalid_scene_proofs(self):
        broken = [
            '', self.log[:-1], self.log.split('GLOBAL_MATERIAL_DONE')[0],
            self.log.replace('models=2', 'models=1'),
            self.log.replace(self.snow, self.dry),
            self.log.replace(self.snow, 'forest/claude/typo.glb'),
            self.log.replace(self.snow, ''),
            self.log + 'GLOBAL_MODEL incomplete\n',
            self.log + 'thread main panicked at src/main.rs\n',
            'ERROR bevy_asset: missing map\n' + self.log,
        ]
        for log in broken:
            with self.subTest(log=log), self.assertRaises(ValueError):
                check_trace(log, self.paths, self.pairs)

    def test_no_missing_or_wrong_mips(self):
        for log in [
            self.uploads.split('\n', 1)[1],
            self.uploads.replace('Normal', 'Color'),
            self.uploads.replace('Orm', 'Normal'),
            self.uploads.replace('Color', 'Orm'),
            self.uploads.replace('11 1024', '10 1024'),
            self.uploads.replace('11 1024', '10 512'),
            self.uploads.replace('stein_', 'stien_'),
            self.uploads + 'PREPARED forest/claude/texturen/stein_orm.png 11\n',
            self.uploads + f'MAP {TEXTURES}stein_normal.png Rgba8UnormSrgb 1024 11\n',
            self.uploads + f'MAP {TEXTURES}stein_basecolor.png Rgba8Unorm 1024 11\n',
        ]:
            with self.subTest(log=log), self.assertRaises(ValueError):
                check_maps(log, self.maps)

    def test_slot_roles_checked_independently_of_trace(self):
        source = 'art/claude-cozy/landmarks/twin_lod0.glb'
        doc = {'textures': [{'source': 0}], 'images': [{'uri': '../texturen/stein_normal.png'}]}
        files = {'art/claude-cozy/texturen/stein_normal.png'}
        correct = {'normalTexture': {'index': 0}}
        self.assertEqual(list(bindings(doc, correct, source, files)),
                         [('N', TEXTURES + 'stein_normal.png', 1024, 'Normal')])
        for incorrect in [
            {'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}}},
            {'occlusionTexture': {'index': 0}},
            {'normalTexture': {'index': -1}},
            {'normalTexture': {'index': 0, 'texCoord': 1}},
        ]:
            with self.subTest(incorrect=incorrect), self.assertRaises(ValueError):
                list(bindings(doc, incorrect, source, files))
        with self.assertRaises(ValueError):
            list(bindings(doc, correct, source, set()))


if __name__ == '__main__':
    unittest.main()
