"""Drei grosse Basaltformationen und zwei Vulkanobjekte. python -B felsen.py [filter ...] [--lod N]
Formationen: Wurzel 'Ground', Fuss 0,5 m im Boden, schneefreies Modell plus deckungsgleiche Frostfassung, Kollisionskoerper in daten/. Vulkanobjekte: Wurzel 'GroundAnchor' mit Quelle 'EnvironmentSource' wie im Spiel."""
import concurrent.futures as cf, os, sys
HIER = os.path.dirname(os.path.abspath(__file__)); CO = os.path.dirname(HIER); sys.path[:0] = [os.path.join(CO, k) for k in ('villages', 'discoveries', 'texturen', 'infrastructure')]
import dorfkit, fundkit
from dorfkit import *
from fundkit import ell, moos, kristall, blume, umriss, platte, Schlauch, regel, _n, weich
HIER = os.path.dirname(os.path.abspath(__file__)); tau = 2*math.pi; dorfkit.R0 = 'Ground'
MATS.update({'Saeule': ('5C5F6E', .0, .86), 'SaeuleHell': ('757A88', .0, .88), 'SaeuleWarm': ('6E6570', .0, .88), 'Schwefel': ('E3B94A', .0, .85), 'Kruste': ('3B3740', .0, .9)})
STEIN = ('Saeule', 'SaeuleHell', 'Saeule', 'SaeuleWarm')
def belag(n): return 'stein' if n in STEIN or n in ('Schwefel', 'Kruste') else regel(n)
RS = .55; DX, DZ = RS*math.sqrt(3), RS*1.5
def gitter(x0, x1, z0, z1):
    """Mittelpunkte eines Sechseckgitters mit Ecken nach +-Z"""
    for j in range(math.floor(z0/DZ), math.ceil(z1/DZ)+1):
        for i in range(math.floor(x0/DX)-1, math.ceil(x1/DX)+1):
            x, z = (i+.5*(j % 2))*DX, j*DZ
            if x0 <= x <= x1 and z0 <= z <= z1: yield x, z
def sechs(r, rund=0.): P = [(r*math.sin(tau*i/6), r*math.cos(tau*i/6)) for i in range(6)]; return fillet(P, rund, 3) if rund else P
class Fels(Dorf):
    def __init__(self, lod): super().__init__(lod); self.tops = []; self.flecken = []
    def saeule(self, x, z, h, seed, r=RS, moosig=0., schnee_=True, A=None, fest=True, tief=-.5):
        """stehende Basaltsaeule aus gefasten Trommeln; jede traegt oben Stein, Moos oder Wiese"""
        q = random.Random(seed); t = random.Random(seed+7); f = STEIN[q.randrange(4)]; R = r*.965; O = (x, 0, z); y = [tief]; o = h
        while self.lod < 2 and o-y[-1] > 1.5: y.append(y[-1]+t.uniform(.62, 1.05)+(.45 if len(y) == 1 else 0))
        y.append(o)
        for a, b in zip(y, y[1:]):
            s = R*(1-t.uniform(0, .035)); d = (t.uniform(-.012, .012), t.uniform(-.012, .012)) if b < o else (0, 0); self.extr(f, [(u+d[0], v+d[1]) for u, v in sechs(s if b < o else R)], a, b, O, X, Z, Y, bevel=.055 if self.lod < 2 else 0, seg=2-self.lod, crease=30)
        w = q.random() < moosig
        if w: g = 'Moos' if q.random() < .6 else 'Meadow'; self.extr(g, sechs(R*1.035, .16 if self.lod < 2 else 0), h-.055, h+.075, O, X, Z, Y, bevel=.06 if self.lod < 2 else .03, seg=3, crease=50); self.bis(1) and [ell(self, g, (x+R*.90*math.sin(k), h-.06, z+R*.90*math.cos(k)), (.15, t.uniform(.12, .24), .13), n=10, rings=6) for k in [tau*(t.randrange(6)+.5)/6 for _ in range(3)]]
        self.tops.append((x, z, h+(.075 if w else 0), R, w))
        if schnee_: c = O[0], h+(.07 if w else -.005), O[2]; schneefeld(self, 'Schnee', c, X, Z, Y, sechs(R*(1.0 if w else .97)), q.uniform(.15, .23), seed, r=.21, wulst=.03)
        if fest: self.Z(f'Saeule_{len(self.tops):02d}', x, z, r*.95, tief, h)
        return h
