"""Sechs Blockhaeuser, Scheune und Schuppen. python -B haeuser.py [name ...] [--lod N]"""
from dorfkit import *
from cozykit import _n
# ---------- Einrichtung mit Kollision
def m_bett(m, x, z, decke): bett(m, x, z, F-.005, decke, 1.95, .98); m.K('Bett', x-.58, x+.58, F, F+.95, z-1.05, z+1.05); m.anker(f'Anker_Bett_{sum(k.startswith("Anker_Bett") for k in m.nodes)}', (x, F+.62, z), zweck='schlafen')
def m_tisch(m, x, z, r=.52): tisch(m, x, z, F-.005, r); m.Z('Tisch', x, z, r, F, F+.8); becher(m, x+.18, F+.753, z-.10, 'Tank', 1.1) if m.lod < 2 else None; m.lathe('Cream', [(0, 0), (.09, 0), (.19, .05), (.18, .06), (.08, .02), (0, .02)], (x-.12, F+.752, z+.08), Y, 18, 60) if m.lod < 2 else None; [m.ball('Wood', (x-.12+a, F+.80, z+.08+b), (.075, .045, .05), 9, 5) for a, b in ((-.05, .03), (.05, -.03))] if m.lod < 2 else None
def m_hocker(m, x, z, f='Accent'): hocker(m, x, z, F-.005, f); m.Z('Hocker', x, z, .22, F, F+.5)
def m_sessel(m, x, z, a, f='Accent', k='Mustard'): sessel(m, x, z, F-.005, a, f, k); m.Z('Sessel', x, z, .50, F, F+1.1)
def regal(m, O, U, W, b, h, y, seed=1):
    """wie haus.regal, Rueckwand 2 cm eingerueckt (dort lagen Rueckwand und Seiten fast in einer Ebene)"""
    P = lambda u, v, w: add((O[0], y+v, O[2]), add(mul(U, u), mul(W, w))); K = dict(U=U, V=Y, W=W); z = random.Random(seed); d = .32
    m.box('WoodDark', P(b/2, h/2, .045), (b-.04, h-.12, .05), .01, seg=1, **K); n = 4
    for u in (.035, b-.035): m.box('Holz2', P(u, h/2, d/2), (.07, h, d), .02, seg=1, **K)
    for i in range(n+1): m.box('Holz2', P(b/2, .05+(h-.09)*i/n, d/2-.005), (b-.10, .055, d-.03), .012, seg=1, **K)
    for i in range(n):
        u = .11; v = .075+(h-.09)*i/n
        while u < b-.22:
            w = z.uniform(.05, .085)*(1, 2, 4)[m.lod]; q = z.uniform(.24, .33)*(h/2.0); f = ('Accent', 'Tank', 'Mustard', 'Cream', 'Violet', 'TankDeep', 'Leather')[z.randrange(7)]
            if u+w > b-.10: break
            if z.random() < .10: m.ball(('Brass', 'Tank')[i % 2], P(u+.09, v+.085, .17), (.075, .09, .075), 12, 8); u += .20; continue
            m.box(f, P(u+w/2, v+q/2, .165+z.uniform(-.01, .02)), (w-.006, q, .21), .008, seg=1, cs=1, **K); u += w
def m_regal(m, B, T, w, u, b=1.2, h=1.9, seed=1):
    O, U, W, L = rahmenlage(B, T, w); I = mul(W, -1); p = add(add(O, mul(U, L/2+u-b/2)), mul(I, .165)); regal(m, p, U, I, b, h, F-.01, seed); q = add(add(p, mul(U, b)), mul(I, .34)); m.K('Regal', p[0], q[0], F, F+h, p[2], q[2])
def m_kueche(m, B, T, w, u, b=1.7, f='Tank'):
    """Unterschrank mit Schuessel, Kruegen und Wandbord"""
    O, U, W, L = rahmenlage(B, T, w); P = lambda a, y, q: add((O[0], F+y, O[2]), add(mul(U, L/2+u+a), mul(W, -q))); K = dict(U=U, V=Y, W=W); bx = lambda f, a0, a1, y0, y1, q0, q1, r=.02, **k: m.box(f, P((a0+a1)/2, (y0+y1)/2, (q0+q1)/2), (a1-a0, y1-y0, q1-q0), r, **K, **k)
    bx('WoodDark', -b/2+.04, b/2-.04, -.01, .12, .22, .68, .01, seg=1); bx(f, -b/2, b/2, .10, .84, .20, .74, .03); bx('Wood', -b/2-.03, b/2+.03, .83, .91, .19, .78, .022); n = round(b/.55)
    for i in range(n): a = -b/2+b*(i+.5)/n; bx('Cream', a-b/n*.43, a+b/n*.43, .17, .78, .72, .765, .02, seg=1); m.ball('Brass', P(a+b/n*.3, .52, .775), .028, 8, 5)
    if m.lod < 2:
        m.lathe('Copper', [(0, 0), (.13, 0), (.15, .03), (.15, .20), (.135, .20), (.13, .05), (0, .05)], P(-b*.28, .908, .46), Y, 20, 40); [m.lathe(c, [(0, 0), (.065, 0), (.07, .03), (.07, .16-.02*i), (0, .16-.02*i)], P(b*.12+.17*i, .908, .40), Y, 14) for i, c in enumerate(('Mustard', 'Cream', 'Accent'))]
        bx('Holz2', -b*.42, b*.42, 1.52, 1.575, .18, .44, .012, seg=1); [bx('Holz2', e*b*.32-.025, e*b*.32+.025, 1.36, 1.53, .17, .36, .008, seg=1) for e in (-1, 1)]; [becher(m, *P(-b*.30+b*.15*i, 1.573, .31), ('Cream', 'Tank', 'Mustard', 'Violet', 'Accent')[i], 1.2) for i in range(5)]
    a, c = P(-b/2, 0, .23), P(b/2, 0, .80); m.K('Kueche', a[0], c[0], F, F+1.0, a[2], c[2])
def teppich(m, x, z, r, a='Tank', b='Cream', c='Accent'): [m.lathe(f+'_Stoff', [(0, h-.03), (q, h-.03), (q, h-.003), (q-.01, h), (0, h)], (x, F, z), Y, 32, 40) for q, h, f in ((r, .010, a), (r*.84, .016, b), (r*.5, .022, c))]
def m_fass(m, x, z, y=F, r=.28, h=.74, f='Wood', deckel=True): fass(m, x, y-.01, z, r, h, f); m.lathe('Holz2', [(0, h-.06), (r*.76, h-.06), (r*.76, h-.02), (0, h-.02)], (x, y-.01, z), Y, 18) if deckel else None; m.Z('Fass', x, z, r, y, y+h); haube(m, 'Fass', (x, y+h-.04, z), r*.80, .13, int(abs(x)*9)) if m.f and aussen[0] else None
aussen = [False]
def m_kiste(m, x, z, y=F, s=.55, d=.2, f='Wood'): kiste(m, x, y-.01, z, s, d, f); m.K('Kiste', x-s*.62, x+s*.62, y, y+s, z-s*.62, z+s*.62); haube(m, 'Kiste', (x, y+s-.03, z), s*.44, .13, int(abs(z)*9)) if aussen[0] else None
def lampe(m, i, at, s=.62, licht=True, phase=0.): laterne(m, f'Laterne_{i}', R0, at, s, phase, X, .10); m.anker(f'Licht_Laterne_{i}', add(at, (0, -.42*s, 0)), licht='laterne', farbe=[1., .78, .45], reichweite_m=5.) if licht else None
def innenlicht(m, at): at = (at[0], at[1]+.155, at[2]); laterne(m, 'Lampe_innen', R0, at, .62, .4, X, .45); m.anker('Licht_innen', add(at, (0, -.55, 0)), licht='raum', farbe=[1., .80, .50], reichweite_m=6.)
def stapel(m, x, z, n, r, y=F, l=.42, achse=Z, rad=.095, seed=3):
    holzstapel(m, x, y-.01, z, n, r, l, rad, achse, seed); w = n*rad; h = rad*2+(r-1)*rad*1.74; a = (w, l/2) if achse == Z else (l/2, w); m.K('Holz', x-a[0], x+a[0], y, y+h, z-a[1]-.03, z+a[1]+.03); haube(m, 'Holz', (x, y+h-.05, z), (w*.92, l*.48), .13, seed, X if achse == Z else Z)
def geweih(m, o, s=1.):
    m.extr('Holz2', circle(0, 0, .17*s, 18), -.03, .06, o, X, Y, (0, 0, -1), bevel=.02, seg=1)
    for e in (-1, 1): p = lambda x, y, z=0: add(o, (e*x*s, y*s, -.08-z)); m.tube('Cream', [p(.03, 0), p(.16, .12, .05), p(.33, .20, .04), p(.42, .42, 0)], .024*s, 7, .05*s); [m.tube('Cream', [p(*a), p(*b)], .019*s, 6) for a, b in (((.18, .13, .05), (.17, .34, .09)), ((.31, .20, .04), (.29, .42, .06)))]
def schild(m, o, W, b=1.0, h=.42, f='Cream', rand='Wood'): U = cross(Y, W); U = mul(U, -1) if dot(cross(U, Y), W) < 0 else U; m.extr(rand, rect(-b/2, -h/2, b/2, h/2, h*.28, 5), -.05, .04, o, U, Y, W, bevel=.025, seg=2); m.extr(f, rect(-b/2+.07, -h/2+.07, b/2-.07, h/2-.07, h*.2, 5), 0, .055, o, U, Y, W, bevel=.008, seg=1); return U
def brezel(m, o, U, W, s=.17):
    P = [(math.cos(a), math.sin(a)) for a in (math.pi*(1.30-1.60*i/14) for i in range(15))]
    m.tube('Holz2', [add(o, add(mul(U, x*s), add(mul(Y, y*s), mul(W, .02)))) for x, y in P], .036, 8); [m.tube('Holz2', [add(o, add(mul(U, e*x*s), add(mul(Y, y*s), mul(W, q)))) for x, y, q in ((.80, -.55, .02), (.15, -.42, .05+.03*e), (-.48, .10, .05), (-.60, .72, .02))], .034, 8) for e in (-1, 1)]
