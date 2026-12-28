"""Hauskatze der Homebase: nahtlose Haut aus weich verschmolzenen Formen, Skelett, sechs Clips, dazu das Koerbchen.
python -B katze.py   braucht numpy (E240_DEPS oder PYTHONPATH). +Y oben, -Z vorn, Meter. Deterministisch."""
import json, math, os, struct, sys
HIER = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(os.path.dirname(HIER), 'infrastructure'))
if os.environ.get('E240_DEPS'): sys.path.insert(0, os.environ['E240_DEPS'])
import numpy as np
A = np.array; TAU = 2*math.pi
# ---------------------------------------------------------------- Skelett (Weltlage im Stand)
K = [('Wurzel', None, (0, 0, 0)), ('Huefte', 'Wurzel', (0, .232, .120)), ('Ruecken1', 'Huefte', (0, .240, .055)), ('Ruecken2', 'Ruecken1', (0, .240, -.010)), ('Brust', 'Ruecken2', (0, .238, -.075)),
     ('Hals', 'Brust', (0, .268, -.135)), ('Kopf', 'Hals', (0, .318, -.178)), ('Ohr_L', 'Kopf', (-.043, .392, -.186)), ('Ohr_R', 'Kopf', (.043, .392, -.186))]
SCHWANZ = [(0, .262, .172), (0, .288, .216), (0, .326, .246), (0, .370, .262), (0, .414, .264), (0, .455, .252), (0, .490, .230)]
K += [(f'Schwanz{i}', 'Huefte' if i == 0 else f'Schwanz{i-1}', p) for i, p in enumerate(SCHWANZ[:-1])]
VB = [(.047, .200, -.092), (.049, .122, -.066), (.049, .036, -.094)]; HB = [(.052, .212, .112), (.058, .128, .076), (.058, .080, .146), (.058, .026, .122)]
for s, n in ((-1, 'L'), (1, 'R')):
    K += [(f'Arm_{n}', 'Brust', (s*VB[0][0], *VB[0][1:])), (f'Unterarm_{n}', f'Arm_{n}', (s*VB[1][0], *VB[1][1:])), (f'Pfote_{n}', f'Unterarm_{n}', (s*VB[2][0], *VB[2][1:]))]
    K += [(f'Schenkel_{n}', 'Huefte', (s*HB[0][0], *HB[0][1:])), (f'Bein_{n}', f'Schenkel_{n}', (s*HB[1][0], *HB[1][1:])), (f'Lauf_{n}', f'Bein_{n}', (s*HB[2][0], *HB[2][1:])), (f'Fuss_{n}', f'Lauf_{n}', (s*HB[3][0], *HB[3][1:]))]
NAMEN = [k[0] for k in K]; IX = {n: i for i, n in enumerate(NAMEN)}; ELTERN = [-1 if k[1] is None else IX[k[1]] for k in K]; RUHE = A([k[2] for k in K], float)
# ---------------------------------------------------------------- Form: Kegelkapseln und Ellipsoide, je einem Knochen zugeordnet
def kapsel(p, a, b, ra, rb):
    a, b = A(a, float), A(b, float); d = b-a; t = np.clip(((p-a)@d)/(d@d), 0, 1); return np.linalg.norm(p-a-t[:, None]*d, axis=1)-(ra+(rb-ra)*t)
def ei(p, c, r):
    q = (p-A(c, float))/A(r, float); l = np.linalg.norm(q, axis=1); g = np.linalg.norm(q/A(r, float), axis=1); return l*(l-1)/np.maximum(g, 1e-6)
def formen():
    F = [('Huefte', 'ei', (0, .218, .118), (.076, .083, .088)), ('Ruecken1', 'ei', (0, .214, .040), (.071, .076, .085)), ('Ruecken2', 'ei', (0, .212, -.030), (.070, .076, .080)), ('Brust', 'ei', (0, .214, -.092), (.071, .082, .072)),
         ('Hals', 'k', (0, .240, -.120), (0, .300, -.168), .058, .053),
         ('Kopf', 'ei', (0, .335, -.196), (.083, .070, .073)), ('Kopf', 'ei', (-.034, .312, -.226), (.040, .034, .036)), ('Kopf', 'ei', (.034, .312, -.226), (.040, .034, .036)), ('Kopf', 'ei', (0, .306, -.252), (.034, .024, .024))]
    for i in range(6): F.append((f'Schwanz{i}', 'k', SCHWANZ[i], SCHWANZ[i+1], .024-.0012*i, .024-.0012*(i+1)+(.003 if i == 5 else 0)))
    for s, n in ((-1, 'L'), (1, 'R')):
        q = lambda p: (s*p[0], *p[1:])
        F += [(f'Arm_{n}', 'k', q(VB[0]), q(VB[1]), .040, .029), (f'Unterarm_{n}', 'k', q(VB[1]), q(VB[2]), .027, .023), (f'Pfote_{n}', 'ei', (s*.049, .024, -.106), (.028, .024, .036)),
              (f'Schenkel_{n}', 'k', q(HB[0]), q(HB[1]), .057, .036), (f'Bein_{n}', 'k', q(HB[1]), q(HB[2]), .032, .021), (f'Lauf_{n}', 'k', q(HB[2]), q(HB[3]), .020, .021), (f'Fuss_{n}', 'ei', (s*.058, .023, .104), (.027, .023, .040))]
        o = lambda x, y, z: (s*x, y, z); F += [(f'Ohr_{n}', 'k', o(.044, .386, -.186), o(.060, .436, -.182), .029, .0065), (f'Ohr_{n}', 'k', o(.030, .388, -.186), o(.058, .430, -.182), .020, .006)]
    return F