def trommel(m, c, A, r, l, seed, schnee_=False):
    """umgestuerztes Saeulenstueck"""
    q = random.Random(seed); U = norm(cross(A, X if abs(A[0]) < .8 else Z)); V = cross(A, U); n = max(1, round(l/.9)) if m.lod < 2 else 1; f = STEIN[q.randrange(4)]
    for i in range(n): m.extr(f, sechs(r*(1-q.uniform(0, .03)), .08*r/.55 if m.lod == 0 else 0), -l/2+l*i/n, -l/2+l*(i+1)/n, c, U, V, A, bevel=.05*r/.55 if m.lod < 2 else 0, seg=2, crease=30)
def brocken(m, x, z, r, seed, y=0., schnee_=True):
    q = random.Random(seed); ell(m, ('FelsBlau', 'Fels', 'FelsWarm')[q.randrange(3)], (x, y+r*.28, z), (r, r*.72, r*.86), (math.cos(seed), 0, math.sin(seed)), Y, 16, 9, None, .13, seed)
    if r > .28: m.Z(f'Brocken_{seed}', x, z, r*.85, -.3, y+r*.85)
    if schnee_ and r > .28: haube(m, 'Schnee', (x, y+r*.80, z), (r*.66, r*.56), .14, seed)
def gras(m, c, h, seed, mat='Meadow'):
    if m.lod > 1 or c is None: return
    q = random.Random(seed)
    for k in range(7 if m.lod == 0 else 4): a = tau*k/7+q.uniform(-.3, .3); s = h*q.uniform(.7, 1.1); d = (math.cos(a), 0, math.sin(a)); Schlauch([(*add(c, mul(d, .015)), h*.075, h*.03), (*add(c, add(mul(d, s*.20), (0, s*.55, 0))), h*.060, h*.025), (*add(c, add(mul(d, s*.55), (0, s*.92, 0))), h*.012, h*.010)], d).bauen(m, mat, 6, 5)
def farn(m, c, l, seed):
    if m.lod > 1 or c is None: return
    q = random.Random(seed); K = 8 if m.lod == 0 else 4
    for k in range(6 if m.lod == 0 else 5):
        a = tau*k/(6 if m.lod == 0 else 5)+q.uniform(-.25, .25); d = (math.cos(a), 0, math.sin(a)); s = (-d[2], 0, d[0]); g = l*q.uniform(.8, 1.1); P = [add(c, add(mul(d, g*.92*t), (0, g*(1.75*t-1.45*t*t), 0))) for t in [i/K for i in range(K+1)]]; m.tube('Nadel', P, g*.014, 4)
        for i in range(1, K+1):
            for e in (-1, 1): T = norm(sub(P[i], P[i-1])); D = norm(add(add(mul(s, e), mul(T, .55)), (0, -.18, 0))); b = g*.25*math.sin(math.pi*(.16+.80*i/K)); ell(m, 'Nadel', add(P[i], mul(D, b*.85)), (b, g*.014, g*(.058 if K == 8 else .11)), D, norm(cross(T, s)) if cross(T, s)[1] > 0 else norm(cross(s, T)), 6, 4)
