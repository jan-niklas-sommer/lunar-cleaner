"""Gemeinsame Gebaeudeteile: Fachwerk, Schindeln, Laternen, Lavatopf, Rauch, Zahnrad, Weltkugel mit Fortschritt.
Alles Bewegte sind eigene Knoten. Dauerbewegung liegt im Clip 'Leben' (12 s, nahtlos), der Fortschritt im Clip 'Fortschritt' (Zeit 0..100 = Prozent)."""
from cozykit import *
from handkit import flake, sweep
import random
T = 12.0; LEBEN = 'Leben'
def dreht(m, k, achse, runden=1, clip=LEBEN):
    n = 4*abs(runden); z = math.copysign(1, runden); m.swing(clip, k, 'rotation', [T*i/n for i in range(n+1)], [quat(achse, z*math.pi/2*i) for i in range(n+1)])
def pendelt(m, k, achse, amp, perioden=3, phase=0., ruhe=0., clip=LEBEN):
    n = 8*perioden; m.swing(clip, k, 'rotation', [T*i/n for i in range(n+1)], [quat(achse, ruhe+amp*math.sin(2*math.pi*(perioden*i/n)+phase)) for i in range(n+1)])
def zyklus(m, k, pfad, f, perioden, phase, n=12, clip=LEBEN):
    """f(t 0..1) -> Vektor, nahtlos wiederholt und versetzt; Spruenge nur bei Groesse 0"""
    N = n*perioden; m.swing(clip, k, pfad, [T*i/N for i in range(N+1)], [f((perioden*i/N+phase) % 1.0) for i in range(N+1)])
wuerfel = lambda m, mat, a, b, bevel=.03, **k: m.box(mat, tuple((p+q)/2 for p, q in zip(a, b)), tuple(abs(q-p) for p, q in zip(a, b)), bevel, **k)

def pfosten(m, x, z, y0, y1, d=.30, stein=.62, mat='Wood'):
    """Holzstuetze: Kern genau Colliderbreite d, breiter Steinfuss nur unten, Kragen oben"""
    wuerfel(m, mat, (x-d/2, y0+.12, z-d/2), (x+d/2, y1-.02, z+d/2), .035)
    m.extr('Stone', rect(x-stein/2, z-stein/2, x+stein/2, z+stein/2, .09, 5), y0-.12, y0+.34, (0, 0, 0), X, Z, Y, bevel=.05, seg=3)
    for y in (y1-.34,): wuerfel(m, 'Trim', (x-d/2-.03, y, z-d/2-.03), (x+d/2+.03, y+.13, z+d/2+.03), .02)
def strebe(m, a, b, w=.16, d=.14, mat='Holz2', W=None):
    D = sub(b, a); L = math.sqrt(dot(D, D)); U = norm(D); W = W or norm(cross(U, Y if abs(U[1]) < .95 else X)); m.box(mat, mul(add(a, b), .5), (L, w, d), .025, U=U, V=norm(cross(W, U)), W=W)

