"""Gemeinsame Figur: Host, Gast, Helfer (stehend/sitzend) und Handschuhe. Skelett, Hautgewichte und Handflaeche kommen byte-genau aus dem Vertrag."""
from cozykit import *
import cozykit
from handkit import flake, sweep
def punkt(m, mat, c, r, n=16, k=8): m.ball(mat, c, r, n, k)

def hand(m, W, s, akzent):
    """W = Pfad des Handgelenks; s = +1 rechts, -1 links. Handflaeche 'Palm' bleibt das Original."""
    m.use(W); c = (s*.070, -.047, 0); p = lambda x, y, z: (s*x, y, z)
    punkt(m, 'Leather', p(.042, -.005, -.033), (.0345, .0345, .0375), 18, 9)
    m.lathe('Leather', [(0, .024), (.040, .024), (.052, .036), (.0565, .058), (.0575, .086), (.050, .094), (0, .094)], c, Z, 28, 50)
    ring(m, akzent, add(c, (0, 0, .050)), Z, .054, .0615, .018, 28, .003); m.box('Brass', p(.1285, -.047, .059), (.010, .024, .024), .003)
    m.tube('Fleece', [add(c, (.050*math.cos(a), .050*math.sin(a), .103)) for a in (2*math.pi*i/(18, 12, 8)[m.lod] for i in range((18, 12, 8)[m.lod]))], .0165, 9, closed=True)
    m.lathe('FabricTeal', [(0, .09), (.048, .09), (.048, .104), (0, .104)], c, Z, 20)
    m.disc('Brass', p(.1085, -.012, .032), (s, 0, 0), .0155, .008, .002, 16); m.disc(akzent, p(.1125, -.012, .032), (s, 0, 0), .0105, .0065, .002, 14)
    if m.bis(1):
        for y in (.022, -.004, -.030): punkt(m, 'WoodDark', p(.098, y, .052), (.013, .010, .011), 10, 6)
    for i in range(1, 5):
        m.use(f'{W}/Joint_Finger_{i}'); punkt(m, 'Leather', p(-.025, 0, -.014), (.033, .0138, .025), 14, 8)
        m.use(f'{W}/Joint_Finger_{i}/Joint_Finger_{i}_Tip'); punkt(m, 'WoodDark', p(-.017, 0, -.010), (.023, .013, .018), 14, 8)
    m.use(f'{W}/Joint_Thumb'); punkt(m, 'Leather', p(-.025, .014, -.020), (.032, .024, .021), 16, 8); punkt(m, 'WoodDark', p(-.040, .014, -.023), (.0175, .0185, .0175), 12, 6)