FORM = formen()
def felder(p):
    return np.stack([ei(p, f[2], f[3]) if f[1] == 'ei' else kapsel(p, *f[2:]) for f in FORM], 1)
GLATT = 78.
def feld(p):
    D = felder(p); d = -np.log(np.exp(-GLATT*np.clip(D, -.12, .2)).sum(1))/GLATT
    for s in (-1, 1):                                                             # Ohrmuschel von vorn ausgehoehlt
        b = -kapsel(p, (s*.045, .398, -.207), (s*.056, .421, -.199), .0150, .0050); h = np.clip(.5+.5*(d-b)/.0075, 0, 1); d = b+(d-b)*h+.0075*h*(1-h)   # weiche Kante, sonst franst der Rand im Netz aus
    return d
# ---------------------------------------------------------------- Oberflaeche: Surface Nets, danach auf das Feld gezogen
def haut(h):
    lo, hi = A([-.150, -.012, -.300]), A([.150, .530, .310]); n = np.ceil((hi-lo)/h).astype(int)+1; G = np.stack(np.meshgrid(*[lo[i]+h*np.arange(n[i]) for i in range(3)], indexing='ij'), -1); V = np.concatenate([feld(q) for q in np.array_split(G.reshape(-1, 3), 24)]).reshape(n)
    ecken = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]; C = np.stack([V[i:n[0]-1+i, j:n[1]-1+j, k:n[2]-1+k] for i, j, k in ecken], -1); innen = C < 0; akt = innen.any(-1) & ~innen.all(-1); S = np.zeros((*akt.shape, 3)); Z = np.zeros(akt.shape)
    for a in range(8):
        for b in range(a+1, 8):
            e = A(ecken[b])-A(ecken[a])
            if abs(e).sum() != 1: continue
            m = innen[..., a] != innen[..., b]; t = np.where(m, C[..., a]/np.where(m, C[..., a]-C[..., b], 1), 0)[..., None]; S += np.where(m[..., None], A(ecken[a])+t*e, 0); Z += m
    idx = -np.ones(akt.shape, int); idx[akt] = np.arange(akt.sum()); cell = np.argwhere(akt); P = lo+h*(cell+S[akt]/Z[akt][:, None]); T = []
    for ax in range(3):
        u, v = [(1, 2), (2, 0), (0, 1)][ax]; a = V; b = np.roll(V, -1, ax); m = (a < 0) != (b < 0); sl = [slice(1, -1)]*3; q = np.argwhere(m); q = q[(q[:, ax] < n[ax]-1) & (q[:, u] > 0) & (q[:, v] > 0) & (q[:, u] < n[u]-1) & (q[:, v] < n[v]-1)]; E = np.eye(3, dtype=int)
        I = [idx[tuple((q-du*E[u]-dv*E[v]).T)] for du, dv in ((1, 1), (0, 1), (0, 0), (1, 0))]; vor = a[tuple(q.T)] < 0
        for x, y, z in ((0, 1, 2), (0, 2, 3)): t = np.stack([I[x], I[y], I[z]], 1); T.append(np.where(vor[:, None], t, t[:, ::-1]))
    T = np.concatenate(T); N = normale(P)
    for _ in range(3): P = P-N*feld(P)[:, None]; N = normale(P)
    return P, N, T
def normale(P, e=.0012):
    g = np.stack([feld(P+e*d)-feld(P-e*d) for d in np.eye(3)], 1); return g/np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)
def gewichte(P, T=None, runden=0):
    """mit T und runden: ueber Nachbarpunkte geglaettet, damit die Haut an Schulter und Huefte nicht einreisst"""
    D = felder(P); W = np.zeros((len(P), len(K))); w = np.exp(-(D-D.min(1, keepdims=True))/.0095)
    for j, f in enumerate(FORM): W[:, IX[f[0]]] += w[:, j]
    W /= W.sum(1, keepdims=True)
    if runden:
        E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); n = np.bincount(E.ravel(), minlength=len(P))[:, None]
        for _ in range(runden): X = np.zeros_like(W); np.add.at(X, E[:, 0], W[E[:, 1]]); np.add.at(X, E[:, 1], W[E[:, 0]]); W = .4*W+.6*X/n
    o = np.argsort(-W, 1, kind='stable')[:, :4]; w = np.take_along_axis(W, o, 1); w[w < .01] = 0; return o, w/w.sum(1, keepdims=True)
