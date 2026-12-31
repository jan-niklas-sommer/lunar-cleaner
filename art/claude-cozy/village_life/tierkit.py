"""Baukasten fuer die Tiere: Formfeld -> Surface Nets -> Vereinfachung -> UV -> gebackene Texturen -> Skelett, Clips, GLB.
Aufruf ueber die Tierdateien, laeuft in Blender (bpy, numpy). +Y oben, -Z vorn, Meter. Deterministisch."""
import ctypes, json, math, os, struct, sys, zlib
for k in ('OPENBLAS_NUM_THREADS', 'OMP_NUM_THREADS', 'MKL_NUM_THREADS'): os.environ.setdefault(k, '2')
import numpy as np
HIER = os.path.dirname(os.path.abspath(__file__)); TAU = 2*math.pi; A = np.array
def leise():
    try: ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(-1), 0x4000)
    except Exception: pass
hx = lambda s: A([int(s[i:i+2], 16)/255 for i in (0, 2, 4)])
def st(x, a, b): t = np.clip((x-a)/(b-a), 0, 1); return t*t*(3-2*t)
lin = lambda c: np.where(c > .04045, ((c+.055)/1.055)**2.4, c/12.92)
nrm = lambda v: v/np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
# ---------------------------------------------------------------- Gemeinsames Skelett
def vierbeiner(m, ohren, schwanz):
    K = [('Wurzel', None, (0, 0, 0)), ('Huefte', 'Wurzel', m['Huefte']), ('Ruecken1', 'Huefte', m['Ruecken1']), ('Ruecken2', 'Ruecken1', m['Ruecken2']), ('Brust', 'Ruecken2', m['Brust']), ('Hals', 'Brust', m['Hals']), ('Hals2', 'Hals', m['Hals2']), ('Kopf', 'Hals2', m['Kopf']), ('Kiefer', 'Kopf', m['Kiefer']), ('Nase', 'Kopf', m['Nase'])]
    for q in 'LR': o = ohren[q]; K += [(f'Ohr_{q}', 'Kopf', tuple(o.a)), (f'Ohrspitze_{q}', f'Ohr_{q}', tuple(o.a+(o.v*o.l-0*o.w)*.5))]
    K += [(f'Schwanz{i}', 'Huefte' if i == 0 else f'Schwanz{i-1}', p) for i, p in enumerate(schwanz[:-1])]
    for v, q in ((-1, 'L'), (1, 'R')):
        K.append((f'Schulter_{q}', 'Brust', (v*m['Schulter'][0], *m['Schulter'][1:]))); e = f'Schulter_{q}'
        for n in VORN: K.append((f'{n}_{q}', e, (v*m[n][0], *m[n][1:]))); e = f'{n}_{q}'
        e = 'Huefte'
        for n in HINT: K.append((f'{n}_{q}', e, (v*m[n][0], *m[n][1:]))); e = f'{n}_{q}'
    return K
# ---------------------------------------------------------------- Grundformen: (Knochen, Gruppe, Abstandsfunktion, Mitte, Huellradius)
def kapsel(b, g, p0, p1, r0, r1, flach=None):
    """Kegelkapsel; flach = (Achse, Faktor): quer zusammengedrueckt"""
    a, c = A(p0, float), A(p1, float); d = c-a; dd = d@d
    def f(p):
        t = np.clip(((p-a)@d)/dd, 0, 1); q = p-a-t[:, None]*d; r = r0+(r1-r0)*t
        if flach: u, k = flach; u = A(u, float); q = q+(q@u)[:, None]*u*(1/k-1); return (np.sqrt((q*q).sum(1))-r)*min(1, (1+k)/2)
        return np.sqrt((q*q).sum(1))-r
    return b, g, f, (a+c)/2, np.linalg.norm(d)/2+max(r0, r1)
def ei(b, g, c, r, kipp=0., gier=0., roll=0.):
    c, r = A(c, float), A(r, float); M = qR(eul(kipp, gier, roll))
    def f(p): q = ((p-c)@M)/r; l = np.sqrt((q*q).sum(1)); return l*(l-1)/np.maximum(np.sqrt(((q/r)**2).sum(1)), 1e-6)
    return b, g, f, c, r.max()
def kette(b, g, pts, rad, **k): return [kapsel(b[i] if not isinstance(b, str) else b, g, pts[i], pts[i+1], rad[i], rad[i+1], **k) for i in range(len(pts)-1)]
def gross(f, m, k):
    """Form um m auf das k-fache vergroessert"""
    b, g, h, c, r = f; m = A(m, float); return b, g, lambda p: k*h((p-m)/k+m), m+(c-m)*k, r*k
class Ohr:
    """Gewoelbtes Blatt. fuss, spitze, vorn = Blickrichtung der Muschel, breite = halbe Breite je Hoehe, dicke, mulde = Tiefe der Muschel, biegung = Auslenkung laengs"""
    def __init__(s, fuss, spitze, vorn, breite, dicke, mulde, biegung=0., spitz=.5):
        s.a = A(fuss, float); d = A(spitze, float)-s.a; s.l = np.linalg.norm(d); s.v = d/s.l; w = A(vorn, float); w -= s.v*(w@s.v); s.w = w/np.linalg.norm(w); s.u = np.cross(s.v, s.w); s.B = breite; s.t = dicke; s.m = mulde; s.bi = biegung; s.sp = spitz; s.spitze = A(spitze, float)
    def lokal(s, p):
        q = p-s.a; v = (q@s.v)/s.l; c = np.clip(v, 0, 1); W = np.maximum(np.interp(c, np.linspace(0, 1, len(s.B)), s.B), .0025); u = q@s.u; e = u/W; return u, v, W, e, q@s.w-s.m*np.minimum(e*e, 1.6)*np.minimum(1, W/max(s.B))+s.m*.45-s.bi*c*c
    def f(s, p):
        u, v, W, e, w = s.lokal(p); w = w/np.sqrt(1+(2*s.m*np.minimum(np.abs(e), 1.26)*np.minimum(1, W/max(s.B))/W)**2); t = s.t*(1-.30*np.clip(v, 0, 1)); q = np.maximum(np.abs(u)-np.maximum(W-t, 0), 0); aus = np.maximum(np.maximum(v-1, -v), 0)*s.l; return np.sqrt(q*q+w*w+aus*aus)-t
    def form(s, b, g): return b, g, s.f, s.a+s.v*s.l/2, s.l/2+max(s.B)+s.m
# ---------------------------------------------------------------- Drehungen
def Q(ax, a): v = A(ax, float); v /= np.linalg.norm(v); return A([*(v*math.sin(a/2)), math.cos(a/2)])
def qm(a, b): return A([a[3]*b[0]+a[0]*b[3]+a[1]*b[2]-a[2]*b[1], a[3]*b[1]-a[0]*b[2]+a[1]*b[3]+a[2]*b[0], a[3]*b[2]+a[0]*b[1]-a[1]*b[0]+a[2]*b[3], a[3]*b[3]-a[0]*b[0]-a[1]*b[1]-a[2]*b[2]])
def qR(q): x, y, z, w = q; return A([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])
def eul(x=0, y=0, z=0): return qm(Q((0, 1, 0), y), qm(Q((1, 0, 0), x), Q((0, 0, 1), z)))
def aus(m):
    t = np.trace(m); w = math.sqrt(max(0, 1+t))/2
    if w > .1: return A([(m[2, 1]-m[1, 2])/(4*w), (m[0, 2]-m[2, 0])/(4*w), (m[1, 0]-m[0, 1])/(4*w), w])
    i = int(np.argmax(np.diag(m))); j, k = (i+1) % 3, (i+2) % 3; r = math.sqrt(max(1e-12, 1+m[i, i]-m[j, j]-m[k, k])); q = np.zeros(4); q[i] = r/2; q[j] = (m[j, i]+m[i, j])/(2*r); q[k] = (m[k, i]+m[i, k])/(2*r); q[3] = (m[k, j]-m[j, k])/(2*r); return q
def richte(a, b):
    a, b = nrm(A(a, float)), nrm(A(b, float)); x = np.cross(a, b); c = a@b; X = A([[0, -x[2], x[1]], [x[2], 0, -x[0]], [-x[1], x[0], 0]]); return np.eye(3)+X+X@X/(1+c)
Rx = lambda a: qR(Q((1, 0, 0), a)); Ry = lambda a: qR(Q((0, 1, 0), a))
sin = lambda t, p=0: math.sin(TAU*(t+p))
puls = lambda t, m, b: math.exp(-(((t-m+.5) % 1-.5)/b)**2)
def lauf(t, *k):
    """Schluesselwerte [(t, wert)] ohne Umlauf, weich mit Halt an den Extremen (monoton-kubisch)"""
    return _pchip(t, A(k, float), False)
def rund(t, *k):
    """wie lauf, aber periodisch ueber 0..1"""
    return _pchip(t % 1, A(k, float), True)
def _pchip(t, K, per):
    x, y = K[:, 0], K[:, 1]
    if per: x = np.concatenate([x[-2:]-1, x, x[:2]+1]); y = np.concatenate([y[-2:], y, y[:2]])
    if t <= x[0]: return float(y[0])
    if t >= x[-1]: return float(y[-1])
    h = np.diff(x); d = np.diff(y)/h; m = np.zeros(len(x))
    for i in range(1, len(x)-1):
        if d[i-1]*d[i] > 0: a, b = 2*h[i]+h[i-1], h[i]+2*h[i-1]; m[i] = (a+b)/(a/d[i-1]+b/d[i])
    i = int(np.searchsorted(x, t)-1); s = (t-x[i])/h[i]; return float((1+2*s)*(1-s)**2*y[i]+s*(1-s)**2*h[i]*m[i]+s*s*(3-2*s)*y[i+1]+s*s*(s-1)*h[i]*m[i+1])
# ---------------------------------------------------------------- Rauschen und Fellstrich
def rausch(p, seed=0):
    p = p.astype(np.float32); i = np.floor(p).astype(np.int64); f = p-i; f = f*f*(3-2*f); r = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                h = ((i[:, 0]+a)*73856093 ^ (i[:, 1]+b)*19349663 ^ (i[:, 2]+c)*83492791 ^ seed*2654435761) & 0xFFFFFFFF; h = (h ^ (h >> 13))*1274126177 & 0xFFFFFFFF; h = (h ^ (h >> 16))
                r = r+(h & 0xFFFF).astype(np.float32)/65535*(f[:, 0] if a else 1-f[:, 0])*(f[:, 1] if b else 1-f[:, 1])*(f[:, 2] if c else 1-f[:, 2])
    return r