def pilz(m, c, h, mat='Paint'):
    if c is None: return
    m.lathe('Cream', [(0, -.04), (h*.16, -.04), (h*.12, h*.8), (0, h*.8)], c, Y, 12, 60); m.lathe(mat, [(0, h*.74), (h*.42, h*.70), (h*.46, h*.80), (h*.34, h*1.05), (h*.12, h*1.18), (0, h*1.2)], c, Y, 18, 70)
    if m.bis(0): [ell(m, 'Cream', add(c, (h*.29*math.cos(a), h*1.075, h*.29*math.sin(a))), (h*.055, h*.03, h*.055), n=8, rings=4) for a in (.4, 1.7, 2.9, 4.1, 5.4)]
def ranke(m, x, y, z, D, l, seed):
    """haengende Ranke an einer Saeulenkante, D = Blickrichtung der Wand"""
    if m.lod > 1: return
    q = random.Random(seed); S = (-D[2], 0, D[0]); P = [add((x, y, z), add(mul(D, .05+.03*math.sin(3*t)), add(mul(S, .05*math.sin(5*t+seed)), (0, -l*t, 0)))) for t in [i/8 for i in range(9)]]; m.tube('Nadel', [add((x, y, z), mul(D, -.12))]+P, .014, 6)
    for i, p in enumerate(P[1:]): e = 1 if i % 2 else -1; ell(m, ('Moos', 'Meadow')[i % 2], add(p, add(mul(S, e*.06), mul(D, .02))), (.085, .055, .022), norm(add(mul(S, e), (0, -.4, 0))), Y, 8, 5)
def kristalle(m, x, z, h, seed, n=5, y=0.):
    q = random.Random(seed)
    for k in range(n): a = tau*k/n+q.uniform(-.3, .3); s = 1. if k == 0 else q.uniform(.40, .72); d = 0 if k == 0 else h*.23; kristall(m, 'Crystal', (x+d*math.cos(a), y-.03, z+d*math.sin(a)), norm((math.cos(a)*(.05 if k == 0 else .38), 1, math.sin(a)*(.05 if k == 0 else .38))), h*.135*s**.7, h*s)
    m.Z(f'Kristall_{seed}', x, z, h*.28, -.2, y+h*.7)
def fleck(m, mat, c, r, w=0., n=18, amp=.08, seed=3): m.flecken.append((c, r, w)); ell(m, mat, c, r, (math.cos(w), 0, math.sin(w)), Y, n, 8, None, amp, seed)
def bodenpolster(m, L): [fleck(m, ('Moos', 'Meadow')[i % 2], (x, -.02, z), (r, r*.22, r*.8), i*2.1, 16, .10, i+3) for i, (x, z, r) in enumerate(L)]
def auf(m, x, z):
    """Pflanzpunkt auf Moosfleck oder Gelaende, leicht eingesenkt"""
    if any(math.hypot(x-t[0], z-t[1]) < t[3]+.10 for t in m.tops): return None                       # stuende in einer Saeule
    H = [0.]
    for (a, b, c), (p, h, q), w in m.flecken: u, v = (x-a)*math.cos(w)+(z-c)*math.sin(w), (z-c)*math.cos(w)-(x-a)*math.sin(w); k = 1-(u/p)**2-(v/q)**2; k > 0 and H.append(b+h*math.sqrt(k))
    return (x, max(H)-.015, z)
