"""Regression checks for the exact first-person materials and armatures."""
from collections import Counter
import csv
import struct
import unittest

from tool_groups import OUT, ROOT, groups, primitive_labels, rows, stage


def model(stem):
    source = next(p for p in stage.TOOL_ASSETS if p.endswith('/' + stem + '.glb'))
    blob = (ROOT / source).read_bytes()
    start = struct.unpack_from('<I', blob, 12)[0] + 28
    return source, stage.glb_document(blob, source), memoryview(blob)[start:]


class ToolMaterialTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = list(rows())

    def test_inventory_and_mesh_labels_are_exact(self):
        actual = {r['GLB'] for r in self.data}
        self.assertEqual(actual, stage.TOOL_MODELS | {'assets/models/player/hand_l.glb',
                                                     'assets/models/player/hand_r.glb'})
        expected = set()
        for source in actual:
            doc = stage.glb_document((ROOT / source).read_bytes(), source)
            for i, mesh in enumerate(doc['meshes']):
                for j, prim in enumerate(mesh['primitives']):
                    label = f'#Mesh{i}/Primitive{j}'
                    expected.add(source.removeprefix('assets/') + label)
                    matches = [r['material_index'] for r in self.data if r['GLB'] == source
                               and label in r['labels'].split('|')]
                    self.assertEqual(matches, [prim['material']])
        self.assertEqual(primitive_labels(), expected)
        self.assertEqual((len(expected), len(self.data)), (221, 177))
        self.assertEqual(sum(r['triangles'] for r in self.data), 242863)
        with OUT.open(encoding='utf8') as stream:
            self.assertEqual(list(csv.DictReader(stream, delimiter='\t')),
                             [{k: str(v) for k, v in r.items()} for r in self.data])

    def test_multi_material_glass_emission_and_gloves(self):
        for r in self.data:
            if r['source'] == 'factor':
                self.assertEqual((r['maps'], r['UVtriangles'], r['px_m'], r['tangent']), ('-', 0, '-', 0))
        self.assertEqual({(r['GLB'][-10:], r['material'], r['maps'].split('_')[0], r['images'])
                          for r in self.data if r['source'] == 'embedded'},
                         {(f'hand_{s}.glb', m, t, 3) for s in 'lr' for m, t in
                          (('Handstoff', 'gewebe'), ('HandRiemen', 'leder'), ('HandLeder', 'leder'))})
        glass = [r for r in self.data if r['alpha'] == 'BLEND']
        self.assertEqual(len(glass), 7)
        self.assertTrue(all(r['material'] == 'GlassClear' and r['double_sided'] == 1
                            and r['RGBA'].endswith(',0.1') for r in glass))
        emitted = Counter(r['material'] for r in self.data if r['emissive'] != '0,0,0')
        self.assertEqual(emitted, dict(Fuel=3, Glow=4, Lava=2, Plasma=4))
        for side in ('l', 'r'):
            glove = [r for r in self.data if r['GLB'].endswith(f'hand_{side}.glb')]
            self.assertEqual({r['material']: r['group_primitives'] for r in glove},
                             dict(Handstoff=2, HandRiemen=1, HandLeder=1, HandPaspel=1, HandNaht=1,
                                  Brass=1, Jacke=1, Futter=1, Pelz=1, PelzTief=1, PelzHell=1))
            self.assertEqual(sum(r['skinned_primitives'] for r in glove), 4)

    def test_unreviewed_embedded_or_external_maps_cannot_pass_as_factors(self):
        for image in ({'bufferView': 1, 'mimeType': 'image/png'},
                      {'uri': 'data:image/png;base64,abc'}, {'uri': 'foo.png'}):
            src, doc, data = model('feuerstock_lod0')
            doc['images'] = [image]
            with self.subTest(image=image), self.assertRaisesRegex(ValueError, 'images'):
                list(groups(src, doc, data))
        src, doc, data = model('feuerstock_lod0')
        doc['materials'][0]['normalTexture'] = {'index': 0}
        with self.assertRaisesRegex(ValueError, 'map binding'):
            list(groups(src, doc, data))
        for change in (lambda d: d['images'].pop(), lambda d: d['images'][0].update(name='anders'),
                       lambda d: d['images'][0].update(uri='foo.png')):
            src, doc, data = model('hand_r')
            change(doc)
            with self.assertRaisesRegex(ValueError, 'images'):
                list(groups(src, doc, data))
        src, doc, data = model('hand_r')
        doc['materials'][0]['normalTexture'] = {'index': 0}
        with self.assertRaisesRegex(ValueError, 'map binding'):
            list(groups(src, doc, data))

    def test_missing_anchors_and_finger_bindings(self):
        for stem, marker in [('doppel_unkrautbrenner_lod0', 'Effect_L'),
                             ('feuerzeug_lod0', 'Joint_Dial'), ('feuerstock_lod0', 'Joint_Strike'),
                             ('hand_l', 'Joint_Finger_2_Tip'), ('hand_r', 'Grip_R')]:
            src, doc, data = model(stem)
            next(n for n in doc['nodes'] if n['name'] == marker)['name'] = 'Joint_Missing'
            with self.subTest(marker=marker), self.assertRaisesRegex(ValueError, marker):
                list(groups(src, doc, data))
        src, doc, data = model('hand_r')
        joints = doc['skins'][0]['joints']
        joints[1], joints[2] = joints[2], joints[1]
        with self.assertRaisesRegex(ValueError, 'finger tip'):
            list(groups(src, doc, data))

    def test_bad_material_index_geometry_and_unreviewed_uv(self):
        for field, value, reason in [('material', -1, 'material'), ('indices', -1, 'accessor'),
                                     ('attributes', {'TEXCOORD_0': 0}, 'attributes')]:
            src, doc, data = model('feuerzeug_lod0')
            doc['meshes'][0]['primitives'][0][field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, reason):
                list(groups(src, doc, data))


if __name__ == '__main__':
    unittest.main()
