"""Straeucher, Blumen, Graeser, Polster und Pilze"""
from naturkit import *
FORMEN['halm'] = ((0, .60), (.30, .95), (.66, .72), (1, 0)); FORMEN['breit'] = ((0, .30), (.18, .74), (.48, 1.), (.80, .66), (1, 0)); MATS['s_gold'] = MATS['s_hell']
rad = lambda w: (math.cos(w), 0, math.sin(w))
def kranz(m, a, b, mat): return (lambda i, j: b if i >= a else mat)
def halme(m, c, anz, l, b, farben, seed, neigung=.55, streu=.03, bogen=.45):
    n = max(3, round(anz*m.stufe(1, .58, .34)))
    for i in range(n):
        q = random.Random(seed*101+i); w = i*GOLD+q.uniform(-.3, .3); d = rad(w); g = q.uniform(.10, 1.)*neigung; h = l*q.uniform(.62, 1.05)*(1-.22*g); o = add(c, add(mul(d, streu*q.random()), (0, -.012, 0))); blatt(m, farben[q.randrange(len(farben))], o, norm(add(mul(d, g), Y)), add(mul(d, -1), (0, .35, 0)), h, b*q.uniform(.8, 1.2)*m.stufe(1, 1.35, 2.1), 'halm', .20, bogen*g*q.uniform(.6, 1.3)+.04, .30, Y, .30)
def bluete(m, p, N, r, mat, blaetter=6, mitte='pollen', kelch='stiel', seed=0):
    N = norm(N); u, v = quer(N)
    if m.lod == 2: haut(m, mat, [[add(add(p, mul(N, r*b)), mul(add(mul(u, math.cos(TAU*j/6)), mul(v, math.sin(TAU*j/6))), r*a)) for j in range(6)] for a, b in ((.2, -.05), (1., .16), (0, .24))]); return
    n = blaetter if m.lod < 2 else 5
    for k in range(n): w = TAU*k/n+seed; d = add(mul(u, math.cos(w)), mul(v, math.sin(w))); blatt(m, mat, add(p, mul(d, r*.12)), norm(add(d, mul(N, .28))), N, r*.98, r*1.02*(6/n)**.6, 'bluete', .13, .20, -.10, N, .3)
    kern(m, mitte, add(p, mul(N, r*.14)), (r*.30, r*.24, r*.30), seed, .04, 12, 6)
    if m.lod == 0 and r > .055: [kern(m, 'p_creme', add(p, add(mul(N, r*.32), mul(add(mul(u, math.cos(k*GOLD)), mul(v, math.sin(k*GOLD))), r*.05*k**.6))), (r*.05,)*3, k, 0, 6, 4) for k in range(8)]
    if m.lod < 2: Ast([add(p, mul(N, -r*.34)), add(p, mul(N, -r*.12)), add(p, mul(N, r*.05))], lambda t: r*(.10+.20*t)).bauen(m, kelch, m.stufe(8, 5, 3), 3)
