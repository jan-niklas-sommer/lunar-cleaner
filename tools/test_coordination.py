import copy
import unittest
import coordination as c

class CoordinationTest(unittest.TestCase):
    def setUp(self):
        self.board = {t: c.empty(t) for t in c.TEAMS}
    def test_prefix_and_case_collision(self):
        c.claim(self.board, 'doti', 'E107', 1, ['src/planet/coast'], 'review')
        with self.assertRaisesRegex(ValueError, 'Overlapping scopes'):
            c.claim(self.board, 'kernteam', 'E108', 1, ['SRC/planet/coast/render.rs'], 'work')
    def test_duplicate_task(self):
        c.claim(self.board, 'doti', 'E107', 1, ['docs/a'], 'review')
        with self.assertRaisesRegex(ValueError, 'Duplicate reservation'):
            c.claim(self.board, 'kernteam', 'E107', 2, ['docs/b'], 'work')
    def test_slot_reuse_and_release(self):
        c.claim(self.board, 'doti', 'ART-A', 1, ['assets/a'], 'review')
        c.set_state(self.board, 'doti', 'ART-A', 'blocked', None, 'waiting for core')
        c.claim(self.board, 'doti', 'ART-B', 1, ['assets/b'], 'work')
        c.release(self.board, 'doti', 'ART-A')
        c.validate(self.board)
    def test_bad_slot_and_path(self):
        with self.assertRaises(ValueError):
            c.claim(self.board, 'doti', 'ART-A', 7, ['assets/a'], 'work')
        for path in ['../repo', 'C:/outside', '/root', 'assets/*']:
            with self.assertRaises(ValueError): c.scope_path(path)
    def test_ack_and_team_only(self):
        ident = c.post(self.board, 'doti', 'kernteam', 'handoff', 'done', 'abc123')
        snapshot = copy.deepcopy(self.board['doti'])
        c.ack(self.board, 'kernteam', ident)
        c.ack(self.board, 'kernteam', ident)
        self.assertEqual(self.board['doti'], snapshot)
        self.assertEqual(self.board['kernteam']['acks'], [ident])
    def test_sibling_paths_are_independent(self):
        c.claim(self.board, 'doti', 'UI', 1, ['assets/studio/cozy/hud'], 'work')
        c.claim(self.board, 'kernteam', 'CORE', 1, ['src/ui'], 'work')
        c.validate(self.board)

if __name__ == '__main__': unittest.main()
