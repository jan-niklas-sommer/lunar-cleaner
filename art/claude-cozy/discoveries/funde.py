"""Die sieben Fundstuecke. python -B funde.py [filter ...] [--lod N]"""
import concurrent.futures as cf
from fundkit import *
from fundkit import _n
tau = 2*math.pi
# ---------------------------------------------------------------- 1 Fossil
def ammonit(m, c, R, dreh, lage=.22, mat='Knochen'):
    """Ammonit liegt halb im Gestein; R = Aussenradius"""
    g, W, q = 2.25, 2.7, .41; c1 = R/(1+q); N = 24; b = lambda w: c1*g**((w-W*tau)/tau)
    def r(t, w):
        if m.lod > 1: return 1.
        a = (t*W*tau*N/tau) % 1; return 1+.20*(math.sin(math.pi*a)-.62)*min(1, t/.15)*(.45+.55*max(0, math.sin(w)))
    K = [(c[0]+b(w)*math.cos(w+dreh), c[1]+b(w)*q*lage, c[2]+b(w)*math.sin(w+dreh), b(w)*q, b(w)*q*.72) for w in [W*tau*k/64 for k in range(65)]]
    s = Schlauch(K); s.hoch = Y; aus = 1 if dot(s.rahmen(.5)[1], sub(s.rahmen(.5)[0], c)) > 0 else -1; rr = r if aus > 0 else (lambda t, w: r(t, -w))
    s.bauen(m, mat if m.lod > 1 else lambda t, w: 'KnochenTief' if min((t*W*N) % 1, 1-(t*W*N) % 1) < .13 else mat, 22, (int(W*N*6/.72), int(W*N*4/.42), 210)[m.lod], (True, False), rr, 50)
    o, S, H, T, a, h = s.rahmen(1); e = 1.13; m.tube('KnochenTief', [add(o, add(mul(S, math.sin(w)*a*.97), mul(H, math.cos(w)*h*.97))) for w in [tau*i/_n(26, 10) for i in range(_n(26, 10))]], a*.13, 8, closed=True)
    ell(m, 'Russ', add(o, mul(T, a*.02)), (a*.86, h*.86, a*.10), S, H, 18, 6)
def trilobit(m, c, l, dreh):
    F = (math.sin(dreh), 0, math.cos(dreh)); S = cross(Y, F); P = lambda s, y, f: add(c, add(add(mul(S, s*l), (0, y*l, 0)), mul(F, f*l)))
    ell(m, 'KnochenTief', P(0, .03, 0), (.30*l, .13*l, .46*l), S, Y, 18, 8); ell(m, 'Knochen', P(0, .07, .33), (.35*l, .17*l, .20*l), S, Y, 20, 8); ell(m, 'Knochen', P(0, .09, -.02), (.095*l, .165*l, .42*l), S, Y, 12, 8); ell(m, 'Knochen', P(0, .05, -.40), (.19*l, .11*l, .12*l), S, Y, 14, 6)
    for k in range(8 if m.lod == 0 else 5):
        f = .13-.50*k/(8 if m.lod == 0 else 5); b = .335*math.sqrt(max(.1, 1-(f/.62)**2)); m.tube('Knochen', [P(-b, .015, f-.05), P(-b*.55, .145, f), P(0, .205, f+.01), P(b*.55, .145, f), P(b, .015, f-.05)], .028*l, 8, .12*l)
    for s in (-1, 1): m.ball('Russ', P(s*.17, .20, .36), .045*l, 12, 8); m.tube('Knochen', [P(s*.30, .06, .30), P(s*.40, .04, .05), P(s*.37, .03, -.16)], .026*l, 8, .1*l)
def fossil(lod):
    """Schieferplatte mit grossem Ammoniten, Jungtier und Trilobit"""
    m = Fund(lod); m.use('Untergrund'); platte(m, 'FelsBlau', umriss(4, 11, .87, .80, .10), 0, .075, .06, .02); platte(m, 'Fels', umriss(9, 12, .80, .73, .10, .01, .01), .062, .118, .05, .016); platte(m, 'SedimentHell', umriss(14, 13, .74, .66, .09), .106, .156, .05, .014)
    platte(m, 'FelsBlau', umriss(6, 6, .19, .13, .2, -.50, .44), .14, .205, .03, .014); platte(m, 'Fels', umriss(8, 5, .12, .09, .2, -.52, .45), .19, .235, .02, .012)
    for x, z, r, h, a, b in ((-.60, -.40, .034, .15, -.35, -.25), (-.655, -.32, .026, .10, -.6, .15), (-.53, -.47, .026, .11, .1, -.55), (-.565, -.41, .02, .07, -.4, -.4)): kristall(m, 'Crystal', (x, .108, z), norm((a, 1, b)), r, h)
    moos(m, (.58, .112, .40), .13, 3); moos(m, (.70, .07, .24), .085, 5, mat='Meadow'); moos(m, (-.36, .15, .56), .075, 8)
    for x, z, r in ((.76, -.28, .045), (.70, -.40, .03), (-.80, .10, .035)): ell(m, 'FelsWarm', (x, .07, z), (r, r*.7, r*.9), n=12, rings=7, amp=.12, seed=int(x*100))
    m.use('Ground'); ammonit(m, (-.13, .15, .03), .50, .9); ammonit(m, (.50, .150, .12), .125, 2.4); trilobit(m, (.40, .152, -.31), .31, 2.5)
    if m.bis(1):                                                      # Farnabdruck
        a, b = (-.10, .156, -.47), (.16, .156, -.60); D = norm(sub(b, a)); S = cross(Y, D); m.tube('TankDeep', [a, b], .006, 6)
        for k in range(8):
            for s in (-1, 1): ell(m, 'TankDeep', add(mix(a, b, .1+.1*k), mul(add(mul(S, s), mul(D, .55)), .030*(1-k*.075))), (.038*(1-k*.08), .006, .011), norm(add(mul(S, s), mul(D, .55))), Y, 8, 4)
    return m