def stiel(m, K, r, mat='stiel', n=8): a = Ast(K, lambda t: r*(1-.35*t)); a.bauen(m, mat, m.stufe(n, 5, 3), m.stufe(10, 4, 2)); return a
def busch(seed, blueten=0, beeren=0):
    def bau(m):
        q = random.Random(seed); H, R = .60, .52; B = [((0, H*.60, 0), (R*.52, H*.42, R*.52))]+[(add(mul(rad(TAU*i/6+.3), R*.56), (0, H*(.34 if i % 2 else .44), 0)), (R*q.uniform(.36, .44), H*q.uniform(.30, .36), R*q.uniform(.36, .44))) for i in range(6)]
        for i in range(7): w = i*TAU/7+.2; e = B[i % 6+1][0]; K = [(0, -.06, 0), add(mul(rad(w), .05), (0, .06, 0)), add(mul(e, .55), (0, .05, 0)), e]; Ast(K, lambda t: .021*(1-.6*t), rinde_rippen(5, .14, i)).bauen(m, 'zweig', m.stufe(10, 5, 3), m.stufe(12, 4, 2))
        m.laub(); D = 104 if blueten == beeren else 90
        for i, (c, r) in enumerate(B): wolke(m, c, r, 's', D if i == 0 else 62, .150, seed*3+i, 'rund', .72, .62, 0, .66, .10, [b for k, b in enumerate(B) if k != i])
        for i in range(blueten):
            z = random.Random(seed*7+i); c, r = B[i % 7]; w = i*GOLD+c[2]; d = norm((math.cos(w)*.8, .75+z.uniform(-.2, .3), math.sin(w)*.8)); d = norm(add(d, mul(norm((c[0], .01, c[2])), .7 if i % 7 else 0))); p = add(c, tuple(d[k]*r[k]*1.22 for k in range(3))); stiel(m, [add(c, tuple(d[k]*r[k]*.45 for k in range(3))), p], .007); bluete(m, p, d, z.uniform(.062, .080), ('p_koralle', 'p_creme', 'p_rose')[i % 3], 6, seed=i)
        for i in range(beeren):
            z = random.Random(seed*9+i); c, r = B[i % 7]; w = i*GOLD+.4; d = norm((math.cos(w), z.uniform(.05, .75), math.sin(w))); d = norm(add(d, mul(norm((c[0], .01, c[2])), .8 if i % 7 else 0))); p = add(c, tuple(d[k]*r[k]*1.0 for k in range(3))); u, v = quer(d)
            for j in range(m.stufe(4, 3, 1)): a = TAU*j/4+i; e = add(add(p, mul(add(mul(u, math.cos(a)), mul(v, math.sin(a))), .024)), (0, -.012*j, 0)); g = .021 if m.lod < 2 else .036; stiel(m, [add(c, tuple(d[k]*r[k]*.5 for k in range(3))), e], .0035, 'zweig', 5) if m.lod == 0 else None; kern(m, 'beere' if (i+j) % 4 else 'beere_hell', add(e, mul(d, .012)), (g, g, g), i*5+j, .0, 10, 6); m.lod == 0 and kern(m, 'zweig', add(e, add(mul(d, .012+g*.92), (0, 0, 0))), (.006, .006, .006), 1, 0, 6, 4)
    return bau
def fern(m):
    q = random.Random(5); n = m.stufe(11, 9, 7); m.laub(); kern(m, 'zweig', (0, .0, 0), (.075, .075, .075), 2, .15, 14, 8); halme(m, (0, .03, 0), 9, .15, .022, ('farn_hell', 'farn_mitte'), 4, .9, .05)
    for i in range(n):
        w = TAU*i/n+q.uniform(-.15, .15); d = rad(w); l = q.uniform(.86, 1.05)*.62; h = q.uniform(.80, 1.12)*.50; K = [(0, -.02, 0), add(mul(d, l*.17), (0, h*.50, 0)), add(mul(d, l*.50), (0, h*1.0, 0)), add(mul(d, l*.80), (0, h*.82, 0)), add(mul(d, l*1.0), (0, h*.46, 0))]; a = stiel(m, K, .0095, 'stiel', 6); k = m.stufe(13, 8, 5); s = (-d[2], 0, d[0])
        for j in range(k):
            t = .16+.82*(j+.5)/k; T = a.rahmen(t)[0]; p = a.mitte(t); g = l*.30*math.sin(math.pi*(.14+.80*t))**.8; o = norm(cross(s, T)); o = o if o[1] > 0 else mul(o, -1)
            for e in (-1, 1): blatt(m, 'farn_tief' if t < .30 else 'farn_mitte' if (t < .72 or (i+j) % 3 == 0) else 'farn_hell', p, norm(add(mul(s, e), mul(T, .48))), o, g, g*(.36, .56, .86)[m.lod], 'weide', .17, .22, .10, Y, .3)
        blatt(m, 'farn_hell', a.mitte(.97), a.rahmen(1)[0], Y, l*.13, l*.05, 'weide', .2, .1)
    if m.lod < 2:
        for i in range(3):                                                                        # eingerollte junge Wedel
            w = i*2.2+.5; o = add(mul(rad(w), .05), (0, 0, 0)); h = .20+.05*i; K = [add(o, (0, -.02, 0)), add(o, (0, h*.6, 0))]+[add(add(o, (0, h, 0)), add(mul(rad(w), .045*(1-x*.75)*(1-math.cos(x*8.5))*.6), (0, .045*(1-x*.75)*math.sin(x*8.5), 0))) for x in [j/9 for j in range(10)]]; Ast(K, lambda t: .013*(1-.45*t)).bauen(m, 'farn_hell', m.stufe(8, 5, 3), m.stufe(34, 14, 4))
