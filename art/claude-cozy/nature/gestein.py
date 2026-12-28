"""Felsen, Basalt und Totholz"""
from naturkit import *
from pflanzen import pilz, halme, rosette, bluete, stiel, rad
def saeule(m, x, z, r, h, seed, farbe, schief=(0, 0), moosig=False, tief=-.12):
    """Sechskantsaeule aus gefasten Trommeln"""
    q = random.Random(seed); A = norm((schief[0], 1, schief[1])); U = norm(cross(A, Z)); U = norm(add(mul(U, math.cos(seed)), mul(cross(A, U), math.sin(seed)))); V = cross(A, U); y = [tief]; ec = lambda s: fillet([(r*s*math.cos(TAU*i/6), r*s*math.sin(TAU*i/6)) for i in range(6)], r*.16 if m.lod == 0 else 0, 3)
    while m.lod < 2 and h-y[-1] > r*2.1: y.append(y[-1]+r*q.uniform(1.1, 1.8))
    y.append(h)
    for a, b in zip(y, y[1:]): o = (x+q.uniform(-.02, .02)*r, 0, z+q.uniform(-.02, .02)*r); m.extr(farbe, ec(q.uniform(.94, 1.) if b < h else .98), a, b, o, U, V, A, bevel=r*.10 if m.lod < 2 else 0, seg=3-m.lod, crease=34)
    c = add((x, 0, z), mul(A, h))
    if moosig:                                                                                   # Moospolster folgt der Sechskantkante und haengt in Zungen ueber
        n = m.stufe(60, 26, 12); f = q.uniform(0, 6); R = []
        for k_, b in ((1.045, 'z'), (1.10, .5), (1.085, .0), (1.0, .115), (.80, .17), (.45, .20), (0, .21)):
            g = []
            for j in range(n): w = TAU*j/n; e = r*math.cos(math.pi/6)/math.cos((w % (TAU/6))-TAU/12)*(1-.05*math.cos(6*w)**8); zu = .20+.12*math.sin(3*w+f)+.09*math.sin(7*w+2*f); y_ = -zu if b == 'z' else -zu*b if k_ > 1.05 and b else b+.022*math.sin(5*w+k_*9+f)*(k_ > 0); g.append(add(add(c, mul(A, r*y_)), mul(add(mul(U, math.cos(w)), mul(V, math.sin(w))), e*k_)))
            R.append(g)
        m.laub(); haut(m, 'moos', R if dot(cross(U, V), A) > 0 else [z_[::-1] for z_ in R]); m.holz()
def basalt(L):
    def bau(m):
        for i, (x, z, r, h, f, s, w) in enumerate(L): saeule(m, x, z, r, h, i*3+5, f, s, w)
        for i in range(5): w = i*GOLD+.6; brocken(m, ('basalt', 'basalt_hell')[i % 2], (.44*math.cos(w), .015, .44*math.sin(w)), (.10-.009*i, .07-.006*i, .085-.008*i), i+30, 12, 12, 18, 11)
        m.laub(); [kern(m, 'moos', (.36*math.cos(w), -.005, .36*math.sin(w)), (.13, .04, .10), int(w*9), .12, 18, 8) for w in (1.5, 3.9)]; halme(m, (.36*math.cos(1.5), .02, .36*math.sin(1.5)), 8, .17, .018, ('g_mitte', 'g_hell'), 5, .8, .04)
    return bau