# ---------------------------------------------------------------- 2 Dinosaurier
def dinosaur(lod):
    """Schlafendes Raubsaurier-Skelett auf Sandstein, mit Nest"""
    m = Fund(lod); T = .15; m.use('Untergrund'); platte(m, 'Sediment', umriss(3, 15, 1.80, 1.06, .05, -.02, 0), 0, .085, .10, .025); platte(m, 'SedimentHell', umriss(11, 16, 1.72, .95, .05, -.02, 0), .07, T, .09, .022)
    for x, z, r, s in ((-1.25, .66, .11, 1), (1.42, .42, .10, 2), (-.62, -.84, .07, 3), (1.05, -.72, .06, 4)): ell(m, 'FelsWarm', (x, T, z), (r, r*.6, r*.85), n=14, rings=8, amp=.13, seed=s)
    moos(m, (-1.36, T, .54), .11, 3); moos(m, (1.30, T-.01, .56), .13, 5); moos(m, (.80, T, -.74), .10, 6, mat='Meadow'); [blume(m, (x, T+.055, z), Y, .035) for x, z in ((-1.38, .52), (1.31, .56), (.81, -.75))]
    m.use('Ground'); K = [(-.98, .53, 0, 0, 0), (-.80, .66, 0, 0, 0), (-.50, .67, .01, 0, 0), (-.12, .69, .02, 0, 0), (.25, .63, .03, 0, 0), (.55, .47, .03, 0, 0), (.86, .31, 0, 0, 0), (1.12, .225, -.12, 0, 0), (1.27, .20, -.32, 0, 0), (1.24, .185, -.54, 0, 0)]; W = Schlauch(K); n = 27
    Schlauch([(*k[:3], r, r) for k, r in zip(K, (.04, .04, .042, .045, .045, .04, .03, .022, .015, .008))]).bauen(m, 'KnochenTief', 10, 40)
    for i in range(n):                                                # Wirbel mit Dornfortsatz
        t = (i+.5)/n; c, S, H, A, *_ = W.rahmen(t); r = .068*(1-max(0, t-.45)*1.45)*(1-.25*max(0, .15-t)/.15); l = .036*(1-.45*max(0, t-.5)); m.lathe('Knochen', [(0, -l), (r*.92, -l), (r, -l*.6), (r*.80, 0), (r, l*.6), (r*.92, l), (0, l)], c, A, 18, 60)
        if t < .80: h = (.12 if .16 < t < .55 else .075)*(1-max(0, t-.5)*1.7); Schlauch([(*add(c, mul(H, r*.7)), .016, .026), (*add(c, add(mul(H, r+h*.6), mul(A, .014))), .014, .024), (*add(c, add(mul(H, r+h), mul(A, .026))), .013, .020)], A).bauen(m, 'Knochen', 10, 5)
        if m.bis(0) and .1 < t < .7: [ell(m, 'Knochen', add(c, mul(S, s*r)), (.045*(1-t*.5), .014, .018), S, H, 10, 5) for s in (-1, 1)]
    for i in range(9):                                                # Rippenkorb
        t = .235+.0315*i; c, S, H, A, *_ = W.rahmen(t); w = (.24, .30, .345, .365, .37, .355, .32, .275, .22)[i]; u = (.30, .20, .165, .16, .16, .165, .20, .27, .34)[i]
        for s in (-1, 1): Schlauch([(*add(c, mul(S, s*.05)), .024, .024), (c[0]+.01, c[1]-.02, c[2]+s*w*.66, .026, .024), (c[0]+.035, c[1]-.17, c[2]+s*w, .025, .022), (c[0]+.05, (c[1]+u)/2-.05, c[2]+s*w*.99, .022, .02), (c[0]+.045, u+.012, c[2]+s*w*.72, .018, .016), (c[0]+.03, u, c[2]+s*w*.50, .013, .012)], X).bauen(m, 'Knochen', 10, 16)
    # Schaedel ruht mit dem Kinn auf dem Stein
    q = Schlauch([(-.93, .50, 0, .11, .11), (-1.0, .52, 0, .20, .185), (-1.11, .525, 0, .232, .205), (-1.24, .495, 0, .205, .175), (-1.38, .455, 0, .165, .140), (-1.52, .43, 0, .145, .118), (-1.64, .415, 0, .12, .095), (-1.70, .405, 0, .085, .07)], e=2.5).bauen(m, 'Knochen', 30, 34)
    u = Schlauch([(-1.0, .30, 0, .13, .075), (-1.12, .245, 0, .165, .072), (-1.3, .222, 0, .145, .060), (-1.5, .212, 0, .125, .052), (-1.66, .212, 0, .095, .045)], e=2.4); u.bauen(m, 'Knochen', 24, 18)
    for s in (-1, 1):
        m.tube('Knochen', [(-1.02, .42, s*.185), (-1.0, .33, s*.165), (-1.05, .27, s*.14)], .035, 10, .05)
        for t, g, r, mat in ((.335, 62, .072, 'Russ'), (.555, 68, .042, 'Russ'), (.88, 58, .020, 'Russ')):
            p, N = q.punkt(t, -s*g); U = norm(cross(Y, N)); V = cross(N, U); ell(m, mat, add(p, mul(N, -.012)), (r, r*.95, .024), U, V, 20, 8)
            m.tube('Knochen', [add(p, add(mul(U, r*1.04*math.cos(a)), mul(V, r*1.0*math.sin(a)))) for a in [tau*i/_n(24, 9) for i in range(_n(24, 9))]], r*.20+.004, 8, closed=True)
        p, N = q.punkt(.27, -s*36); ell(m, 'Knochen', p, (.075, .032, .035), X, N, 14, 7)          # Brauenwulst
        for k in range(9 if m.bis(1) else 5):
            x = -1.17-.055*k*(1 if m.bis(1) else 1.8); t = min((x+.93)/-.77, .97); t = min(range(200), key=lambda i: abs(q.rahmen(i/199)[0][0]-x))/199; p, N = q.punkt(t, -s*118); l = .075 if k % 2 == 0 else .058; m.lathe('Cream', [(0, -.02), (.0185, -.02), (.0185, .01), (.013, l*.65), (.005, l), (0, l)], p, norm((0, -1, s*.10)), 10, 60)
    [m.lathe('Cream', [(0, -.02), (.014, -.02), (.014, .008), (.004, .05), (0, .05)], add(u.punkt(.99, s*30)[0], (.01, 0, 0)), Y, 8, 60) for s in (-1, 0, 1)]
    for s in (-1, 1):                                                 # Becken, Beine, Arme
        m.extr('Knochen', fillet([(.20, .60), (.36, .72), (.54, .60), (.52, .47), (.40, .42), (.27, .47)], .06, 4), s*.085, s*.125, bevel=.015)
        h, k, f = (.42, .52, s*.14), (.10, .33, s*.47), (.50, .215, s*.60); m.ball('Knochen', h, .055, 16, 10); knochen(m, h, k, .040); knochen(m, k, f, .032); [ell(m, 'Knochen', add(k, (-.02, .02, 0)), (.045, .045, .04), n=14, rings=8)]; z = (.30, .185, s*.66); knochen(m, f, z, .026, 1.3)
        for w in (-.42, 0, .42):
            d = norm((-math.cos(w), 0, s*.12+math.sin(w))); e = add(z, mul(d, .13)); knochen(m, z, e, .017, 1.35); Schlauch([(*e, .016, .018), (*add(e, add(mul(d, .035), (0, .008, 0))), .013, .014), (*add(e, add(mul(d, .075), (0, -.012, 0))), .003, .003)]).bauen(m, 'KnochenTief', 10, 6)
        Schlauch([(-.36, .64, s*.13, .045, .014), (-.48, .56, s*.19, .036, .015), (-.60, .47, s*.17, .05, .02)], Z).bauen(m, 'Knochen', 14, 10); a, b, c = (-.58, .47, s*.18), (-.44, .31, s*.40), (-.68, .20, s*.44); knochen(m, a, b, .024); knochen(m, b, c, .019)
        for w in (-.3, .35): d = norm((-math.cos(w), 0, math.sin(w))); Schlauch([(*c, .013, .013), (*add(c, add(mul(d, .06), (0, .01, 0))), .012, .012), (*add(c, add(mul(d, .12), (0, -.03, 0))), .003, .003)]).bauen(m, 'KnochenTief', 8, 8)
    c = (1.02, T, .40); z = random.Random(5)                            # Nest mit Eiern
    for k in range(3 if m.bis(1) else 2): m.tube('WoodDark' if k % 2 else 'Wood', [add(c, ((.215-.02*k)*math.cos(a)*(1+.05*math.sin(3*a+k)), .018+.022*k, (.19-.018*k)*math.sin(a)*(1+.05*math.sin(4*a+k)))) for a in [tau*i/_n(30, 10) for i in range(_n(30, 10))]], .026, 8, closed=True)
    for x, zz, w, mat in ((-.075, .03, .5, 'Bauch'), (.06, .06, -.4, 'Mint'), (.02, -.075, 1.2, 'Bauch')):
        A = norm((math.cos(w), .75, math.sin(w))); o = add(c, (x, .062, zz)); m.lathe('Cream' if mat == 'Bauch' else 'Tank', [(.071*math.sin(a)*(1-.12*math.cos(a)), -.088*math.cos(a)) for a in [math.pi*i/16 for i in range(17)]], o, A, 20, 80)
        if m.bis(0): [ell(m, 'KnochenTief', add(o, mul(d, .955/math.sqrt((1-dot(d, A)**2)/.071**2+dot(d, A)**2/.088**2))), (.012, .006, .010), norm(cross(d, Y)), d, 8, 4) for d in [norm((z.uniform(-1, 1), z.uniform(.1, 1), z.uniform(-1, 1))) for _ in range(6)]]
    return m
# ---------------------------------------------------------------- 3 Riesenkreatur
def tanne(m, c, h, N=Y):
    m.lathe('WoodDark', [(0, -.03), (.018, -.03), (.014, h*.4), (0, h*.4)], c, N, 8, 60)
    for k in range(3): r = h*(.34-.085*k); y = h*(.22+.235*k); m.lathe('Nadel', [(0, y+.01), (r*.75, y-.006), (r, y+.008), (r*.62, y+h*.13), (.004, y+h*(.33 if k < 2 else .31)), (0, y+h*(.33 if k < 2 else .31))], c, N, 14, 60)
