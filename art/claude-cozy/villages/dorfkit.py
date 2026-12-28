"""E246: Baukasten fuer das Blockhuettendorf. Baut auf dem Homebase-Baukasten (../infrastructure) auf.
Jedes Modell entsteht zweimal: schneefreies Grundmodell mit leeren Frostankern und ein deckungsgleiches Frostmodell (Schnee, Eis, Zapfen).
Meter, +Y oben, -Z vorn, Root = Bodenmitte auf Gelaendehoehe. Haeuser werden mit First entlang Z gebaut, dreh90() stellt sie traufstaendig."""
import json, math, os, sys
HIER = os.path.dirname(os.path.abspath(__file__)); sys.path[:0] = [os.path.join(os.path.dirname(HIER), 'infrastructure'), os.path.join(os.path.dirname(HIER), 'texturen')]
from haus import *
import cozykit
from cozykit import _n
F = .36                                    # Fussboden und Veranda ueber Gelaende: zwei Stufen zu 18 cm
R0 = 'Root'
import haus
def stamm(m, a, b, r, f, ende='Putz_Hirnholz', _alt=haus.stamm):
    """haus.stamm mit hellen Hirnflaechen auch auf LOD1/2, damit Hausecken und Stapel beim Umschalten nicht dunkler werden"""
    _alt(m, a, b, r, f, ende); A = norm(sub(b, a)); [m.lathe(ende, [(0, -.012), (r*.70, -.012), (r*.70, .01)], p, d, 8, 40) for p, d in ((a, A), (b, mul(A, -1)))] if m.lod and ende else None
haus.stamm = stamm
class Dorf(Cozy):
    def __init__(self, lod):
        super().__init__(lod); self.f = Cozy(lod); self.extras = {}; self.kasten, self.rund, self.tueren, self.ziele, self.masse = {}, {}, {}, {}, {}; self.zapf = {}; self.sc = {}
        self.node(R0); self.f.node(R0); self.lw = .22
    def K(self, n, x0, x1, y0, y1, z0, z1):
        while n in self.kasten: n += '_'
        self.kasten[n] = [min(x0, x1), max(x0, x1), y0, y1, min(z0, z1), max(z0, z1)]
    def Z(self, n, x, z, r, y0, y1):
        while n in self.rund: n += '_'
        self.rund[n] = [x, z, r, y0, y1]
    def anker(self, n, at, rot=None, **ex): c = self.cur; self.node(n, R0, at, rot); self.extras[n] = dict(art='anker', **ex); self.use(c)
def basis(U, N):
    """Quaternion: lokal X = U, lokal Y = N"""
    U = norm(sub(U, mul(N, dot(U, N)))); W = cross(U, N); a, b, c = U, N, W; t = a[0]+b[1]+c[2]
    if t > 0: s = math.sqrt(t+1)*2; q = ((b[2]-c[1])/s, (c[0]-a[2])/s, (a[1]-b[0])/s, s/4)
    elif a[0] > b[1] and a[0] > c[2]: s = math.sqrt(1+a[0]-b[1]-c[2])*2; q = (s/4, (b[0]+a[1])/s, (c[0]+a[2])/s, (b[2]-c[1])/s)
    elif b[1] > c[2]: s = math.sqrt(1+b[1]-a[0]-c[2])*2; q = ((b[0]+a[1])/s, s/4, (c[1]+b[2])/s, (c[0]-a[2])/s)
    else: s = math.sqrt(1+c[2]-a[0]-b[1])*2; q = ((c[0]+a[2])/s, (c[1]+b[2])/s, s/4, (a[1]-b[0])/s)
    return tuple(round(v, 7) for v in q)
# ---------------------------------------------------------------- Frost
def _frost(m, n, at, U, N, h, was):
    i = sum(k.startswith(n+'_') or k == n for k in m.extras); n = f'{n}_{i:02d}'; q = basis(U, N); m.anker('Frost_'+n, at, q, frost=was, dicke_m=round(h, 3), schmelzachse=[0, 1, 0]); m.f.node('Frost_'+n, R0, at, q); m.extras[n] = 0; return 'Frost_'+n
def schneefeld(m, n, O, U, V, N, poly, h=.15, seed=1, r=.30, wulst=.05):
    """Schneedecke gleicher Dicke auf einer ebenen Flaeche; poly in (U,V) ab O. Schmilzt durch Skalieren der lokalen Y-Achse."""
    cu, cv = [sum(p[i] for p in poly)/len(poly) for i in (0, 1)]; at = add(O, add(mul(U, cu), mul(V, cv))); _frost(m, n, at, U, N, h, 'schnee'); f = m.f; z = random.Random(seed); W = cross(U, N); s = 1 if dot(W, V) > 0 else -1
    P = [(a-cu, s*(b-cv)) for a, b in poly]
    if sum(P[i-1][0]*P[i][1]-P[i][0]*P[i-1][1] for i in range(len(P))) < 0: P = P[::-1]
    r *= (1, .7, .4)[m.lod]; P = fillet(P, min(r, min(math.dist(P[i-1], P[i]) for i in range(len(P)))*.45), 4); st = (.42, .8, 1.6)[m.lod]; D = []; ph = [z.uniform(0, 6.28) for _ in range(4)]
    for i, p in enumerate(P):
        q = P[(i+1) % len(P)]; k = max(1, round(math.dist(p, q)/st)); D += [(p[0]+(q[0]-p[0])*j/k, p[1]+(q[1]-p[1])*j/k) for j in range(k)]
    n_ = len(D); No = []
    for i in range(n_): a, b = D[i-1], D[(i+1) % n_]; l = math.dist(a, b) or 1; No.append(((b[1]-a[1])/l, -(b[0]-a[0])/l))
    w = [.55*math.sin(p[0]*2.7+p[1]*2.1+ph[0])+.45*math.sin(p[0]*5.3-p[1]*4.1+ph[1]) for p in D] if m.lod < 2 else [0]*n_; kl = min(r, .3); ring_ = lambda y, e, g=0: [(p[0]-q[0]*(e+wulst*.5*x), y*(1+g*math.sin(p[0]*1.9+ph[2])*math.cos(p[1]*1.7+ph[3])), p[1]-q[1]*(e+wulst*.5*x)) for p, q, x in zip(D, No, w)]
    H = [(-.03, .02), (h*.35, -wulst*.6), (h*.72, .0), (h*.93, kl*.26), (h, kl*.62)] if m.lod < 2 else [(-.03, -.01), (h*.6, -.03), (h, kl*.4)]; f.loft('Snow', [ring_(y, e, .10 if y > h*.5 else 0) for y, e in H], 80)
