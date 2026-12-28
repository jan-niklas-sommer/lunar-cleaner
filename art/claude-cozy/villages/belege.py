"""Bildbelege nach review/. python -B belege.py [dorf|haeuser|innen|details|lod ...]   (Pillow, Chrome oder Edge und Netz fuer three.js)"""
import concurrent.futures as cf, math, os, random, sys
HIER = os.path.dirname(os.path.abspath(__file__)); INF = os.path.join(os.path.dirname(HIER), 'infrastructure'); sys.path[:0] = [INF]
if os.environ.get('E240_DEPS'): sys.path.append(os.environ['E240_DEPS'])
RE = os.path.join(HIER, 'review'); V = 'claude-cozy/villages/'; W = 'vegetation/'; ORT = dict(scheune='nebengebaeude', schuppen='nebengebaeude')
HAUS = dict(huette_foerster=(14.5, 2.9), huette_baecker=(17, 2.9), huette_weber=(16, 2.9), huette_ausguck=(18.5, 4.5), huette_fischer=(15.5, 2.9), huette_kraeuter=(14.5, 2.7), scheune=(20, 3.5), schuppen=(11, 1.8))
DET = dict(brunnen=(7.4, 1.5), zaun=(3.6, .5), zaun_pfosten=(2.8, .5), gartentor=(4.8, 1.1), laternenmast=(5.8, 1.4), wegweiser=(5, 1.3), bank=(3.2, .45), holzlager=(5, .8), hackklotz=(2.8, .3), handkarren=(4.4, .5), briefkasten=(3, .8), hochbeet=(3.4, .3), waescheleine=(5.6, 1.), steg=(4.8, .2), ruderboot=(4.8, .2), vogelhaus=(4.4, 1.2), dorfbogen=(11, 2.4), veranda_modul=(8.6, 1.5))
pfad = lambda n, l=0, f='': f'{V}{ORT.get(n, "haeuser" if n in HAUS else "details")}/{n}{f}_lod{l}.glb'
def lauf(j):
    """bogen.viele, auf Wunsch mit der Dorfseite dieses Ordners"""
    art, jobs = j
    if art != 'dorf': import bogen; return bogen.viele(jobs)
    q = open(os.path.join(INF, 'bogen.py'), encoding='utf-8').read(); assert 'infrastructure/bogen.html' in q; ns = dict(__file__=os.path.join(INF, 'bogen.py')); exec(q.replace('infrastructure/bogen.html', 'villages/dorf.html'), ns); ns['viele'](jobs)