# ----------------------------------------------------------------
def twin(lod):
    """Doppelfels: zwei Basalttuerme, dazwischen ein Durchgang unter umgestuerzten Saeulen"""
    m = Fels(lod); q = random.Random(4)
    for cx, cz, H, s in ((-2.42, .05, 5.55, 1), (2.42, .15, 4.55, -1)):
        for x, z in gitter(-4.6, 4.6, -2.6, 2.6):
            d = math.hypot(x-cx, (z-cz)*1.05)
            if d > 1.80 or abs(x) < 1.0 or math.hypot(x, z) > 4.0: continue
            innen = abs(x) < 1.75 and abs(z) < .9; h = 2.75 if innen else H*(1-.17*d) if d < .75 else H*(.80-.30*(d-.75))*(1-.22*q.random()) if d < 1.35 else H*q.uniform(.16, .46); m.saeule(x, z, round(h, 3), int(x*100)*31+int(z*100), moosig=.20 if h > 2.9 else .55, schnee_=not innen)
    for i, (z, y, r, l) in enumerate(((-.42, 3.12, .40, 3.5), (.40, 3.10, .38, 3.35), (-.02, 3.72, .36, 2.9))): trommel(m, (.05*i, y, z), norm((1, .03*(i-1), .05*(1-i))), r, l, 5+i)
    m.K('Bruecke', -1.75, 1.75, 2.75, 4.0, -.82, .78); [ell(m, g, (x, 4.03, -.02+e), (a, .085, .20), n=16, rings=8, amp=.12, seed=int(a*50)) for g, x, a, e in (('Moos', -.55, .50, .03), ('Meadow', .10, .42, -.04), ('Moos', .72, .46, .02))]; schneefeld(m, 'Schnee', (-1.40, 4.02, -.30), X, Z, Y, [(0, 0), (2.8, 0), (2.8, .58), (0, .58)], .17, 3, r=.24)
    for z, s in ((-.80, 1), (.76, 2)): zapfen_reihe(m, (-.95, 3.0, z*.55), (.95, 3.0, z*.55), 3.2, .55, s)
    for x, y, z, D, l, s in ((-.75, 2.92, -.79, (0, 0, -1), 1.1, 1), (.25, 2.92, -.80, (0, 0, -1), .75, 2), (.80, 2.92, -.80, (0, 0, -1), 1.35, 3), (-.35, 2.92, .75, (0, 0, 1), 1.0, 4)): ranke(m, x, y, z, D, l, s)
    [brocken(m, *b) for b in ((-3.70, -1.72, .40, 1), (-3.45, -2.15, .24, 2), (3.75, -1.65, .36, 3), (1.35, -2.10, .30, 4), (3.35, 2.10, .46, 5), (-1.55, 2.15, .33, 6), (-4.05, 1.15, .28, 7))]; trommel(m, (-1.45, .22, -2.35), norm((1, .10, .45)), .34, 1.15, 9); m.Z('Trommel', -1.45, -2.35, .5, -.2, .55)
    kristalle(m, 1.72, -1.55, .95, 3); kristalle(m, -3.0, 1.95, .70, 8); bodenpolster(m, ((-2.5, -2.05, .55), (.55, -1.65, .36), (2.75, -2.05, .48), (.9, 1.75, .5), (-3.6, 1.75, .4), (4.05, .4, .35)))
    [farn(m, auf(m, x, z), l, i) for i, (x, z, l) in enumerate(((-2.55, -2.1, .52), (2.9, -2.1, .48), (.95, 1.8, .5)))]; [pilz(m, auf(m, x, z), h) for x, z, h in ((.42, -1.68, .24), (.66, -1.58, .16), (-3.72, 1.86, .2))]; [gras(m, auf(m, x, z), h, i) for i, (x, z, h) in enumerate(((-2.2, -2.15, .3), (2.45, -2.2, .28), (.7, -1.8, .22), (4.1, .3, .3), (1.2, 1.65, .28)))]
    return m