def helm(m, akzent, streifen=1):
    m.use('Joint_Head'); C = (0, .19, 0); r = (.214, .234, .208); g = (.222, .242, .216)
    f = lambda lon, lat, k, q=g: add(C, (q[0]*k*math.sin(lon)*math.cos(lat), q[1]*k*math.sin(lat), -q[2]*k*math.cos(lon)*math.cos(lat)))
    m.ball('Cream', C, r, 44, 24)
    # Visier: gewoelbte Scheibe aus einem Stueck, Glanzbogen in derselben Haut
    n, K = (48, 28, 16)[m.lod], (8, 5, 3)[m.lod]; se = lambda v: math.copysign(abs(v)**(2/3.0), v)
    R = lambda s, k: [f(.97*s*se(math.sin(2*math.pi*i/n)), .085+.415*s*se(math.cos(2*math.pi*i/n)), k) for i in range(n)]
    S = [i/K for i in range(1, K+1)]; m.parts.append((m.cur, 'Visor', [])); mid = f(0, .085, 1.0); L = [R(s, 1.0-.012*s*s) for s in S]; L.append(R(1.0, .93))
    N = lambda p: norm(((p[0]-C[0])/g[0]**2, (p[1]-C[1])/g[1]**2, (p[2]-C[2])/g[2]**2))
    for i in range(n):
        j = (i+1) % n; t = (mid, L[0][i], L[0][j]); m.tri('Visor', t, tuple(map(N, t)))
        for k in range(K):
            q = (L[k][i], L[k+1][i], L[k+1][j], L[k][j]); w = (i+.5)/n; m.quad('VisorHell' if m.bis(1) and K*.56 <= k+1 < K*.86 and .77 < w < .93 else 'Visor', q, tuple(map(N, q)))
    m.tube('Trim', [f(.97*se(math.sin(2*math.pi*i/n)), .085+.415*se(math.cos(2*math.pi*i/n)), .982) for i in range(n)], .0165, 10, closed=True)
    # Kamm in Teamfarbe: einer beim Host, zwei schmale beim Gast (auch ohne Farbsehen zu unterscheiden)
    k = (20, 12, 8)[m.lod]
    for x, w in (((0, .078),) if streifen == 1 else ((-.052, .036), (.052, .036))):
        q = math.sqrt(1-(x/r[0])**2); sweep(m, akzent, [(x, C[1]+(r[1]+.002)*q*math.sin(a), -(r[2]+.002)*q*math.cos(a)) for a in (.86+(math.pi-.60)*i/k for i in range(k+1))], X, w, .020, .45, n=3)
    d = norm((0, .58, -.81)); o = add(C, (0, r[1]*.60, -r[2]*.80)); m.lathe('Trim', [(0, -.01), (.034, -.01), (.034, .016), (.029, .022), (.024, .018), (0, .018)], o, d, 24, 45); m.lathe('Lamp', [(0, .01), (.0245, .01), (.0245, .020), (.014, .027), (0, .029)], o, d, 20, 60)
    for s in (-1, 1):
        m.lathe('Trim', [(0, 0), (.070, 0), (.070, .014), (.064, .020), (0, .020)], (s*.192, .165, .012), (s, 0, 0), 32, 45); m.lathe(akzent, [(0, .015), (.055, .015), (.058, .024), (.050, .036), (.030, .038), (0, .038)], (s*.192, .165, .012), (s, 0, 0), 30, 50); m.disc('Brass', (s*.226, .165, .012), (s, 0, 0), .020, .009, .003, 18)
    m.lathe('Trim', [(0, -.040), (.118, -.040), (.142, -.026), (.146, .0), (.136, .030), (.10, .044), (0, .044)], (0, 0, 0), Y, 32, 50)

