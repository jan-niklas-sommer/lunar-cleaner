"""Vorderkoerper der Ich-Ansicht im Entenring: dieselbe Jacke samt Knebeln und Guertel, oben rund geschlossen, damit der Ring beim Hinunterschauen nicht leer ist. Ursprung = Fuss wie bei der Figur. python -B schwimmbauch.py [--ablegen]"""
from build import *
import shutil
OBEN = 1.20
def bauch(ziel, lod=0):
    from auflegen import auflegen
    m = Figur(lod); m.use('Rumpf'); n = m.stufe(72, 40, 22); k = m.stufe(34, 18, 9); H = [RU.ring(.80+(OBEN-.80)*i/k, n) for i in range(k+1)]; o = np.array(H[-1]); c = o.mean(0); s = m.stufe(9, 5, 3)
    H += [[tuple(c+(p-c)*(.55+.45*math.cos(q) if q < 1.5 else 0)+np.array([0, .035*math.sin(q), 0])) for p in o] for q in (math.pi/2*i/s for i in range(1, s+1))]; fl(m, 'Jacke', H)
    f = lambda u, v, h: RU.x(1.000+v, u, h); auflage(m, 'JackeTief', f, .046, .195, .0085, 14, 72, kissen=.35)
    for s_ in (-1, 1): m.tube('Naht', [RU.x(.82+.36*i/20, s_*.038, .0078) for i in range(21)], .0022, 5)
    for y in (1.135, .905):
        p = RU.x(y, .0, .021); m.lathe('LederHell', [(0, -.031), (.0062, -.030), (.0098, -.012), (.0104, 0), (.0098, .012), (.0062, .030), (0, .031)], p, (1., 0, 0), 14, 60); m.tube('LederTief', [add(p, (0, .0112*math.cos(a), .0112*math.sin(a))) for a in (TAU*i/14 for i in range(14))], .0034, 6, closed=True)
        for x0 in (-.060, .060):
            for e in (-1, 1): m.tube('LederTief', [RU.x(y+e*.005, x0, .008), RU.x(y+e*.0075, x0*.55, .012), RU.x(y+e*.004, x0*.12, .013)], .0030, 6)
            m.disc('LederTief', RU.x(y, x0, .004), norm(sub(RU.x(y, x0, .05), RU.x(y, x0, 0))), .0125, .008, .003, 14)
    k = 56; sweep(m, 'Leder', [RU.ort(1.005, TAU*i/k, .009) for i in range(k)], Y, .044, .013, .4, True, 2); c = RU.x(1.005, 0, .020); m.box('Brass', c, (.074, .058, .012), .005); m.box('LederTief', add(c, (0, 0, -.004)), (.046, .032, .012), .003); m.box('Brass', add(c, (.004, 0, -.010)), (.050, .007, .007), .002, seg=1)
    export(m, ziel, gen='art/claude-cozy/figur/schwimmbauch.py'); auflegen(ziel, ziel, STOFF.get, '../texturen', .55, samen='figur')
if __name__ == '__main__':
    Z = os.path.normpath(os.path.join(HIER, '..', '..', '..', 'assets', 'models', 'player')); alt = dict(MATS)
    for g, e in ((0, ''), (1, '_gast')):
        if g: [MATS.__setitem__(k, (v,)+tuple(MATS[k][1:])) for k, v in GAST.items()]
        q = os.path.join(HIER, f'schwimmbauch{e}.glb'); bauch(q)
        if '--ablegen' in sys.argv:
            D, B = load(q); [i.__setitem__('uri', 'texturen/'+os.path.basename(i['uri'])) for i in D['images']]; fehlt = [i['uri'] for i in D['images'] if not os.path.exists(os.path.join(Z, i['uri']))]; assert not fehlt, fehlt
            glb(os.path.join(Z, f'schwimmbauch{e}.glb'), D, bytearray(B[:D['buffers'][0]['byteLength']]))