# ---------------------------------------------------------------- Fell: roter Tiger mit cremefarbener Brust, Schnauze, Pfoten und Schwanzspitze
hx = lambda s: A([int(s[i:i+2], 16)/255 for i in (0, 2, 4)])
st = lambda x, a, b: (lambda t: t*t*(3-2*t))(np.clip((x-a)/(b-a), 0, 1))
def fell(P, N, W):
    x, y, z = P.T; o, w = W; an = lambda *n: sum(np.where(np.isin(o, [IX[k] for k in n]), w, 0).sum(1) for _ in (0,)); C = np.ones((len(P), 3))*hx('E2924A'); mix = lambda c, t: C*(1-t[:, None])+hx(c)*t[:, None]
    C = mix('EDA963', st(-N[:, 1], -.35, .55)*.7); rumpf = an('Huefte', 'Ruecken1', 'Ruecken2', 'Brust'); wob = .010*np.sin(y*46)+.006*np.sin(x*60)
    C = mix('B9632A', rumpf*st(np.sin((z+wob)*TAU/.052), .30, .62)*st(y, .185, .235)); C = mix('A95723', rumpf*st(.014-np.abs(x), 0, .008)*st(y, .25, .28))
    be = sum(an(f'{t}_{n}') for t in ('Schenkel', 'Bein', 'Arm', 'Unterarm') for n in 'LR'); C = mix('B9632A', be*st(np.sin((y+.012*np.sin(z*40))*TAU/.044), .38, .7)*st(np.abs(x), .045, .062)*.85)
    sw = an(*[f'Schwanz{i}' for i in range(6)]); C = mix('B9632A', sw*st(np.sin((y+.55*z)*TAU/.060), .15, .5))
    kopf = an('Kopf'); C = mix('B9632A', kopf*st(y, .368, .382)*st(.0065-np.minimum(np.abs(x), np.abs(np.abs(x)-.022)), 0, .004)*st(-z, .165, .20)); C = mix('B9632A', kopf*st(np.abs(x), .060, .070)*st(np.sin(y*TAU/.034+.8), .35, .7)*.8)
    creme = np.maximum(kopf*st(.040-np.hypot(x*.80, (y-.304)*1.15), 0, .012)*st(-z, .205, .228), st(.034-np.abs(x)*.75, 0, .018)*st(-z, .085, .125)*st(.292-y, 0, .03)*(1-kopf)); creme = np.maximum(creme, st(-N[:, 1], .55, .9)*rumpf*st(.2-y, 0, .05))
    creme = np.maximum(creme, st(.052-y, 0, .012)*sum(an(f'{t}_{n}') for t in ('Pfote', 'Fuss', 'Unterarm', 'Lauf') for n in 'LR')); creme = np.maximum(creme, sw*st(y, .452, .466)); C = mix('FBF0DC', np.clip(creme, 0, 1))
    ohr = an('Ohr_L', 'Ohr_R'); q = np.minimum(*[kapsel(P, (s*.045, .398, -.207), (s*.056, .421, -.199), .0150, .0050) for s in (-1, 1)]); C = mix('EFA79B', st(.0050-q, 0, .0085)*st(ohr, .3, .6)*st(-N[:, 2], -.1, .5)); return np.clip(C, 0, 1)
lin = lambda c: np.where(c > .04045, ((c+.055)/1.055)**2.4, c/12.92)
# ---------------------------------------------------------------- Starre Kopfteile
def kugel(c, r, n=18, k=10, R=np.eye(3)):
    P = [[math.cos(-math.pi/2+math.pi*i/k)*math.sin(TAU*j/n), math.sin(-math.pi/2+math.pi*i/k), math.cos(-math.pi/2+math.pi*i/k)*math.cos(TAU*j/n)] for i in range(k+1) for j in range(n)]; P = A(P); r = A(r, float); N = P/r; N /= np.linalg.norm(N, axis=1, keepdims=True)
    T = [t for i in range(k) for j in range(n) for a, b, c_, d in ((i*n+j, i*n+(j+1) % n, (i+1)*n+(j+1) % n, (i+1)*n+j),) for t in (((a, b, c_),) if i == k-1 else ((a, c_, d),) if i == 0 else ((a, b, c_), (a, c_, d)))]; return (P*r)@R.T+A(c, float), N@R.T, A(T)
def rohr(pts, r0, r1, n=5):
    pts = A(pts, float); P, N, T = [], [], []
    for i, p in enumerate(pts):
        d = pts[min(i+1, len(pts)-1)]-pts[max(i-1, 0)]; d /= np.linalg.norm(d); u = np.cross(d, (0, 1, 0)); u /= np.linalg.norm(u); v = np.cross(d, u); r = r0+(r1-r0)*i/(len(pts)-1)
        for j in range(n): q = math.cos(TAU*j/n)*u+math.sin(TAU*j/n)*v; P.append(p+r*q); N.append(q)
    T = [t for i in range(len(pts)-1) for j in range(n) for a, b, c, d in ((i*n+j, i*n+(j+1) % n, (i+1)*n+(j+1) % n, (i+1)*n+j),) for t in ((a, b, c), (a, c, d))]; return A(P), A(N), A(T)
