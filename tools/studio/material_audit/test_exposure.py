"""Regression tests for the two disjoint native preview exposure inventories."""
import csv
import unittest

from exposure import OUT, select_targets
from global_trace import catalog
from texture_contract import stage


class ExposureSelectionTests(unittest.TestCase):
    @staticmethod
    def fixture():
        return [
            {'GLB': f'art/claude-cozy/{name}.glb', 'status': status,
             'material': 'Wood', 'source': 'maps', 'stretch4_pct': percentage}
            for name, status, percentage in [
                ('both_lod1', 'trace', '4.1'),
                ('both_lod0', 'reserve', '4.1'),
                ('unseen_lod0', 'reserve', '5'),
                ('limit_lod0', 'layout', '3'),
            ]
        ]

    def test_only_new_requested_lods_above_threshold(self):
        rows = self.fixture()
        paths = {stage.runtime_path(rows[i]['GLB']) for i in [0, 1, 3]}
        self.assertEqual(list(select_targets(rows)), [rows[0]['GLB']])
        self.assertEqual(list(select_targets(rows, paths)), [rows[1]['GLB']])
        self.assertFalse(select_targets(rows, {stage.runtime_path(rows[0]['GLB'])}))

    def test_missing_inventory_or_unmarked_local_trace_is_an_error(self):
        rows = self.fixture()
        with self.assertRaises(ValueError):
            select_targets(rows, {'forest/claude/missing_lod0.glb'})
        with self.assertRaises(ValueError):
            select_targets(rows[1:], {stage.runtime_path(rows[1]['GLB'])})

    def test_saved_reports_cover_both_preview_routes_without_duplicate_materials(self):
        def read(name):
            with (OUT/name).open(encoding='utf8') as f:
                return list(csv.DictReader(f, delimiter='\t'))

        rows = read('materials.tsv')
        # glob4 recorded all catalog paths. The registered comparison therefore
        # also catches changes to that catalog which need new native evidence.
        for log, name in [(None, 'exposure.tsv'), (catalog()[0], 'exposure-global.tsv')]:
            expected = {(path, mat, mode) for path, groups in select_targets(rows, log).items()
                        for mat, mode in groups.items()}
            self.assertCountEqual([(r['GLB'], r['material'], r['selection'])
                                   for r in read(name)], expected)


if __name__ == '__main__':
    unittest.main()
