"""Blockhausteile: Rundholzwaende, Natursteinsockel, Fenster, Tueren, Gauben, Kaminfeuer und Moebel."""
from bau import *
from cozykit import _n
HOLZ = ('Wood', 'Holz2', 'Wood', 'Wood'); STEIN = ('Stone', 'Fels', 'StoneDark', 'Stone', 'FelsWarm')
def stamm(m, a, b, r, f, ende='Putz_Hirnholz'):
    """Rundholz mit hellen Hirnflaechen"""
    D = sub(b, a); L = math.sqrt(dot(D, D)); A = norm(D); m.lathe(f, [(0, 0), (r-.03, 0), (r, .035), (r, L-.035), (r-.03, L), (0, L)], a, A, 12, 45)
    if m.lod == 0 and ende: [m.lathe(ende, [(0, -.009), (r*.70, -.009), (r*.70, .02), (0, .02)], p, d, 12, 40) for p, d in ((a, A), (b, mul(A, -1)))]
def luecken(oeff, y):
    """gesperrte Bereiche in Hoehe y; Oeffnung = (u0,u1,v0,v1) oder ('o',u,v,r)"""
    out = []
    for o in oeff:
        if o[0] == 'o':
            if abs(y-o[2]) < o[3]+.10: q = math.sqrt(max(0, (o[3]+.12)**2-max(0, abs(y-o[2])-.12)**2)); out.append((o[1]-q, o[1]+q))
        elif o[2]-.12 < y < o[3]+.12: out.append((o[0], o[1]))
    return sorted(out)
def blockwand(m, O, U, L, y0, y1, versatz=0, oeff=(), r=.19, t=.35, ueber=(.34, .34), weite=None, seed=1):
    """liegende Rundhoelzer mit heller Fuge; weite(y) -> (u0,u1) fuer Giebel"""
    z = random.Random(seed); y = y0+(0 if versatz else .17); i = 0; V = Y; W = cross(U, Y); P = lambda u, h: add((O[0], h, O[2]), mul(U, u))
    while y < y1:
        a, b = weite(y) if weite else (-ueber[0], L+ueber[1])
        if b-a < .5: break
        e = [a]
        for p, q in luecken(oeff, y): e += [p, q]
        e.append(b)
        for p, q in zip(e[::2], e[1::2]):
            if q-p > .12: stamm(m, P(p, y), P(q, y), r*z.uniform(.96, 1.03), HOLZ[z.randrange(4)])
        y += t; i += 1
    if weite: return
    k = sorted({0, L, *[x for o in oeff for x in o[:2]]})
    for a, b in zip(k, k[1:]):                                     # Fugenkern zwischen den Hoelzern
        h = [y0-.05]+[v for o in oeff if o[0] <= a+.01 and o[1] >= b-.01 for v in o[2:4]]+[y1-.05]
        for c, d in zip(h[::2], h[1::2]):
            if d-c > .06: m.box('Putz', P((a+b)/2, (c+d)/2), (b-a-.05, d-c, .13), .008, U=U, V=Y, W=W, seg=1, cs=1)
def rahmen(m, O, U, W, u0, u1, v0, v1, f='Holz2', d=.47, b=.15, unten=True):
    P = lambda u, v, w=0: add((O[0], v, O[2]), add(mul(U, u), mul(W, w)))
    for u in (u0+b/2-.05, u1-b/2+.05): m.box(f, P(u, (v0+v1)/2+.01), (b, v1-v0+.06, d), .03, U=U, V=Y, W=W, seg=2)
    m.box(f, P((u0+u1)/2, v1+.03), (u1-u0+.32, .18, d+.05), .035, U=U, V=Y, W=W, seg=2)
    if unten: m.box(f, P((u0+u1)/2, v0-.01), (u1-u0+.28, .13, d+.12), .03, U=U, V=Y, W=W, seg=2)
