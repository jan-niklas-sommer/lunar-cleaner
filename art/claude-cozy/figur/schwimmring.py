"""Aufblasbarer Entenring fuer die Figur im Wasser. Ursprung = Ringmitte; er sitzt bei ANKER in der stehenden Figur. python -B schwimmring.py [--ablegen]
Bauweise wie echte Badeartikel: zwei verschweisste Folien mit schmaler Naht innen und aussen, dort leicht gerafft, darauf angeschweisst Kopf, Schwanz und Fluegel, hinten ein Ventil."""
import os, shutil, sys
from figurkit import *
HIER = os.path.dirname(os.path.abspath(__file__)); ANKER = (0., 1., .055)                    # Hueftmitte samt Rucksack und Schlafrolle
MATS.update(Gummi=('FFBE00', .0, .34), GummiNaht=('E88F08', .0, .42), Fluegel=('FFD23A', .0, .36), Schnabel=('F2600C', .0, .36), Auge=('2B2422', .0, .22), AugeGlanz=('FFFFFF', .0, .25), Ventil=('FFF0C8', .0, .40))
RX, RZ, R = .420, .458, .122                       # Mittellinie quer und laengs, Schlauch
def mitte(a): return np.array((RX*math.sin(a), 0., -RZ*math.cos(a)))
def raff(a, w):
    """Raffung der Folie an der Naht: innen staerker, zur Kuppe hin glatt"""
    i = abs((w-math.pi+math.pi) % TAU-math.pi) if w <= TAU else 0; auss = min(w % TAU, TAU-w % TAU); inn = abs(w % TAU-math.pi)
    return 1-.030*math.exp(-inn/.16)-.022*math.exp(-auss/.14)+.016*math.exp(-inn/.42)*math.sin(38*a)*min(1, inn*4)+.008*math.exp(-auss/.30)*math.sin(46*a+1.3)*min(1, auss*4)
def ort(a, w, h=0.):
    """Punkt auf dem Schlauch; a = 0 vorn, + rechts; w = 0 aussen, 90 Grad oben"""
    n = norm((math.sin(a)/RX, 0, -math.cos(a)/RZ)); r = R*raff(a, w)+h; return add(tuple(mitte(a)), add(mul(n, r*math.cos(w)), (0, r*math.sin(w), 0)))
def hoehe(x, z):
    """Oberseite des Schlauchs ueber (x, z)"""
    a = math.atan2(x/RX, -z/RZ); d = min(math.dist((x, z), tuple(mitte(a+q*.02)[[0, 2]])) for q in range(-12, 13)); return math.sqrt(max(0, R*R-d*d))
KY, KZ, KR = .262, -RZ-.026, .106                  # Kopfkugel
def kopf(m):
    n = m.stufe(44, 22, 12); s = m.stufe(30, 15, 9); y0, y1 = .045, KY+KR; H = []
    for i in range(s+1):
        t = i/s; y = y0+(y1-y0)*math.sin(t*math.pi/2)**.92; q = max(0, 1-((y-KY)/KR)**2); kug = KR*math.sqrt(q); f = st(.10, .22, y); hals = .060+.030*(1-st(.09, .165, y)); hals = hals if y < KY else 0; r = (kug**6+hals**6)**(1/6); H.append(rund(y, r, r*1.02, n, 0, -RZ+(KZ+RZ)*f))
    fl(m, 'Gummi', H)
    if m.lod < 2:                                  # Schweissnaht um den Hals, folgt der Schlauchrundung
        k = m.stufe(48, 24, 0); P = []
        for i in range(k): b = TAU*i/k; x, z = .0905*math.sin(b), -RZ-.0905*math.cos(b); P.append((x, hoehe(x, z)+.0015, z))
        m.tube('GummiNaht', P, .0042, m.stufe(8, 6, 0), closed=True)
    def auf(az, el, h=0.): d = (math.sin(az)*math.cos(el), math.sin(el), -math.cos(az)*math.cos(el)); return (KR+h)*d[0], KY+(KR+h)*d[1], KZ+(KR+h)*1.02*d[2]
    if m.lod < 2:                                  # Laengsnaht der Kopfhaelften, von hinten ueber den Scheitel
        k = m.stufe(28, 14, 0); m.tube('GummiNaht', [auf(math.pi, -.62+2.9*i/k, .0004) for i in range(k+1)], .0023, 6)
    for x, l, b, kr in ((0, .062, .0135, -.95), (-.014, .046, .0110, -.75), (.014, .044, .0110, -.75))[:m.stufe(3, 3, 1)]:   # aufgeschweisster Schopf, rollt nach hinten
        n_, k = m.stufe(14, 8, 6), m.stufe(9, 6, 4); F = auf(0, math.pi/2-.04, -.010); T = []
        for i in range(k+1):
            t = i/k; w = kr*1.9*t; c = (F[0]+x*(1+2.2*t), F[1]+l*(math.sin(-w)/1.6+.35*t), F[2]+l*(1-math.cos(w))*.85); r = b*math.sqrt(max(0, 1-t**3)); d = (0, math.cos(w), -math.sin(w)); T.append([add(c, add(mul(X, r*math.cos(TAU*j/n_)), mul(cross(X, d), .62*r*math.sin(TAU*j/n_)))) for j in range(n_)])
        fl(m, 'Gummi', T, kappen=(True, False))
    for s_ in (-1, 1):
        auflage(m, 'Auge', lambda u, v, h: auf(s_*.62+u/KR/math.cos(.27), .27+v/KR, h), .0165, .0225, .0030, 2., 28, kissen=.5)
        if m.lod < 2: auflage(m, 'AugeGlanz', lambda u, v, h: auf(s_*.62-.055+u/KR/math.cos(.27), .27+.085+v/KR, h+.0028), .0052, .0062, .0014, 2., 14, tief=.0012)
    for lage, l, b, d, dy, kipp in (('oben', .066, .050, .0155, .0075, .22), ('unten', .050, .041, .0120, -.0125, -.10)):
        w, k = m.stufe(28, 16, 10), m.stufe(12, 8, 5); K = []
        for i in range(k+1):                       # flaches Kissen, vorn rund, hinten im Kopf versenkt
            t = -.55+1.55*i/k; q = math.sqrt(max(0, 1-max(0, t)**2.6)); hinten = .82+.18*min(1, t+.55); z = KZ-KR*.90-t*l; yy = KY-.022+dy+kipp*max(0, t)**2*l
            K.append([(b*q*hinten*math.cos(TAU*j/w), yy+d*max(q, 0)**.8*math.sin(TAU*j/w), z) for j in range(w)])
        fl(m, 'Schnabel', K, kappen=(True, False))
