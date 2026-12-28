"""Winterfigur: farbiger Parka mit Pelzkapuze, Strickmuetze, Schneebrille und Schal. python -B build.py [host|guest] [--lod N]"""
from figurkit import *
from figurkit import _haut
MATS.update({'Jacke': ('DB6A2B', .0, .82), 'JackeTief': ('B4501F', .0, .85), 'Naht': ('8F3C18', .0, .85), 'Futter': ('6B4A3A', .0, .95), 'Schal': ('2F7F80', .0, .92), 'SchalHell': ('F1E4CB', .0, .92), 'Muetze': ('DDA032', .0, .92), 'MuetzeTief': ('C4871F', .0, .94), 'Haube': ('2E3A47', .0, .92),
 'Pelz': ('EAD9B9', .0, .97), 'PelzHell': ('FBF3E2', .0, .97), 'PelzTief': ('CDAE82', .0, .97), 'Hose': ('3D5563', .0, .88), 'HoseTief': ('2F424E', .0, .9), 'Leder': ('8A4F33', .0, .72), 'LederTief': ('63382A', .0, .78), 'LederHell': ('B9794A', .0, .7), 'Glas': ('1F6E86', .2, .12), 'GlasHell': ('7CC7D6', .1, .16), 'Rahmen': ('F1E4CB', .0, .45), 'Segel': ('8C8A5C', .0, .9), 'SegelTief': ('6C6C48', .0, .9)})
GAST = {'Jacke': '7A5FB0', 'JackeTief': '5C4590', 'Naht': '463372', 'Schal': 'D99A2C', 'Muetze': '3F8F8B', 'MuetzeTief': '2F7472', 'Glas': '8A4B1C', 'GlasHell': 'F0B45A'}
sm = lambda a, b, x: (lambda t: t*t*(3-2*t))(min(1, max(0, (x-a)/(b-a))))
gl = lambda x, w: math.exp(-(x/w)**2)
# ---------------------------------------------------------------- Rumpf
def falten(y, a):
    d = .0095*gl(y-1.050, .040)*math.sin(9*a+1.3*math.sin(2*a))+.0100*gl(y-.955, .040)*math.sin(10*a+.8+math.sin(3*a))          # am Guertel gerafft
    d += .0085*sm(.93, .72, y)*(math.cos(7*a+.4)+.5*math.sin(3*a))                                                                   # Schoss faellt in weichen Bahnen
    return d+.0075*sm(1.05, 1.15, y)*sm(1.36, 1.26, y)*math.sin(34*y+2.2*math.cos(a)+3*abs(math.sin(a)))