def zusammen(L):
    P, N, T, k = [], [], [], 0
    for p, n, t in L: P.append(p); N.append(n); T.append(t+k); k += len(p)
    P, N, T = map(np.concatenate, (P, N, T)); g = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); f = (g*N[T].sum(1)).sum(1) < 0; T[f] = T[f][:, ::-1]; return P, N, T
def vorn(x, y, tief=0.):
    """Punkt auf der Gesichtshaut, von vorn gesehen; tief = so weit versenkt"""
    a, b = -.32, -.20
    for _ in range(40): c = (a+b)/2; a, b = (a, c) if feld(A([[x, y, c]]))[0] < 0 else (c, b)
    return (x, y, b+tief)
AUGE = [vorn(s*.0385, .3455, .0060) for s in (-1, 1)]
def gesicht():
    """Liste (Knoten, Eltern, Lage, Material, Netz). Augen sind eigene Knoten: Skalierung y nahe 0 = geschlossen."""
    L = []; o = lambda c: tuple(A(c))
    for s, n, c in ((-1, 'L', AUGE[0]), (1, 'R', AUGE[1])):
        r = math.radians(-24*s); R = A([[math.cos(r), 0, math.sin(r)], [0, 1, 0], [-math.sin(r), 0, math.cos(r)]]); L.append((f'Auge_{n}', 'Kopf', c, 'Auge', zusammen([kugel((0, 0, 0), (.0200, .0225, .0115), R=R)]))); f = R@A([0, 0, -1.])
        L.append((f'Pupille_{n}', f'Auge_{n}', (0, 0, 0), 'Pupille', zusammen([kugel(f*.0060, (.0115, .0178, .0062), R=R)]))); L.append((f'Glanz_{n}', f'Auge_{n}', (0, 0, 0), 'Glanz', zusammen([kugel(f*.0112+A([-.0045, .0075, 0]), (.0046, .0050, .0018), 10, 6, R)])))
        L.append((f'Lid_{n}', 'Kopf', c, 'Strich', zusammen([rohr([A(vorn(c[0]+u*.96, c[1]-.0070*(1-(u/.018)**2)+.001, .0002))-A(c) for u in np.linspace(-.018, .018, 9)], .0024, .0024, 6)])))
    L.append(('Nase', 'Kopf', vorn(0, .3205, .0010), 'Nase', zusammen([kugel((0, 0, 0), (.0100, .0066, .0056), 14, 8)])))
    L.append(('Maul', 'Kopf', (0, .3080, -.2700), 'Strich', zusammen([rohr([A(vorn(s*u, .3080-.0050*math.sin(math.pi*u/.016)+(0 if u else .0055), .0004))-A([0, .3080, -.2700]) for u in np.linspace(0, .016, 7)], .0017, .0012, 5) for s in (-1, 1)])))
    L.append(('Schnurrhaare', 'Kopf', (0, .3090, -.2560), 'Haar', zusammen([rohr([(s*(.022+u), e*u*.9-.10*u*u/.06+e*.02, -.004+.25*u) for u in np.linspace(0, .082, 7)], .0011, .0005, 4) for s in (-1, 1) for e in (.22, 0, -.22)])))
    return L