def fels(teile, moose=(), kiesel=4, gr=.4, farbe='granit', gras=True):
    def bau(m):
        O = []
        for i, (c, r, mat, s, U, eb, sch) in enumerate(teile): O.append(brocken(m, mat, (c[0], c[1]*.52, c[2]), (r[0], r[1]+c[1]*.48, r[2]), s, eb, sch, 46 if i == 0 else 32, 28 if i == 0 else 20, unten=-.07-.013*i, U=norm(U)))
        q = random.Random(len(teile)*7+kiesel)
        for i in range(kiesel): w = i*GOLD+1; g = gr*q.uniform(.12, .22); brocken(m, (farbe, 'kiesel_warm', farbe+'_hell')[i % 3], (gr*1.08*math.cos(w), g*.25, gr*.98*math.sin(w)), (g, g*.70, g*.85), i+60, 11, 9, 18, 11, U=rad(w))
        m.laub()
        for i, d, oe, s, mat in moose: mooskappe(m, O[i], d, oe, s, mat, .045*min(1.2, max(teile[i][1])/.5), 64, 9, .30)
        for i in range(3 if gras else 0): w = i*2.2+.4; p = (gr*.98*math.cos(w), 0, gr*.92*math.sin(w)); kern(m, 'moos', p, (gr*.20, gr*.07, gr*.16), i, .12, 16, 7); halme(m, p, 7, gr*.42, gr*.040, ('g_mitte', 'g_hell', 'g_tief'), i+70, .8, gr*.06)
    return bau
S1 = (1, 0, .3)
def fallen_log(m):
    K = [(-1.30, .27, .10), (-.70, .30, -.02), (0, .29, .03), (.65, .27, -.04), (1.30, .24, .06)]; rel = rinde_platten(12, 13, .17, 3); r = lambda t: .275-.045*t+.02*math.sin(t*9); st = Ast(K, r, rel); n = m.stufe(60, 22, 9); st.bauen(m, 'eiche', n, m.stufe(80, 20, 6), 'offen')
    for e, s in ((0, -1), (1, 1)):                                                               # Stirnseite mit Rindenrand, Jahresringen und Hoehlung
        T, u, v = st.rahmen(e); T = mul(T, s); c = st.mitte(e); g = lambda k, h: [add(add(c, mul(T, h)), mul(sub(st.ort(e, s*TAU*j/n), c), k)) for j in range(n)]; hohl = e == 0; R = [(1., 0), (.96, .018), (.88, .014)]; haut(m, 'eiche_tief', [g(*x) for x in R]); H = [(.88, .014), (.62, .024), (.52, .018)] if hohl else [(.88, .014), (.5, .022), (0, .026)]; haut(m, 'schnitt', [g(*x) for x in H])
        if hohl: haut(m, 'hoehle', [g(.52, .018), g(.47, -.10), g(.40, -.32), g(0, -.34)])
        elif m.lod == 0: [haut(m, 'schnitt_ring', [g(k-.014, .012+.006*(1-k)), g(k, .022+.006*(1-k)), g(k+.014, .012+.006*(1-k))]) for k in (.22, .40, .58, .74)]
    for i, (t, w, l, a) in enumerate(((.30, 1.1, .20, .5), (.62, 2.3, .15, .4), (.80, .5, .11, .3))): aststumpf(m, st, t, w, .060-.010*i, l, 'eiche', i+3, a)
    m.laub(); ort = lambda t0: (lambda d, auf=0.: st.ort(t0+d[0]*.17, math.atan2(d[2], max(.05, d[1])*1.3)*1.+oben(t0), auf)); oben = lambda t: max(range(48), key=lambda k: st.normale(t, TAU*k/48)[1])*TAU/48
    for t, s, oe in ((.44, 2, 1.0), (.75, 5, .75)): mooskappe(m, ort(t), Y, oe, s, 'moos' if s == 2 else 'moos_hell', .035, 40, 8, .25)
    for i, (t, h, r_) in enumerate(((.18, .17, .062), (.215, .12, .045), (.155, .10, .038))): p = st.ort(t, oben(t)+.25*(i-1), -.01); pilz(m, p, h, r_, 'hut_ocker', i+3, (0, .1*(i-1)), .62, 6, False)
    m.laub(); rosette(m, st.ort(.60, oben(.6), .0), 6, .11, .05, ('s_mitte', 's_blatt', 's_hell'), 4); halme(m, (-.35, 0, -.29), 9, .20, .020, ('g_mitte', 'g_hell'), 6, .8, .05); halme(m, (.75, 0, .27), 8, .18, .020, ('g_mitte', 'g_hell'), 7, .8, .05); [kern(m, 'moos', p, r_, i, .12, 18, 7) for i, (p, r_) in enumerate((((-.35, -.01, -.27), (.20, .06, .12)), ((.72, -.01, .25), (.22, .05, .11))))]