def gaubchen(m, s, z, P, x0, b=.62, h=.72, f1='Tank', f2='DachTeal'):
    """kleine Dachgaube auf einem Dachzug P; alle Flaechen enden im Dach"""
    ro = lambda x: hoehe(P, s*abs(x))+.02; yb = ro(x0); x_ = lambda y: min(abs(linie(P, y-.02)), x0-.03); ring_ = lambda Q, x: [(s*x, y, z+q) for q, y in Q]; hin = lambda Q: [(s*x_(y), y, z+q) for q, y in Q]; yk = yb+h; yg = yk+b*.85
    G = [(-b, yb-.06), (b, yb-.06), (b, yk), (0, yg), (-b, yk)]; m.loft('Putz', [ring_(G, x0), hin(G)], 10); V_ = (s, 0, 0)
    for q in (-1, 1):
        S = [(q*(b+.24), yk-.18), (0, yg+.02), (0, yg+.16), (q*(b+.28), yk-.05)]; S = S if q > 0 else S[::-1]; m.loft(f1+'_Schindelfeld', [ring_(S, x0+.24), hin(S)], 10); strebe(m, (s*(x0+.25), yk-.11, z+q*(b+.26)), (s*(x0+.25), yg+.09, z), .17, .09, 'Cream', X); strebe(m, (s*(x0+.01), yb-.05, z+q*(b-.04)), (s*(x0+.01), yk, z+q*(b-.04)), .11, .11, 'Holz2', X)
        a, c = (s*(x0+.22), yk-.05, z+q*(b+.28)), (s*(x0+.22), yg+.16, z); V2 = norm(sub(c, a)); N = norm(cross(V2, X)); N = N if N[1] > 0 else mul(N, -1); xh = x_(yk), x_(yg); schneefeld(m, 'Gaube', add(a, mul(N, -.02)), mul(V_, -1), V2, N, [(0, 0), (x0+.22-xh[0], 0), (x0+.22-xh[1], math.dist(a, c)), (0, math.dist(a, c))], .17, int(z*10)+q+s*3, .15, .03)
    K = dict(O=(s*x0, 0, z), U=Z, V=Y, W=V_); yc = yb+h*.62; r = b*.52; m.extr('Holz2', circle(0, yc, r+.10, 24), -.05, .11, holes=[circle(0, yc, r-.01, 20)], bevel=.025, seg=2, **K); m.extr('Lamp_Fenster', circle(0, yc, r+.02, 20), -.04, .04, bevel=.006, seg=1, **K); [m.extr('Cream', q, 0, d, bevel=.01, seg=1, **K) for q, d in ((rect(-r, yc-.025, r, yc+.025), .085), (rect(-.025, yc-r, .025, yc+r), .075))]
    zapfen_reihe(m, (s*(x0+.25), yk-.26, z-b-.2), (s*(x0+.25), yk-.26, z-b-.05), 6, .2, int(z*5)+3); m.masse['gauben'] = m.masse.get('gauben', 0)+1
# ---------- Haeuser
def huette_foerster(lod):
    """giebelstaendige Forsthuette mit tiefem Vordach"""
    m = Dorf(lod); B, T, hw, p = 5.0, 5.2, 2.90, .95; V = 1.9; zv = -T/2-V; L, R = zug(B, hw, p, s=-1), zug(B, hw, p)
    sockel(m, -B/2, B/2, -T/2, T/2, seiten='hlr'); deck(m, -B/2, B/2, zv, -T/2); m.K('Boden', -B/2-.2, B/2+.2, -.95, F, -T/2, T/2+.2); boden(m, B, T, hw)
    koerper(m, B, T, hw, dict(v=[(-.95, 1.35, F, 2.4), (1.25, 1.0, F+.92, F+1.92)], l=[(.55, 1.0, F+.92, F+1.92)], h=[(-.2, 1.0, F+.92, F+1.92)], r=[(0, 1.24, F, F+1.2)]), tuer=dict(v=[(-.95, 1.35, F, 2.4)]), seed=1)
    tuer(m, 'Haustuer', B, T, 'v', -.95); fen(m, B, T, 'v', 1.25, kasten=True, seed=2); fen(m, B, T, 'l', .55, seed=3); fen(m, B, T, 'h', -.2, seed=4)
    for z, W, s in ((-T/2, (0, 0, -1), 1), (T/2, Z, 2)): giebel(m, L, R, z, W, B, hw+.12, (0, hw+1.18, .42), 8+s)
    zb = zv+.18; binder(m, zb, L, R, hw, B); [wuerfel(m, 'Wood', (s*B/2-.13, hw-.05, zb), (s*B/2+.13, hw+.13, -T/2-.3), .03) for s in (-1, 1)]
    for s in (-1, 1): pfeiler(m, s*(B/2-.02), zb, hw-.12, bug=((-s, 0), (0, 1))); pfeiler(m, s*1.02-.0, zb, hw-.12, bug=((s, 0),)) if s > 0 else None; gelaender(m, (s*(B/2-.02), zb+.14), (s*(B/2-.02), -T/2-.42))
    pfeiler(m, -1.95, zb, hw-.12, d=.16); gelaender(m, (1.16, zb), (B/2-.16, zb)); stufen(m, -.45, zv-.05, 1.9)
    dach(m, 'Dach', [L, R], zv-.25, T/2+.62, 'Paint', 'DachRot', seed=3); esse(m, B, T, 'r', 0, 6.35)
    m_bett(m, -1.72, 1.18, 'Orange'); m_tisch(m, 1.45, -1.62, .46); m_hocker(m, .72, -1.72, 'Tank'); m_kueche(m, B, T, 'h', 1.35, 1.5); teppich(m, .15, .1, .72); innenlicht(m, (0, hw-.18, -.2)); m.ziele['Bett'] = (-.75, 0, 1.0)
    aussen[0] = True; geweih(m, (-.95, 2.72, -T/2-.205), .9); stapel(m, 1.75, -T/2-.48, 6, 4); lampe(m, 0, (-.45, hw-.14, zb), .62); m_fass(m, -2.12, -T/2-.62, r=.25, h=.66)
    schild(m, (0, hw+.92, zb-.10), (0, 0, -1), 1.15, .44); flake(m, (0, hw+.92, zb-.155), X, Y, (0, 0, -1), 1.25, 0) if lod < 2 else None; aussen[0] = False; return m
def backofen(m, x, z, s=1.):
    """gemauerter Aussenofen, Oeffnung nach -X"""
    c = m.cur; sockel_ = random.Random(3); e = lambda U: .012 if U == X else 0; wuerfel(m, 'StoneDark', (x-.69, -.8, z-.69), (x+.69, .77, z+.69), .05, seg=1); [steinreihe(m, O, U, W, -.10+3*e(U), 1.54-3*e(U), -.25+.36*i+e(U), .10+.36*i-e(U), .08, sockel_, .3, .55) for i in range(3) for O, U, W in (((x-.72, 0, z-.72), Z, (-1, 0, 0)), ((x-.72, 0, z+.72), X, Z), ((x-.72, 0, z-.72), X, (0, 0, -1)))]
    m.extr('Fels', rect(x-.88, z-.84, x+.80, z+.84, .12, 4), .80, .93, (0, 0, 0), X, Z, Y, bevel=.035, seg=2); n = 9; K = [(.70, 0), (.70, .26), (.62, .52), (.44, .72), (.20, .82), (0, .84)]; m.lathe('Putz', [(0, 0)]+K, (x+.06, .900, z), Y, 26, 60)
    A = [(.36*math.cos(a), .92+.10+.34*math.sin(a)) for a in (math.pi*i/_n(12, 6) for i in range(_n(12, 6)+1))]; Q = [(.36, .908)]+A+[(-.36, .908)]; m.extr('Paint_Email', [(u*1.36, .892+(v-.908)*1.28) for u, v in Q], .42, .80, (x+.06, 0, z), Z, Y, (-1, 0, 0), bevel=.03, seg=2); m.extr('Dark', Q, .70, .806, (x+.06, 0, z), Z, Y, (-1, 0, 0), bevel=.005, seg=1); m.extr('Glow', [(u*.8, .916+(v-.908)*.62) for u, v in Q], .75, .815, (x+.06, 0, z), Z, Y, (-1, 0, 0), bevel=.004, seg=1)
    m.tube('Trim', [(x+.30, 1.60, z), (x+.30, 2.45, z)], .11, 14); m.lathe('Copper', [(0, .02), (.08, .02), (.23, -.06), (.23, 0), (0, .15)], (x+.30, 2.56, z), Y, 18, 50); [m.tube('Trim', [(x+.30+.08*math.cos(a), 2.42, z+.08*math.sin(a)), (x+.30+.09*math.cos(a), 2.58, z+.09*math.sin(a))], .013, 6) for a in (0, 2.1, 4.2)]
    m.K('Backofen', x-.92, x+.84, -.8, 1.8, z-.86, z+.86); haube(m, 'Ofen', (x+.02, 1.70, z), .40, .15, 4); haube(m, 'Ofenrohr', (x+.30, 2.66, z), .15, .09, 5); m.anker('Licht_Backofen', (x-.95, 1.2, z), licht='feuer', farbe=[1., .55, .22], reichweite_m=3.); m.use(c)
