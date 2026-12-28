"""Baukasten fuer die Natur: Staemme mit echter Rinde, gewoelbte Blaetter mit Dicke, Nadelzweige, Kronen mit dichtem Kern, geschliffene Steine.
Meter, +Y oben, -Z vorn, Wurzel 'Ground' = Bodenmitte. Darunter 'Holz' (starr) und 'Laub' (fuer Wind)."""
import json, math, os, random, struct, sys
HIER = os.path.dirname(os.path.abspath(__file__)); CO = os.path.dirname(HIER); sys.path[:0] = [os.path.join(CO, k) for k in ('discoveries', 'texturen', 'infrastructure')]
import cozykit
from cozykit import *
from cozykit import _n
from fundkit import mix, weich, umriss
HIER = os.path.dirname(os.path.abspath(__file__)); TAU = 2*math.pi; GOLD = 2.399963
hx = lambda *c: '%02X%02X%02X' % c
FARBE = dict(birke=(214, 213, 196), birke_schatten=(182, 183, 168), birke_marke=(78, 83, 80), kiefer=(124, 88, 70), kiefer_tief=(92, 68, 58), eiche=(112, 96, 78), eiche_tief=(84, 78, 66), weide=(126, 112, 95), weide_tief=(96, 96, 84), tot=(158, 141, 119), tot_tief=(124, 111, 97), schnitt=(213, 178, 122), schnitt_ring=(170, 132, 88),
 b_tief=(78, 111, 101), b_mitte=(105, 143, 122), b_blatt=(134, 164, 137), b_hell=(163, 184, 147), b_gold=(202, 182, 112), w_tief=(112, 155, 150), w_mitte=(142, 182, 174), w_blatt=(171, 201, 187), w_hell=(201, 221, 208), w_gold=(219, 192, 132), e_tief=(71, 108, 93), e_mitte=(98, 143, 113), e_blatt=(130, 161, 126), e_hell=(166, 181, 130), e_gold=(196, 168, 104),
 n_kern=(70, 110, 96), n_tief=(82, 127, 108), n_mitte=(99, 145, 125), n_hell=(120, 166, 144), n_spitze=(146, 188, 154), hoehle=(48, 38, 36), s_tief=(76, 120, 103), s_mitte=(98, 146, 126), s_blatt=(132, 174, 148), s_hell=(163, 189, 150), farn_tief=(82, 135, 124), farn_mitte=(120, 173, 157), farn_hell=(140, 178, 146), zweig=(124, 104, 86), stiel=(88, 121, 106),
 g_tief=(82, 118, 106), g_mitte=(112, 161, 136), g_hell=(179, 200, 150), g_trocken=(190, 158, 112), g_trocken_tief=(150, 112, 86), g_trocken_hell=(220, 200, 142), rohr=(164, 118, 86), rohr_hell=(208, 170, 130),
 p_koralle=(217, 132, 117), p_creme=(237, 210, 155), p_rose=(223, 156, 167), p_flieder=(180, 164, 205), p_elfenbein=(235, 227, 207), pollen=(214, 156, 76), beere=(192, 82, 68), beere_hell=(216, 131, 80),
 su_blatt=(126, 166, 150), su_hell=(182, 205, 168), su_spitze=(214, 172, 142), polster=(122, 155, 112), polster_hell=(157, 181, 138), flechte=(182, 194, 156), flechte_tief=(146, 161, 129), moos=(129, 157, 104), moos_hell=(152, 176, 122), moos_tief=(100, 130, 98),
 hut_pflaume=(184, 157, 187), hut_pflaume_tief=(140, 113, 148), hut_ocker=(220, 167, 107), hut_ocker_tief=(180, 126, 78), hut_petrol=(134, 182, 161), hut_petrol_tief=(92, 141, 125), hut_glut=(153, 204, 142), hut_glut_tief=(109, 164, 110), lamelle=(212, 187, 141), lamelle_tief=(176, 156, 122), pilzstiel=(204, 196, 166), pilzfuss=(196, 174, 134), punkt=(252, 240, 216), koralle_a=(223, 169, 105), koralle_b=(215, 143, 119), koralle_c=(196, 158, 187),
 granit=(136, 150, 147), granit_hell=(170, 181, 170), schiefer=(116, 136, 144), schiefer_hell=(141, 160, 161), gletscher=(132, 155, 157), basalt=(98, 117, 126), basalt_hell=(134, 148, 146), basalt_warm=(142, 126, 114), ader=(214, 200, 168), kiesel_warm=(172, 154, 134))