def root_stump(m):
    rel = rinde_rippen(13, .10, 9); w6 = wurzelfuss(rel, 6, .20, .62, 9); r = lambda t: .325-.055*t; H = .74; st = Ast([(0, -.10, 0), (.01, H*.35, 0), (-.01, H*.7, .01), (0, H, 0)], r, w6, True); n = m.stufe(66, 24, 10); st.bauen(m, 'eiche', n, m.stufe(44, 14, 5), 'offen'); wurzeln(m, st, 6, .30, .42, 'eiche', 10, rinde_rippen(6, .14, 4)); c = st.mitte(1)
    g = lambda k, h: [add(mix(c, st.ort(1, TAU*j/n), k), (0, h+.045*k*math.cos(TAU*j/n+1), 0)) for j in range(n)]; haut(m, 'eiche_tief', [[st.ort(1, TAU*j/n) for j in range(n)], g(.985, .05), g(.93, .062), g(.87, .040)]); haut(m, 'schnitt', [g(.87, .040), g(.5, .046), g(0, .050)])
    if m.lod == 0: [haut(m, 'schnitt_ring', [g(k-.013, .043), g(k, .056), g(k+.013, .043)]) for k in (.20, .36, .52, .66, .78)]
    for j in range(m.stufe(6, 4, 0)): w = 2.3+.10*j; p = add(mix(c, st.ort(1, w), .93), (0, .03, 0)); Ast([p, add(p, (0, .06, 0)), add(p, (.012*(j % 3-1), .10+.035*(j*7 % 4), .008))], lambda t: .022*(1-t)+.002).bauen(m, 'schnitt' if j % 2 else 'schnitt_ring', m.stufe(6, 4, 3), 3, 'spitz')         # stehengebliebene Bruchfasern
    astloch(m, st, .52, 4.4, .070, 'eiche_tief', 'hoehle'); aststumpf(m, st, .45, .7, .055, .12, 'eiche', 5)
    for i, (t, w, h, r_) in enumerate(((.12, 5.35, .20, .075), (.10, 5.65, .14, .055), (.10, 5.10, .11, .042))): p = st.ort(.14, w); pilz(m, (p[0]*1.10, .02, p[2]*1.10), h, r_, 'hut_ocker', i+8, (.08*math.cos(w), .08*math.sin(w)), .62, 7, i == 0)
    m.laub()
    for w, t, s in ((3.4, .16, .15), (1.6, .14, .13), (3.0, .55, .09)): kern(m, 'moos', st.ort(t, w, -.03), (s, s*.62, s), int(w*5), .13, 20, 10)
    mooskappe(m, lambda d, auf=0.: add(mix(c, st.ort(1, 3.2+math.atan2(d[2], d[1]+1e-6)*.0+d[2]*1.1), .80+.20*d[0]), (0, .045+auf, 0)), Y, .62, 6, 'moos_hell', .030, 30, 5, .3); halme(m, (.36, 0, .30), 9, .24, .024, ('g_mitte', 'g_hell', 'g_tief'), 8, .8, .05); a = stiel(m, [add(c, (.02, .03, .02)), add(c, (.03, .10, .02)), add(c, (.05, .15, .03))], .006); rosette(m, a.mitte(1), 5, .085, .042, ('s_blatt', 's_hell'), 3)