def huette_baecker(lod):
    """breites Traufenhaus mit geschlepptem Verandadach, zwei Gauben und Backofen"""
    m = Dorf(lod); B, T, hw, p = 4.8, 7.0, 2.90, 1.0; V = 1.85; xv = -B/2-V; R = zug(B, hw, p); L = [(xv-.30, 2.36), (-B/2-.35, hw+.32-.35), (0, R[-1][1])]
    sockel(m, -B/2, B/2, -T/2, T/2, seiten='vhr'); deck(m, xv, -B/2-.02, -T/2, T/2, 'x', 'vlh'); m.K('Boden', -B/2, B/2+.2, -.95, F, -T/2-.2, T/2+.2); boden(m, B, T, hw, balken=4)
    koerper(m, B, T, hw, dict(l=[(.0, 1.35, F, 2.32), (-2.15, 1.25, F+.92, F+1.92), (2.15, 1.25, F+.92, F+1.92)], r=[(-1.6, 1.0, F+.92, F+1.92), (1.5, 1.0, F+.92, F+1.92)], h=[(.55, .9, F+.92, F+1.92)], v=[(.3, 1.24, F, F+1.2)]), tuer=dict(l=[(0, 1.35, F, 2.32)]), seed=2)
    tuer(m, 'Haustuer', B, T, 'l', 0, oben=2.32, f='Mustard', seite=-1); [fen(m, B, T, 'l', u, 1.25, laden='Mustard', kasten=True, vorhang='Tank', seed=int(u)+9) for u in (-2.15, 2.15)]; [fen(m, B, T, 'r', u, laden='Mustard', vorhang='Tank', seed=int(u)+13) for u in (-1.6, 1.5)]; fen(m, B, T, 'h', .55, .9, laden='Mustard', vorhang='Tank', seed=17)
    giebel(m, L[1:], R, -T/2, (0, 0, -1), B, hw+.12, None, 21); giebel(m, L[1:], R, T/2, Z, B, hw+.12, (0, hw+1.18, .42), 22); xb = xv+.16
    wuerfel(m, 'Wood', (xb-.12, 2.10, -T/2-.30), (xb+.12, 2.34, T/2+.30), .035)
    for z, bug in ((-3.35, ((0, 1),)), (-1.15, ((0, -1),)), (1.15, ((0, 1),)), (3.35, ((0, -1),))): pfeiler(m, xb, z, 2.12, bug=bug); strebe(m, (xb, 2.30, z), (-B/2-.1, 2.84, z), .14, .13, 'WoodDark', Z)
    for s in (-1, 1): gelaender(m, (xb, s*1.29), (xb, s*3.21)); gelaender(m, (xb+.14, s*3.35), (-B/2-.42, s*3.35))
    stufen(m, xv-.05, 0, 2.0, W=(-1, 0, 0)); dach(m, 'Dach', [L, R], -T/2-.62, T/2+.62, 'Tank', 'DachTeal', seed=5, zapf=.34); [gaubchen(m, -1, z, L[1:], 1.62) for z in (-1.75, 1.75)]; esse(m, B, T, 'v', .3, 6.45); backofen(m, -1.55, T/2+1.45)
    # Backstube: Tresen, Brotregal, Tisch, Bett
    m_kueche(m, B, T, 'r', 0, 1.7, 'Mustard'); m_bett(m, 1.58, 2.20, 'Tank'); m_regal(m, B, T, 'h', -1.0, 1.2, 1.85, 4); m_tisch(m, -1.34, -2.35, .5); m_hocker(m, -1.30, -1.50, 'Mustard'); teppich(m, -.35, .3, .85, 'Accent', 'Cream', 'Mustard'); innenlicht(m, (0, hw-.18, 0)); m.ziele['Bett'] = (.5, 0, 2.2)
    aussen[0] = True; [lampe(m, i, (xb, 2.12, z), .56, True, i) for i, z in enumerate((-2.25, 2.25))]; m_kiste(m, -B/2-.62, -3.05, s=.5, f='Mustard'); m_fass(m, -B/2-.55, 3.0, r=.25, h=.66)
    o = (xv-.34, 2.78, 0); U = schild(m, o, (-1, 0, 0), 1.35, .56); brezel(m, add(o, (-.06, -.0, 0)), U, (-1, 0, 0), .19); [m.box('Trim', (xv-.22, 2.50, z), (.05, .30, .05), .01, seg=1) for z in (-.5, .5)]; haube(m, 'Schild', (o[0], o[1]+.26, 0), (.55, .06), .10, 3, Z); aussen[0] = False; return dreh90(m)
def huette_weber(lod):
    """Winkelhaus: Traufenhaus mit Giebelfluegel und Hofveranda in der Ecke"""
    m = Dorf(lod); B, T, hw, p = 4.6, 6.6, 2.90, 1.0; bw, tw = 3.2, 2.2; xf = 1.45           # Fluegelmitte in z (vor dem Drehen), wird zu x = -xf
    R = zug(B, hw, p); L = zug(B, hw, p, s=-1); yr = R[-1][1]
    sockel(m, -B/2, B/2, -T/2, T/2, seiten='vhr'); m.K('Boden', -B/2-.2, B/2+.2, -.95, F, -T/2-.2, T/2+.2); boden(m, B, T, hw, balken=4)
    koerper(m, B, T, hw, dict(l=[(-1.70, 1.35, F, 2.32), (xf, 2.0, F, 2.5)], r=[(-1.7, 1.0, F+.92, F+1.92), (1.5, 1.0, F+.92, F+1.92)], h=[(-.2, 1.0, F+.92, F+1.92)], v=[(.03, 1.24, F, F+1.2)]), tuer=dict(l=[(-1.70, 1.35, F, 2.32), (xf, 2.0, F, 2.5)]), seed=3)
    tuer(m, 'Haustuer', B, T, 'l', -1.70, oben=2.32, f='Tank', seite=-1); O, U, W, Lw = rahmenlage(B, T, 'l'); rahmen(m, O, U, W, Lw/2+xf-1.0, Lw/2+xf+1.0, F, 2.5, 'Holz2', .47, .15, False); m.box('Holz2', (-B/2, F-.04, xf), (.52, .12, 1.82), .02, seg=1)
    [fen(m, B, T, 'r', u, laden='Plum', vorhang='Mustard', seed=int(u)+23) for u in (-1.7, 1.5)]; fen(m, B, T, 'h', -.2, laden='Plum', vorhang='Mustard', seed=27); giebel(m, L, R, -T/2, (0, 0, -1), B, hw+.12, None, 31); giebel(m, L, R, T/2, Z, B, hw+.12, (0, hw+1.12, .40), 32)
    # Dach: hinten durchgehend, vorn drei Felder, damit im Fluegel kein Dachueberstand haengt
    K = dict(f1='Violet', f2='Plum', rand='Cream', traufe='Mustard'); a, b = xf-bw/2, xf+bw/2; dach(m, 'Dach', [R], -T/2-.62, T/2+.62, seed=7, first=None, **K); dach(m, 'Dach', [L], -T/2-.62, a-.02, seed=8, first=None, ende=(1, 0), **K); dach(m, 'Dach', [L], b+.02, T/2+.62, seed=9, first=None, ende=(0, 1), **K); dach(m, 'Dach', [[(-B/2-.05, hw+.27), L[1]]], a+.02, b-.02, seed=10, first=None, ende=(0, 0), zapf=0, schnee_=False, **K)
    p0, p1 = (-B/2-.05, hw+.27), L[1]; Lm = math.dist(p0, p1); vx, vy = (p1[0]-p0[0])/Lm, (p1[1]-p0[1])/Lm; tk = lambda q: (hw+.32+p*(bw/2-q)-p0[1])/vy                     # Schnee ueber der Kehle: zwei Felder beiderseits des Fluegelfirsts
    [schneefeld(m, 'Dach', (p0[0]-vy*.10, p0[1]+vx*.10, xf), Z, (vx, vy, 0), (-vy, vx, 0), [(-s*.09, tk(0)), (s*(bw/2+.16), tk(bw/2+.16)), (s*(bw/2+.16), Lm-.02), (-s*.09, Lm-.02)], .33, 105+s, .16) for s in (-1, 1)]
    m.tube('Cream', [(0, yr+.24, -T/2-.73), (0, yr+.24, T/2+.73)], .17, 12); [m.ball('Brass', (0, yr+.24, z), .22, 14, 9) for z in (-T/2-.75, T/2+.75)]; schneefeld(m, 'First', (0, yr+.30, -T/2-.62), Z, X, Y, [(0, -.24), (T+1.24, -.24), (T+1.24, .24), (0, .24)], .27, 71, .2)
    esse(m, B, T, 'v', .03, 6.31); m_bett(m, 1.49, 2.02, 'Violet'); m_bett(m, .30, 2.02, 'Mustard'); m_kueche(m, B, T, 'r', 0, 1.5, 'Plum'); m_tisch(m, .55, -.95, .46); m_hocker(m, .60, -1.66, 'Violet'); innenlicht(m, (-.2, hw-.18, -.3)); m.ziele['Bett'] = (-.75, 0, 2.2)
    aussen[0] = True; xv = -B/2-1.75; deck(m, xv, -B/2, -T/2, a-.18, 'x', 'vl'); gelaender(m, (xv+.12, -T/2+.10), (xv+.12, -2.62)) ; gelaender(m, (xv+.26, -T/2+.10), (-B/2-.42, -T/2+.10)); stufen(m, xv-.05, -1.45, 1.9, W=(-1, 0, 0)); m_fass(m, -B/2-.50, -2.92, r=.25, h=.62); aussen[0] = False
    m = dreh90(m); w = Dorf(lod); z0 = -B/2-tw                                                                       # Giebelfluegel, First entlang Z
    Bw, Tw = bw, tw; wl, wr = zug(Bw, hw, p, s=-1), zug(Bw, hw, p); zm = -B/2-tw/2
    def wand_(k, oe, s): O, U, W, L_ = rahmenlage(Bw, Tw, k); O = add(O, (0, 0, zm)); blockwand(w, O, U, L_, F, hw, 0 if k == 'v' else 1, oe, .18, .35, (.34, .34 if k == 'v' else -.16), seed=s)
    wand_('v', [(Bw/2-.7, Bw/2+.7, 1.0, 2.35)], 41); wand_('l', [(Tw/2-.62, Tw/2+.38, 1.18, 2.18)], 42); wand_('r', [], 43)
    fenster(w, (-Bw/2, 0, z0), X, (0, 0, -1), Bw/2, 1.0, 1.4, 1.35, 'Plum', True, 'Mustard')
    O = (-Bw/2, 0, z0); P = lambda u, v, q=0: (-Bw/2+Bw/2+u, 1.0+v, z0-q); eisfenster(w, P, X, (0, 0, -1), 1.4, 1.35, 51); P2 = lambda u, v, q=0: (-Bw/2-q, 1.18+v, z0+Tw/2-.12+u); rahmen(w, (-Bw/2, 0, z0), Z, (-1, 0, 0), Tw/2-.62, Tw/2+.38, 1.18, 2.18); w.box('Lamp_Fenster', P2(0, .5), (.035, .98, .84), .006, seg=1); w.box('Cream', P2(0, .5), (.10, 1., .065), .015, seg=1); w.box('Cream', P2(0, .55), (.09, .065, .88), .015, seg=1); haube(w, 'Bank', P2(0, .055, .24), (.46, .09), .09, 53, Z)
    [wuerfel(w, 'Wood', (s*Bw/2-.14, hw-.05, z0-.365), (s*Bw/2+.14, hw+.13, -B/2), .035) for s in (-1, 1)]; giebel(w, wl, wr, z0, (0, 0, -1), Bw, hw+.12, (0, hw+.82, .32), 44); dach(w, 'Dach', [wl, wr], z0-.55, wl[0][1]-yr, 'Violet', 'Plum', kz=math.sqrt(.5), traufe='Mustard', ende=(1, 0), seed=11)
    zq = random.Random(4); sockel(w, -Bw/2, Bw/2, z0, -B/2, seiten='vlr', seed=45); dielen(w, -Bw/2, Bw/2, z0, -B/2, F, seed=5, b=.42); wuerfel(w, 'Cream', (-Bw/2+.05, hw-.02, z0+.05), (Bw/2-.05, hw+.05, -B/2-.05), .01, seg=1, cs=1)
    w.K('Boden', -Bw/2-.2, Bw/2+.2, -.95, F, z0-.2, -B/2); w.K('Wand_v', -Bw/2-.2, Bw/2+.2, F-.3, hw+.1, z0-.22, z0+.22); [w.K('Wand_s', s*Bw/2-.22, s*Bw/2+.22, F-.3, hw+.1, z0-.2, -B/2) for s in (-1, 1)]
    # Webstuhl am grossen Fenster
    x, z = -.05, z0+.88; [wuerfel(w, 'Wood', (x+s*.62-.05, F-.01, z+q-.05), (x+s*.62+.05, F+1.45, z+q+.05), .015, seg=1) for s in (-1, 1) for q in (-.32, .32)]; [w.tube('Holz2', [(x-.66, y, z+q), (x+.66, y, z+q)], r, 10) for y, q, r in ((F+1.38, -.32, .05), (F+1.38, .32, .05), (F+.62, .32, .07), (F+.62, -.32, .07))]; w.loft('Violet_Stoff', [[(x+e*.52, F+.70+.70*(1-t), z-.32+.02*0+.66*t) for e in (-1, 1)]+[(x+e*.52, F+.685+.70*(1-t), z-.335+.66*t) for e in (1, -1)] for t in (0, 1)], 20); [w.box(f+'_Stoff', (x, F+.71+.70*(1-t), z-.31+.66*t), (1.06, .02, .05), .006, seg=1) for f, t in (('Mustard', .3), ('Cream', .5), ('Mustard', .7))]
    w.K('Webstuhl', x-.72, x+.72, F, F+1.5, z-.40, z+.40); w.use(R0); [w.ball(f+'_Stoff', (1.12, F+.12+.0*i, z+.05+.26*i), .13, 12, 7) for i, f in enumerate(('Accent', 'Tank', 'Mustard'))]
    w.ziele['Webstuhl'] = (0, 0, -B/2+.1); lampe(w, 9, (Bw/2+.42, hw-.55, z0+1.0), .5); w.tube('Trim', [(Bw/2+.15, hw-.54, z0+1.0), (Bw/2+.44, hw-.54, z0+1.0)], .022, 7)
    for M in (w, w.f): n = M.nodes[R0]; n['prims'] = {a: [((p_[0]-xf, p_[1], p_[2]), q) for p_, q in v] for a, v in n['prims'].items()}; [n2.update(at=(n2['at'][0]-xf, *n2['at'][1:])) for k, n2 in M.nodes.items() if n2['parent'] == R0]
    w.kasten = {k: [v[0]-xf, v[1]-xf, *v[2:]] for k, v in w.kasten.items()}; w.ziele = {k: (v[0]-xf, *v[1:]) for k, v in w.ziele.items()}; w.anim = [(c, k, pf, t, [(v[0]-xf, *v[1:]) for v in q] if pf == 'translation' else q) for c, k, pf, t, q in w.anim]; anfuegen(m, w, 'Fluegel_'); return m
