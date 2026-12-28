"""Bildbelege nach review/: vier Ansichten, LOD-Vergleich, Vorher/Nachher, Masken. python -B belege.py   (Pillow, Chrome oder Edge und Netz fuer three.js; E240_DEPS wie im Dorf)"""
import concurrent.futures as cf, os, sys
HIER = os.path.dirname(os.path.abspath(__file__)); RE = os.path.join(HIER, 'review'); sys.path[:0] = [os.path.join(os.path.dirname(HIER), 'infrastructure')]
if os.environ.get('E240_DEPS'): sys.path.append(os.environ['E240_DEPS'])
R = dict(fossil=(2.2, .12), dinosaur=(5.0, .32), giant_creature=(5.2, .48), treasure=(1.9, .3), wreck=(4.4, .5), research_station=(4.1, .65), alien_technology=(3.2, .52)); V = 'claude-cozy/discoveries/'
def lauf(j):
    from bogen import viele
    viele(j)
def kacheln(ziel, namen, s):
    from PIL import Image
    I = [Image.open(os.path.join(RE, n)) for n in namen]; w, h = I[0].size; b = Image.new('RGB', (w*s, h*-(-len(I)//s)), '#eef6f8')
    for i, x in enumerate(I): b.paste(x, (i % s*w, i//s*h))
    b.save(os.path.join(RE, ziel), quality=86); [x.close() for x in I]; [os.remove(os.path.join(RE, n)) for n in namen]
A = lambda r, h, x, z: [x*r*.62, h+r*.42, z*r*.78, 0, h, 0, 34]
if __name__ == '__main__':
    J = [[], [], []]
    for i, (n, (r, h)) in enumerate(R.items()):
        o = dict(k=r*.55, boden=-.001); z = [dict(g=f'{V}{n}_lod{l}.glb', titel=f'{n} LOD{l}') for l in range(3)]
        J[i % 3] += [(os.path.join(RE, n+'.jpg'), [dict(g=f'{V}{n}_lod0.glb', titel=n)], [A(r, h, x, q) for x, q in ((-1, -1), (1, -1), (1, 1), (-1, 1))], dict(o, w=640, h=520)), (os.path.join(RE, f'lod_{n}.jpg'), z, [A(r, h, -1, -1)], dict(o, w=480, h=390)), (os.path.join(RE, f'neu_{n}.jpg'), z[:1], [A(r, h, -1, -1)], dict(o, w=640, h=520))]
    with cf.ThreadPoolExecutor(3) as ex: list(ex.map(lauf, J))
    kacheln('lod.jpg', [f'lod_{n}.jpg' for n in R], 1); kacheln('uebersicht.jpg', [f'neu_{n}.jpg' for n in R], 4); print(sorted(os.listdir(RE)))