RU = Huelle([(.715, .268, .214, .002), (.78, .268, .210, .002), (.88, .254, .196, 0), (.965, .236, .178, 0), (1.005, .226, .170, 0), (1.05, .234, .176, 0), (1.15, .248, .186, 0), (1.25, .254, .187, 0), (1.335, .240, .172, .002), (1.395, .200, .148, .006), (1.44, .158, .130, .010), (1.48, .135, .120, .014)], falten)
def rumpf(m):
    m.use('Rumpf'); n = m.stufe(72, 40, 22); Y_ = [.715+(1.48-.715)*i/m.stufe(44, 20, 11) for i in range(m.stufe(45, 21, 12))]; y0 = Y_[0]
    fl(m, lambda i, j: 'JackeTief' if (Y_[i]+Y_[min(i+1, len(Y_)-1)])/2 > 1.292 else 'Jacke', [RU.ring(y, n) for y in Y_])
    innen = [RU.ring(y0, n), RU.ring(y0-.004, n, -.010), RU.ring(y0+.01, n, -.020), RU.ring(.84, n, -.024), RU.ring(.93, n, -.03)]; _innen(m, 'Futter', innen)
    if m.bis(1): m.tube('Naht', RU.ring(1.293, m.stufe(60, 28, 12), .001), .0042, 6, closed=True)                                       # Schulterpasse
    # Pelz am Saum
    pelz(m, bahn_ring(RU.ring(.722, 48, -.004), achse=(0, -1, 0)), [(-.10, 0, 0, .8), (.35, .002, 1, 1.), (.85, .002, 2, 1.)], 92, .040, .0125, 11)
    # Knopfleiste mit Knebeln
    f = lambda u, v, h: RU.x(1.075+v, u, h); auflage(m, 'JackeTief', f, .046, .345, .0085, 14, 72, kissen=.35)
    if m.bis(1):
        for s in (-1, 1): m.tube('Naht', [RU.x(.745+.66*i/m.stufe(26, 12, 6), s*.038, .0078) for i in range(m.stufe(27, 13, 7))], .0022, 5)
    for y in (1.355, 1.245, 1.135, .905, .800):
        p = RU.x(y, .0, .021); q = RU.x(y, .058, .006); L = RU.x(y, -.058, .006)
        m.lathe('LederHell', [(0, -.031), (.0062, -.030), (.0098, -.012), (.0104, 0), (.0098, .012), (.0062, .030), (0, .031)], p, norm((1, 0, 0)), 14, 60)
        if m.bis(1):
            for x0 in (-.060, .060):
                for e in (-1, 1): m.tube('LederTief', [RU.x(y+e*.005, x0, .008), RU.x(y+e*.0075, x0*.55, .012), RU.x(y+e*.004, x0*.12, .013)], .0030, 6)
            m.tube('LederTief', [add(p, (0, .0112*math.cos(a), .0112*math.sin(a))) for a in (TAU*i/14 for i in range(14))], .0034, 6, closed=True)
            for x in (-.060, .060): m.disc('LederTief', RU.x(y, x, .004), norm(sub(RU.x(y, x, .05), RU.x(y, x, 0))), .0125, .008, .003, 14)
    # Guertel mit Messingschnalle
    k = m.stufe(56, 30, 16); sweep(m, 'Leder', [RU.ort(1.005, TAU*i/k, .009) for i in range(k)], Y, .044, .013, .4, True, 2)
    c = RU.x(1.005, 0, .020); m.box('Brass', c, (.074, .058, .012), .005); m.box('LederTief', add(c, (0, 0, -.004)), (.046, .032, .012), .003); m.box('Brass', add(c, (.004, 0, -.010)), (.050, .007, .007), .002, seg=1)
    # Taschen mit Klappe und Knopf
    for s in (-1, 1):
        t = lambda u, v, h, s=s: RU.ort(.845+v, s*.76+u*3.75, h); auflage(m, 'Jacke', t, .066, .064, .020, 5, 40, kissen=.6)
        t = lambda u, v, h, s=s: RU.ort(.893+v, s*.76+u*3.75, h); auflage(m, 'JackeTief', t, .072, .027, .029, 5, 40, kissen=.6); p, q = t(0, -.008, .026), t(0, -.008, .08); m.disc('Brass', p, norm(sub(q, p)), .0095, .007, .002, 16)
def _innen(m, mat, R):
    """Innenseite: Ringe zeigen nach innen"""
    A = np.array(R); c = A.mean(1, keepdims=True); Q = np.cross((np.roll(A, -1, 1)-A)[:-1], A[1:]-A[:-1]); v = (Q[1:]*(A[1:-1]-c[1:-1])).sum(); _haut(m, mat, [r[::-1] for r in R] if v > 0 else R)