def fachwerk(m, O, U, W, L, y0, y1, felder, fenster_=(), d=.24, tuer_=None):
    """schlanke Fachwerkwand fuer Obergeschosse; fenster_ = [(u, breite, unten, hoehe)]"""
    K = dict(O=(O[0], 0, O[2]), U=U, V=Y, W=W); loch = [[(u-b/2, v), (u+b/2, v), (u+b/2, v+h), (u-b/2, v+h)] for u, b, v, h in fenster_]; m.extr('Putz', rect(.02, y0+.02, L-.02, y1-.02), -d*.3, d*.3, holes=loch, bevel=.01, seg=1, **K); P = lambda u, v: add((O[0], v, O[2]), mul(U, u))
    for y in (y0+.09, y1-.09): m.extr('Wood', rect(-.03, y-.09, L+.03, y+.09, .02, 1), -d*.5, d*.5, bevel=.02, seg=1, **K)
    fr = lambda u: any(abs(u-a) < b/2+.62 for a, b, *_ in fenster_)
    for i in range(felder+1):
        u = L*i/felder; u_ = min(max(u, .10), L-.10); m.extr('Wood', rect(u_-.10, y0+.16, u_+.10, y1-.16, .02, 1), -d*.5-.01, d*.5+.01, bevel=.02, seg=1, **K) if not fr(u_) or i in (0, felder) else None
        if i < felder and not fr(u+L/felder/2): e = 1 if i < felder/2 else -1; a, b = (u+.16, u+L/felder-.16)[::e]; strebe(m, P(a, y0+.20), P(b, y1-.20), .13, d*.86, 'Holz2', W)