def fenster(m, O, U, W, u, v0=3.74, w=1.25, h=1.12, laden='Tank', kasten=False, vorhang='Accent'):
    P = lambda a, v, q=0: add((O[0], v, O[2]), add(mul(U, u+a), mul(W, q))); K = dict(U=U, V=Y, W=W); rahmen(m, O, U, W, u-w/2, u+w/2, v0, v0+h)
    m.box('Lamp_Fenster', P(0, v0+h/2, 0), (w-.16, h-.02, .035), .006, seg=1, cs=1, **K)
    m.box('Cream', P(0, v0+h/2), (.065, h, .10), .015, seg=1, **K); m.box('Cream', P(0, v0+h*.55), (w-.12, .065, .09), .015, seg=1, **K)
    for s in (-1, 1):
        c = s*(w/2+.34)
        if laden:
            m.box(laden, P(c, v0+h/2, .235), (.50, h+.06, .07), .025, **K)
            for y in (.2, .8): m.box('Cream', P(c, v0+h*y, .275), (.46, .085, .035), .012, seg=1, **K)
        if vorhang and m.lod < 2:
            n = 9; hv = ((v0+h+.08, 0), (v0+h*.5, 1), (v0+.075, 2)); m.loft(vorhang+'_Stoff', [[P(s*(w/2+.02-(.40-.10*j)*q), y, -.305-.035*math.cos(q*6*math.pi)-.03*k) for k, y, j in [(0, *a) for a in hv]+[(1, *a) for a in hv[::-1]]] for q in (i/n for i in range(n+1))], 50)
    if vorhang: m.tube('Brass', [P(-w/2-.22, v0+h+.10, -.32), P(w/2+.22, v0+h+.10, -.32)], .022, 8); [m.ball('Brass', P(s*(w/2+.23), v0+h+.10, -.32), .045, 8, 6) for s in (-1, 1)]; [m.tube('Brass', [P(s*(w/2+.12), v0+h+.10, -.16), P(s*(w/2+.12), v0+h+.10, -.325)], .016, 6) for s in (-1, 1)]
    if kasten:
        m.box('Accent', P(0, v0-.22, .36), (w+.05, .24, .26), .04, **K); z = random.Random(int(u*10))
        for i in range(7): m.ball(('Moos', 'Meadow')[i % 2], P(-w/2+.10+i*(w-.2)/6, v0-.08+z.uniform(-.02, .03), .36+z.uniform(-.04, .04)), (.12, .11, .11), 9, 6); (m.ball(('Mustard', 'Cream', 'Violet')[i % 3], P(-w/2+.10+i*(w-.2)/6, v0+.04, .40), .05, 8, 5) if m.lod < 2 else None)
def rundfenster(m, O, U, W, u, v, r):
    K = dict(O=(O[0], 0, O[2]), U=U, V=Y, W=W); m.extr('Holz2', circle(u, v, r+.16, 36), -.26, .26, holes=[circle(u, v, r-.01, 32)], bevel=.04, seg=2, **K); m.extr('Lamp_Fenster', circle(u, v, r+.03, 30), -.03, .03, bevel=.008, seg=1, **K)
    for q in (rect(u-r-.02, v-.04, u+r+.02, v+.04), rect(u-.04, v-r-.02, u+.04, v+r+.02)): d = .085 if q[1][0]-q[0][0] > .3 else .075; m.extr('Cream', q, -d, d, bevel=.015, seg=1, **K)
def blatt(m, k, eltern, at, b, h, rot, f='Tank', s=1):
    """Tuerfluegel: Knoten = Bandachse, Blatt laeuft in +X*s"""
    c = m.cur; m.node(k, eltern, at, rot=rot); n = 4
    for i in range(n): m.box(f, (s*(.02+(i+.5)*(b-.03)/n), h/2, 0), ((b-.03)/n-.012, h-.03-.0*(i % 2), .085), .018, seg=1)
    for y in (.22, .5, .82): m.box('Holz2', (s*b/2, h*y, 0), (b-.07, .13, .135), .02, seg=1)
    for q in (-1, 1): m.ball('Brass', (s*(b-.14), h*.46, q*.10), .05, 10, 7); [m.box('Trim', (s*.16, h*y, q*.072), (.30, .055, .02), .006, seg=1) for y in (.22, .82)]
    m.tube('Brass', [(s*(b-.14), h*.46, -.10), (s*(b-.14), h*.46, .10)], .018, 7); m.tube('Trim', [(0, h*.12, 0), (0, h*.90, 0)], .035, 8); m.use(c)
