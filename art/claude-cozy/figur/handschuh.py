"""Dreifinger-Handschuh nach dem Aufbau echter Wintermodelle: Stoffruecken mit Steppwuelsten, Leder auf Handflaeche, Kuppen und Daumen, umlaufende Ziernaht, Riemen am Handgelenk.
Eine einzige geschlossene Huelle; Zeigefinger, Fach (Mittel-, Ring-, kleiner Finger) und Daumen biegen ueber weiche Gewichte.
Handraum wie im Spiel: Griffstange senkrecht bei x = -.039, z = .008; Handgelenk hinten (+Z), Zeigefinger oben (+Y), Handruecken +X. Rechte Hand; links gespiegelt.
Modelliert ist die offene Hand (Fingergelenke 0) mit Daumen in Greiflage; positive Beugung schliesst um die Griffstange."""
from figurkit import *
STUETZE, NORMALE = np.array([.10865254461765289, .014874422699213028, .0024436505809426294]), np.array([.8, .3, -.5196152422706632])     # Handflaechenpunkt der Koop-Gesten
r_ = lambda grad, y=0.: norm_(np.array([-math.sin(math.radians(grad)), y, -math.cos(math.radians(grad))]))
# Finger: Wurzel, Richtungen, Laengen, Radien, halbe Breite des Fachs
Z = dict(o=np.array((.047, .046, -.024)), d1=r_(38, .05), d2=r_(45, .02), l1=.058, l2=.043, r=(.0205, .0185, .0165), f=(0., 0., 0.))
F = dict(o=np.array((.046, -.022, -.024)), d1=r_(38, -.02), d2=r_(47), l1=.066, l2=.042, r=(.0245, .0225, .0190), f=(.0215, .0200, .0120))
DO, D1, D2 = np.array((.038, .024, .040)), np.array((.000, .040, .049)), np.array((-.046, .048, .034))                    # Daumen: Wurzel, Knick, Kuppe
for q in (Z, F): q['k'] = q['o']+q['d1']*q['l1']; q['e'] = q['k']+q['d2']*q['l2']
GELENK = {'Joint_Finger_1': Z['o'], 'Joint_Finger_2': (.046, .005, -.024), 'Joint_Finger_3': F['o'], 'Joint_Finger_4': (.046, -.049, -.024), 'Joint_Thumb': DO}
RUHE_W = {'Joint_Finger_1': -.22, 'Joint_Finger_1_Tip': .10, 'Joint_Thumb': -.80, **{f'Joint_Finger_{i}': -.14 for i in (2, 3, 4)}, **{f'Joint_Finger_{i}_Tip': .24 for i in (2, 3, 4)}}          # locker haengende Hand; der Daumen steht nur beim Greifen auf 0
def smin(a, b, k): h = np.clip(.5+.5*(b-a)/k, 0, 1); return b*(1-h)+a*h-k*h*(1-h)
def ellipsoid(P, c, r): r = np.array(r); q = (P-np.array(c))/r; k = np.linalg.norm(q, axis=-1); g = np.linalg.norm(q/r, axis=-1); return k*(k-1)/(g+1e-9)
def kegel(P, a, b, ra, rb, fa=0., fb=0.):
    """Kapsel mit wachsendem Radius; fa, fb = halbe Breite entlang Y"""
    a, b = np.asarray(a, float), np.asarray(b, float); u = b-a; t = np.clip(((P-a)@u)/(u@u), 0, 1); d = P-a-u*t[..., None]
    if fa or fb: f = fa+(fb-fa)*t; y = d[..., 1]; d = d.copy(); d[..., 1] = y-np.clip(y, -f, f)
    return np.linalg.norm(d, axis=-1)-(ra+(rb-ra)*t)
def finger(P, q): return smin(kegel(P, q['o']-q['d1']*.020, q['k'], q['r'][0], q['r'][1], q['f'][0], q['f'][1]), kegel(P, q['k'], q['e'], q['r'][1], q['r'][2], q['f'][1], q['f'][2]), .006)
def daumen(P): return smin(kegel(P, DO, D1, .0245, .0205), kegel(P, D1, D2, .0205, .0165), .010)
def koerper(P):
    """flacher Handteller: runder Kasten, der zum Handgelenk schmaler wird"""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]; t = np.clip((z+.02)/.105, 0, 1); t = t*t*(3-2*t); cx, cy, hx, hy = .060+.010*t, -.006-.041*t, .040+.002*t, .066-.021*t; p = 2.7+(2.1-2.7)*t
    dz = np.maximum(0, .000-z)/.046+np.maximum(0, z-.092)/.012; r = ((np.abs(x-cx)/hx)**p+(np.abs(y-cy)/hy)**p+dz**p)**(1/p); d = (r-1)*np.minimum(hx, .046)
    d = smin(d, ellipsoid(P, (.026, -.026, .016), (.030, .046, .038)), .022); return smin(d, ellipsoid(P, (.034, .014, .046), (.030, .032, .034)), .020)              # Ballen, Daumenansatz