def ridge(lod):
    """Stufenruecken: Basaltwand, deren vordere Saeulen als Treppe zu einer Aussichtsplattform fuehren"""
    m = Fels(lod); q = random.Random(9); x0 = -4.76
    for x, z in gitter(-5.0, 4.95, -1.8, 2.5):
        i = round((x-x0)/DX*2)/2; st = .32*(i+1); j = round(z/DZ)
        if math.hypot(x, z) > 5.0 or i < -.6: continue
        if j == 0: h = min(st, 3.2)
        elif j == 1: h = 3.2 if x > 2.9 else st+q.uniform(.55, 1.0)+.6*math.exp(-((x-1.0)/1.6)**2)
        elif j == 2: h = 3.2 if 3.2 < x < 4.2 else (st*.8+q.uniform(.1, .7)+1.0*math.exp(-((x-.4)/1.4)**2) if -3.4 < x < 4.2 else 0)
        elif j == -1: h = 3.2 if 3.0 < x < 4.3 else st*q.uniform(.30, .62) if -3.4 < x < 4.6 else 0
        else: h = q.uniform(.25, .8) if q.random() < .45 and -3.6 < x < 3.8 else 0
        if h > .15: m.saeule(x, z, round(min(h, 4.12), 3), int(x*100)*37+int(z*100), moosig=.12 if j == 0 else .42)
    m.ziele['Treppe_unten'], m.ziele['Plattform'] = (-5.3, 0, 0), (3.82, 3.2, 0.)
    [brocken(m, *b) for b in ((-3.55, -1.62, .38, 11), (-2.75, -1.95, .22, 12), (-.75, -2.35, .34, 13), (2.05, -2.25, .42, 14), (4.35, -1.70, .34, 15), (4.55, 1.55, .38, 16), (-3.75, 1.60, .36, 17), (-1.2, 2.55, .32, 18))]; trommel(m, (1.05, .20, -2.55), norm((1, -.08, -.35)), .32, 1.25, 21); m.Z('Trommel', 1.05, -2.55, .5, -.2, .5)
    kristalle(m, -1.75, -1.95, .80, 21); kristalle(m, 3.35, -2.05, .62, 23, 4); bodenpolster(m, ((-4.0, -1.05, .42), (.1, -2.15, .42), (-2.3, 2.25, .5), (2.4, 2.45, .45), (4.75, -1.25, .30))); farn(m, auf(m, .12, -2.2), .5, 1); farn(m, auf(m, 2.4, 2.5), .52, 2); farn(m, auf(m, -4.05, -1.1), .42, 3); [pilz(m, auf(m, x, z), h, 'Mustard') for x, z, h in ((-2.2, -2.3, .2), (-2.42, -2.2, .14))]; [gras(m, auf(m, x, z), h, i) for i, (x, z, h) in enumerate(((.45, -2.1, .28), (-2.6, 2.2, .3), (4.78, -1.25, .28), (-3.7, -1.15, .26)))]
    T = [t for t in m.tops if t[2] > 2.2]; [zapfen_reihe(m, (x-.25, h-.06, z-R*.80), (x+.25, h-.06, z-R*.80), 5, .38, k) for k, (x, z, h, R, w) in enumerate(T) if z > .3 and x < 2.8]
    for k, (x, z, h, R, w) in enumerate(m.tops):
        if w and h > 1.4 and k % 2 == 0: ranke(m, x+.2, h, z-R*.84, (0, 0, -1), min(1.1, h*.4), k)
        if w and h < 3.0 and k % 3 == 0 and abs(z) > .3: gras(m, (x, h-.01, z), .28, k); m.bis(1) and blume(m, (x+.18, h+.12, z-.1), Y, .075)
    return m