def steinreihe(m, O, U, W, u0, u1, y0, y1, vor, z, d=.5, b=1.15):
    """eine Lage grosser runder Bruchsteine"""
    n = max(1, round((u1-u0)/(b*(1, 1.5, 3)[m.lod]))); e = [u0]+[u0+(u1-u0)*(i+z.uniform(-.17, .17))/n for i in range(1, n)]+[u1]
    for a, c in zip(e, e[1:]):
        if c-a > .08: m.box(STEIN[z.randrange(5)], add((O[0], (y0+y1)/2, O[2]), add(mul(U, (a+c)/2), mul(W, vor-d/2+z.uniform(0, .05)))), (c-a-.025, y1-y0-.02, d), min(.13, (y1-y0)*.26, (c-a)*.26), U=U, V=Y, W=W, seg=1, cs=2)
def gaube(m, s, z, roof, f1='Mustard', f2='DachSenf'):
    """Dachgaube; roof(x) = Hoehe der Dachmitte. Alle Kanten enden genau in der Dachflaeche."""
    x0 = 4.75; inv = lambda y: (roof(0)-y)/(roof(0)-roof(1)); ring_ = lambda P, x: [(s*x, y, z+q) for q, y in P]; hinten = lambda P: [(s*min(inv(y), x0-.03), y, z+q) for q, y in P]
    P = [(-.80, roof(x0)-.06), (.80, roof(x0)-.06), (.80, 7.75), (0, 8.42), (-.80, 7.75)]; m.loft('Putz', [ring_(P, x0), hinten(P)], 10)
    for q in (-1, 1):
        S = [(q*1.08, 7.54), (0, 8.445), (0, 8.60), (q*1.12, 7.68)]; S = S if q > 0 else S[::-1]; m.loft(f1+'_Schindelfeld', [ring_(S, x0+.30), hinten(S)], 10); strebe(m, (s*(x0+.31), 7.60, z+q*1.10), (s*(x0+.31), 8.53, z), .20, .10, 'Cream', X)
        strebe(m, (s*(x0+.01), roof(x0)-.05, z+q*.76), (s*(x0+.01), 7.76, z+q*.76), .13, .13, 'Holz2', X)
    K = (s*x0, 0, z); W = (s, 0, 0); m.extr('Holz2', circle(0, 7.42, .50, 28), -.05, .12, K, Z, Y, W, [circle(0, 7.42, .37, 24)], .03, 2); m.extr('Lamp_Fenster', circle(0, 7.42, .40, 22), -.05, .05, K, Z, Y, W, bevel=.008, seg=1)
    for q in (rect(-.38, 7.395, .38, 7.445), rect(-.025, 7.04, .025, 7.80)): m.extr('Cream', q, 0, .08+.01*(q[1][0] > .1), K, Z, Y, W, bevel=.01, seg=1)
    schnee(m, (s*(x0-.5), 8.57, z), (.55, .30), .16, int(abs(z)*7)+int(s), X, Y)