def wand(m, O, U, L, y0, y1, felder, W, d=.24, fenster=(), sockel=.55, mat='Putz', kreuz=()):
    """Fachwerkwand: O = Anfang der Achse auf y=0, U Laengsrichtung, W Aussenseite. fenster/kreuz = Feldnummern."""
    O = (O[0], 0, O[2]); K = dict(O=O, U=U, V=Y, W=W); f = L/felder
    m.extr(mat, rect(.02, y0+.05, L-.02, y1-.03), -d*.32, d*.32, bevel=.02, seg=1, **K)
    n = max(3, round(L/1.05)); z = random.Random(int(L*100))
    if m.lod == 0:                                                     # gemauerter Sockel aus runden Steinen
        for r in range(2):
            c = [0]+[(i+(.5 if r else 0)+z.uniform(-.12, .12))*L/n for i in range(1, n)]+[L]
            for i, (a, b) in enumerate(zip(c, c[1:])): m.extr(('Stone', 'Fels', 'StoneDark')[z.randrange(3)], rect(a+.012, y0+sockel*r/2-.03*(r == 0), b-.012, y0+sockel*(r+1)/2-.012, .07, 3), -d*.5-.02, d*.5+.02+z.uniform(0, .03), bevel=.035, seg=2, **K)
    else: m.extr('Stone', rect(0, y0-.03, L, y0+sockel, .05, 2), -d*.5-.02, d*.5+.03, bevel=.03, seg=1, **K)
    for y in (y0+sockel+.07, y1-.09): m.extr('Wood', rect(-.02, y-.09, L+.02, y+.09, .02, 1), -d*.5, d*.5, bevel=.02, seg=2, **K)
    for i in range(felder+1): m.extr('Wood', rect(max(0, i*f-.09), y0+sockel, min(L, i*f+.09), y1-.025, .02, 1), -d*.5-.012, d*.5+.012, bevel=.02, seg=2, **K)
    ym = (y0+sockel+y1)/2+.02; h = y1-y0-sockel
    for i in range(felder):
        c = (i+.5)*f
        if i in fenster:
            r = min(f, h)*.29; B = dict(K); m.extr('Wood', circle(c, ym, r+.10, 28), -d*.5-.012, d*.5+.035, holes=[circle(c, ym, r, 24)], bevel=.025, seg=2, **B); m.extr('Lamp_Fenster', circle(c, ym, r+.02, 22), -d*.37, d*.37, bevel=.01, seg=1, **B)
            for q in (rect(c-r-.01, ym-.03, c+r+.01, ym+.03), rect(c-.03, ym-r-.01, c+.03, ym+r+.01)): m.extr('Wood', q, -d*.46, d*.46, bevel=.012, seg=1, **B) if q[0][0] < c-.1 else m.extr('Holz2', q, -d*.475, d*.475, bevel=.012, seg=1, **B)
            m.extr('Wood', rect(c-r-.16, ym-r-.24, c+r+.16, ym-r-.13, .03, 2), -d*.5-.012, d*.5+.13, bevel=.02, seg=2, **B)
        elif i in kreuz:
            for s in (-1, 1):
                a = add(O, add(mul(U, c-s*(f/2-.16)), (0, y0+sockel+.24, 0))); b = add(O, add(mul(U, c+s*(f/2-.16)), (0, y1-.26, 0))); D = norm(sub(b, a)); m.box('Holz2', mul(add(a, b), .5), (math.dist(a, b), .15, d*(.92 if s > 0 else .84)), .02, U=D, V=norm(cross(W, D)), W=W)

def schindeln(m, O, U, L, V, N, H, f1='Paint', f2='DachRot', reihe=.95, breite=.85, seed=1, d=.11, rand=(0, 0)):
    """Dachflaeche: O untere linke Ecke, U Traufe, V Fallrichtung aufwaerts. rand = Einzug je Hoehe (Walmdach)."""
    R = max(2, round(H/reihe)*(1 if m.lod == 0 else 1)) if m.lod < 2 else max(2, round(H/reihe/2)); z = random.Random(seed); q = H/R
    for r in range(R):
        t = r*q; a, b = rand[0]*t/H, L-rand[1]*t/H; P = add(add(O, mul(V, t)), mul(N, .03)); V2 = norm(add(V, mul(N, -.075))); N2 = norm(cross(U, V2)); N2 = N2 if dot(N2, N) > 0 else mul(N2, -1); l = q*1.22 if r < R-1 else q*1.0
        P = add(P, mul(N2, .075*q))
        if m.lod: m.extr((f1, f2)[r % 2]+'_Schindelfeld', [(a, 0), (b, 0), (b-rand[1]/H*l, l), (a+rand[0]/H*l, l)], 0, d, P, U, V2, N2, bevel=.035, seg=1); continue
        k = max(1, round((b-a)/breite)); w = (b-a)/k; e = [a]+[a+w*(i+(.5 if r % 2 else 0)) for i in range(0 if r % 2 else 1, k)]+[b]
        for x0, x1 in zip(e, e[1:]):
            u = min(.30, (x1-x0)*.42); ka = rand[0]/H*l if x0 == a else 0; kb = rand[1]/H*l if x1 == b else 0
            if x1-x0-ka-kb < .1: ka, kb = min(ka, (x1-x0)*.45), min(kb, (x1-x0)*.45)
            m.extr((f1 if z.random() < .72 else f2)+'_Schindel', fillet([(x0+.012, z.uniform(-.035, .02), u if not ka else .02), (x1-.012, z.uniform(-.035, .02), u if not kb else .02), (x1-.012-kb, l, .02), (x0+.012+ka, l, .02)], 0, 4), 0, d+z.uniform(-.012, .02), P, U, V2, N2, bevel=.032, seg=2, crease=50)