def dorf():
    M = []; z = random.Random(5)
    def s(n, x, zz, ry=0., lampen=True, y=0.): M.append(dict(g=pfad(n), frost=pfad(n, 0, '_frost'), pos=[x, y, zz], ry=ry, lampen=lampen))
    def blick(x, zz, zx=0., zz2=0.): return math.atan2(x-zx, zz-zz2)          # Vorderseite (-Z) zum Zielpunkt
    H = [('huette_fischer', -16.5, -3), ('huette_foerster', -14, 10.5), ('huette_ausguck', -5.2, 18.5), ('huette_weber', 6.5, 18.5), ('huette_baecker', 15.5, 9.5), ('huette_kraeuter', 16.5, -4.5)]; Wg = [[0, -40, 0, 0]]
    for n, x, zz in H: ry = blick(x, zz); s(n, x, zz, ry); Wg.append([0, 0, x-math.sin(ry)*5.2, zz-math.cos(ry)*5.2])
    s('scheune', 25, 24, blick(25, 24, 8, 4)); s('schuppen', -23.5, 21, blick(-23.5, 21, -4, 4)); s('brunnen', 0, 0, .5); s('dorfbogen', 0, -13); s('wegweiser', 3.0, -10.6, .2)
    for x, zz, a in ((-4.8, -5.2, 0), (4.8, -5.2, math.pi), (-5.6, 5.4, 0), (5.8, 5.4, math.pi), (-3.2, -17.5, 0), (3.2, -17.5, math.pi)): s('laternenmast', x, zz, a)
    s('bank', -3.9, 1.6, blick(-3.9, 1.6)); s('bank', 3.9, 1.4, blick(3.9, 1.4)); s('handkarren', 5.6, -8.2, 2.3); s('holzlager', -20.2, 13.2, .9); s('hackklotz', -17.6, 15.6, .4); s('waescheleine', 21.5, 3.4, 1.2); s('hochbeet', 10.0, -7.8, .3); s('hochbeet', 12.2, -9.2, .3); s('vogelhaus', -8.6, 1.6, .4); s('briefkasten', 9.4, 7.8, blick(9.4, 7.8)); s('briefkasten', -9.2, 9.4, blick(-9.2, 9.4)); s('veranda_modul', -.2, 9.6, 0.)
    for i in range(5):
        for e in (-1, 1): s('zaun', e*(4.35+2*i), -13, 0)
    [s('zaun_pfosten', e*13.35, -13) for e in (-1, 1)]; t = [-22, -15.5, 5.6]; s('steg', -17.6, -13.2, math.pi/2-.3, y=.06); s('steg', -19.5, -13.8, math.pi/2-.3, y=.06); s('ruderboot', -20.6, -16.2, .9, y=-.42)
    A = ['conifers/pine_a', 'conifers/pine_b', 'conifers/pine_sparse', 'trees/birch_a', 'trees/birch_b', 'conifers/pine_sapling']; B = [(m['pos'][0], m['pos'][2]) for m in M]
    while len(M) < 150:
        a, r = z.uniform(-.35, math.pi+.35), z.uniform(29, 50); x, zz = r*math.cos(a), 4+r*math.sin(a)
        if min(math.hypot(x-p, zz-q) for p, q in B) < (3.2 if r > 34 else 6): continue
        t_ = max(0, (math.hypot(x, zz-6)-36)/40); y = t_*t_*(3.5+2.6*math.sin(x*.07+1)*math.cos(zz*.06))*.6; M.append(dict(g=W+A[z.randrange(6)]+'_lod1.glb', pos=[x, y-.05, zz], ry=z.uniform(0, 6.28), s=z.uniform(.85, 1.25))); B.append((x, zz))
    K = dict(modelle=M, wege=Wg, teich=t); weit = [[-4, 14.5, -39, 0, 1.6, 4, 36]]; nah = [[-3.4, 2.2, -10.5, 3.5, 2.5, 9, 52]]; gasse = [[7.6, 1.9, -3.6, -8.5, 2.7, 9.2, 50]]
    return [('dorf', [(os.path.join(RE, f'dorf_{n}.jpg'), 0, a, dict(K, zeit=zt, schmelze=sm))]) for n, a, zt, sm in (('bewohnt', weit, 'abend', 0), ('verschneit', weit, 'tag', 1), ('bewohnt_platz', nah+gasse, 'abend', 0), ('verschneit_platz', nah+gasse, 'tag', 1), ('schmelze_halb', nah, 'tag', .45))]
def vier(n):
    r, h = HAUS[n]; q = .62; A = [[-r*q, h*1.4, -r*.8, 0, h, -.4, 34], [r*q, h*1.4, -r*.8, 0, h, -.4, 34], [r*q, h*1.7, r*.8, 0, h, -.4, 34], [-r*q, h*1.7, r*.8, 0, h, -.4, 34]]
    return (os.path.join(RE, n+'.jpg'), [dict(g=pfad(n), titel=n+' schneefrei'), dict(g=pfad(n), titel='verschneit', dazu=[dict(g=pfad(n, 0, '_frost'))])], A, dict(k=9, boden=-.02, w=560, h=500))
def detail(n): r, h = DET[n]; return (os.path.join(RE, f'detail_{n}.jpg'), [dict(g=pfad(n), titel=n), dict(g=pfad(n), titel='', dazu=[dict(g=pfad(n, 0, '_frost'))])], [[-r*.55, h+r*.35, -r*.8, 0, h, 0, 34], [r*.6, h+r*.35, r*.75, 0, h, 0, 34]], dict(k=r*.8, boden=0, w=420, h=360))
def stufen(n):
    r, h = HAUS.get(n) or DET[n]; return (os.path.join(RE, f'lod_{n}.jpg'), [dict(g=pfad(n, l), titel=f'{n} LOD{l}', dazu=[dict(g=pfad(n, l, '_frost'))] if f else []) for f in (0, 1) for l in (0, 1, 2)], [[-r*.62, h*1.4+r*.05, -r*.8, 0, h, 0, 34]], dict(k=max(.8*r, 1), boden=-.02, w=330, h=300))