def giant_creature(lod):
    """Schlafender Wanderberg: sanftes Riesentier mit Kiemenfedern, auf dessen Ruecken ein Waeldchen waechst"""
    m = Fund(lod); top = lambda x, z, h, b: (x, h*.42, z, b, h*.58); K = [(-1.84, .205, -.36, .008, .008), (-1.81, .205, -.36, .18, .13), (-1.735, .215, -.36, .31, .225), top(-1.60, -.36, .555, .42), top(-1.40, -.34, .70, .55), top(-1.12, -.28, .845, .67), top(-.72, -.12, .94, .74), top(-.25, .10, 1.03, .88), top(.25, .22, 1.04, .90), top(.72, .18, .88, .74), top(1.12, -.04, .62, .50), top(1.42, -.38, .42, .31), top(1.50, -.76, .30, .20), top(1.34, -1.06, .24, .14)]
    k = Schlauch(K, e=2.15, boden=0.); g = lambda t, w: 'Bauch' if 110 < w < 250 else 'Haut'; k.bauen(m, g, 44, 78, crease=80); alt = k.punkt; k.punkt = lambda t, a, r=1.: alt((t*10+3)/13, a, r)
    P = lambda t, a, h=0.: (lambda p, n: (add(p, mul(n, h)), n))(*k.punkt(t, a))
    for s in (-1, 1):
        c = [P(.115+.040*(i/12*2-1), s*(66+9*(1-(i/12*2-1)**2)), .002)[0] for i in range(13)]; m.tube('Trim', c, .017, 10)
        if m.bis(1): [m.tube('Trim', [c[i], add(add(c[i], mul(P(.115, s*70)[1], .035)), (0, -.035, 0))], .009, 7) for i in (2, 5, 8)]
        p, n = P(.075, s*84); ell(m, 'Wange', add(p, mul(n, -.006)), (.085, .06, .018), norm(cross(Y, n)), cross(n, norm(cross(Y, n))), 18, 6)
        p, n = P(.0, s*30); ell(m, 'HautTief', p, (.022, .015, .012), Z, n, 10, 5)
        for j, (t, a, l) in enumerate(((.225, 38, .34), (.250, 56, .38), (.270, 74, .32))):          # Kiemenfedern
            p, n = P(t, s*a, -.03); d = norm(add(n, (.55, (.45, .10, -.10)[j], 0))); q = [p, add(p, mul(d, l*.5)), add(add(p, mul(d, l)), (.05, -.03, 0))]; F = Schlauch([(*q[0], .036, .036), (*q[1], .030, .030), (*q[2], .014, .014)], X if abs(d[0]) < .7 else Y); F.bauen(m, 'Kieme', 12, 12)
            for i in range(7 if m.bis(1) else 0):
                f = .28+.105*i; o, S, H, A, *_ = F.rahmen(f)
                for e in (-1, 1): D = norm(add(mul(H, e), mul(A, .55))); ell(m, 'Kieme' if i % 2 else 'Wange', add(o, mul(D, .045)), (.078*(1-.35*f), .016, .020), D, S, 10, 5)
    m.tube('Trim', maul(k), .013, 9)
    for t, a, r in ((.31, 52, .07), (.345, 66, .05), (.36, 44, .045), (.62, 48, .075), (.655, 62, .055), (.68, 38, .05), (.80, 40, .04), (.84, 55, .03)):       # Tupfen
        for s in (-1, 1): p, n = P(t, s*a); ell(m, 'HautTief', add(p, mul(n, -.004)), (r, .016, r*.8), norm(cross(n, Y)), n, 16, 6)
    # Pfoten
    for q, zeh in (([(-.80, .26, -.72, .20, .20), (-1.12, .17, -.96, .17, .16), (-1.42, .125, -.98, .17, .125)], (-1, 0, .05)), ([(-.62, .26, .52, .20, .20), (-.95, .17, .70, .17, .16), (-1.24, .125, .64, .17, .125)], (-1, 0, -.15)), ([(.55, .30, .84, .26, .26), (.30, .18, 1.10, .20, .17), (.02, .125, 1.15, .17, .125)], (-1, 0, .1)), ([(.66, .28, -.42, .24, .24), (.48, .18, -.74, .19, .17), (.22, .125, -.84, .17, .125)], (-1, 0, -.1))):
        Schlauch(q, boden=.004).bauen(m, 'Haut', 22, 16); d = norm(zeh); S = cross(Y, d); [ell(m, 'Bauch', add(add(q[-1][:3], mul(d, .13-.03*abs(j))), add(mul(S, j*.105), (0, -.03, 0))), (.075, .072, .058), d, Y, 14, 8, .006+.002*abs(j)) for j in (-1, 0, 1)]
    c, S, H, A, *_ = k.rahmen(1)                                         # Schwanzflosse
    for s in (-1, 1): D = norm(add(mul(A, .75), mul(S, s*.9))); ell(m, 'Kieme', add(add(c, mul(D, .15)), (0, -.02, 0)), (.21, .035, .105), D, Y, 18, 8)
    # Garten auf dem Ruecken
    for t, a, r, i in ((.36, -8, .22, 1), (.44, 12, .30, 2), (.52, -10, .32, 3), (.60, 8, .27, 4), (.68, -4, .20, 5), (.75, 3, .13, 6), (.48, 34, .15, 7), (.56, -36, .16, 8)): p, n = P(t, a, -.012); moos(m, p, r, i, n, 'Moos' if i % 3 else 'Meadow', .20)
    for t, a, h in ((.445, 12, .26), (.50, -9, .23), (.545, 10, .20), (.61, 4, .27), (.365, -7, .17)): p, n = P(t, a, .03); tanne(m, p, h, norm(add(n, (0, 2.5, 0))))
    for t, a, l in ((.29, 0, .10), (.70, -6, .12), (.76, 4, .10), (.815, 0, .085), (.86, 0, .065)): p, n = P(t, a, -.01); kristall(m, 'Crystal', p, norm(add(n, (.45, .3, 0))), l*.42, l*1.5); kristall(m, 'Crystal', add(p, (.02, 0, .06)), norm(add(n, (.2, 0, .8))), l*.28, l*.95)
    for t, a, i in ((.42, 27, 0), (.47, -22, 1), (.575, 27, 2), (.64, -17, 0), (.55, -27, 1), (.37, 10, 2)): p, n = P(t, a, .045); blume(m, p, n, .042, ('Mustard', 'Cream', 'Kieme')[i], 'Bauch' if i == 0 else 'Mustard')
    for t, a, h in ((.475, 24, .085), (.488, 29, .06), (.59, -20, .08)):
        p, n = P(t, a, .02); m.lathe('Bauch', [(0, -.02), (.014, -.02), (.011, h), (0, h)], p, norm(add(n, Y)), 9, 60); m.lathe('Paint', [(0, h-.004), (.040, h-.004), (.044, h+.006), (.030, h+.032), (0, h+.042)], p, norm(add(n, Y)), 14, 60)
    return m
def maul(k):
    """leichtes Laecheln rund um die Schnauze"""
    o = {0: (-1.846, .203, -.36)}
    for s in (-1, 1):
        for v in (-.29, -.26, -.22, -.18, -.14, -.10, -.06, -.02, .02, .05, .08):
            y = .185+.105*((v+.3)/.38)**2.2; g = min(range(400, 1300), key=lambda d: abs(k.punkt(v, s*d/10)[0][1]-y))/10; o[s*(v+1)] = k.punkt(v, s*g, 1.002)[0]
    return [o[q] for q in sorted(o)]
# ---------------------------------------------------------------- 4 Schatz
def muenze(m, c, N, r=.030, h=.008, mat='Gold'):
    if m.lod: m.lathe(mat, [(0, 0), (r, 0), (r, h), (0, h)], c, N, 14 if m.lod == 1 else 9, 50)
    else: m.lathe(mat, [(0, .001), (r*.76, .001), (r*.82, 0), (r*.95, 0), (r, h*.25), (r, h*.75), (r*.95, h), (r*.82, h), (r*.76, h-.0012), (0, h-.0012)], c, N, 20, 50); m.lathe('Brass', [(0, h*.5), (r*.34, h*.5), (r*.30, h+.0010), (0, h+.0010)], c, N, 8, 50)