def strich(P, F, breite, laenge, n, seed):
    s = 0; g = 0
    for u in np.linspace(-1, 1, n): w = 1-abs(u)*.7; s = s+w*rausch((P+F*(u*laenge/2))/breite, seed); g += w
    return s/g
# ---------------------------------------------------------------- Tier
VORN = ('Oberarm', 'Unterarm', 'Mittelhand', 'Zehen'); HINT = ('Schenkel', 'Bein', 'Lauf', 'Fuss')
class Tier:
    """knochen: [(name, eltern, ort)], formen, gruppen {name: (k, r)} in Mischreihenfolge, augen: dict, malen(tier, P, N, w) -> farbe, rauheit, tiefe, fluss-Zusaetze, clips"""
    zellen = .0045; glatt_w = .011; runden = 10; schnitt = (); augen = None; dreiecke = (32000, 13000, 5400); strichmass = (.0028, .030, .011, .055); fellkraft = 1.; schnurr = (); maul = None; relief = 1.; ao_mass = 1.; netzmass = 1.; tempo = {}; kopfmass = 1.; ordner = 'wildlife'; schulter = 0.
    def fertig(s):
        s.km = A(dict((x[0], x[2]) for x in s.knochen)['Kopf'], float); z = lambda p: tuple(s.km+(A(p, float)-s.km)*s.kopfmass); kopf = ('Kopf', 'Kiefer', 'Nase', 'Ohr', 'Ohrspitze')
        s.knochen = [(n, e, z(p) if n.split('_')[0] in kopf else p) for n, e, p in s.knochen]; s.formen = [gross(f, s.km, s.kopfmass) if f[0].split('_')[0] in kopf else f for f in s.formen]
        if s.augen: x, y, h = z((s.augen['x'], s.augen['y'], s.augen['z'])); s.augen = dict(s.augen, x=x, y=y, z=h, r=s.augen['r']*s.kopfmass)
        s.schnurr = [(z(p), r, l*s.kopfmass) for p, r, l in s.schnurr]
        s.K = s.knochen; s.NAMEN = [k[0] for k in s.K]; s.IX = {n: i for i, n in enumerate(s.NAMEN)}
        if s.augen: s._augen()
        s.NAMEN = [k[0] for k in s.K]; s.IX = {n: i for i, n in enumerate(s.NAMEN)}; s.ELTERN = [-1 if k[1] is None else s.IX[k[1]] for k in s.K]; s.RUHE = A([k[2] for k in s.K], float); s.HUEFTE = s.IX['Huefte']; return s
    def kp(s, P): return s.km+(P-s.km)/s.kopfmass      # Kopf in Entwurfsmassen
    # ---- Feld
    def _roh(s, p, F):
        G = {}
        for f in F: G.setdefault(f[1], []).append(f[2](p))
        d = None
        for n, (k, r) in s.gruppen.items():
            if n not in G: continue
            D = np.stack(G[n], 1); m = D.min(1); e = m-np.log(np.exp(-k*np.minimum(D-m[:, None], 1)).sum(1))/k
            if d is None: d = e
            else: h = np.maximum(r-np.abs(d-e), 0)/r; d = np.minimum(d, e)-h*h*r/4
        if d is None: d = np.full(len(p), .3)
        for c, rr, w in s.schnitt: b = rr-np.linalg.norm(p-c, axis=1); h = np.clip(.5+.5*(d-b)/w, 0, 1); d = b+(d-b)*h+w*h*(1-h)
        return d
    def feld(s, p):
        """zellenweise ausgewertet: je Raumzelle nur die Formen, die dort noch mitmischen"""
        c = .07; I = np.floor(p/c).astype(int); lo = I.min(0); I = I-lo; n = I.max(0)+1; key = (I[:, 0]*n[1]+I[:, 1])*n[2]+I[:, 2]; o = np.argsort(key, kind='stable'); ks = key[o]; cut = np.flatnonzero(np.diff(ks))+1; out = np.empty(len(p)); M = A([f[3] for f in s.formen]); R = A([f[4] for f in s.formen]); K = A([8/s.gruppen[f[1]][0]+s.gruppen[f[1]][1] for f in s.formen])
        for idx in np.split(o, cut):
            q = p[idx]; m = (I[idx[0]]+lo+.5)*c; a = np.linalg.norm(M-m, axis=1)-R-K-c*.87 < 0
            if not a.any(): a[np.argmin(np.linalg.norm(M-m, axis=1)-R)] = True
            out[idx] = s._roh(q, [f for f, j in zip(s.formen, a) if j])
        return out
    def normale(s, P, e=.0009): return nrm(np.stack([s.feld(P+e*d)-s.feld(P-e*d) for d in np.eye(3)], 1))
    def haut(s, h):
        lo = A([f[3]-f[4] for f in s.formen]).min(0)-.02; hi = A([f[3]+f[4] for f in s.formen]).max(0)+.02; lo[0] = -(math.ceil(max(-lo[0], hi[0])/h)+.5)*h; hi[0] = -lo[0]; n = np.ceil((hi-lo)/h).astype(int)+1
        q = 5; gn = (n-1)//q+2; C = np.stack(np.meshgrid(*[lo[i]+h*q*np.arange(gn[i]) for i in range(3)], indexing='ij'), -1); W = s.feld(C.reshape(-1, 3)).reshape(gn); V = np.empty(n); J = np.stack(np.meshgrid(*[np.arange(k) for k in n], indexing='ij'), -1).reshape(-1, 3); cj = np.minimum((J+q//2)//q, gn-1); w = W[tuple(cj.T)]; nah = np.abs(w) < h*q*2.2; v = w.copy(); v[nah] = s.feld(lo+h*J[nah]); V = v.reshape(n)
        ecken = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]; C = np.stack([V[i:n[0]-1+i, j:n[1]-1+j, k:n[2]-1+k] for i, j, k in ecken], -1); innen = C < 0; akt = innen.any(-1) & ~innen.all(-1); S = np.zeros((*akt.shape, 3)); Z = np.zeros(akt.shape)
        for a in range(8):
            for b in range(a+1, 8):
                e = A(ecken[b])-A(ecken[a])
                if abs(e).sum() != 1: continue
                m = innen[..., a] != innen[..., b]; t = np.where(m, C[..., a]/np.where(m, C[..., a]-C[..., b], 1), 0)[..., None]; S += np.where(m[..., None], A(ecken[a])+t*e, 0); Z += m
        idx = -np.ones(akt.shape, int); idx[akt] = np.arange(akt.sum()); P = lo+h*(np.argwhere(akt)+S[akt]/Z[akt][:, None]); T = []; E = np.eye(3, dtype=int)
        for ax in range(3):
            u, v = [(1, 2), (2, 0), (0, 1)][ax]; b = np.roll(V, -1, ax); q = np.argwhere((V < 0) != (b < 0)); q = q[(q[:, ax] < n[ax]-1) & (q[:, u] > 0) & (q[:, v] > 0) & (q[:, u] < n[u]-1) & (q[:, v] < n[v]-1)]
            I = [idx[tuple((q-du*E[u]-dv*E[v]).T)] for du, dv in ((1, 1), (0, 1), (0, 0), (1, 0))]; vor = V[tuple(q.T)] < 0
            for x, y, z in ((0, 1, 2), (0, 2, 3)): t = np.stack([I[x], I[y], I[z]], 1); T.append(np.where(vor[:, None], t, t[:, ::-1]))
        T = np.concatenate(T)
        for _ in range(2): P = P-s.normale(P)*np.clip(s.feld(P), -h/2, h/2)[:, None]
        return P, T
    def schonen(s, P): return np.zeros(len(P))         # > 0 = beim Vereinfachen fast unberuehrt
    def ohrmaske(s, P):
        m = np.zeros(len(P))
        for o in (s.ohren or {}).values(): u, v, W, e, h = o.lokal(s.kp(P)); m = np.maximum(m, st(v, .10, .22)*(np.abs(e) < 1.7)*(np.abs(h) < o.t*3)*(v < 1.3))
        return m
    def ohrglatt(s, P, T, runden=25):
        """schrumpfungsfreie Glaettung der duennen Ohrraender (Taubin)"""
        m = s.ohrmaske(P)[:, None]; E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); n = np.maximum(np.bincount(E.ravel(), minlength=len(P)), 1)[:, None]
        for i in range(2*runden): X = np.zeros_like(P); np.add.at(X, E[:, 0], P[E[:, 1]]); np.add.at(X, E[:, 1], P[E[:, 0]]); P = P+m*(X/n-P)*(-.53 if i % 2 else .5)
        return P
    def gewichte(s, P, T):
        D = np.stack([f[2](P) for f in s.formen], 1); W = np.zeros((len(P), len(s.K))); w = np.exp(-(D-D.min(1, keepdims=True))/s.glatt_w)
        for j, f in enumerate(s.formen):
            m = 1
            if f[0][-2:] in ('_L', '_R'): m = st((P[:, 0] if f[0][-1] == 'R' else -P[:, 0]), -.004, .008)
            W[:, s.IX[f[0]]] += w[:, j]*m
        W /= W.sum(1, keepdims=True); E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); n = np.bincount(E.ravel(), minlength=len(P))[:, None]
        for _ in range(s.runden): X = np.zeros_like(W); np.add.at(X, E[:, 0], W[E[:, 1]]); np.add.at(X, E[:, 1], W[E[:, 0]]); W = .4*W+.6*X/n
        for i, k in enumerate(s.NAMEN):                                           # Sohlen starr am Zehengelenk, sonst rutscht der Tritt
            if k.split('_')[0] in ('Zehen', 'Fuss'): y = s.RUHE[i, 1]; m = (st(y*.95-P[:, 1], 0, y*.45)*st(W[:, i], .10, .30))[:, None]; e = np.zeros(len(s.K)); e[i] = 1; W = W*(1-m)+e*m
        return W
    def an(s, w, *n): return w[:, [i for i, k in enumerate(s.NAMEN) if k.split('_')[0] in n or k in n]].sum(1)
    def fluss(s, P, N, W):
        """Strichrichtung des Fells im Raum"""
        F = np.zeros_like(P); na = s.RUHE[s.IX['Nase']]; ko = P-na+A([0, 0, -.01]); ko[:, 1] *= .8; ko = nrm(ko)
        for i, n in enumerate(s.NAMEN):
            b = n.split('_')[0]
            if b in ('Kopf', 'Kiefer', 'Nase', 'Lid'): r = ko
            elif b in ('Hals', 'Hals2'): r = A([0, -.55, .85])
            elif b.startswith('Ohr'): r = s.ohren[n[-1]].v+s.ohren[n[-1]].u*0
            elif b.startswith('Schwanz'): j = int(b[7:]); r = nrm(A(s.schwanz[j+1])-A(s.schwanz[j]))
            elif b in VORN or b in HINT: r = A([0, -1., .25]) if b in ('Schenkel', 'Oberarm') else A([0, -1., .06])
            elif b == 'Schulter': r = A([0, -.75, .65])
            else: r = nrm(A([0, -.38, 1.]))
            F += W[:, i:i+1]*r
        return F+.10*np.stack([np.sin(P[:, 2]*41+P[:, 1]*23), np.sin(P[:, 2]*37+P[:, 0]*29), 0*P[:, 0]], 1)
    # ---- Augen: Kugel, oberes Lid dreht um die Achse der Augenwinkel, unteres Lid fest
    def _augen(s):
        a = s.augen; s.AUG = []
        for v, n in ((-1, 'L'), (1, 'R')):
            R = Ry(-v*a['gier'])@Rx(a.get('kipp', 0))@qR(Q((0, 0, 1), v*a.get('schraeg', 0))); o = A([0, a['y'], a['z']]) if 'z' in a else None; f = R@A([0, 0, -1.])
            x0 = A([v*a['x'], a['y'], a['z']]); lo, hi = a.get('suche', (-.06, .10))
            for _ in range(40):
                m = (lo+hi)/2; lo, hi = (m, hi) if s.feld((x0+f*m)[None])[0] < 0 else (lo, m)
            c = x0+f*(lo-a['tief']*a['r']); s.AUG.append((n, v, R, c)); s.K = s.K+[(f'Lid_{n}', 'Kopf', tuple(c))]
        s.schnitt = [(c, a['r']*1.075, min(.0035, a['r']*.2)) for *_, c in s.AUG]
    def _lid(s, R, r, von, bis, nu, nv, dick):
        P, N = [], []; V = [von+(bis-von)*i/nv for i in range(nv+1)]; U = [math.pi*(.02+.96*j/nu) for j in range(nu+1)]
        for schale, rr in ((1, r+dick), (-1, r)):
            for i, b in enumerate(V):
                for u in U:
                    d = A([math.cos(u), math.sin(u)*math.sin(b), -math.sin(u)*math.cos(b)]); q = rr
                    if schale > 0 and i in (0, nv): q = r+dick*.55
                    P.append(d*q); N.append(d*schale)
        m = (nu+1)*(nv+1); T = []; g = lambda k, i, j: k*m+i*(nu+1)+j
        for i in range(nv):
            for j in range(nu): T += [(g(0, i, j), g(0, i, j+1), g(0, i+1, j+1)), (g(0, i, j), g(0, i+1, j+1), g(0, i+1, j)), (g(1, i, j), g(1, i+1, j+1), g(1, i, j+1)), (g(1, i, j), g(1, i+1, j), g(1, i+1, j+1))]
        rand = [(0, j) for j in range(nu)]+[(i, nu) for i in range(nv)]+[(nv, j) for j in range(nu, 0, -1)]+[(i, 0) for i in range(nv, 0, -1)]
        for (i, j), (k, l) in zip(rand, rand[1:]+rand[:1]): T += [(g(0, k, l), g(0, i, j), g(1, i, j)), (g(0, k, l), g(1, i, j), g(1, k, l))]
        P, N, T = A(P), A(N), A(T); X = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); vol = (P[T[:, 0]]*X).sum()
        if vol < 0: T = T[:, ::-1]
        return P@R.T, N@R.T, T
    def beiwerk(s, lod):
        """[(art, Knochen, P, N, T)] geschlossene Kleinteile"""
        L = []
        if s.augen:
            a = s.augen; r = a['r']; n = (20, 14, 8, 6)[lod]
            for q, v, R, c in s.AUG:
                P, N, T = kugel(r, n, n//2+1); L.append((f'auge{q}', 'Kopf', P@R.T+c, N@R.T, T)); d = r*.045
                P, N, T = s._lid(R, r*1.012, a['oben'], a['oben']+a.get('lidweit', 2.65), (14, 10, 6, 4)[lod], (11, 8, 6, 4)[lod], d); L.append((f'lid{q}', f'Lid_{q}', P+c, N, T))
                P, N, T = s._lid(R, r*1.012, a['unten']-1.5, a['unten'], (14, 10, 6, 4)[lod], (6, 4, 3, 2)[lod], d*.8); L.append((f'lid{q}', 'Kopf', P+c, N, T))
        if lod < 2:
            for p0, ri, l in s.schnurr:
                for v in (-1, 1):
                    q = [A([v*p0[0], p0[1], p0[2]])+A([v*ri[0], ri[1], ri[2]])*l*u-A([0, 1, 0])*l*.22*u*u for u in np.linspace(0, 1, 6 if lod == 0 else 4)]; P, N, T = rohr(q, .0008, .0003, 3); L.append(('haar', 'Nase', P, N, T))
        return L
    # ---- Bewegung
    def pose(s, w):
        """w: Woerterbuch. hx hy hz = Hueftversatz; <Knochen>.x/.y/.z = Drehung; <vL|vR|hL|hR>.x .y .z = Versatz des Zehengelenks zur Ruhelage, .f Zehenneigung, .b Beugung (Vorderfusswurzel) / Zusatz, .l fester Winkel des Laufs, .m Anteil davon, .s Spreizung, .k Kniedrehung; lid 0..1"""
        q = [A([0, 0, 0, 1.]) for _ in s.K]; t = A([w.get('hx', 0), w.get('hy', 0), w.get('hz', 0)], float); B = {}
        for k, v in w.items():
            if '.' in k:
                n, a = k.rsplit('.', 1)
                if n in s.IX: B.setdefault(n, [0, 0, 0])['xyz'.index(a)] += v
        for n, v in B.items(): q[s.IX[n]] = eul(*v)
        e = s.augen
        if e:
            for n, _, R, _ in s.AUG: q[s.IX[f'Lid_{n}']] = Q(R@A([1., 0, 0]), -np.clip(w.get('lid', 0), -.25, 1)*(e['oben']-e['unten']-.06))
        for n, u in (w.get('welt') or {}).items(): R, _ = s.lage(q, t); q[s.IX[n]] = aus(R[s.ELTERN[s.IX[n]]].T@u)
        rest = 0
        for b in ('vL', 'vR', 'hL', 'hR'): rest = max(rest, s._bein(q, t, b, lambda k, d=0.: w.get(f'{b}.{k}', d)))
        s.reichweite = rest; return q, t
    def lage(s, q, t):
        R, P = [None]*len(s.K), [None]*len(s.K)
        for i, e in enumerate(s.ELTERN):
            r = qR(q[i])
            if e < 0: R[i], P[i] = r, s.RUHE[i]
            else: R[i] = R[e]@r; P[i] = P[e]+R[e]@(s.RUHE[i]-s.RUHE[e]+(t if i == s.HUEFTE else 0))
        return R, P
    def _bein(s, q, t, b, g):
        hint = b[0] == 'h'; I = [s.IX[f'{n}_{b[1]}'] for n in (HINT if hint else VORN)]; R, P = s.lage(q, t); Re = R[s.ELTERN[I[0]]]; o = P[I[0]]; v = -1 if b[1] == 'L' else 1; Y_ = Ry(g('gy')-v*g('s')); H = s.RUHE; ziel = H[I[3]]+A([v*g('x'), g('y'), g('z')]) if not hasattr(g('ort'), '__len__') else A(g('ort'), float); frei = g('frei')
        if frei >= 1: [q.__setitem__(i, eul(g(k), 0, v*g(k+'z'))) for i, k in zip(I, ('fo', 'fu', 'fm', 'ff'))]; return 0.
        a0, b0, c0 = H[I[1]]-H[I[0]], H[I[2]]-H[I[1]], H[I[3]]-H[I[2]]; la, lb = np.linalg.norm(a0), np.linalg.norm(b0); pol = A([0, 0, -1. if hint else 1.]); pw = Y_@pol+A([v*g('k'), 0, 0]); neig = lambda u, u0: math.atan2(u[1]*u0[2]-u[2]*u0[1], u[1]*u0[1]+u[2]*u0[2])
        def loese(L):
            z = ziel-Y_@Rx(L)@c0; d = z-o; l0 = np.linalg.norm(d); lm = (la+lb)*.9985; lw = .90*lm; l = min(l0, lm); l = l if l0 < lw else l*(1-g('w'))+g('w')*(lw+(lm-lw)*(1-math.exp(-(l0-lw)/(lm-lw)))); lk = abs(la-lb)*1.03; l = max(l, lk) if l > lk*1.3 else lk+(lk*.3)*math.exp((l-lk*1.3)/(lk*.3)); d = d/l0; vor = pw-d*(pw@d); vor /= np.linalg.norm(vor); c = (la*la+l*l-lb*lb)/(2*la*l); k = o+d*la*c+vor*la*math.sqrt(max(0, 1-c*c)); return k, o+d*l, vor, abs(l-l0)
        L = g('l'); m = g('m')
        if m < 1:
            X = 0.
            for _ in range(30):
                k, e, _, _ = loese(X*(1-m)+L*m); u, u0 = ((k-o)@Y_, a0) if hint else ((e-k)@Y_, b0); X = X*.6+.4*(-neig(u, u0)*(.92 if hint else 1.)+(g('b') if hint else -g('b')))
            L = X*(1-m)+L*m
        k, e, vor, fehl = loese(L)
        n0, n1 = nrm(np.cross(a0+b0, pol)), nrm(np.cross(e-o, vor))                 # Beinebene; bleibt auch bei tief gefaltetem Bein eindeutig
        def rahmen(u, n): u = nrm(u); return np.stack([u, np.cross(n, u), n], 1)
        a0, b0 = [x-n0*(x@n0) for x in (a0, b0)]; G = [rahmen(k-o, n1)@rahmen(a0, n0).T, rahmen(e-k, n1)@rahmen(b0, n0).T, Y_@Rx(L), Y_@Rx(g('f'))]; e_ = Re
        for i, x in zip(I, G): q[i] = aus(e_.T@x); e_ = x
        if frei > 0:
            for i, k in zip(I, ('fo', 'fu', 'fm', 'ff')): u = eul(g(k), 0, v*g(k+'z')); u = u if u@q[i] >= 0 else -u; q[i] = nrm(q[i]*(1-frei)+u*frei)
            fehl = 0.
        return fehl
def mischen(a, b, t):
    return {k: tuple(np.array(a.get(k, b.get(k)))*(1-t)+np.array(b.get(k, a.get(k)))*t) if hasattr(a.get(k, b.get(k)), '__len__') else a.get(k, 0.)*(1-t)+b.get(k, 0.)*t for k in {**a, **b}}
def dazu(w, **k):
    for n, v in k.items(): n = n.replace('__', '.'); w[n] = w.get(n, 0)+v
    return w
class Farbe:
    """Farbauftrag im Raum: x y z sind am Kopf Entwurfsmasse (vor der Kopfvergroesserung), X Y Z immer Modellmasse"""
    def __init__(s, t, P, N, w, grund):
        s.t, s.P, s.N, s.w = t, P, N, w; s.H = t.kp(P); s.X, s.Y, s.Z = P.T; s.C = np.tile(hx(grund), (len(P), 1)); s.rauh = np.full(len(P), .86); s.tiefe = np.zeros(len(P)); a = lambda *n: t.an(w, *n)
        s.rumpf = a('Huefte', 'Ruecken1', 'Ruecken2', 'Brust', 'Hals', 'Hals2', 'Schulter', 'Oberarm', 'Schenkel'); s.hals = a('Hals', 'Hals2'); s.kopf = a('Kopf', 'Kiefer', 'Nase', 'Lid'); s.sw = a(*[n for n in t.NAMEN if n.startswith('Schwanz')]); s.ohr = a('Ohr', 'Ohrspitze'); s.vb = a('Unterarm', 'Mittelhand', 'Zehen'); s.hb = a('Bein', 'Lauf', 'Fuss')
        s.x, s.y, s.z = np.where((s.kopf+s.ohr > .5)[:, None], s.H, P).T; s.wob = (rausch(P/(t.strichmass[2]*1.45), 5)-.5)*2; s.wf = (rausch(P*A([1, .28, 1])/(t.strichmass[0]*2.1), 8)-.5)*2; s.ax = np.abs(s.x)
    def mix(s, c, k): s.C = s.C*(1-k[:, None])+hx(c)*k[:, None]
    def ohren(s, innen, tief, rand, spitze, ab=.22, rand_ab=.80):
        v_, h_ = np.zeros(len(s.P)), np.zeros(len(s.P)); m_ = np.zeros(len(s.P)); sp = np.zeros(len(s.P))
        for q in 'LR':
            u, v, W, e, h = s.t.ohren[q].lokal(s.H); m = st(s.w[:, [s.t.IX[f'Ohr_{q}'], s.t.IX[f'Ohrspitze_{q}']]].sum(1), .25, .6); i = m*st(h, -.0005, .003)*st(rand_ab-np.abs(e)+.07*s.wf, 0, .24)*st(v, .02, .16)*st(.97-v, 0, .06); v_ = np.maximum(v_, i); m_ = np.maximum(m_, i*st(.45-np.abs(e), 0, .4)); h_ = np.maximum(h_, m*st(-h, -.002, .001)*st(v+.10*s.wf, ab, ab+.3)); sp = np.maximum(sp, m*st(v+.05*s.wf, spitze, spitze+.10))
        s.mix(innen, v_); s.mix(tief, m_*.5); s.mix(rand, np.maximum(h_, sp)*.95)
    def nase(s, c, r, farbe='241A1A', rauh=.34):
        n = st(s.t.an(s.w, 'Nase'), 0, .1)*st(1.18-np.linalg.norm((s.H-A(c))/A(r), axis=1), 0, .16); s.mix(farbe, n)
        for v in (-1, 1): l = st(1-np.linalg.norm((s.H-A(c)-A([v*r[0]*.42, -r[1]*.10, -r[2]*.75]))/(A(r)*A([.26, .34, .6])), axis=1), 0, .4)*n; s.mix('0D0808', l*.9)
        s.rauh = s.rauh*(1-n)+rauh*n; s.tiefe = np.maximum(s.tiefe, n)
    def mund(s, y, von, vorn, bogen=0., unter=None, dicke=.0015, farbe='3A211C'):
        """Maulspalte auf Hoehe y, von = z des Mundwinkels, vorn = z vor der Nase; unter = Hoehe der Nasenunterkante"""
        l = y+bogen*st(s.z, vorn, von); m = s.kopf*st(dicke-np.abs(s.y-l), 0, dicke*.8)*st(-s.z, -von-.004, -von+.012)
        if unter: m = np.maximum(m, s.kopf*st(dicke*.75-s.ax, 0, dicke*.7)*st(-s.z, -vorn-.012, -vorn-.005)*st(unter-s.y, 0, .002)*st(s.y, y-.001, y+.001))
        s.mix(farbe, m*.85); s.tiefe = np.maximum(s.tiefe, m)
    def fertig(s): return np.clip(s.C, 0, 1), s.rauh, s.tiefe
# ---------------------------------------------------------------- Kleinteile
def kugel(r, n, k):
    P = [[0, -1, 0]]+[[math.cos(b)*math.sin(TAU*j/n), math.sin(b), math.cos(b)*math.cos(TAU*j/n)] for i in range(1, k) for b in (-math.pi/2+math.pi*i/k,) for j in range(n)]+[[0, 1, 0]]; P = A(P); T = []
    for j in range(n):
        T.append((0, 1+(j+1) % n, 1+j)); T.append((len(P)-1, 1+(k-2)*n+j, 1+(k-2)*n+(j+1) % n))
        for i in range(k-2): a, b, c, d = 1+i*n+j, 1+i*n+(j+1) % n, 1+(i+1)*n+(j+1) % n, 1+(i+1)*n+j; T += [(a, b, c), (a, c, d)]
    return P*r, P, A(T)
def rohr(pts, r0, r1, n):
    P, N, T = [], [], []; m = len(pts)
    for i, p in enumerate(pts):
        d = nrm(pts[min(i+1, m-1)]-pts[max(i-1, 0)]); u = nrm(np.cross(d, (0, 1, .01))); v = np.cross(d, u); r = r0+(r1-r0)*i/(m-1)
        for j in range(n): q = math.cos(TAU*j/n)*u+math.sin(TAU*j/n)*v; P.append(p+r*q); N.append(q)
    for i in range(m-1):
        for j in range(n): a, b, c, d = i*n+j, i*n+(j+1) % n, (i+1)*n+(j+1) % n, (i+1)*n+j; T += [(a, b, c), (a, c, d)]
    for j in range(1, n-1): T += [(0, j+1, j), ((m-1)*n, (m-1)*n+j, (m-1)*n+j+1)]
    P, N, T = A(P), A(N), A(T); X = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]])
    if (P[T[:, 0]]-P.mean(0)).ravel()@X.ravel() < 0: T = T[:, ::-1]
    return P, N, T