def rosette(m, c, anz, l, b, farben, seed, form='breit', auf=.35, dick=.15, bieg=.30):
    n = max(4, round(anz*m.stufe(1, .75, .55)))
    for i in range(n): q = random.Random(seed*31+i); w = i*GOLD; d = rad(w); f = i/n; blatt(m, farben[min(len(farben)-1, int(f*len(farben)))], add(c, mul(d, l*.05)), norm(add(d, (0, auf+f*.9, 0))), add(Y, mul(d, -.3)), l*(1-.38*f)*q.uniform(.9, 1.08), b*(1-.30*f)*m.stufe(1, 1.1, 1.3), form, dick, bieg, .14, Y, .3)
def plant_flowering(m):
    m.laub(); rosette(m, (0, .02, 0), 13, .56, .24, ('s_tief', 's_mitte', 's_blatt', 's_hell'), 3); kern(m, 's_tief', (0, .02, 0), (.09, .06, .09), 1)
    for i, (w, h, r, f, g) in enumerate(((.4, .50, .30, 'p_flieder', .115), (2.5, .46, .26, 'p_koralle', .10), (4.4, .53, .28, 'p_creme', .11), (5.5, .36, .34, 'p_rose', .085))): d = rad(w); a = stiel(m, [(0, 0, 0), add(mul(d, r*.35), (0, h*.55, 0)), add(mul(d, r), (0, h, 0))], .012); bluete(m, a.mitte(1), add(a.rahmen(1)[0], mul(d, .25)), g, f, 7, seed=i); p = a.mitte(.5); blatt(m, 's_blatt', p, norm(add(rad(w+1.3), (0, .5, 0))), Y, .12, .055, 'breit', .17, .25)
def alpine_flower_carpet(m):
    m.laub(); q = random.Random(8); F = ('p_koralle', 'p_creme', 'p_flieder', 'p_elfenbein', 'p_rose')
    for i, (x, z, s) in enumerate(((0, 0, 1.1), (-.29, .10, .95), (.24, -.16, 1.), (-.10, -.27, .9), (.10, .30, 1.), (.30, .20, .8), (-.22, .38, .85), (.06, .50, .75))):
        kern(m, 'moos', (x, -.005, z), (.11*s, .028, .10*s), i, .12, 14, 6); rosette(m, (x, .012, z), 9, .135*s, .066*s, ('s_tief', 's_mitte', 's_blatt', 's_hell'), i+5, 'breit', .22, .17)
        for j in range(2 if i % 2 else 3): w = j*2.1+i; d = rad(w); h = q.uniform(.12, .20)*s; a = stiel(m, [(x, 0, z), add((x, h*.6, z), mul(d, .02)), add((x, h, z), mul(d, .055*s))], .0045, 'stiel', 6); bluete(m, a.mitte(1), add(Y, mul(d, .5)), q.uniform(.036, .046)*s, F[(i+j) % 5], 6, seed=i+j)