def twig_pebble_group(m):
    st = Ast([(-.47, .045, -.12), (-.18, .06, -.02), (.10, .045, .02), (.46, .05, -.10)], lambda t: .040-.017*t, rinde_rippen(7, .20, 4)); st.bauen(m, 'zweig', m.stufe(26, 10, 5), m.stufe(44, 12, 4), 'schnitt', anfang='schnitt'); a = Ast([st.mitte(.42), add(st.mitte(.55), (0, .05, .10)), add(st.mitte(.66), (.03, .09, .22))], lambda t: .021*(1-.55*t), rinde_rippen(5, .16, 5)); a.bauen(m, 'zweig', m.stufe(14, 6, 4), m.stufe(18, 6, 2), 'schnitt'); aststumpf(m, st, .25, 1.0, .015, .05, 'zweig', 3)
    for i, (x, z, r, f) in enumerate(((.22, .28, .125, 'granit'), (-.20, .27, .10, 'kiesel_warm'), (.03, -.22, .085, 'schiefer'), (.40, .12, .06, 'granit_hell'), (-.36, .10, .055, 'granit'))): o = brocken(m, f, (x, r*.42, z), (r, r*.72, r*.84), i+3, 14, 9, 30, 18, U=norm((1, 0, i*.7))); i < 2 and (m.laub(), mooskappe(m, o, (.2, 1, -.1), .72, i+4, 'moos', .012, 32, 6, .35), m.holz())
    m.laub(); [blatt(m, f, p, d, Y, .11, .075, 'birke', .10, .20, .10) for f, p, d in (('b_gold', (-.02, .012, .16), (1, .15, .6)), ('p_koralle', (.30, .012, -.14), (-.5, .12, -1)), ('b_blatt', st.ort(.7, 1.5), (.4, .7, .7)))]; kern(m, 'moos', (-.08, -.004, .05), (.13, .03, .09), 5, .12, 18, 7)
GESTEIN = {'rocks-deadwood/'+k: (f, None, None) for k, f in dict(
 stone_a=fels([((0, .42, 0), (.52, .56, .46), 'granit', 3, S1, 15, 15), ((.40, .12, -.26), (.17, .16, .15), 'granit_hell', 8, X, 13, 12)], [(0, (-.25, 1, .15), .74, 3, 'moos'), (1, (0, 1, 0), .6, 4, 'moos_hell')], 4, .50), stone_b=fels([((0, .38, 0), (.62, .60, .44), 'schiefer', 11, (1, .0, -.2), 13, 20), ((-.44, .12, -.18), (.18, .15, .15), 'schiefer_hell', 5, X, 12, 14)], [(0, (.45, 1, .2), .60, 7, 'moos')], 4, .54, 'schiefer'),
 stone_cluster=fels([((.05, .70, 0), (.36, .90, .34), 'granit', 21, S1, 15, 16), ((-.40, .34, -.14), (.28, .46, .27), 'granit_hell', 22, X, 14, 14), ((.40, .27, .34), (.30, .36, .28), 'granit', 23, (1, 0, -.5), 14, 14), ((.38, .12, -.32), (.17, .17, .15), 'granit_hell', 24, X, 13, 12)], [(0, (.1, 1, .3), .62, 5, 'moos'), (1, (-.2, 1, 0), .72, 6, 'moos_hell'), (2, (.3, 1, .1), .70, 8, 'moos')], 5, .62), stone_tall=fels([((0, .88, 0), (.40, 1.10, .36), 'schiefer', 32, S1, 14, 18), ((.24, .14, -.22), (.18, .20, .16), 'schiefer_hell', 33, X, 13, 12)], [(0, (-.3, 1, .1), .50, 4, 'moos')], 4, .40, 'schiefer'),
 mossy_glacial_boulder=fels([((0, .22, 0), (.92, .44, .58), 'gletscher', 41, (1, 0, .1), 17, 13), ((-.62, .08, .30), (.20, .14, .17), 'granit_hell', 42, X, 13, 12)], [(0, (.10, 1, .05), 1.02, 9, 'moos'), (0, (-.75, .55, -.2), .30, 10, 'moos_hell')], 5, .74),
 basalt_cluster=basalt([(-.05, -.02, .27, 1.05, 'basalt', (.02, .0), True), (.38, -.10, .23, .68, 'basalt_hell', (.08, -.04), True), (-.40, .22, .21, .52, 'basalt_warm', (-.08, .06), False), (.18, .38, .22, .40, 'basalt', (.03, .09), True)]), basalt_spire=basalt([(-.02, 0, .24, 2.10, 'basalt', (.02, .01), True), (.36, .06, .20, 1.36, 'basalt_hell', (.05, .0), False), (-.32, .20, .19, .92, 'basalt_warm', (-.05, .05), True), (.10, .38, .18, .62, 'basalt', (.0, .07), True)]),
 fallen_log=fallen_log, root_stump=root_stump, twig_pebble_group=twig_pebble_group).items()}