# ---------------------------------------------------------------- Gangarten
def schritt(t, ph, D, H, hub, zc=0., f=.8, b=0., spitze=.45, weich=1., abroll=0.):
    """Fussbahn: Standphase exakt gleich schnell nach hinten, Schwungphase tangential angeschlossen. Schrittlaenge je Durchlauf 2H/D"""
    u = (t-ph) % 1
    if u < D: return dict(z=zc-H+2*H*u/D, y=0., f=0., b=0.), u/D
    v = (u-D)/(1-D); m = min(2*H/D*(1-D)*weich, 2.6*H); h = lambda: (2*v**3-3*v*v+1)*H+(v**3-2*v*v+v)*m+(3*v*v-2*v**3)*-H+(v**3-v*v)*m
    s = v**(math.log(.5)/math.log(spitze)); y = hub*math.sin(math.pi*s)**(1.4 if D > .35 else 1.08)
    fm = math.asin(min(.97, y/.052)); return dict(z=zc+h(), y=y, w=min(1, y/(.4*hub)), f=-min(fm, f*1.35*math.sin(math.pi*min(1, v*1.15))**2), b=b*math.sin(math.pi*v)**1.3), -v
BEINE = ('vL', 'vR', 'hL', 'hR')
def beine(w, t, PH, S, D, hub, zc=(0, 0), b=(1.5, .25), f=(1.0, .8), schulter=.16, spitze=(.45, .42)):
    """PH Phasen in der Folge BEINE; S Meter je Durchlauf; alle Paare = (vorn, hinten)"""
    for q, ph in zip(BEINE, PH):
        h = q[0] == 'h'; H = S*D[h]/2; r, _ = schritt(t, ph, D[h], H, hub[h], zc[h], f[h], b[h], spitze[h])
        for k, v in r.items(): w[f'{q}.{k}'] = v
        if not h: w[f'Schulter_{q[1]}.x'] = w.get(f'Schulter_{q[1]}.x', 0)-schulter*max(-1.4, min(1.4, (r['z']-zc[0])/H))
    return w