def grund(P): return smin(smin(koerper(P), smin(finger(P, Z), finger(P, F), .0035), .015), daumen(P), .017)
def lederfeld(P):
    """> 0 Leder, < 0 Stoff, ungefaehr in Metern"""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]; g = .050+.012*np.clip((z-.03)/.06, 0, 1)-x
    for q in (Z, F):
        t = (P-q['o'])@q['d1']; m = st(-.012, .020, t); n = np.array([-q['d1'][2], 0, q['d1'][0]]); n2 = np.array([-q['d2'][2], 0, q['d2'][0]]); u = np.where((P-q['k'])@norm_(q['d1']+q['d2']) > 0, -((P-q['k'])@n2), -((P-q['o'])@n)); u = np.maximum(u, (P-q['k'])@q['d2']-q['l2']*.42)
        w = m*st(.012, -.002, finger(P, q)); g = g*(1-w)+u*w
    return smax(g, .012-daumen(P), .010)
def smax(a, b, k): return -smin(-a, -b, k)
def polster(P):
    """Steppwuelste quer ueber den Stoffruecken, feine Falten am Handgelenk und in den Beugen"""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]; g = lederfeld(P); s = st(.000, -.014, g); v = -z+.0035*np.sin(y*38); w = np.abs(np.sin(np.pi*(v+.052)/.034)); d = .0062*s*(w**.55-.62)*st(.080, .066, z)
    a = np.arctan2(y+.047, x-.070); d = d+.0016*np.sin(13*a+20*z)*st(.052, .070, z)*st(.110, .092, z)
    for q in (Z, F): u = (P-q['k'])@norm_(q['d1']+q['d2']); d = d-.0022*np.exp(-(u/.0035)**2)*st(-.004, .010, g)
    return d
def huelle(P):
    """hinter der Anlageebene der Koop-Gesten weich begrenzt; der gepolsterte Knoechel beruehrt sie im vereinbarten Punkt"""
    n = NORMALE/np.linalg.norm(NORMALE); return smin(smax(grund(P)-polster(P), (P-STUETZE)@n+.0030, .012), np.linalg.norm(P-(STUETZE-n*.034), axis=-1)-.034, .010)
def netz(f, lo, hi, h):
    """glattes geschlossenes Netz der Nullflaeche (Surface Nets), Normalen aus dem Feld"""
    ax = [np.arange(l, u+h, h) for l, u in zip(lo, hi)]; G = np.stack(np.meshgrid(*ax, indexing='ij'), -1); D = f(G); S = D < 0; n = np.array(D.shape); assert not (S[0].any() or S[-1].any() or S[:, 0].any() or S[:, -1].any() or S[:, :, 0].any() or S[:, :, -1].any())
    z = np.zeros(n-1, int)
    for i in range(8): o = [(i >> k) & 1 for k in range(3)]; z += S[tuple(slice(o[k], n[k]-1+o[k]) for k in range(3))]
    ID = -np.ones(n-1, int); akt = np.argwhere((z > 0) & (z < 8)); ID[tuple(akt.T)] = np.arange(len(akt)); P = np.array(lo)+(akt+.5)*h; Q = []
    for k in range(3):
        a, b = (k+1) % 3, (k+2) % 3; e = np.argwhere(np.diff(S.astype(int), axis=k) != 0); d = np.eye(3, dtype=int); Q.append(np.stack([ID[tuple((e-x*d[a]-y*d[b]).T)] for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))], 1))
    Q = np.concatenate(Q); E = np.concatenate([Q[:, [i, (i+1) % 4]] for i in range(4)]); E = np.concatenate([E, E[:, ::-1]]); gr = np.bincount(E[:, 0], minlength=len(P))[:, None]
    def grad(P): e = 2e-4; return np.stack([f(P+e*np.eye(3)[k])-f(P-e*np.eye(3)[k]) for k in range(3)], -1)/(2*e)
    for i in range(12):                                                                                                                                   # gleichmaessig verteilen und auf die Flaeche ziehen
        if i < 9: M = np.stack([np.bincount(E[:, 0], P[E[:, 1], k], len(P)) for k in range(3)], 1)/gr; P = P+.5*(M-P)
        g = grad(P); s = f(P)/((g*g).sum(-1)+1e-9); P = P-np.clip(s, -h, h)[:, None]*g*.9
    N = grad(P); N /= np.linalg.norm(N, axis=1, keepdims=True); T = np.concatenate([Q[:, [0, 1, 2]], Q[:, [0, 2, 3]]]); g = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); dreh = (g*N[T].sum(1)).sum(1) < 0; T[dreh] = T[dreh][:, ::-1]; return P, N, T