def haube(m, n, c, r, h=.13, seed=1, U=X, N=Y):
    """Schneepolster auf Pfosten, Fensterbank, Stapel"""
    _frost(m, n, c, U, N, h, 'schnee'); r = r if isinstance(r, tuple) else (r, r); schnee(m.f, (0, 0, 0), r, h, seed)
def zapfen_reihe(m, a, b, je=2.4, l=.42, seed=0, gruppe=''):
    """Eiszapfen als einzelne Knoten: Ursprung am Befestigungspunkt, Wuchsrichtung lokal -Y, Laenge = Skalierung Y"""
    L = math.dist(a, b); n = max(1, round(L*je)); z = random.Random(seed*7+13)
    for i in range(n):
        p = add(a, mul(sub(b, a), (i+z.uniform(.15, .85))/n)); h = round(l*z.uniform(.35, 1.)*(1.25 if z.random() < .12 else 1), 3); r = round(.030+.075*h, 4); k = f'Eiszapfen_{len(m.zapf):03d}'; g = z.randrange(3)
        m.anker(k, p, quat(Y, round(z.uniform(0, 6.28), 3)), frost='eiszapfen', laenge_m=h, radius_m=r, form=g, schmelzachse=[0, 1, 0]); m.zapf[k] = (h, r, g); m.f.node(k, R0, p, m.rot[k]); m.sc[k] = [round(r/.1, 4), h, round(r/.1, 4)]
def zapfenformen(f):
    for g in range(3):
        f.node(f'Zapfenform_{g}', R0); b = ((.0, .0), (.012, -.010), (-.010, .014))[g]; q = _n(10, 5); prof = ((.055, .75), (0, 1), (-.13, .82), (-.36, .60), (-.60, .36), (-.84, .15), (-1, .0)) if f.lod < 2 else ((.055, .8), (0, 1), (-.45, .52), (-1, 0))
        f.loft('Ice', [[(.1*max(r, .02)*(1+.10*math.sin(3*a+g)*(f.lod < 2))*math.cos(a)+b[0]*3*(-y)**2*(y < 0), y, .1*max(r, .02)*math.sin(a)+b[1]*3*(-y)**2*(y < 0)) for a in (2*math.pi*j/q for j in range(q))] for y, r in prof], 80)
def eisfenster(m, P, U, W, w, h, seed):
    """Eisblumen in den unteren Fensterecken und Schnee auf der Bank"""
    z = random.Random(seed); n = 'Fenstereis'; o = P(0, 0, .035); _frost(m, n, o, U, W, .03, 'eis'); s = 1 if dot(cross(U, W), Y) > 0 else -1
    for q in (-1, 1):
        a, b = w*z.uniform(.30, .46), h*z.uniform(.36, .62); pts = [(q*(w/2-.10), .06), (q*(w/2-.10-a), .06), (q*(w/2-.10-a*.62), .06+b*.16), (q*(w/2-.10-a*.45), .06+b*.45), (q*(w/2-.10-a*.16), .06+b*.62), (q*(w/2-.10), .06+b)]; m.f.extr('Ice', [(u, s*v) for u, v in pts], 0, .018, (0, 0, 0), X, Z, Y, bevel=.006, seg=1)
# ---------------------------------------------------------------- Rohbau
def rahmenlage(B, T, w):
    return dict(v=((-B/2, 0, -T/2), X, (0, 0, -1), B), h=((-B/2, 0, T/2), X, Z, B), l=((-B/2, 0, -T/2), Z, (-1, 0, 0), T), r=((B/2, 0, -T/2), Z, X, T))[w]
def sockel(m, x0, x1, z0, z1, y1=F-.03, seiten='vhlr', seed=8, vor=.16, reihen=2, tief=-.95, kern=None):
    """Natursteinfundament, reicht fuer Hanglagen bis 0,95 m unter Gelaende"""
    z = random.Random(seed); wuerfel(m, 'StoneDark', (x0+.083, tief, z0+.083), (x1-.083, (kern or y1)-.02, z1-.083), .03, seg=1, cs=1); h = (y1+.32)/reihen
    for i in range(reihen):
        y = -.32+i*h; v = vor+.05*(reihen-1-i)
        for k, O, U, W, L in (('v', (x0, 0, z0), X, (0, 0, -1), x1-x0), ('h', (x0, 0, z1), X, Z, x1-x0), ('l', (x0, 0, z0), Z, (-1, 0, 0), z1-z0), ('r', (x1, 0, z0), Z, X, z1-z0)):
            if k in seiten: e = v if U == X else v-.32; e0 = e if (k in 'vh' and 'l' in seiten) or (k in 'lr' and 'v' in seiten) else 0; e1 = e if (k in 'vh' and 'r' in seiten) or (k in 'lr' and 'h' in seiten) else 0; steinreihe(m, O, U, W, -e0, L+e1, y+(.006 if U == Z else 0), y+h-(.006 if U == Z else 0), v, z, .34, .85)
