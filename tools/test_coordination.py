import copy
import subprocess
import tempfile
from pathlib import Path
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

    def test_real_git_race_is_rejected_after_clean_rebase(self):
        def git(repo, *args, ok=True):
            env = dict(__import__('os').environ)
            env.update(GIT_AUTHOR_NAME='Coordination Test', GIT_AUTHOR_EMAIL='test@example.invalid', GIT_COMMITTER_NAME='Coordination Test', GIT_COMMITTER_EMAIL='test@example.invalid')
            result = subprocess.run(['git', *args], cwd=repo, env=env, capture_output=True, text=True)
            if ok:
                self.assertEqual(result.returncode, 0, result.stderr)
            return result
        with tempfile.TemporaryDirectory(prefix='eisplanet-coordination-test-') as tmp:
            base = Path(tmp)
            remote = base / 'remote.git'; remote.mkdir()
            git(remote, 'init', '--bare', '--initial-branch=main')
            git(base, 'clone', str(remote), 'a')
            a = base / 'a'; d = a / 'board'; d.mkdir()
            for team in c.TEAMS:
                c.save_team(self.board, team, d)
            git(a, 'add', 'board'); git(a, 'commit', '-m', 'Initial board'); git(a, 'push', 'origin', 'main')
            git(base, 'clone', str(remote), 'b'); b = base / 'b'
            ba = c.load_board(a/'board'); bb = c.load_board(b/'board')
            c.claim(ba, 'doti', 'E107', 1, ['src/planet/nature_view.rs'], 'A')
            c.save_team(ba, 'doti', a/'board')
            c.claim(bb, 'kernteam', 'E107', 1, ['src/planet/nature_view.rs'], 'B')
            c.save_team(bb, 'kernteam', b/'board')
            git(a, 'add', 'board/doti.json'); git(a, 'commit', '-m', 'A claims'); git(a, 'push', 'origin', 'main')
            git(b, 'add', 'board/kernteam.json'); git(b, 'commit', '-m', 'B claims')
            self.assertNotEqual(git(b, 'push', 'origin', 'main', ok=False).returncode, 0)
            git(b, 'fetch', 'origin', 'main'); git(b, 'rebase', 'origin/main')
            # Different JSON files rebase cleanly: only combined validation catches the rival claim.
            with self.assertRaisesRegex(ValueError, 'Duplicate reservation'):
                c.validate(c.load_board(b/'board'))
            # Legitimate split ownership is accepted after removing the losing claim.
            merged = c.load_board(b/'board'); c.release(merged, 'kernteam', 'E107')
            c.claim(merged, 'kernteam', 'E107-CORE', 1, ['src/net'], 'disjoint integration')
            c.validate(merged)

if __name__ == '__main__': unittest.main()