def huette_ausguck(lod):
    """schmales zweigeschossiges Haus: Blockbau unten, auskragendes Fachwerk oben, Balkon ueber der Veranda"""
    m = Dorf(lod); B, T, hw, p = 4.6, 4.6, 2.80, 1.25; Bo, To, y2, ho = 5.0, 5.0, 3.06, 5.25; V = 1.7; zv = -T/2-V; L, R = zug(Bo, ho, p, .55, s=-1), zug(Bo, ho, p, .55)
    sockel(m, -B/2, B/2, -T/2, T/2, seiten='hlr'); deck(m, -B/2, B/2, zv, -T/2); m.K('Boden', -B/2-.2, B/2+.2, -.95, F, -T/2, T/2+.2); boden(m, B, T, hw)
    koerper(m, B, T, hw, dict(v=[(.85, 1.35, F, 2.4), (-1.10, 1.0, F+.90, F+1.90)], l=[(0, 1.24, F, F+1.2)], r=[(-.4, 1.0, F+.90, F+1.90)], h=[(-.95, .9, F+.90, F+1.90)]), tuer=dict(v=[(.85, 1.35, F, 2.4)]), seed=4, ueber=.26)
    tuer(m, 'Haustuer', B, T, 'v', .85, f='Mustard', seite=-1); fen(m, B, T, 'v', -1.10, laden='Himmel', kasten=True, vorhang='Cream', seed=33); fen(m, B, T, 'r', -.4, laden='Himmel', vorhang='Cream', seed=34); fen(m, B, T, 'h', -.95, .9, laden='Himmel', vorhang='Cream', seed=35)
    # Obergeschoss
    wuerfel(m, 'WoodDark', (-Bo/2+.02, hw+.06, -To/2+.02), (Bo/2-.02, y2+.03, To/2-.02), .02, seg=1); [wuerfel(m, 'Wood', (x-.09, hw+.03, -To/2-.10), (x+.09, hw+.20, To/2+.10), .025, seg=1) for x in (-2.0, -1., 0, 1., 2.0)]
    FW = dict(v=[(Bo/2-.95, 1.0, y2+.72, 1.0), (Bo/2+1.05, 1.0, y2+.05, 1.98)], h=[(Bo/2, 1.1, y2+.72, 1.0)], l=[], r=[(To/2, 1.0, y2+.72, 1.0)])
    for w in 'vhlr':
        O, U, W, Lw = rahmenlage(Bo, To, w); fachwerk(m, O, U, W, Lw, y2, ho+.02, 4, FW[w])
        for u, b, v, h in FW[w]:
            if h < 1.5: fenster(m, O, U, W, u, v, b, h, 'Himmel', False, None); P = lambda a, v_, q=0, O=O, U=U, W=W, u=u, v=v: add((O[0], v+v_, O[2]), add(mul(U, u+a), mul(W, q))); eisfenster(m, P, U, W, b, h, int(u*10)); haube(m, 'Bank', P(0, .055, .24), (.46, .09), .09, int(u*7), U)
    O, U, W, _ = rahmenlage(Bo, To, 'v'); rahmen(m, O, U, W, Bo/2+.55, Bo/2+1.55, y2+.05, y2+2.03, 'WoodDark', .40, .13, False); m.box('Accent', (1.05, y2+1.0, -To/2-.02), (.86, 1.90, .09), .02, seg=1); [m.box('Holz2', (1.05, y2+h, -To/2-.075), (.78, .11, .04), .012, seg=1) for h in (.35, 1.65)]; m.box('Lamp_Fenster', (1.05, y2+1.30, -To/2-.072), (.42, .42, .03), .008, seg=1); m.ball('Brass', (.72, y2+.92, -To/2-.095), .045, 9, 6)
    [wuerfel(m, 'Wood', (s*Bo/2-.13, ho-.05, -To/2-.2), (s*Bo/2+.13, ho+.13, To/2+.2), .03) for s in (-1, 1)]; giebel(m, L, R, -To/2, (0, 0, -1), Bo, ho+.10, (0, ho+1.25, .45), 46); giebel(m, L, R, To/2, Z, Bo, ho+.10, (0, ho+1.25, .45), 47)
    zb = zv+.16; dielen(m, -B/2-.05, B/2+.05, zv, -To/2-.10, y2, 'z', .36, .09, 9, 6); [wuerfel(m, 'Wood', (-B/2-.12, hw-.02, z-.11), (B/2+.12, y2-.07, z+.11), .03) for z in (zb,)]; [wuerfel(m, 'WoodDark', (x-.07, hw+.02, zv+.09), (x+.07, y2-.08, -To/2-.05), .02, seg=1) for x in (-2.2, -1.1, 0, 1.1, 2.2)]
    for x, bug in ((-2.18, ((1, 0),)), (2.18, ((-1, 0),)), (-.05, ())): pfeiler(m, x, zb, hw, bug=bug)
    gelaender(m, (-2.04, zb), (-.19, zb)); gelaender(m, (-2.18, zb+.14), (-2.18, -T/2-.42)); gelaender(m, (2.18, zb+.14), (2.18, -T/2-.42)); gelaender(m, (-2.18, zb-.02), (2.18, zb-.02), y2, .95, kol=False); [gelaender(m, (s*2.18, zb+.12), (s*2.18, -To/2-.12), y2, .95, kol=False) for s in (-1, 1)]; schneefeld(m, 'Balkon', (-B/2, y2-.012, zv+.02), X, Z, Y, [(.12, .24), (B-.12, .24), (B-.12, V-.48), (.12, V-.48)], .14, 61, .15, .03); zapfen_reihe(m, (-2.2, hw-.02, zb-.10), (2.2, hw-.02, zb-.10), 2.3, .34, 62); stufen(m, .95, zv-.05, 1.8)
    # Vordach mit Pfetten
    dach(m, 'Dach', [L, R], -To/2-1.25, To/2+.55, 'Himmel', 'HimmelTief', seed=13, traufe='Mustard'); [strebe(m, (s*Bo/2, ho-.75, -To/2-.10), (s*Bo/2, ho-.02, -To/2-.92), .13, .13, 'Holz2', X) or wuerfel(m, 'Wood', (s*Bo/2-.12, ho-.05, -To/2-1.15), (s*Bo/2+.12, ho+.12, -To/2-.1), .03) for s in (-1, 1)]
    esse(m, B, T, 'l', 0, 9.30, tief=1.22); m.K('Obergeschoss', -Bo/2-.15, Bo/2+.15, hw+.05, ho+.3, -To/2-.15, To/2+.15); m.K('Balkon', -B/2-.1, B/2+.1, hw, y2, zv, -To/2)
    p0 = (-.95, y2+1.12, zv+.72); D = norm((-.25, .30, -1)); [m.tube('Wood', [p0, (p0[0]+.30*math.cos(a), y2-.01, p0[2]+.30*math.sin(a))], .022, 7) for a in (0, 2.09, 4.19)]; m.ball('Trim', p0, .06, 10, 7); m.lathe('Brass', [(0, -.38), (.045, -.38), (.045, -.08), (.058, -.08), (.058, .22), (.075, .22), (.075, .52), (.06, .52), (.06, .49), (0, .49)], add(p0, (0, .07, 0)), D, 16, 40)
    m_bett(m, 1.48, 1.0, 'Tank'); m_regal(m, B, T, 'h', .15, 1.0, 1.9, 6); m_tisch(m, -1.35, -1.45, .42); m_hocker(m, -.62, -1.62, 'Himmel'); teppich(m, -.1, .15, .70, 'Himmel', 'Cream', 'Mustard'); innenlicht(m, (.1, hw-.18, 0)); m.ziele['Bett'] = (.42, 0, 1.0)
    aussen[0] = True; lampe(m, 0, (1.0, hw-.03, zb), .56); stapel(m, -1.1, -T/2-.46, 6, 3); aussen[0] = False
    y = L[-1][1]+.40; m.tube('Trim', [(0, y-.1, .4), (0, y+.95, .4)], .03, 8); [m.tube('Trim', [(-a, y+.45, .4-b), (a, y+.45, .4+b)], .018, 7) for a, b in ((.28, 0), (0, .28))]; m.node('Wetterfahne', R0, (0, y+.80, .4)); m.extr('Accent_Email', [(-.42, -.02), (.20, -.02), (.20, -.10), (.42, .03), (.20, .16), (.20, .06), (-.30, .06), (-.42, .15)], -.015, .015, (0, 0, 0), Z, Y, X, bevel=.006, seg=1); m.ball('Brass', (0, .16, 0), .06, 10, 7); pendelt(m, 'Wetterfahne', Y, .35, 2, .3, .4); m.use(R0); return m
def huette_fischer(lod):
    """Fischerhuette mit ungleichem Holzschindeldach und Veranda ueber Eck"""
    m = Dorf(lod); B, T, hw = 5.0, 5.2, 2.90; V = 1.8; S = 1.55; zv = -T/2-V; xs = B/2+S; xr = -.75; yr = hw+.32+1.15*(B/2+xr); L = [(-B/2-.55, hw+.32-1.15*.55), (xr, yr)]; pr = (yr-hw-.32)/(B/2-xr); R = [(xs+.30, hw+.32-pr*(S+.30)), (xr, yr)]
    sockel(m, -B/2, B/2, -T/2, T/2, seiten='hl'); deck(m, -B/2, xs, zv, -T/2, 'x'); deck(m, B/2, xs, -T/2, T/2, 'x', 'hr', 6); m.K('Boden', -B/2-.2, B/2, -.95, F, -T/2, T/2+.2); boden(m, B, T, hw)
    koerper(m, B, T, hw, dict(v=[(.95, 1.35, F, 2.4), (-1.2, 1.0, F+.92, F+1.92)], r=[(.3, 1.0, F+.92, F+1.92)], l=[(-.6, 1.0, F+.92, F+1.92)], h=[(0, 1.24, F, F+1.2)]), tuer=dict(v=[(.95, 1.35, F, 2.4)]), seed=5)
    tuer(m, 'Haustuer', B, T, 'v', .95, f='TankDeep', seite=-1); fen(m, B, T, 'v', -1.2, laden='Cream', vorhang='Tank', kasten=True, seed=43); fen(m, B, T, 'r', .3, laden='Cream', vorhang='Tank', seed=44); fen(m, B, T, 'l', -.6, laden='Cream', vorhang='Tank', seed=45)
    giebel(m, L, [(B/2+.3, hoehe(R, B/2+.3)), R[1]], -T/2, (0, 0, -1), B, hw+.12, (xr+.25, hw+1.12, .38), 51); giebel(m, L, [(B/2+.3, hoehe(R, B/2+.3)), R[1]], T/2, Z, B, hw+.12, None, 52)
    xb, zb = xs-.16, zv+.18; yb = hoehe(R, xb)-.22; wuerfel(m, 'Wood', (xb-.11, yb-.22, zb-.3), (xb+.11, yb, T/2+.35), .03); wuerfel(m, 'Wood', (-B/2-.12, hw-.14, zb-.12), (B/2+.12, hw+.12, zb+.12), .035); wuerfel(m, 'Wood', (xr-.10, hw+.1, zb-.10), (xr+.10, yr-.18, zb+.10), .03); strebe(m, (B/2, hw-.02, zb), (xb, yb-.08, zb), .15, .14, 'Holz2', Z); strebe(m, (B/2, hw-.02, T/2+.02), (xb, yb-.08, T/2+.02), .15, .14, 'Holz2', Z)
    [strebe(m, (xr+s*.06, hw+.2, zb), (xr+s*q, hoehe(P, xr+s*q)-.20, zb), .15, .14, 'Holz2', Z) for s, P, q in ((-1, L, .95), (1, R, 1.5))]; [wuerfel(m, 'Wood', (s*B/2-.12, hw-.05, zb), (s*B/2+.12, hw+.13, -T/2-.3), .03) for s in (-1, 1)]
    for x, z, y, bug in ((-B/2+.02, zb, hw-.12, ((1, 0), (0, 1))), (B/2-.35, zb, hw-.12, ((-1, 0),)), (xb, zb, yb-.2, ((0, 1),)), (xb, -.1, yb-.2, ()), (xb, T/2-.12, yb-.2, ((0, -1),))): pfeiler(m, x, z, y, bug=bug)
    gelaender(m, (-B/2+.02, zb+.14), (-B/2+.02, -T/2-.42)); gelaender(m, (-B/2+.16, zb), (-.25, zb)); gelaender(m, (B/2-.21, zb), (xb-.14, zb)); gelaender(m, (xb, zb+.14), (xb, -.24)); gelaender(m, (xb, .04), (xb, T/2-.26)); gelaender(m, (xb-.14, T/2-.12), (B/2+.40, T/2-.12)); stufen(m, .95, zv-.05, 1.9)
    dach(m, 'Dach', [L, R], zv-.22, T/2+.60, 'Holz2', 'WoodDark', rand='Tank', traufe='TankDeep', first='Tank', seed=15); esse(m, B, T, 'h', 0, 6.2)
    m_bett(m, -1.75, 1.18, 'Tank'); m_kueche(m, B, T, 'r', 1.45, 1.5, 'TankDeep'); m_tisch(m, -1.45, -1.55, .46); m_hocker(m, -.75, -1.72, 'Accent'); teppich(m, .35, -.1, .70, 'TankDeep', 'Cream', 'Accent'); innenlicht(m, (.1, hw-.18, -.2)); m.ziele['Bett'] = (-.75, 0, .95); m.ziele['Seitendeck'] = (B/2+.75, 0, .6)
    aussen[0] = True; lampe(m, 0, (1.35, hw-.13, zb), .6); lampe(m, 1, (xb, yb-.2, 1.2), .5, True, 1.); m_fass(m, B/2+.52, T/2-.62, r=.27, h=.70); m_fass(m, B/2+.50, T/2-1.22, r=.23, h=.58, f='Tank')
    # Fische zum Trocknen, Netz und Schwimmer an der Seitenwand
    a, b = (B/2+.42, 2.02, -1.75), (B/2+.42, 2.02, -.75); m.tube('Wood', [a, b], .03, 8); [m.tube('Trim', [(B/2+.05, 2.02, z), (B/2+.44, 2.02, z)], .022, 7) for z in (-1.7, -.8)]
    for i in range(5): z = -1.62+i*.19; m.tube('Trim', [(B/2+.42, 2.02, z), (B/2+.42, 1.90, z)], .007, 5); m.ball('Steel', (B/2+.42, 1.74, z), (.05, .17, .035), 10, 7); m.extr('Steel', [(-.012, .02), (.012, .02), (.07, -.09), (0, -.05), (-.07, -.09)], -.012, .012, (B/2+.42, 1.575, z), X, Y, Z, bevel=.004, seg=1)
    schild(m, (xr+.0, hw+.72, zb-.10), (0, 0, -1), 1.05, .42, 'Cream', 'TankDeep'); o = (xr-.05, hw+.72, zb-.155); m.ball('TankDeep', o, (.24, .10, .022), 16, 8); m.extr('TankDeep', [(0, 0), (.14, .10), (.14, -.10)], -.02, .02, add(o, (.20, 0, 0)), X, Y, Z, bevel=.006, seg=1); aussen[0] = False; return m