MAT = {'Fell': ('FFFFFF', .92), 'Auge': ('8FBF4E', .22), 'Pupille': ('1D2027', .18), 'Glanz': ('FFFFFF', .2), 'Strich': ('4A2A20', .8), 'Nase': ('D9776F', .5), 'Haar': ('FBF3E2', .7)}
# ---------------------------------------------------------------- Posen
def Q(ax, a): s = math.sin(a/2); v = A(ax, float); v /= np.linalg.norm(v); return A([*(v*s), math.cos(a/2)])
def qm(a, b): return A([a[3]*b[0]+a[0]*b[3]+a[1]*b[2]-a[2]*b[1], a[3]*b[1]-a[0]*b[2]+a[1]*b[3]+a[2]*b[0], a[3]*b[2]+a[0]*b[1]-a[1]*b[0]+a[2]*b[3], a[3]*b[3]-a[0]*b[0]-a[1]*b[1]-a[2]*b[2]])
def qR(q): x, y, z, w = q; return A([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])
def eul(x=0, y=0, z=0): return qm(Q((0, 1, 0), y), qm(Q((1, 0, 0), x), Q((0, 0, 1), z)))
class Pose:
    """Rotationen je Knochen (lokal), Verschiebung der Huefte, Lidschluss 0..1"""
    def __init__(s): s.q = [A([0, 0, 0, 1.]) for _ in K]; s.t = A([0, 0, 0.]); s.lid = 0.
    def dreh(s, n, x=0, y=0, z=0): s.q[IX[n]] = qm(s.q[IX[n]], eul(x, y, z)); return s
    def welt(s):
        R, P = [None]*len(K), [None]*len(K)
        for i, e in enumerate(ELTERN):
            r = qR(s.q[i])
            if e < 0: R[i], P[i] = r, RUHE[i]
            else: R[i] = R[e]@r; P[i] = P[e]+R[e]@(RUHE[i]-RUHE[e]+(s.t if NAMEN[i] == 'Huefte' else 0))
        return R, P
    def bein(s, seite, hinten, ziel, spreiz=0., lauf=0., fuss=0.):
        """setzt Pfotengelenk auf ziel (Welt), Zweigelenk in der gekippten Beinebene. lauf = Neigung des Hinterlaufs gegen die Ruhelage, fuss = Neigung der Pfote zum Boden"""
        N = [f'{k}_{seite}' for k in (('Schenkel', 'Bein', 'Lauf', 'Fuss') if hinten else ('Arm', 'Unterarm', 'Pfote'))]; I = [IX[n] for n in N]
        for i in I: s.q[i] = A([0, 0, 0, 1.])
        R, P = s.welt(); Re = R[ELTERN[I[0]]]; o = P[I[0]]; ziel = A(ziel, float); Y_ = qR(Q((0, 1, 0), spreiz))
        if hinten: L = Y_@qR(Q((1, 0, 0), lauf)); ziel = ziel-L@(RUHE[I[3]]-RUHE[I[2]])
        a0, b0 = RUHE[I[1]]-RUHE[I[0]], RUHE[I[2]]-RUHE[I[1]]; la, lb = np.linalg.norm(a0), np.linalg.norm(b0); d = ziel-o; l = np.linalg.norm(d); l = min(max(l, abs(la-lb)*1.02), (la+lb)*.998); d = d/np.linalg.norm(d)
        vor = Y_@A([0, 0, -1. if hinten else 1.]); vor = vor-d*(vor@d); vor /= np.linalg.norm(vor); c = (la*la+l*l-lb*lb)/(2*la*l); k = o+d*la*c+vor*la*math.sqrt(max(0, 1-c*c)); e = o+d*l
        def rahmen(u, v): u = u/np.linalg.norm(u); w = np.cross(u, v); w /= np.linalg.norm(w); return np.stack([u, np.cross(w, u), w], 1)
        v0 = A([0, 0, -1. if hinten else 1.]); Wa = rahmen(k-o, vor)@rahmen(a0, v0).T; Wb = rahmen(e-k, vor)@rahmen(b0, v0).T; G = [Wa, Wb]+([L] if hinten else [])+[Y_@qR(Q((1, 0, 0), fuss))]; e_ = Re
        for i, g in zip(I, G): s.q[i] = aus(e_.T@g); e_ = g
        return s
def aus(m):
    t = np.trace(m); w = math.sqrt(max(0, 1+t))/2
    if w > .1: return A([(m[2, 1]-m[1, 2])/(4*w), (m[0, 2]-m[2, 0])/(4*w), (m[1, 0]-m[0, 1])/(4*w), w])
    i = int(np.argmax(np.diag(m))); j, k = (i+1) % 3, (i+2) % 3; r = math.sqrt(max(1e-12, 1+m[i, i]-m[j, j]-m[k, k])); q = np.zeros(4); q[i] = r/2; q[j] = (m[j, i]+m[i, j])/(2*r); q[k] = (m[k, i]+m[i, k])/(2*r); q[3] = (m[k, j]-m[j, k])/(2*r); return q
sin = lambda t, p=0: math.sin(TAU*(t+p))
puls = lambda t, m, b: math.exp(-(((t-m+.5) % 1-.5)/b)**2)
def schwanz(p, x, y): [p.dreh(f'Schwanz{i}', x[i] if hasattr(x, '__len__') else x, y[i] if hasattr(y, '__len__') else y) for i in range(6)]
def stand(p, dy=0):
    for s, n in ((-1, 'L'), (1, 'R')): p.bein(n, False, (s*.049, .036, -.094)); p.bein(n, True, (s*.058, .026, .122))
def gehen(t):
    p = Pose(); p.t = A([.004*sin(t), -.010+.004*sin(2*t, .1), 0]); p.dreh('Huefte', z=.045*sin(t), y=.05*sin(t, .25)); p.dreh('Ruecken2', y=-.06*sin(t, .25)); p.dreh('Brust', z=-.05*sin(t), y=-.03*sin(t, .25)); p.dreh('Hals', x=-.05+.03*sin(2*t, .3)); p.dreh('Kopf', x=.06-.02*sin(2*t, .3), z=.03*sin(t))
    schwanz(p, [-.30, -.05, .06, .08, .06, .04], [.10*sin(t, .05-i*.09) for i in range(6)])
    for n, s, ph, h in (('L', -1, 0, True), ('L', -1, .25, False), ('R', 1, .5, True), ('R', 1, .75, False)):   # Kreuzgang im Viererschritt
        u = (t-ph) % 1; D = .62; H = .080; f = 0
        if u < D: z, y = -H+2*H*u/D, 0
        else: v = (u-D)/(1-D); e = v*v*(3-2*v); z, y = H-2*H*e, .034*math.sin(math.pi*v)**1.2; f = .75*math.sin(math.pi*v)*(1-.7*v)
        p.bein(n, h, (s*(.050 if h else .040), (.026 if h else .036)+y, (.122 if h else -.094)+z), lauf=(.10+.35*(z/H)+.5*f) if h else 0, fuss=f*.9)
    return p