def grass_a(m): m.laub(); halme(m, (0, 0, 0), 30, .50, .036, ('g_tief', 'g_mitte', 'g_mitte', 'g_hell'), 11, .95, .05); halme(m, (.06, 0, .07), 8, .30, .032, ('g_hell', 'g_mitte'), 12, .8, .04)
def aehre(m, K, r, l, mat, spitze, halm='stiel'):
    a = stiel(m, K, r, halm); p = a.mitte(1); T = a.rahmen(1)[0]; n = m.stufe(9, 5, 1)
    if n == 1: return blatt(m, mat, a.mitte(1-l*.95/a.L), T, X, l, l*.3)
    for j in range(n): u, v = quer(T); w = j*GOLD; blatt(m, mat if j < n-2 else spitze, a.mitte(1-l*.9*(1-j/n)/a.L), norm(add(mul(T, 1.1), add(mul(u, math.cos(w)*.5), mul(v, math.sin(w)*.5)))), add(mul(u, -math.cos(w)), mul(v, -math.sin(w))), l*.42, l*.17, 'weide', .26, .05)
def grass_sparse(m): m.laub(); halme(m, (0, 0, 0), 11, .36, .030, ('g_mitte', 'g_hell', 'g_tief'), 21, 1.0, .035); [aehre(m, [(0, 0, 0), (x*.3, h*.6, z*.3), (x, h, z)], .0055, .10, 'g_trocken_hell', 'g_trocken_hell') for x, z, h in ((.05, .03, .38), (-.07, .05, .31))]
def dry_tuft(m): m.laub(); halme(m, (0, 0, 0), 15, .29, .021, ('g_trocken', 'g_trocken_tief', 'g_trocken_hell'), 31, .55, .022, .6); [aehre(m, [(0, 0, 0), (x*.3, h*.6, z*.3), (x, h, z)], .0042, .075, 'g_trocken_hell', 'g_trocken', 'g_trocken_tief') for x, z, h in ((.02, .03, .31), (-.04, .015, .27), (.03, -.04, .24))]
def coastal_reed(m):
    m.laub()
    for x, z, h, w in ((0, 0, .485, .6), (-.07, -.08, .36, 3.6), (.09, .05, .42, 5.4)):
        d = rad(w); a = stiel(m, [(x, -.01, z), add((x, h*.5, z), mul(d, .012)), add((x, h, z), mul(d, .04))], .0065, 'stiel'); t0, t1 = .72, .93; K = [a.mitte(t0+(t1-t0)*k/4) for k in range(5)]; Ast(K, lambda t: .0205*(1-(2*t-1)**8*.55), rinde_rippen(9, .05, 3)).bauen(m, 'rohr', m.stufe(18, 8, 5), m.stufe(14, 5, 2)); T = a.rahmen(t0)[0]; m.lod < 2 and kern(m, 'rohr_hell', a.mitte(t1), (.016, .010, .016), 2, .05, 12, 6)
        halme(m, (x, 0, z), 6, h*.74, .026, ('g_mitte', 'g_tief', 'g_hell'), int(h*1000), .60, .015, .5)
def marsh_plant_low_a(m):
    m.laub()
    for x, z, s, w in ((-.03, -.06, 1., .3), (.07, .06, .9, 2.4), (-.07, .07, .75, 4.4)):
        n = m.stufe(7, 5, 4)
        for i in range(n): q = random.Random(int(s*50)*7+i); v = w+i*TAU/n; d = rad(v); blatt(m, ('g_tief', 'g_mitte', 'g_mitte', 'g_hell')[i % 4], (x, -.01, z), norm(add(mul(d, q.uniform(.35, .75)), Y)), add(mul(d, -1), (0, .4, 0)), .20*s*q.uniform(.8, 1.1), .050*s*m.stufe(1, 1.1, 1.4), 'breit', .16, .30, .24, Y, .3)
        d = rad(w+1); a = stiel(m, [(x, 0, z), add((x, .13*s, z), mul(d, .008)), add((x, .235*s, z), mul(d, .03))], .0065); p = a.mitte(1); T = a.rahmen(1)[0]; kern(m, 'g_trocken', add(p, mul(T, .022*s)), (.019*s, .034*s, .019*s), 1, .04, 14, 9); u, v_ = quer(T)
        for j in range(m.stufe(5, 4, 0)): e = add(mul(u, math.cos(j*TAU/5)), mul(v_, math.sin(j*TAU/5))); blatt(m, 'g_trocken_hell' if j % 2 else 'p_creme', add(p, mul(e, .006)), norm(add(mul(e, .42), T)), mul(e, -1), .060*s, .030*s, 'breit', .16, .10)