def huette_kraeuter(lod):
    """niedrige Kraeuterhuette mit bluehendem Grasdach"""
    m = Dorf(lod); B, T, hw, p = 5.4, 4.8, 2.72, .72; V = 1.75; zv = -T/2-V; L, R = zug(B, hw, p, .70, s=-1), zug(B, hw, p, .70)
    sockel(m, -B/2, B/2, -T/2, T/2, F+.02, 'hlr', vor=.24, reihen=2, kern=F-.06); deck(m, -B/2, B/2, zv, -T/2); m.K('Boden', -B/2-.2, B/2+.2, -.95, F, -T/2, T/2+.2); boden(m, B, T, hw)
    koerper(m, B, T, hw, dict(v=[(0, 1.35, F, 2.36), (-1.78, .92, 1.24, 2.16), (1.78, .92, 1.24, 2.16)], l=[(0, 1.24, F, F+1.2)], r=[(.1, 1.0, F+.90, F+1.85)], h=[(1.0, 1.0, F+.90, F+1.85)]), tuer=dict(v=[(0, 1.35, F, 2.36)]), seed=6)
    tuer(m, 'Haustuer', B, T, 'v', 0, oben=2.36, f='Moss_Email', seite=1)
    for x in (-1.78, 1.78): m.extr('Holz2', rect(x-.52, 1.22, x+.52, 2.30, .05, 2), -.21, .21, (0, 0, -T/2), X, Y, (0, 0, -1), [circle(x, 1.76, .36, 28)], bevel=.03, seg=2); rundfenster(m, (0, 0, -T/2), X, (0, 0, -1), x, 1.76, .32); haube(m, 'Bank', (x, 2.28, -T/2-.10), (.46, .07), .08, 7)
    fen(m, B, T, 'r', .1, laden='Moss_Email', vorhang='Cream', kasten=True, seed=53); fen(m, B, T, 'h', 1.0, laden='Moss_Email', vorhang='Cream', seed=54); giebel(m, L, R, -T/2, (0, 0, -1), B, hw+.12, (0, hw+.95, .36), 56); giebel(m, L, R, T/2, Z, B, hw+.12, None, 57)
    zb = zv+.18; binder(m, zb, L, R, hw, B); [wuerfel(m, 'Wood', (s*B/2-.13, hw-.05, zb), (s*B/2+.13, hw+.13, -T/2-.3), .03) for s in (-1, 1)]
    for s in (-1, 1): pfeiler(m, s*(B/2-.02), zb, hw-.12, d=.26, bug=((-s, 0), (0, 1))); pfeiler(m, s*1.10, zb, hw-.12, d=.20, bug=((s, 0),)); gelaender(m, (s*(B/2-.02), zb+.16), (s*(B/2-.02), -T/2-.42)); gelaender(m, (s*1.23, zb), (s*(B/2-.18), zb))
    stufen(m, 0, zv-.05, 1.9); dach(m, 'Dach', [L, R], zv-.22, T/2+.62, art='gras', rand='WoodDark', first=None, seed=17); m.tube('WoodDark', [(0, L[-1][1]+.30, zv-.36), (0, L[-1][1]+.30, T/2+.76)], .13, 12); schneefeld(m, 'First', (0, L[-1][1]+.32, zv-.22), Z, X, Y, [(0, -.22), (T+V+.84, -.22), (T+V+.84, .22), (0, .22)], .25, 81, .2); esse(m, B, T, 'l', 0, 5.55)
    m_bett(m, 1.90, 1.10, 'Moss'); m_kueche(m, B, T, 'h', -.75, 1.6, 'Moss_Email'); m_tisch(m, 1.70, -1.42, .46); m_hocker(m, .95, -1.60, 'Mustard'); teppich(m, -.15, -.15, .72, 'Moss', 'Cream', 'Mustard'); innenlicht(m, (.1, hw-.18, -.1)); m.ziele['Bett'] = (.95, 0, 1.0)
    aussen[0] = True; lampe(m, 0, (0, hw-.13, zb), .56)
    if lod < 2:                                                                                         # Kraeuterbuendel unter dem Verandabalken
        for i, x in enumerate((-2.15, -1.80, -1.45, 1.45, 1.80, 2.15)): m.tube('Trim', [(x, hw-.12, zb), (x, hw-.26, zb)], .010, 5); [m.lathe(('Moos', 'Meadow', 'Moss_Email')[(i+q) % 3], [(0, 0), (.014, 0), (.018, .16), (.045, .24), (.040, .32), (0, .40)], (x, hw-.24, zb), norm((.30*math.cos(1.257*q+i), -1, .30*math.sin(1.257*q+i))), 8, 60) for q in range(5)]; ring(m, 'Accent', (x, hw-.32, zb), Y, .012, .045, .035, 10)
    for x, f in ((-2.12, 'Accent'), (-1.55, 'Tank')): m.lathe(f+'_Email', [(0, 0), (.17, 0), (.23, .30), (.26, .32), (.26, .38), (.20, .38), (.19, .30), (0, .30)], (x, F-.01, -T/2-.62), Y, 18, 40); [m.ball(('Moos', 'Meadow')[i % 2], (x+.13*math.cos(i*1.6), F+.46, -T/2-.62+.13*math.sin(i*1.6)), (.13, .15, .13), 9, 6) for i in range(4)]; [m.ball('Mustard', (x+.14*math.cos(i*1.6+.5), F+.60, -T/2-.62+.14*math.sin(i*1.6+.5)), .04, 7, 4) for i in range(4 if lod == 0 else 0)]; m.Z('Topf', x, -T/2-.62, .27, F, F+.65); haube(m, 'Topf', (x, F+.52, -T/2-.62), .22, .13, 9)
    aussen[0] = False; return m
# ---------- Nebengebaeude
def bretterwand(m, O, U, W, L, y0, oben, oeff=(), f='Paint', seed=1, b=.40, d=.07):
    """senkrechte Schalung; oben(u) = Oberkante"""
    z = random.Random(seed); O = (O[0], 0, O[2]); K = dict(O=O, U=U, V=Y, W=W); e = sorted({0., L, *[x for o in oeff for x in o[:2]]}); br = b*(1, 1.5, 3)[m.lod]
    for a, c in zip(e, e[1:]):
        n = max(1, round((c-a)/br)); w = (c-a)/n
        for i in range(n):
            u0, u1 = a+i*w+.006, a+(i+1)*w-.006; mi = (u0+u1)/2; h = [(y0, None)]
            for o in sorted(oeff, key=lambda o: o[2]):
                if o[0] < mi < o[1]: h = h[:-1]+[(h[-1][0], o[2]), (o[3], None)]
            for v0, v1 in h:
                t0, t1 = (oben(u0), oben(u1)) if v1 is None else (v1, v1)
                if min(t0, t1)-v0 > .05: j = z.uniform(-.008, .012); m.extr(f, [(u0, v0), (u1, v0), (u1, t1), (u0, t0)], -d/2+j, d/2+j, bevel=.014, seg=1, **K)
def torblatt(m, n, at, b, h, s, zu, auf, f='Paint'):
    c = m.cur; [m.box('Trim', add(at, (0, y, .055)), (.05, .10, .13), .01, seg=1) for y in (.55, h-.55)]; m.node(n, R0, at, quat(Y, math.radians(auf))); k = max(2, round(b/.32)); [m.box(f, (s*b*(i+.5)/k, h/2, 0), (b/k-.012, h, .07), .014, seg=1) for i in range(k)]; [m.box('Cream', (s*b/2, y, -.055), (b, .17, .05), .015, seg=1) for y in (.12, h/2, h-.12)]; [strebe(m, (s*.10, y0, -.056), (s*(b-.10), y1, -.056), .15, .045, 'Cream', Z) for y0, y1 in ((.24, h/2-.10), (h-.24, h/2+.10))]; [m.box('Trim', (s*.20, y, .045), (.40, .06, .025), .006, seg=1) for y in (.35, h-.35)]; m.tube('Trim', [(0, .1, 0), (0, h-.1, 0)], .04, 8); m.tube('Brass', [(s*(b-.18), h*.42, -.05), (s*(b-.18), h*.42, -.14), (s*(b-.18), h*.52, -.14), (s*(b-.18), h*.52, -.05)], .02, 7, .03); m.use(c)
    m.swing('Tuer', n, 'rotation', [1.1*i/8 for i in range(9)], [quat(Y, math.radians(zu+(auf-zu)*t*t*(3-2*t))) for t in (i/8 for i in range(9))]); m.tueren[n] = dict(gelenk=list(at), geschlossen=zu, offen=auf, blatt=[min(0, s*b), max(0, s*b), 0, h]); m.extras[n] = dict(art='tuer', winkel_geschlossen=zu, winkel_offen=auf, achse=[0, 1, 0], dauer_s=1.1)