def stehen(t):
    p = Pose(); p.t = A([0, .0015*sin(2*t), 0]); p.dreh('Kopf', y=.30*sin(t)*abs(sin(t)), x=.04*sin(2*t)); p.dreh('Brust', x=.006*sin(2*t)); schwanz(p, [-.1, 0, .03, .05, .05, .05], [.09*sin(t, -.1*i) for i in range(6)]); stand(p); p.lid = puls(t, .32, .012); return p
def sitz():
    """Hinterteil am Boden, Ruecken steil, Vorderbeine gestreckt"""
    p = Pose(); p.t = A([0, -.150, -.010]); p.dreh('Huefte', x=.80); p.dreh('Ruecken1', x=.12); p.dreh('Ruecken2', x=.02); p.dreh('Brust', x=-.10); p.dreh('Hals', x=-.36); p.dreh('Kopf', x=-.44); return p
def sitzbeine(p, pfote=None):
    for s, n in ((-1, 'L'), (1, 'R')):
        p.bein(n, True, (s*.084, .026, -.004), spreiz=-s*.30, lauf=1.12)
        if pfote is None or n == 'L': p.bein(n, False, (s*.034, .036, -.070))
def sitzschwanz(p, w=0., spitze=0.):
    """liegt am Boden seitlich um die Pfoten"""
    p.dreh('Schwanz0', x=-.02); R, _ = p.welt(); soll = [(.30, .02), (.95, 0), (1.62, 0), (2.25, 0), (2.75, 0), (3.10, .10)]; e = R[IX['Huefte']]
    for i, (a, h) in enumerate(soll):
        a = a+(w+spitze*max(0, i-2)/3)*(i/5); u = A([math.sin(a), h-(.16 if i == 0 else 0), math.cos(a)]); r0 = A(SCHWANZ[i+1])-A(SCHWANZ[i]); r0 /= np.linalg.norm(r0); u /= np.linalg.norm(u); x = np.cross(r0, u); c = r0@u; X = A([[0, -x[2], x[1]], [x[2], 0, -x[0]], [-x[1], x[0], 0]]); g = np.eye(3)+X+X@X/(1+c); p.q[IX[f'Schwanz{i}']] = aus(e.T@g); e = g
def sitzen(t):
    p = sitz(); a = .006*sin(3*t); p.dreh('Brust', x=a); blick = .55*(puls(t, .22, .09)-.9*puls(t, .62, .10)); p.dreh('Hals', y=blick*.4); p.dreh('Kopf', y=blick*.6, z=.10*puls(t, .62, .10), x=-a); sitzbeine(p); sitzschwanz(p, .05*sin(2*t), .55*sin(4*t)*(.4+.6*puls(t, .5, .25)))
    p.dreh('Ohr_L', y=.5*(puls(t, .40, .012)+puls(t, .43, .012))); p.dreh('Ohr_R', y=-.4*puls(t, .80, .014)); p.lid = min(1, puls(t, .10, .010)+puls(t, .50, .010)+puls(t, .53, .010)+puls(t, .88, .03)); return p
def putzen(t):
    """leckt die rechte Vorderpfote, drei Zuege je Durchlauf, wischt dann ueber das Ohr"""
    p = sitz(); w = st(t, .52, .62)*(1-st(t, .88, .98)); l = sin(3*t/.52*.5 if t < .52 else 0)*(1-st(t, .46, .54)); p.dreh('Brust', y=-.08, z=.04); p.dreh('Hals', x=.10-.05*w, y=-.10); p.dreh('Kopf', x=.16+.13*l-.10*w, y=-.12-.10*w, z=.05+.28*w); sitzbeine(p, True); R, P = p.welt(); k = IX['Kopf']; wisch = math.sin(math.pi*((t-.55)/.33*2 % 1))*w if .55 < t < .88 else 0
    lecken = A([.022, .283, -.292]); ohr = A([.075, .352-.045*wisch, -.262-.004*wisch]); z = P[k]+R[k]@((lecken*(1-w)+ohr*w)-RUHE[k]); p.bein('R', False, z+A([.004, -.014, 0]), fuss=-1.15+.5*w); sitzschwanz(p, .04*sin(t), .4*sin(2*t)); p.lid = float(np.clip(.62+.38*w, 0, 1)); return p