def schneiden(P, N, T, g):
    """Netz sauber entlang g = 0 teilen -> Dreiecke (Leder, Stoff) und Schnittstrecken"""
    A, B, S = [], [], []; lerp = lambda i, j: (lambda t: (P[i]+(P[j]-P[i])*t, norm_(N[i]+(N[j]-N[i])*t)))(g[i]/(g[i]-g[j])); q = lambda i: (P[i], N[i]); pos = g > 0
    for t in T:
        c = pos[t].sum()
        if c in (0, 3): (A if c else B).append([q(i) for i in t]); continue
        k = next(k for k in range(3) if pos[t[k]] == (c == 1)); a, b, d = t[k], t[(k+1) % 3], t[(k+2) % 3]; ab, ad = lerp(a, b), lerp(a, d); X, Y = (A, B) if c == 1 else (B, A); X.append([q(a), ab, ad]); Y += [[ab, q(b), q(d)], [ab, q(d), ad]]; S.append((ab, ad))
    return A, B, S
def ketten(S):
    """Schnittstrecken zu Linienzuegen verbinden"""
    key = lambda v: tuple(np.round(v[0]*1e6).astype(int)); N, V = {}, {}
    for a, b in S:
        ka, kb = key(a), key(b)
        if ka != kb: V[ka], V[kb] = a, b; N.setdefault(ka, []).append(kb); N.setdefault(kb, []).append(ka)
    o = []; frei = set(V)
    while frei:
        k = next((x for x in frei if len(N[x]) == 1), next(iter(frei))); L = [k]; frei.discard(k)
        while (w := next((x for x in N[L[-1]] if x in frei), None)) is not None: L.append(w); frei.discard(w)
        zu = len(L) > 8 and L[0] in N[L[-1]]
        if len(L) > 8: o.append((np.array([V[x][0] for x in L]), np.array([V[x][1] for x in L]), zu))
    return o
def gleich(P, N, zu, ds):
    """Linienzug glaetten und in gleichen Abstaenden abtasten"""
    if zu: P, N = np.r_[P, P[:1]], np.r_[N, N[:1]]
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; n = max(6, round(s[-1]/ds)); x = np.linspace(0, s[-1], n+1); f = lambda A: np.stack([np.interp(x, s, A[:, k]) for k in range(3)], 1); P, N = f(P), f(N)
    for _ in range(2):
        for A in (P, N): A[1:-1] = (A[:-2]+2*A[1:-1]+A[2:])/4
    return (P[:-1], N[:-1]) if zu else (P, N)
class Hand:
    """rechte Hand; Linke spiegelt"""
    def __init__(self, lod):
        h = (.0047, .0072, .0110)[lod]; P, N, T = netz(huelle, (-.080, -.100, -.185), (.130, .090, .150), h); d = P@NORMALE; print('Handebene gekappt um', round(1000*max(0, d.max()-STUETZE@NORMALE), 1), 'mm'); P = P-np.maximum(0, d-(STUETZE@NORMALE-2e-5))[:, None]*NORMALE/(NORMALE@NORMALE); P[np.linalg.norm(P-STUETZE, axis=1).argmin()] = STUETZE
        g = lederfeld(P); g = np.where(np.abs(g) < 1e-6, 1e-6, g); self.leder, self.stoff, S = schneiden(P, N, T, g); self.naht = [(*gleich(*k, .005), k[2]) for k in ketten(S)] if lod < 2 else []; self.stich = [(*gleich(*k, .0022), k[2]) for k in ketten(schneiden(P, N, T, np.where(np.abs(g-.0062) < 1e-6, 1e-6, g-.0062))[2])] if lod == 0 else []