# ---------------------------------------------------------------- Aermel
def aermel(m, s):
    q = 'R' if s > 0 else 'L'; m.use('Arm_'+q); G = hand_welt(s, (s*.070, -.047, .098)); E = ORT['Joint_Elbow_'+q]; x = lambda a, b, c: (s*a, b, c)
    K = [x(.105, 1.372, .002), x(.180, 1.372, .002), x(.248, 1.345, 0), x(.296, 1.270, 0), x(.318, 1.170, .002), x(abs(E[0])+.010, E[1]+.005, .004), x((abs(E[0])+abs(G[0]))/2+.012, (E[1]+G[1])/2+.005, G[2]/2+.004), G]
    rk = [(.074,), (.090,), (.099,), (.096,), (.091,), (.088,), (.083,), (.066,)]; rf = lambda t: weich(rk, t)[0]
    def rel(t, w, y=0):
        return 1+.055*gl(t-.71, .13)*math.sin(t*78+2*math.sin(w))+.05*gl(t-.90, .06)*math.sin(t*105+math.cos(w)*1.5)+.030*gl(t-.38, .12)*math.sin(t*60+2*w)
    A, A0 = Ast(K, rf, rel), Ast(K, rf); s_ = m.stufe(44, 20, 11); n = m.stufe(30, 18, 11); R = [[A.ort(i/s_, TAU*j/n) for j in range(n)] for i in range(s_+1)]; fl(m, 'Jacke', R)
    _innen(m, 'Futter', [R[-1], [mix(p, G, .16) for p in R[-1]], [mix(add(p, mul(sub(A.mitte(.93), G), 1.)), A.mitte(.93), .20) for p in R[-1]]])
    # Winkel nach aussen suchen: Flicken am Ellbogen, Abzeichen am Oberarm
    def winkel(t, d): return max((TAU*i/72 for i in range(72)), key=lambda w: dot(A.normale(t, w), d))
    if m.bis(1):
        w0 = winkel(.70, norm((s*.35, 0, 1))); auflage(m, 'Leder', lambda u, v, h: A0.ort(.70+v/A.L, w0+u/.088, h+.003), .046, .060, .0075, 2.6, 32, kissen=.7)
        w1 = winkel(.50, (s, 0, 0)); f = lambda u, v, h: A.ort(.50+v/A.L, w1+u/.093, h); auflage(m, 'Rahmen', f, .036, .036, .005, 2.2, 32, kissen=.5)
        if m.lod == 0:
            o = f(0, 0, .0045); N = norm(sub(f(0, 0, .05), f(0, 0, 0))); V = norm(sub(f(0, -.01, .0), f(0, .01, .0))); U = norm(cross(V, N)); V = cross(N, U); flocke(m, o, U, V, N, .025, 'Naht')
    B = [A.ort(.985, TAU*i/40, .001) for i in range(40)]; T = A.rahmen(1)[0]; pelz(m, bahn_ring(B, achse=T), [(-.75, .001, 0, .8), (-.2, .002, 1, 1.), (.35, .002, 2, 1.), (.9, 0, 1, .9)], 36, .038, .0125, 21+s)
def flocke(m, o, U, V, N, r, mat):
    for k in range(6):
        a = TAU*k/6+TAU/12; D = add(mul(U, math.cos(a)), mul(V, math.sin(a))); P = lambda x, h=.0012: add(o, add(mul(D, r*x), mul(N, h))); m.tube(mat, [o, P(1)], r*.075, 5)
        for e in (-1, 1): b = a+e*.9; m.tube(mat, [P(.55), add(P(.55), mul(add(mul(U, math.cos(b)), mul(V, math.sin(b))), r*.36))], r*.06, 5)
# ---------------------------------------------------------------- Kapuze, Kopf, Schal
KY = ORT['Joint_Head'][1]
KAP = [(0., .160, .184, -.112, 1.668), (.10, .186, .220, -.082, 1.668), (.28, .208, .236, -.015, 1.666), (.48, .210, .234, .060, 1.664), (.66, .192, .214, .125, 1.660), (.82, .150, .166, .175, 1.652), (.93, .088, .096, .203, 1.642), (1., .0, .0, .212, 1.636)]
def kap(t, a, h=0.):
    """Kapuzenhaut: t 0 = Gesichtsoeffnung, 1 = Hinterkopf; a 0 = oben, +90 Grad = rechts"""
    K = KAP; i = max(0, min(len(K)-2, next((k-1 for k in range(1, len(K)) if t <= K[k][0]), len(K)-2))); f = min(1, max(0, (t-K[i][0])/(K[i+1][0]-K[i][0]))); p = [K[max(0, i-1)], K[i], K[i+1], K[min(len(K)-1, i+2)]]; rx, ry, z, cy = (.5*(2*b+(c-a_)*f+(2*a_-5*b+4*c-d)*f*f+(3*b-a_-3*c+d)*f**3) for a_, b, c, d in zip(*(q[1:] for q in p)))
    rx, ry = max(rx, 0), max(ry, 0); g = h+.0050*sm(.08, .25, t)*sm(.98, .7, t)*math.sin(5*a+9*t)*abs(math.sin(a))**.5; c, s = math.cos(a), math.sin(a); vor = -.034*max(0, c)*(1-t)**3+.020*max(0, -c)*(1-t)**2
    z += h*(1.0 if t > .9 else 0); return ((rx+g*(rx > 0))*s*(1-.05*c*(1-t)), cy+(ry+g*(ry > 0))*c, z+vor)