def schwanz(w, x, y=None, p=0., a=0., f=1, t=0., vers=.10):
    for i in range(len(x)): w[f'Schwanz{i}.x'] = w.get(f'Schwanz{i}.x', 0)+x[i]; w[f'Schwanz{i}.y'] = (y[i] if y else 0)+a*sin(f*t, p-vers*i)
# ---------------------------------------------------------------- Netzarbeit in Blender
def trennen(P, T):
    """Kanten mit vier Flaechen (Klemmstellen des Oberflaechennetzes): je Flaechenpaar ein eigener, leicht abgesetzter Mittelpunkt"""
    P = [*P]; T = [tuple(int(x) for x in d) for d in T]
    for _ in range(6):
        K = {}
        for f, d in enumerate(T):
            for a, b in ((d[0], d[1]), (d[1], d[2]), (d[2], d[0])): K.setdefault((min(a, b), max(a, b)), []).append(f)
        schlecht = [(e, fs) for e, fs in K.items() if len(fs) > 2]; benutzt = set(); weg = set(); dazu_ = []
        if not schlecht: break
        for (a, b), fs in schlecht:
            if benutzt & set(fs): continue                        # beruehrt eine schon geteilte Flaeche: naechste Runde
            benutzt |= set(fs); spitze = lambda f: [x for x in T[f] if x not in (a, b)][0]; hin = [f for f in fs if any(T[f][k] == a and T[f][(k+1) % 3] == b for k in range(3))]; her = [f for f in fs if f not in hin]
            for f in hin:
                g = min(her, key=lambda g: np.linalg.norm(P[spitze(f)]-P[spitze(g)])); her.remove(g); m = len(P); P.append((P[a]+P[b])*.375+(P[spitze(f)]+P[spitze(g)])*.125)
                for x, (u, v) in ((f, (a, b)), (g, (b, a))): dazu_ += [(u, m, spitze(x)), (m, v, spitze(x))]; weg.add(x)
        T = [d for f, d in enumerate(T) if f not in weg]+dazu_
    return entfalten(A(P), np.array(T)), np.array(T)
