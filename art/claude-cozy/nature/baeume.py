"""Laub- und Nadelbaeume. Umriss, Hoehe und Radius wie in art/vegetation, Ausarbeitung neu."""
from naturkit import *
# Kronenballen (x/R, y/H, z/R, rx/R, ry/H, rz/R) aus den Originalen
LAUB = dict(birch_a=(4.2024, 1.4302, 'b', 301, .86, [(-.48, .67, .06, .33, .13, .33), (.39, .75, -.18, .27, .11, .30), (.06, .91, .12, .28, .10, .30)]),
 birch_b=(5.5082, 2.1417, 'b', 302, .85, [(-.50, .61, .12, .28, .13, .27), (.40, .66, .28, .27, .13, .28), (.16, .76, -.38, .30, .13, .30), (-.30, .84, -.15, .28, .12, .30), (.12, .91, .14, .26, .10, .27)]),
 frost_willow_a=(1.22, 1.05, 'w', 411, .65, [(-.45, .49, .10, .36, .15, .31), (.26, .65, -.27, .37, .15, .33), (.28, .76, .25, .31, .15, .29)]), frost_willow_b=(1.76, 1.28, 'w', 416, .71, [(-.46, .60, -.15, .34, .18, .32), (.19, .62, -.28, .32, .20, .33), (.37, .72, .20, .32, .18, .33), (-.15, .82, .16, .31, .15, .28)]),
 frost_willow_c=(2.42, 1.57, 'w', 413, .73, [(-.38, .56, .25, .36, .19, .32), (.35, .66, -.16, .31, .22, .33), (.22, .80, .23, .31, .14, .28), (-.18, .85, -.20, .32, .13, .32), (.02, .71, -.05, .26, .18, .29)]),
 broadleaf_canopy=(5.25, 3.10, 'e', 505, .76, [(-.44, .63, .03, .35, .19, .38), (.42, .62, .06, .36, .19, .37), (.10, .71, -.38, .37, .17, .33), (-.14, .73, .38, .35, .17, .32), (-.15, .88, -.08, .38, .14, .38), (.28, .83, .10, .34, .15, .34)]),
 mountain_birch=(1.88, 1.42, 'b', 717, .80, [(-.29, .55, .09, .26, .12, .25), (.30, .75, -.31, .29, .12, .25), (.58, .78, .08, .28, .12, .26), (.13, .90, .12, .27, .12, .25)]))