def kapuze(m):
    m.use('Hals'); n = m.stufe(64, 36, 20); s = m.stufe(26, 14, 8); T_ = [i/s for i in range(s+1)]
    fl(m, 'Jacke', [[kap(t, TAU*j/n) for j in range(n)] for t in T_])
    if m.bis(1):
        m.tube('Naht', [kap(.04+.95*i/24, 0, .001) for i in range(25)]+[kap(.985-.66*i/16, math.pi, .001) for i in range(17)], .0040, 6)
        for e in (-1, 1): m.tube('Naht', [kap(.30, e*(.02+2.25*i/20), .001) for i in range(21)], .0034, 6)
    ein = [[kap(0, TAU*j/n) for j in range(n)]]+[[mix(kap(0, TAU*j/n), (0, 1.668, z), f) for j in range(n)] for f, z in ((.05, -.120), (.07, -.09), (.10, .02), (.25, .08), (1., .10))]; _innen(m, 'Futter', ein)
    # Kragen verbindet Kapuze und Schultern
    n = m.stufe(56, 30, 18); fl(m, 'JackeTief', [rund(y, rx, rz, n, 0, cz, 2.1, lambda a, y=y: .004*math.sin(8*a+20*y)) for y, rx, rz, cz in ((1.395, .205, .150, .010), (1.430, .190, .152, .014), (1.465, .176, .156, .018), (1.505, .178, .166, .020), (1.55, .180, .170, .020))])
    k = m.stufe(48, 26, 14); wulst(m, 'Jacke', [(.160*math.sin(a), 1.483-.012*math.cos(a), .018+.160*math.cos(a)) for a in (TAU*i/k for i in range(k))], (.028, .040), m.stufe(12, 8, 6))      # Kragenrolle
    # Pelzkranz
    B = [kap(.02, TAU*i/64, -.004) for i in range(64)]; r = .017; m.tube('PelzTief', B[::m.stufe(1, 2, 4)], r, 8, closed=True)
    pelz(m, bahn_ring(B, achse=(0, 0, -1)), [(-.62, .006, 0, .95), (-.18, .010, 0, 1.12), (.22, .012, 1, 1.15), (.62, .012, 2, 1.05), (1.02, .010, 2, .9), (1.5, .006, 1, .7)], 62, .054, .0185, 5, ohne=lambda t: math.cos(TAU*t) < -.56, fein=True)
def kopfform(x, y, h=0.):
    """Gesichtsflaeche (vorn) unter Haube, Muetze und Brille"""
    rx, ry, rz = .142+h, .178+h, .150+h; q = 1-(x/rx)**2-((y-1.662)/ry)**2; return (x, y, -.016-rz*math.sqrt(max(q, 0)))