def crescent(lod):
    """Sichelfels: Saeulenbogen als Windschutz um einen bemoosten Rastplatz mit grosser Kristallgruppe"""
    m = Fels(lod); q = random.Random(12); c = (0, -.55)
    for x, z in gitter(-4.6, 4.6, -4.0, 3.2):
        dx, dz = x-c[0], z-c[1]; d = math.hypot(dx, dz*1.06); a = abs(math.atan2(dx, dz))                        # 0 = hinten, pi = Oeffnung vorn
        if math.hypot(x, z) > 4.42 or a > 2.36: continue
        g = (1-(a/2.55)**2)
        if 2.75 < d < 3.65: h = .55+2.35*g*q.uniform(.82, 1.0)
        elif 3.65 <= d < 4.35: h = (.30+1.55*g)*q.uniform(.45, 1.)
        elif 2.05 < d <= 2.75 and a < 1.75 and int(x*50+z*31) % 3: h = .44
        else: continue
        m.saeule(x, z, round(h, 3), int(x*100)*41+int(z*100), moosig=.75 if h == .44 else .42)
    fleck(m, 'Moos', (0, -.05, -.5), (1.75, .15, 1.55), 0, 30, .07, 5); fleck(m, 'Meadow', (-.9, .0, -1.75), (.75, .11, .55), .3, 18, .09, 7); fleck(m, 'Meadow', (1.55, -.02, -.35), (.55, .12, .42), 1.1, 16, .09, 8); schnee_ = [(1.55*math.cos(a), 1.3*math.sin(a)) for a in [tau*i/14 for i in range(14)]]; schneefeld(m, 'Schnee', (0, .045, -.5), X, Z, Y, schnee_, .16, 8, r=.5, wulst=.08)
    kristalle(m, .55, .35, 1.55, 31, 7, .02); kristalle(m, -2.35, -2.55, .6, 33, 4); [brocken(m, *b) for b in ((-3.05, -2.75, .36, 31), (3.15, -2.65, .42, 32), (2.55, -3.15, .24, 33), (-1.95, -1.45, .30, 34), (3.75, 1.75, .38, 35), (-3.95, 1.45, .34, 36))]
    trommel(m, (1.25, .24, -1.65), norm((.75, .04, .65)), .30, 1.30, 41); m.Z('Sitzstamm', 1.25, -1.65, .55, -.2, .5); farn(m, auf(m, -1.15, -.05), .58, 5); farn(m, auf(m, 1.75, -.45), .5, 6); farn(m, auf(m, -.95, -1.9), .44, 7); [pilz(m, auf(m, x, z), h) for x, z, h in ((-.55, .55, .30), (-.82, .42, .20), (-.35, .35, .15), (-1.42, -1.95, .16))]; [gras(m, auf(m, x, z), h, i) for i, (x, z, h) in enumerate(((-.5, -1.95, .3), (.2, -1.6, .24), (-1.3, -.75, .28), (1.45, .15, .3), (-3.3, -2.3, .28)))]; [blume(m, add(auf(m, x, z) or (x, -9, z), (0, .10, 0)), Y, .07, ('Mustard', 'Cream')[i % 2], ('Cream', 'Mustard')[i % 2]) for i, (x, z) in enumerate(((-.75, -1.65), (-1.15, -1.6), (.35, -1.15), (-.2, -.7), (1.0, -.7)))]
    T = [t for t in m.tops if t[2] > 1.9]; [zapfen_reihe(m, (x-.25, h-.06, z-R*.80), (x+.25, h-.06, z-R*.80), 5, .36, k) for k, (x, z, h, R, w) in enumerate(T) if math.hypot(x-c[0], z-c[1]) < 3.3 and z > 0]; [ranke(m, x+.15, h, z-R*.84, (0, 0, -1), min(1.2, h*.45), k) for k, (x, z, h, R, w) in enumerate(m.tops) if w and h > 1.6 and z > 0]
    return m
# ---------------------------------------------------------------- Vulkanobjekte, rund einen halben Meter gross
def quellmodell(lod, y): m = Cozy(lod); m.node('GroundAnchor'); m.node('EnvironmentSource', 'GroundAnchor', (0., y, 0.)); m.use('GroundAnchor'); return m
def kiesel(m, x, z, r, seed, oben=9., unten=-.0165, mat=None):
    q = random.Random(seed); ell(m, mat or ('Saeule', 'SaeuleHell', 'SaeuleWarm', 'Kruste')[q.randrange(4)], (x, 0, z), (r, min(r*.62, oben), r*.82), (math.cos(seed*1.7), 0, math.sin(seed*1.7)), Y, 14, 8, unten, .10, seed)
