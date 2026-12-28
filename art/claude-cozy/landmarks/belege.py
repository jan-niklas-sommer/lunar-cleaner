"""Bildbelege nach review/: vier Ansichten, verschneit, LOD-Bogen, Uebersicht. python -B belege.py   (Pillow, Chrome oder Edge und Netz fuer three.js; E240_DEPS wie im Dorf)"""
import concurrent.futures as cf, os, sys
HIER = os.path.dirname(os.path.abspath(__file__)); RE = os.path.join(HIER, 'review'); os.makedirs(RE, exist_ok=True); sys.path[:0] = [os.path.join(os.path.dirname(HIER), 'infrastructure')]
if os.environ.get('E240_DEPS'): sys.path.append(os.environ['E240_DEPS'])
R = dict(twin=(14, 2.3, .42), ridge=(14, 1.5, .42), crescent=(13.5, .9, .6), natural_geothermal_vent=(.80, .03, .75), natural_exposed_lava_pool=(.78, 0, .75)); V = 'claude-cozy/landmarks/'; FROST = ('twin', 'ridge', 'crescent')
def lauf(j):
    from bogen import viele
    viele(j)
def kacheln(ziel, namen, s):
    from PIL import Image
    I = [Image.open(os.path.join(RE, n)) for n in namen]; w, h = I[0].size; b = Image.new('RGB', (w*s, h*-(-len(I)//s)), '#eef6f8')
    for i, x in enumerate(I): b.paste(x, (i % s*w, i//s*h))
    b.save(os.path.join(RE, ziel), quality=86); [x.close() for x in I]; [os.remove(os.path.join(RE, n)) for n in namen]
A = lambda r, h, e, x, z: [x*r*.62, h+r*e, z*r*.78, 0, h, 0, 34]
if __name__ == '__main__':
    J = [[], [], []]; U = []
    for i, (n, v) in enumerate(R.items()):
        o = dict(k=v[0]*.55, boden=0); g = lambda l, f: dict(g=f'{V}{n}_lod{l}.glb', titel=f'{n} LOD{l}'+(' verschneit' if f else ''), **(dict(dazu=[dict(g=f'{V}{n}_frost_lod{l}.glb')]) if f else {})); p = lambda x: os.path.join(RE, x)
        J[i % 3] += [(p(n+'.jpg'), [g(0, 0)], [A(*v, x, q) for x, q in ((-1, -1), (1, -1), (1, 1), (-1, 1))], dict(o, w=640, h=520)), (p(f'lod_{n}.jpg'), [g(l, n in FROST) for l in range(3)], [A(*v, -1, -1)], dict(o, w=480, h=390)), (p(f'neu_{n}.jpg'), [g(0, 0)], [A(*v, -1, -1)], dict(o, w=640, h=520))]; U.append(f'neu_{n}.jpg')
        if n in FROST: J[i % 3].append((p(f'schnee_{n}.jpg'), [g(0, 1)], [A(*v, -1, -1)], dict(o, w=640, h=520))); U.append(f'schnee_{n}.jpg')
    with cf.ThreadPoolExecutor(3) as ex: list(ex.map(lauf, J))
    kacheln('lod.jpg', [f'lod_{n}.jpg' for n in R], 1); kacheln('uebersicht.jpg', U, 4); print(sorted(os.listdir(RE)))