def schwanz(m):
    n = m.stufe(28, 16, 9); s = m.stufe(16, 9, 5); K = [(.04, RZ+.010, .078, .060), (.105, RZ+.055, .062, .046), (.155, RZ+.098, .042, .030), (.196, RZ+.122, .020, .015), (.212, RZ+.128, 0, 0)]; H = []
    for i in range(s+1): y, z, rx, rz = weich(K, i/s); rx, rz = max(rx, 0), max(rz, 0); H.append([(rx*math.sin(TAU*j/n), y-.55*rz*-math.cos(TAU*j/n), z-rz*math.cos(TAU*j/n)) for j in range(n)]) if i < s else H.append([(0, y, z)]*n)
    fl(m, 'Gummi', H)
def fluegel(m):
    for s in (-1, 1):
        f = lambda u, v, h: ort(s*(1.72+u/.45), .50+(v+.34*max(0, u)**1.3)/R, h)
        auflage(m, 'Fluegel', f, .120, .052, .0150, 2.4, 44, 'GummiNaht', kissen=.7)
        if m.lod == 0:
            for v in (-.017, .017): m.tube('GummiNaht', [f(-.030+.105*i/14, v*(1-.35*i/14), .0142) for i in range(15)], .0021, 6, bend=0)
def ventil(m):
    a, w = 2.50, 1.30; p, q = ort(a, w, -.002), ort(a, w, .05); N = norm(sub(q, p)); m.disc('Ventil', p, N, .0190, .0055, .002, m.stufe(26, 14, 8))
    if m.lod < 2:
        m.disc('Ventil', add(p, mul(N, .0050)), N, .0098, .0125, .003, m.stufe(20, 12, 8)); T = norm(cross(N, Y)); b = add(p, mul(T, .031))
        m.disc('Ventil', add(p, mul(N, .0168)), N, .0125, .0040, .0015, m.stufe(20, 12, 8)); m.tube('Ventil', [add(p, add(mul(T, x), mul(N, h))) for x, h in ((.011, .0185), (.022, .0180), (.0285, .0125), (.0270, .0060), (.0170, .0035))], .0021, 6, bend=.006)
def bau(lod):
    m = Figur.__new__(Figur); Cozy.__init__(m, lod); m.node('Schwimmring'); m.use('Schwimmring'); n = m.stufe(152, 56, 26); w = m.stufe(40, 18, 10); P = [tuple(mitte(TAU*i/n)) for i in range(n)]
    wulst(m, 'Gummi', P, R, w, lambda t, q: raff(TAU*t, q) if lod < 2 else 1.)
    if lod < 2:
        for a_, br in ((0, .0075), (math.pi, .0065)):
            k = m.stufe(120, 48, 0); wulst(m, 'GummiNaht', [ort(TAU*i/k, a_, .0010) for i in range(k)], (br, .0019), m.stufe(8, 6, 0))
    kopf(m); schwanz(m); fluegel(m); ventil(m); return m
if __name__ == '__main__':
    Z = os.path.normpath(os.path.join(HIER, '..', '..', '..', 'assets', 'models', 'player'))
    for l in range(3):                           # das Spiel zeigt die Partnerfigur nur im Nahbereich, dort immer Stufe 0
        q = os.path.join(HIER, f'schwimmring_lod{l}.glb'); export(bau(l), q, gen='art/claude-cozy/figur/schwimmring.py')
        if '--ablegen' in sys.argv and not l: shutil.copyfile(q, os.path.join(Z, 'schwimmring.glb'))