def v0_(w): return 1.35 if w in 'vh' else 1.18          # Fensterunterkante genau auf einer Lagerfuge der Rundhoelzer
def koerper(m, B, T, hw, oeff, y0=F, tuer=None, giebel=None, seed=1, ueber=.34, innen=True, wandfarbe=None):
    """vier Blockwaende. oeff: Wand -> [(mitte, breite, unten, oben)] mit mitte ab Wandmitte. Tueren stehen in tuer[Wand] und bekommen Kollisionsluecken."""
    for i, w in enumerate('vhlr'):
        oeff = dict(oeff); oeff[w] = [(u, b, a, c) if a <= y0 else (u, b, v0_(w), v0_(w)+1.0) for u, b, a, c in oeff.get(w, [])]; O, U, W, L = rahmenlage(B, T, w); o = [(L/2+u-b/2, L/2+u+b/2, a, c) for u, b, a, c in oeff.get(w, [])]; blockwand(m, O, U, L, y0, hw, 1 if w in 'lr' else 0, o, .18, .35, (ueber, ueber), seed=seed*10+i)
        t = sorted((L/2+u-b/2+.10, L/2+u+b/2-.10, c) for u, b, a, c in (tuer or {}).get(w, [])); e = [-.2]+[x for q in t for x in q[:2]]+[L+.2]; q = lambda n, a, b, c, d: m.K(n, *(sorted((O[0]+U[0]*a-abs(W[0])*.22, O[0]+U[0]*b+abs(W[0])*.22))), c, d, *(sorted((O[2]+U[2]*a-abs(W[2])*.22, O[2]+U[2]*b+abs(W[2])*.22))))
        for a, b in zip(e[::2], e[1::2]): q('Wand_'+w, a, b, y0-.3, hw+.1)
        for a, b, c in t: q('Sturz_'+w, a, b, c-.06, hw+.1)
    for s in (-1, 1): wuerfel(m, 'Wood', (s*B/2-.14, hw-.05, -T/2-.365), (s*B/2+.14, hw+.13, T/2+.365), .035)
def linie(P, y):
    """x auf einem Dachzug (Traufe -> First) in Hoehe y"""
    for a, b in zip(P, P[1:]):
        if y <= b[1]: return a[0]+(b[0]-a[0])*(y-a[1])/(b[1]-a[1])
    return P[-1][0]
def hoehe(P, x):
    for a, b in zip(P, P[1:]):
        if min(a[0], b[0])-1e-6 <= x <= max(a[0], b[0])+1e-6: return a[1]+(b[1]-a[1])*(x-a[0])/(b[0]-a[0])
def zug(B, hw, p, ue=.62, xr=0., s=1):
    """einfacher Dachzug einer Seite: Dachmitte liegt ueber der Wandachse 0,32 m ueber der Wandkrone"""
    x = s*B/2; yr = hw+.32+p*abs(x-xr); return [(x+s*ue, hw+.32-p*ue), (xr, yr)]
def giebel(m, L, R, z, W, B, y0, fenster=None, seed=9, mat='log'):
    """Giebelfeld unter den Dachzuegen L und R"""
    yr = L[-1][1]; o = [('o', B/2+fenster[0], fenster[1], fenster[2])] if fenster else []; weite = lambda y: (linie(L, y+.13)+B/2, linie(R, y+.13)+B/2)
    blockwand(m, (-B/2, 0, z), X, B, y0+.0, yr-.25, 0, o, .18, .35, weite=weite, seed=seed)
    P = [(linie(L, y0), y0-.15), (linie(R, y0), y0-.15)]+[(x, y-.10) for x, y in R[1:] if y > y0+.1][:-1]+[(L[-1][0], yr-.14)]+[(x, y-.10) for x, y in L[1:-1][::-1] if y > y0+.1]
    m.extr('Putz', P, -.065, .065, (0, 0, z), X, Y, Z, [circle(*fenster, 24)] if fenster else (), .008, 1)
    if fenster: rundfenster(m, (0, 0, z), X, W, *fenster)
    wuerfel(m, 'Wood', (-B/2-.30, y0-.17, z-.215), (B/2+.30, y0+.055, z+.215), .05)