def kopf(m):
    m.use('Kopf'); m.ball('Haube', (0, 1.662, -.016), (.142, .178, .150), 40, 22)
    # Strickmuetze: geripptes Kaeppi und dicker Umschlag
    n = m.stufe(120, 44, 20); rip = lambda a: .0075*(abs(math.sin(a*12))**.7-.6) if m.lod == 0 else 0; muster = lambda i, j: 'MuetzeTief' if m.lod == 0 and j % 5 in (0, 4) else 'Muetze'
    fl(m, muster, [rund(y, rx, rz, n, 0, -.016, 2., rip) for y, rx, rz in ((1.735, .146, .154), (1.775, .143, .151), (1.812, .122, .129), (1.838, .088, .092), (1.850, .045, .047), (1.853, .0, .0))][:-1]+[[(0, 1.854, -.016)]*n])
    U = [(1.722, .143, .150), (1.720, .154, .162), (1.728, .163, .171), (1.748, .1665, .1745), (1.770, .1645, .1725), (1.783, .157, .165), (1.785, .146, .154)]; fl(m, muster, [rund(y+.010*0, rx, rz, n, 0, -.016, 2., rip) for y, rx, rz in U])
    m.box('Leder', (0, 1.752, -.1955), (.052, .026, .010), .004) if m.bis(1) else None
    # Schneebrille
    ko = m.stufe(56, 30, 18); bx, by = .112, .050; Z0 = 1.672; se = lambda v, e=2.6: math.copysign(abs(v)**(2/e), v)
    def rand(a, r=1., h=0.):
        x = bx*r*se(math.sin(a)); v = by*r*se(math.cos(a)); v += .021*r*gl(x, .034)*sm(.0, -.5, math.cos(a)); y = Z0+v; k = 1-(x/.150)**2; return (x, y, -.140-h-.058*math.sqrt(max(k, .05)))
    ring_ = lambda r, h: [rand(TAU*i/ko, r, h) for i in range(ko)]
    fl(m, 'LederTief', [ring_(1.00, -.050), ring_(1.085, -.022), ring_(1.075, .002), ring_(.96, .004)])
    m.tube('Rahmen', ring_(1.03, .006), .0105, 9, closed=True)
    glas = [ring_(r, h) for r, h in ((.965, .003), (.90, .009), (.70, .014), (.42, .0165), (.16, .017))]+[[rand(0, 0, .017)]*ko]
    def farbe(i, j): w = (j+.5)/ko; return 'GlasHell' if m.lod < 2 and i in (1, 2) and (.815 < w < .935) else 'Glas'
    _scheibe(m, farbe, glas)
    for e in (-1, 1):
        p = rand(e*math.pi/2, 1.0, 0); m.disc('Brass', add(p, (e*.008, 0, -.002)), norm((e*.72, 0, -.69)), .0135, .012, .003, 18)
        W = [(e*x, Z0+y, z) for x, y, z in ((.118, 0, -.155), (.142, .001, -.110), (.156, .003, -.060), (.158, .005, .0), (.148, .008, .055), (.110, .010, .105))]; sweep(m, 'LederTief', W, Y, .034, .008, .4, n=2)
        if m.bis(1): m.box('Brass', (e*.1535, Z0+.002, -.080), (.010, .042, .020), .003, U=norm((1, 0, e*-.25)), V=Y, W=norm((e*.25, 0, 1)))
def _scheibe(m, f, R):
    A = np.array(R[0]); c = A.mean(0); t = np.cross(A-c, np.roll(A, -1, 0)-c).sum(0); n = len(R[0])                    # aussen = -Z; von aussen nach innen laufend
    if t[2] < 0: g = f; _haut(m, g, R)
    else: _haut(m, lambda i, j: f(i, (n-1-j) % n), [r[::-1] for r in R])
def schal(m):
    m.use('Schal'); n = m.stufe(64, 32, 18); q = m.stufe(12, 8, 6); mu = None
    wi = lambda y, rx, rz, cz, neig, k=0, hi=.55: [(rx*math.sin(a), y+neig*math.cos(a)+.006*math.sin(2*a+k), cz-rz*math.cos(a)*(1 if math.cos(a) > 0 else hi)) for a in (math.pi+TAU*i/n for i in range(n))]
    wulst(m, 'Schal', wi(1.582, .132, .144, -.020, .006), (.036, .052), q, mu)                                       # ueber Mund und Nase
    wulst(m, 'Schal', wi(1.508, .150, .160, -.018, -.010, 1.), (.042, .048), q, mu); wulst(m, 'Schal', wi(1.452, .158, .150, -.008, -.018, 2.), (.036, .034), q, mu)
    m.use('Oben')
    P = [(.070, 1.470, -.190), (.086, 1.430, -.214), (.094, 1.375, -.212), (.100, 1.300, -.216), (.104, 1.220, -.222), (.106, 1.150, -.222)]; k = m.stufe(60, 22, 9); pt = lambda t, w=0.: weich(P, t)
    def band(t0, t1, mat, auf=0.):
        a = max(2, round(k*(t1-t0))); R = []
        for i in range(a+1):
            t = t0+(t1-t0)*i/a; c = pt(t); b = .036+.010*t; d = .0115+auf+(.0022*abs(math.sin(t*95)) if m.lod == 0 else 0); R.append([(c[0]+b*x*(1+auf*8), c[1]+.004*x, c[2]+d*z) for x, z in ((-1, 0), (-.8, .8), (-.3, 1.), (.3, 1.), (.8, .8), (1, 0), (.8, -.8), (.3, -1.05), (-.3, -1.05), (-.8, -.8))])
        fl(m, mat, R, kappen=(True, True))
    band(0, 1, 'Schal'); [band(a, b, 'SchalHell', .0022) for a, b in ((.70, .755), (.80, .855))]
    m.ball('Schal', (.052, 1.468, -.186), (.046, .040, .034), 20, 12)
    z = random.Random(3); c = pt(1)
    for i in range(m.stufe(9, 6, 0)): x = -.040+.080*i/(m.stufe(9, 6, 1)-1); zotte(m, 'Schal' if i % 3 else 'SchalHell', add(c, (x, .006, 0)), (z.uniform(-.12, .12), -1, z.uniform(-.05, .05)), X, .052*z.uniform(.85, 1.1), .0062 if m.lod == 0 else .009, .02, .9)
