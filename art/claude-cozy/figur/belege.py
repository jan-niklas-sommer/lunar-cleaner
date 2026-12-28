"""Bildbelege nach review/. python -B belege.py [name ...]"""
import os, sys, concurrent.futures as cf
from posen import *
from bogen import viele
HIER = os.path.dirname(os.path.abspath(__file__)); R = lambda n: os.path.join(HIER, 'review', n+'.jpg'); G = 'claude-cozy/figur/'; Z = lambda n, t, P=None, d=None: dict(g=G+n+'_lod0.glb', titel=t, **(dict(pose=fuer_bogen(P), pos=ort_bogen(P)) if P else {}), **({'dazu': d} if d else {}))
O = dict(k=1.6, boden=0, w=480, h=640); S = [-1.7, 1.5, -3.1, 0, .96, 0, 34]; H = [2.2, 1.5, 2.6, 0, .96, 0, 34]; N = list(POSEN); stand = gehen(0)
def werkzeug(t):
    """beide Arme in der Spielhaltung mit Werkzeug und Blickwinkel, z. B. 'plasmagewehr -35'"""
    from armpruefung import haltungen; P = {}; O_ = {}
    for s, z, n, k in haltungen():
        if k == t: P.update(arm(s, z, rx(n))); O_[s] = z
    r = O_[1]; l = O_.get(-1, (-.3, .9, 0)); c = lambda p, d: [p[0]+d[0], p[1]+d[1], p[2]+d[2], *p, 34]
    return Z('host', t, P), [[1.3, 1.6, -2.0, 0, 1.15, -.2, 30], [-1.4, 1.7, -1.7, 0, 1.15, -.2, 30], c(r, (.8, .35, -.35)), c(l, (-.75, .4, -.35)), c(r, (-.1, .8, -.6))]
BUND = ('grosser_flammenwerfer -45', 'plasmagewehr -35', 'flammenwerfer -15', 'plasmagewehr 25', 'feuerzeug -45', 'feuerstock -35')
J = dict(**{f'_bund{i}': ((lambda w: ([w[0]], w[1], dict(boden=None, w=340, h=300, k=.5)))(werkzeug(t))) for i, t in enumerate(BUND)}, uebersicht=([Z('host', 'Host', stand), Z('guest', 'Gast', stand)], [S, [-3.4, 1.2, 0, 0, .96, 0, 34], H], O),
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