def dach(m, n, seiten, Z0, Z1, f1='Paint', f2='DachRot', kz=0., rand='Cream', traufe='Accent', first='Cream', art='schindel', ende=(1, 1), zapf=.42, seed=1, reihe=.92, breite=.92, kugel=True, sparren=0, schnee_=True):
    """Dach aus Zuegen (Traufe -> First). kz: Verlaengerung des hinteren Endes je Meter Dachschraege (Kehle)."""
    for j, P in enumerate(seiten):
        for i, (a, b) in enumerate(zip(P, P[1:])):
            L = math.dist(a, b); vx, vy = (b[0]-a[0])/L, (b[1]-a[1])/L; s = 1 if vx < 0 else -1; V_ = (vx, vy, 0); N = (s*vy, -s*vx, 0); k = kz; T_ = Z1-Z0; O = (a[0], a[1], Z0); K = dict(O=O, U=Z, V=V_, W=N); tr = lambda t0, t1, e0=0., e1=0.: [(e0, t0), (T_+k*t0-e1, t0), (T_+k*t1-e1, t1), (e0, t1)]; sd = seed*10+j*3+i
            m.extr('WoodDark', tr(0, L-.02), -.08, .08, bevel=.02, seg=1, **K); q = max(2, round(L/(.62, .8, 1.6)[m.lod]))
            for t in range(q): m.extr(('Holz2', 'Wood')[t % 2], tr(L*t/q+.012, L*(t+1)/q-.012-(.12 if t == q-1 else 0), .03, .03), -.125, -.06, bevel=.012, seg=1, **K)
            for t in range(sparren): z = Z0+.35+(T_-.7)*t/max(1, sparren-1); strebe(m, (a[0]-s*.12, a[1]-.20, z), add((a[0], a[1]-.20, z), mul(V_, L-.12)), .14, .15, 'WoodDark', Z)
            o = add((a[0], a[1]+.10, Z1 if s > 0 else Z0), mul(V_, -.05)); rd = (-k*L, 0) if s > 0 else (0, -k*L)
            if art == 'schindel': schindeln(m, o, (0, 0, -s), T_, V_, N, L-(.05 if i == len(P)-2 else -.12), f1, f2, reihe, breite, sd, .11, rd)
            else:
                m.extr('Meadow', tr(.10, L-.02, .10, .10), .06, .30, bevel=.09, seg=3, **K); z = random.Random(sd)                          # Grasdach mit Blumen
                for _ in range((26, 12, 0)[m.lod]):
                    u, t = z.uniform(.35, T_-.35), z.uniform(.35, L-.3); c = add(add(O, mul(Z, u)), add(mul(V_, t), mul(N, .27))); g = z.uniform(.12, .22); m.ball(('Moos', 'Meadow', 'Moss')[z.randrange(3)], c, (g, g*.62, g), 9, 5)
                    if z.random() < .5 and m.lod == 0: m.ball(('Mustard', 'Cream', 'Violet', 'Orange')[z.randrange(4)], add(c, (z.uniform(-.06, .06), g*.62, z.uniform(-.06, .06))), .045, 7, 4)
                stamm(m, add(O, add(mul(V_, .02), add(mul(N, .16), (0, 0, -.12)))), add(O, add(mul(V_, .02), add(mul(N, .16), (0, 0, T_+.12)))), .13, 'WoodDark')
            for z, on in ((Z0-.03, ende[0]), (Z1+.03, ende[1])):
                if on: strebe(m, add((a[0], a[1]+.03, z), mul(V_, -.09 if i == 0 else -.02)), (b[0], b[1]+.09, z), .34, .16, rand, Z)
            if i == 0:
                if art == 'schindel': strebe(m, (a[0]+s*.05, a[1]-.03, Z0), (a[0]+s*.05, a[1]-.03, Z1), .20, .13, traufe)
                if zapf: zapfen_reihe(m, (a[0]+s*.05, a[1]-(.11 if art == 'schindel' else .06), Z0+.12), (a[0]+s*.05, a[1]-(.11 if art == 'schindel' else .06), Z1-.12), 2.3, zapf, sd)
            if schnee_: q = .10 if art == 'schindel' else .16; schneefeld(m, 'Dach', add(O, mul(N, q)), Z, V_, N, tr(-.05 if i == 0 else -.15, L+.03 if i < len(P)-2 else L-.02, .0, .0), .33 if art == 'schindel' else .28, sd, .16)
    a = seiten[0][-1]
    if first: m.tube(first, [(a[0], a[1]+.24, Z0-.11), (a[0], a[1]+.24, Z1+.11+kz*(math.dist(*seiten[0][-2:])))], .17, 12); schneefeld(m, 'First', (a[0], a[1]+.30, Z0), Z, X, Y, [(0, -.24), (Z1-Z0+kz*math.dist(*seiten[0][-2:]), -.24), (Z1-Z0+kz*math.dist(*seiten[0][-2:]), .24), (0, .24)], .27, seed+77, .2) if schnee_ else None
    if first and kugel: [m.ball('Brass', (a[0], a[1]+.24, z), .22, 14, 9) for z, on in ((Z0-.13, ende[0]), (Z1+.13, ende[1])) if on]
def binder(m, z, L, R, y, B, mat='Wood'):
    """offener Ziergiebel ueber der Veranda"""
    xr, yr = L[-1]; wuerfel(m, mat, (-B/2-.12, y-.14, z-.13), (B/2+.12, y+.14, z+.13), .035); wuerfel(m, mat, (xr-.11, y+.1, z-.11), (xr+.11, yr-.16, z+.11), .03)
    for P, s in ((L, -1), (R, 1)): x = xr+s*(B/2)*.52; strebe(m, (xr+s*.06, y+.18, z), (x, hoehe(P, x)-.20, z), .16, .15, 'Holz2', Z)
def boden(m, B, T, hw, decke=True, balken=3, x0=None):
    dielen(m, -B/2, B/2, -T/2, T/2, F, seed=3, b=.42)
    if decke:
        wuerfel(m, 'Cream', (-B/2+.05, hw-.02, -T/2+.05), (B/2-.05, hw+.05, T/2-.05), .01, seg=1, cs=1)
        for i in range(balken if m.lod < 2 else 0): z = -T/2+T*(i+.5)/balken; wuerfel(m, 'WoodDark', (-B/2+.1, hw-.18, z-.09), (B/2-.1, hw-.01, z+.09), .025, seg=1)