def laubbaum(k):
    H, R, art, seed, top, LL = LAUB[k]; rinde, tief = dict(b=('birke', 'birke_marke'), w=('weide', 'weide_tief'), e=('eiche', 'eiche_tief'))[art]; form = dict(b='birke', w='weide', e='laub')[art]; berg = k == 'mountain_birch'; r0 = H*dict(b=.034, w=.052, e=.060)[art]*(1.35 if berg else 1)
    def bau(m):
        q = random.Random(seed); lx, lz = (q.random()-.5)*R*.28, (q.random()-.5)*R*.20; f = lambda t: (R*(-.12*math.sin(math.pi*t)+.32*t*t), top*H*t, R*(.05*math.sin(math.pi*t*1.6)-.10*t*t)) if berg else (lx*(.4*t+.6*t*t)+.055*R*math.sin(t*4.2), top*H*t, lz*t+.045*R*math.sin(t*5.6))
        K = [f(0)]+[f(i/8) for i in range(1, 9)]; K[0] = (0, -.12*min(1, H/3), 0); rel = dict(b=rinde_rippen(5, .035, seed), w=rinde_rippen(9, .15, seed), e=rinde_platten(11, 9, .17, seed))[art]
        st = Ast(K, lambda t: r0*((1-t)**.75*.86+.14), wurzelfuss(rel, 5, r0*1.15, .75 if art != 'b' else .55, seed), True); n = m.stufe(dict(b=24, w=36, e=55)[art], dict(b=12, w=16, e=20)[art], 7); s = m.stufe(dict(b=30, w=44, e=78)[art], 16, 6); st.bauen(m, rinde, n, s); m.stamm = st
        wurzeln(m, st, 5, r0*1.05, r0*dict(b=1.5, w=2.0, e=2.1)[art], rinde, seed+3, rinde_rippen(5, .10, seed+1))
        if art == 'b': lentizellen(m, st, m.stufe(30 if H > 3 else 16, 13, 0), seed+5); [astloch(m, st, a, b, r0*.17, 'birke_schatten', 'birke_marke') for a, b in ((.30, 4.1), (.46, 1.2))]
        else: astloch(m, st, .30, 4.3, r0*.34, tief, 'hoehle'); aststumpf(m, st, .24, 1.0, r0*.24, r0*.9, rinde, seed+8); aststumpf(m, st, .40, 5.6, r0*.17, r0*.7, rinde, seed+9)
        B = []; hoch = max(range(len(LL)), key=lambda i: LL[i][1])
        for i, (x, y, z, rx, ry, rz) in enumerate(LL):                                              # tragende Aeste
            c = (x*R, y*H, z*R); t0 = min(.90, max(.10 if berg else .30, (y-(.42 if berg else .20))/top)); t0 = (.90 if berg else .95) if i == hoch else t0; a = st.mitte(t0); ra = max(st.rf(t0)*.96, r0*.30) if i == hoch else min(st.rf(t0)*.80, r0*.62); h = math.dist(a, c); K_ = [a, add(mix(a, c, .33), (0, -.03*h, .04*h*math.sin(i*2))), add(mix(a, c, .68), (0, .02*h, -.05*h*math.cos(i*3))), c]; ast = Ast(K_, lambda t, ra=ra: ra*(1-.68*t), rel if art != 'b' else rinde_rippen(4, .05, seed+i)); ast.bauen(m, rinde, m.stufe(dict(b=12, w=18, e=22)[art], 8, 5), m.stufe(16, 7, 3)); B.append(ast)
            if art == 'b': lentizellen(m, ast, m.stufe(7, 3, 0), seed+20+i, .12, .7)
            if m.lod < 2 and art != 'w': w = i*2.1; p = ast.mitte(.45); e = add(p, (R*.13*math.cos(w), H*.045, R*.13*math.sin(w))); Ast([p, mix(p, e, .5), e], lambda t, ra=ra: ra*.36*(1-.55*t)).bauen(m, rinde, m.stufe(8, 5, 4), m.stufe(5, 2, 1)); m.laub(); g = R*.12; wolke(m, e, (g, g*.72, g), art, 34, g*1.05, seed+70+i, form, .82); m.holz()
        m.laub(); W = []
        for i, (x, y, z, rx, ry, rz) in enumerate(LL):
            c, r = (x*R, y*H, z*R), (rx*R, ry*H, rz*R); G = sum(r)/3; l = G*dict(b=.40, w=.54, e=.52)[art]; dichte = dict(b=78, w=82, e=62)[art]; W.append((c, mul(r, dict(b=.96, w=.92, e=.86)[art]), dichte, l, seed+i, .15*(y-.7)*4)); nb = 4 if art != 'w' else 3
            for j in range(nb): w = i*1.3+j*TAU/nb+.4; hoch = (.34, -.26, .42, -.12)[j]; d = (math.cos(w)*.74, hoch, math.sin(w)*.74); W.append((add(c, (d[0]*r[0], d[1]*r[1], d[2]*r[2])), mul(r, .46+.08*math.sin(i+j*2)), round(dichte*.40), l*.88, seed*3+i*11+j, .2*hoch+.1))
        for i, (c, r, anz, l, sd, sonne) in enumerate(W): wolke(m, c, r, art, anz, l, sd, form, dict(b=.84, w=.44, e=.80)[art], 1.05 if art == 'w' else .78, .035, .74, sonne, [w[:2] for k, w in enumerate(W) if k != i])
    return bau, H, R