def schlafen(t):
    """halb eingerollt auf dem Bauch: Rumpf im Bogen, Kopf auf den Pfoten, Schwanz bis zur Nase"""
    a = .5+.5*sin(t); p = Pose(); p.t = A([.0, -.150+.003*a, .0]); b = -.50; p.dreh('Huefte', y=.55, z=.05); p.dreh('Ruecken1', y=b, x=.012*a); p.dreh('Ruecken2', y=b, x=-.006*a); p.dreh('Brust', y=b, x=.03-.012*a); p.dreh('Hals', y=b*.8, x=-.92); p.dreh('Kopf', y=b*.6, x=.62+.02*a, z=-.16); R, P = p.welt(); v = R[IX['Brust']]@A([0, 0, -1.]); v[1] = 0; v /= np.linalg.norm(v); q = np.cross(v, (0, 1, 0)); c = P[IX['Brust']]*A([1, 0, 1]); g = math.atan2(-v[0], -v[2])
    for s, n in ((-1, 'L'), (1, 'R')): p.bein(n, False, c+v*.150+q*s*.032+A([0, .030, 0]), spreiz=g)
    R, P = p.welt(); v = R[IX['Huefte']]@A([0, 0, -1.]); v[1] = 0; v /= np.linalg.norm(v); q = np.cross(v, (0, 1, 0)); c = P[IX['Huefte']]*A([1, 0, 1]); g = math.atan2(-v[0], -v[2])
    for s, n in ((-1, 'L'), (1, 'R')): p.bein(n, True, c+v*.090+q*(s*.060+.016)+A([0, .026, 0]), spreiz=g-s*.10, lauf=1.14)
    R, _ = p.welt(); e = R[IX['Huefte']]
    for i, w in enumerate((.15, .85, 1.55, 2.15, 2.65, 3.05)):
        w = w+.55-.10*puls(t, .55, .05)*max(0, i-3); u = A([math.sin(w), -.30 if i == 0 else 0, math.cos(w)]); u /= np.linalg.norm(u); r0 = A(SCHWANZ[i+1])-A(SCHWANZ[i]); r0 /= np.linalg.norm(r0); x = np.cross(r0, u); X = A([[0, -x[2], x[1]], [x[2], 0, -x[0]], [-x[1], x[0], 0]]); m = np.eye(3)+X+X@X/(1+r0@u); p.q[IX[f'Schwanz{i}']] = aus(e.T@m); e = m
    p.dreh('Ohr_L', y=.45*puls(t, .72, .018)); p.lid = 1; return p
CLIPS = {'Gehen': (gehen, .84, 24), 'Stehen': (stehen, 6., 72), 'Sitzen': (sitzen, 12., 192), 'Putzen': (putzen, 5.2, 104), 'Schlafen': (schlafen, 4.4, 44)}
SCHRITT = .080*2/.62                                        # Meter je Gehen-Durchlauf, passend zur Standphase
# ---------------------------------------------------------------- Ausgabe
class Glb:
    def __init__(s): s.b = bytearray(); s.d = dict(asset=dict(version='2.0', generator='lunar-cleaner art/claude-cozy/tiere', copyright='Eigenes Originalmodell fuer lunar-cleaner'), scene=0, scenes=[dict(nodes=[0])], nodes=[], meshes=[], materials=[], accessors=[], bufferViews=[])
    def acc(s, v, typ, comp='f', ziel=None):
        v = np.asarray(v, dict(f='<f4', I='<u4', H='<u2')[comp]); s.b += b'\0'*(-len(s.b) % 4); V = dict(buffer=0, byteOffset=len(s.b), byteLength=v.nbytes); s.b += v.tobytes()
        if ziel: V['target'] = ziel
        s.d['bufferViews'].append(V); f = v.reshape(len(v), -1); a = dict(bufferView=len(s.d['bufferViews'])-1, componentType=dict(f=5126, I=5125, H=5123)[comp], count=len(v), type=typ)
        if comp == 'f' and typ in ('VEC3', 'SCALAR'): a.update(min=[float(x) for x in f.min(0)], max=[float(x) for x in f.max(0)])
        s.d['accessors'].append(a); return len(s.d['accessors'])-1
    def mat(s, n):
        for i, m in enumerate(s.d['materials']):
            if m['name'] == n: return i
        c, r = MAT[n]; s.d['materials'].append(dict(name=n, pbrMetallicRoughness=dict(baseColorFactor=[*map(float, lin(hx(c))), 1], metallicFactor=0, roughnessFactor=r))); return len(s.d['materials'])-1
    def netz(s, n, P, N, T, m, extra=None):
        s.d['meshes'].append(dict(name=n, primitives=[dict(attributes=dict(POSITION=s.acc(P, 'VEC3', ziel=34962), NORMAL=s.acc(N, 'VEC3', ziel=34962), **(extra or {})), indices=s.acc(T.reshape(-1), 'SCALAR', 'I', 34963), material=s.mat(m))])); return len(s.d['meshes'])-1
    def ab(s, pfad):
        s.b += b'\0'*(-len(s.b) % 4); s.d['buffers'] = [dict(byteLength=len(s.b))]; j = json.dumps(s.d, separators=(',', ':')).encode(); j += b' '*(-len(j) % 4); open(pfad, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(s.b))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(s.b), b'BIN\0')+s.b)