# ---------------------------------------------------------------- Beine
def bein(m, s, sitzend=False):
    q = 'R' if s > 0 else 'L'; m.use('Bein_'+q); X0 = s*.125; n = m.stufe(32, 18, 12); k = m.stufe(34, 15, 8)
    K = [(.93, .098, .108, 0), (.84, .112, .124, 0), (.72, .114, .124, 0), (.58, .106, .114, -.002), (.47, .098, .106, -.006), (.38, .101, .106, 0), (.29, .104, .104, 0), (.235, .096, .096, 0), (.215, .080, .082, 0)]
    if sitzend: K = [(y, rx-.016*sm(.70, .84, y), rz-.014*sm(.70, .84, y), z) for y, rx, rz, z in K]
    H = Huelle(sorted(K), lambda y, a: .0075*gl(y-.45, .07)*math.sin(y*85+2.5*math.cos(a))+.0085*gl(y-.275, .05)*math.sin(y*110+2*math.sin(a+s))+.004*gl(y-.65, .12)*math.sin(y*46+3*math.sin(a)), 2.05); G = Huelle(sorted(K), None, 2.05); ver = lambda p: (p[0]+X0, p[1], p[2])
    fl(m, 'Hose', [[ver(p) for p in H.ring(.215+(.93-.215)*i/k, n)] for i in range(k+1)])
    auflage(m, 'Leder', lambda u, v, h: ver(G.ort(.462+v, u/.100, h+.004)), .060, .070, .015, 2.8, 36, kissen=.8)
    if m.bis(1):
        for y in (.505, .420): sweep(m, 'LederTief', [ver(H.ort(y, TAU*i/m.stufe(30, 16, 8), .004)) for i in range(m.stufe(30, 16, 8))], Y, .016, .007, .4, True, 2)
    # Stiefel
    m.use('Stiefel_'+q); B = lambda y: y
    L = [(.040, .100, .158, -.062), (.075, .106, .163, -.064), (.115, .100, .146, -.052), (.150, .094, .118, -.026), (.185, .092, .104, -.008), (.230, .096, .102, 0), (.262, .100, .104, 0)]; S = Huelle(L, lambda y, a: .0035*gl(y-.165, .03)*math.sin(y*190), 2.25); n = m.stufe(36, 20, 12); k = m.stufe(16, 8, 5); ver = lambda p: (p[0]+X0, p[1], p[2])
    fl(m, 'Leder', [[ver(p) for p in S.ring(.040+.222*i/k, n)] for i in range(k+1)], kappen=(True, True))
    O = dict(O=(X0, 0, 0), U=X, V=Z, W=Y); um = lambda e: fillet([(-.090+e, .094-e, .05), (-.108+e, -.09, .10), (-.098+e, -.232+e, .080), (.098-e, -.232+e, .080), (.108-e, -.09, .10), (.090-e, .094-e, .05)], 0, 6)
    m.extr('Sole', um(0), .0, .036, bevel=.008, seg=2, **O); m.extr('Rahmen', um(.003), .032, .049, bevel=.005, seg=2, **O)
    auflage(m, 'LederTief', lambda u, v, h: ver(S.ort(.084+v, u/.13, h)), .150, .040, .008, 3.2, 40, kissen=.6)                                              # Zehenkappe
    if m.bis(1):
        for i, y in enumerate((.128, .152, .176, .200)):
            for e in (-1, 1): m.tube('Rahmen', [ver(S.ort(y, -e*.32, .001)), ver(S.ort(y+.008, 0, .007)), ver(S.ort(y+.016, e*.32, .001))], .0036, 6); m.disc('Brass', ver(S.ort(y, e*.34, -.001)), norm((e*.33, .2, -.9)), .0062, .005, .0015, 10)
    pelz(m, bahn_ring([ver(p) for p in S.ring(.252, 36, .002)]), [(-.7, 0, 0, .85), (-.15, .002, 1, 1.), (.45, .002, 2, 1.), (1.0, 0, 1, .9)], 34, .040, .0125, 31+s)