def natural_geothermal_vent(lod):
    """Erdwaermequelle: kleiner Krater aus Basaltsaeulchen mit Schwefelkruste und gluehendem Schlund"""
    m = quellmodell(lod, .045); q = random.Random(3); r = .021; dx, dz = r*math.sqrt(3), r*1.5; m.extr('Kruste', fillet([(x+.012, z*.96) for x, z in umriss(5, 11, .238, .178, .12)], .03, 3), -.022, .008, (0, 0, 0), X, Z, Y, bevel=.006, seg=2, crease=40)
    for j in range(-8, 9):
        for i in range(-12, 13):
            x, z = (i+.5*(j % 2))*dx, j*dz; d = math.hypot(x, z*1.15); vorn = z < 0 and abs(x+.006) < .034
            if d < .070 or d > .190 or vorn: continue
            hinten = .5+.5*z/max(d, .01); h = min(.104, (.056+.044*hinten)*max(0, 1-((d-.086)/.135))**1.25*q.uniform(.86, 1.10)+.010)
            if d > .155 and q.random() < .35: continue
            m.extr(STEIN[q.randrange(4)], sechs(r*.965, .004 if lod == 0 else 0), -.014, h, (x, 0, z), X, Z, Y, bevel=.003 if lod < 2 else 0, seg=2, crease=30)
            if d < .125 and q.random() < .55: g = r*q.uniform(.70, .92); ell(m, 'Schwefel', (x+q.uniform(-.003, .003), h, z), (g, .0065, g*.9), n=14, rings=6, amp=.10, seed=i*31+j)
    m.lathe('Lava', [(0, -.01), (.080, -.01), (.080, .042), (0, .042)], (0, 0, 0), Y, 40, 40); m.lathe('LavaHell', [(0, .036), (.044, .036), (.038, .0455), (0, .0475)], (.004, 0, .006), Y, 28, 70)
    for x, z, s in ((-.044, .030, .0095), (.046, -.012, .0075), (.016, .050, .006)): ell(m, 'LavaHell', (x, .042, z), (s, s*.8, s), n=12, rings=7)
    Schlauch([(-.006, .030, -.045, .030, .0135), (-.006, .034, -.078, .029, .0110), (-.008, .021, -.108, .027, .0105), (-.004, .009, -.136, .031, .0085), (.004, .0065, -.160, .024, .0065)], Y).bauen(m, 'Lava', 18, 20)
    Schlauch([(-.006, .0385, -.040, .012, .0085), (-.006, .0400, -.078, .011, .0080), (-.008, .0275, -.108, .010, .0075), (-.004, .0140, -.134, .011, .0055)], X).bauen(m, 'LavaHell', 14, 16)
    for x, z, s, k in ((.225, .055, .034, 1), (.20, -.10, .025, 2), (-.205, .075, .030, 3), (-.195, -.085, .024, 4), (.062, -.158, .022, 5), (-.04, .160, .027, 6), (.13, .125, .020, 7), (-.066, -.150, .020, 8)): kiesel(m, x, z, s, k, unten=-.0165-k*.0003)
    return m
def natural_exposed_lava_pool(lod):
    """Lavabecken: flache gluehende Pfuetze mit treibenden Krustenschollen im Steinkranz"""
    m = quellmodell(lod, .012); q = random.Random(8); O = lambda a, k=1.: ((.198+.014*math.sin(2*a+.6)+.010*math.sin(3*a))*math.cos(a)*k+.008, (.150+.010*math.sin(3*a+1))*math.sin(a)*k+.012); n = 44
    m.extr('Kruste', [O(tau*i/_n(n, 16), 1.10) for i in range(_n(n, 16))], -.0135, .004, (0, 0, 0), X, Z, Y, bevel=.004, seg=2, crease=50); m.extr('Lava', [O(tau*i/_n(n, 16), .965) for i in range(_n(n, 16))], -.004, .0095, (0, 0, 0), X, Z, Y, bevel=.003, seg=2, crease=50)
    for x, z, a, b, w in ((-.045, .02, .060, .026, .5), (.075, -.025, .050, .022, -.6), (.02, .078, .042, .018, .1)): ell(m, 'LavaHell', (x, .0082, z), (a, .0032, b), (math.cos(w), 0, math.sin(w)), Y, 22, 6)
    for x, z, s, k in ((-.105, -.035, .036, 1), (-.02, -.055, .030, 2), (.055, .035, .033, 3), (.13, .03, .027, 4), (-.10, .062, .028, 5), (.125, -.055, .022, 6), (-.005, .118, .021, 7)): z_ = random.Random(k); m.extr('Kruste', fillet([(x+s*z_.uniform(.80, 1.)*math.cos(a), z+s*.86*z_.uniform(.80, 1.)*math.sin(a)) for a in [tau*(i+z_.uniform(-.2, .2))/6 for i in range(6)]], s*.18, 3), .004, .0145+.0004*k, (0, 0, 0), X, Z, Y, bevel=.003, seg=2, crease=40)
    N = 19
    for i in range(N): a = tau*i/N+q.uniform(-.06, .06); x, z = O(a, 1.03+q.uniform(-.02, .03)); s = q.uniform(.027, .040); kiesel(m, x, z, min(s, .268-math.hypot(x, z)), 20+i, .0185, -.0150-.0004*(i % 5))
    return m