def treasure(lod):
    """Holztruhe mit offenem Deckel, randvoll mit Gold, Edelsteinen, Krone und Schatzkarte"""
    m = Fund(lod); z = random.Random(7); B, V, H = .455, -.265, .235; t = .032                   # halbe Breite, Vorderkante, Rueckkante
    for y0, y1, f in ((.030, .122, 'Wood'), (.126, .214, 'Holz2'), (.218, .305, 'Wood')):          # Bohlenwaende, Fugen offen
        ym, h = (y0+y1)/2, y1-y0
        for q in (V+t/2, H-t/2): m.box(f, (0, ym, q), (2*B-.004, h, t), .008)
        for q in (-B+t/2, B-t/2): m.box('Holz2' if f == 'Wood' else 'Wood', (q, ym, (V+H)/2), (t, h, H-V-2*t+.004), .008)
    m.box('WoodDark', (0, .045, (V+H)/2), (2*B-.05, .05, H-V-.05), .006); m.box('WoodDark', (0, .165, (V+H)/2), (2*B-2*t+.012, .23, H-V-2*t+.012), .004) if lod == 2 else None
    for q in (V+t+.003, H-t-.003): m.box('WoodDark', (0, .165, q), (2*B-2*t, .25, .008), .002)      # Innenfutter schliesst die Fugen
    for q in (-B+t+.003, B-t-.003): m.box('WoodDark', (q, .165, (V+H)/2), (.008, .25, H-V-2*t), .002)
    for sx in (-1, 1):                                                 # Kufen, Eckbeschlaege, Bandeisen, Tragegriff
        for zz in (V, H):
            sz = -1 if zz == V else 1; m.box('Brass', (sx*(B-.035), .168, zz+sz*.004), (.085, .29, .014), .005); m.box('Brass', (sx*(B+.004), .168, zz-sz*.038), (.014, .29, .085), .005); m.box('WoodDark', (sx*(B-.055), .016, zz-sz*.045), (.10, .032, .10), .010)
            if m.bis(0): [schraube(m, (sx*(B-.035), y, zz+sz*.011), (0, 0, sz), .009, .005) for y in (.06, .275)]+[schraube(m, (sx*(B+.011), y, zz-sz*.045), (sx, 0, 0), .009, .005) for y in (.06, .275)]
        m.box('Brass', (sx*.20, .168, V-.004), (.052, .285, .013), .005); m.box('Brass', (sx*.20, .168, H+.004), (.052, .285, .013), .005); [schraube(m, (sx*.20, y, V-.010), (0, 0, -1), .009, .005) for y in (.06, .17, .28)]
        for q in (-.09, .06): m.disc('Brass', (sx*(B-.002), .20, q), (sx, 0, 0), .026, .024, .006, 16)
        m.tube('Leather', [(sx*(B+.014), .20, -.09), (sx*(B+.040), .17, -.075), (sx*(B+.044), .135, -.04), (sx*(B+.044), .135, .01), (sx*(B+.040), .17, .045), (sx*(B+.014), .20, .06)], .013, 10, .02)
    m.box('Steel', (0, .235, V-.007), (.13, .125, .020), .010); m.disc('Dark', (0, .235, V-.0165), (0, 0, -1), .014, .003, .001, 14); m.box('Dark', (0, .212, V-.0175), (.011, .034, .004), .001); [schraube(m, (x, y, V-.017), (0, 0, -1), .008, .004, 'Brass') for x in (-.050, .050) for y in (.188, .282)]
    # Deckel am Scharnier, 40 Grad offen
    m.node('Deckel', 'Ground', (0, .309, H-.004), quat(X, math.radians(40))); L = .506; bo = lambda k: (-L/2+math.cos(k)*L/2, .035+math.sin(k)*.105); n = 7
    for k in range(n):
        a, b = bo(math.pi*k/n), bo(math.pi*(k+1)/n); D = norm((0, b[1]-a[1], b[0]-a[0])); l = math.dist(a, b); N = cross(D, X); N = N if dot(N, (0, (a[1]+b[1])/2-.03, (a[0]+b[0])/2+L/2)) > 0 else mul(N, -1); c = (0, (a[1]+b[1])/2, (a[0]+b[0])/2); m.box(('Wood', 'Holz2')[k % 2], add(c, mul(N, -.013)), (2*B-.004, l-.003, .026), .006, U=X, V=D, W=N)
    prof = [bo(math.pi*k/n) for k in range(n+1)]; innen = [(-L/2+(p[0]+L/2)*.93, .035+(p[1]-.035)*.86) for p in prof]
    for sx in (-1, 1): m.extr('WoodDark', innen+[(-L/2-L/2*.93, .004), (-L/2+L/2*.93, .004)], sx*(B-.040), sx*(B-.006), (0, 0, 0), Z, Y, X, bevel=.004)
    kr = [(-L/2+(p[0]+L/2)*.83, .035+(p[1]-.035)*.60) for p in prof]; m.extr('Accent', [(-L/2+(p[0]+L/2)*.86, .035+(p[1]-.035)*.66) for p in prof]+kr[::-1], -B+.035, B-.035, (0, 0, 0), Z, Y, X, bevel=.002)
    for y, q in ((.018, -.013), (.018, -L+.013)): m.box('WoodDark', (0, y, q), (2*B-.004, .036, .026), .006)
    for x, w in ((-.20, .052), (.20, .052), (-B+.030, .062), (B-.030, .062)):
        G = [(x, .035+(p[1]-.035)*1.05, -L/2+(p[0]+L/2)*1.022) for p in [bo(math.pi*k/16) for k in range(17)]]; sweep(m, 'Brass', [(x, .004, G[0][2])]+G+[(x, .004, G[-1][2])], X, w, .012, .3); [schraube(m, (x, g[1]+.004, g[2]), norm((0, g[1]-.02, g[2]+L/2)), .009, .005) for g in (G[3], G[8], G[13])]
    m.tube('WoodDark', [(-B+.012, -.001, -.004), (B-.012, -.001, -.004)], .0125, 10)
    for x in (-.20, .20): m.tube('Steel', [(x-.045, -.002, .008), (x+.045, -.002, .008)], .014, 12)
    m.box('Steel', (0, .015, -L-.005), (.075, .085, .014), .006); m.disc('Brass', (0, -.012, -L-.010), (0, 0, -1), .015, .012, .004, 14); m.use('Ground')
    # Inhalt: Hoehe des Goldhaufens
    hf = lambda x, q: .285+.075*math.exp(-((x+.03)/.26)**2-((q-.03)/.17)**2)+.010*math.sin(17*x)*math.cos(19*q)
    nx, nz = _n(26, 9), _n(16, 6); X0, Z0 = B-t-.004, (V+t+.004, H-t-.004); R = [[(-X0+2*X0*i/nx, hf(-X0+2*X0*i/nx, Z0[0]+(Z0[1]-Z0[0])*j/nz), Z0[0]+(Z0[1]-Z0[0])*j/nz) for i in range(nx+1)] for j in range(nz+1)]; m.loft('Gold', [r+[(X0, .20, r[0][2]), (-X0, .20, r[0][2])] for r in R], 60)
    belegt = [(-.27, .05, .10), (.24, .05, .12), (.02, -.10, .035), (-.10, -.12, .035), (.12, -.13, .03), (-.05, .06, .035)]
    for i in range((120, 60, 26)[lod]):
        x, q = z.uniform(-X0+.04, X0-.04), z.uniform(Z0[0]+.035, Z0[1]-.035); w = z.uniform(0, 6.3); s = z.uniform(.12, .75); g = z.uniform(0, 1)
        if any(math.hypot(x-a, q-b) < r for a, b, r in belegt): continue
        muenze(m, (x, hf(x, q)-.004+.006*g, q), norm((math.cos(w)*s, 1, math.sin(w)*s)), z.uniform(.026, .033))
    for x, q, r, mat, a in ((.02, -.10, .040, 'Rubin', (.2, 1, -.5)), (-.10, -.12, .034, 'Saphir', (-.3, 1, -.4)), (.12, -.13, .030, 'Crystal', (.1, 1, -.6)), (-.05, .06, .036, 'Crystal', (-.1, 1, -.2))): stein(m, mat, (x, hf(x, q)+r*.45, q), r, norm(a))
    # Krone rechts, Kelch links
    c = (.24, hf(.24, .05)+.012, .05); A = norm((.16, 1, -.30)); U = norm(cross(A, Z)); W = cross(U, A); r = .082; ring(m, 'Gold', c, A, r-.008, r, .034, 34, .003); [m.lathe('Brass', [(r-.004, y), (r+.006, y), (r+.008, y+.005), (r+.006, y+.010), (r-.004, y+.010)], c, A, 30, 60) for y in (-.002, .029)]; m.lathe('Accent', [(0, .008), (r-.006, .008), (r-.012, .042), (r*.55, .066), (0, .072)], c, A, 24, 70)
    for i in range(7):
        a = tau*i/7; D = add(mul(U, math.cos(a)), mul(W, math.sin(a))); o = add(c, add(mul(D, r-.004), mul(A, .034))); S = cross(A, D); m.extr('Gold', [(-.026, -.006), (.026, -.006), (.016, .022), (.004, .058), (-.004, .058), (-.016, .022)], -.004, .004, o, S, A, D, bevel=.002); m.ball('Perle' if i % 2 else 'Rubin', add(o, mul(A, .063)), .0105, 12, 8); a += tau/14; D = add(mul(U, math.cos(a)), mul(W, math.sin(a))); ell(m, ('Saphir', 'Crystal')[i % 2], add(c, add(mul(D, r), mul(A, .018))), (.010, .010, .006), cross(A, D), A, 10, 6) if m.bis(1) else None
    c = (-.27, hf(-.27, .05)-.004, .05); A = norm((-.10, 1, -.20)); m.lathe('Gold', [(0, 0), (.050, 0), (.052, .006), (.030, .014), (.012, .026), (.010, .050), (.017, .058), (.010, .066), (.012, .076), (.040, .092), (.058, .118), (.062, .150), (.056, .150), (.052, .120), (.034, .100), (0, .094)], c, A, 30, 40); [m.ball(('Rubin', 'Saphir')[i % 2], add(c, add(mul(A, .122), mul(add(mul(norm(cross(A, Z)), math.cos(i*tau/6)), mul(cross(norm(cross(A, Z)), A), math.sin(i*tau/6))), .058))), .010, 10, 7) for i in range(6)] if m.bis(1) else None
    # Schatzkarte und Perlenkette
    a, b = (-.40, .315, -.17), (-.13, .385, -.02); D = norm(sub(b, a)); a = add(a, mul(D, .02)); m.lathe('Putz', [(.010, 0), (.026, 0), (.026, .30), (.010, .30)], a, D, 22, 40); m.lathe('FabricShade', [(0, .012), (.012, .012), (.012, .288), (0, .288)], a, D, 14, 40); ring(m, 'Accent', add(a, mul(D, .13)), D, .022, .031, .030, 22, .004)
    pk = [(.05, .335, -.16), (.10, .328, -.215), (.13, .3165, -.250), (.155, .290, -.281), (.17, .22, -.282), (.20, .14, -.282), (.255, .10, -.279), (.31, .14, -.279), (.335, .22, -.279), (.345, .290, -.279), (.35, .3165, -.250), (.355, .325, -.20)]; f = [weich(pk, i/200) for i in range(201)]; o = f[0]; per = [o]
    for q in f:
        if math.dist(q, o) >= .0215: per.append(q); o = q
    if m.bis(1): [m.ball('Perle', q, .0115, 12 if not lod else 9, 8) for q in per]
    else: m.tube('Perle', per[::3], .011, 6)
    # Herausgefallenes liegt vor der Truhe
    z = random.Random(12)
    for x, q, k in ((-.24, -.44, 6), (.33, -.40, 4)): [muenze(m, (x+z.uniform(-.004, .004), .0002+.0098*j, q+z.uniform(-.004, .004)), Y, .032) for j in range(k)]
    for i in range((30, 20, 14)[lod]): x = z.uniform(-.40, .40); q = -.325-abs(z.gauss(0, .10)); k = math.hypot(x, q); s = min(1, .63/k); w = z.uniform(0, 6.3); u = z.uniform(.02, .22); muenze(m, (x*s, .0065*u*5+.0005*i, q*s), norm((math.cos(w)*u, 1, math.sin(w)*u)), z.uniform(.026, .033))
    stein(m, 'Rubin', (.08, .028, -.47), .034, norm((.5, 1, -.3))); stein(m, 'Saphir', (-.06, .022, -.40), .027, norm((-.6, 1, .2)))
    return m