def feuer(m, k, eltern, at, s=1.):
    """Scheite und lodernde Flammen; {k}_Flamme_0..4 bewegen sich im Clip Leben"""
    c = m.cur; m.node(k, eltern, at)
    for i, (a, y) in enumerate(((.3, .10), (-.35, .11), (.05, .23), (1.4, .10))): d = (math.cos(a), 0, math.sin(a)); stamm(m, add(mul(d, -.36*s), (0, y*s, 0)), add(mul(d, .36*s), (0, y*s, 0)), .075*s, 'WoodDark', None)
    m.ball('Lava', (0, .07*s, 0), (.34*s, .07*s, .22*s), 12, 6)
    for i, (x, z, h, r) in enumerate(((0, 0, .72, .17), (-.20, .05, .50, .12), (.21, .03, .54, .13), (-.09, -.09, .40, .10), (.11, -.09, .36, .09))):
        q = f'{k}_Flamme_{i}'; m.node(q, k, (x*s, .05*s, z*s)); m.lathe('Lava' if i % 2 == 0 else 'LavaHell', [(0, 0), (r*.7*s, .03*s), (r*s, .16*s), (r*.62*s, .55*h*s), (0, h*s)], (0, 0, 0), Y, 12, 70)
        if i == 0: m.lathe('LavaHell', [(0, .02*s), (r*.6*s, .05*s), (r*.62*s, .15*s), (0, .42*s)], (0, 0, -r*.55*s), Y, 10, 70)
        zyklus(m, q, 'scale', lambda t, i=i: (1+.10*math.sin(6.283*t+i), 1+.24*math.sin(6.283*t+1.7*i), 1+.10*math.cos(6.283*t+i)), 12+2*(i % 3), .2*i, 6); m.use(k)
    m.use(c)
def suppentopf(m, k, eltern, at):
    """Emailletopf mit koechelnder Gemuesesuppe. Bewegt im Clip Leben: {k}_Spiegel samt Einlage, {k}_Blase_0..6, {k}_Loeffel."""
    c = m.cur; m.node(k, eltern, at); r = .172
    m.lathe('Accent_Email', [(0, 0), (.150, 0), (.178, .012), (.190, .045), (.190, .205), (.186, .212), (.183, .212), (.180, .205), (.180, .024), (0, .022)], (0, 0, 0), Y, 34, 40)
    m.lathe('Cream_Email', [(0, .030), (r+.002, .030), (r+.002, .209), (r-.004, .209), (r-.004, .036), (0, .036)], (0, 0, 0), Y, 34, 40)
    ring(m, 'Cream_Email', (0, .206, 0), Y, r-.002, .197, .014, 34)
    for s in (-1, 1): m.tube('Trim', [(s*.180, .160, -.045), (s*.232, .160, -.045), (s*.232, .160, .045), (s*.180, .160, .045)], .012, 8, .022)
    q = k+'_Spiegel'; m.node(q, k, (0, .158, 0)); R = [(r-.001, -.020), (r-.001, 0), (.135, .004), (.090, .001), (.045, .005), (.0006, .004)]; N = _n(30, 12)
    m.loft(lambda i, j: 'SuppeHell' if i == 1 and math.sin(4*2*math.pi*j/N+1) > -.35 else 'Suppe', [[(a*math.cos(2*math.pi*j/N), y+(.0025*math.sin(5*2*math.pi*j/N+a*40) if 0 < i else 0), a*math.sin(2*math.pi*j/N)) for j in range(N)] for i, (a, y) in enumerate(R)], 70)
    pendelt(m, q, Y, .55, 1)                                                     # Einlage zieht langsam hin und her
    if m.lod < 2:
        for i, (a, d) in enumerate(((.3, .105), (1.5, .060), (2.6, .118), (3.7, .075), (4.7, .122), (5.6, .050))):   # Moehrenscheiben, Kartoffeln, Kraeuter
            e = f'{k}_Einlage_{i}'; p = (d*math.cos(a), .006, d*math.sin(a)); m.node(e, q, p)
            if i % 3 == 0: m.lathe('Orange', [(0, -.006), (.022, -.006), (.024, 0), (.021, .007), (0, .008)], (0, 0, 0), norm((.18, 1, .10*(i-2))), 14, 40)
            elif i % 3 == 1: m.box('Cream', (0, 0, 0), (.034, .022, .029), .008, U=norm((1, .1, .3*i)), V=Y, W=norm((-.3*i, 0, 1)))
            else: m.ball('Meadow', (0, .003, 0), (.016, .004, .009), 9, 5); m.ball('Meadow', (.018, .003, .010), (.011, .004, .007), 8, 5)
            zyklus(m, e, 'translation', lambda t, p=p: (p[0], p[1]+.0045*math.sin(6.283*t), p[2]), 7+i % 3, .17*i, 6)
    m.use(k)
    for i, (x, z, g) in enumerate(((.02, .035, .027), (-.075, -.030, .021), (.085, -.055, .023), (-.035, .100, .018), (.055, .105, .020), (-.115, .050, .016), (.005, -.105, .024))):
        if i > 6-2*m.lod: break
        b = f'{k}_Blase_{i}'; m.node(b, k, (x, .160, z)); m.ball('SuppeHell', (0, 0, 0), (g, g*.80, g), 12, 7)        # waechst, zittert, platzt
        zyklus(m, b, 'scale', lambda t: (.001,)*3 if t < .06 or t > .74 else (lambda e: (e, e*(1 if t < .62 else 1.18), e))(min(1, (t-.06)/.42)**.6), 7+(i*3) % 5, .23*i, 12)
    n = k+'_Loeffel'; m.node(n, k, (.120, .214, -.118)); D = norm((.44, .74, -.42)); m.tube('Wood', [mul(D, -.10), mul(D, .20)], .0105, 9); m.ball('Holz2', mul(D, .20), .014, 9, 6); pendelt(m, n, norm((.7, 0, .7)), .028, 9)      # lehnt am Rand, zittert im Koecheln
    m.use(c)
