"""Baukasten fuer die sieben Fundstuecke. Meter, +Y oben, -Z vorn, einzige Wurzel 'Ground' = Bodenmitte (Identitaet), tiefster Punkt y = 0.
Alles unter dem Knoten 'Untergrund' ist Gestein oder Erde und fehlt in der Aufsicht-Maske, wie bei den bisherigen Modellen."""
import json, math, os, random, struct, sys
HIER = os.path.dirname(os.path.abspath(__file__)); CO = os.path.dirname(HIER); sys.path[:0] = [os.path.join(CO, 'infrastructure'), os.path.join(CO, 'texturen')]
import cozykit
from cozykit import *
from cozykit import _n
# Huelle je Familie: (Radius, Hoehe) aus src/models/discoveries.rs und assets/balancing.toml; darf nie ueberschritten werden
HUELLE = dict(fossil=(.90, .35), dinosaur=(1.85, .95), giant_creature=(2.15, 1.35), treasure=(.70, .70), wreck=(1.80, 1.30), research_station=(1.60, 1.55), alien_technology=(.90, 1.30))
MATS.update({'Knochen': ('EFE2C6', .0, .62), 'KnochenTief': ('CDB287', .0, .7), 'Sediment': ('A08061', .0, .9), 'SedimentHell': ('C4A680', .0, .9), 'Haut': ('6F86C4', .0, .55), 'HautTief': ('566BA8', .0, .55), 'Bauch': ('F3E3CD', .0, .6), 'Kieme': ('EE8F73', .0, .5), 'Wange': ('F0A58C', .0, .6),
 'Gold': ('FFC24A', .35, .3), 'Rubin': ('D8344A', .0, .12), 'Saphir': ('3A78D6', .0, .12), 'Perle': ('F7EFE6', .0, .22), 'Glyphe': ('6FE0CF', .0, .3, dict(glow=.9)), 'Kern': ('49CDB0', .0, .14, dict(glow=.22)), 'Nadel': ('4C8A5C', .0, .8), 'Russ': ('33343B', .0, .9)})
FEST = dict(Knochen='putz', KnochenTief='putz', Sediment='stein', SedimentHell='stein', Russ='metall', Nadel='moos')
GLATT = {'Gold', 'Brass', 'Copper', 'Haut', 'HautTief', 'Bauch', 'Kieme', 'Wange', 'Rubin', 'Saphir', 'Perle', 'Glyphe', 'Kern', 'Crystal'}
def regel(name):
    from anwenden import regel_bau
    if name in GLATT: return None
    return FEST.get(name) or ('email' if name in ('Paint', 'Mustard', 'Cream', 'Shade', 'Accent', 'Tank', 'TankDeep') else regel_bau('base')(name))
class Fund(Cozy):
    def __init__(self, lod): super().__init__(lod); self.node('Ground'); self.node('Untergrund', 'Ground'); self.use('Ground')
def mix(a, b, t): return add(mul(a, 1-t), mul(b, t))
def weich(K, t):
    """Catmull-Rom ueber Tupel beliebiger Laenge, t in 0..1"""
    x = min(max(t, 0), 1)*(len(K)-1); i = min(int(x), len(K)-2); f = x-i; a, b, c, d = K[max(0, i-1)], K[i], K[i+1], K[min(len(K)-1, i+2)]
    return tuple(.5*(2*q+(r-p)*f+(2*p-5*q+4*r-z)*f*f+(3*q-p-3*r+z)*f**3) for p, q, r, z in zip(a, b, c, d))