# ---------------------------------------------------------------- 5 Wrack
def wreck(lod):
    """Abgestuerzte kleine Erkundungskapsel: Heck aufgerissen, Triebwerk abgebrochen, laengst von Moos bewachsen"""
    m = Fund(lod); z = random.Random(3); m.use('Untergrund')
    ell(m, 'Sediment', (-.95, .02, .02), (.62, .24, .60), n=26, rings=10, boden=0, amp=.10, seed=4); ell(m, 'SedimentHell', (.05, .015, .10), (.86, .13, .58), n=26, rings=8, boden=.003, amp=.10, seed=9); [ell(m, 'FelsWarm', (x, .05, q), (r, r*.75, r*.9), n=14, rings=8, amp=.13, seed=i, boden=.002*i+.002) for i, (x, q, r) in enumerate(((-1.42, .34, .13), (-1.36, -.42, .10), (-.42, -.62, .10), (.62, .62, .09), (1.34, -.30, .07)))]
    m.use('Ground'); m.node('Kapsel', 'Ground', (-.22, .60, .02), qmul(quat(Z, math.radians(11)), quat(X, math.radians(-14))))
    prof = [(-1.05, .02), (-1.04, .10), (-.99, .20), (-.90, .30), (-.76, .39), (-.58, .455), (-.36, .49), (-.10, .50), (.18, .495), (.42, .475), (.60, .45), (.72, .43)]; R = lambda x: next((a[1]+(b[1]-a[1])*(x-a[0])/(b[0]-a[0]) for a, b in zip(prof, prof[1:]) if x <= b[0]), prof[-1][1]); n = _n(60, 20)
    riss = lambda a: .13*math.sin(2*a+.6)+.055*(abs((a*11/tau) % 1-.5)*4-1)+.030*(abs((a*23/tau+.3) % 1-.5)*4-1); P = lambda x, a, d=0.: (x, (R(x)+d)*math.cos(a), (R(x)+d)*math.sin(a)); w = [tau*i/n for i in range(n)]
    xs = [prof[0][0]+(.44+1.05)*(math.sin(math.pi/2*k/_n(30, 12))**1.25 if k else 0) for k in range(_n(30, 12)+1)]; aussen = [[P(x, a) for a in w] for x in xs]; ende = lambda q, d: [P(.44+(.20+riss(a))*q, a, d) for a in w]
    ringe = aussen+[ende(.45, 0), ende(.80, 0), ende(1, -.004)]; k0 = len(ringe); ringe += [ende(1, -.032), ende(.55, -.036)]+[[P(x, a, -.038) for a in w] for x in (.40, .10, -.18)]; band = lambda x: 'Paint' if x < -.80 else 'Paint' if .10 < x < .26 else 'Cream'
    def f(k, i): return 'Russ' if k >= k0-1 else 'Trim' if k >= k0-2 else 'Cream' if k >= len(aussen)-1 else band((ringe[k][0][0]+ringe[k+1][0][0])/2)
    m.loft(lambda k, i: 'Trim' if k >= k0 else f(k, i), ringe, 40)
    for x, d in ((-.80, .004), (.10, .004), (.26, .004), (-.40, .001)): m.lathe('Brass' if d > .002 else 'Shade', [(R(x)-.01, -.010), (R(x)+d+.004, -.008), (R(x)+d+.004, .008), (R(x)-.01, .010)], (x, 0, 0), X, 60, 50)
    if m.bis(0): [schraube(m, P(x, a, .001), norm((0, math.cos(a), math.sin(a))), .011, .005) for x in (-.72, .02, .34) for a in [tau*i/18+.1 for i in range(18)]]
    for x in (-.12, .14, .38): m.lathe('Copper', [(R(x)-.075, -.014), (R(x)-.034, -.014), (R(x)-.034, .014), (R(x)-.075, .014)], (x, 0, 0), X, 44, 50)       # Spanten
    for a in (.5, 1.6, 2.65, 3.7, 4.75, 5.8): m.tube('Copper', [P(-.17, a, -.055), P(.45, a, -.055)], .014, 8)
    m.disc('TankDeep', (-.175, 0, 0), X, .452, .012, .003, 40); m.box('Trim', (.12, -.27, 0), (.60, .03, .62), .010); m.box('Leather', (.02, -.17, .02), (.26, .11, .28), .04); m.box('Leather', (-.095, .02, .02), (.09, .34, .28), .04, U=norm((1, -.25, 0)), V=norm((.25, 1, 0))); m.box('Tank', (-.137, .20, -.22), (.06, .15, .14), .015); [m.ball(c, (-.101, .22+.045*(i % 2), -.25+.03*i), .012, 10, 7) for i, c in enumerate(('Amber', 'Mint', 'Accent'))]
    for a, r in ((-.95, .150), (.95, .150), (-1.02, .105)):               # Bullaugen links und rechts, vorn das grosse, dahinter ein kleines
        x = -.56 if r > .12 else -.16; N = norm((-.28 if r > .12 else 0, math.cos(a), math.sin(a))); o = add(P(x, a), mul(N, -.030)); m.lathe('Brass', [(r*.80, 0), (r*1.22, 0), (r*1.22, .036), (r*1.12, .052), (r*.92, .052), (r*.84, .040)], o, N, 40, 45); m.lathe('Visor', [(0, .02), (r*.90, .02), (r*.88, .040), (r*.6, .058), (r*.3, .066), (0, .068)], o, N, 32, 70); U = norm(cross(N, X)); V = cross(N, U)
        if m.bis(0): [schraube(m, add(add(o, mul(N, .050)), mul(add(mul(U, math.cos(q)), mul(V, math.sin(q))), r*1.02)), N, .012, .006) for q in [tau*i/8 for i in range(8)]]
        if a < 0 and r > .12 and m.bis(1):
            for b, l in ((.4, .85), (1.7, .8), (2.7, .6), (4.0, .85), (5.2, .7)): h = lambda s: .0685-.030*s**2.2; m.tube('Cream', [add(o, add(mul(add(mul(U, math.cos(b+s*.35*(-1)**int(b))), mul(V, math.sin(b+s*.35*(-1)**int(b)))), r*s), mul(N, h(s)))) for s in (.05, .3, .5, l)], .0035, 5)
    N = Y; o = P(-.18, 0); ring(m, 'Trim', add(o, (0, -.02, 0)), Y, .155, .195, .045, 36, .008); m.disc('Paint', add(o, (0, -.004, 0)), Y, .165, .045, .012, 36); m.tube('Steel', [add(o, (.085*math.cos(q), .070, .085*math.sin(q))) for q in [tau*i/_n(24, 9) for i in range(_n(24, 9))]], .011, 8, closed=True); [m.tube('Steel', [add(o, (0, .070, 0)), add(o, (.085*math.cos(q), .070, .085*math.sin(q)))], .008, 6) for q in (.3, 2.4, 4.5)]; m.lathe('Steel', [(0, .03), (.02, .03), (.02, .08), (0, .08)], o, Y, 14, 50)
    m.tube('Steel', [P(-.62, .25, -.01), add(P(-.62, .25), (.02, .15, 0)), add(P(-.62, .25), (.15, .23, .05))], .010, 8, .05); m.ball('Accent', add(P(-.62, .25), (.15, .23, .05)), .026, 14, 9)
    flake(m, P(-.16, 1.72), X, (0, math.cos(1.72+math.pi/2), math.sin(1.72+math.pi/2)), (0, math.cos(1.72), math.sin(1.72)), .80, -.004, 'Accent') if m.bis(1) else None
    for a in (-.55, 2.15):                                             # zwei Leitwerke halten noch
        D = (0, math.cos(a), math.sin(a)); S = cross(X, D); m.extr('Paint', fillet([(-.02, -.03), (.40, -.03), (.50, .14), (.46, .24), (.30, .22)], .035, 4), -.022, .022, (.0, D[1]*R(.2), D[2]*R(.2)), X, D, S, bevel=.012); m.box('Brass', add((.21, 0, 0), mul(D, R(.2)+.012)), (.40, .035, .062), .008, U=X, V=D, W=S)
    for p, r, i in ((P(-.36, -.35), .12, 1), (P(-.02, -.62), .10, 2), (P(.30, .25), .13, 3), (P(-.80, .45), .085, 4)): moos(m, p, r, i, norm((0, p[1], p[2])), 'Moos' if i % 2 else 'Meadow', .20)
    kab = [((.30, -.10, -.36), (.62, -.20, -.40), (.86, -.52, -.34), (1.02, -.56, -.20), 'Copper', .016), ((.32, .12, .37), (.66, .02, .42), (.80, -.30, .44), (.92, -.44, .50), 'Tank', .018), ((.30, -.30, .10), (.62, -.34, .12), (.90, -.62, .08), (1.12, -.66, .02), 'Mustard', .014)]
    for *q, c, r in kab:
        g = [weich(q, i/14) for i in range(15)]; m.tube(c, g, r, 9); d = norm(sub(g[-1], g[-2])); m.lathe('Copper', [(0, 0), (r*.55, 0), (r*.45, .035), (0, .035)], g[-1], d, 8, 50) if c != 'Copper' else m.lathe('Steel', [(0, -.01), (r*1.7, -.01), (r*1.7, .03), (0, .03)], g[-1], d, 12, 50)
    m.use('Ground'); A = norm((.80, -.03, .42)); o = (1.02, .276, .18); m.lathe('Steel', [(.10, -.02), (.20, -.02), (.215, .0), (.215, .05), (.17, .09), (.14, .15), (.165, .24), (.225, .36), (.25, .42), (.232, .43), (.20, .36), (.145, .25), (.115, .15), (.10, .10)], o, A, 44, 40)       # Triebwerk
    for h, r in ((.19, .150), (.29, .195)): m.lathe('Copper', [(r-.01, -.013), (r+.012, -.010), (r+.012, .010), (r-.01, .013)], add(o, mul(A, h)), A, 40, 60)
    m.disc('Russ', add(o, mul(A, -.018)), A, .15, .03, .004, 28); m.lathe('Paint', [(.19, .0), (.232, .0), (.232, .045), (.19, .045)], o, A, 40, 45); U = norm(cross(A, Y)); [m.tube('Copper', [add(o, add(mul(D, .12), mul(A, -.020))), add(o, add(mul(D, .15), mul(A, -.09))), add(o, add(mul(D, .11), mul(A, -.14)))], .016, 8, .03) for D in (U, mul(U, -.8), add(mul(U, .2), (0, .8, 0)))]
    for c, U, V, P2, mat in (((.98, .043, -.52), norm((1, .10, .25)), norm((-.25, .06, 1)), [(-.20, -.12), (.06, -.17), (.22, -.03), (.13, .13), (-.05, .09), (-.17, .14)], 'Cream'), ((.42, .043, -.80), norm((.6, .06, .8)), norm((-.8, .12, .6)), [(-.14, -.09), (.11, -.12), (.15, .06), (.02, .13), (-.13, .07)], 'Paint'), ((.50, .045, .86), norm((.9, -.08, .3)), norm((-.3, .10, .95)), [(-.10, -.08), (.09, -.07), (.12, .06), (-.04, .10)], 'Cream')):
        W = norm(cross(U, V)); V = cross(W, U); m.extr(mat, P2, -.012, .012, c, U, V, W, bevel=.006); m.extr('Trim', [(a*.86, b*.86) for a, b in P2], -.020, -.008, c, U, V, W, bevel=.002)
    c, A = (.20, .0872, -.68), norm((1, 0, .35)); m.lathe('Mustard', [(0, -.17), (.05, -.165), (.078, -.13), (.082, -.10), (.082, .10), (.078, .13), (.05, .165), (0, .17)], c, A, 28, 60); [m.lathe('Trim', [(.078, h-.012), (.087, h-.010), (.087, h+.010), (.078, h+.012)], c, A, 28, 60) for h in (-.09, .09)]; m.lathe('Brass', [(0, .16), (.022, .16), (.022, .20), (0, .20)], c, A, 14, 50)
    return m