# ---------------------------------------------------------------- Rucksack
def auflage_y(m, x, z):
    """hoechster Punkt von Jacke und Aermeln senkrecht ueber (x, z)"""
    if not hasattr(m, 'stoff'): m.stoff = np.array([v[0] for g in ('Rumpf', 'Arm_L', 'Arm_R') for k in ('Jacke', 'JackeTief') for v in m.nodes[g]['prims'].get(k, [])], float).reshape(-1, 3, 3)
    a, b, c = m.stoff[:, 0], m.stoff[:, 1], m.stoff[:, 2]; q = lambda p, r: (r[:, 0]-p[:, 0])*(z-p[:, 2])-(r[:, 2]-p[:, 2])*(x-p[:, 0]); u, v, w = q(b, c), q(c, a), q(a, b); s = u+v+w; ok = (abs(s) > 1e-12) & (((u >= 0) & (v >= 0) & (w >= 0)) | ((u <= 0) & (v <= 0) & (w <= 0))); return float(((u*a[:, 1]+v*b[:, 1]+w*c[:, 1])[ok]/s[ok]).max())
def rucksack(m):
    m.use('Oben'); m.box('Segel', (0, 1.205, .238), (.310, .300, .150), .050, seg=4, cs=5); m.box('Leder', (0, 1.330, .246), (.330, .115, .172), .045, seg=4, cs=5)
    m.box('SegelTief', (0, 1.135, .312), (.190, .130, .040), .018, seg=3, cs=4); m.box('Leder', (0, 1.188, .316), (.200, .042, .044), .014, seg=2, cs=3); m.disc('Brass', (0, 1.182, .337), Z, .009, .006, .002, 14)
    for s in (-1, 1):
        m.box('LederTief', (s*.118, 1.235, .319), (.024, .200, .014), .005); m.box('Brass', (s*.118, 1.215, .327), (.036, .030, .010), .004)
        # Tragriemen: vom Deckel ueber die Schulter, vorn herunter und unter dem Arm zurueck
        F = [(s*.135, 1.372, .180)]+[(s*x, max(auflage_y(m, s*(x+d), z) for d in (-.014, 0, .014))+.007, z) for x, z in ((.156, .118), (.170, .085), (.178, .045), (.180, .005), (.178, -.035), (.172, -.075))]+[RU.x(y, s*x, h) for y, x, h in ((1.350, .160, .016), (1.265, .154, .011), (1.185, .162, .010))]+[RU.ort(1.120, s*a, h) for a, h in ((1.02, .010), (1.40, .010), (1.85, .010), (2.25, .012))]+[(s*.128, 1.105, .200)]
        k = m.stufe(34, 18, 9); P = [weich(F, i/k) for i in range(k+1)]; sweep(m, 'LederTief', P, lambda i: norm(cross(sub(P[min(i+1, k)], P[max(i-1, 0)]), sub(P[i], (0, P[i][1]-.03, .02)))), .038, .012, .4, n=2)
        p, q_ = RU.x(1.245, s*.151, .017), RU.x(1.245, s*.151, .08); N = norm(sub(q_, p)); m.box('Brass', p, (.050, .032, .010), .004, U=norm(cross(Y, N)), V=Y, W=N)
    # Schlafrolle
    c = (0, 1.018, .245); m.lathe('Schal', [(0, -.188), (.040, -.188), (.052, -.176), (.052, .176), (.040, .188), (0, .188)], c, X, 28, 45)
    for s in (-1, 1):
        ring(m, 'LederTief', add(c, (s*.105-.011, 0, 0)), X, .046, .0585, .022, 26); m.box('Brass', add(c, (s*.105, .010, .058)), (.030, .022, .008), .003)
        if m.bis(1): m.tube('SchalHell', [add(c, (s*.1885, r*math.cos(a), r*math.sin(a))) for r, a in ((.008+.030*i/30, i/30*TAU*2.2) for i in range(31))], .0026, 5)
    # Seil an der rechten Seite, Flasche links
    if m.bis(1):
        for i in range(3): m.tube('Pelz', [(.166+.013*i, 1.195+(.078-.006*i)*math.cos(a), .238+(.050-.004*i)*math.sin(a)) for a in (TAU*j/26 for j in range(26))], .0085, 7, closed=True)
        m.tube('LederTief', [(.150, 1.268, .238), (.178, 1.290, .238), (.204, 1.268, .238), (.198, 1.250, .238), (.160, 1.250, .238)], .006, 6, closed=True)
        F = (-.186, 0, .236); m.lathe('Tank', [(0, 1.10), (.029, 1.10), (.034, 1.107), (.034, 1.235), (.026, 1.250), (.022, 1.254), (0, 1.254)], F, Y, 22, 45); m.lathe('Rahmen', [(0, 1.250), (.024, 1.250), (.024, 1.276), (.019, 1.282), (0, 1.282)], F, Y, 18, 45); ring(m, 'LederTief', add(F, (0, 1.150, 0)), Y, .031, .0375, .018, 20); m.box('LederTief', (-.158, 1.160, .236), (.026, .030, .030), .006)