def tisch(m, x, z, y, r=.62, h=.76):
    m.lathe('Wood', [(0, h-.07), (r-.03, h-.07), (r, h-.05), (r, h-.02), (r-.02, h), (0, h)], (x, y, z), Y, 30); m.lathe('Holz2', [(0, 0), (.30, 0), (.30, .05), (.10, .10), (.08, .40), (.12, h-.10), (.24, h-.06), (0, h-.06)], (x, y, z), Y, 18)
def hocker(m, x, z, y, f='Accent', h=.46):
    m.lathe(f+'_Stoff', [(0, h-.06), (.20, h-.06), (.21, h-.02), (.17, h+.03), (0, h+.035)], (x, y, z), Y, 20, 60)
    for i in range(3): a = 2.094*i+.4; m.tube('Holz2', [(x+.13*math.cos(a), y+h-.04, z+.13*math.sin(a)), (x+.19*math.cos(a), y, z+.19*math.sin(a))], .028, 8)
def becher(m, x, y, z, f='Cream', s=1.):
    m.lathe(f, [(0, 0), (.045*s, 0), (.052*s, .10*s), (.044*s, .10*s), (.040*s, .03*s), (0, .03*s)], (x, y, z), Y, 14, 45); m.lathe('WoodDark', [(0, .02*s), (.043*s, .03*s), (.045*s, .075*s), (0, .076*s)], (x, y, z), Y, 12); m.tube(f, [(x+.045*s, y+.08*s, z), (x+.085*s, y+.075*s, z), (x+.08*s, y+.03*s, z), (x+.043*s, y+.025*s, z)], .009*s, 7, .02*s)
def sessel(m, x, z, y, a, f='Accent', kissen='Mustard'):
    """Ohrensessel, blickt in Richtung a"""
    f, kissen = f+'_Stoff', kissen+'_Stoff'
    W = (math.sin(a), 0, math.cos(a)); U = cross(Y, W); P = lambda u, v, w: add((x, y+v, z), add(mul(U, u), mul(W, w))); K = dict(U=U, V=Y, W=W)
    m.box(f, P(0, .28, 0), (.80, .26, .76), .07, seg=3, **K); m.box(f, P(0, .44, .05), (.56, .16, .62), .06, seg=3, **K); m.box(f, P(0, .74, -.32), (.76, .82, .20), .09, seg=3, **K); m.box(kissen, P(.03, .66, -.16), (.38, .34, .14), .06, seg=3, **K)
    for s in (-1, 1): m.box(f, P(s*.36, .47, .03), (.17, .34, .70), .07, seg=3, **K); [m.tube('WoodDark', [P(s*.30, .17, q), P(s*.32, 0, q*1.05)], .035, 8) for q in (-.28, .30)]