HAND = {}
def handschuh(m, s, W):
    H = HAND.setdefault(m.lod, None) or Hand(m.lod); HAND[m.lod] = H; S = np.array([s, 1, 1.]); tp = lambda v: tuple(float(x) for x in v*S)
    m.use(W); m.node(W+'/Palm', W); m.node(W+'/Palm/Ziernaht', W+'/Palm'); m.use(W+'/Palm')
    for mat, D in (('HandLeder', H.leder), ('Handstoff', H.stoff)): m.roh(mat, [tuple((tp(p), tp(n)) for p, n in (t if s > 0 else t[::-1])) for t in D])
    m.use(W+'/Palm/Ziernaht')
    for P, N, zu in H.naht: rohr(m, 'HandPaspel', P+N*.0004, N, zu, .0024, .0017, S, 6)
    for P, N, zu in H.stich:
        for i in range(0, len(P)-3, 4): rohr(m, 'HandNaht', P[i:i+3]+N[i:i+3]*np.array([[.0004], [.0010], [.0004]]), N[i:i+3], False, .0013, .0011, S, 5)
    m.use(W); p = lambda x, y, z: (s*x, y, z); c = (s*.070, -.047, 0); a_ = [TAU*i/m.stufe(36, 18, 10) for i in range(m.stufe(36, 18, 10))]
    m.lathe('Handstoff', [(0, .090), (.044, .090), (.0495, .094), (.0500, .100), (.0460, .107), (0, .107)], c, (0, 0, 1), m.stufe(36, 18, 10), 50)                    # Stulpe
    sweep(m, 'HandRiemen', [add(c, (.0465*math.cos(a), .0495*math.sin(a), .0835)) for a in a_], (0, 0, 1), .0155, .0065, .4, True, 2)
    m.box('Brass', p(.1185, -.040, .0835), (.007, .026, .023), .003); m.box('HandRiemen', p(.1205, -.040, .0835), (.007, .015, .012), .002)
def rohr(m, mat, P, N, zu, b, h, S, n):
    """flacher Wulst auf der Flaeche: b seitlich, h hoch"""
    T = np.roll(P, -1, 0)-np.roll(P, 1, 0) if zu else np.gradient(P, axis=0); T /= np.linalg.norm(T, axis=1, keepdims=True)+1e-12; U = np.cross(N, T); U /= np.linalg.norm(U, axis=1, keepdims=True)+1e-12; R = []
    for i in range(len(P)): e = 1. if zu or 0 < i < len(P)-1 else .45; R.append([tuple((P[i]+U[i]*b*e*math.cos(w)+N[i]*h*e*math.sin(w))*S) for w in (TAU*j/n for j in range(n))])
    if zu: R.append(R[0])
    fl(m, mat, R, kappen=(not zu, not zu)) if not zu else _ring(m, mat, R)
def _ring(m, mat, R):
    A = np.array(R); c = A.mean(1, keepdims=True); Q = np.cross((np.roll(A, -1, 1)-A)[:-1], A[1:]-A[:-1]); v = (Q*(A[:-1]-c[:-1])).sum()
    from naturkit import haut; haut(m, mat, [r[::-1] for r in R] if v < 0 else R)
# ---------------------------------------------------------------- Gelenke und Gewichte
KNOCHEN = ['Hand', 'Joint_Finger_1', 'Joint_Finger_1_Tip', 'Joint_Finger_3', 'Joint_Finger_3_Tip', 'Joint_Thumb']
def gewichte(P):
    """Punkte im rechten Handraum -> Gewichte je KNOCHEN; benachbarte Punkte gehen stufenlos ineinander ueber"""
    dz, df, dd = finger(P, Z), finger(P, F), daumen(P); W = np.zeros((len(P), 6)); teil = st(-.006, .006, df-dz); td = (P-DO)@norm_(D1-DO); w = st(-.006, .034, td)*st(.020, .001, dd); W[:, 5] = w; rest = 1-w
    for q, d, a, i in ((Z, dz, teil, 1), (F, df, 1-teil, 3)): f = st(-.024, .020, (P-q['o'])@q['d1'])*st(.024, .004, d)*a*rest; k = st(-.017, .017, (P-q['k'])@norm_(q['d1']+q['d2'])); W[:, i] += f*(1-k); W[:, i+1] += f*k
    W[:, 0] = np.maximum(0, 1-W[:, 1:].sum(1)); return W/W.sum(1, keepdims=True)