NADEL = dict(pine_a=(4.512, 1.80, 801, 13, .20, 8.2, .0), pine_b=(6.912, 2.10, 802, 15, .30, 7.8, .0), pine_sapling=(2.35, .98, 803, 10, .115, 7.6, .0), pine_sparse=(4.304, 1.72, 804, 8, .34, 6.2, .55))
def nadelbaum(k):
    H, R, seed, lagen, y0, je, luecke = NADEL[k]; r0 = H*(.030 if H > 3 else .036)
    def bau(m):
        q = random.Random(seed); bx, bz = q.uniform(-.05, .05)*R, q.uniform(-.05, .05)*R; K = [(0, -.12*min(1, H/3), 0)]+[(bx*math.sin(t*3.4), H*.93*t, bz*math.sin(t*4.4)) for t in [i/7 for i in range(1, 8)]]; rel = rinde_platten(9, 15 if H > 5 else 11, .20, seed)
        st = Ast(K, lambda t: r0*((1-t)**.85*.90+.10), wurzelfuss(rel, 5, r0*1.3, .75, seed), True); st.bauen(m, 'kiefer', m.stufe(45, 18, 7), m.stufe(96 if H > 3 else 60, 22, 5), 'spitz'); wurzeln(m, st, 5, r0*1.1, r0*2.3, 'kiefer', seed+1, rinde_rippen(5, .12, seed)); m.stamm = st
        [aststumpf(m, st, y0*a, w, r0*.20, r0*1.5, 'kiefer_tief', seed+20+i, .15) for i, (a, w) in enumerate(((.42, .8), (.60, 3.6), (.78, 5.1), (.95, 2.2)))]
        if H > 3: astloch(m, st, y0*.70, 4.4, r0*.26, 'kiefer_tief', 'hoehle')
        m.laub(); prof = lambda u: (1-u)**.74*(1-.10*math.exp(-(u/.07)**2)); hoehen = [y0+(.925-y0)*((i+.15)/lagen)**.66 for i in range(lagen)]
        if not luecke or m.lod == 2:                                                              # dichter Kern hinter den Aesten
            nk = m.stufe(18, 10, 7)
            for i, yy in enumerate(hoehen):
                u = i/lagen; rr = R*prof(u)*(.48-.24*u if not luecke else .30); h = H*(.925-y0)/lagen; c = st.mitte(yy/.93); g = lambda f, y: [add((c[0], yy*H+y*h, c[2]), (rr*f*math.cos(-TAU*j/nk)*(1+.12*(j % 2)), 0, rr*f*math.sin(-TAU*j/nk)*(1+.12*(j % 2)))) for j in range(nk)]; haut(m, 'n_tief' if i > lagen*.5 else 'n_kern', [g(.12, -.05), g(.92, -.28), g(.58, .45), g(.16, 1.15)])
        for i, yy in enumerate(hoehen):
            u = i/lagen; rr = R*prof(u); anz = max(6, round(je*(1-.30*u))); anz = max(4, round(anz*m.stufe(1, .85, .72)))
            for j in range(anz):
                z = random.Random(seed*131+i*37+j); w = TAU*(j+.5*(i % 2)+z.uniform(-.16, .16))/anz
                if luecke and z.random() < luecke*(.55 if i > 2 else .35): continue
                y = yy*H+z.uniform(-.018, .018)*H; o = st.mitte(min(.98, y/(H*.93))); o = (o[0], y, o[2]); l = rr*z.uniform(.90, 1.04)*1.02; d = (math.cos(w), (.06+.75*u), math.sin(w)); b = max(l*(.62 if anz > 7 else .74), .10)
                if luecke or (i < 2 and H > 3): m.holz(); ho = z.uniform(.30, .40); e = add(o, mul(norm(d), l*.55)); Ast([o, add(mix(o, e, .5), (0, .01*l, 0)), add(e, (0, -ho*l*.30, 0))], lambda t: r0*.30*(1-.7*t)).bauen(m, 'kiefer_tief', m.stufe(8, 5, 3), m.stufe(5, 2, 1)); m.laub()
                tannenast(m, add(o, mul(norm((d[0], 0, d[2])), l*(.06 if not luecke else .16))), d, l*(.94 if not luecke else .84), b, seed*17+i*41+j, .42-.22*u, 4, .30*u+z.uniform(-.1, .15))
        c = st.mitte(.985)                                                                        # Wipfel
        for j in range(m.stufe(7, 5, 4)): w = j*GOLD; finger(m, 'n_hell', (c[0], H*(.900+.006*j), c[2]), norm((math.cos(w)*.62, .85, math.sin(w)*.62)), (math.cos(w), .1, math.sin(w)), H*.055, H*.022, 3, .15, .26, None, 0, 'n_spitze')
        for j in range(3): w = j*TAU/3; finger(m, 'n_spitze', (c[0], H*.905, c[2]), (math.cos(w)*.03, 1, math.sin(w)*.03), (math.cos(w), 0, math.sin(w)), H*.095, H*.024, 4, .02, .30)
    return bau, H, R