def succulent_rosette_a(m):
    m.laub(); kern(m, 'su_blatt', (0, .02, 0), (.06, .05, .06), 1)
    for i in range(m.stufe(27, 19, 11)):
        k = m.stufe(27, 19, 11); f = i/k; d = rad(i*GOLD); n = len(FORMEN['breit']) if m.lod == 0 else 4 if m.lod == 1 else 3; blatt(m, (lambda a, b, f=f: 'su_spitze' if a >= n-2 else 'su_hell' if f > .5 else 'su_blatt'), add(mul(d, .014), (0, .015+.05*f, 0)), norm(add(d, (0, .10+1.9*f**1.4, 0))), add(Y, mul(d, -.4)), .225*(1-.45*f), .098*(1-.38*f)*m.stufe(1, 1.1, 1.3), 'breit', .23, -.12, -.10)
def alpine_cushion_a(m):
    m.laub(); c, r = (0, .015, 0), (.235, .145, .21); kern(m, 'polster', c, r, 4, .03, 26, 14); n = m.stufe(64, 32, 13)
    for i in range(n):
        d = kugel(i, n*2); d = norm((d[0], max(.02, d[1]*1.0), d[2])); p = add(c, tuple(d[k]*r[k]*.95 for k in range(3))); N = norm(tuple(d[k]/r[k] for k in range(3))); u, v = quer(N); g = .040*m.stufe(1, 1.3, 1.9)
        for j in range(m.stufe(5, 4, 3)): w = j*TAU/m.stufe(5, 4, 3)+i; e = add(mul(u, math.cos(w)), mul(v, math.sin(w))); blatt(m, 'polster_hell' if (i+j) % 3 == 0 else 's_blatt' if (i+j) % 3 == 1 else 's_mitte', p, norm(add(e, mul(N, .55))), N, g, g*.52, 'breit', .22, .20, .1, N, .3, fein=False)
    for i in range(m.stufe(9, 9, 5)): d = norm((math.cos(i*GOLD)*(.25+.08*i), 1, math.sin(i*GOLD)*(.25+.08*i))); p = add(c, tuple(d[k]*r[k]*.88 for k in range(3))); e = add(p, mul(d, .060)); stiel(m, [p, e], .0035, 'stiel', 5); bluete(m, e, d, .024, ('p_creme', 'p_elfenbein', 'p_rose')[i % 3], 5, seed=i)
def moss_patch_a(m):
    m.laub(); P = [(0, 0, .22, .050)]+[(math.cos(i*GOLD)*(.13+.016*i), math.sin(i*GOLD)*(.12+.013*i), .115-.004*i, .044-.0016*i) for i in range(1, 13)]
    for i, (x, z, r, h) in enumerate(P): kern(m, ('moos', 'moos_hell', 'moos', 'moos_tief')[i % 4], (x, -.004, z), (r, h, r*.86), i+1, .12, 20 if i else 26, 10)
    for i in range(m.stufe(34, 14, 0)):                                                          # kleine Sporentraeger
        q = random.Random(i); x, z, r, h = P[i % len(P)]; w = q.uniform(0, 6.3); s = q.uniform(.1, .75); p = (x+r*s*math.cos(w), h*math.sqrt(1-s*s)*.80-.012, z+r*.86*s*math.sin(w)); e = add(p, (q.uniform(-.006, .006), q.uniform(.026, .036), q.uniform(-.006, .006))); stiel(m, [p, e], .0016, 'moos_hell', 4); m.lod == 0 and kern(m, 'kiefer', e, (.0036, .005, .0036), 1, 0, 6, 4)