def saeubern(P, T, kurz=2e-5):
    """Nullkanten zusammenziehen, aufeinanderliegende Dreieckspaare entfernen, Klemmstellen trennen"""
    for _ in range(4):
        E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); k = E[np.linalg.norm(P[E[:, 0]]-P[E[:, 1]], axis=1) < kurz]; m = np.arange(len(P))
        for a, b in k: m[m == m[b]] = m[a]
        T = m[T]; T = T[(T[:, 0] != T[:, 1]) & (T[:, 1] != T[:, 2]) & (T[:, 2] != T[:, 0])]; _, i, z = np.unique(np.sort(T, 1), axis=0, return_inverse=True, return_counts=True); d = z[i.ravel()] == 1; T = T[d]
        if not len(k) and d.all(): break
    P, T = trennen(P, T); b, i = np.unique(T, return_inverse=True); return P[b], i.reshape(-1, 3)
def entfalten(P, T, N=None, runden=12):
    """Gefaltete oder gequetschte Dreiecke oertlich entspannen, der Rest bleibt unberuehrt"""
    P = P.copy(); E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); n = np.maximum(np.bincount(E.ravel(), minlength=len(P)), 1)[:, None]
    for r in range(runden):
        fl = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); V = np.zeros_like(P); [np.add.at(V, T[:, i], fl) for i in range(3)]; V = nrm(V+1e-30); g = nrm(fl+1e-30); m = np.einsum('ij,ikj->ik', g, V[T]).min(1) < .05
        if N is not None: m |= np.einsum('ij,ikj->ik', g, N[T]).max(1) < .1
        b = np.zeros(len(P), bool); b[T[m].ravel()] = True
        if not b.any(): break
        X = np.zeros_like(P); np.add.at(X, E[:, 0], P[E[:, 1]]); np.add.at(X, E[:, 1], P[E[:, 0]]); P[b] = P[b]*.5+(X/n)[b]*.5
    return P
def netzdaten(me):
    import bpy
    P = np.empty(len(me.vertices)*3); me.vertices.foreach_get('co', P); me.calc_loop_triangles(); T = np.empty(len(me.loop_triangles)*3, int); me.loop_triangles.foreach_get('vertices', T); return P.reshape(-1, 3), T.reshape(-1, 3)
def neues_netz(P, T, name='n'):
    import bpy
    for o in list(bpy.data.objects): bpy.data.objects.remove(o)
    me = bpy.data.meshes.new(name); me.from_pydata(P.tolist(), [], T.tolist()); o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.objects.active = o; o.select_set(True); return o
def vereinfachen(P, T, ziel, fein, schonen=None):
    """fein 1 = geschont, schonen(P) > 0 = nahezu unantastbar. Haengt die Vereinfachung an geschonten Punkten, folgt ein zweiter Gang nur mit schonen"""
    import bpy
    for gang in (0, 1):
        o = neues_netz(P, T); m = o.modifiers.new('d', 'DECIMATE'); m.ratio = min(1, ziel/len(T)); m.use_collapse_triangulate = True; hart = schonen(P) > 0; k = np.where(hart, 1., 0 if gang else fein*1e-3)
        if k.any():                                                              # Blender rechnet die Gruppe als Kostenaufschlag (1-w)*faktor
            g = o.vertex_groups.new(name='fein')
            for i, w in enumerate(1-k): g.add([i], float(w), 'REPLACE')
            m.vertex_group = 'fein'; m.vertex_group_factor = 1000.
        bpy.ops.object.modifier_apply(modifier='d'); P, T = netzdaten(o.data)
        if len(T) < ziel*1.02: break
    return saeubern(P, T)
def abwickeln(P, T, teil, mass):
    """teil: Kartennummer je Dreieck, mass: Groessenfaktor je Karte -> uv je Ecke"""
    import bpy, bmesh
    o = neues_netz(P, T); me = o.data; me.uv_layers.new(name='UV'); bm = bmesh.new(); bm.from_mesh(me); bm.edges.ensure_lookup_table(); bm.faces.ensure_lookup_table()
    for e in bm.edges: e.seam = len({teil[f.index] for f in e.link_faces}) > 1
    bm.to_mesh(me); bm.free(); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.unwrap(method='ANGLE_BASED', margin=.002); bpy.ops.uv.average_islands_scale(); bpy.ops.object.mode_set(mode='OBJECT')
    uv = np.empty(len(me.loops)*2, np.float32); lay = me.uv_layers[0]; lay.uv.foreach_get('vector', uv); uv = uv.reshape(-1, 3, 2)
    for k in np.unique(teil): m = teil == k; c = uv[m].reshape(-1, 2).mean(0); uv[m] = (uv[m]-c)*mass[k]+c
    lay.uv.foreach_set('vector', uv.ravel()); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.pack_islands(rotate=True, scale=True, margin_method='FRACTION', margin=.0055, shape_method='CONCAVE'); bpy.ops.object.mode_set(mode='OBJECT')
    uv = np.empty(len(me.loops)*2, np.float32); lay = me.uv_layers[0]; lay.uv.foreach_get('vector', uv); uv = uv.reshape(-1, 3, 2).astype(float); V = np.empty(len(me.loops), int); me.loops.foreach_get('vertex_index', V); assert (V.reshape(-1, 3) == T).all(); return uv
def nachbarn(T):
    E = {}
    for i, t in enumerate(T.tolist()):
        for a, b in ((0, 1), (1, 2), (2, 0)): E.setdefault((min(t[a], t[b]), max(t[a], t[b])), []).append(i)
    return np.full((len(T), 3), -1), E
def karten(T, roh):
    """glaettet Kartengrenzen und zerlegt in zusammenhaengende Stuecke, Splitter gehen an den Nachbarn"""
    _, E = nachbarn(T); paar = A([v[:2] for v in E.values() if len(v) >= 2]); L = roh.copy(); n = len(T); k = L.max()+1
    for _ in range(6): Z = np.zeros((n, k)); np.add.at(Z, (paar[:, 0], L[paar[:, 1]]), 1); np.add.at(Z, (paar[:, 1], L[paar[:, 0]]), 1); Z[np.arange(n), L] += 1.1; L = Z.argmax(1)
    while True:
        C = np.arange(n)
        while True:
            g = L[paar[:, 0]] == L[paar[:, 1]]; a, b = paar[g].T; m = np.minimum(C[a], C[b]); D = C.copy(); np.minimum.at(D, a, m); np.minimum.at(D, b, m); D = D[D]
            if (D == C).all(): break
            C = D
        u, inv, z = np.unique(C, return_inverse=True, return_counts=True); klein = z < max(12, n/400); neu = 0
        for c in np.flatnonzero(klein):
            m = inv == c; q = paar[m[paar[:, 0]] ^ m[paar[:, 1]]]
            if len(q): r = L[np.where(m[q[:, 0]], q[:, 1], q[:, 0])]; L[m] = np.bincount(r).argmax(); neu += 1
        if not neu: return inv, L
