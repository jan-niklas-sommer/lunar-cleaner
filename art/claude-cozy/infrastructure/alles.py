"""Alle 25 Modelle in drei Stufen bauen (parallel). python -B alles.py [gruppe ...]"""
import os, subprocess, sys, concurrent.futures as cf
H = os.path.dirname(os.path.abspath(__file__))
J = [('hangar', '--nur', v, '--lod', str(l)) for v in ('left', 'right', 'rear_left', 'rear_right') for l in (0, 1, 2)]+[('workshop', '--nur', v, '--lod', str(l)) for v in ('left', 'right') for l in (0, 1, 2)]+[('base', '--lod', str(l)) for l in (0, 1, 2)]+[('robots', '--nur', v) for v in ('klein', 'gross', 'helfer')]+[('player', '--nur', v) for v in ('host', 'guest', 'host_seated', 'guest_seated')]+[('supply', '--nur', v) for v in ('gasanschluss,pipeline', 'pipe,coupling,pipe_support,solarzelle', 'speicher,gasfeld')]+[('equipment',)]
def los(j): r = subprocess.run([sys.executable, '-B', os.path.join(H, j[0], 'build.py'), *j[1:]], capture_output=True, text=True); return j, r.returncode, r.stdout.strip(), r.stderr[-900:]
if __name__ == '__main__':
    n = 0
    with cf.ThreadPoolExecutor(min(6, (os.cpu_count() or 4)-1)) as e:
        for j, c, o, f in e.map(los, [j for j in J if len(sys.argv) < 2 or j[0] in sys.argv[1:]]): n += c != 0; print(*j, 'FEHLER\n'+f) if c else None
    g = [x for x in ('base', 'workshop', 'hangar', 'supply') if len(sys.argv) < 2 or x in sys.argv[1:]]                          # Gebaeude bekommen ihre Texturen gleich nach dem Bau
    if g and not n: n += subprocess.run([sys.executable, '-B', os.path.join(H, '..', 'texturen', 'anwenden.py'), *['bau:'+x+'/' for x in g]]).returncode != 0
    print('gebaut,', n, 'Fehler'); sys.exit(n > 0)