def creeping_mountain_pine(m):
    H, R, seed = .784, 1.44, 811; q = random.Random(seed)
    for i in range(7):
        w = i*TAU/7+q.uniform(-.2, .2); l = R*q.uniform(.62, .84); d = (math.cos(w), 0, math.sin(w)); s = (-d[2], 0, d[0]); K = [(0, -.06, 0), add(mul(d, l*.16), (0, .13, 0)), add(add(mul(d, l*.52), mul(s, l*.10*math.sin(i*2))), (0, .15+.05*(i % 3), 0)), add(add(mul(d, l*.84), mul(s, l*.02)), (0, .34+.05*(i % 2), 0))]; a = Ast(K, lambda t: .062*(1-.72*t), rinde_platten(6, 7, .22, seed+i)); a.bauen(m, 'kiefer', m.stufe(24, 10, 5), m.stufe(34, 9, 4))
        m.laub()
        for j in range(m.stufe(7, 6, 4)):
            z = random.Random(seed*50+i*20+j); k = m.stufe(7, 6, 4); t = .34+.66*(j+.5)/k; p = a.mitte(t); v = w+(-1 if j % 2 else 1)*z.uniform(.35, 1.15)*(1-.5*t); g = R*z.uniform(.26, .36); e = (math.cos(v), z.uniform(.45, .85), math.sin(v)); tannenast(m, p, e, g, g*.78, seed*9+i*13+j, .42, 3, z.uniform(-.1, .45))
        e = a.mitte(1)
        for j in range(m.stufe(6, 4, 2)): v = w+j*GOLD; finger(m, 'n_hell', e, (math.cos(v)*1.0, .8, math.sin(v)*1.0), (math.cos(v), .2, math.sin(v)), R*.10, R*.040, 2, .25, .30, None, 0, 'n_spitze')
        m.holz()
    m.laub(); kern(m, 'n_kern', (0, .17, 0), (R*.24, .09, R*.24), 3, .14)
    for j in range(m.stufe(11, 8, 5)): z = random.Random(j+90); v = j*GOLD; g = R*z.uniform(.30, .40); tannenast(m, (.10*math.cos(v), .16, .10*math.sin(v)), (math.cos(v)*.75, z.uniform(.55, 1.1), math.sin(v)*.75), g, g*.75, 900+j, .40, 3, z.uniform(0, .5))