def figur(lod, akzent='Orange', hose='FabricTeal', schal='Mustard', y0=0., streifen=1, wurzel='Ground'):
    """y0 = Vertikalversatz des Rumpfes (stehend 0, sitzend -.92)"""
    m = Cozy(lod); m.node(wurzel); Y0 = lambda y: y+y0; P = lambda x, y, z: (x, y+y0, z)
    m.ball(hose, P(0, .905, 0), (.235, .150, .162), 30, 12)
    K = [(.885, .232, .154), (.95, .264, .180), (1.10, .274, .190), (1.25, .270, .187), (1.37, .222, .160), (1.462, .130, .115)]
    haut(m, lambda t: akzent if t > .665 else 'Cream', [(Y0(y), 0, 0, a, b) for y, a, b in K], 6, .013, 40, 2.25)
    def tz(x, y):                                        # Rumpfvorderseite
        for (a, p, q), (b, u, v) in zip(K, K[1:]):
            if a <= y <= b: f = (y-a)/(b-a); rx, rz = p+(u-p)*f, q+(v-q)*f; return -rz*max(0, 1-abs(x/rx)**2.25)**(1/2.25)
        return -.12
    reif(m, 'Fleece', Y0(.893), .236, .158, .029, n=40)
    # Reissverschluss, Traggurte mit Messingschnallen, Ladeanzeige, Tasche
    N = (9, 6, 4)[lod]; V = lambda x0, x1, y0_, y1, d: [P(x0+(x1-x0)*i/N, y0_+(y1-y0_)*i/N, tz(x0+(x1-x0)*i/N, y0_+(y1-y0_)*i/N)-d) for i in range(N+1)]
    sweep(m, 'Trim', V(0, 0, .93, 1.40, .000), X, .022, .016, .4, n=2)
    for s in (-1, 1):
        sweep(m, 'Leather', V(s*.175, s*.125, 1.00, 1.41, .003), X, .046, .020, .4, n=2); z = tz(s*.152, 1.19)-.013; m.box('Brass', P(s*.152, 1.19, z), (.060, .046, .016), .006, U=norm((1, 0, -s*.45)), V=Y, W=norm((s*.45, 0, 1)))
    if m.bis(1):
        z = tz(.0, 1.27); m.box('Leather', P(0, 1.255, z-.004), (.27, .036, .020), .008); m.box('Brass', P(0, 1.255, z-.014), (.058, .046, .016), .006)
        m.disc('Trim', P(.137, 1.315, tz(.137, 1.315)-.004), (.35, .1, -.93), .034, .022, .005, 20); m.disc('Mint', P(.137, 1.315, tz(.137, 1.315)-.013), norm((.35, .1, -.93)), .024, .017, .004, 18)
        m.box('Shade', P(-.090, 1.073, tz(-.09, 1.075)-.0015), (.111, .115, .030), .013, U=norm((1, 0, .22)), V=Y, W=norm((-.22, 0, 1))); m.box(akzent, P(-.091, 1.118, tz(-.09, 1.118)-.010), (.125, .042, .032), .011, U=norm((1, 0, .22)), V=Y, W=norm((-.22, 0, 1)))
    # Schal mit Zipfel
    reif(m, schal, Y0(1.447), .158, .143, .041, n=32, q=12); T = [(-.055, 1.425, -.172), (-.078, 1.375, -.205), (-.090, 1.31, -.217), (-.098, 1.235, -.219)]
    sweep(m, schal, [P(*q) for q in T], X, lambda t: .062+.016*t, .024, .4, n=2); m.box('Cream', P(-.0965, 1.250, -.219), (.081, .014, .029), .005, seg=1); m.box('Cream', P(-.094, 1.278, -.2185), (.079, .012, .029), .005, seg=1); punkt(m, schal, P(-.052, 1.432, -.172), (.043, .036, .032))
    # Rucksack: Leder, Deckel, zwei Gurte, Schlafrolle, Thermosflasche
    m.box('Leather', P(0, 1.225, .210), (.350, .330, .205), .060, seg=4, cs=5); m.box('FabricShade', P(0, 1.343, .222), (.368, .142, .216), .055, seg=4, cs=5)
    for s in (-1, 1): m.box('Trim', P(s*.105, 1.262, .324), (.032, .250, .030), .008); m.box('Brass', P(s*.105, 1.190, .333), (.048, .038, .018), .006)
    if m.bis(1): flake(m, P(0, 1.335, .330), X, Y, Z, .55, 0, akzent)
    m.lathe(schal, [(0, -.200), (.047, -.200), (.056, -.190), (.056, .190), (.047, .200), (0, .200)], P(0, 1.002, .238), X, 26, 45)
    for x in (-.105, .105): ring(m, 'Leather', P(x-.012, 1.002, .238), X, .054, .062, .024, 26)
    if m.bis(1):
        for s in (-1, 1): m.lathe('Cream', [(.022, .196), (.034, .196), (.034, .204), (.022, .204)], P(0, 1.002, .238), (s, 0, 0), 20)
        m.lathe('Tank', [(0, 1.09), (.028, 1.09), (.033, 1.097), (.033, 1.245), (.024, 1.262), (.024, 1.268), (0, 1.268)], P(-.200, 0, .215), Y, 20, 45); m.lathe('Accent', [(0, 1.262), (.027, 1.262), (.027, 1.290), (.022, 1.296), (0, 1.296)], P(-.200, 0, .215), Y, 18, 45); ring(m, 'Leather', P(-.200, 1.15, .215), Y, .031, .038, .022, 20)
    helm(m, akzent, streifen)
    for s, t in ((-1, 'L'), (1, 'R')):
        S = 'Joint_Shoulder_'+t; E = f'{S}/Joint_Elbow_{t}'; m.use(S)
        m.ball(akzent, (0, -.022, 0), (.118, .118, .128), 26, 12)
        haut(m, 'Cream', [(-.02, 0, 0, .088, .094), (-.10, 0, 0, .110, .116), (-.20, 0, 0, .106, .111), (-.28, 0, 0, .092, .096), (-.322, 0, 0, .072, .076)], 3, .011, 26)
        m.box(akzent, (s*.108, -.165, 0), (.016, .062, .062), .007) if lod == 0 else None
        m.use(E); haut(m, 'Cream', [(.020, 0, 0, .066, .068), (-.03, 0, -.004, .088, .090), (-.10, s*.024, 0, .094, .096), (-.155, s*.054, .020, .078, .080), (-.205, s*.070, .034, .056, .056)], 3, .010, 26)
        hand(m, f'{E}/Joint_Hand_{t}', s, akzent)
        H = 'Joint_Hip_'+t; G = f'{H}/Joint_Knee_{t}'; m.use(H)
        haut(m, hose, [(.03, 0, 0, .100, .106), (-.06, 0, 0, .124, .134), (-.20, 0, 0, .125, .132), (-.33, 0, 0, .112, .118), (-.42, 0, 0, .092, .098)], 4, .011, 28)
        m.use(G); m.ball(hose, (0, 0, 0), (.104, .104, .108), 24, 10); m.ball(akzent, (0, -.004, -.078), (.070, .082, .052), 20, 10)
        haut(m, hose, [(-.01, 0, 0, .092, .096), (-.08, 0, 0, .108, .113), (-.16, 0, 0, .106, .110), (-.24, 0, 0, .088, .092)], 2, .011, 26)
        # Stiefel mit umlaufendem Rahmen und Fellrand
        O = dict(O=(0, 0, 0), U=X, V=Z, W=Y); um = lambda k: fillet([(-.098+k, .085-k, .06), (-.116+k, -.10, .10), (-.106+k, -.253+k, .085), (.106-k, -.253+k, .085), (.116-k, -.10, .10), (.098-k, .085-k, .06)], 0, 6)
        m.extr('Sole', um(0), -.483, -.436, bevel=.010, seg=2, **O); m.extr('Cream', um(.004), -.442, -.421, bevel=.006, seg=2, **O)
        haut(m, 'Leather', [(-.425, 0, -.083, .104, .160), (-.385, 0, -.084, .110, .165), (-.335, 0, -.066, .104, .143), (-.290, 0, -.030, .098, .112), (-.250, 0, -.004, .096, .100), (-.205, 0, 0, .092, .096)], 0, 0, 30, 2.3, 3)
        m.ball('WoodDark', (0, -.398, -.150), (.106, .050, .097), 26, 10); reif(m, 'Fleece', -.208, .090, .094, .0255, n=28)
        sweep(m, 'Trim', oval(-.292, .102, .116, (28, 16, 10)[lod], 0, -.032), Y, .028, .014, .4, True, 2); m.box('Brass', (s*.104, -.292, -.032), (.014, .040, .040), .005)
    return m
def farbe(mat, pfad):
    e = pfad.split('/')[-1]
    if e == 'Flexible elbow sleeve': return 'Cream'
    if e == 'Segmented finger fabric': return 'WoodDark'
    return {'cozy_deep_teal': 'WoodDark', 'cozy_petrol': 'Mustard', 'cozy_apricot': 'Accent'}.get(mat, 'Leather')
K = dict(behalte=lambda p, n: n['name'] == 'Palm', farbe=farbe)