def bauen(lod):
    P, N, T = haut((.0062, .0095, .015)[lod]); C = np.concatenate([lin(fell(P, N, gewichte(P))), np.ones((len(P), 1))], 1); W = gewichte(P, T, (9, 4, 2)[lod]); g = Glb(); D = g.d['nodes']
    for i, (n, e, _) in enumerate(K): D.append(dict(name=n, translation=[float(x) for x in RUHE[i]-(RUHE[ELTERN[i]] if e else 0)]))
    for i, e in enumerate(ELTERN):
        if e >= 0: D[e].setdefault('children', []).append(i)
    def neu(d, e): D.append(d); D[e].setdefault('children', []).append(len(D)-1); return len(D)-1
    ibm = np.tile(np.eye(4), (len(K), 1, 1)); ibm[:, 3, :3] = -RUHE; g.d['skins'] = [dict(joints=list(range(len(K))), inverseBindMatrices=g.acc(ibm.reshape(-1, 16), 'MAT4'), skeleton=0)]
    m = g.netz('Fell', P, N, T, 'Fell', dict(COLOR_0=g.acc(C, 'VEC4', ziel=34962), JOINTS_0=g.acc(W[0], 'VEC4', 'H', 34962), WEIGHTS_0=g.acc(W[1], 'VEC4', ziel=34962))); D.append(dict(name='Katze', children=[0, len(D)+1])); D.append(dict(name='Fell', mesh=m, skin=0)); g.d['scenes'][0]['nodes'] = [len(D)-2]; X = {}; n = len(T)
    for k, e, c, mt, (p, q, t) in gesicht():
        if lod == 2 and k[:5] in ('Glanz', 'Schnu'): continue
        el = IX[e] if e in IX else X[e]; X[k] = neu(dict(name=k, translation=[float(a) for a in (A(c)-RUHE[IX[e]] if e in IX else A(c))], mesh=g.netz(k, p, q, t, mt)), el); n += len(t)
    g.d['animations'] = []
    for name, (f, dauer, bilder) in CLIPS.items():
        S = [f(i/bilder if i < bilder else 0.) for i in range(bilder+1)]; ti = g.acc(A([dauer*i/bilder for i in range(bilder+1)]), 'SCALAR'); ch, sa = [], []
        def spur(k, pfad, werte): sa.append(dict(input=ti, output=g.acc(werte, 'VEC4' if pfad == 'rotation' else 'VEC3'), interpolation='LINEAR')); ch.append(dict(sampler=len(sa)-1, target=dict(node=k, path=pfad)))
        for i in range(1, len(K)):
            q = A([s.q[i] for s in S])
            for j in range(1, len(q)): q[j] *= 1 if q[j]@q[j-1] >= 0 else -1
            spur(i, 'rotation', q)
        spur(IX['Huefte'], 'translation', A([RUHE[IX['Huefte']]+s.t for s in S]))
        for n_ in 'LR': spur(X[f'Auge_{n_}'], 'scale', A([[1, max(.04, 1-s.lid), max(.35, 1-.65*s.lid)] for s in S])); spur(X[f'Lid_{n_}'], 'scale', A([[1, 1, 1] if s.lid > .8 else [.01]*3 for s in S]))
        g.d['animations'].append(dict(name=name, channels=ch, samplers=sa))
    g.d['asset']['extras'] = dict(schritt_m=round(SCHRITT, 4)); g.ab(os.path.join(HIER, f'katze_lod{lod}.glb')); print('katze', lod, n, 'Dreiecke')
def korb():
    """Weidenkoerbchen mit Kissen, aus demselben Baukasten wie die Moebel"""
    from cozykit import Cozy, export, X as X_, Y as Y_, norm
    for l in (0, 1, 2):
        m = Cozy(l); m.node('Koerbchen'); R = .255
        m.lathe('Holz2', [(0, 0), (R-.02, 0), (R, .012), (R, .030), (0, .030)], (0, 0, 0), Y_, 40, 40)
        for i in range(4):                                                      # geflochtener Rand, vorn niedriger
            n = (56, 28, 16)[l]; r = R+.004*i+.004; pts = []
            for j in range(n): a = TAU*j/n; vorn = max(0, math.cos(a))**2; pts.append(((r+(.005 if (j+i) % 2 else -.005)*(l == 0))*math.sin(a), .034+.027*i*(1-.55*vorn), -(r+(.005 if (j+i) % 2 else -.005)*(l == 0))*math.cos(a)))
            m.tube('Wood' if i % 2 else 'Holz2', pts, .0155, 9, closed=True)
        m.lathe('Accent', [(0, .024), (R-.030, .024), (R-.012, .042), (R-.022, .064), (R-.060, .068), (.10, .056), (0, .054)], (0, 0, 0), Y_, 40, 60)
        export(m, os.path.join(HIER, f'koerbchen_lod{l}.glb'))
if __name__ == '__main__':
    w = sys.argv[1:] or ['0', '1', '2', 'korb']
    for q in w: korb() if q == 'korb' else bauen(int(q))