def schnee(m, c, r, h, seed=0, U=X, N=Y):
    """Schneepolster auf der Flaeche mit Normale N"""
    z = random.Random(seed); n = _n(18, 9); V = norm(cross(N, U)); ph = [z.uniform(0, 6.28) for _ in range(3)]; R = []; r = r if isinstance(r, tuple) else (r, r)
    for y, q in ((-.35, .97), (.15, 1.0), (.55, .90), (.85, .62), (1.0, .22)):
        R.append([add(c, add(add(mul(U, r[0]*g*math.cos(a)), mul(V, r[1]*g*math.sin(a))), mul(N, h*y))) for a in (2*math.pi*j/n for j in range(n)) for g in (q*(1+.13*math.sin(2*a+ph[0])+.09*math.sin(3*a+ph[1])),)])
    m.loft('Snow', R, 70)
from cozykit import _n
def zapfen(m, a, b, n, l=.45, seed=0):
    if not m.bis(1): return
    z = random.Random(seed)
    for i in range(n if m.lod == 0 else n//2):
        p = add(a, mul(sub(b, a), (i+z.uniform(.2, .8))/(n if m.lod == 0 else n//2))); h = l*z.uniform(.4, 1); r = .045+.06*h; m.lathe('Ice', [(0, -.06), (r, -.06), (r*.9, .03), (r*.45, h*.55), (0, h)], p, (0, -1, 0), 9, 80)

def laterne(m, k, eltern, at, s=1., phase=0., achse=X, kette=.35):
    """haengt am Knoten k, pendelt im Clip Leben"""
    c = m.cur; m.node(k, eltern, at); S = lambda v: v*s; y = -kette*s
    m.tube('Trim', [(0, S(.03), 0), (0, y, 0)], S(.016), 7); m.lathe('Trim', [(0, 0), (S(.05), 0), (S(.19), S(-.13)), (S(.20), S(-.16)), (0, S(-.16))], (0, y, 0), Y, 14, 40)
    m.lathe('Lamp', [(0, S(-.15)), (S(.135), S(-.15)), (S(.15), S(-.28)), (S(.12), S(-.42)), (0, S(-.42))], (0, y, 0), Y, 14, 60); m.lathe('Trim', [(0, S(-.41)), (S(.16), S(-.41)), (S(.16), S(-.455)), (S(.05), S(-.48)), (0, S(-.51))], (0, y, 0), Y, 14, 40)
    for i in range(4 if m.lod < 2 else 0): a = math.pi*(i/2+.25); m.tube('Trim', [(S(.155)*math.cos(a), y+S(-.15), S(.155)*math.sin(a)), (S(.155)*math.cos(a), y+S(-.42), S(.155)*math.sin(a))], S(.012), 6)
    pendelt(m, k, achse, .085, 4, phase); m.use(c)

def rauch(m, k, eltern, at, s=1., n=4, perioden=2, wind=(.5, 0, -.25)):
    c = m.cur
    for i in range(n):
        q = f'{k}_{i}'; m.node(q, eltern, at); m.ball('Snow', (0, 0, 0), (.42*s, .36*s, .42*s), 14, 8); m.ball('Snow', (.26*s, .06*s, .1*s), .27*s, 10, 6) if m.lod == 0 else None
        ph = i/n; g = lambda t: (lambda e: (e, e, e))(max(.001, math.sin(math.pi*min(1, t*1.02))**.7*(.45+.75*t)))
        zyklus(m, q, 'scale', lambda t: g(t) if 0 < t < .97 else (.001,)*3, perioden, ph); zyklus(m, q, 'translation', lambda t: (at[0]+wind[0]*s*t*t*2.2, at[1]+s*2.9*t, at[2]+wind[2]*s*t*t*2.2), perioden, ph)
    m.use(c)

def kamin(m, k, eltern, x, z, y0, y1, s=1.):
    n = max(2, round((y1-y0)/.34)); r = .42*s; q = random.Random(int(abs(x*10)))
    if m.lod == 0:
        for i in range(n):
            y = y0+(y1-y0)*i/n; h = (y1-y0)/n
            for a in range(4):
                A = ((1, 0, 0), (0, 0, 1), (-1, 0, 0), (0, 0, -1))[a]; B = cross(Y, A); o = .5 if i % 2 else -.5; w = r*1.0
                m.box(('Stone', 'Fels', 'StoneDark')[q.randrange(3)], add((x, y+h/2, z), add(mul(A, r-.09*s), mul(B, o*.18*s))), (.2*s, h-.02, 2*r-.2*s), .04*s, U=A, V=Y, W=B, seg=2, cs=2)
        wuerfel(m, 'StoneDark', (x-r+.1*s, y0, z-r+.1*s), (x+r-.1*s, y1-.05, z+r-.1*s), .02)
    else: wuerfel(m, 'Stone', (x-r, y0, z-r), (x+r, y1, z+r), .05)
    m.extr('Paint', rect(x-r-.10*s, z-r-.10*s, x+r+.10*s, z+r+.10*s, .10*s, 4), y1-.03, y1+.17*s, (0, 0, 0), X, Z, Y, [circle(x, z, r*.66, 20)], .04*s, 3); m.disc('Glow', (x, y1-.02, z), Y, r*.7, .07*s, .01, 18)
    rauch(m, k, eltern, (x, y1+.35*s, z), s*.95)

def zahnrad(m, mat, O, A, r, zahn=10, d=.22, loch=.30, speichen=5, phase=0.):
    U = norm(cross(A, Y if abs(A[1]) < .9 else X)); V = cross(A, U); U, V = add(mul(U, math.cos(phase)), mul(V, math.sin(phase))), add(mul(V, math.cos(phase)), mul(U, -math.sin(phase))); p = []; h = r*.20; n = zahn
    for i in range(n):
        for f, q in ((-.27, r-h), (-.17, r), (.17, r), (.27, r-h)): a = 2*math.pi*(i+f)/n; p.append((q*math.cos(a), q*math.sin(a), .035*r if q == r else .02*r))
    ho = [circle((r-h)*.56*math.cos(a), (r-h)*.56*math.sin(a), r*.155, 14) for a in (2*math.pi*(i+.5)/speichen for i in range(speichen))] if m.bis(1) else []
    m.extr(mat+'_Email', fillet(p, 0, 2), -d/2, d/2, O, U, V, A, ho, .035*r, 2); m.disc('Trim', add(O, mul(A, d/2-.02)), A, r*loch*.62, .07, .02, 20); m.disc('Brass', add(O, mul(A, d/2+.03)), A, r*loch*.32, .05, .015, 16)

def lavatopf(m, k, eltern, at, s=1., haken=True):
    """Gusseiserner Kessel auf Feuerstelle. Bewegt: {k}_Spiegel, {k}_Blase_0..6, {k}_Spritzer_0..3, {k}_Glut."""
    c = m.cur; S = lambda *v: tuple(q*s for q in v) if len(v) > 1 else v[0]*s; m.node(k, eltern, at); z = random.Random(5)
    n = 11 if m.lod < 2 else 7
    for i in range(n):
        a = 2*math.pi*i/n; r = 1.02+z.uniform(-.03, .05); m.box(('Stone', 'Fels', 'StoneDark')[z.randrange(3)], S(r*math.cos(a), .15, r*math.sin(a)), S(.36, .36+z.uniform(-.04, .08), .53 if n == 11 else .85), S(.10), U=(math.cos(a), 0, math.sin(a)), V=Y, W=(-math.sin(a), 0, math.cos(a)), seg=3, cs=3)
    m.lathe('Dark', [(0, S(-.02)), (S(.95), S(-.02)), (S(.95), S(.09)), (0, S(.12))], (0, 0, 0), Y, 24)
    for i in range(5): a = 1.2566*i+.3; strebe(m, S(.15*math.cos(a), .16, .15*math.sin(a)), S(.74*math.cos(a), .17+.03*(i % 2), .74*math.sin(a)), S(.15), S(.15), 'WoodDark')
    m.node(k+'_Glut', k, (0, S(.20), 0))
    for i in range(6 if m.lod < 2 else 3): a = 1.047*i; m.ball('Lava' if i % 2 else 'LavaHell', S(.36*math.cos(a), 0, .36*math.sin(a)), S(.17, .13, .17), 10, 6)
    zyklus(m, k+'_Glut', 'scale', lambda t: (1+.05*math.sin(6.283*t), 1+.28*math.sin(6.283*t), 1+.05*math.sin(6.283*t)), 6, 0, 8); m.use(k)
    # Kessel: eine geschlossene Haut mit dickem Rand
    m.lathe('Basalt', [(0, S(.40)), (S(.34), S(.42)), (S(.66), S(.56)), (S(.88), S(.86)), (S(.93), S(1.18)), (S(.86), S(1.44)), (S(.80), S(1.54)), (S(.84), S(1.60)), (S(.98), S(1.62)), (S(1.02), S(1.68)), (S(.99), S(1.75)), (S(.80), S(1.76)), (S(.74), S(1.70)), (S(.74), S(1.40)), (0, S(1.38))], (0, 0, 0), Y, 40, 40)
    ring(m, 'Trim', (0, S(1.10), 0), Y, S(.90), S(.965), S(.12), 40)
    for i in range(8 if m.lod == 0 else 0): a = 2*math.pi*(i+.5)/8; m.ball('Steel', S(.965*math.cos(a), 1.16, .965*math.sin(a)), S(.045), 8, 5)
    for i in range(3): a = 2*math.pi*i/3+.5; m.tube('Trim', [S(.60*math.cos(a), .70, .60*math.sin(a)), S(.86*math.cos(a), .52, .86*math.sin(a)), S(.88*math.cos(a), .02, .88*math.sin(a))], S(.075), 10, S(.12))
    for q in (-1, 1): m.tube('Trim', [S(q*.80, 1.36, -.20), S(q*1.13, 1.36, -.20), S(q*1.13, 1.36, .20), S(q*.80, 1.36, .20)], S(.045), 9, S(.09))
    for a, l in ((-1.9, .52), (-1.25, .30), (.5, .40), (2.4, .58)):        # uebergelaufene Lava, liegt auf dem Rand auf
        e = (math.cos(a), math.sin(a)); m.tube('Lava', [S(.72*e[0], 1.70, .72*e[1]), S(.88*e[0], 1.775, .88*e[1]), S(1.03*e[0], 1.70, 1.03*e[1]), S(.945*e[0], 1.50, .945*e[1]), S(.965*e[0], 1.62-l, .965*e[1])], S(.062), 9, S(.07)); m.ball('Lava', S(.968*e[0], 1.60-l, .968*e[1]), S(.085, .115, .085), 12, 7)
    m.node(k+'_Spiegel', k, (0, S(1.60), 0)); N = _n(28, 12); R = [(.77, -.10), (.765, .0), (.62, .035), (.44, .015), (.24, .045), (.05, .03)]
    m.loft(lambda i, j: 'LavaHell' if (i in (2, 4) and math.sin(3*6.283*j/N+i) > -.1) or (i == 1 and math.sin(5*6.283*j/N) > .75) else 'Lava', [[S(r*math.cos(6.283*j/N), y+.02*math.sin(4*6.283*j/N+r*9), r*math.sin(6.283*j/N)) for j in range(N)] for r, y in R], 70)
    for x, y in ((.30, .34), (-.42, .10)): m.box('Basalt', S(x, .035, y), S(.25, .055, .19), S(.03), U=norm((1, .05, .4)), V=Y, W=norm((-.4, 0, 1)))
    zyklus(m, k+'_Spiegel', 'translation', lambda t: (0, S(1.60+.022*math.sin(6.283*t)), 0), 4, 0, 8)
    for i, (x, y, r, ph) in enumerate(((.05, -.30, .19, 0), (.38, -.12, .14, .37), (-.30, -.38, .13, .62), (-.12, .32, .20, .21), (-.52, -.08, .11, .83), (.46, .22, .13, .5), (.12, .05, .15, .74))):
        q = f'{k}_Blase_{i}'; m.node(q, k, S(x, 1.60, y)); m.ball('LavaHell' if i % 2 else 'Lava', (0, 0, 0), S(r), 14, 8); g = lambda t: .001 if t > .80 or t < .02 else (.25+.85*(t/.72)**.6 if t < .72 else 1.18+.6*(t-.72))
        zyklus(m, q, 'scale', lambda t: (g(t),)*3, 4, ph, 14); zyklus(m, q, 'translation', lambda t: S(x, 1.55+.13*min(1, t/.72), y), 4, ph, 14)
    for i, (a, ph) in enumerate(((.6, .1), (2.3, .45), (4.0, .7), (5.2, .9))):
        q = f'{k}_Spritzer_{i}'; m.node(q, k, S(0, 1.6, 0)); m.ball('LavaHell', (0, 0, 0), S(.062), 9, 6)
        zyklus(m, q, 'scale', lambda t: (1, 1, 1) if .03 < t < .62 else (.001,)*3, 3, ph, 16); zyklus(m, q, 'translation', lambda t: (lambda u: S((.18+.42*u)*math.cos(a), 1.62+3.1*u*(1-u), (.18+.42*u)*math.sin(a)))(min(1, t/.62)), 3, ph, 16)
    m.use(k)
    if haken: m.tube('Brass', [S(.30, 1.52, .30), S(.62, 2.35, .62)], S(.035), 9); m.ball('Wood', S(.63, 2.38, .63), S(.075), 10, 6); m.lathe('Brass', [(0, S(-.08)), (S(.13), S(-.05)), (S(.16), S(.04)), (S(.13), S(.05)), (0, S(.0))], S(.28, 1.55, .28), Y, 14, 50)
    m.use(c)

def ikozellen(f):
    """Zellen der dualen Ikosaederteilung (f=1: 12, f=2: 42) als (Mitte, Eckenring) auf der Einheitskugel; Sechsecke wie die Spielkacheln."""
    g = (1+5**.5)/2; V = [norm(p) for p in ((-1, g, 0), (1, g, 0), (-1, -g, 0), (1, -g, 0), (0, -1, g), (0, 1, g), (0, -1, -g), (0, 1, -g), (g, 0, -1), (g, 0, 1), (-g, 0, -1), (-g, 0, 1))]
    F = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6), (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1)]
    if f == 2:
        M = {}; G = []
        def mid(a, b):
            k = (min(a, b), max(a, b))
            if k not in M: V.append(norm(add(V[a], V[b]))); M[k] = len(V)-1
            return M[k]
        for a, b, c in F: x, y, z = mid(a, b), mid(b, c), mid(c, a); G += [(a, x, z), (b, y, x), (c, z, y), (x, y, z)]
        F = G
    out = []
    for i, v in enumerate(V):
        C = [norm(add(add(V[a], V[b]), V[c])) for a, b, c in F if i in (a, b, c)]; e = norm(cross(v, Y if abs(v[1]) < .9 else X)); w = cross(v, e); C.sort(key=lambda p: math.atan2(dot(p, w), dot(p, e))); out.append((v, C))
    return out
def weltkugel(m, k, eltern, at, r, f=2, ring_n=24, neig=.38):
    """Planet als Fortschrittsanzeige. {k}_Eis_nn liegt auf der gruenen Kugel und schmilzt im Clip 'Fortschritt' der Reihe nach weg,
    {k}_Baum_nn waechst, {k}_Licht_nn leuchtet. {k} dreht sich im Clip 'Leben'. Grundpose: 0 Prozent."""
    c = m.cur; A = norm((math.sin(neig), math.cos(neig), 0)); m.node(k+'_Achse', eltern, at, rot=quat(Z, -neig)); m.node(k, k+'_Achse')
    m.ball('Himmel', (0, 0, 0), r*.985, 40 if f == 2 else 20, 20 if f == 2 else 10); Zl = ikozellen(f); st = norm((.15, .35, -1)); z = random.Random(3); land = lambda v: math.sin(2.6*v[0]+1.1)+math.sin(3.1*v[2]-.7*v[1])+.7*math.sin(4*v[1]+v[0]) > -.75
    Zl.sort(key=lambda q: -dot(q[0], st)+z.uniform(-.18, .18)); N = len(Zl)
    for i, (v, C) in enumerate(Zl):
        if land(v): m.use(k); m.loft('Moos' if i % 4 == 2 else 'Meadow', [[mul(norm(add(mul(v, 1-e), mul(p, e))), r*h) for p in C] for h, e in ((.90, 1.0), (1.005, .99), (1.022, .93), (1.026, .55), (1.028, .10))], 30)
        q = f'{k}_Eis_{i:02d}'; p0 = mul(v, r*.90); m.node(q, k, p0); R = []
        for h, e in ((.970, .970), (1.045, .965), (1.075, .89), (1.085, .55)): R.append([sub(mul(norm(add(mul(v, 1-e), mul(p, e))), r*h), p0) for p in C])
        if m.lod == 2: R = [R[0], R[1], R[3]]
        m.loft('Ice' if z.random() < .35 else 'Snow', R, 30); a = 100*(i+.02)/N; b = 100*(i+.98)/N
        m.swing('Fortschritt', q, 'scale', [0., a, b, 100.] if b < 99.9 else [0., a, 100.], [(1, 1, 1), (1, 1, 1), (.001,)*3, (.001,)*3][:4 if b < 99.9 else 3])
        if f == 2 and land(v) and i % 2 == 0:
            q = f'{k}_Baum_{i:02d}'; U = norm(cross(v, X if abs(v[0]) < .9 else Z)); W = cross(v, U); m.node(q, k, mul(v, r*1.012))
            for u, w, g in (((0, 0, 1.), (.55, .35, .7)) if m.lod < 2 else ((0, 0, 1.),)):
                o = add(mul(U, u*r*.13), mul(W, w*r*.13)); m.lathe('WoodDark', [(0, -.01*r), (.018*r, -.01*r), (.018*r, .05*r), (0, .05*r)], o, v, 7); m.lathe('Moss' if g == 1 else 'Meadow', [(0, .04*r*g), (.075*r*g, .045*r*g), (.045*r*g, .12*r*g), (.056*r*g, .125*r*g), (0, .24*r*g)], o, v, 9, 40)
            m.scl[q] = .001; m.swing('Fortschritt', q, 'scale', [0., b-.001, min(99.99, b+6), 100.], [(.001,)*3, (.001,)*3, (1, 1, 1), (1, 1, 1)])
    n = 8; m.swing(LEBEN, k, 'rotation', [T*i/n for i in range(n+1)], [quat(Y, -2*math.pi*i/n) for i in range(n+1)])
    # Haltebogen und Lichterring stehen still
    q = k+'_Achse'; m.use(q); m.tube('Brass', [(0, -1.16*r, 0), (0, 1.16*r, 0)], .030*r+.006, 10)
    P = [(0, -1.16*r*math.cos(a), 1.16*r*math.sin(a)) for a in (math.pi*i/(20 if m.lod == 0 else 10) for i in range((20 if m.lod == 0 else 10)+1))]; sweep(m, 'Brass', P, X, .13*r, .05*r, .4, n=2)
    for y in (-1, 1): m.ball('Accent', (0, y*1.20*r, 0), .075*r, 14, 8)
    if ring_n:
        q = k+'_Ring'; m.node(q, eltern, at); ring(m, 'Trim', (0, -.075*r, 0), Y, 1.27*r, 1.45*r, .15*r, 48)
        for i in range(ring_n):
            a = -math.pi/2+2*math.pi*(i+.5)/ring_n; d = (math.cos(a), 0, math.sin(a)); l = f'{k}_Licht_{i:02d}'; o = mul(d, 1.445*r); w = 2*math.pi*1.45*r/ring_n*.62
            m.box('Dark', o, (.05*r, .085*r, w+.02*r), .012*r, U=d, V=Y, W=cross(d, Y), seg=1); m.node(l, k+'_Ring', o); m.box('Mint', mul(d, .022*r), (.06*r, .065*r, w), .018*r, U=d, V=Y, W=cross(d, Y), seg=2); m.scl[l] = .001; m.use(q)
            t = 100*(i+1)/ring_n; m.swing('Fortschritt', l, 'scale', [0., t-.4, t-.001] if i == ring_n-1 else [0., t-.4, t, 100.], [(.001,)*3, (.001,)*3, (1, 1, 1), (1, 1, 1)][:3 if i == ring_n-1 else 4])
    m.use(c)

def spiegeln(m):
    """ganzes Modell an x=0 spiegeln (rechte Varianten)"""
    f = lambda p: (-p[0], p[1], p[2]); g = lambda q: (q[0], -q[1], -q[2], q[3])
    for n in m.nodes.values(): n['at'] = f(n['at']); n['prims'] = {a: [x for t in range(0, len(v), 3) for x in ((f(v[t][0]), f(v[t][1])), (f(v[t+2][0]), f(v[t+2][1])), (f(v[t+1][0]), f(v[t+1][1])))] for a, v in n['prims'].items()}
    m.rot = {k: g(q) for k, q in m.rot.items()}; m.anim = [(c, n, p, t, [f(v) if p == 'translation' else g(v) if p == 'rotation' else v for v in w]) for c, n, p, t, w in m.anim]; return m
K = dict(behalte=lambda p, n: n['name'].startswith('COL_'), leer=lambda p, n: 'nested door section' in n['name'], farbe=lambda a, p: 'collider_hidden')

def wimpel(m, k, eltern, at, h=2.4, l=1.25, f1='Accent', f2='Cream', phase=0.):
    c = m.cur; m.use(eltern); x, y, z = at; m.tube('Wood', [(x, y, z), (x, y+h, z)], .045, 9); m.ball('Brass', (x, y+h+.05, z), .085, 12, 8); w = .62; e = eltern; p = (x, y+h-.42, z)
    for i in range(3):
        q = f'{k}_{i}'; m.node(q, e, p); a, b = w*(1-i/3.2)/2, w*(1-(i+1)/3.2)/2; s = l/3
        m.loft((f1 if i % 2 == 0 else f2)+'_Stoff', [[(t, -r, -.018+.005*i), (t, r, -.018+.005*i), (t, r, .018-.005*i), (t, -r, .018-.005*i)] for t, r in ((-.02 if i else 0, a), (s, b))], 30); pendelt(m, q, Y, .16+.10*i, 4, phase-1.1*i, .25 if i == 0 else 0); e = q; p = (s, 0, 0)
    m.use(c)
def dielen(m, x0, x1, z0, z1, y, laengs='z', b=.5, h=.09, stueck=4.6, seed=1, farben=('Wood', 'Holz2', 'Wood', 'WoodDark')):
    """Dielenboden, Oberkante exakt y"""
    q = random.Random(seed); u0, u1, v0, v1 = (x0, x1, z0, z1) if laengs == 'z' else (z0, z1, x0, x1); n = max(1, round((u1-u0)/(b*(1, 1.6, 3.2)[m.lod]))); w = (u1-u0)/n
    for i in range(n):
        k = max(1, round((v1-v0)/stueck)) if m.lod == 0 else 1; e = [v0]+[v0+(v1-v0)*(j+q.uniform(-.25, .25))/k for j in range(1, k)]+[v1]
        for a, c in zip(e, e[1:]):
            A, B = (u0+i*w+.008, a+.006), (u0+(i+1)*w-.008, c-.006); f = farben[q.randrange(len(farben))]
            p = ((A[0], y-h, A[1]), (B[0], y, B[1])) if laengs == 'z' else ((A[1], y-h, A[0]), (B[1], y, B[0])); wuerfel(m, f, *p, .014 if m.lod < 2 else .001, seg=1, cs=1)
def fass(m, x, y, z, r=.30, h=.78, f='Wood', reif_='Trim'):
    m.lathe(f, [(0, 0), (r*.84, 0), (r*.95, h*.25), (r, h*.5), (r*.95, h*.75), (r*.84, h), (r*.74, h), (r*.74, h-.05), (0, h-.05)], (x, y, z), Y, 22, 40)
    for t in (.14, .80): ring(m, reif_, (x, y+h*t, z), Y, r*.88, r*.965, h*.075, 22, .004)
def kiste(m, x, y, z, s=.6, dreh=0., f='Wood'):
    U = (math.cos(dreh), 0, math.sin(dreh)); W = cross(U, Y); c = (x, y+s/2, z); m.box(f, c, (s*.94, s*.94, s*.94), .02, U=U, V=Y, W=W, seg=1)
    for a in (-1, 1):
        for b in (-1, 1):
            m.box('Holz2', add(c, add(mul(U, a*s*.44), mul(W, b*s*.44))), (s*.14, s, s*.14), .015, U=U, V=Y, W=W, seg=1, cs=1)
            for A, B in ((U, W), (W, U)): m.box('Holz2', add(c, add((0, a*s*.435, 0), mul(B, b*s*.447))), (s*.76, s*.13, s*.12), .012, U=A, V=Y, W=norm(cross(A, Y)), seg=1, cs=1)
def collider(m, name, a, b):
    m.node(name, None, (0, 0, 0)); c = m.cur; p = [(x, y, z) for x in (a[0], b[0]) for y in (a[1], b[1]) for z in (a[2], b[2])]
    for q, n in (((0, 1, 3, 2), (-1, 0, 0)), ((4, 6, 7, 5), (1, 0, 0)), ((0, 4, 5, 1), (0, -1, 0)), ((2, 3, 7, 6), (0, 1, 0)), ((0, 2, 6, 4), (0, 0, -1)), ((1, 5, 7, 3), (0, 0, 1))): m.quad('collider_hidden', tuple(p[i] for i in q), (n,)*4)