class Schlauch:
    """Weiche Haut entlang einer Kurve. K = [(x,y,z, halbe Breite, halbe Hoehe)], hoch = Richtung der Hoehe. punkt(t, winkel) liefert Ort und Normale (0 = oben, +90 = rechts)."""
    def __init__(self, K, hoch=Y, e=2., boden=None): self.K, self.hoch, self.e, self.boden = K, hoch, e, boden
    def rahmen(self, t):
        p = weich(self.K, t); a, b = weich(self.K, max(0, t-.004))[:3], weich(self.K, min(1, t+.004))[:3]; T = norm(sub(b, a)); S = norm(cross(T, self.hoch)); return p[:3], S, cross(S, T), T, max(p[3], .002), max(p[4], .002)
    def ort(self, t, w, r=1.):
        """t in 0..1 auf der Haut, t in -1..0 auf der runden Kappe am Anfang (-1 = Spitze)"""
        if t < 0:
            c, S, H, T, a, b = self.rahmen(0); v = -t*math.pi/2*.97; p = add(add(c, mul(sub(self.ort(0, w, r), c), math.cos(v))), mul(T, -min(a, b)*.8*math.sin(v))); return p if self.boden is None or p[1] > self.boden else (p[0], self.boden, p[2])
        c, S, H, T, a, b = self.rahmen(t); q = lambda v: math.copysign(abs(v)**(2/self.e), v); p = add(c, add(mul(S, q(math.sin(w))*a*r), mul(H, q(math.cos(w))*b*r))); return p if self.boden is None or p[1] > self.boden else (p[0], self.boden, p[2])
    def punkt(self, t, grad, r=1.):
        w = math.radians(grad); h = .01; p = self.ort(t, w, r); n = cross(sub(self.ort(t, w+h), self.ort(t, w-h)), sub(self.ort(min(1, t+h), w), self.ort(max(-1, t-h), w))); n = norm(n); return p, n if dot(n, sub(p, self.rahmen(max(t, 0))[0])) > 0 else mul(n, -1)
    def bauen(self, m, mat, n=28, stufen=40, rund=(True, True), relief=None, crease=75):
        n = _n(n, 8 if m.lod < 2 else 5); s = _n(stufen, 6 if m.lod < 2 else 3); R = []; ts = [k/s for k in range(s+1)]
        for k, t in enumerate(ts): R.append([self.ort(t, 2*math.pi*i/n, relief(t, 2*math.pi*i/n) if relief else 1.) for i in range(n)])
        for e, an in ((0, rund[0]), (1, rund[1])):
            if not an: continue
            c, S, H, T, a, b = self.rahmen(e); g = min(a, b)*.8; X_ = []; st = max(2, _n(5, 2)) if m.lod < 2 or a > .05 else 1
            for j in range(1, st+1):
                w = math.pi/2*j/st*.97; X_.append([add(add(c, mul(sub(p, c), math.cos(w))), mul(T, (g if e else -g)*math.sin(w))) for p in R[-1 if e else 0]])
            if self.boden is not None: X_ = [[(p[0], max(p[1], self.boden), p[2]) for p in r] for r in X_]
            R = R+X_ if e else X_[::-1]+R
            if not e: self.vor = len(X_)
        v = getattr(self, 'vor', 0) if rund[0] else 0; f = (lambda k, i: mat(min(max((k-v+.5)/s, 0), 1), (i+.5)/n*360)) if callable(mat) else mat; m.loft(f, R, crease); return self
def ell(m, mat, c, r, U=X, V=Y, n=20, rings=10, boden=None, amp=0, seed=0, stumpf=.99):
    """Ellipsoid im Rahmen U/V, auf Wunsch unregelmaessig (Stein, Moos) und unten abgeflacht"""
    W = cross(U, V); n, k = _n(n, 7), _n(rings, 4); z = random.Random(seed); wl = [(norm((z.uniform(-1, 1), z.uniform(-1, 1), z.uniform(-1, 1))), z.uniform(1.6, 4.2), z.uniform(0, 6.3)) for _ in range(5)] if amp else []; R = []
    for i in range(k+1):
        b = (-math.pi/2+math.pi*i/k)*stumpf; g = []
        for j in range(n):
            a = 2*math.pi*j/n; d = (math.cos(b)*math.cos(a), math.sin(b), math.cos(b)*math.sin(a)); q = 1+amp*sum(math.sin(f*dot(d, w)+o) for w, f, o in wl)/2.2; p = add(c, add(add(mul(U, d[0]*r[0]*q), mul(V, d[1]*r[1]*q)), mul(W, d[2]*r[2]*q))); g.append(p if boden is None or p[1] > boden else (p[0], boden, p[2]))
        R.append(g)
    m.loft(mat, R, 80 if not amp or amp < .12 else 45)