def dead_tree(m):
    """abgestorbener Baum: gewundene Holzfasern, Spechtloch, gesplitterte Enden"""
    H, R, seed = 3.95, 1.65, 601; r0 = H*.052; K = [(0, -.12, 0), (.03, H*.12, .02), (-.05, H*.28, .05), (.02, H*.46, .0), (.10, H*.64, -.06), (.05, H*.80, -.04), (.12, H*.93, .02)]; rel = rinde_rippen(11, .20, seed); st = Ast(K, lambda t: r0*((1-t)**.8*.82+.18), wurzelfuss(rel, 5, r0*1.4, .95, seed), True); st.bauen(m, 'tot', m.stufe(52, 20, 8), m.stufe(70, 20, 7)); wurzeln(m, st, 5, r0*1.1, r0*2.8, 'tot', seed+1, rinde_rippen(6, .16, seed)); m.stamm = st
    def splitter(p, d, r, s):                                                                      # gebrochene Holzfasern
        for j in range(m.stufe(9, 5, 3)): z = random.Random(s*30+j); u, v = quer(d); a = j*GOLD; f = add(mul(u, math.cos(a)), mul(v, math.sin(a))); b = add(p, add(mul(f, r*.55), mul(d, -r*1.0))); l = r*z.uniform(1.8, 4.2); Ast([b, add(b, mul(d, l*.5)), add(b, add(mul(d, l), mul(f, r*.10)))], lambda t: r*.42*(1-t)+.002).bauen(m, 'schnitt_ring' if j % 3 else 'tot', m.stufe(6, 4, 3), m.stufe(3, 2, 1), 'spitz')
    splitter(st.mitte(1), st.rahmen(1)[0], st.rf(1), 1)
    for i, (t, E, w, zweige) in enumerate(((.42, (-.63, .65, .12), .52, ((.55, (.25, .10, -.24)), (.75, (-.10, .13, .20)))), (.60, (.56, .82, -.20), .46, ((.5, (.16, .13, .22)), (.72, (.20, .04, -.16)))), (.78, (-.30, .90, -.33), .38, ((.6, (-.14, .07, .16)),)), (.27, (.52, .45, .30), .42, ((.55, (.10, .13, .16)), (.7, (.18, -.02, .12)))), (.52, (-.10, .70, .62), .34, ((.6, (.18, .08, .08)),)))):
        a = st.mitte(t); e = (E[0]*R, E[1]*H, E[2]*R); h = math.dist(a, e); s = norm((-(e[2]-a[2]), 0, e[0]-a[0])); r = r0*w; ast = Ast([a, add(mix(a, e, .30), (0, -.05*h, 0)), add(mix(a, e, .62), add(mul(s, .10*h*(-1)**i), (0, -.02*h, 0))), e], lambda t, r=r: r*(1-.70*t), rinde_rippen(7, .18, seed+i)); ast.bauen(m, 'tot', m.stufe(26, 10, 5), m.stufe(26, 9, 4)); splitter(ast.mitte(1), ast.rahmen(1)[0], ast.rf(1), 5+i)
        for j, (u, v) in enumerate(zweige): p = ast.mitte(u); b = add(p, (v[0]*R, v[1]*H, v[2]*R)); g = math.dist(p, b); zw = Ast([p, add(mix(p, b, .5), (0, -.10*g, 0)), b], lambda t, r=r: r*.40*(1-.8*t), rinde_rippen(5, .16, seed+i*5+j)); zw.bauen(m, 'tot', m.stufe(14, 7, 4), m.stufe(12, 5, 2)); c = zw.mitte(.6); d = add(c, (v[2]*R*.35, abs(v[1])*H*.45+.05, -v[0]*R*.35)); Ast([c, mix(c, d, .5), d], lambda t, r=r: r*.17*(1-.8*t)).bauen(m, 'tot_tief', m.stufe(8, 5, 3), m.stufe(5, 2, 1))
    astloch(m, st, .34, 4.5, r0*.36, 'tot_tief', 'hoehle'); astloch(m, st, .50, 2.7, r0*.24, 'tot_tief', 'hoehle'); aststumpf(m, st, .20, 5.4, r0*.30, r0*1.3, 'tot', 3); aststumpf(m, st, .68, 4.0, r0*.22, r0*1.0, 'tot', 4)
    for j, (t, w, s) in enumerate(((.13, 4.0, .16), (.165, 4.25, .13), (.20, 3.9, .10))):          # Baumpilze
        p = st.ort(t, w, -.02); N = st.normale(t, w); S = cross(Y, N); k = m.stufe(12, 7, 4); prof = ((.0, .30), (.75, .26), (1., .05), (.92, -.10), (.0, -.22)); haut(m, lambda a, b: 'hut_ocker' if a > 1 else 'lamelle', [[add(p, add(add(mul(N, s*x*math.sin(math.pi*i/k)*.9), mul(S, -s*x*math.cos(math.pi*i/k))), (0, s*y, 0))) for i in range(k+1)] for x, y in prof][::-1], zu=False)
    for j in range(m.stufe(5, 3, 0)): w = 1.2+j*.5; p = st.ort(.02+.012*j, w, -.01); kern(m, 'moos', p, (.09, .05, .08), j+3, .12, 12, 6)
BAEUME = {**{f'trees/{k}': laubbaum(k) for k in LAUB}, 'trees/dead_tree': (dead_tree, 3.95, 1.65), **{f'conifers/{k}': nadelbaum(k) for k in NADEL}, 'conifers/creeping_mountain_pine': (creeping_mountain_pine, .784, 1.44)}