# ----------------------------------------------------------------
FORM = dict(twin=twin, ridge=ridge, crescent=crescent); QUELLE = dict(natural_geothermal_vent=natural_geothermal_vent, natural_exposed_lava_pool=natural_exposed_lava_pool)
GEN = b'lunar-cleaner art/claude-cozy/landmarks'
def umbenennen(p):
    D, B = cozykit.load(p); D['asset']['generator'] = GEN.decode(); j = json.dumps(D, separators=(',', ':'), ensure_ascii=False).encode(); j += b' '*(-len(j) % 4); b = bytes(B[:D['buffers'][0]['byteLength']]); open(p, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(b))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(b), b'BIN\0')+b)
def eins(j):
    from auflegen import auflegen
    k, l = j; T = []
    if k in QUELLE: m = QUELLE[k](l); p = os.path.join(HIER, f'{k}_lod{l}.glb'); export(m, p); auflegen(p, p, belag, '../texturen', .22, samen=k); nachbereiten(p, {}, {}); umbenennen(p); return k, l, m.tris()
    m = FORM[k](l); zapfenformen(m.f) if m.zapf else None; ex = {a: b for a, b in m.extras.items() if b}
    for M, f in ((m, ''), (m.f, '_frost')): p = os.path.join(HIER, f'{k}{f}_lod{l}.glb'); export(M, p); auflegen(p, p, belag, '../texturen', samen=k); nachbereiten(p, ex, m.sc, {a: v[2] for a, v in m.zapf.items()} if f and m.zapf else None); umbenennen(p); T.append(M.tris())
    if l == 0: r = lambda v: round(v, 3) if isinstance(v, float) else [r(x) for x in v] if isinstance(v, (list, tuple)) else {a: r(x) for a, x in v.items()} if isinstance(v, dict) else v; os.makedirs(os.path.join(HIER, 'daten'), exist_ok=True); json.dump(r(dict(kaesten=m.kasten, zylinder=m.rund, ziele=m.ziele)), open(os.path.join(HIER, 'daten', k+'.json'), 'w', encoding='utf-8', newline='\n'), indent=1)
    return k, l, *T, 'Anker', len(ex)
if __name__ == '__main__':
    A = [a for a in sys.argv[1:] if not a.startswith('--') and not a.isdigit()]; L = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else [0, 1, 2]; J = [(k, l) for l in L for k in (*FORM, *QUELLE) if not A or any(a in k for a in A)]; f = 0
    with cf.ProcessPoolExecutor(min(6, len(J))) as ex:
        for j, r in [(j, ex.submit(eins, j)) for j in J]:
            try: print(*r.result(), flush=True)
            except Exception as e: f = 1; print('FEHLER', j, repr(e), str(getattr(e, '__cause__', ''))[-900:], flush=True)
    sys.exit(f)