def moos(m, c, r, seed, N=Y, mat='Moos', h=.35):
    U = norm(cross(N, X if abs(N[0]) < .8 else Z)); ell(m, mat, c, (r, r*h, r*.8), U, N, 14, 8, None, .10, seed)
def umriss(seed, n, rx, rz, un=.12, cx=0, cz=0):
    z = random.Random(seed); return [(cx+rx*math.cos(a)*q, cz+rz*math.sin(a)*q) for k in range(n) for a, q in [((k+z.uniform(-.22, .22))*2*math.pi/n, 1-z.uniform(0, un))]]
def platte(m, mat, P, y0, y1, r=.03, fase=.02): m.extr(mat, fillet(P, r, 3), y0, y1, (0, 0, 0), X, Z, Y, bevel=fase, seg=2, crease=30)
def kristall(m, mat, c, A, r, h, n=6):
    """sechskantiger Kristall mit Spitze, flach schattiert"""
    U = norm(cross(A, X if abs(A[0]) < .8 else Z)); V = cross(A, U); K = lambda s, o: [add(add(c, mul(A, o)), add(mul(U, s*math.cos(2*math.pi*i/n)), mul(V, s*math.sin(2*math.pi*i/n)))) for i in range(n)]
    m.loft(mat, [K(r*.82, -h*.12), K(r, h*.58), K(r*.12, h)], 10)
def stein(m, mat, c, r, A=Y, n=8):
    """geschliffener Edelstein"""
    U = norm(cross(A, X if abs(A[0]) < .8 else Z)); V = cross(A, U); K = lambda s, o: [add(add(c, mul(A, o*r)), add(mul(U, r*s*math.cos(2*math.pi*(i+.5)/n)), mul(V, r*s*math.sin(2*math.pi*(i+.5)/n)))) for i in range(n)]
    m.loft(mat, [K(.05, -.85), K(1., 0), K(.95, .16), K(.55, .48)], 8)
def knochen(m, a, b, r, k=1.45, mat='Knochen'):
    """Roehrenknochen mit verdickten Gelenkkoepfen"""
    T = norm(sub(b, a)); S = norm(cross(T, Y if abs(T[1]) < .9 else X)); l = math.dist(a, b); f = lambda t: r*(1+(k-1)*(math.exp(-(t/.12)**2)+math.exp(-((1-t)/.12)**2)))
    Schlauch([(*mix(a, b, t), f(t), f(t)) for t in [q/10 for q in range(11)]], Y if abs(T[1]) < .9 else X).bauen(m, mat, 14, 12)
    if m.lod == 0:
        for p in (a, b): [m.ball(mat, add(p, mul(S, s*r*.62)), r*1.02, 12, 8) for s in (-1, 1)]
def blume(m, c, N, r, mat='Mustard', mitte='Cream'):
    if m.lod > 1: return
    U = norm(cross(N, X if abs(N[0]) < .8 else Z)); V = cross(N, U)
    for k in range(5): d = add(mul(U, math.cos(k*1.2566)), mul(V, math.sin(k*1.2566))); ell(m, mat, add(c, mul(d, r*.62)), (r*.46, r*.16, r*.34), d, N, 8, 4)
    m.tube('Nadel', [add(c, mul(N, -1.6*r)), c], r*.12, 6); ell(m, mitte, add(c, mul(N, r*.12)), (r*.3, r*.24, r*.3), U, N, 8, 5)
def ausgeben(bau, name, lod):
    from auflegen import auflegen
    m = bau(lod); p = os.path.join(HIER, f'{name}_lod{lod}.glb'); export(m, p, gen='art/claude-cozy/discoveries'); s = auflegen(p, p, regel, '../texturen', samen=name); return m, s