def handhaut(D, B, put):
    """Huelle und Naht je Hand an Handgelenk und Fingergelenke haengen; Punkte bleiben im Handraum der offenen Hand"""
    N = D['nodes']; I0 = matrizen(D, {k: (0, 0, 0, 1) for k in GELENK if k != 'Joint_Thumb'} | {f'Joint_Finger_{i}_Tip': (0, 0, 0, 1) for i in range(1, 5)} | {'Joint_Thumb': (0, 0, 0, 1)}); W = I0
    for q, s in (('R', 1), ('L', -1)):
        h = next((i for i, n in enumerate(N) if n['name'] in ('Joint_Hand_'+q, 'Grip_'+q)), None); unter = []
        if h is None: continue
        def go(i): unter.append(i); [go(c) for c in N[i].get('children', [])]
        go(h); J_ = [h]+[next(i for i in unter if N[i]['name'] == k) for k in KNOCHEN[1:]]; Mi = np.linalg.inv(W[h]); IB = np.stack([np.linalg.inv(Mi@W[j]) for j in J_]).transpose(0, 2, 1).reshape(-1, 16)
        D.setdefault('skins', []).append(dict(name='Handschuh_'+q, joints=J_, inverseBindMatrices=put(IB.astype('<f4'), 'MAT4', 5126)))
        for i in unter:
            if 'mesh' not in N[i] or not ('Palm' in N[i]['name'] or 'Ziernaht' in N[i]['name']): continue
            assert np.abs(Mi@W[i]-np.eye(4)).max() < 1e-6; N[i]['skin'] = len(D['skins'])-1
            for p in D['meshes'][N[i]['mesh']]['primitives']:
                P = acc(D, B, p['attributes']['POSITION']).astype(float)*[s, 1, 1]; G = gewichte(P); o = np.argsort(-G, 1)[:, :4]; g = np.take_along_axis(G, o, 1); g[g < .004] = 0; g /= g.sum(1, keepdims=True); o = np.where(g > 0, o, 0); p['attributes'].update(JOINTS_0=put(o.astype('u1'), 'VEC4', 5121, 34962), WEIGHTS_0=put(g.astype('<f4'), 'VEC4', 5126, 34962))
def gelenke(D):
    """Fingergelenke des Skeletts an den neuen Handschuh setzen"""
    def go(i, s):
        n = D['nodes'][i]; k = n['name']; s = 1 if k.startswith(('Joint_', 'Grip_')) and k.endswith('_R') else -1 if k.startswith(('Joint_', 'Grip_')) and k.endswith('_L') else s; q = lambda a: [0, math.sin(s*a/2), 0, math.cos(s*a/2)]
        if k in GELENK: x = GELENK[k]; n['translation'] = [float(s*x[0]), float(x[1]), float(x[2])]; n['rotation'] = q(RUHE_W[k])
        elif k.startswith('Joint_Finger_') and k.endswith('_Tip'): f = Z if '_1_' in k else F; v = f['d1']*f['l1']; n['translation'] = [float(s*v[0]), float(v[1]), float(v[2])]; n['rotation'] = q(RUHE_W[k])
        for c in n.get('children', []): go(c, s)
    for i in D['scenes'][0]['nodes']: go(i, 1)
    for n in D['nodes']:
        if n['name'].endswith('/Palm'): n['name'] = 'Palm'
        if n['name'].endswith('/Ziernaht'): n['name'] = 'Ziernaht'
def freiraum(datei):
    """wie die Messung im Spiel: Abstand aller uebrigen Handteile hinter dem Handflaechenpunkt bei offener Hand, verlangt sind ueber 4 mm und mindestens 5 Teile"""
    d, b = load(datei); W = matrizen(d, {n['name']: (0, 0, 0, 1) for n in d['nodes'] if n['name'].startswith('Joint_Finger_')}); o = {}; N = d['nodes']
    for q, s in (('R', 1), ('L', -1)):
        h = next((i for i, n in enumerate(N) if n['name'] in ('Joint_Hand_'+q, 'Grip_'+q)), None)
        if h is None: continue
        Mi = np.linalg.inv(W[h]); n_ = NORMALE*[s, 1, 1]; pm, an = [], []
        def go(i, palm):
            palm |= N[i]['name'] == 'Palm'
            for p in d['meshes'][N[i]['mesh']]['primitives'] if 'mesh' in N[i] else []: v = acc(d, b, p['attributes']['POSITION']).astype(float); M = Mi@W[i]; (pm if palm else an).append(v@M[:3, :3].T+M[:3, 3])
            for c in N[i].get('children', []): go(c, palm)
        go(h, False); t = len(pm)+len(an); pm = np.concatenate(pm); i = (pm@n_).argmax(); o[q] = dict(teile=t, versatz_mm=round(float(np.linalg.norm(pm[i]-STUETZE*[s, 1, 1])*1000), 3), luft_mm=round(float((pm@n_).max()-max((a@n_).max() for a in an))*1000, 2))
    return o
