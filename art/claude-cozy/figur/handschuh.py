"""Dreiteiliger Handschuh: Daumen, Zeigefinger fuer den Abzug, ein gemeinsames Fach fuer Mittel-, Ring- und kleinen Finger.
Handraum wie im Spiel: Griffstange senkrecht bei x = -.039, z = .008; Handgelenk hinten (+Z), Zeigefinger oben (+Y). Rechte Hand; links gespiegelt.
Winkel 0 = offene Hand; positive Beugung schliesst um die Griffstange."""
from figurkit import *
STUETZE, NORMALE = np.array([.10865254461765289, .014874422699213028, .0024436505809426294]), np.array([.8, .3, -.5196152422706632])     # Handflaechenpunkt der Koop-Gesten
GELENK = {'Joint_Finger_1': (.034, .041, -.032), 'Joint_Finger_2': (.040, .005, -.036), 'Joint_Finger_3': (.040, -.022, -.036), 'Joint_Finger_4': (.040, -.049, -.036), 'Joint_Thumb': (.036, .026, .036)}
R_Z, R_F = np.array([-.70, 0, -.714]), np.array([-.87, 0, -.493])                                    # Richtung bei offener Hand
L_Z, L_F = .050, .056; 
RUHE = {'Joint_Finger_1': -.38, 'Joint_Finger_1_Tip': .20, 'Joint_Thumb': -.95, **{f'Joint_Finger_{i}': -.62 for i in (2, 3, 4)}, **{f'Joint_Finger_{i}_Tip': -.22 for i in (2, 3, 4)}}          # locker haengende Hand; der Daumen steht nur beim Greifen auf 0
def smin(a, b, k): h = np.clip(.5+.5*(b-a)/k, 0, 1); return b*(1-h)+a*h-k*h*(1-h)
def ellipsoid(P, c, r): r = np.array(r); q = (P-np.array(c))/r; k = np.linalg.norm(q, axis=-1); g = np.linalg.norm(q/r, axis=-1); return k*(k-1)/(g+1e-9)
def kegel(P, a, b, ra, rb, flach=None):
    """Kapsel von a nach b mit wachsendem Radius; flach = Halbmass entlang Y (Fach fuer drei Finger)"""
    a, b = np.array(a, float), np.array(b, float); P = P.copy()
    if flach is not None: fa, fb = flach; t = np.clip(((P-a)@(b-a))/((b-a)@(b-a)), 0, 1); f = fa+(fb-fa)*t; y = P[..., 1]-(a[1]+(b[1]-a[1])*t); g = .30*f; y = y-np.clip(y, -g, g); P[..., 1] = a[1]+(b[1]-a[1])*t+y*ra/(ra+.70*f)          # praller, runder Querschnitt
    t = np.clip(((P-a)@(b-a))/((b-a)@(b-a)), 0, 1); return np.linalg.norm(P-a-(b-a)*t[..., None], axis=-1)-(ra+(rb-ra)*t)
def netz(f, lo, hi, h):
    """glattes Netz der Nullflaeche (Surface Nets), Normalen aus dem Feld"""
    ax = [np.arange(l, u+h, h) for l, u in zip(lo, hi)]; G = np.stack(np.meshgrid(*ax, indexing='ij'), -1); D = f(G); V = {}; S = D < 0; n = np.array(D.shape); assert not (S[0].any() or S[-1].any() or S[:, 0].any() or S[:, -1].any() or S[:, :, 0].any() or S[:, :, -1].any())
    z = np.zeros(n-1, int)
    for i in range(8): o = [(i >> k) & 1 for k in range(3)]; z += S[tuple(slice(o[k], n[k]-1+o[k]) for k in range(3))]
    ID = -np.ones(n-1, int); akt = np.argwhere((z > 0) & (z < 8)); ID[tuple(akt.T)] = np.arange(len(akt)); P = np.array(lo)+(akt+.5)*h
    def grad(P): e = 1e-4; return np.stack([f(P+e*np.eye(3)[k])-f(P-e*np.eye(3)[k]) for k in range(3)], -1)/(2*e)
    for _ in range(6): g = grad(P); P = P-(f(P)/((g*g).sum(-1)+1e-9))[:, None]*g*.8
    Q = []
    for k in range(3):
        a, b = (k+1) % 3, (k+2) % 3; e = np.argwhere(np.diff(S.astype(int), axis=k) != 0); d = np.eye(3, dtype=int); c = [ID[tuple((e-x*d[a]-y*d[b]).T)] for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]; Q.append(np.stack(c, 1))
    Q = np.concatenate(Q); N = grad(P); N /= np.linalg.norm(N, axis=1, keepdims=True); F = np.concatenate([Q[:, [0, 1, 2]], Q[:, [0, 2, 3]]]); g = np.cross(P[F[:, 1]]-P[F[:, 0]], P[F[:, 2]]-P[F[:, 0]]); dreh = (g*N[F].sum(1)).sum(1) < 0; F[dreh] = F[dreh][:, ::-1]; return P, N, F
def handkoerper(P):
    d = ellipsoid(P, (.060, -.010, .018), (.057, .065, .044)); d = smin(d, kegel(P, (.058, -.022, .035), (.070, -.047, .108), .044, .043), .030)
    d = smin(d, kegel(P, (.030, -.030, .010), (.032, .020, .006), .030, .028), .024)                                                             # Ballen fuellt die Griffseite
    return smin(d, ellipsoid(P, (.040, .026, .036), (.027, .025, .026)), .020)                                                                     # Daumenansatz
