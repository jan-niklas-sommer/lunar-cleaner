"""Bildbelege nach review/: alle Modelle, Nahansichten, Stufen, Vergleich mit den Originalen. python -B belege.py   (Pillow, Chrome oder Edge und Netz fuer three.js; E240_DEPS wie im Dorf)"""
import concurrent.futures as cf, json, os, sys
HIER = os.path.dirname(os.path.abspath(__file__)); RE = os.path.join(HIER, 'review'); os.makedirs(RE, exist_ok=True); sys.path[:0] = [os.path.join(os.path.dirname(HIER), 'infrastructure')]
if os.environ.get('E240_DEPS'): sys.path.append(os.environ['E240_DEPS'])
M = json.load(open(os.path.join(HIER, 'manifest.json'), encoding='utf-8'))['modelle']; GR = dict(baeume=('trees/', 'conifers/'), pflanzen=('shrub-flower/', 'groundcover/', 'fungi/'), gestein=('rocks-deadwood/',))
def lauf(j):
    from bogen import viele
    viele(j)
def kacheln(ziel, namen, s):
    from PIL import Image
    I = [Image.open(os.path.join(RE, n)) for n in namen]; w, h = I[0].size; b = Image.new('RGB', (w*s, h*-(-len(I)//s)), '#eef6f8')
    for i, x in enumerate(I): b.paste(x, (i % s*w, i//s*h))
    b.save(os.path.join(RE, ziel), quality=84); [x.close() for x in I]; [os.remove(os.path.join(RE, n)) for n in namen]
if __name__ == '__main__':
    J = [[] for _ in range(4)]; T = {}
    for i, (k, v) in enumerate(M.items()):
        h, r = v['hoehe_radius_fuss'][0][:2]; n = k.split('/')[-1]; R = max(r, h*.55); g = next(a for a, p in GR.items() if k.startswith(p)); fern_ = [-R*1.9, h*.5+R*.7, -R*2.7, 0, h*.47, 0, 34]; nah = [-R*.85, h*.62+R*.25, -R*1.15, 0, h*.42, 0, 36] if g != 'baeume' else [-h*.20, h*.30, -h*.34, 0, h*.24, 0, 46] if k.startswith('trees/') else [-R*1.25, h*.34, -R*1.45, 0, h*.30, 0, 34]
        o = dict(k=R, boden=0, w=400, h=400); neu = lambda l, t: dict(g=f'claude-cozy/nature/{k}_lod{l}.glb', titel=t); alt = dict(g=f'vegetation/{k}_lod0.glb', titel=f'{n} bisher')
        for art, D, A in (('alle', [neu(0, n)], [fern_]), ('nah', [neu(0, n)], [nah]), ('lod', [neu(l, f'{n} LOD{l}') for l in range(3)], [fern_]), ('vergleich', [alt, neu(0, 'neu')], [fern_])): d = f'_{art}_{n}.jpg'; J[i % 4].append((os.path.join(RE, d), D, A, o)); T.setdefault(f'{art}_{g}.jpg', []).append(d)
    with cf.ThreadPoolExecutor(4) as ex: list(ex.map(lauf, J))
    for z, L in T.items(): kacheln(z, L, dict(alle=5, nah=5).get(z.split('_')[0], 2))
    print(sorted(os.listdir(RE)))