def heu(m, x, y, z, s=1., d=0.):
    U = (math.cos(d), 0, math.sin(d)); W = cross(U, Y); m.box('Mustard_Stoff', (x, y+.27*s, z), (1.05*s, .54*s, .58*s), .07, U=U, V=Y, W=W, seg=2); [m.box('WoodDark', add((x, y+.27*s, z), mul(U, e*.28*s)), (.035, .552*s, .592*s), .008, U=U, V=Y, W=W, seg=1) for e in (-1, 1)]
def scheune(lod):
    """Scheune mit Mansarddach, Schiebeluke, Heuboden und offenem Fluegeltor"""
    m = Dorf(lod); B, T, hw, f0 = 7.4, 9.2, 3.3, .12; P = [(4.35, 3.02), (2.75, 5.75), (0, 7.25)]; R, L = P, [(-x, y) for x, y in P]; ob = lambda x: hoehe(R, abs(x))-.16; zt = -T/2
    sockel(m, -B/2, B/2, -T/2, T/2, f0+.12, seiten='hlr', vor=.18, kern=f0-.06); z = random.Random(5); [steinreihe(m, (-B/2, 0, zt), X, (0, 0, -1), a, b, -.32, f0+.12, .18, z, .34, .85) for a, b in ((-.2, B/2-1.62), (B/2+1.62, B+.2))]; wuerfel(m, 'Holz2', (-1.62, -.3, zt-.20), (1.62, f0-.01, zt+.35), .03); dielen(m, -B/2, B/2, zt, T/2, f0, seed=9, b=.6, farben=('Holz2', 'WoodDark', 'Holz2')); m.K('Boden', -B/2-.15, B/2+.15, -.95, f0, zt-.2, T/2+.2)
    OV = [(B/2-1.5, B/2+1.5, f0, 3.05), (B/2-.62, B/2+.62, 4.05, 5.35)]; bretterwand(m, (-B/2, 0, zt), X, (0, 0, -1), B, f0+.08, lambda u: ob(u-B/2), OV, seed=1); bretterwand(m, (-B/2, 0, T/2), X, Z, B, f0+.08, lambda u: ob(u-B/2), [(B/2-.5, B/2+.5, 4.3, 5.3)], seed=2)
    for s, w in ((-1, 'l'), (1, 'r')): O, U, W, Lw = rahmenlage(B, T, w); bretterwand(m, O, U, W, Lw, f0+.08, lambda u: hw-.02, [(a-.45, a+.45, 1.45, 2.35) for a in (2.0, 7.2)], seed=3+s)
    # Balkenwerk innen, Eck- und Zierleisten aussen
    for x in (-B/2+.16, B/2-.16):
        for q in (zt+.16, -1.5, 1.5, T/2-.16): wuerfel(m, 'Wood', (x-.11, f0-.02, q-.11), (x+.11, hw, q+.11), .025, seg=1)
        wuerfel(m, 'Wood', (x-.12, hw-.12, zt+.05), (x+.12, hw+.12, T/2-.05), .03, seg=1)
    for q in (-1.5, 1.5): wuerfel(m, 'Wood', (-B/2+.1, hw-.12, q-.11), (B/2-.1, hw+.12, q+.11), .03, seg=1); [strebe(m, (s*2.62, hw+.1, q), (s*2.62, hoehe(R, 2.62)-.2, q), .16, .16, 'Wood', Z) or strebe(m, (s*(B/2-.2), hw-1.0, q), (s*(B/2-1.1), hw-.08, q), .13, .13, 'Holz2', Z) for s in (-1, 1)]; wuerfel(m, 'Wood', (-2.7, 5.36, q-.10), (2.7, 5.56, q+.10), .025, seg=1)
    for zz, W, e in ((zt, (0, 0, -1), -1), (T/2, Z, 1)):
        for s in (-1, 1): wuerfel(m, 'Cream', (s*(B/2+.02)-.11, f0+.05, zz+e*.10-.09), (s*(B/2+.02)+.11, hw-.05, zz+e*.10+.09), .02, seg=1)
        wuerfel(m, 'Cream', (-B/2-.05, hw-.10, zz+e*.045), (B/2+.05, hw+.10, zz+e*.12), .02, seg=1)
    r_ = lambda W, zz, x0, x1, y0, y1, u=True: [wuerfel(m, 'Cream', *q, .018, seg=1) for q in (((x0-.16, y0-.0, zz-.075), (x0+.012, y1+.16, zz+.075)), ((x1-.012, y0-.0, zz-.075), (x1+.16, y1+.16, zz+.075)), ((x0-.005, y1-.012, zz-.07), (x1+.005, y1+.155, zz+.07)))+((((x0-.16, y0-.15, zz-.09), (x1+.16, y0+.012, zz+.09)),) if u else ())]
    r_(0, zt, -1.5, 1.5, f0+.0, 3.05, False); r_(0, zt, -.62, .62, 4.05, 5.35); r_(0, T/2, -.5, .5, 4.3, 5.3); m.box('Lamp_Fenster', (0, 4.8, T/2), (1.02, 1.02, .04), .006, seg=1); [m.box('Cream', (0, 4.8, T/2), q, .01, seg=1) for q in ((.06, 1., .10), (1., .06, .09))]
    for s in (-1, 1):
        for a in (2.0, 7.2): x, q = s*B/2, zt+a; m.box('Lamp_Fenster', (x, 1.9, q), (.04, .92, .92), .006, seg=1); [m.box('Cream', (x, 1.9, q), v, .01, seg=1) for v in ((.10, .9, .06), (.09, .06, .9))]; [wuerfel(m, 'Cream', *v, .018, seg=1) for v in (((x-.07, 1.31, q-.59), (x+.07, 1.462, q+.59)), ((x-.075, 2.338, q-.59), (x+.075, 2.49, q+.59)), ((x-.065, 1.44, q-.58), (x+.065, 2.36, q-.45)), ((x-.065, 1.44, q+.45), (x+.065, 2.36, q+.58)))]; haube(m, 'Bank', (x+s*.09, 1.445, q), (.46, .05), .08, 3, Z)
    torblatt(m, 'Tor_L', (-1.49, f0+.04, zt-.14), 1.46, 2.86, 1, 0, 118); torblatt(m, 'Tor_R', (1.49, f0+.04, zt-.14), 1.46, 2.86, -1, 0, -118); m.anker('Anker_Tor', (0, f0, zt-1.2), quat(Y, math.pi), zweck='Tor benutzen', lichte_breite_m=2.9); m.ziele.update(vor_Tor=(0, 0, zt-1.6), Tenne=(0, 0, 0), hinten=(0, 0, 3.4))
    dach(m, 'Dach', [L, R], zt-.70, T/2+.60, 'Leather', 'WoodDark', seed=19, traufe='Cream', reihe=1.0, breite=1.05, sparren=0)
    # Kranbalken mit Seil, Luke mit Heu
    wuerfel(m, 'Wood', (-.11, 5.78, zt-1.02), (.11, 6.0, zt+.4), .03); m.tube('Trim', [(0, 5.80, zt-.86), (0, 5.62, zt-.86)], .02, 7); m.lathe('Brass', [(0, -.04), (.13, -.04), (.10, 0), (.13, .04), (0, .04)], (0, 5.52, zt-.86), X, 18); m.tube('Shade', [(0, 5.50, zt-.86), (0, 4.62, zt-.86)], .018, 6); m.tube('Trim', [(0, 4.64, zt-.86), (0, 4.50, zt-.86), (.09, 4.46, zt-.86), (.10, 4.56, zt-.86)], .02, 7, .03)
    dielen(m, -B/2+.3, B/2-.3, 1.45, T/2-.10, hw+.21, 'z', .5, .09, 9, 12); dielen(m, -1.0, 1.0, zt+.10, -1.40, hw+.21, 'z', .5, .09, 9, 13); wuerfel(m, 'Wood', (-1.05, hw-.02, zt+.1), (-.90, hw+.125, -1.4), .02, seg=1); wuerfel(m, 'Wood', (.90, hw-.02, zt+.1), (1.05, hw+.125, -1.4), .02, seg=1)
    H = [(-2.2, 3.9, 0), (-1.0, 3.85, .1), (.3, 3.9, -.1), (1.6, 3.8, .05), (-1.6, 3.2, .2)]; [heu(m, x, hw+.20, q, 1., d) for x, q, d in H]; heu(m, -.5, hw+.73, 3.86, 1., .05); heu(m, .05, hw+.20, zt+.75, .85, .1)
    for i, (x, y, q, d) in enumerate(((-2.95, 0, 3.6, 1.57), (-2.95, .53, 3.55, 1.5), (-2.95, 0, 2.45, 1.6))): heu(m, x, f0+y-.01, q, 1., d)
    m.K('Heu', -3.4, -2.5, f0, 1.3, 1.85, 4.25); A, C = (2.55, f0-.01, .55), (2.55, hw+.95, 1.42); [strebe(m, add(A, (s*.24, 0, 0)), add(C, (s*.24, 0, 0)), .07, .09, 'Wood', X) for s in (-1, 1)]; [m.tube('Holz2', [(2.55+s*.25, A[1]+(C[1]-A[1])*t, A[2]+(C[2]-A[2])*t) for s in (-1, 1)], .025, 8) for t in ((i+1)/12 for i in range(11))]; m.K('Leiter', 2.2, 2.9, f0, 3.4, .45, 1.4)
    for x in (-B/2+.12,): [wuerfel(m, 'Holz2', (x+.05, f0+h, q-.06), (x+2.1, f0+h+.16, q+.06), .02, seg=1) for q in (-1.5,) for h in (.35, .80, 1.20)]; wuerfel(m, 'Wood', (x+2.05, f0-.01, -1.61), (x+2.25, f0+1.55, -1.39), .03, seg=1); m.K('Box', x, x+2.27, f0, f0+1.5, -1.62, -1.38)
    [m_fass(m, x, q, f0, .30, .80, f) for x, q, f in ((3.12, 3.85, 'Wood'), (3.10, 3.1, 'Mustard'))]; kiste(m, 3.05, f0-.01, -3.6, .7, .1); kiste(m, 3.0, f0+.68, -3.6, .5, .4, 'Mustard'); m.K('Kisten', 2.6, 3.5, f0, 1.4, -4.05, -3.15)
    for i, (x, l, k) in enumerate(((-2.2, 1.45, 0), (-1.75, 1.4, 1), (-1.3, 1.5, 2))): m.tube('Holz2', [(x, f0, T/2-.22), (x, f0+l, T/2-.14)], .024, 7); (m.box('Steel', (x, f0+.14, T/2-.215), (.24, .30, .03), .012, seg=1) if k == 0 else [m.tube('Steel', [(x+q, f0, T/2-.24), (x+q, f0+.34, T/2-.21)], .013, 6) for q in (-.10, 0, .10)]+[m.tube('Steel', [(x-.11, f0+.34, T/2-.21), (x+.11, f0+.34, T/2-.21)], .015, 6)] if k == 1 else m.box('Mustard_Stoff', (x, f0+.14, T/2-.21), (.30, .28, .09), .03))
    m.K('Geraete', -2.4, -1.1, f0, 1.7, T/2-.35, T/2); lampe(m, 0, (0, hw-.10, -1.5), .8); aussen[0] = True; lampe(m, 1, (2.05, 3.02, zt-.42), .55, True, 1.); m.tube('Trim', [(2.05, 3.03, zt), (2.05, 3.03, zt-.46)], .022, 7); aussen[0] = False
    for w in 'vhlr':
        s = -1 if w in 'vl' else 1
        if w == 'v': m.K('Wand_v', -B/2-.1, -1.5, f0, 5, zt-.1, zt+.1); m.K('Wand_v', 1.5, B/2+.1, f0, 5, zt-.1, zt+.1); m.K('Sturz_v', -1.5, 1.5, 3.05, 5, zt-.1, zt+.1)
        elif w == 'h': m.K('Wand_h', -B/2-.1, B/2+.1, f0, 5, T/2-.1, T/2+.1)
        else: m.K('Wand_'+w, s*B/2-.1, s*B/2+.1, f0, hw+.2, zt, T/2)
    [m.K('Pfosten', s*(B/2-.16)-.13, s*(B/2-.16)+.13, f0, hw, q-.13, q+.13) for s in (-1, 1) for q in (zt+.16, -1.5, 1.5, T/2-.16)]; return m