# ---------------------------------------------------------------- Texturen
def rastern(uv, n):
    """-> Dreieck und baryzentrische Lage je Texel (Zeile 0 = v 0)"""
    D = np.full((n, n), -1); B = np.zeros((n, n, 3), np.float32); mehr = 0; q = uv*n-.5; lo = np.floor(q.min(1)).astype(int); hi = np.ceil(q.max(1)).astype(int); g = (hi-lo+1).max(1)
    for w in sorted(set(2**np.ceil(np.log2(g)).astype(int))):
        J = np.flatnonzero((g <= w) & (g > w//2)); yy, xx = np.mgrid[0:w, 0:w]
        for J in np.array_split(J, max(1, len(J)*w*w//2000000)):
            X = lo[J, 0][:, None]+xx.ravel(); Y = lo[J, 1][:, None]+yy.ravel(); a, b, c = q[J, 0], q[J, 1], q[J, 2]; d = (b[:, 0]-a[:, 0])*(c[:, 1]-a[:, 1])-(c[:, 0]-a[:, 0])*(b[:, 1]-a[:, 1]); d = np.where(np.abs(d) < 1e-12, 1e-12, d)[:, None]
            v = ((X-a[:, :1])*(c[:, 1:]-a[:, 1:])-(c[:, :1]-a[:, :1])*(Y-a[:, 1:]))/d; z = ((b[:, :1]-a[:, :1])*(Y-a[:, 1:])-(X-a[:, :1])*(b[:, 1:]-a[:, 1:]))/d; m = (v >= -1e-4) & (z >= -1e-4) & (v+z <= 1.0001) & (X >= 0) & (Y >= 0) & (X < n) & (Y < n)
            y, x = Y[m], X[m]; mehr += (D[y, x] >= 0).sum(); D[y, x] = np.broadcast_to(J[:, None], m.shape)[m]; B[y, x] = np.stack([1-v[m]-z[m], v[m], z[m]], 1)
    return D, B, mehr
def ausweiten(bild, voll, runden=14):
    for _ in range(runden):
        s = np.zeros_like(bild); c = np.zeros(voll.shape)
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)):
            v = np.roll(voll, (dy, dx), (0, 1)); s += np.roll(bild, (dy, dx), (0, 1))*v[..., None]; c += v
        n = ~voll & (c > 0); bild[n] = s[n]/c[n][:, None]; voll = voll | n
    bild[~voll] = bild[voll].mean(0); return bild
def png(a):
    a = np.clip(np.round(a), 0, 255).astype(np.uint8); h, w, c = a.shape; r = a.reshape(h, -1).astype(np.int16); li = np.zeros_like(r); li[:, c:] = r[:, :-c]; ob = np.zeros_like(r); ob[1:] = r[:-1]; ol = np.zeros_like(r); ol[1:, c:] = r[:-1, :-c]; p = li+ob-ol; pa, pb, pc = abs(p-li), abs(p-ob), abs(p-ol); pr = np.where((pa <= pb) & (pa <= pc), li, np.where(pb <= pc, ob, ol))
    F = np.stack([r, r-li, r-ob, r-(li+ob)//2, r-pr]).astype(np.uint8); k = np.abs(F.astype(np.int8).astype(int)).sum(2).argmin(0); raw = np.concatenate([k[:, None].astype(np.uint8), F[k, np.arange(h)]], 1).tobytes()
    ch = lambda t, d: struct.pack('>I', len(d))+t+d+struct.pack('>I', zlib.crc32(t+d)); return b'\x89PNG\r\n\x1a\n'+ch(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, {3: 2, 4: 6}[c], 0, 0, 0))+ch(b'IDAT', zlib.compress(raw, 9))+ch(b'IEND', b'')
# ---------------------------------------------------------------- GLB
class Glb:
    def __init__(s, name): s.b = bytearray(); s.d = dict(asset=dict(version='2.0', generator='lunar-cleaner art/claude-cozy/village_life', copyright='Eigenes Originalmodell fuer lunar-cleaner'), scene=0, scenes=[dict(nodes=[0])], nodes=[], meshes=[], materials=[], textures=[], images=[], samplers=[dict(magFilter=9729, minFilter=9987)], accessors=[], bufferViews=[])
    def roh(s, by, ziel=None):
        s.b += b'\0'*(-len(s.b) % 4); V = dict(buffer=0, byteOffset=len(s.b), byteLength=len(by)); s.b += by
        if ziel: V['target'] = ziel
        s.d['bufferViews'].append(V); return len(s.d['bufferViews'])-1
    def acc(s, v, typ, comp='f', ziel=None):
        v = np.asarray(v, dict(f='<f4', I='<u4', H='<u2', B='u1')[comp]); f = v.reshape(len(v), -1); a = dict(bufferView=s.roh(v.tobytes(), ziel), componentType=dict(f=5126, I=5125, H=5123, B=5121)[comp], count=len(v), type=typ)
        if comp == 'f' and typ in ('VEC3', 'SCALAR'): a.update(min=[float(x) for x in f.min(0)], max=[float(x) for x in f.max(0)])
        s.d['accessors'].append(a); return len(s.d['accessors'])-1
    def bild(s, name, daten): s.d['images'].append(dict(name=name, mimeType='image/png', bufferView=s.roh(daten))); s.d['textures'].append(dict(sampler=0, source=len(s.d['images'])-1)); return dict(index=len(s.d['textures'])-1)
    def ab(s, pfad):
        s.b += b'\0'*(-len(s.b) % 4); s.d['buffers'] = [dict(byteLength=len(s.b))]; j = json.dumps(s.d, separators=(',', ':')).encode(); j += b' '*(-len(j) % 4)
        with open(pfad, 'wb') as f: f.write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(s.b))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(s.b), b'BIN\0')+s.b)
def viertel(W):
    o = np.argsort(-W, 1, kind='stable')[:, :4]; w = np.take_along_axis(W, o, 1); w[w < .012] = 0; w /= w.sum(1, keepdims=True); o = np.where(w > 0, o, 0); return o, w
# ---------------------------------------------------------------- Bau
def grundnetz(t, zwischen):
    p = os.path.join(zwischen, t.name+'_grund.npz')
    P, T = trennen(*t.haut(t.zellen)); P = entfalten(t.ohrglatt(P, T), T); W = t.gewichte(P, T); np.savez(p, P=P, T=T, W=W); return p