RAU = dict(p_koralle=.6, beere=.32, beere_hell=.32, su_blatt=.5, su_hell=.5, su_spitze=.5, hut_pflaume=.45, hut_ocker=.45, hut_petrol=.45, hut_glut=.45, birke=.8)
MATS.update({k: (hx(*c), .0, RAU.get(k, .78)) for k, c in FARBE.items()}); [MATS.__setitem__(k, (MATS[k][0], .0, .45, dict(glow=.22))) for k in ('hut_glut', 'hut_glut_tief')]
TEX = dict(birke='rinde_birke', birke_schatten='rinde_birke', kiefer='rinde_kiefer', kiefer_tief='rinde_kiefer', eiche='rinde_eiche', eiche_tief='rinde_eiche', weide='rinde_eiche', weide_tief='rinde_eiche', zweig='rinde_eiche', tot='rinde_eiche', tot_tief='rinde_eiche', schnitt='hirnholz', moos='moos', moos_hell='moos', moos_tief='moos', polster='moos', polster_hell='moos', **{k: 'stein' for k in FARBE if k.startswith(('granit', 'schiefer', 'gletscher', 'basalt', 'kiesel', 'ader'))})
belag = TEX.get
class Natur(Cozy):
    def __init__(self, lod): super().__init__(lod); self.node('Ground'); self.node('Holz', 'Ground'); self.node('Laub', 'Ground'); self.use('Holz'); self.parts.append(('Holz', '', []))
    def holz(self): self.use('Holz')
    def laub(self): self.use('Laub')
    def roh(self, mat, T):
        """fertige Dreiecke [(p, n)*3] mit richtigem Umlauf uebernehmen"""
        L = self.nodes[self.cur]['prims'].setdefault(mat, [])
        for a, b, c in T:
            g = cross(sub(b[0], a[0]), sub(c[0], a[0]))
            if dot(g, g) > 1e-17: L += (a, b, c)
    def stufe(self, a, b, c): return (a, b, c)[self.lod]