def fen(m, B, T, w, u, breit=1.0, laden='Tank', kasten=False, vorhang='Accent', seed=1):
    v0, h = v0_(w), 1.0; O, U, W, L = rahmenlage(B, T, w); fenster(m, O, U, W, L/2+u, v0, breit, h, laden, kasten, vorhang); P = lambda a, v, q=0: add((O[0], v0+v, O[2]), add(mul(U, L/2+u+a), mul(W, q)))
    eisfenster(m, P, U, W, breit, h, seed); haube(m, 'Bank', P(0, .055, .24), (breit*.46, .09), .09, seed+3, U)
    if not kasten: zapfen_reihe(m, P(-breit*.5, -.07, .27), P(breit*.5, -.07, .27), 3, .20, seed+5)
def tuer(m, n, B, T, w, u, breit=1.35, oben=2.40, f='Accent', seite=1, auf=105, y=F, aussen=False):
    """Tuer mit freiem Schwenk: Blatt schlaegt innen vor dem Rahmen an, Gelenk = Bandachse"""
    O, U, W, L = rahmenlage(B, T, w); c = L/2+u; P = lambda a, v, q=0: add((O[0], v, O[2]), add(mul(U, c+a), mul(W, q))); rahmen(m, O, U, W, c-breit/2, c+breit/2, y, oben, 'WoodDark', .47, .15, False); m.box('Holz2', P(0, y-.035, 0), (breit-.18, .10, .52), .02, U=U, V=Y, W=W, seg=1)
    b = breit-.10; h = oben-.04-y; at = P(-seite*b/2, y+.025, -.345); [m.box('Trim', P(-seite*b/2, y+h*v, -.29), (.05, .11, .13), .01, U=U, V=Y, W=W, seg=1) for v in (.25, .75)]; D = mul(U, seite); zu = 0 if U == X else -90; d = auf*(1 if dot(cross(D, mul(W, -1)), Y) > 0 else -1); blatt(m, n, R0, at, b, h, quat(Y, math.radians(zu)), f, seite); c_ = m.cur; m.use(n); x = seite*b/2
    m.extr('Holz2', circle(x, h*.70, .20, 20), -.075, .075, holes=[circle(x, h*.70, .14, 18)], bevel=.015, seg=1); m.extr('Lamp_Fenster', circle(x, h*.70, .155, 18), -.052, .052, bevel=.006, seg=1); m.use(c_); m.swing('Tuer', n, 'rotation', [.65*i/8 for i in range(9)], [quat(Y, math.radians(zu+d*(t*t*(3-2*t)))) for t in (i/8 for i in range(9))])
    m.tueren[n] = dict(gelenk=list(at), geschlossen=zu, offen=zu+d, blatt=[min(0, seite*b), max(0, seite*b), 0, h], lichte_breite=round(breit-.20, 3), lichte_hoehe=round(oben-.06-y, 3)); m.extras[n] = dict(art='tuer', winkel_geschlossen=zu, winkel_offen=zu+d, achse=[0, 1, 0], dauer_s=.65); a = math.atan2(W[0], W[2]); m.anker('Anker_'+n, P(0, y, .55), quat(Y, a), zweck='Tuer benutzen', lichte_breite_m=round(breit-.20, 3)); m.ziele['vor_'+n] = P(0, 0, .75); m.ziele['hinter_'+n] = P(.0, 0, -1.25)
    zapfen_reihe(m, P(-breit*.5, oben-.06, .24), P(breit*.5, oben-.06, .24), 3.2, .16, len(n)*3+int(B*10))
def stufen(m, x, z, b=1.7, n='Stufe', W=(0, 0, -1)):
    """eine Zwischenstufe auf halber Hoehe vor der Verandakante"""
    U = X if W[2] else Z; P = lambda a, y, w: add((x, y, z), add(mul(U, a), mul(W, w))); m.box('Holz2', P(0, F/2-.05, .20), (b, .10, .42), .025, U=U, V=Y, W=W, seg=2); [m.box('Fels' if s > 0 else 'Stone', P(s*(b/2-.22), -.14, .21), (.34, .50, .34), .06, U=U, V=Y, W=W) for s in (-1, 1)]; a, c = P(-b/2, 0, 0), P(b/2, 0, .41); m.K(n, a[0], c[0], -.4, F/2, a[2], c[2]); schneefeld(m, 'Stufe', P(-b/2, F/2-.012, 0), U, W, Y, [(.02, .01), (b-.02, .01), (b-.02, .41), (.02, .41)], .14, int(x*9)+3, .1, .03)
