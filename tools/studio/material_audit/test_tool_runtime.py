"""Regression and negative controls for filtered day/dusk tool evidence."""
from collections import Counter
import csv
import unittest

import tool_runtime as audit


class ToolRuntimeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.index = audit.material_index()
        cls.labels = set(cls.index)
        lines = [f'GPU_AUX {desc}' for desc in sorted(audit.AUX)]
        for label in sorted(cls.labels):
            lines.extend([f'GLB_MESH {label}', f'GLB_CANDIDATE {label}'])
        for tool in audit.GAMEPLAY + audit.POSES:
            aim = 'Contact(Vec3(1.0, -1.2e-6, 3.0))' if tool in audit.GAMEPLAY else 'Idle'
            tips = 2 if tool == 'doppel_unkrautbrenner' else 1
            for tick in audit.TICKS:
                lines.append(f'VFX_VIEW {tool} {tick} aim={aim} active=1 outlets={tips} '
                             'opacity=0.600 revision=1 area=0.010 balance=0.020')
        lines.append('VFX_DONE area=0.010 balance=0.020 revision=1')
        cls.full = '\n'.join(lines) + '\n'

    def test_per_primitive_evidence_and_improved_camera(self):
        day = self.full
        for label in audit.GAPS:
            day = day.replace(f'GLB_CANDIDATE {label}\n', '')
        runs = {'day': audit.check_run(day, self.labels),
                'dusk': audit.check_run(self.full, self.labels)}
        data = list(audit.coverage(self.index, runs))
        self.assertEqual(len(data), 229)
        self.assertEqual(Counter(r['day_coverage'] for r in data),
                         dict(candidate=226, same_group_only=1, no_group_candidate=2))
        self.assertTrue(all(r['dusk_candidate'] and r['dusk_spawned'] for r in data))
        self.assertEqual({r['material']: (r['day_group_candidates'],
                                          len(r['day_related_candidates'].split('|')))
                          for r in data if not r['day_candidate']},
                         {'Wood': (0, 4), 'rubber': (8, 8), 'ivory': (0, 1)})
        self.assertEqual({r['category'] for r in data}, {'shared_hand', 'gameplay', 'pose_only'})

    def test_inspection_is_explicit_and_must_also_cover_the_cuffs(self):
        prefix = 'GLB_INSPECTION tool_review vertical_fov_deg=96\n'
        self.assertEqual(audit.check_inspection(prefix + self.full, self.labels), self.labels)
        with self.assertRaisesRegex(ValueError, 'field of view'):
            audit.check_inspection(self.full, self.labels)
        with self.assertRaisesRegex(ValueError, 'Inspection missed'):
            audit.check_inspection(prefix + self.full.replace(
                'GLB_CANDIDATE models/player/hand_r.glb#Mesh2/Primitive0\n', ''), self.labels)

    def test_gpu_roles_dimensions_and_mips(self):
        for before, after in [('128 64 180 8', '128 64 179 8'), ('180 8', '180 1'),
                              ('Rgba8UnormSrgb', 'Rgba8Unorm'), ('52 52', '52 53'),
                              ('R8Unorm', 'Rgba8Unorm'), ('1024 1024', '512 512')]:
            with self.subTest(before=before), self.assertRaisesRegex(ValueError, 'GPU_AUX'):
                audit.check_run(self.full.replace(before, after), self.labels)
        for record in audit.AUX:
            with self.subTest(record=record), self.assertRaisesRegex(ValueError, 'Missing GPU_AUX'):
                audit.check_run(self.full.replace('GPU_AUX ' + record + '\n', ''), self.labels)

    def test_missing_component_new_candidate_gap_and_wrong_primitive(self):
        label = min(self.labels - audit.GAPS)
        for log in (self.full.replace(f'GLB_MESH {label}\n', ''),
                    self.full.replace(f'GLB_CANDIDATE {label}\n', ''),
                    self.full.replace(label, label + '99')):
            with self.assertRaisesRegex(ValueError, 'GLB_'):
                audit.check_run(log, self.labels)

    def test_view_grid_outlets_and_completion(self):
        sample = next(l for l in self.full.splitlines(True) if l.startswith('VFX_VIEW atem 4 '))
        for log in (self.full.replace(sample, ''), self.full.replace(sample, sample*2),
                    self.full.replace('atem 7 ', 'atem 4 '), self.full.replace('outlets=2', 'outlets=1'),
                    self.full.replace('opacity=0.600', 'opacity=1.200'),
                    self.full.replace('active=1', 'active=0'), self.full.split('VFX_DONE')[0],
                    self.full.replace('VFX_DONE area=0.010', 'VFX_DONE area=9'),
                    self.full.rstrip(), self.full + sample):
            with self.assertRaises(ValueError):
                audit.check_run(log, self.labels)

    def test_pose_only_cannot_claim_gameplay(self):
        log = self.full.replace('plasmawerfer 46 aim=Idle', 'plasmawerfer 46 aim=Free')
        with self.assertRaisesRegex(ValueError, 'pose-only'):
            audit.check_run(log, self.labels)

    def test_committed_report_covers_all_labels(self):
        with audit.OUT.open(encoding='utf8') as stream:
            rows = list(csv.DictReader(stream, delimiter='\t'))
        self.assertEqual(Counter(r['label'] for r in rows), Counter(self.labels))
        for mode in audit.LIGHTS:
            self.assertTrue(all(r[mode + '_spawned'] == '1' for r in rows))
            gaps = {r['label'] for r in rows if r[mode + '_candidate'] == '0'}
            self.assertLessEqual(gaps, audit.GAPS)


if __name__ == '__main__':
    unittest.main()