def schwer(P): return tuple(sum(p[k] for p in P)/len(P) for k in range(3))
def haut(m, mat, R, zu=True, vn=None, w=0., kappen=(False, False)):
    """Haut ueber Ringe mit weichen Normalen. Umlauf: Ringe gegen den Uhrzeigersinn um die Laufrichtung. vn: Richtung, zu der die Normalen um w gezogen werden. mat: Name oder f(ring, segment)"""
    s, n = len(R), len(R[0]); A = {}
    for i in range(s-1):
        for j in range(n if zu else n-1): k = (j+1) % n; f = cross(sub(R[i+1][k], R[i][j]), sub(R[i+1][j], R[i][k])); [A.__setitem__(q, add(A.get(q, (0, 0, 0)), f)) for q in ((i, j), (i, k), (i+1, j), (i+1, k))]
    for i in (0, s-1):                                                                        # zusammenfallende Endringe teilen eine Normale
        if math.dist(R[i][0], R[i][n//2]) < 1e-7: t = (0, 0, 0); t = [t := add(t, A[i, j]) for j in range(n)][-1]; [A.__setitem__((i, j), t) for j in range(n)]
    N = {q: norm(a) for q, a in A.items()}
    if vn: N = {q: norm(add(mul(a, 1-w), mul(vn, w))) for q, a in N.items()}
    M = mat if callable(mat) else (lambda i, j: mat); G = {}
    for i in range(s-1):
        for j in range(n if zu else n-1): k = (j+1) % n; a, b, c, d = ((R[x][y], N[x, y]) for x, y in ((i, j), (i, k), (i+1, k), (i+1, j))); G.setdefault(M(i, j), []).extend(((a, b, c), (a, c, d)))
    for i, e in ((0, kappen[0]), (s-1, kappen[1])):
        if not e: continue
        c = schwer(R[i]); t = norm(sub(c, schwer(R[1 if i == 0 else s-2])))
        for j in range(n): a, b = R[i][j], R[i][(j+1) % n]; G.setdefault(e if isinstance(e, str) else M(max(0, i-1), j), []).append(((c, t), (b, t), (a, t)) if i == 0 else ((c, t), (a, t), (b, t)))
    for k, T in G.items(): m.roh(k, T)
def quer(d): u = norm(cross(d, Y if abs(d[1]) < .9 else X)); return u, cross(d, u)
class Ast:
    """Stamm oder Ast entlang einer weichen Kurve K, Radius rf(t), Relief rel(t, w, y) als Faktor"""
    def __init__(self, K, rf, rel=None, fuss=False): self.K, self.rf, self.rel, self.fuss = K, rf, rel, fuss; self.L = sum(math.dist(a, b) for a, b in zip(K, K[1:])); self._rahmen()
    def _rahmen(self):
        self.S = 48; P = [weich(self.K, i/self.S)[:3] for i in range(self.S+1)]; T = [norm(sub(P[min(i+1, self.S)], P[max(i-1, 0)])) for i in range(self.S+1)]; T[0] = Y if self.fuss else T[0]; u = quer(T[0])[0] if not self.fuss else X; self.F = []
        for t in T: u = norm(sub(u, mul(t, dot(u, t)))); self.F.append((t, u, cross(t, u)))
    def mitte(self, t): return weich(self.K, t)[:3]
    def rahmen(self, t): x = min(max(t, 0), 1)*self.S; i = min(int(x), self.S-1); f = x-i; return tuple(norm(mix(a, b, f)) for a, b in zip(self.F[i], self.F[i+1]))
    def ort(self, t, w, auf=0.):
        c = self.mitte(t); T, u, v = self.rahmen(t); r = self.rf(t)*(self.rel(t, w, c[1]) if self.rel else 1.)+auf; return add(c, add(mul(u, r*math.cos(w)), mul(v, r*math.sin(w))))
    def normale(self, t, w): T, u, v = self.rahmen(t); return add(mul(u, math.cos(w)), mul(v, math.sin(w)))
    def bauen(self, m, mat, n, s, ende='rund', schnitt='schnitt', ts=None, anfang=False):
        ts = ts or [i/s for i in range(s+1)]; R = [[self.ort(t, TAU*j/n) for j in range(n)] for t in ts]; k = len(ts)-1
        if ende == 'spitz': R.append([self.mitte(1)]*n)
        elif ende == 'rund':
            c = self.mitte(1); T = self.rahmen(1)[0]; r = self.rf(1); R += [[add(add(c, mul(sub(p, c), a)), mul(T, r*b)) for p in R[k]] for a, b in (((.72, .5), (.0, .75)) if m.lod < 2 else ((.0, .5),))]
        haut(m, mat, R, kappen=(anfang, schnitt if ende == 'schnitt' else False)); return self
# ---------------------------------------------------------------- Rinde
def zacke(x): x = x-math.floor(x); return min(x, 1-x)*2                                        # 0 in der Furche, 1 auf dem Ruecken
def rinde_platten(spalten, reihen, tief, seed):
    """versetzte dicke Rindenplatten mit Furchen dazwischen"""
    q = random.Random(seed); o = [q.random() for _ in range(spalten)]; g = [q.uniform(.8, 1.25) for _ in range(spalten)]; f = q.uniform(0, 6)
    def rel(t, w, y=0): x = (w/TAU*spalten+.35*math.sin(t*7+f)*(.5+t)) % spalten; k = int(x) % spalten; a = zacke(x); b = zacke(t*reihen*g[k]+o[k]); return 1+tief*(min(1, a*2.6)*min(1, b*4.5+.15)-.55)
    return rel
def rinde_rippen(rippen, tief, seed):
    """laengs verlaufende, sich windende Rippen"""
    q = random.Random(seed); f = [q.uniform(0, 6) for _ in range(4)]
    def rel(t, w, y=0): x = w/TAU*rippen+.55*math.sin(t*9+f[0])+.35*math.sin(t*17+2*w+f[1]); return 1+tief*(min(1, zacke(x)*1.9)**.8-.6)+tief*.35*math.sin(3*w+t*11+f[2])
    return rel
def wurzelfuss(rel, wurzeln, hoehe, breit, seed):
    """Stammfuss laeuft in Wurzeln aus"""
    q = random.Random(seed); o = q.uniform(0, 6)
    def r(t, w, y=0): e = math.exp(-max(y, 0)/hoehe); return (rel(t, w, y) if rel else 1.)*(1+breit*e*(.35+.65*(.5+.5*math.cos(wurzeln*w+o))**1.4))
    r.o = o; return r
def wurzeln(m, st, anz, r, l, mat, seed, rel=None):
    q = random.Random(seed); o = getattr(st.rel, 'o', 0)
    for k in range(anz):
        w = (TAU*k-o)/anz; d = st.normale(0, w); s = (-d[2], 0, d[0]); a, b = q.uniform(-.25, .25), l*q.uniform(.8, 1.15); K = [add(st.mitte(0), add(mul(d, r*x), add(mul(s, a*y_), (0, y, 0)))) for x, y_, y in ((.35, 0, r*1.10), (1.05, 0, r*.62), (1.05+b/r*.45, b*.5, r*.22), (1.05+b/r, b, -r*.35))]
        Ast(K, lambda t, r=r: r*(.52*(1-t)+.14), rel).bauen(m, mat, m.stufe(14, 8, 5), m.stufe(12, 5, 3))
def astloch(m, st, t, w, r, mat, tief):
    """Astloch mit Wulst und dunkler Hoehle"""
    if m.lod > 1: return
    p = st.ort(t, w); N = st.normale(t, w); T = st.rahmen(t)[0]; S = cross(T, N); n = m.stufe(18, 9, 6); ring = lambda k, h: [add(add(p, mul(N, h*r)), add(mul(S, r*k*.82*math.cos(TAU*j/n)), mul(T, r*k*1.15*math.sin(TAU*j/n)))) for j in range(n)]
    haut(m, mat, [ring(*x)[::1] for x in ((1.55, -.35), (1.35, .22), (1.05, .34), (.80, .20), (.70, .10))]); haut(m, tief, [ring(.74, .12), ring(.40, .10), ring(0, .09)])
def aststumpf(m, st, t, w, r, l, mat, seed, rauf=.5):
    """abgebrochener Aststummel mit heller Schnittflaeche"""
    if m.lod > 1: return
    p = st.ort(t, w, -r*.8); d = norm(add(st.normale(t, w), mul(st.rahmen(t)[0], rauf))); Ast([p, add(p, mul(d, l*.5)), add(p, mul(d, l+r*.8))], lambda x: r*(1.25-.45*min(1, x*1.6)), rinde_rippen(6, .10, seed)).bauen(m, mat, m.stufe(12, 7, 5), m.stufe(5, 2, 1), 'schnitt')
def lentizellen(m, st, anz, seed, t0=.06, t1=.95, mat='birke_marke'):
    """dunkle quer liegende Rindenmale der Birke, leicht erhaben"""
    if m.lod > 1: return
    q = random.Random(seed)
    for i in range(anz):
        t = t0+(t1-t0)*(i+q.random())/anz; w0 = q.uniform(0, TAU); b = q.uniform(.22, .75) if q.random() < .7 else q.uniform(.8, 1.3); h = st.rf(t)*q.uniform(.05, .12)/st.L; k = m.stufe(6, 3, 2); P = []
        for j in range(k+1): x = j/k; w = w0+b*(x-.5); e = h*math.sin(math.pi*min(max(x, .06), .94))**.6; a = .0035 if j in (0, k) else .012; P.append((st.ort(t-e, w, -.004), st.ort(t, w, st.rf(t)*.045 if 0 < j < k else 0), st.ort(t+e, w, -.004)))
        haut(m, mat, [list(z) for z in zip(*P)], zu=False)
# ---------------------------------------------------------------- Laub
FORMEN = dict(birke=((0, .26), (.22, .84), (.50, 1.), (.82, .58), (1, 0)), eiche=((0, .28), (.28, .95), (.46, .78), (.72, 1.), (1, 0)), weide=((0, .26), (.26, .84), (.56, 1.), (.85, .52), (1, 0)), rund=((0, .28), (.14, .74), (.36, .98), (.62, .97), (.87, .62), (1, 0)), laub=((0, .30), (.24, .90), (.55, 1.), (.86, .66), (1, 0)), bluete=((0, .30), (.35, .76), (.68, 1.), (.92, .70), (1, 0)))
def kissen(m, c, S, N, h, e, ab, rippe=0.):
    """praller Querschnitt: Kanten, gewoelbte Oberseite, runder Bauch"""
    P = lambda x, y: add(c, add(mul(S, x*h), mul(N, y)))
    if m.lod == 0 and rippe: return [P(-1, -ab), P(-.52, e*.92-ab*.35), P(0, e*(1-rippe)), P(.52, e*.92-ab*.35), P(1, -ab), P(0, -e*.95-ab*.4)]       # Mittelfurche zwischen zwei Woelbungen
    return [P(-1, -ab), P(-.56, e*.84-ab*.35), P(.56, e*.84-ab*.35), P(1, -ab), P(0, -e*.95-ab*.4)] if m.lod == 0 else [P(-1, -ab), P(0, e), P(1, -ab), P(0, -e*.95-ab*.4)] if m.lod == 1 else [P(-1, -ab-e*.3), P(0, e), P(1, -ab-e*.3)]
def blatt(m, mat, o, d, N, l, b, form='birke', dick=.17, biegung=.25, falz=.12, vn=None, w=.35, rund=0., fein=True, innen=None):
    """pralles gewoelbtes Blatt. d Laengsrichtung, N Oberseite, l Laenge, b Breite, dick = halbe Dicke / Breite"""
    d = norm(d); S = norm(cross(d, N)); N = cross(S, d); F = FORMEN[form]
    if m.lod == 1: F = ((0, .34), (.45, 1.), (.84, .56), (1, 0)) if form != 'eiche' else ((0, .3), (.32, .90), (.70, 1.), (1, 0))
    elif m.lod == 2: F = ((0, .30), (.52, 1.), (1, 0))
    haut(m, mat, ([kissen(m, innen, S, N, b*.05, b*.03, 0)] if innen and m.lod < 2 else [])+[kissen(m, add(o, add(mul(d, l*t), mul(N, -biegung*l*t*t+rund*l*math.sin(math.pi*t)))), S, N, b*.5*k, b*dick*(k**.5 if t else k), falz*b*.5*k, .42 if fein else 0) for t, k in F], vn=vn, w=w if vn else 0)
def kugel(i, n): y = 1-2*(i+.5)/n; r = math.sqrt(max(0, 1-y*y)); return (r*math.cos(i*GOLD), y, r*math.sin(i*GOLD))
def kern(m, mat, c, r, seed, amp=.10, n=22, k=12, oben=None):
    """dichter Kern, damit man nicht durch die Krone sieht; oben = Farbe der oberen Haelfte"""
    n, k = m.stufe(n, min(n, 12), min(n, 7)), m.stufe(k, min(k, 7), min(k, 4)); z = random.Random(seed); W = [(kugel(z.randrange(40), 40), z.uniform(2, 4), z.uniform(0, 6)) for _ in range(4)]; R = []
    for i in range(k+1):
        b = -math.pi/2+math.pi*i/k; g = []
        for j in range(n): a = -TAU*j/n; d = (math.cos(b)*math.cos(a), math.sin(b), math.cos(b)*math.sin(a)); q = 1+amp*sum(math.sin(f*dot(d, u)+o) for u, f, o in W)/2; g.append(add(c, (d[0]*r[0]*q, d[1]*r[1]*q, d[2]*r[2]*q)))
        R.append(g)
    haut(m, (lambda i, j: oben if i >= k*.56 else mat) if oben else mat, R)
def wolke(m, c, r, art, anz, l, seed, form, breite=.8, haengen=.75, gold=.03, kernfaktor=.72, sonne=0., andere=()):
    """Laubballen: dichter Kern, darueber dachziegelartig geschichtete pralle Blaetter. andere = Nachbarballen; Blaetter in deren Kern entfallen"""
    kern(m, art+'_tief', c, mul(r, kernfaktor), seed, .06, oben=art+'_mitte'); anz = max(8, round(anz*m.stufe(1, .52, .30))); gr = m.stufe(1, 1.30, 1.80)
    for i in range(anz):
        z = random.Random(seed*7919+i); d = kugel(i, anz); d = norm(add(d, (z.uniform(-.12, .12), z.uniform(-.12, .12), z.uniform(-.12, .12)))); aus = norm((d[0]/r[0], d[1]/r[1], d[2]/r[2])); tief = z.uniform(.68, .86); p = add(c, (d[0]*r[0]*tief, d[1]*r[1]*tief, d[2]*r[2]*tief))
        ab = sub((0, -1, 0), mul(aus, -aus[1])); ab = norm(ab) if dot(ab, ab) > .02 else norm((math.cos(i*GOLD), 0, math.sin(i*GOLD))); s = cross(aus, ab); f = norm(add(mul(ab, haengen), add(mul(s, z.uniform(-.55, .55)), mul(aus, z.uniform(.34, .62)))))
        x = d[1]*.55+z.uniform(-.55, .55)+sonne; p = sub(add(p, mul(f, -l*gr*(.12+.34*max(0, d[1])))), c); g_ = math.sqrt(sum((p[k]/r[k])**2 for k in range(3))); p, innen = (add(c, mul(p, kernfaktor*f_/g_)) for f_ in (z.uniform(.95, 1.13) if m.lod < 2 else .93, .80)); mat = art+('_gold' if z.random() < gold else '_tief' if x < -.52 else '_mitte' if x < -.02 else '_blatt' if x < .50 else '_hell'); q = l*z.uniform(.82, 1.18)*gr; e = add(p, mul(f, q*.8))
        if any(sum(((e[k]-a[k])/(g[k]*.62))**2 for k in range(3)) < 1 for a, g in andere): continue
        blatt(m, mat, p, f, aus, q, q*breite, form, .17, z.uniform(.10, .30), z.uniform(.08, .22), aus, .35, fein=False, innen=innen)
def finger(m, mat, o, d, N, l, b, zaehne=3, haengen=.2, dick=.30, vn=None, w=.3, spitze=None):
    """praller Nadeltrieb mit angedeuteten Nadelbuescheln am Rand, vorne rund auslaufend"""
    d = norm(d); S = norm(cross(d, N)); N = cross(S, d); z = m.stufe(zaehne, 0, 0); P = [(0, .42)]
    if z:
        for i in range(z): t = i/z; f = 1-.50*((i+.3)/z)**1.6; P += [(t+.58/z, f), (t+.78/z, f*.70)]
        P[-1] = (.93, P[-1][1]*.8); P.append((1, 0))
    else: P += [(.55, 1.), (1, 0)]
    g = len(P)-3; haut(m, (lambda i, j: spitze if i >= g else mat) if spitze and z else mat, [kissen(m, add(o, add(mul(d, l*t), mul(N, -haengen*l*t*t))), S, N, b*.5*k, b*dick*(k**.7), b*.07*k)[:3 if m.lod else 5] for t, k in P], vn=vn, w=w if vn else 0)
def tannenast(m, o, d, l, b, seed, haengen=.35, paare=4, hell=0.):
    """ausladender Nadelast: Holz, Mittelfinger und Seitenfinger, vorne heller"""
    q = random.Random(seed); d = norm(d); S = norm(cross(d, Y)); N = cross(S, d); at = lambda t: add(o, add(mul(d, l*t), (0, -haengen*l*t*t, 0))); ri = lambda t: norm(add(d, (0, -2*haengen*t, 0)))
    if m.lod == 2: finger(m, 'n_mitte' if hell < .5 else 'n_hell', o, d, N, l, b*1.10, 0, haengen, .20, Y, .3); return
    F = lambda t: 'n_tief' if t+hell < .42 else 'n_mitte' if t+hell < .95 else 'n_hell'; pa = m.stupa if hasattr(m, 'stupa') else paare; pa = max(2, pa if m.lod == 0 else round(pa*.7))
    for i in range(pa):
        t = .14+.74*(i+.5)/pa; g = b*(.62-.32*t)*q.uniform(.92, 1.1); T = ri(t); n = norm(cross(S, T))
        for s in (-1, 1): e = norm(add(mul(T, .74), add(mul(S, s*.74), (0, q.uniform(-.10, .06), 0)))); finger(m, F(t+q.uniform(-.12, .12)), add(at(t), mul(n, b*q.uniform(-.022, .022))), e, n, g*1.25, g*m.stufe(.42, .56, 1), 2, .30, .36, norm(add(Y, mul(d, .5))), .30, 'n_hell' if t > .3 else None)
    t = .42; finger(m, F(.55), at(t), ri(.72), norm(cross(S, ri(t))), l*(1-t), b*.26, 3, haengen*.42, .36, norm(add(Y, mul(d, .5))), .30, 'n_spitze'); Ast([add(at(x), mul(N, -b*.030)) for x in (0, .23, .46, .69, .92)], lambda t: b*.045*(1-.6*t)).bauen(m, 'kiefer_tief', m.stufe(6, 4, 3), m.stufe(5, 3, 1))
def flaum(m, mat, p, N, r, h, seed, anz=5):
    """kleine Moos- oder Grasbueschel"""
    if m.lod: return
    q = random.Random(seed); u, v = quer(N)
    for i in range(anz): a = i*GOLD+q.uniform(-.3, .3); d = add(mul(u, math.cos(a)), mul(v, math.sin(a))); blatt(m, mat, add(p, mul(d, r*q.uniform(.1, .7))), norm(add(mul(N, 1.), mul(d, .5))), d, h*q.uniform(.7, 1.2), h*.32, 'weide', .14, .25, .1)
# ---------------------------------------------------------------- Stein
def brocken(m, mat, c, r, seed, ebenen=16, scharf=16, n=40, k=24, unten=None, U=X, platt=None, hell=None, lage=None):
    """Fels aus geschliffenen Bruchflaechen mit runden Kanten. platt: {Richtung: Abstand} feste Schnittebenen. Liefert die Oberflaeche als Funktion der Richtung."""
    q = random.Random(seed); E = [(norm(add(kugel(i, ebenen), (q.uniform(-.35, .35), q.uniform(-.35, .35), q.uniform(-.35, .35)))), q.uniform(.72, 1.)) for i in range(ebenen)]+[(norm(a), h) for a, h in (platt or ())]; W = norm(cross(U, Y)); wl = [(kugel(q.randrange(60), 60), q.uniform(5, 9), q.uniform(0, 6)) for _ in range(4)]
    def ort(d, auf=0.): s = sum(max(0, dot(d, a)/h)**scharf for a, h in E)**(-1/scharf); s = min(s, 1.25)*(1+.012*sum(math.sin(f*dot(d, a)+o) for a, f, o in wl))+auf; p = add(c, add(add(mul(U, d[0]*r[0]*s), mul(Y, d[1]*r[1]*s)), mul(W, d[2]*r[2]*s))); return p if unten is None or p[1] > unten else (p[0], unten, p[2])
    a, b = m.stufe(n, max(14, n//2), max(9, n//4)), m.stufe(k, max(8, k//2), max(5, k//4)); R = [[ort((math.cos(-math.pi/2+math.pi*i/b)*math.cos(TAU*j/a), math.sin(-math.pi/2+math.pi*i/b), math.cos(-math.pi/2+math.pi*i/b)*math.sin(TAU*j/a))) for j in range(a)] for i in range(b+1)]; s = dot(cross(U, Y), W); R = R if s > 0 else R
    haut(m, (lambda i, j: lage(i/b, j/a)) if lage else mat, [z[::-1] for z in R] if s > 0 else R); return ort
def mooskappe(m, ort, mitte, oeffnung, seed, mat='moos', dick=.05, n=36, k=7, tropf=.30):
    """Moospolster auf der Oberflaeche ort(d) rund um die Richtung mitte, Rand laeuft in Zungen aus"""
    q = random.Random(seed); u, v = quer(norm(mitte)); A = norm(mitte); f = [q.uniform(0, 6) for _ in range(3)]; n, k = m.stufe(n, 16, 9), m.stufe(k, 4, 2); R = []
    for i in range(k+2):
        g = []
        for j in range(n): w = -TAU*j/n; ab = math.cos(math.atan2(-u[1]*math.sin(w), 1)*0+w*0); x = oeffnung*(1+tropf*(.5*math.sin(3*w+f[0])+.35*math.sin(5*w+f[1])+.3*math.sin(9*w+f[2]))); e = x*min(i, k)/k; d = add(mul(A, math.cos(e)), mul(add(mul(u, math.cos(w)), mul(v, math.sin(w))), math.sin(e))); h = dick*(1+.25*math.sin(7*e+3*w))*(1 if i < k else .75) if i <= k else -.03; g.append(ort(d, h))
        R.append(g)
    haut(m, mat, R)
# ---------------------------------------------------------------- Ausgabe
def einpassen(m, H, R, mass):
    """Hoehe und groesster Radius genau wie beim Original"""
    P = [p for n in mass.nodes.values() for L in n['prims'].values() for p, _ in L]; h = max(p[1] for p in P); r = max(math.hypot(p[0], p[2]) for p in P); a, b = R/r, H/h
    for n in m.nodes.values():
        for k, L in n['prims'].items(): n['prims'][k] = [((p[0]*a, p[1]*b, p[2]*a), norm((q[0]/a, q[1]/b, q[2]/a))) for p, q in L]
    return round(a, 3), round(b, 3)
def original(name):
    from geo import np, welt
    P = np.concatenate([t.reshape(-1, 3) for _, _, t in welt(os.path.join(os.path.dirname(CO), 'vegetation', *name.split('/'))+'_lod0.glb')]); return float(P[:, 1].max()), float(np.hypot(P[:, 0], P[:, 2]).max())
def ausgeben(bau, name, lod, H=None, R=None, faktor=.62):
    H, R = original(name)
    from auflegen import auflegen
    m = Natur(lod); bau(m); m0 = m if lod == 0 else Natur(0); lod and bau(m0); f = einpassen(m, H, R, m0); p = os.path.join(HIER, f'{name}_lod{lod}.glb'); os.makedirs(os.path.dirname(p), exist_ok=True); sys.stdout, alt = open(os.devnull, 'w'), sys.stdout
    try: export(m, p, gen='art/claude-cozy/nature')
    finally: sys.stdout = alt
    auflegen(p, p, belag, '../'*(name.count('/')+1)+'texturen', faktor, samen=name); return m.tris(), f