def gelaender(m, a, b, y=F, h=.92, pf=1.3, f='Cream', kol=True, hauben=True):
    L = math.dist(a, b); n = max(1, round(L/pf)); q = lambda t, v: (a[0]+(b[0]-a[0])*t, y+v, a[1]+(b[1]-a[1])*t)
    for i in range(n+1): p = q(i/n, 0); wuerfel(m, 'Wood', (p[0]-.05, y-.12, p[2]-.05), (p[0]+.05, y+h-.03, p[2]+.05), .015, seg=1); m.ball('Accent', (p[0], y+h+.045, p[2]), .07, 10, 6)
    strebe(m, q(0, h-.06), q(1, h-.06), .09, .10, f, Y)
    if m.lod < 2:
        strebe(m, q(0, .16), q(1, .16), .07, .07, f, Y); k = round(L/.24)
        for i in range(k if m.lod == 0 else k//2): t = (i+.5)/(k if m.lod == 0 else k//2); [None if abs(t*n-round(t*n)) < .04*n/L else m.extr('Holz2', rect(-.035, .18, .035, h-.08), -.02, .02, q(t, 0), norm(sub(q(1, 0), q(0, 0))), Y, norm(cross(sub(q(1, 0), q(0, 0)), Y)), bevel=.01, seg=1)]
    else: strebe(m, q(0, .40), q(1, .40), .30, .035, 'Holz2', Y)
    if kol: m.K('Gelaender', min(a[0], b[0])-.06, max(a[0], b[0])+.06, y, y+h+.1, min(a[1], b[1])-.06, max(a[1], b[1])+.06)
    if hauben: U = norm(sub(q(1, 0), q(0, 0))); V_ = cross(U, Y); schneefeld(m, 'Gelaender', q(0, h-.02), U, V_, Y, [(.06, -.055), (L-.06, -.055), (L-.06, .055), (.06, .055)], .11, int(L*31), .05, .015)
def pfeiler(m, x, z, y1, y0=F, d=.22, kol=True, bug=()):
    wuerfel(m, 'Wood', (x-d/2, y0-.055, z-d/2), (x+d/2, y1, z+d/2), .035); wuerfel(m, 'Trim', (x-d/2-.025, y0+.10, z-d/2-.025), (x+d/2+.025, y0+.19, z+d/2+.025), .015, seg=1)
    for e in bug: strebe(m, (x+e[0]*.07, y1-.62, z+e[1]*.07), (x+e[0]*.60, y1-.04, z+e[1]*.60), .12, .12, 'Holz2')
    if kol: m.K('Pfosten', x-d/2-.03, x+d/2+.03, y0, y1, z-d/2-.03, z+d/2+.03)
def deck(m, x0, x1, z0, z1, laengs='z', seiten='vlr', seed=5):
    sockel(m, x0, x1, z0, z1, F-.075, seiten, seed, .02, 1); dielen(m, x0-.05, x1+.05, z0-.05, z1, F, laengs, .36, .10, 9, seed, ('Holz2', 'Wood', 'Holz2'))
    m.K('Veranda', x0-.05, x1+.05, -.9, F, z0-.05, z1); schneefeld(m, 'Veranda', (x0, F-.012, z0), X, Z, Y, [(-.03, -.03), (x1-x0+.03, -.03), (x1-x0+.03, z1-z0-.28), (-.03, z1-z0-.28)], .14, seed, .2, .03)
# ---------------------------------------------------------------- Kamin
def esse(m, B, T, w, u, yo, s=1., tief=.92):
    """Kamin aus Bruchstein: aussen Schaft bis ueber das Dach, innen Feuerstelle mit Bogen. Wand braucht die Oeffnung (u, 1.24, F, F+1.2)."""
    O, U, W, L = rahmenlage(B, T, w); P = lambda a, y, q=0: add((O[0], y, O[2]), add(mul(U, L/2+u+a), mul(W, q))); K = dict(U=U, V=Y, W=W); z = random.Random(int(abs(u)*10)+4); b = .86; I = mul(W, -1); bx = lambda f, a0, a1, y0, y1, q0, q1, r=.03, **k: m.box(f, P((a0+a1)/2, (y0+y1)/2, (q0+q1)/2), (a1-a0, y1-y0, abs(q1-q0)), r, **K, **k)
    bx('StoneDark', -b+.013, b-.013, -.9, 2.55, .02, tief, seg=1); y = -.30; i = 0
    while y < 2.45:
        h = min(.40, 2.55-y); steinreihe(m, P(-b, 0, tief), U, W, -.10, 2*b+.10, y, y+h, .10, z, .3, .62); [steinreihe(m, P(e*b, 0, .20), W, mul(U, e), 0, tief-.20, y+.007, y+h-.007, .10, z, .31, .62) for e in (-1, 1)]; y += h; i += 1
    q = lambda y, a, c0, c1: [P(-a, y, c0), P(a, y, c0), P(a, y, c1), P(-a, y, c1)]; m.loft('Stone', [q(2.46, b+.10, .16, tief+.10), q(2.62, b+.10, .16, tief+.10), q(3.12, .46, tief-.75, tief+.09)], 10); c = P(0, 0, tief-.33); kamin(m, 'Rauch', R0, c[0], c[2], 3.05, yo, s); m.use(R0); [haube(m, 'Kaminkopf', (c[0]+a*s, yo+.16*s, c[2]+b*s), (.43*s, .115*s) if b else (.27*s, .115*s), .11, i+5, X if b else Z) for i, (a, b) in enumerate(((0, -.40), (0, .40), (-.40, 0), (.40, 0)))]
    # innen: Koerper mit Rundbogen
    n = _n(12, 5); A = [(.50*math.cos(a), F+.55+.36*math.sin(a)) for a in (math.pi*i/n for i in range(n+1))]; Q = [(b, F-.05), (b, F+1.42), (-b, F+1.42), (-b, F-.05), (-.50, F-.05)]+A[::-1]+[(.50, F-.05)]; o = P(0, 0, 0); KO = dict(O=(o[0], 0, o[2]), U=U, V=Y, W=I)
    m.extr('StoneDark', Q, .16, .62, bevel=.02, seg=1, **KO); bx('StoneDark', -.62, .62, F-.05, F+1.40, -.15, .1, .01, seg=1, cs=1); bx('Dark', -.56, .56, F-.02, F+.98, -.155, -.166, .003, seg=1, cs=1); bx('Fels', -.98, .98, F-.05, F+.045, -.60, -1.0); bx('Dark', -.52, .52, F-.02, F+.04, -.17, -.60, .008, seg=1, cs=1)
    k = (9, 7, 5)[m.lod]
    for i in range(k): a = math.pi*(i+.5)/k; d = add(mul(U, math.cos(a)), (0, math.sin(a), 0)); m.box('FelsWarm' if i % 2 else 'Fels', P(.60*math.cos(a), F+.55+.46*math.sin(a), -.62), (.20, math.pi*.54/k-.012, .16), .03, U=d, V=add(mul(U, -math.sin(a)), (0, math.cos(a), 0)), W=W, seg=1, cs=2)
    for e in (-1, 1): bx('Fels', e*.59-.10, e*.59+.10, F+.03, F+.56, -.54, -.70, .04)
    if m.lod < 2:
        for i in range(4):
            y0 = F+.05+i*.34; lim = .72 if y0 < F+.5 else math.sqrt(max(0, .74**2-(y0-F-.55)**2)) if y0 < F+1.25 else 0
            for a0, a1 in ((-b-.03, -lim), (lim, b+.03)) if lim else ((-b-.03, -.30), (-.30, .28), (.28, b+.03)): bx(STEIN[z.randrange(5)], a0, a1-.0, y0, y0+.33, -.58, -.655-z.uniform(0, .02), .035) if a1-a0 > .1 else None
    bx('Holz2', -1.04, 1.04, F+1.40, F+1.53, -.16, -.86, .035); bx('Stone', -.60, .60, F+1.50, F+2.52, -.16, -.52, .04)
    if m.lod < 2:
        p = P(0, 0, -.70); becher(m, *add(P(-.70, F+1.528, -.68), (0, 0, 0)), 'Accent', 1.2); a = P(.66, F+1.528, -.68); m.lathe('Brass', [(0, 0), (.08, 0), (.08, .02), (.025, .05), (.02, .16), (.045, .18), (0, .18)], a, Y, 14); m.lathe('Fleece', [(0, 0), (.026, 0), (.026, .15), (0, .155)], add(a, (0, .17, 0)), Y, 9); m.ball('LavaHell', add(a, (0, .345, 0)), (.016, .036, .016), 7, 5)
        o2 = P(0, F+2.02, -.52); m.extr('Holz2', circle(0, 0, .27, 26), -.02, .07, o2, U, Y, I, bevel=.02, seg=2); m.extr('Cream', circle(0, 0, .21, 24), .0, .085, o2, U, Y, I, bevel=.008, seg=1); flake(m, add(o2, mul(I, .085)), U, Y, I, 1.15, 0) if m.lod == 0 else None
    feuer(m, 'Kaminfeuer', R0, P(0, F+.045, -.40), .74); m.use(R0); m.anker('Licht_Kamin', P(0, F+.5, -.75), licht='feuer', farbe=[1., .55, .22], reichweite_m=5.)
    a, c = P(-b-.12, 0, tief+.12), P(b+.12, 0, .1); m.K('Kamin_aussen', a[0], c[0], -.9, 3.1, a[2], c[2]); a, c = P(-1.04, 0, -.1), P(1.04, 0, -.88); m.K('Kamin_innen', a[0], c[0], F, F+2.5, a[2], c[2]); a, c = P(-.98, 0, -.1), P(.98, 0, -1.02); m.K('Kamin_Vorplatte', a[0], c[0], F-.1, F+.045, a[2], c[2]); m.ziele['Kaminplatz'] = P(0, 0, -1.55)
def holzstapel(m, x, y, z, n, reihen, l=.42, r=.095, achse=Z, seed=3):
    """wie haus.holzstapel, auf LOD2 halb so viele, doppelt so dicke Scheite"""
    if m.lod == 2 and n >= 4: k = max(1, round(reihen/2)); r2 = (r*2+(reihen-1)*r*1.74)/(2+(k-1)*1.74); n, reihen, r = max(2, round(n*r/r2)), k, r2
    q = random.Random(seed); U = X if achse == Z else Z
    for j in range(reihen):
        for i in range(n-j % 2):
            c = add((x, y+r+j*r*1.74, z), mul(U, (i-(n-1-j % 2)/2)*2*r*.99)); e = q.uniform(-.03, .03); a, b = add(c, mul(achse, -l/2+e)), add(c, mul(achse, l/2+e)); stamm(m, a, b, r, ('Wood', 'Holz2', 'WoodDark')[q.randrange(3)])
# ---------------------------------------------------------------- Umformen und Ausgeben
def dreh90(m):
    """ganzes Modell so drehen, dass die Wand 'l' nach vorn (-Z) zeigt. Knoten drehen als Ganzes, ihre lokalen Netze bleiben."""
    f = lambda p: (-p[2], p[1], p[0]); q0 = quat(Y, -math.pi/2); I = (0, 0, 0, 1)
    for M in (m, m.f):
        top = {k for k, n in M.nodes.items() if n['parent'] == R0}; n = M.nodes[R0]; n['prims'] = {a: [(f(p), f(q)) for p, q in v] for a, v in n['prims'].items()}
        for k in top: M.nodes[k]['at'] = f(M.nodes[k]['at']); M.rot[k] = qmul(q0, M.rot.get(k, I))
        M.anim = [(c, k, p, t, [f(v) if p == 'translation' else qmul(q0, v) if p == 'rotation' else v for v in w]) if k in top else (c, k, p, t, w) for c, k, p, t, w in M.anim]
    m.kasten = {k: [-b[5], -b[4], b[2], b[3], b[0], b[1]] for k, b in m.kasten.items()}; m.rund = {k: [-v[1], v[0], *v[2:]] for k, v in m.rund.items()}; m.ziele = {k: f(v) for k, v in m.ziele.items()}
    for k, t in m.tueren.items():
        t['gelenk'] = list(f(t['gelenk'])); t['geschlossen'] -= 90; t['offen'] -= 90; m.extras[k].update(winkel_geschlossen=t['geschlossen'], winkel_offen=t['offen'])
    return m
def anfuegen(m, o, vor):
    """zweites Modell o (gleiche Stufe) mit Namenspraefix einfuegen"""
    nm = lambda k: k if k == R0 else next((a+vor+k[len(a):] for a in ('Frost_', 'Eiszapfen_', 'Licht_') if k.startswith(a)), vor+k)          # Ankerart bleibt vorn, das Spiel sucht danach
    for M, Q_ in ((m, o), (m.f, o.f)):
        for k in Q_.order:
            n = Q_.nodes[k]
            if k == R0:
                for a, v in n['prims'].items(): M.nodes[R0]['prims'].setdefault(a, []).extend(v)
                continue
            M.nodes[nm(k)] = dict(parent=nm(n['parent']) if n['parent'] else None, at=n['at'], prims=n['prims']); M.order.append(nm(k))
        M.rot.update({nm(k): v for k, v in Q_.rot.items()}); M.scl.update({nm(k): v for k, v in Q_.scl.items()}); M.anim += [(c, nm(n), *r) for c, n, *r in Q_.anim]
    m.extras.update({nm(k): v for k, v in o.extras.items()}); m.zapf.update({nm(k): v for k, v in o.zapf.items()}); m.sc.update({nm(k): v for k, v in o.sc.items()}); m.tueren.update({nm(k): v for k, v in o.tueren.items()}); m.ziele.update({nm(k): v for k, v in o.ziele.items()})
    for k, v in o.kasten.items(): m.K(vor+k, *v)
    for k, v in o.rund.items(): m.Z(vor+k, *v)
def nachbereiten(p, extras, skala, formen=None):
    """GLB flach machen (Netz sitzt am benannten Knoten), extras setzen, Eiszapfen auf drei gemeinsame Netze verweisen lassen"""
    D, B = cozykit.load(p); N = D['nodes']; weg = set(); ix = {n['name']: i for i, n in enumerate(N)}
    for i, n in enumerate(N):
        for c in list(n.get('children', [])):
            if N[c]['name'] == 'Art / '+n['name'] and 'mesh' not in n: n['mesh'] = N[c]['mesh']; n['children'].remove(c); weg.add(c); D['meshes'][n['mesh']]['name'] = n['name']
    for k, g in (formen or {}).items(): N[ix[k]]['mesh'] = N[ix[f'Zapfenform_{g}']]['mesh']; N[ix[k]]['scale'] = skala[k]
    if formen is not None: weg |= {ix[f'Zapfenform_{g}'] for g in range(3)}
    for k, e in extras.items():
        if e and k in ix: N[ix[k]]['extras'] = e
    neu = {}; [neu.setdefault(i, len(neu)) for i in range(len(N)) if i not in weg]
    for n in N:
        if 'children' in n: n['children'] = [neu[c] for c in n['children'] if c in neu]
        if not n.get('children', 1): del n['children']
    D['nodes'] = [n for i, n in enumerate(N) if i in neu]; D['scenes'][0]['nodes'] = [neu[i] for i in D['scenes'][0]['nodes']]
    for a in D.get('animations', []):
        for c in a['channels']: c['target']['node'] = neu[c['target']['node']]
    # unbenutzte Netze (Formen ohne Zapfen) entfernen
    be = sorted({n['mesh'] for n in D['nodes'] if 'mesh' in n}); mm = {a: i for i, a in enumerate(be)}; D['meshes'] = [D['meshes'][a] for a in be]
    for n in D['nodes']:
        if 'mesh' in n: n['mesh'] = mm[n['mesh']]
    D['asset']['generator'] = 'lunar-cleaner art/claude-cozy/villages'; j = json.dumps(D, separators=(',', ':'), ensure_ascii=False).encode(); j += b' '*(-len(j) % 4); b = bytes(B[:D['buffers'][0]['byteLength']]); open(p, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(b))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(b), b'BIN\0')+b)
import struct
def ausgeben(bau, ordner, name, lod):
    """Grundmodell und Frostmodell einer Stufe schreiben und texturieren"""
    from auflegen import auflegen; from anwenden import regel_bau
    m = bau(lod); z = os.path.join(HIER, ordner); os.makedirs(z, exist_ok=True); regel = regel_bau('base'); ex = {k: v for k, v in m.extras.items() if v}; r = {}
    if m.zapf: zapfenformen(m.f)
    ex[R0] = dict(ticket='E246', modell=name, einheit='m', vorne='-Z', bodenhoehe_y=0., **m.masse)
    for M, p in ((m, f'{name}_lod{lod}.glb'), (m.f, f'{name}_frost_lod{lod}.glb')):
        if M is m.f and len(m.f.order) < 2: continue
        q = os.path.join(z, p); export(M, q); s = auflegen(q, q, regel, '../../texturen', samen=name); nachbereiten(q, ex, m.sc, {k: v[2] for k, v in m.zapf.items()} if M is m.f and m.zapf else None); r[p] = s['streckung']
    return m, r