def schuppen(lod):
    """Geraeteschuppen mit angeschlepptem Holzlager"""
    m = Dorf(lod); B, T, hw, f0 = 2.8, 2.8, 2.45, .12; S = 1.5; yr = hw+.25+.9*1.4; L, R = [(-B/2-.45, hw+.25-.9*.45), (0, yr)], [(B/2+S+.25, 1.92), (B/2+.12, hw+.25-.9*.12), (0, yr)]; xb = B/2+S-.12; ob = lambda x: (hoehe(L, x) if x < 0 else hoehe(R, x))-.15
    sockel(m, -B/2, B/2, -T/2, T/2, f0-.02, reihen=2, vor=.14); dielen(m, -B/2, B/2, -T/2, T/2, f0, seed=4, b=.4); m.K('Boden', -B/2-.15, B/2+.15, -.95, f0, -T/2-.15, T/2+.15)
    bretterwand(m, (-B/2, 0, -T/2), X, (0, 0, -1), B, f0-.01, lambda u: ob(u-B/2), [(B/2-.62, B/2+.62, f0-.01, 2.22)], 'Holz2', 1, .30); bretterwand(m, (-B/2, 0, T/2), X, Z, B, f0-.01, lambda u: ob(u-B/2), (), 'Holz2', 2, .30)
    O, U, W, Lw = rahmenlage(B, T, 'l'); bretterwand(m, O, U, W, Lw, f0-.01, lambda u: hw, [(1.0, 1.8, 1.25, 1.95)], 'Holz2', 3, .30); O, U, W, Lw = rahmenlage(B, T, 'r'); bretterwand(m, O, U, W, Lw, f0-.01, lambda u: hw, (), 'Holz2', 4, .30)
    for x in (-1, 1):
        for z in (-1, 1): wuerfel(m, 'Wood', (x*B/2-.10, f0-.05, z*T/2-.10), (x*B/2+.10, hw+.02, z*T/2+.10), .025, seg=1)
        wuerfel(m, 'Wood', (x*B/2-.10, hw-.05, -T/2-.3), (x*B/2+.10, hw+.10, T/2+.3), .025, seg=1)
    m.box('Lamp_Fenster', (-B/2, 1.6, 0), (.035, .72, .82), .005, seg=1); [wuerfel(m, 'Cream', *v, .015, seg=1) for v in (((-B/2-.07, 1.13, -.52), (-B/2+.07, 1.262, .52)), ((-B/2-.07, 1.938, -.52), (-B/2+.07, 2.07, .52)), ((-B/2-.06, 1.24, -.51), (-B/2+.06, 1.96, -.40)), ((-B/2-.06, 1.24, .40), (-B/2+.06, 1.96, .51)), ((-B/2-.05, 1.25, -.03), (-B/2+.05, 1.95, .03)))]; haube(m, 'Bank', (-B/2-.09, 1.245, 0), (.40, .05), .08, 3, Z)
    for s in (-1, 1): wuerfel(m, 'Cream', (s*.68-.07, f0-.02, -T/2-.09), (s*.68+.07, 2.32, -T/2+.09), .018, seg=1)
    wuerfel(m, 'Cream', (-.80, 2.21, -T/2-.095), (.80, 2.36, -T/2+.095), .02, seg=1); torblatt(m, 'Tuer_Schuppen', (-.60, f0+.03, -T/2-.17), 1.20, 2.08, 1, 0, 112, 'Tank'); m.anker('Anker_Tuer', (0, 0, -T/2-1.0), quat(Y, math.pi), zweck='Tuer benutzen', lichte_breite_m=1.22); m.ziele.update(vor_Tuer=(.3, 0, -T/2-1.4), innen=(0, 0, 0))
    dach(m, 'Dach', [L, R], -T/2-.50, T/2+.45, 'Moss', 'Moss', seed=23, reihe=.8, breite=.8, zapf=.32, kugel=False, traufe='Cream')
    for z in (-T/2+.02, T/2-.02): pfeiler(m, xb, z, 1.86, -.10, .16); strebe(m, (xb, 1.84, z), (B/2+.05, 2.30, z), .11, .11, 'WoodDark', Z)
    wuerfel(m, 'Wood', (xb-.08, 1.80, -T/2-.2), (xb+.08, 1.95, T/2+.2), .02, seg=1); wuerfel(m, 'WoodDark', (B/2+.16, -.10, -T/2+.10), (xb-.12, .10, T/2-.10), .02, seg=1); aussen[0] = True; holzstapel(m, B/2+.70, .09, 0, 12, 8, .85, .10, X, 6); m.K('Holz', B/2+.2, xb+.1, 0, 1.6, -T/2+.1, T/2-.1); haube(m, 'Holz', (B/2+1.0, 1.44, 0), (1.05, .22), .10, 3, Z); [strebe(m, (B/2+.70, .0, s*(T/2-.12)), (B/2+.70, 1.75, s*(T/2-.12)), .09, .09, 'Wood', Z) for s in (-1, 1)]
    if lod < 2: [m.tube('Holz2', [(x, f0, T/2-.22), (x, f0+1.4, T/2-.13)], .022, 7) for x in (-.9, -.6, -.3)]; m.box('Steel', (-.9, f0+.14, T/2-.21), (.22, .28, .03), .012, seg=1); m.box('Mustard_Stoff', (-.6, f0+.13, T/2-.21), (.26, .26, .08), .03); m.box('Steel', (-.3, f0+.10, T/2-.215), (.36, .10, .04), .01, seg=1)
    m.K('Geraete', -1.05, -.05, f0, 1.5, T/2-.35, T/2); aussen[0] = False; m_kiste(m, .95, .95, f0, .55, .1); m_fass(m, .98, .25, f0, .24, .62); m.K('Wand_l', -B/2-.12, -B/2+.12, f0, hw+.2, -T/2, T/2); m.K('Wand_r', B/2-.12, B/2+.12, f0, hw+.2, -T/2, T/2); m.K('Wand_h', -B/2, B/2, f0, hw+.2, T/2-.12, T/2+.12); [m.K('Wand_v', *q, f0, hw+.2, -T/2-.12, -T/2+.12) for q in ((-B/2, -.61), (.61, B/2))]; m.K('Sturz_v', -.61, .61, 2.21, hw+.2, -T/2-.12, -T/2+.12); return m
HAEUSER = dict(huette_foerster=huette_foerster, huette_baecker=huette_baecker, huette_weber=huette_weber, huette_ausguck=huette_ausguck, huette_fischer=huette_fischer, huette_kraeuter=huette_kraeuter)
NEBEN = dict(scheune=scheune, schuppen=schuppen)