# ---------------------------------------------------------------- 6 Forschungsstation
def research_station(lod):
    """Verlassener Messposten: Geraeteschrank mit Schirm und Solardach, Wettermast mit Schuessel, Eiskerne und Forscherkram auf einem Holzpodest"""
    m = Fund(lod); z = random.Random(6); m.use('Untergrund'); D = .125
    for q in (-.55, 0, .55): m.box('WoodDark', (0, .042, q), (1.86, .084, .11), .012)
    for k in range(9): x = -.86+.215*k; m.box(('Wood', 'Holz2', 'Wood', 'WoodDark')[(k*3) % 4], (x, .1045+.0008*(k % 3), z.uniform(-.015, .015)), (.205, .040, 1.34+z.uniform(-.04, .03)), .010); [schraube(m, (x+s*.06, .1255, q), Y, .010, .004) for q in (-.55, .55) for s in (-1, 1)]
    m.use('Ground')                                                   # Schrank
    B, H, T = .78, .60, .46; c = (-.36, D+.07+H/2, .20); vz = c[2]-T/2; [m.box('Trim', (c[0]+sx*.30, D+.035, c[2]+sz*.15), (.09, .09, .09), .012) for sx in (-1, 1) for sz in (-1, 1)]; m.box('Cream', c, (B, H, T), .035, cs=4); m.box('TankDeep', (c[0], D+.105, c[2]), (B+.014, .085, T+.014), .016)
    for sx in (-1, 1): m.tube('Steel', [(c[0]+sx*(B/2-.01), c[1]+.10, c[2]-.10), (c[0]+sx*(B/2+.05), c[1]+.10, c[2]-.10), (c[0]+sx*(B/2+.05), c[1]+.10, c[2]+.10), (c[0]+sx*(B/2-.01), c[1]+.10, c[2]+.10)], .013, 9, .03)
    m.box('Shade', (c[0], c[1]+.035, vz-.002), (B-.10, H-.15, .018), .02); m.box('Trim', (c[0]-.15, c[1]+.10, vz-.014), (.34, .245, .035), .022); m.box('Screen', (c[0]-.15, c[1]+.10, vz-.031), (.285, .19, .008), .012)
    pt = [(-.12, 0), (-.085, .012), (-.065, .055), (-.04, -.05), (-.012, .03), (.012, -.01), (.045, .062), (.07, -.03), (.09, .005), (.12, 0)]; m.tube('Mint', [(c[0]-.15-a, c[1]+.10+b, vz-.0355) for a, b in pt], .0042, 6); [m.box('TankDeep', (c[0]-.15, c[1]+.10+q, vz-.0352), (.26, .0025, .0022), .0004) for q in (-.06, .06)] if m.bis(0) else None
    for i, (x, y, f) in enumerate(((.10, .155, 'Mustard'), (.26, .155, 'Accent'))):                 # Zeigerinstrumente
        o = (c[0]+x+.01, c[1]+y-.01, vz-.010); m.lathe('Brass', [(.050, 0), (.066, 0), (.066, .020), (.058, .028), (.050, .024)], o, (0, 0, -1), 28, 45); m.disc('Putz', add(o, (0, 0, -.003)), (0, 0, -1), .054, .009, .002, 26); w = (.7, 2.3)[i]; m.tube(f, [add(o, (0, 0, -.015)), add(o, (.036*math.cos(w), .036*math.sin(w), -.015))], .0036, 6); m.disc('Trim', add(o, (0, 0, -.010)), (0, 0, -1), .009, .009, .002, 12)
    for i in range(4): o = (c[0]+.085+.062*i, c[1]+.025, vz-.010); m.lathe('Trim', [(0, 0), (.021, 0), (.019, .026), (.015, .030), (0, .030)], o, (0, 0, -1), 18, 45); m.box('Cream', add(o, (0, .009, -.0305)), (.004, .014, .003), .001) if m.bis(0) else None
    [m.disc(f, (c[0]+.085+.062*i, c[1]-.035, vz-.009), (0, 0, -1), .010, .010, .004, 12) for i, f in enumerate(('Amber', 'Mint', 'Accent', 'Mint'))]
    m.box('Trim', (c[0]+.17, c[1]-.115, vz-.012), (.24, .075, .030), .010); m.box('Dark', (c[0]+.17, c[1]-.115, vz-.0275), (.20, .012, .004), .001); W_ = [(0, -.114, .02), (0, -.115, .045), (0, -.15, .075), (0, -.24, .070), (0, -.33, .050), (0, -.365, .075), (0, -.355, .125)]; sweep(m, 'Putz', [(c[0]+.17, c[1]+p[1]-.004, vz-p[2]) for p in [weich(W_, i/14) for i in range(15)]], X, .17, .004, .2)
    m.box('Shade', (c[0]-.15, c[1]-.115, vz-.004), (.30, .13, .02), .012); [m.box('Trim', (c[0]-.15, c[1]-.15+.0235*i, vz-.0145), (.24, .009, .006), .002) for i in range(4)] if m.bis(1) else None
    # Dach mit Solarfeld
    a = math.radians(17); U, V, N = X, (0, math.sin(a), math.cos(a)), (0, math.cos(a), -math.sin(a)); o = (c[0], c[1]+H/2+.075, c[2]); m.extr('Cream', [(-T/2+.03, -.03), (T/2-.03, -.03), (T/2-.03, .125), (-T/2+.03, -.005)], -B/2+.03, B/2-.03, (c[0], c[1]+H/2, c[2]), Z, Y, X, bevel=.006); m.box('Paint', o, (B+.13, T+.17, .036), .014, U=U, V=V, W=N); m.box('Trim', add(o, mul(N, .026)), (B-.02, T+.02, .024), .008, U=U, V=V, W=N)
    [m.box('PV' if (i+j) % 2 else 'PV2', add(o, add(mul(N, .0385), add(mul(U, -.27+.18*i), mul(V, -.115+.23*j)))), (.168, .215, .008), .004, U=U, V=V, W=N) for i in range(4) for j in range(2)]
    # Wettermast
    M = (.52, 0, .42); m.box('Trim', (M[0], D+.012, M[2]), (.20, .028, .20), .010); [schraube(m, (M[0]+sx*.07, D+.027, M[2]+sz*.07), Y, .013, .008) for sx in (-1, 1) for sz in (-1, 1)]; m.lathe('Steel', [(0, 0), (.034, 0), (.034, .60), (.027, .62), (.024, 1.24), (0, 1.24)], (M[0], D+.02, M[2]), Y, 20, 40)
    for y in (.20, .62, 1.02): m.lathe('Brass', [(.02, -.016), (.043, -.014), (.043, .014), (.02, .016)], (M[0], D+y, M[2]), Y, 20, 50)
    o = (M[0], D+1.26, M[2]); m.node('Windrad', 'Ground', o); m.lathe('Trim', [(0, -.01), (.03, -.01), (.03, .035), (.012, .055), (0, .055)], (0, 0, 0), Y, 16, 50)
    for k in range(3):
        w = tau*k/3+.3; d = (math.cos(w), 0, math.sin(w)); s = (-d[2], 0, d[0]); e = mul(d, .15); m.tube('Steel', [(0, .02, 0), add(e, (0, .02, 0))], .008, 7); r = .046; m.lathe('Accent' if k == 0 else 'Cream', [(0, -r), (r*.5, -r*.87), (r*.87, -r*.5), (r, 0), (r*.90, 0), (r*.76, -r*.42), (r*.42, -r*.76), (0, -r*.86)], add(e, add((0, .02, 0), mul(s, r*.4))), s, 22, 60)
    m.use('Ground'); a0 = (M[0], D+.80, M[2]); A = norm((.62, .62, -.48)); b = add(a0, (.20, .05, -.10)); m.tube('Steel', [a0, b], .020, 10); m.ball('Brass', b, .036, 14, 10); R = .235; o = add(b, mul(A, .035)); m.lathe('Cream', [(0, -.008), (R*.35, .006), (R*.7, .040), (R*.97, .098), (R*1.0, .108), (R*.965, .114), (R*.68, .058), (R*.34, .024), (0, .014)], o, A, 48, 60); m.lathe('Paint', [(R*.965, .098), (R*1.03, .100), (R*1.03, .117), (R*.965, .118)], o, A, 48, 50)
    q = norm(cross(A, Y)); q2 = cross(A, q); T2 = add(o, mul(A, .225)); [m.tube('Steel', [add(o, add(mul(add(mul(q, math.cos(w)), mul(q2, math.sin(w))), R*.86), mul(A, .082))), T2], .0065, 6) for w in (.5, .5+tau/3, .5+2*tau/3)]; m.lathe('Accent', [(0, -.03), (.024, -.03), (.030, 0), (.020, .035), (0, .035)], T2, A, 16, 50)
    y = D+.46; m.box('Mustard', (M[0]-.005, y, M[2]-.085), (.17, .21, .11), .018); m.box('Trim', (M[0]-.005, y+.02, M[2]-.142), (.11, .09, .008), .006); [m.disc(f, (M[0]-.03+.045*i, y-.065, M[2]-.139), (0, 0, -1), .010, .009, .003, 12) for i, f in enumerate(('Mint', 'Amber'))]
    g = [(M[0]-.06, y-.10, M[2]-.06), (M[0]-.14, D+.10, M[2]-.04), (.22, D+.03, .36), (.12, D+.04, .30), (.015, D+.17, .26)]; m.tube('Rubber', [weich(g, i/16) for i in range(17)], .013, 9)
    for w in (1.0, 3.6, 5.3):                                        # Abspannseile
        e = (M[0]+.52*math.cos(w), 0, M[2]+.52*math.sin(w)); inn = abs(e[0]) < .92 and abs(e[2]) < .64; y0 = D if inn else 0; m.tube('Trim', [(M[0], D+1.02, M[2]), (e[0], y0+.07, e[2])], .0050, 5); m.tube('Steel', [(e[0], y0 if not inn else y0-.02, e[2]), (e[0], y0+.09, e[2])], .013, 8); m.lathe('Accent', [(0, -.012), (.019, -.012), (.019, .012), (0, .012)], (e[0], y0+.088, e[2]), Y, 12, 50)
    # Eiskerne auf Gestell
    for x in (.24, .74): m.box('Holz2', (x, D+.044, -.30), (.05, .10, .40), .010); [m.box('WoodDark', (x, D+.118, q), (.05, .07, .035), .008) for q in (-.485, -.363, -.241, -.119)]
    for i, q in enumerate((-.424, -.302, -.180)):
        l = (.70, .62, .70)[i]; x0 = .49-l/2; r = .047; o = (x0, D+.139, q); m.lathe('Ice', [(0, 0), (r-.006, 0), (r, .008), (r, l-.008), (r-.006, l), (0, l)], o, X, 26, 45)
        for h, b, f in (((.08, .05, 'IceDeep'), (.30, .03, 'Snow'), (.50, .06, 'IceDeep')), ((.12, .03, 'Snow'), (.26, .07, 'IceDeep'), (.52, .02, 'FelsBlau')), ((.05, .02, 'FelsBlau'), (.22, .05, 'Snow'), (.44, .08, 'IceDeep')))[i]: m.lathe(f, [(r-.01, 0), (r+.0022, 0), (r+.0022, b), (r-.01, b)], add(o, (h, 0, 0)), X, 26, 45)
    # Bohrer, Kiste, Laterne, Hocker, Becher, Notizbuch
    a, b = (.30, D+.004, .52), (.485, D+.86, .475); A = norm(sub(b, a)); l = math.dist(a, b); U = norm(cross(A, X)); V = cross(A, U); m.tube('Steel', [a, b], .012, 9); m.tube('Accent', [add(b, mul(U, -.13)), add(b, mul(U, .10))], .016, 10); nn = _n(56, 20); sweep(m, 'Steel', [add(add(a, mul(A, .03+.46*i/nn)), mul(add(mul(U, math.cos(i/nn*tau*5)), mul(V, math.sin(i/nn*tau*5))), .024)) for i in range(nn+1)], lambda i: add(mul(U, math.cos(i/nn*tau*5)), mul(V, math.sin(i/nn*tau*5))), .040, .009, .3) if m.bis(1) else m.tube('Steel', [add(a, mul(A, .03)), add(a, mul(A, .49))], .030, 8)
    c = (-.70, D+.088, -.40); m.box('Tank', c, (.34, .17, .24), .018); m.box('Cream', add(c, (0, .096, 0)), (.355, .026, .255), .010); [m.box('Brass', add(c, (sx*.10, .055, -.123)), (.034, .060, .014), .004) for sx in (-1, 1)]; m.tube('Leather', [add(c, (-.07, .105, 0)), add(c, (-.05, .145, 0)), add(c, (.05, .145, 0)), add(c, (.07, .105, 0))], .011, 8, .03)
    o = (-.22, D+.002, -.46); m.disc('Trim', o, Y, .058, .022, .006, 24); m.lathe('Lamp', [(0, .02), (.040, .02), (.046, .055), (.040, .10), (0, .10)], o, Y, 22, 60); [m.tube('Trim', [add(o, (.049*math.cos(w), .015, .049*math.sin(w))), add(o, (.049*math.cos(w), .108, .049*math.sin(w)))], .0055, 6) for w in (.4, .4+tau/4, .4+tau/2, .4+3*tau/4)]; m.lathe('Paint', [(0, .102), (.058, .102), (.050, .118), (.022, .145), (0, .148)], o, Y, 24, 40); m.tube('Steel', [add(o, (-.045, .112, 0)), add(o, (-.04, .19, 0)), add(o, (.04, .19, 0)), add(o, (.045, .112, 0))], .005, 7, .03)
    c = (-1.20, .1575, -.10); A = norm((-.35, .0, -.92)); U = norm(cross(A, Y)); V = cross(U, A); m.disc('Accent', add(c, mul(A, -.02)), A, .15, .045, .016, 32)       # umgekippter Hocker
    for w in (.6, .6+tau/3, .6+2*tau/3): d = add(mul(U, math.cos(w)), mul(V, math.sin(w))); m.tube('Wood', [add(c, add(mul(d, .08), mul(A, -.015))), add(c, add(mul(d, .128), mul(A, -.31)))], .017, 9)
    o = (.10, D+.003, -.54); m.lathe('Paint', [(0, 0), (.034, 0), (.038, .006), (.038, .070), (.033, .070), (.032, .014), (0, .012)], o, Y, 24, 45); m.tube('Paint', [add(o, (.034, .056, 0)), add(o, (.064, .052, 0)), add(o, (.064, .022, 0)), add(o, (.034, .018, 0))], .0065, 8, .02); m.disc('WoodDark', add(o, (0, .012, 0)), Y, .0335, .044, .001, 20)
    buch(m, (-.03, D+.004, -.27), .35)
    m.use('Untergrund'); moos(m, (-.98, .040, .55), .11, 4); moos(m, (.98, .034, -.60), .09, 5, mat='Meadow'); moos(m, (.90, .12, .62), .06, 6)
    return m