def lichen_mat_a(m):
    m.laub(); q = random.Random(4)
    def teller(x, z, r, s, y0=.0, h=.012):                                                        # Flechtenscheibe mit gelapptem, aufgebogenem Rand
        n = m.stufe(44, 20, 11); f = [random.Random(s*9+k).uniform(0, 6) for k in range(3)]; g = lambda a: 1+.12*math.sin(5*a+f[0])+.09*math.sin(9*a+f[1])+.05*math.sin(14*a+f[2]); R = [[(x+r*k*(g(-TAU*j/n) if k > .4 else 1)*math.cos(-TAU*j/n), y0+y*h, z+r*k*(g(-TAU*j/n) if k > .4 else 1)*math.sin(-TAU*j/n)) for j in range(n)] for k, y in ((.80, -.4), (.97, .35), (1., .85), (.93, 1.20), (.74, .82), (.42, 1.05), (0, 1.3))]; haut(m, lambda i, j: 'flechte_tief' if i in (0, 4) else 'flechte', R)
    for i, (x, z, r) in enumerate(((0, 0, .20), (-.20, .08, .115), (.18, .10, .125), (.13, -.13, .10), (-.12, -.15, .095), (.02, .19, .085), (-.25, -.06, .06), (.26, -.03, .06))): teller(x, z, r, i, .0004*i, .012+.0012*i); teller(x*1.05+.01, z, r*.55, i+20, .010+.0012*i, .010)
    for i in range(m.stufe(16, 8, 0)): w = i*GOLD; s = .05+.013*i; x, z = s*math.cos(w), s*math.sin(w)*.8; k = m.stufe(12, 7, 5); h = q.uniform(.014, .022); r = q.uniform(.008, .012); haut(m, lambda a, b: 'p_koralle' if a > 3 else 'flechte_tief', [[(x+r*e*math.cos(-TAU*j/k), .010+h*y, z+r*e*math.sin(-TAU*j/k)) for j in range(k)] for e, y in ((.40, -.2), (.36, .5), (.9, .92), (1., 1.1), (.80, 1.12), (.0, .88))])