def bauen(t, lod, zwischen, ziel=None):
    from mathutils.kdtree import KDTree
    g = np.load(os.path.join(zwischen, t.name+'_grund.npz')); P0, T0, W0 = g['P'], g['T'], g['W']; ix = lambda *n: W0[:, [i for i, k in enumerate(t.NAMEN) if k.split('_')[0] in n]].sum(1)
    extra = t.beiwerk(lod); ne = sum(len(e[4]) for e in extra); au = sum(np.exp(-(np.maximum(np.linalg.norm(P0-x[3], axis=1)-t.augen['r'], 0)/.010)**2) for x in t.AUG); fein = np.clip(.3*au+.80*ix('Kopf', 'Nase', 'Kiefer')+.90*ix('Ohr', 'Ohrspitze')+.62*ix('Zehen', 'Fuss', 'Mittelhand', 'Lauf')+.15, 0, 1); P, T = vereinfachen(P0*t.netzmass, T0, t.dreiecke[lod]-ne, .30+.50*fein, lambda p: t.schonen(p/t.netzmass)); P = P/t.netzmass
    for _ in range(2): N = t.normale(P); P = P-N*(np.clip(t.feld(P), -.003, .003)*(1-t.ohrmaske(P)))[:, None]
    P, T = saeubern(entfalten(P, T, t.normale(P)), T); fl = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); N = t.normale(P)
    if lod: V = np.zeros_like(P); [np.add.at(V, T[:, i], fl) for i in range(3)]; N = nrm(nrm(V)*.6+N*.4)
    gegen = np.einsum('ij,ikj->ik', nrm(fl+1e-30), N[T]).max(1) < .1; V = np.zeros_like(P); [np.add.at(V, T[:, i], fl) for i in range(3)]; b = np.unique(T[gegen]); N[b] = nrm(V[b])      # enge Falten: Flaechennormale statt Feldnormale
    kd = KDTree(len(P0)); [kd.insert(p, i) for i, p in enumerate(P0)]; kd.balance(); W = np.zeros((len(P), len(t.K)))
    for i, p in enumerate(P):
        for _, j, d in kd.find_n(p, 4): W[i] += W0[j]/(d+1e-4)
    W /= W.sum(1, keepdims=True)
    # Karten
    c = P[T].mean(1); Wt = W[T].mean(1); IX = t.IX; gr = np.zeros(len(T), int); teile = []; S = lambda *n: Wt[:, [IX[k] for k in n if k in IX]].sum(1)
    sum_ = [('Kopf', S('Kopf', 'Kiefer', 'Nase'))]+([] if not t.ohren else [(f'Ohr_{q}', S(f'Ohr_{q}', f'Ohrspitze_{q}')) for q in 'LR']+[('Schwanz', S(*[k for k in t.NAMEN if k.startswith('Schwanz')]))]+[(f'{a}{q}', S(*[f'{k}_{q}' for k in B])) for q in 'LR' for a, B in (('v', VORN[1:]), ('h', HINT[1:]))])
    sum_ = [('Rumpf', 1-sum(x[1] for x in sum_))]+sum_; nr = np.stack([x[1] for x in sum_], 1).argmax(1); mass = {}
    for i, (n, _) in enumerate(sum_):
        m = nr == i
        if n[:3] == 'Ohr': o = t.ohren[n[-1]]; h = o.lokal(t.kp(c))[4] > 0
        elif n[0] in 'vh':
            B = [IX[f'{k}_{n[1]}'] for k in (VORN if n[0] == 'v' else HINT)]; ax = t.RUHE[B]; y = np.clip(c[:, 1], ax[-1, 1], ax[0, 1]); h = np.abs(c[:, 0]) > np.abs(np.interp(y, ax[::-1, 1], ax[::-1, 0]))
        else: h = c[:, 0] > 0
        gr[m] = 2*i+h[m]
    teil, L = karten(T, gr); AX = [np.zeros((len(P), 3))]; f = {i: (1.55 if sum_[i//2][0] == 'Kopf' else 1.15 if sum_[i//2][0][:3] == 'Ohr' else 1.0) for i in range(2*len(sum_))}; mass = {k: f[L[np.flatnonzero(teil == k)[0]]] for k in np.unique(teil)}
    art = np.zeros(len(P), int); namen = ['fell']; Pa, Na, Ta, Wa, ha = [P], [N], [T], [W], [teil]; nv = len(P); nk = teil.max()+1; haar = []
    for a, b, p, n, d, *aux in extra:
        if isinstance(b, str): w = np.zeros((len(p), len(t.K))); w[:, IX[b]] = 1
        else: w = b
        AX.append(aux[0] if aux else np.zeros((len(p), 3)))
        if a not in namen: namen.append(a)
        art = np.concatenate([art, np.full(len(p), namen.index(a))]); Pa.append(p); Na.append(n); Wa.append(w); Ta.append(d+nv); nv += len(p); ha.append(np.full(len(d), nk))
        if a[:4] == 'auge': v = [x for x in t.AUG if x[0] == a[4]][0]; vorn = ((p-v[3])@(v[2]@A([0, 0, -1.])))[d].mean(1) > 0; ha[-1] = nk+vorn; mass[nk] = .12; nk += 1; mass[nk] = 3.4
        elif a[:3] == 'lid': m = np.arange(len(d)) >= 0; aussen = (n[d].mean(1)*(p[d].mean(1)-t.AUG[0 if a[3] == 'L' else 1][3])).sum(1) > -.5*t.augen['r']; ha[-1] = nk+aussen; mass[nk] = .15; nk += 1; mass[nk] = 1.7
        elif a == 'haar': mass[nk] = .1; haar.append(nk)
        else: oben = n[d].mean(1)[:, 1] > 0; ha[-1] = nk+oben; mass[nk] = .8; nk += 1; mass[nk] = 1.25
        nk += 1
    P, N, T, W = map(np.concatenate, (Pa, Na, Ta, Wa)); AX = np.concatenate(AX); teil = np.concatenate(ha); ph = np.isin(teil, haar); uv = np.zeros((len(T), 3, 2)); uv[~ph] = abwickeln(P*t.netzmass, T[~ph], teil[~ph], mass)
    n = (1024, 1024, 512)[lod]
    # an Kartengrenzen teilen
    q = np.round(uv.reshape(-1, 2)*65536).astype(int); key = np.concatenate([T.reshape(-1, 1), teil.repeat(3)[:, None], q], 1); u, inv = np.unique(key, axis=0, return_inverse=True); inv = inv.ravel(); vi = u[:, 0]; UV = np.zeros((len(u), 2)); UV[inv] = uv.reshape(-1, 2); Tn = inv.reshape(-1, 3); Pn, Nn, Wn, An = P[vi], N[vi], W[vi], art[vi]
    # Kleinstfalten: Dreiecke gegen alle drei Eckennormalen bekommen eigene Ecken mit ihrer Flaechennormale
    g = nrm(np.cross(Pn[Tn[:, 1]]-Pn[Tn[:, 0]], Pn[Tn[:, 2]]-Pn[Tn[:, 0]])+1e-30); b = np.flatnonzero(np.einsum('ij,ikj->ik', g, Nn[Tn]).max(1) < .05)
    if len(b): i = Tn[b].ravel(); k = len(Pn); Pn, Wn, An, UV, vi = [np.concatenate([x, x[i]]) for x in (Pn, Wn, An, UV, vi)]; Nn = np.concatenate([Nn, g[b].repeat(3, 0)]); Tn[b] = k+np.arange(len(i)).reshape(-1, 3); print(f'{t.name} {lod}: {len(b)} Kleinstfalten mit eigener Normale')
    # Tangenten
    e1, e2 = Pn[Tn[:, 1]]-Pn[Tn[:, 0]], Pn[Tn[:, 2]]-Pn[Tn[:, 0]]; d1, d2 = UV[Tn[:, 1]]-UV[Tn[:, 0]], UV[Tn[:, 2]]-UV[Tn[:, 0]]; det = d1[:, 0]*d2[:, 1]-d2[:, 0]*d1[:, 1]; sg = np.where(det < 0, -1., 1.); tt = nrm((e1*d2[:, 1:]-e2*d1[:, 1:])*sg[:, None]); X = np.zeros_like(Pn); H = np.zeros(len(Pn)); fl = np.linalg.norm(np.cross(e1, e2), axis=1)
    for i in range(3): np.add.at(X, Tn[:, i], tt*fl[:, None]); np.add.at(H, Tn[:, i], sg*fl)
    X -= Nn*(X*Nn).sum(1, keepdims=True); leer = np.linalg.norm(X, axis=1) < 1e-10; X[leer] = np.cross(Nn[leer], (.3, .8, .52)); X = nrm(X); hand = np.where(H < 0, 1., -1.)   # Bitangente zeigt im Bild nach oben (glTF)
    # Backen
    D, Bk, mehr = rastern(uv*(~ph)[:, None, None]-ph[:, None, None]*2., n); voll = D >= 0; d = D[voll]; b = Bk[voll]; mi = lambda V: (V[Tn[d]]*b[:, :, None]).sum(1); p, no, ta, w = mi(Pn), nrm(mi(Nn)), mi(X), mi(Wn); ax = mi(AX[vi]); ha_ = hand[Tn[d][:, 0]]; ar = An[Tn[d][:, 0]]; C = np.zeros((len(d), 3)); O = np.ones((len(d), 3)); O[:, 2] = 0; NN = no.copy(); f = ar == 0
    if lod == 0: print(f'{t.name}: {voll.mean():.2f} Belegung, {mehr} doppelte Texel, {len(np.unique(teil))} Karten')
    pf = p[f]
    for _ in range(2): nf = t.normale(pf); pf = pf-nf*np.clip(t.feld(pf), -.004, .004)[:, None]
    nf = t.normale(pf); wf = w[f]; F = t.fluss(pf, nf, wf); F = nrm(F-nf*(F*nf).sum(1, keepdims=True)); qu = np.cross(nf, F); a1, l1, a2, l2 = t.strichmass; e = a1*.35; fk = t.fellkraft
    lang = t.laenge(pf, wf) if hasattr(t, 'laenge') else np.ones(len(pf)); h = lambda x: .55*strich(x, F, a1, l1, 9, 3)+.9*strich(x, F, a2, l2, 7, 11)*2
    hp, hm = h(pf+qu*e), h(pf-qu*e); fein_ = strich(pf, F, a1, l1, 9, 3)-.5; grob = strich(pf, F, a2, l2, 7, 11)-.5; farbe, rauh, tiefe = t.malen(pf, nf, wf); ste = (hp-hm)/(2*e)*.00085*t.relief*fk*lang*(1-tiefe)
    NN[f] = nrm(nf-qu*np.clip(ste, -.55, .55)[:, None]); ao = np.ones(len(pf))
    for r, k in ((.008*t.ao_mass, .30), (.022*t.ao_mass, .26), (.050*t.ao_mass, .20), (.10*t.ao_mass, .12)): ao -= k*np.clip(1-t.feld(pf+nf*r)/r, 0, 1)
    ao = np.clip(ao, .25, 1); sch = (1+fein_*.42*fk*lang*(1-tiefe)+grob*.30*fk*lang*(1-tiefe)); fk2 = np.clip(farbe*sch[:, None], 0, 1); warm = A([1., .93, .86]); C[f] = fk2*(1-(1-ao)[:, None]*.42*(1.12-warm)*2.2); O[f, 0] = ao; O[f, 1] = np.clip(rauh-.06*fein_, .1, 1)
    for i, nam in enumerate(namen):
        m = ar == i
        if not m.any() or i == 0: continue
        if nam[:4] == 'auge': c, r = t.auge_malen(nam[4], p[m]); C[m] = c; O[m, 1] = r
        elif nam[:3] == 'lid':
            v = [x for x in t.AUG if x[0] == nam[3]][0]; c, r, ti = t.malen(p[m]+nrm(p[m]-v[3])*.0, no[m], np.eye(len(t.K))[[IX['Kopf']]*m.sum()]); l = (p[m]-v[3])@v[2]; win = np.arctan2(l[:, 1], -l[:, 2]); ea = t.augen; oben = w[m][:, IX[f'Lid_{nam[3]}']] > .5; ab_ = np.where(oben, win-ea['oben'], ea['unten']-win); k = 1-st(ab_, .0, .34); C[m] = c*(1-k[:, None])+hx(ea.get('rand', '2A1C17'))*k[:, None]; O[m, 1] = .75
        elif nam != 'haar': c, r = t.teil_malen(nam, ax[m], p[m], no[m]); C[m] = c; O[m, 1] = r
    B_ = np.cross(no, ta)*ha_[:, None]; tn = np.stack([(NN*nrm(ta)).sum(1), (NN*nrm(B_)).sum(1), np.maximum((NN*no).sum(1), .05)], 1); tn = nrm(tn)
    def bild(v, k): x = np.zeros((n, n, 3)); x[voll] = v; x = ausweiten(x, voll.copy()); x[:6, :6] = k; return x
    s2 = lambda x: np.round(x*127.5)*2
    if ph.any(): UV[np.unique(Tn[ph])] = 3/n
    haarfarbe = hx(getattr(t, 'haarfarbe', 'EDE3D2')); bf = png(s2(bild(C, haarfarbe))); bn = png(np.round((bild(tn, A([0, 0, 1.]))*.5+.5)*255)); bo = png(np.round(bild(O, A([1, .8, 0]))*63.75)*4)
    # Ausgabe; v zeigt in glTF nach unten, das Bild beginnt hier mit v = 0
    G = Glb(t.name); Dn = G.d['nodes']
    for i, (nam, e, _) in enumerate(t.K): Dn.append(dict(name=nam, translation=[float(x) for x in t.RUHE[i]-(t.RUHE[t.ELTERN[i]] if e else 0)]))
    for i, e in enumerate(t.ELTERN):
        if e >= 0: Dn[e].setdefault('children', []).append(i)
    ibm = np.tile(np.eye(4), (len(t.K), 1, 1)); ibm[:, 3, :3] = -t.RUHE; G.d['skins'] = [dict(joints=list(range(len(t.K))), inverseBindMatrices=G.acc(ibm.reshape(-1, 16), 'MAT4'), skeleton=0)]
    jo, we = viertel(Wn); at = dict(POSITION=G.acc(Pn, 'VEC3', ziel=34962), NORMAL=G.acc(Nn, 'VEC3', ziel=34962), TANGENT=G.acc(np.concatenate([X, hand[:, None]], 1), 'VEC4', ziel=34962), TEXCOORD_0=G.acc(UV, 'VEC2', ziel=34962), JOINTS_0=G.acc(jo, 'VEC4', 'H', 34962), WEIGHTS_0=G.acc(we, 'VEC4', ziel=34962))
    G.d['materials'] = [dict(name=t.name.capitalize(), pbrMetallicRoughness=dict(baseColorTexture=G.bild('Farbe', bf), metallicRoughnessTexture=(orm := G.bild('ORM', bo)), metallicFactor=0, roughnessFactor=1), normalTexture=G.bild('Normale', bn), occlusionTexture=orm)]
    G.d['meshes'] = [dict(name=t.name.capitalize(), primitives=[dict(attributes=at, indices=G.acc(Tn.reshape(-1), 'SCALAR', 'I', 34963), material=0)])]; w0 = len(Dn); Dn += [dict(name=t.name.capitalize(), children=[0, w0+1]), dict(name='Fell', mesh=0, skin=0)]; G.d['scenes'][0]['nodes'] = [w0]; import pickle; pickle.dump((bytes(G.b), G.d, len(T)), open(os.path.join(zwischen, f'{t.name}_{lod}.pkl'), 'wb')); return bewegen(t, lod, zwischen)
def bewegen(t, lod, zwischen):
    import pickle; G = Glb(t.name); b, G.d, nd = pickle.load(open(os.path.join(zwischen, f'{t.name}_{lod}.pkl'), 'rb')); G.b = bytearray(b); G.d['animations'] = []
    for name, (q, h_, dauer, schleife, weg) in clipdaten(t).items():
        m = len(q); ti = G.acc(np.linspace(0, dauer, m), 'SCALAR'); t2 = G.acc(A([0., dauer]), 'SCALAR'); ch, sa = [], []
        def spur(k, pfad, v):
            fest = np.abs(v-v[0]).max() < 1e-6; sa.append(dict(input=t2 if fest else ti, output=G.acc(v[[0, -1]] if fest else v, 'VEC4' if pfad == 'rotation' else 'VEC3'), interpolation='LINEAR')); ch.append(dict(sampler=len(sa)-1, target=dict(node=k, path=pfad)))
        for i in range(1, len(t.K)): spur(i, 'rotation', q[:, i])
        spur(t.HUEFTE, 'translation', h_); G.d['animations'].append(dict(name=name, channels=ch, samplers=sa, extras=dict(loop=schleife, stride_m=round(weg, 5))))
    pf_ = os.path.join(HIER, t.ordner, f'{t.name}_lod{lod}.glb'); G.ab(pf_); print(t.name, lod, nd, 'Dreiecke', len(t.K), 'Gelenke', os.path.getsize(pf_)//1024, 'KiB'); return pf_
def clipdaten(t):
    A_ = {}
    for name, c in t.clips.items():
        f, dauer, bilder, schleife = c[:4]; weg = c[4] if len(c) > 4 else 0.; S = [t.pose(f((i/bilder) if not (schleife and i == bilder) else 0.)) for i in range(bilder+1)]; q = A([s[0] for s in S])
        for j in range(1, len(q)): q[j] *= np.where((q[j]*q[j-1]).sum(1) < 0, -1, 1)[:, None]
        A_[name] = (q, A([t.RUHE[t.HUEFTE]-t.RUHE[t.ELTERN[t.HUEFTE]]+s[1] for s in S]), dauer, schleife, weg)
    return A_
def auge_standard(t, seite, p, iris, tief='120C0B', pupille=.62):
    v = [x for x in t.AUG if x[0] == seite][0]; l = nrm((p-v[3])@v[2]); r = np.hypot(l[:, 0], l[:, 1]); r = np.where(l[:, 2] < 0, r, 2-r); C = np.tile(hx(iris), (len(p), 1)); C = C*(1.25-.75*st(l[:, 1], -.5, .5))[:, None]
    mix = lambda C, c, k: C*(1-k[:, None])+hx(c)*k[:, None]; C = mix(C, tief, 1-st(r, pupille-.10, pupille+.04)); C = mix(C, tief, st(r, .78, .92)); C = mix(C, 'FFFFFF', 1-st(np.hypot(l[:, 0]+.27, l[:, 1]-.33), .15, .20)); C = mix(C, 'E8EEF5', .75*(1-st(np.hypot(l[:, 0]-.26, l[:, 1]+.28), .06, .11))); return np.clip(C, 0, 1), np.full(len(p), .16)
# ---------------------------------------------------------------- Ablauf: Grundnetz einmal, danach die Stufen in getrennten Prozessen
def start(t):
    leise(); a = sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else sys.argv[1:]; import tempfile; z = os.path.join(tempfile.gettempdir(), 'tierkit'); os.makedirs(z, exist_ok=True); import time; t0 = time.time()
    if not a or a[0] == 'alles':
        import bpy, subprocess
        grundnetz(t, z); q = os.path.abspath(sys.modules['__main__'].__file__); L = a[1:] or ['0', '1', '2']; P = [subprocess.Popen([bpy.app.binary_path, '-b', '--factory-startup', '-t', '2', '-P', q, '--', 'lod', l], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=0x4000) for l in L]
        for p in P:
            o = p.communicate()[0].decode(errors='replace'); print('\n'.join(x for x in o.splitlines() if x.startswith(t.name) or 'Error' in x or 'File "' in x or 'line' in x))
    elif a[0] == 'clips': [bewegen(t, l, z) for l in (0, 1, 2) if os.path.exists(os.path.join(z, f'{t.name}_{l}.pkl'))]
    elif a[0] == 'lod': bauen(t, int(a[1]), z)
    print(t.name, a, f'{time.time()-t0:.1f} s')
# ---------------------------------------------------------------- Lesen und Manifest (reines numpy, ohne Blender)
class Lesen:
    def __init__(s, pfad):
        b = open(pfad, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; s.d = json.loads(b[20:20+n]); s.b = b[28+n:]; s.pfad = pfad; s.roh_ = b; p = s.d['meshes'][0]['primitives'][0]; a = p['attributes']; s.P = s.acc(a['POSITION']).astype(float); s.N = s.acc(a['NORMAL']).astype(float); s.J = s.acc(a['JOINTS_0']).astype(int); s.W = s.acc(a['WEIGHTS_0']).astype(float); s.UV = s.acc(a['TEXCOORD_0']); s.T = s.acc(p['indices']).reshape(-1, 3).astype(int)
        k = s.d['skins'][0]['joints']; s.namen = [s.d['nodes'][i]['name'] for i in k]; s.orte = A([s.d['nodes'][i].get('translation', (0, 0, 0)) for i in k], float); s.eltern = [-1]*len(k)
        for i, j in enumerate(k):
            for c in s.d['nodes'][j].get('children', []):
                if c in k: s.eltern[k.index(c)] = i
        s.welt0 = np.zeros((len(k), 3))
        for i, e in enumerate(s.eltern): s.welt0[i] = s.orte[i]+(s.welt0[e] if e >= 0 else 0)
        s.clips = {a['name']: a for a in s.d['animations']}; s.cache = {}
    def acc(s, i):
        a = s.d['accessors'][i]; v = s.d['bufferViews'][a['bufferView']]; t = {5126: '<f4', 5125: '<u4', 5123: '<u2', 5121: 'u1'}[a['componentType']]; n = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)[a['type']]; r = np.frombuffer(s.b, t, a['count']*n, v.get('byteOffset', 0)); return r if n == 1 else r.reshape(-1, n)
    def spuren(s, clip):
        if clip not in s.cache: c = s.clips[clip]; s.cache[clip] = [(x['target']['node'], x['target']['path'], s.acc(c['samplers'][x['sampler']]['input']).astype(float), s.acc(c['samplers'][x['sampler']]['output']).astype(float)) for x in c['channels']]
        return s.cache[clip]
    def dauer(s, clip): return max(x[2][-1] for x in s.spuren(clip))
    def zeiten(s, clip): return max((x[2] for x in s.spuren(clip)), key=len)
    def matrizen(s, clip, t):
        q = [A([0, 0, 0, 1.])]*len(s.namen); o = s.orte.copy()
        for k, p, ti, v in s.spuren(clip):
            i = int(np.clip(np.searchsorted(ti, t, 'right')-1, 0, len(ti)-2)); u = float(np.clip((t-ti[i])/(ti[i+1]-ti[i]), 0, 1))
            if p == 'rotation':
                a, b = v[i], v[i+1]; c = a@b
                if c < 0: b, c = -b, -c
                if c > .99999: r = a*(1-u)+b*u
                else: w = math.acos(min(1, c)); r = (math.sin((1-u)*w)*a+math.sin(u*w)*b)/math.sin(w)
                q[k] = r/np.linalg.norm(r)
            else: o[k] = v[i]*(1-u)+v[i+1]*u
        R, P = np.zeros((len(q), 3, 3)), np.zeros((len(q), 3))
        for i, e in enumerate(s.eltern):
            r = qR(q[i])
            if e < 0: R[i], P[i] = r, o[i]
            else: R[i] = R[e]@r; P[i] = P[e]+R[e]@o[i]
        return R, P-np.einsum('nij,nj->ni', R, s.welt0)
    def haut(s, M, idx=None):
        P, J, W = (s.P, s.J, s.W) if idx is None else (s.P[idx], s.J[idx], s.W[idx]); r = 0
        for k in range(4): r = r+W[:, k:k+1]*(np.einsum('nij,nj->ni', M[0][J[:, k]], P)+M[1][J[:, k]])
        return r
MODELLE = [(o, n) for o, n in (('pets', 'hund'), ('wildlife', 'fuchs'), ('wildlife', 'hase'), ('wildlife', 'reh'), ('birds', 'vogel')) if os.path.exists(os.path.join(HIER, o, f'{n}_lod0.glb'))]
def _eintrag(a):
    leise(); import hashlib; o, n, l = a; p = os.path.join(HIER, o, f'{n}_lod{l}.glb'); m = Lesen(p); C = {}; rand = .005
    for c, x in m.clips.items():
        ti = m.zeiten(c); ti = np.unique(np.concatenate([ti, (ti[1:]+ti[:-1])/2])); lo, hi = A([9e9]*3), A([-9e9]*3)
        for t in ti: v = m.haut(m.matrizen(c, t)); lo = np.minimum(lo, v.min(0)); hi = np.maximum(hi, v.max(0))
        C[c] = dict(seconds=round(float(ti[-1]), 4), loop=bool(x['extras']['loop']), stride_m=x['extras']['stride_m'], hull=[math.floor((z-rand)*1e4)/1e4 for z in lo]+[math.ceil((z+rand)*1e4)/1e4 for z in hi])
    H = A([c['hull'] for c in C.values()]); return n, l, dict(file=f'{o}/{n}_lod{l}.glb', sha256=hashlib.sha256(m.roh_).hexdigest(), bytes=len(m.roh_), triangles=len(m.T), joints=len(m.namen), clips=C, hull=[*map(float, H[:, :3].min(0)), *map(float, H[:, 3:].max(0))])
def manifest():
    from concurrent.futures import ProcessPoolExecutor
    sys.path[:0] = [os.path.join(HIER, x) for x in ('wildlife', 'pets', 'birds')]; import importlib; D = dict(schema=1, units='m', up='+Y', forward='-Z', origin='Boden zwischen den Fuessen', hull_margin_m=.005, models={})
    with ProcessPoolExecutor(4) as ex: L = list(ex.map(_eintrag, [(o, n, l) for o, n in MODELLE for l in (0, 1, 2)]))
    for o, n in MODELLE:
        t = importlib.import_module(n).TIER; X = [e for k, l, e in L if k == n]; H = A([x['hull'] for x in X]); D['models'][n] = dict(shoulder_height_m=t.schulter_h, speeds_mps=t.tempo, joint_names=t.NAMEN, hull=[*map(float, H[:, :3].min(0)), *map(float, H[:, 3:].max(0))], lods=X)
    with open(os.path.join(HIER, 'tiere.json'), 'w', encoding='utf-8', newline='\n') as f: json.dump(D, f, indent=1, ensure_ascii=False); f.write('\n')
    print('tiere.json', {n: [x['triangles'] for x in m['lods']] for n, m in D['models'].items()})
if __name__ == '__main__' and 'manifest' in sys.argv: manifest()