def mesh(m, s, f, lo, hi, h, mat='Leder', stuetze=False):
    P, N, F = netz(f, lo, hi, h)
    if stuetze: d = P@NORMALE; mx = STUETZE@NORMALE; i = np.linalg.norm(P-STUETZE, axis=1).argmin(); P = P-np.maximum(0, d-(mx-2e-5))[:, None]*NORMALE/(NORMALE@NORMALE); P[i] = STUETZE
    S = np.array([s, 1, 1.]); P, N = P*S, N*S; F = F if s > 0 else F[:, ::-1]; m.roh(mat, [tuple((tuple(P[k]), tuple(N[k])) for k in t) for t in F])
def dreh_y(v, a): c, s = math.cos(a), math.sin(a); return np.array([v[0]*c+v[2]*s, v[1], -v[0]*s+v[2]*c])
def handschuh(m, s, W):
    h = m.stufe(.0058, .0085, .013); p = lambda x, y, z: (s*x, y, z); c = (s*.070, -.047, 0)
    m.use(W); m.node(W+'/Palm', W); mesh(m, s, handkoerper, (-.075, -.115, -.050), (.135, .085, .170), h, stuetze=True)
    m.use(W); m.lathe('LederTief', [(0, .066), (.047, .066), (.0530, .071), (.0550, .084), (.0545, .135), (0, .135)], c, Z, 30, 50)                       # Stulpe
    sweep(m, 'LederHell', [add(c, (.0555*math.cos(a), .0555*math.sin(a), .088)) for a in (TAU*i/m.stufe(28, 16, 9) for i in range(m.stufe(28, 16, 9)))], Z, .016, .007, .4, True, 2); m.box('Brass', p(.1285, -.047, .088), (.008, .024, .024), .003)
    d0 = np.array(GELENK['Joint_Thumb']); d1, d2 = np.array((.002, .043, .047))-d0, np.array((-.044, .049, .034))-d0; m.use(W+'/Joint_Thumb'); mesh(m, s, lambda P: smin(kegel(P, (0, 0, 0), d1, .0225, .0188), kegel(P, d1, d2, .0188, .0168), .008), (-.115, -.04, -.045), (.04, .06, .05), h*.85)
    # Zeigefinger
    z1, z2 = R_Z*L_Z, dreh_y(R_Z, .16)*.036; m.use(W+'/Joint_Finger_1'); mesh(m, s, lambda P: smin(kegel(P, -R_Z*.012, z1, .0190, .0172), ellipsoid(P, (0, 0, .002), (.0205, .0190, .0205)), .012), (-.075, -.03, -.075), (.04, .03, .04), h*.85)
    m.use(W+'/Joint_Finger_1/Joint_Finger_1_Tip'); mesh(m, s, lambda P: kegel(P, (0, 0, 0), z2, .0172, .0158), (-.07, -.03, -.07), (.03, .03, .03), h*.85)
    # Fach fuer die drei uebrigen Finger; ihre Gelenke drehen gleich, also traegt das mittlere das ganze Fach
    f1, f2 = R_F*L_F, dreh_y(R_F, .72)*.040; m.use(W+'/Joint_Finger_3'); mesh(m, s, lambda P: kegel(P, -R_F*.010, f1, .0230, .0210, (.0215, .0215)), (-.095, -.06, -.07), (.045, .06, .045), h)
    m.use(W+'/Joint_Finger_3/Joint_Finger_3_Tip'); mesh(m, s, lambda P: kegel(P, (0, 0, 0), f2, .0210, .0185, (.0215, .0130)), (-.08, -.06, -.06), (.04, .06, .05), h)
def gelenke(D):
    """Fingergelenke des Skeletts an den neuen Handschuh setzen"""
    def go(i, s):
        n = D['nodes'][i]; k = n['name']; s = 1 if k.endswith('_R') and k.startswith('Joint_') else -1 if k.endswith('_L') and k.startswith('Joint_') else s; q = lambda a: [0, math.sin(s*a/2), 0, math.cos(s*a/2)]
        if k in GELENK: x = GELENK[k]; n['translation'] = [s*x[0], x[1], x[2]]; n['rotation'] = q(RUHE[k])
        elif k.startswith('Joint_Finger_') and k.endswith('_Tip'): v = R_Z*L_Z if '_1_' in k else R_F*L_F; n['translation'] = [float(s*v[0]), 0, float(v[2])]; n['rotation'] = q(RUHE[k])
        for c in n.get('children', []): go(c, s)
    for i in D['scenes'][0]['nodes']: go(i, 1)
    for n in D['nodes']:
        if n['name'].endswith('/Palm'): n['name'] = 'Palm'
def freiraum(datei):
    """Abstand aller uebrigen Handteile hinter dem Handflaechenpunkt bei offener Hand, je Seite: das Spiel verlangt ueber 4 mm"""
    from geo import welt
    d, b = load(datei); I = {n['name']: i for i, n in enumerate(d['nodes'])}; po = {k: (0, 0, 0, 1) for k in I if k.startswith('Joint_Finger_')}; W = matrizen(d, po); L = welt(datei, po, haut=False); o = {}
    for q, s in (('R', 1), ('L', -1)):
        M = np.linalg.inv(W[I['Joint_Hand_'+q]]); n = NORMALE*[s, 1, 1]; pm, an = [], []
        for pf, mt, t in L:
            if 'Joint_Hand_'+q in pf: v = (np.c_[t.reshape(-1, 3), np.ones(len(t)*3)]@M.T)[:, :3]; (pm if '/Palm' in pf else an).append(v)
        pm = np.concatenate(pm); i = (pm@n).argmax(); o[q] = dict(teile=len(an)+1, versatz_mm=round(float(np.linalg.norm(pm[i]-STUETZE*[s, 1, 1])*1000), 3), luft_mm=round(float((pm@n).max()-max((a@n).max() for a in an))*1000, 2))
    return o
