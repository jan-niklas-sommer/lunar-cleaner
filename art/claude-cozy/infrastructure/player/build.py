"""Host und Gast, stehend und sitzend. python -B player/build.py [--lod N] [--nur name]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from figur import *
BAU = {n+('_seated' if z else ''): (lambda l, a=a, st=st, z=z: figur(l, a, y0=-.92 if z else 0., streifen=st, wurzel='Pilot_Pelvis' if z else 'Ground')) for n, a, st in (('host', 'Orange', 1), ('guest', 'Violet', 2)) for z in (0, 1)}
if __name__ == '__main__':
    for k in (sys.argv[sys.argv.index('--nur')+1].split(',') if '--nur' in sys.argv else BAU): lods(BAU[k], 'player', k, lambda l, k=k: f'player/models/{k}_lod{l}.glb', **K)