# ---------------------------------------------------------------- Handschuhe
def hand(m, s):
    """Handflaeche 'Palm', Fingergelenke und Fingernaehte bleiben das Original des Vertrags."""
    q = 'R' if s > 0 else 'L'; W = f'Joint_Shoulder_{q}/Joint_Elbow_{q}/Joint_Hand_{q}'; m.use(W); p = lambda x, y, z: (s*x, y, z); c = (s*.070, -.047, 0); punkt = lambda mat, o, r, n=16, k=8: m.ball(mat, o, r, n, k)
    punkt('Leder', p(.042, -.005, -.033), (.0345, .0345, .0375), 18, 9); m.lathe('Leder', [(0, .020), (.040, .020), (.052, .034), (.0545, .056), (.0535, .080), (.0545, .135), (0, .135)], c, Z, 28, 50); ring(m, 'LederTief', add(c, (0, 0, .048)), Z, .050, .0585, .015, 28, .003); m.box('Brass', p(.1275, -.047, .0555), (.009, .022, .022), .003)
    if m.bis(1):
        for y in (.022, -.004, -.030): punkt('LederTief', p(.098, y, .046), (.012, .010, .010), 10, 6)
    def glied(a, b, ra, rb): m.tube('Leder', [a, b], rb, 12); punkt('Leder', a, (ra, ra*.96, ra), 12, 8); punkt('Leder', b, (rb*1.02,)*3, 12, 8)
    for i in range(1, 5): m.use(f'{W}/Joint_Finger_{i}'); glied((0, 0, 0), p(-.046, 0, -.018), .0156, .0143); m.use(f'{W}/Joint_Finger_{i}/Joint_Finger_{i}_Tip'); glied((0, 0, 0), p(-.026, 0, -.011), .0146, .0134)
    m.use(f'{W}/Joint_Thumb'); punkt('Leder', p(-.025, .014, -.020), (.032, .024, .021), 16, 8); punkt('Leder', p(-.042, .014, -.023), (.0175, .0185, .0175), 12, 6)
def farbe(mat, pfad): return 'LederTief' if pfad.endswith('Segmented finger fabric') else 'Leder'
def bau(lod, sitzend=False):
    """sitzend ohne Rucksack: er steckte sonst in der Lehne"""
    m = Figur(lod); rumpf(m); kapuze(m); kopf(m); schal(m)
    for s in (-1, 1): aermel(m, s); bein(m, s, sitzend); hand(m, s)
    if not sitzend: rucksack(m)
    return m
if __name__ == '__main__':
    A = [a for a in sys.argv[1:] if a in ('host', 'guest')] or ['host', 'guest']; L = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else [0]
    for l in L:
        for z in ('', '_seated'):
            m = bau(l, bool(z))
            for a in A:
                alt = dict(MATS)
                if a == 'guest': [MATS.__setitem__(k, (v,)+tuple(MATS[k][1:])) for k, v in GAST.items()]
                schreiben(m, os.path.join(HIER, f'{a}{z}_lod{l}.glb'), os.path.join(ALT, f'{a}{z}_lod{l}.glb'), farbe, .92 if z else 0.); MATS.clear(); MATS.update(alt)
