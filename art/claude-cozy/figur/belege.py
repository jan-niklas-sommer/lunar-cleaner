"""Bildbelege nach review/. python -B belege.py [name ...]"""
import os, sys, concurrent.futures as cf
from posen import *
from bogen import viele
HIER = os.path.dirname(os.path.abspath(__file__)); R = lambda n: os.path.join(HIER, 'review', n+'.jpg'); G = 'claude-cozy/figur/'; Z = lambda n, t, P=None, d=None: dict(g=G+n+'_lod0.glb', titel=t, **(dict(pose=fuer_bogen(P)) if P else {}), **({'dazu': d} if d else {}))
O = dict(k=1.6, boden=0, w=480, h=640); S = [-1.7, 1.5, -3.1, 0, .96, 0, 34]; H = [2.2, 1.5, 2.6, 0, .96, 0, 34]; N = list(POSEN); stand = gehen(0)
J = dict(uebersicht=([Z('host', 'Host', stand), Z('guest', 'Gast', stand)], [S, [-3.4, 1.2, 0, 0, .96, 0, 34], H], O),
 kopf=([Z('host', 'Host')], [[-.45, 1.75, -1.1, 0, 1.63, 0, 34], [0, 1.68, -1.2, 0, 1.63, 0, 34], [-1.15, 1.75, .15, 0, 1.62, 0, 34]], O|dict(w=660, h=760)),
 detail=([Z('host', 'Details')], [[-.35, 1.25, -1.5, 0, 1.08, 0, 36], [.7, 1.7, 1.4, 0, 1.35, .1, 34], [-.7, .45, -1.2, 0, .25, 0, 34]], O|dict(w=660, h=760)),
 posen_vorn=([Z('host', n, POSEN[n]) for n in N], [S], O|dict(w=300, h=440)), posen_hinten=([Z('guest', n, POSEN[n]) for n in N], [H], O|dict(w=300, h=440)),
 gehen=([Z('host', 'groesster Schritt', POSEN['Gehen links'])], [[0, 1.0, -3.4, 0, .9, 0, 34], [3.4, 1., 0, 0, .9, 0, 34], [-1.2, .3, -2.4, 0, .75, 0, 30], [0, .9, 3.4, 0, .9, 0, 34]], O),
 sitzen=([Z('host_seated', 'Sitzen')], [[-1.9, .75, -2.6, 0, .22, -.15, 34], [-3.0, .35, -.2, 0, .22, -.15, 34], [1.7, .9, 2.4, 0, .22, 0, 34]], O|dict(boden=-.561)),
 vergleich=([dict(g='claude-cozy/infrastructure/player/host_lod0.glb', titel='bisher'), Z('host', 'neu')], [S], O))
if __name__ == '__main__':
    A = sys.argv[1:] or list(J)
    def tue(n):
        for v in range(3):
            try: return viele([(R(n), *J[n])])
            except RuntimeError as e:
                if v == 2: raise
    with cf.ThreadPoolExecutor(3) as ex: list(ex.map(tue, A))
    print(A)