def buch(m, c, w):
    """aufgeschlagenes Notizbuch mit Bleistift"""
    U, V = (math.cos(w), 0, math.sin(w)), (-math.sin(w), 0, math.cos(w)); m.box('Leather', add(c, (0, .005, 0)), (.27, .19, .010), .004, U=U, V=V, W=Y)
    for s in (-1, 1): m.box('Putz', add(c, add(mul(U, s*.064), (0, .015, 0))), (.120, .172, .014), .005, U=U, V=V, W=Y); [m.box('Trim', add(c, add(add(mul(U, s*.064), mul(V, -.055+.022*k)), (0, .0225, 0))), (.085 if k % 3 else .055, .003, .0016), .0004, U=U, V=V, W=Y) for k in range(6)] if m.bis(0) else None
    a = add(c, add(mul(U, .02), add(mul(V, .05), (0, .0285, 0)))); d = norm(add(U, mul(V, -.9))); m.tube('Mustard', [a, add(a, mul(d, .11))], .0055, 6); m.lathe('Trim', [(0, 0), (.0055, 0), (.001, .014), (0, .014)], add(a, mul(d, .11)), d, 8, 50)
# ---------------------------------------------------------------- 7 Alien-Technik
def alien_technology(lod):
    """Kardanische Apparatur: ein leuchtender Kristallkern in Messingringen, gehalten von drei Basalthoernern auf einem Glyphensockel"""
    m = Fund(lod); m.use('Untergrund'); m.lathe('FelsBlau', [(0, 0), (.80, 0), (.835, .018), (.835, .060), (.815, .085), (0, .085)], (0, 0, 0), Y, 72, 40)
    m.lathe('Basalt', [(0, .06), (.70, .06), (.70, .125), (.68, .148), (.44, .148), (.42, .165), (.42, .195), (.40, .212), (.20, .212), (.165, .180), (0, .170)], (0, 0, 0), Y, 72, 40)
    for r, y, w in ((.765, .085, .012), (.435, .150, .012), (.215, .2125, .010)): m.lathe('Glyphe' if y > .1 else 'Brass', [(r-w, -.004), (r+w, -.004), (r+w*.7, .005), (r-w*.7, .005)], (0, y, 0), Y, 72, 60)
    G = [lambda P: [m.lathe('Glyphe', [(.020, 0), (.034, 0), (.032, .006), (.022, .006)], P(0, 0), Y, 20, 50), m.disc('Glyphe', P(0, 0), Y, .010, .006, .002, 12)], lambda P: [m.tube('Glyphe', [P(-.03, -.02), P(0, .028), P(.03, -.02)], .0065, 7)], lambda P: [m.tube('Glyphe', [P(-.026, y), P(.026, y)], .0065, 7) for y in (-.02, .004, .028)], lambda P: [m.tube('Glyphe', [P(-.03, -.022), P(-.03, .022), P(.03, -.022), P(.03, .022)], .0065, 7)], lambda P: [m.lathe('Glyphe', [(0, 0), (.011, 0), (.009, .006), (0, .006)], P(x, y), Y, 12, 50) for x, y in ((-.026, -.016), (.026, -.016), (0, .026))], lambda P: [m.tube('Glyphe', [P(0, -.03), P(0, .03)], .0065, 7), m.tube('Glyphe', [P(-.026, 0), P(.026, 0)], .0065, 7)]]
    if m.bis(1):
        for i in range(18):
            w = tau*(i+.5)/18
            if min(abs((w-h+math.pi) % tau-math.pi) for h in HORN) < .21: continue
            d, s = (math.cos(w), 0, math.sin(w)), (-math.sin(w), 0, math.cos(w)); m.box('StoneDark', add(mul(d, .565), (0, .1485, 0)), (.125, .125, .014), .006, U=s, V=d, W=Y); G[(i*5) % 6](lambda a, b, d=d, s=s: add(add(mul(d, .565+b), mul(s, a)), (0, .1560, 0)))
    m.use('Ground')
    for h in HORN:                                                    # Hoerner mit Leuchtader und Messingkappe
        d = (math.cos(h), 0, math.sin(h)); q = [(.600, .10, .135, .105), (.655, .30, .118, .092), (.660, .52, .100, .080), (.600, .74, .083, .068), (.485, .93, .066, .054), (.350, 1.06, .049, .042), (.235, 1.13, .036, .032)]
        S = Schlauch([(d[0]*r, y, d[2]*r, a, b) for r, y, a, b in q], d, 3.2); S.bauen(m, 'Basalt', 28, 34, (False, True)); g = [add(S.punkt(t/20, 0)[0], mul(S.punkt(t/20, 0)[1], .001)) for t in range(2, 19)]; g = g if dot(sub(g[4], (0, g[4][1], 0)), d) > .6*.99 else [S.punkt(t/20, 180)[0] for t in range(2, 19)]; m.tube('Glyphe', g, .010, 8)
        for t, f in ((.12, 1.10), (.80, 1.12)): o, A1, A2, T, a, b = S.rahmen(t); K = [[add(S.ort(t, tau*i/_n(28, 10), k), mul(T, x)) for i in range(_n(28, 10))] for k, x in ((.9, -.026), (f, -.022), (f, .022), (.9, .026))]; m.loft('Brass', K, 40)
        o, A1, A2, T, a, b = S.rahmen(1); m.ball('Brass', add(o, mul(T, .018)), .040, 18, 12)
        p = (d[0]*.405, .665, d[2]*.405); q = S.rahmen(.43)[0]; q = add(mul(d, .585), (0, .665, 0)); m.lathe('Brass', [(0, 0), (.030, 0), (.030, .020), (.016, .035), (.016, .13), (.030, .150), (.030, .19), (0, .19)], p, d, 18, 40)
    c = (0, .665, 0); m.lathe('Brass', [(.385, -.030), (.418, -.030), (.426, -.018), (.426, .018), (.418, .030), (.385, .030), (.378, .018), (.378, -.018)], c, Y, 72, 45); [m.lathe('Tank', [(.424, -.010), (.430, -.010), (.430, .010), (.424, .010)], c, Y, 72, 45)] if m.bis(1) else None
    N1 = norm((math.sin(.55), math.cos(.55), 0)); q0 = quat(Z, -.55); m.node('Ring_innen', 'Ground', c, q0); m.lathe('Copper', [(.300, -.024), (.330, -.024), (.336, -.014), (.336, .014), (.330, .024), (.300, .024), (.294, .014), (.294, -.014)], (0, 0, 0), Y, 64, 45)
    for s in (-1, 1): m.tube('Steel', [(0, 0, s*.325), (0, 0, s*.388)], .012, 10); m.lathe('Steel', [(0, 0), (.024, 0), (.024, .012), (0, .012)], (0, 0, s*.333), (0, 0, s), 14, 50); m.tube('Steel', [(s*.30, 0, 0), (s*.20, 0, 0)], .010, 10)
    if m.bis(1): [m.ball('Glyphe', (.334*math.cos(w), 0, .334*math.sin(w)), .013, 10, 7) for w in [tau*(i+.5)/12 for i in range(12)]]
    m.node('Kern', 'Ring_innen'); K = lambda s, y, o=0., n=8: [(s*math.cos(tau*(i+o)/n), y, s*math.sin(tau*(i+o)/n)) for i in range(n)]; m.loft('Kern', [K(.012, -.262), K(.150, -.105), K(.205, .02), K(.165, .135), K(.012, .262)], 8)
    [m.lathe('Brass', [(r-.02, -.013), (r+.012, -.011), (r+.012, .011), (r-.02, .013)], (0, y, 0), Y, 40, 50) for y, r in ((.02, .206),)]; [m.lathe('Brass', [(0, 0), (.045, 0), (.050, .012), (.030, .050), (.012, .075), (0, .078)], (0, s*.205, 0), (0, s, 0), 18, 50) for s in (-1, 1)]
    T = [0, 1, 2, 3, 4, 5, 6, 7, 8]; m.swing('Resonanz', 'Ring_innen', 'rotation', T, [qmul(q0, quat(Z, tau*t/8)) for t in T]); m.swing('Resonanz', 'Kern', 'rotation', T, [quat(X, tau*t/8) for t in T]); m.use('Ground')
    m.use('Untergrund')
    for w, r, h, l in ((.35, .74, .13, .03), (.47, .755, .09, .024), (.25, .77, .075, .02), (3.3, .75, .11, .028), (3.42, .77, .07, .02)): d = (math.cos(w), 0, math.sin(w)); kristall(m, 'Crystal', add(mul(d, r), (0, .08, 0)), norm(add(mul(d, .28), (0, 1, 0))), l, h)
    moos(m, (.52, .085, -.56), .09, 2); moos(m, (-.15, .085, .75), .08, 3, mat='Meadow'); moos(m, (-.70, .08, -.30), .07, 4)
    return m
HORN = [math.pi/2+tau*k/3 for k in range(3)]
ALLE = dict(fossil=fossil, dinosaur=dinosaur, giant_creature=giant_creature, treasure=treasure, wreck=wreck, research_station=research_station, alien_technology=alien_technology)
def eins(j):
    k, l = j; m, s = ausgeben(ALLE[k], k, l); return k, l, m.tris(), s['streckung']
if __name__ == '__main__':
    A = [a for a in sys.argv[1:] if not a.startswith('--') and not a.isdigit()]; L = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else [0, 1, 2]; J = [(k, l) for l in L for k in ALLE if not A or any(a in k for a in A)]; f = 0
    with cf.ProcessPoolExecutor(min(6, len(J))) as ex:
        for j, r in [(j, ex.submit(eins, j)) for j in J]:
            try: print(*r.result(), flush=True)
            except Exception as e: f = 1; print('FEHLER', j, repr(e), str(getattr(e, '__cause__', ''))[-900:], flush=True)
    sys.exit(f)