def regal(m, O, U, W, b, h, y, seed=1):
    """offenes Buecherregal an der Wand, O = linke hintere Ecke am Boden"""
    P = lambda u, v, w: add((O[0], y+v, O[2]), add(mul(U, u), mul(W, w))); K = dict(U=U, V=Y, W=W); z = random.Random(seed); d = .32
    m.box('WoodDark', P(b/2, h/2, .02), (b-.04, h-.12, .05), .01, seg=1, **K); n = 4
    for u in (.035, b-.035): m.box('Holz2', P(u, h/2, d/2), (.07, h, d), .02, seg=1, **K)
    for i in range(n+1): m.box('Holz2', P(b/2, .05+(h-.09)*i/n, d/2-.005), (b-.10, .055, d-.03), .012, seg=1, **K)
    for i in range(n):
        u = .11; v = .075+(h-.09)*i/n
        while u < b-.22:
            w = z.uniform(.05, .085)*(1, 2, 4)[m.lod]; q = z.uniform(.24, .33)*(h/2.0); f = ('Accent', 'Tank', 'Mustard', 'Cream', 'Violet', 'TankDeep', 'Leather')[z.randrange(7)]
            if u+w > b-.10: break
            if z.random() < .10: m.ball(('Brass', 'Tank')[i % 2], P(u+.09, v+.085, .17), (.075, .09, .075), 12, 8); u += .20; continue
            m.box(f, P(u+w/2, v+q/2, .165+z.uniform(-.01, .02)), (w-.006, q, .21), .008, seg=1, cs=1, **K); u += w
def bett(m, x, z, y, decke, l=2.05, b=1.08):
    """Kopfteil bei +Z"""
    decke += '_Stoff'
    for q, h in ((z+l/2, 1.02), (z-l/2, .62)):
        m.box('Holz2', (x, y+h*.55, q), (b-.10, h*.62, .07), .02, seg=1); m.box('Wood', (x, y+h*.90, q), (b+.06, .13, .13), .04)
        for s in (-1, 1): m.tube('Wood', [(x+s*b/2, y, q), (x+s*b/2, y+h, q)], .062, 12); m.ball('Accent', (x+s*b/2, y+h+.03, q), .078, 12, 8)
    for s in (-1, 1): m.box('Wood', (x+s*(b/2-.02), y+.30, z), (.07, .20, l-.05), .02, seg=1)
    m.box('Cream_Stoff', (x, y+.42, z), (b-.12, .24, l-.12), .07, seg=3); m.box(decke, (x, y+.485, z-.30), (b+.03, .25, l-.74), .08, seg=3); m.box('Cream_Stoff', (x, y+.50, z+.40), (b+.035, .245, .18), .07, seg=3); m.box('Fleece', (x, y+.62, z+.76), (.66, .18, .36), .085, seg=4)
    for i in range(3): m.box('Cream_Stoff' if i == 1 else 'Mustard_Stoff', (x, y+.606, z-.72+i*.22), (b-.12, .018, .09), .006, seg=1)
def holzstapel(m, x, y, z, n, reihen, l=.42, r=.095, achse=Z, seed=3):
    q = random.Random(seed); U = X if achse == Z else Z
    for j in range(reihen):
        for i in range(n-j % 2): c = add((x, y+r+j*r*1.74, z), mul(U, (i-(n-1-j % 2)/2)*2*r*.99)); e = q.uniform(-.03, .03); stamm(m, add(c, mul(achse, -l/2+e)), add(c, mul(achse, l/2+e)), r, ('Wood', 'Holz2', 'WoodDark')[q.randrange(3)])