INNEN = dict(huette_foerster=[[-2.6, 1.9, -6.6, -.6, 1.3, -2.6, 40], [-.95, 2.0, -2.0, .9, 1.1, 2.4, 75], [1.7, 2.1, 2.0, -.9, 1.0, -1.6, 75]], huette_baecker=[[2.6, 1.9, -6.8, 0, 1.3, -2.4, 40], [.2, 2.0, -1.9, -1.5, 1.0, 2.4, 80], [-2.9, 2.1, 1.7, 1.8, 1.0, -.4, 80]], huette_weber=[[4.4, 1.9, -6.8, 1.5, 1.3, -2.3, 40], [1.9, 2.0, -1.8, -1.6, 1.0, 1.8, 80], [-1.4, 2.1, .6, -1.5, 1.0, -4, 80]],
    huette_ausguck=[[3.0, 1.9, -6.4, .7, 1.3, -2.3, 40], [.85, 2.0, -1.9, -.6, 1.0, 2.2, 80], [1.3, 2.1, -.3, -2, 1.0, .1, 80]], huette_fischer=[[3.4, 1.9, -6.9, 1.0, 1.3, -2.5, 40], [1.0, 2.0, -2.2, -.6, 1.0, 2.4, 80], [1.2, 2.1, .6, -1.7, 1.0, -1.2, 80]], huette_kraeuter=[[-2.0, 1.9, -6.6, 0, 1.4, -2.4, 45], [.2, 2.0, -2.1, -1.2, 1.0, 2.4, 80], [1.0, 2.1, 1.4, -1.6, 1.0, -.4, 80]],
    scheune=[[-4, 1.9, -10, 0, 2, -4.6, 45], [0, 1.8, -4, .4, 1.8, 4.5, 80], [.8, 1.8, 3.9, -.5, 1.8, -4.6, 80]])
def innen(n): return (os.path.join(RE, f'innen_{n}.jpg'), [dict(g=pfad(n), titel=n, clip='Tuer', t=1.0 if n == 'scheune' else .649)], INNEN[n], dict(k=9, boden=-.02, w=480, h=390))
def kacheln(ziel, namen, s):
    from PIL import Image
    I = [Image.open(os.path.join(RE, n)) for n in namen]; w, h = I[0].size; b = Image.new('RGB', (w*s, h*-(-len(I)//s)))
    for i, x in enumerate(I): b.paste(x, (i % s*w, i//s*h))
    b.save(os.path.join(RE, ziel), quality=84); [x.close() for x in I]; [os.remove(os.path.join(RE, n)) for n in namen]
if __name__ == '__main__':
    A = sys.argv[1:] or ['dorf', 'haeuser', 'innen', 'details', 'lod']; J = []; os.makedirs(RE, exist_ok=True); teil = lambda L, k: [('b', L[i::k]) for i in range(k)]; N = [*HAUS, *DET]
    if 'dorf' in A: J += dorf()
    if 'haeuser' in A: J += teil([vier(n) for n in HAUS], 2)
    if 'innen' in A: J += teil([innen(n) for n in INNEN], 2)
    if 'details' in A: J += teil([detail(n) for n in DET], 2)
    if 'lod' in A: J += teil([stufen(n) for n in N], 3)
    with cf.ProcessPoolExecutor(4) as ex: list(ex.map(lauf, J))
    if 'innen' in A: kacheln('innen.jpg', [f'innen_{n}.jpg' for n in INNEN], 1)
    if 'details' in A: kacheln('details.jpg', [f'detail_{n}.jpg' for n in DET], 4)
    if 'lod' in A: kacheln('lod.jpg', [f'lod_{n}.jpg' for n in N], 2)
    print(sorted(os.listdir(RE)))