# ---------------------------------------------------------------- Pilze
def pilz(m, c, h, r, farbe, seed, neigung=(0, 0), hoehe=.62, punkte=9, ring_=True):
    """Pilz mit gewoelbtem Hut, echten Lamellen, Stielring und Tupfen"""
    q = random.Random(seed); x, y, z = c; e = (x+neigung[0]*h, y+h*(1-hoehe*r/h*.62), z+neigung[1]*h); rs = max(r*.20, h*.055); st = Ast([(x, y-.05*h, z), (x+neigung[0]*h*.15, y+h*.16, z+neigung[1]*h*.15), mix((x, y, z), e, .6), e], lambda t: rs*(1.55-1.9*t+1.35*t*t), rinde_rippen(9, .09, seed)); m.holz(); st.bauen(m, 'pilzstiel', m.stufe(16 if r < .14 else 27, 9, 5), m.stufe(12 if r < .14 else 20, 7, 3)); T = norm(add(st.rahmen(1)[0], (0, .9, 0))); u, v = quer(T); f = [q.uniform(0, 6) for _ in range(3)]
    klein = r < .14; n = m.stufe(30 if klein else 48, 14 if klein else 20, 8 if klein else 10); wel = lambda a: 1+.035*math.sin(3*a+f[0])+.022*math.sin(5*a+f[1]); P = lambda k, b, a: add(e, add(mul(add(mul(u, math.cos(a)), mul(v, math.sin(a))), r*k*wel(a)), mul(T, r*(b+.035*math.sin(3*a+f[2])*k))))
    m.laub(); H = [(.80, -.10), (.96, -.13), (1.015, -.07), (1.0, .02), (.93, .17), (.78, .34), (.57, .47), (.32, .555), (0, .59)] if m.lod == 0 else [(.86, -.10), (1.01, -.05), (.93, .17), (.60, .46), (0, .59)] if m.lod == 1 else [(.9, -.08), (1., .0), (.62, .45), (0, .59)]; H = [(a, b*hoehe/.6) for a, b in H]
    haut(m, lambda i, j: farbe+'_tief' if i < m.stufe(3, 1, 1) else farbe, [[P(a, b, TAU*j/n) for j in range(n)] for a, b in H])
    k = m.stufe(36 if klein else 60, 16 if klein else 24, 8); L = [(.16, .02), (.5, .0), (.82, -.06), (.93, -.10)] if m.lod < 2 else [(.16, .02), (.9, -.08)]; haut(m, lambda i, j: 'lamelle' if j % 2 else 'lamelle_tief', [[P(a, b*hoehe/.6-(.055 if j % 2 else 0)*(m.lod < 2)*min(1, a*1.6), TAU*j/k) for j in range(k)] for a, b in L[::-1]])          # Lamellen
    if ring_ and m.lod < 2:
        t = .66; p = st.mitte(t); T2, u2, v2 = st.rahmen(t); s = st.rf(t); g = m.stufe(26, 12, 6); haut(m, 'lamelle', [[add(add(p, mul(T2, s*b)), mul(add(mul(u2, math.cos(TAU*j/g)), mul(v2, math.sin(TAU*j/g))), s*a*(1+(.09*math.sin(6*TAU*j/g) if a > 1.3 else 0)))) for j in range(g)] for a, b in ((.95, -.25), (1.75, -.72), (1.82, -.55), (.95, .30))])
    if m.lod < 2:
        for i in range(m.stufe(punkte, punkte*2//3, 0)): a = i*GOLD+f[0]; s = .16+.66*((i+.4)/punkte)**.7; g = r*q.uniform(.055, .105); w = math.acos(min(1, s)); (a0, b0), (a1, b1) = next((x, y_) for x, y_ in zip(H[::-1], H[-2::-1]) if y_[0] >= s); p = P(s, b0+(b1-b0)*(s-a0)/(a1-a0)-.006, a); N = norm(add(mul(T, a1-a0), mul(add(mul(u, math.cos(a)), mul(v, math.sin(a))), b0-b1))); U, V = quer(N); kk = m.stufe(12, 7, 5); haut(m, 'punkt', [[add(add(p, mul(N, g*b)), mul(add(mul(U, math.cos(TAU*j/kk)), mul(V, math.sin(TAU*j/kk))), g*a_)) for j in range(kk)] for a_, b in ((1., -.55), (1., .10), (.68, .30), (0, .38))])
def pilzgruppe(L, moosig=None):
    def bau(m):
        for i, (x, z, h, r, f, nx, nz) in enumerate(L): pilz(m, (x, 0, z), h, r, 'hut_'+f, i*7+3, (nx, nz), .62 if i % 2 else .70, 7+(i*3) % 5, i % 3 != 2)
        m.laub(); [kern(m, 'moos' if i % 2 else 'moos_hell', (x, -.006, z), (r, r*.24, r*.85), i+4, .13, 20, 8) for i, (x, z, r) in enumerate(moosig or ())]; [halme(m, (x+r*.5, 0, z-r*.4), 6, r*.9, r*.10, ('g_mitte', 'g_hell'), i+50, .8, r*.2) for i, (x, z, r) in enumerate(moosig or ()) if m.lod < 2]
    return bau
def fungus_coral_cluster(m):
    q = random.Random(17); m.laub()
    def ast(p, d, l, r, tiefe, s):
        z = random.Random(s); u, v = quer(d); e = add(p, mul(d, l)); b = add(mix(p, e, .55), mul(u, l*z.uniform(-.14, .14))); F = ('koralle_a', 'koralle_b', 'koralle_c')[s % 3]; a = Ast([p, b, e], lambda t: r*(1.12-.34*t), lambda t, w, y: 1+.05*math.sin(3*w+t*5+s)); a.bauen(m, F, m.stufe(15, 8, 4), m.stufe(9, 4, 1))
        if tiefe == 0: kern(m, 'punkt', add(e, mul(d, r*.42)), (r*.66, r*.52, r*.66), s, .06, 12, 6); return
        for k in range(3 if tiefe > 1 else 2): w = k*TAU/(3 if tiefe > 1 else 2)+z.uniform(-.4, .4)+s; ast(add(e, mul(d, -r*.25)), norm(add(add(d, (0, .28, 0)), mul(add(mul(u, math.cos(w)), mul(v, math.sin(w))), .62))), l*z.uniform(.60, .76), r*.70, tiefe-1, s*3+k+1)
    kern(m, 'koralle_b', (0, .02, 0), (.17, .10, .16), 3, .12, 24, 12)
    for i in range(6): w = i*TAU/6+.3; ast(add(mul(rad(w), .07), (0, .03, 0)), norm(add(mul(rad(w), .62 if i % 2 else .42), Y)), .17+.03*(i % 3), .052, 2 if i % 2 == 0 else 1, i+1)
    [kern(m, 'moos', add(mul(rad(i*1.9), .19), (0, -.004, 0)), (.09, .025, .075), i, .12, 14, 6) for i in range(4)]
PFLANZEN = {'shrub-flower/bush_a': busch(41), 'shrub-flower/bush_flowering': busch(42, 15), 'shrub-flower/berry_bush': busch(43, 0, 17), 'shrub-flower/fern': fern, 'shrub-flower/plant_flowering': plant_flowering, 'shrub-flower/alpine_flower_carpet': alpine_flower_carpet, **{'groundcover/models/'+f.__name__: f for f in (grass_a, grass_sparse, dry_tuft, coastal_reed, marsh_plant_low_a, succulent_rosette_a, alpine_cushion_a, moss_patch_a, lichen_mat_a)},
 'fungi/fungus_canopy': pilzgruppe([(0, 0, 3.1, 1.42, 'pflaume', -.03, .02), (.95, -.95, 1.05, .46, 'ocker', .10, -.06), (-1.05, .95, .72, .30, 'pflaume', -.12, .10)], [(-.55, -.6, .42), (.6, .45, .36)]), 'fungi/fungus_spire': pilzgruppe([(0, 0, 3.75, .98, 'petrol', .05, -.05), (-.55, .62, 1.75, .52, 'pflaume', -.08, .08), (.62, -.55, 1.05, .36, 'petrol', .12, -.08)], [(-.35, -.4, .34), (.5, .3, .3)]),
 'fungi/fungus_cluster': pilzgruppe([(.02, .02, .90, .30, 'ocker', .02, .0), (.24, -.17, .55, .215, 'pflaume', .10, -.08), (-.26, -.05, .58, .20, 'petrol', -.12, -.02), (.10, .27, .47, .165, 'pflaume', .06, .14), (-.15, .22, .33, .125, 'ocker', -.10, .12), (-.10, -.25, .24, .10, 'ocker', -.04, -.14)], [(0, -.05, .21), (-.12, .16, .17), (.17, .12, .16)]),
 'fungi/fungus_low_mat': pilzgruppe([(-.02, .06, .37, .125, 'ocker', .03, 0), (-.33, .16, .25, .085, 'pflaume', -.1, .05), (.32, -.12, .28, .10, 'petrol', .08, -.1), (.22, .24, .21, .075, 'glut', .1, .1), (-.24, -.18, .18, .065, 'ocker', -.1, -.1), (.48, .10, .15, .055, 'pflaume', .1, 0), (-.05, -.26, .15, .055, 'glut', 0, -.1)], [(0, 0, .34), (-.33, .10, .24), (.33, -.05, .26), (.18, .24, .20), (-.20, -.20, .20), (.48, .12, .15)]),
 'fungi/fungus_luminous_group': pilzgruppe([(.0, .02, .57, .165, 'glut', .02, 0), (-.27, -.05, .42, .13, 'glut', -.12, -.04), (.25, -.13, .33, .12, 'ocker', .1, -.1), (.12, .24, .27, .09, 'glut', .08, .14), (-.16, .19, .20, .07, 'glut', -.1, .1)], [(0, .02, .20), (-.22, .02, .15), (.2, -.04, .16)]), 'fungi/fungus_coral_cluster': fungus_coral_cluster}
PFLANZEN = {k: (f, None, None) for k, f in PFLANZEN.items()}
