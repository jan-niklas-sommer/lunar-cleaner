"""Homebase: Blockhaus auf Natursteinsockel. Eingangshalle mit Erdball (Fortschritt), Kamin, offene Kueche, Schlafzimmer, Galerie.
Boden 12x14 auf 2,80 m, Rampe, Dachunterkante der hinteren Raeume, Werkbank, Lampenanker und Startplaetze wie E81. python -B base/build.py [--lod N]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from haus import *
from cozykit import _n
from geo import welt, grenzen
H = 2.8; VZ, HZ, SX, MZ = -5.40, 6.82, 5.82, 2.90            # Vorderwand, Rueckwand, Seitenwand, Beginn der hinteren Raeume
roof = lambda x: 10.35-.8*abs(x)                             # Dachmitte
def gelaender():
    D = {}
    for p, a, t in welt(os.path.join(ALT, 'base/models/homebase_lod0.glb')):
        if p.startswith(('Rail handgrip', 'Rail post')): D.setdefault(p, []).append((p, a, t))
    return [(p, lo, hi) for p, l in D.items() for lo, hi in [grenzen(l)] if (lo[2]+hi[2])/2 < -6.9]
GEL = gelaender()
def sockel(m):
    z = random.Random(8); wuerfel(m, 'StoneDark', (-5.93, -.32, -6.93), (5.93, 2.60, 6.93), .05, seg=1); n = 5; h = 2.86/n; vor = lambda i: .06+.40*(1-i/(n-1))**1.4
    for i in range(n):
        y0 = -.30+i*h; v = vor(i)
        for O, U, W, L in (((-6.0, 0, 7.0), X, Z, 12.0), ((-6.0, 0, -7.0), Z, (-1, 0, 0), 14.0), ((6.0, 0, -7.0), Z, X, 14.0)): steinreihe(m, O, U, W, -v+.04 if U == Z else -v-.09, L+(v-.04 if U == Z else v+.09), y0+(.009 if U == Z else 0), y0+h-(.009 if U == Z else 0), v, z)
        for a, b in ((-6.09-v, -1.98), (1.98, 6.09+v)): steinreihe(m, (0, 0, -7.0), X, (0, 0, -1), a, b, y0, y0+h, v, z)
    for a, b in (((-6.12, 2.54, -7.12), (-5.80, H, 7.12)), ((5.80, 2.54, -7.12), (6.12, H, 7.12)), ((-5.80, 2.54, 6.80), (5.80, H, 7.12)), ((-5.80, 2.54, -7.12), (-2.0, H, -6.80)), ((2.0, 2.54, -7.12), (5.80, H, -6.80)), ((-2.0, 2.54, -7.0), (2.0, H, -6.80))): wuerfel(m, 'Holz2', a, b, .04, seg=2)
    # Kellertuer neben der Rampe
    P = [(3.35, -.3)]+[(4.05+.70*math.cos(a), 1.15+.70*math.sin(a)) for a in (math.pi-math.pi*i/_n(12, 5) for i in range(_n(12, 5)+1))]+[(4.75, -.3)]; I = [(4.05+(x-4.05)*.80, y if y < 0 else 1.15+(y-1.15)*.80) for x, y in P]
    m.extr('Fels', P, 6.7, 7.62, (0, 0, 0), X, Y, (0, 0, -1), bevel=.06, seg=2); m.extr('Tank', I, 7.55, 7.66, (0, 0, 0), X, Y, (0, 0, -1), bevel=.02, seg=1)
    for y in (.35, 1.05): wuerfel(m, 'Trim', (3.52, y, -7.70), (4.40, y+.09, -7.63), .015, seg=1)
    m.ball('Brass', (4.44, .72, -7.70), .055, 10, 7)
def rampe(m):
    a, b = (0, H, -7.0), (0, -.10, -17.0); V = norm(sub(b, a)); L = math.dist(a, b); N = norm(cross(V, X)); N = N if N[1] > 0 else mul(N, -1); n = (34, 17, 8)[m.lod]; z = random.Random(6)
    m.extr('StoneDark', [(6.9, -.32), (6.9, 2.52), (15.9, -.07), (15.9, -.32)], -1.72, 1.72, (0, 0, 0), (0, 0, -1), Y, X, bevel=.02, seg=1)
    for i in range(5):                                                      # gemauerte Wangen, oben unter der Rampe abgetreppt
        y0 = -.30+i*.50; e = 7.0+(2.50-(y0+.50))/.29
        if e > 7.5: [steinreihe(m, (s*1.78, 0, 0), (0, 0, -1), (s, 0, 0), 7.02, e, y0, y0+.50, .08, z, .4, 1.05) for s in (-1, 1)]
    for s in (-1, 1): m.extr('WoodDark', rect(min(s*1.66, s*1.94), 0, max(s*1.66, s*1.94), L-.12), -.25, -.075, a, X, V, N, bevel=.02, seg=1)
    for i in range(n): q = L/n; m.extr(('Wood', 'Holz2')[i % 2] if i % 4 else 'Mustard', rect(-1.995, i*q+.012, 1.995, (i+1)*q-.012, .03, 1), -.085, 0, a, X, V, N, bevel=.016, seg=1)
    for p, lo, hi in GEL:
        c = [(u+v)/2 for u, v in zip(lo, hi)]
        if 'post' in p: wuerfel(m, 'Wood', (c[0]-.055, lo[1]-.02, c[2]-.055), (c[0]+.055, hi[1]-.10, c[2]+.055), .018, seg=1); wuerfel(m, 'Accent', (c[0]-.07, hi[1]-.12, c[2]-.07), (c[0]+.07, hi[1], c[2]+.07), .025) if m.lod < 2 else None; continue
        lx = hi[0]-lo[0] > hi[2]-lo[2]; sl = not lx and hi[1]-lo[1] > .2; q = .045
        A, B = ((lo[0]-q, hi[1]-.05, c[2]), (hi[0]+q, hi[1]-.05, c[2])) if lx else ((c[0], (lo[1] if sl else hi[1]-.10)+.05, lo[2]-q), (c[0], hi[1]-.05, hi[2]+q)); tau(m, A, B)
def tau(m, A, B):
    strebe(m, A, B, .085, .085, 'Cream', Y); g = lambda t, d: add(add(A, mul(sub(B, A), t)), (0, d, 0)); k = (6, 3, 2)[m.lod]
    for d in ((-.42, -.70) if m.lod < 2 else (-.55,)): m.tube('Shade', [g(i/k, d-.32*(i/k)*(1-i/k)) for i in range(k+1)], .024, 7)
def boden(m):
    dielen(m, -5.79, 5.79, -6.79, 6.79, H, seed=1, b=.46); m.extr('WoodDark', rect(-5.9, -6.9, 5.9, 6.9), 2.60, 2.735, (0, 0, 0), X, Z, Y, bevel=.02, seg=1)
def waende(m):
    T = lambda z: z-VZ; tor = (T(-3.95), T(-1.95), H, 4.98)
    F = [(SX-1.45, SX+1.45, H, 5.20)]+[(u-.625, u+.625, 3.55, 4.85) for u in (SX-3.72, SX+3.72)]; blockwand(m, (-SX, 0, VZ), X, 2*SX, H, 5.5, 0, F, seed=1); rahmen(m, (-SX, 0, VZ), X, (0, 0, -1), SX-1.45, SX+1.45, H, 5.20, 'WoodDark', .56, .20, False)
    for u in (SX-3.72, SX+3.72): fenster(m, (-SX, 0, VZ), X, (0, 0, -1), u, 3.55, 1.25, 1.30, kasten=True)
    B = [(u-.625, u+.625, 3.55, 4.85) for u in (SX-3.75, SX+3.62)]; blockwand(m, (-SX, 0, HZ), X, 2*SX, H, 5.5, 0, B, seed=2); [fenster(m, (-SX, 0, HZ), X, Z, u, 3.55, 1.25, 1.30, kasten=True) for u in (SX-3.75, SX+3.62)]
    for s in (-1, 1):
        O, W = (s*SX, 0, VZ), (s, 0, 0); fz = (T(.75), T(4.95 if s > 0 else 5.55)); blockwand(m, O, Z, HZ-VZ, H, 5.4, 1, [tor]+[(u-.5, u+.5, 3.72, 4.84) for u in fz], seed=4+s); rahmen(m, O, Z, W, *tor, 'WoodDark', .54, .18, False)
        for u in fz: fenster(m, O, Z, W, u, 3.72, 1.0)
        n = 'L' if s < 0 else 'R'                                            # Seitentueren zu Werkstatt und Hangar, geschlossen
        for i, z_ in enumerate((-3.86, -2.04)): blatt(m, f'Seitentuer_{n}_{i}', 'Ground', (s*SX, H+.02, z_), .90, 2.08, quat(Y, -math.pi/2), 'Tank', 1 if i == 0 else -1)
        for z_ in (-3.95, -1.95): m.box('Holz2', (s*(SX+.33), 5.24, z_), (.42, .12, .12), .02, seg=1)
        m.box('Mustard', (s*(SX+.36), 5.33, -2.95), (.60, .09, 2.5), .03)
    for i, s in enumerate((-1, 1)): blatt(m, f'Haustuer_{i}', 'Ground', (s*1.33, H+.02, VZ+.20), 1.26, 2.30, quat(Y, s*1.72), 'Accent', -s)
    for z_, k in ((VZ, 1), (HZ, -1)):                                         # Giebel aus kuerzer werdenden Hoelzern
        w = lambda y: (SX-(roof(0)-.10-y)/.8, SX+(roof(0)-.10-y)/.8); o = [('o', SX, 7.55, .85)]; blockwand(m, (-SX, 0, z_), X, 2*SX, 5.62, 10, 0, o, weite=w, seed=9+k); W = (0, 0, -k); m.extr('Putz', [(-5.72, 5.43), (5.72, 5.43), (0, 9.95)], -.065, .065, (0, 0, z_), X, Y, Z, [circle(0, 7.55, .86, 30)], .008, 1); rundfenster(m, (0, 0, z_), X, W, 0, 7.55, .85)
def dach(m):
    m.node('Dach', 'Ground'); Z0, Z1, E = -7.55, 7.45, 6.46; hl = lambda x, d=0: (x, roof(x)+d)
    for s in (-1, 1):
        V_ = norm((-s, .8, 0)); N = norm((s*.8, 1, 0)); o = (s*E, roof(E), Z0); L = E*math.sqrt(1.64); K = dict(O=o, U=Z, V=V_, W=N); m.extr('WoodDark', rect(0, 0, Z1-Z0, L-.02), -.08, .08, bevel=.02, seg=1, **K)
        k = (9, 9, 5)[m.lod]
        for i in range(k): m.extr(('Holz2', 'Wood')[i % 2], rect(.03, L*i/k+.012, Z1-Z0-.03, L*(i+1)/k-.012-(.12 if i == k-1 else 0)), -.125, -.06, bevel=.012, seg=1, **K)
        for i in range(9): z = -7.28+i*1.80; p, q = (s*(E-.15), roof(E-.15)-.20, z), (s*.10, roof(.10)-.20, z); strebe(m, p, q, .15, .17, 'WoodDark', Z)
        schindeln(m, (s*E, roof(E)+.10, Z1 if s > 0 else Z0), (0, 0, -s), Z1-Z0, V_, N, L-.05, 'Mustard', 'DachSenf', 1.02, 1.02, 31+s, .11)
        for z in (Z0-.03, Z1+.03): strebe(m, (s*(E+.06), roof(E+.06)+.02, z), (0, roof(0)+.10, z), .36, .16, 'Cream', Z)
        strebe(m, (s*(E+.05), roof(E)-.02, Z0), (s*(E+.05), roof(E)-.02, Z1), .20, .13, 'Accent'); zapfen(m, (s*(E+.05), roof(E)-.10, Z0+.3), (s*(E+.05), roof(E)-.10, Z1-.3), 30, .46, 7+s)
        for i, (x, z, r) in enumerate(((5.2, -5.6, (1.2, .6)), (2.2, -1.0, (1.5, .55)), (4.9, .7, (.9, .5)), (1.7, 5.2, (1.2, .6)), (5.3, 5.9, (.9, .45)))): schnee(m, (s*x, roof(x)+.26, z+.5*s), r, .20, i+5*s, Z, N)
        for z in (-2.35, 3.15): gaube(m, s, z, lambda x: roof(x)+.02)
        wuerfel(m, 'Wood', (s*SX-.15, 5.40, -7.35), (s*SX+.15, 5.62, 7.2), .04)
    m.tube('Cream', [(0, roof(0)+.24, Z0-.12), (0, roof(0)+.24, Z1+.12)], .20, 12); [m.ball('Brass', (0, roof(0)+.24, z), .27, 14, 9) for z in (Z0-.16, Z1+.16)]; wuerfel(m, 'WoodDark', (-.16, roof(0)-.42, Z0+.1), (.16, roof(0)-.12, Z1-.1), .03)
    # Bundbalken der Halle frei neben dem Erdball, Ziergiebel ueber der Veranda
    for z in (-4.55, 1.35): wuerfel(m, 'Wood', (-5.75, 5.44, z-.14), (5.75, 5.72, z+.14), .04); [strebe(m, (s*2.6, 5.70, z), (s*1.0, roof(1.0)-.24, z), .18, .16, 'Holz2', Z) for s in (-1, 1)]
    for s in (-1, 1): wuerfel(m, 'Holz2', (s*2.1-.08, 5.68, -4.62), (s*2.1+.08, 5.84, 1.42), .025)
    z = -7.16; wuerfel(m, 'Wood', (-6.05, 5.24, z-.15), (6.05, 5.54, z+.15), .04); wuerfel(m, 'Wood', (-.13, 5.5, z-.12), (.13, roof(0)-.2, z+.12), .03)
    for s in (-1, 1): strebe(m, (s*4.6, 5.5, z), (s*2.35, roof(2.35)-.22, z), .18, .18, 'Holz2', Z); strebe(m, (0, 7.75, z), (s*1.75, roof(1.75)-.20, z), .18, .18, 'Holz2', Z)
    m.use('Ground')
def veranda(m):
    for s in (-1, 1):
        for x, w in ((5.65, .30), (2.36, .24)):
            wuerfel(m, 'Wood', (s*x-w/2, H-.03, -6.80-.0*w), (s*x+w/2, 5.30, -6.80+w), .035); wuerfel(m, 'Trim', (s*x-w/2-.03, 4.95, -6.83), (s*x+w/2+.03, 5.07, -6.77+w), .02)
            for d in ((-1, 1) if x < 3 else (-s,)): strebe(m, (s*x+d*.09, 4.62, -6.72), (s*x+d*.72, 5.26, -6.98), .14, .14, 'Holz2')
        tau(m, (s*5.98, H+1.0, -6.95), (s*5.98, H+1.0, -5.62)); wuerfel(m, 'Wood', (s*5.98-.055, H-.03, -5.66), (s*5.98+.055, H+1.0, -5.55), .018, seg=1)
        laterne(m, f'Laterne_{(s+1)//2}', 'Ground', (s*2.36, 5.26, -7.16), .82, s, X, .10); laterne(m, f'Laterne_{2+(s+1)//2}', 'Ground', (s*3.95, 5.28, -7.16), .82, s+2, X, .10)
    O = (0, 6.36, -7.42); U, V_, W = X, Y, (0, 0, -1); m.extr('Wood', rect(-1.95, -.55, 1.95, .55, .30, 7), -.16, .06, O, U, V_, W, bevel=.035, seg=3); m.extr('Cream', rect(-1.80, -.41, 1.80, .41, .22, 7), 0, .085, O, U, V_, W, bevel=.015, seg=2)
    if m.bis(1): flake(m, add(O, mul(W, .085)), U, V_, W, 2.5, 0)
    for s in (-1, 1): m.tube('Trim', [(s*1.5, 5.45, -7.34), (s*1.5, 5.95, -7.34)], .05, 8); q = f'Zahnrad_{"L" if s < 0 else "R"}'; m.tube('Brass', [add(O, (s*1.86, 0, 0)), add(O, (s*1.86, 0, -.26))], .06, 10); m.node(q, 'Ground', add(O, (s*1.95, 0, -.20))); zahnrad(m, 'Tank' if s < 0 else 'Accent', (0, 0, 0), W, .52, 10, .13); dreht(m, q, Z, s*2); m.use('Ground')
    # Lavatopf rechts, Bank und Brennholz links
    lavatopf(m, 'Lavatopf', 'Ground', (4.45, H, -6.22), .46); collider(m, 'COL_Lavatopf', (3.86, H, -6.8), (5.04, 3.75, -5.66)); m.use('Ground')
    holzstapel(m, -4.75, H-.01, -5.88, 8, 5); wuerfel(m, 'WoodDark', (-5.62, H-.01, -6.08), (-5.54, H+.95, -5.68), .015, seg=1); wuerfel(m, 'WoodDark', (-3.96, H-.01, -6.08), (-3.88, H+.95, -5.68), .015, seg=1)
    wuerfel(m, 'Mustard_Stoff', (-1.05, H-.02, -6.35), (1.05, H+.012, -5.72), .008, seg=1); wuerfel(m, 'Accent_Stoff', (-.93, H-.01, -6.24), (.93, H+.020, -5.83), .006, seg=1)
def halle(m):
    # Teppichrund, Podest und Erdball mit Lichterring
    c = (0, 4.80, -1.25); r = 1.10
    for a, h, f in ((2.05, .010, 'Mustard'), (1.88, .016, 'Cream'), (1.62, .022, 'Tank'), (1.18, .028, 'Cream'), (1.02, .034, 'Accent')): m.lathe(f+'_Stoff', [(0, h-.050), (a, h-.050), (a, h-.004), (a-.01, h), (0, h)], (0, H, c[2]), Y, 48, 40)
    m.lathe('Stone', [(0, 0), (.80, 0), (.82, .06), (.76, .16), (.60, .20), (.50, .30), (.48, .42), (0, .42)], (0, H, c[2]), Y, 36, 32); ring(m, 'Brass', (0, H+.32, c[2]), Y, .46, .56, .10, 32); m.lathe('Mustard', [(0, .40), (.52, .40), (.56, .45), (.52, .51), (.30, .57), (.20, .66), (0, .66)], (0, H, c[2]), Y, 30, 40)
    m.tube('Brass', [(0, H+.60, c[2]), (-1.18*r*math.sin(.38), c[1]-1.18*r*math.cos(.38), c[2])], .075, 12); weltkugel(m, 'Weltkugel', 'Ground', c, r, 2, 24); m.use('Ground')
    for i in range(4): a = math.pi*(i/2+.25); d = (math.cos(a), 0, math.sin(a)); m.tube('Brass', [add(mul(d, .46), (0, H+.46, c[2])), add(mul(d, 1.30), (0, H+.80, c[2])), add(mul(d, 1.36*r), (0, c[1]-.08, c[2]))], .045, 9, .3)
    for s, k in ((-1, 'Anzeige_Weltkugel'), (1, 'Anzeige_Weltkugel_Halle')):      # Pultschilder: Platz fuer die Prozentzahl
        W = norm((0, .45, s)); V_ = norm((0, 1, -s*.45)); U = cross(V_, W); o = (0, H+.34, c[2]+s*.72); m.extr('Holz2', rect(-.40, -.17, .40, .17, .07, 5), -.12, .03, o, U, V_, W, bevel=.02, seg=2); m.extr('Screen', rect(-.34, -.115, .34, .115, .05, 5), 0, .038, o, U, V_, W, bevel=.004, seg=1); m.node(k, 'Ground', add(o, mul(W, .045))); m.use('Ground')
    for s in (-1, 1): m.tube('Trim', [(s*2.1, 5.70, -2.52), (s*2.1, 5.27, -2.52)], .022, 7); m.lathe('Brass', [(0, 5.29), (.10, 5.29), (.26, 5.22), (.27, 5.19), (.22, 5.19), (0, 5.23)], (s*2.1, 0, -2.52), Y, 26, 50); m.lathe('Lamp', [(0, 5.235), (.10, 5.235), (.13, 5.19), (.09, 5.13), (0, 5.11)], (s*2.1, 0, -2.52), Y, 18, 70)
    # Leseecke rechts, Esstisch links, Garderobe
    regal(m, (5.44, 0, MZ-.13), (-1, 0, 0), (0, 0, -1), 2.05, 2.05, H-.01); sessel(m, 4.75, 1.15, H-.005, -2.0); sessel(m, 4.85, -.45, H-.005, -1.35, 'Tank'); tisch(m, 4.98, .36, H-.005, .27, .52); becher(m, 4.93, H+.513, .32)
    tisch(m, -4.0, .30, H-.005, .66); [hocker(m, -4.0+.98*math.cos(a), .30+.98*math.sin(a), H-.005, f) for a, f in ((.6, 'Accent'), (2.5, 'Mustard'), (4.4, 'Tank'))]; becher(m, -3.72, H+.753, .12, 'Tank', 1.2); becher(m, -4.25, H+.753, .52, 'Accent', 1.2); m.lathe('Cream', [(0, 0), (.10, 0), (.21, .05), (.20, .06), (.09, .02), (0, .02)], (-4.02, H+.752, .28), Y, 20, 60); [m.ball('Wood', (-4.02+x, H+.815, .28+z), (.085, .05, .055), 10, 6) for x, z in ((-.05, .04), (.06, -.03), (.0, -.08))]
    wuerfel(m, 'Holz2', (-5.66, 4.42, -5.0), (-5.46, 4.58, -4.15), .02) ; [m.tube('Brass', [(-5.48, 4.47, z), (-5.36, 4.45, z), (-5.33, 4.52, z)], .014, 7) for z in (-4.88, -4.58, -4.28)]
    for z, f in ((-4.88, 'Orange'), (-4.28, 'Violet')): m.box(f+'_Stoff', (-5.35, 4.08, z), (.16, .74, .26), .07, seg=3); m.box('Cream', (-5.35, 3.74, z), (.175, .09, .275), .03)
    wuerfel(m, 'WoodDark', (-5.60, H-.01, -5.02), (-5.20, H+.10, -4.12), .02, seg=1); [m.box('Leather', (-5.38, H+.20, z), (.14, .24, .12), .04) or m.box('Sole', (-5.33, H+.115, z), (.28, .06, .13), .02) for z in (-4.86, -4.68, -4.42, -4.24)]
    kiste(m, 5.15, H-.01, -4.72, .62, .1, 'Mustard'); kiste(m, 5.14, H+.60, -4.72, .42, .5); fass(m, 4.52, H-.01, -4.86, .27, .72)
    # Leiter zur Galerie
    A, B = (-4.60, H-.01, 1.92), (-4.60, 6.25, 2.72); [strebe(m, add(A, (s*.24, 0, 0)), add(B, (s*.24, 0, 0)), .07, .09, 'Wood', X) for s in (-1, 1)]; [m.tube('Holz2', [add(add(A, mul(sub(B, A), t)), (s*.25, 0, 0)) for s in (-1, 1)], .025, 8) for t in [(i+1)/10 for i in range(9)]]
def kaminblock(m):
    z0 = 4.00; w = 1.22; n = _n(16, 6); A = [(.56*math.cos(a), H+.62+.40*math.sin(a)) for a in (math.pi*i/n for i in range(n+1))]; P = [(w, H-.05), (w, 4.75), (-w, 4.75), (-w, H-.05), (-.56, H-.05)]+A[::-1]+[(.56, H-.05)]
    m.extr('StoneDark', P, z0, z0+.62, (0, 0, 0), X, Y, Z, bevel=.02, seg=1); wuerfel(m, 'StoneDark', (-w+.01, H-.05, z0+.58), (w-.01, 4.74, 5.47), .03, seg=1); m.extr('Dark', [(x*1.05, y) for x, y in P[4:]], z0+.54, z0+.585, (0, 0, 0), X, Y, Z, bevel=.004, seg=1)
    q = lambda y, x, z: [(-x, y, 4.73-z), (x, y, 4.73-z), (x, y, 4.73+z), (-x, y, 4.73+z)]; m.loft('Stone', [q(4.70, w+.05, .80), q(4.84, w+.05, .80), q(5.20, .80, .72)], 10); z = random.Random(12)
    if m.lod < 2:                                                             # Bruchstein vor dem Kern, Bogen aus Keilsteinen
        for i in range(6):
            y0 = H+i*.325; e = [-w-.04]+[-w+(2*w)*(j+(.5 if i % 2 else 0)+z.uniform(-.12, .12))/5 for j in range(0 if i % 2 else 1, 5)]+[w+.04]
            for a, b in zip(e, e[1:]):
                lim = .80 if y0 < H+.60 else math.sqrt(max(0, .80**2-(y0-H-.62)**2)) if y0 < H+1.25 else 0
                for u, v in (((a, min(b, -lim)), (max(a, lim), b)) if lim else ((a, b),)):
                    if v-u > .10: m.box(STEIN[z.randrange(5)], ((u+v)/2, y0+.1625, z0+.02), (v-u-.02, .305, .16+z.uniform(0, .05)), .05, seg=2, cs=2)
            for s in (-1, 1):
                for c in range(3): m.box(STEIN[z.randrange(5)], (s*(w+.01), y0+.1625, z0+.33+c*.46+(.08 if i % 2 else 0)), (.13+z.uniform(0, .04), .305, .44), .045, seg=2, cs=2)
    k = (9, 7, 5)[m.lod]
    for i in range(k): a = math.pi*(i+.5)/k; d = (math.cos(a), math.sin(a), 0); m.box('FelsWarm' if i % 2 else 'Fels', add((0, H+.62, z0-.02), (.66*d[0], .52*d[1], 0)), (.22, math.pi*.60/k-.012, .26), .035, U=d, V=(-d[1], d[0], 0), W=Z, seg=2, cs=2)
    for s in (-1, 1): m.box('Fels', (s*.655, H+.30, z0-.02), (.22, .62, .25), .045, seg=2)
    wuerfel(m, 'Fels', (-1.35, H-.03, z0-.42), (1.35, H+.05, z0+.02), .03); wuerfel(m, 'Dark', (-.58, H-.02, z0), (.58, H+.045, z0+.56), .01, seg=1)
    wuerfel(m, 'Holz2', (-1.48, 4.50, z0-.32), (1.48, 4.70, z0+.22), .045); [wuerfel(m, 'Wood', (s*1.10-.09, 4.22, z0-.22), (s*1.10+.09, 4.53, z0+.02), .03) for s in (-1, 1)]
    feuer(m, 'Kaminfeuer', 'Ground', (0, H+.04, z0+.28), .92); [m.tube('Trim', [(s*.30, H+.04, z0+.02), (s*.30, H+.22, z0+.02)], .022, 7) for s in (-1, 1)]; m.tube('Trim', [(-.40, H+.17, z0+.02), (.40, H+.17, z0+.02)], .020, 7)
    becher(m, -.95, 4.695, z0-.12, 'Accent', 1.3); m.lathe('Brass', [(0, 0), (.09, 0), (.09, .02), (.03, .05), (.025, .18), (.05, .20), (0, .20)], (1.02, 4.695, z0-.12), Y, 16); m.lathe('Fleece', [(0, 0), (.028, 0), (.028, .16), (0, .165)], (1.02, 4.885, z0-.12), Y, 10); m.ball('LavaHell', (1.02, 5.075, z0-.12), (.018, .04, .018), 8, 6)
    if m.bis(1): m.extr('Holz2', circle(0, 5.02, .33, 30), 0, .10, (0, 0, z0-.10), X, Y, (0, 0, -1), bevel=.03, seg=2); m.extr('Cream', circle(0, 5.02, .27, 28), .05, .115, (0, 0, z0-.10), X, Y, (0, 0, -1), bevel=.01, seg=1); flake(m, (0, 5.02, z0-.215), X, Y, (0, 0, -1), 1.6, 0); wuerfel(m, 'Holz2', (-.05, 4.68, z0-.14), (.05, 4.95, z0+.4), .01, seg=1)
    kamin(m, 'Rauch', 'Ground', 0, 4.73, 5.15, 12.35, 1.62); m.use('Ground')
def kueche(m):
    # Kopfwand: Unterschraenke mit Spuele, Eisenherd, Hochregal
    zc = 6.31; a, b = -5.50, -2.62; wuerfel(m, 'WoodDark', (a+.04, H-.01, 6.06), (b-.04, H+.12, 6.60), .015, seg=1); wuerfel(m, 'Tank', (a, H+.10, 6.0), (b, H+.86, 6.62), .035); m.extr('Wood', rect(a-.03, 5.94, b+.03, 6.63, .04, 3), H+.85, H+.93, (0, 0, 0), X, Z, Y, bevel=.022, seg=2)
    for i in range(4): x = a+.36+i*.72; wuerfel(m, 'Cream', (x-.31, H+.17, 5.965), (x+.31, H+.80 if i != 1 else H+.80, 6.02), .025); m.ball('Brass', (x+(.22 if i % 2 else -.22), H+.55, 5.955), .032, 9, 6)
    x = -3.75; m.extr('Steel', rect(x-.34, 6.04, x+.34, 6.50, .09, 5), H+.90, H+.955, (0, 0, 0), X, Z, Y, bevel=.015, seg=2); m.extr('Dark', rect(x-.28, 6.10, x+.28, 6.44, .07, 5), H+.92, H+.960, (0, 0, 0), X, Z, Y, bevel=.003, seg=1); m.tube('Brass', [(x, H+.94, 6.52), (x, H+1.28, 6.52), (x, H+1.28, 6.30), (x, H+1.18, 6.28)], .024, 9, .08)
    m.lathe('Accent', [(0, 0), (.13, 0), (.16, .10), (.14, .20), (.05, .24), (0, .24)], (-5.10, H+.925, 6.30), Y, 20, 50); m.tube('Accent', [(-4.96, H+1.06, 6.30), (-4.86, H+1.14, 6.30)], .025, 8); m.ball('Brass', (-5.10, H+1.18, 6.30), .032, 8, 6)
    for i, f in enumerate(('Mustard', 'Cream', 'Tank')): m.lathe(f, [(0, 0), (.075, 0), (.08, .03), (.08, .17-.02*i), (0, .17-.02*i)], (-3.12+.19*i, H+.925, 6.42), Y, 16); m.lathe('Holz2', [(0, 0), (.07, 0), (.07, .03), (0, .035)], (-3.12+.19*i, H+1.09-.02*i, 6.42), Y, 14)
    wuerfel(m, 'Holz2', (-3.02, 4.42, 6.32), (-1.55, 4.48, 6.66), .015, seg=1); [m.lathe(('Cream', 'Tank', 'Accent')[i % 3], [(0, 0), (.05, 0), (.13, .035), (.125, .045), (.05, .02), (0, .02)], (-2.82+.17*(i//3)*2, 4.478+.022*(i % 3), 6.48), Y, 16, 60) for i in range(6)]; [becher(m, -2.18+.18*i, 4.478, 6.46, ('Mustard', 'Cream', 'Violet')[i], 1.2) for i in range(3)]; [wuerfel(m, 'Holz2', (x-.03, 4.24, 6.36), (x+.03, 4.44, 6.66), .01, seg=1) for x in (-2.9, -1.67)]
    # Herd mit Ofenrohr durch Galerie und Dach
    x0, x1 = -2.50, -1.52; xm = (x0+x1)/2; wuerfel(m, 'Basalt', (x0, H+.12, 6.0), (x1, H+.86, 6.60), .05, seg=3); wuerfel(m, 'Trim', (x0-.03, H+.84, 5.95), (x1+.03, H+.93, 6.63), .025); [m.tube('Trim', [(x, H-.005, z), (x, H+.15, z)], .045, 9) for x in (x0+.10, x1-.10) for z in (6.10, 6.50)]
    m.extr('Trim', rect(x0+.10, H+.20, x1-.10, H+.58, .06, 4), 5.93-6.0-.0, .03, (0, 0, 6.0), X, Y, Z, bevel=.015, seg=2); m.extr('Glow', rect(x0+.20, H+.29, x1-.20, H+.49, .05, 4), -.085, -.05, (0, 0, 6.0), X, Y, Z, bevel=.005, seg=1); [wuerfel(m, 'Trim', (xm-.02+d, H+.27, 5.905), (xm+.02+d, H+.51, 5.95), .006, seg=1) for d in (-.15, 0, .15)]; m.tube('Brass', [(x0+.16, H+.68, 6.02), (x0+.16, H+.68, 5.92), (x1-.16, H+.68, 5.92), (x1-.16, H+.68, 6.02)], .018, 8, .03)
    for x in (xm-.25, xm+.25): m.lathe('Dark', [(0, 0), (.17, 0), (.17, .012), (0, .014)], (x, H+.925, 6.22), Y, 22)
    m.lathe('Copper', [(0, 0), (.16, 0), (.18, .03), (.18, .22), (.165, .22), (.16, .05), (0, .05)], (xm-.25, H+.935, 6.22), Y, 24, 40); m.lathe('Lava', [(0, .10), (.165, .10), (.165, .17), (0, .175)], (xm-.25, H+.935, 6.22), Y, 20); [m.tube('Brass', [(xm-.25+s*.17, H+1.11, 6.18), (xm-.25+s*.24, H+1.11, 6.18), (xm-.25+s*.24, H+1.11, 6.26), (xm-.25+s*.17, H+1.11, 6.26)], .012, 7, .02) for s in (-1, 1)]
    rauch(m, 'Topfdampf', 'Ground', (xm-.25, H+1.12, 6.22), .20, 3, 3, (.1, 0, -.1)); m.use('Ground')
    y1 = roof(xm)+1.15; m.tube('Trim', [(xm+.20, H+.90, 6.46), (xm+.20, y1, 6.46)], .10, 14); ring(m, 'Copper', (xm+.20, 5.12, 6.46), Y, .09, .17, .10, 20); ring(m, 'Copper', (xm+.20, roof(xm+.2)+.10, 6.46), Y, .09, .22, .30, 20); m.lathe('Copper', [(0, .02), (.07, .02), (.24, -.05), (.24, 0), (0, .16)], (xm+.20, y1+.10, 6.46), Y, 20, 50); [m.tube('Trim', [(xm+.20+.08*math.cos(a), y1-.05, 6.46+.08*math.sin(a)), (xm+.20+.10*math.cos(a), y1+.10, 6.46+.10*math.sin(a))], .014, 6) for a in (0, 2.1, 4.2)]
    # Werkbank als Kuecheninsel in alter Lage und Groesse, Arbeitsflaeche frei
    wuerfel(m, 'WoodDark', (-5.34, H-.01, 4.18), (-3.46, H+.14, 4.88), .02); wuerfel(m, 'Tank', (-5.38, H+.12, 4.14), (-3.42, H+.98, 4.88), .05, seg=3); m.extr('Wood', rect(-5.4, 4.1, -3.4, 4.9, .06, 4), H+.97, H+1.1, (0, 0, 0), X, Z, Y, bevel=.03, seg=3)
    for i in range(3): x = -5.05+i*.65; [(wuerfel(m, 'Cream', (x-.29, H+.20+j*.36, 4.105), (x+.29, H+.52+j*.36, 4.17), .025), m.tube('Brass', [(x-.10, H+.38+j*.36, 4.11), (x-.10, H+.38+j*.36, 4.075), (x+.10, H+.38+j*.36, 4.075), (x+.10, H+.38+j*.36, 4.11)], .012, 7, .018)) for j in (0, 1)]
    m.lathe('Wood', [(0, 0), (.12, 0), (.12, .03), (.05, .05), (.035, .10), (0, .10)], (-5.12, H+1.1, 4.64), Y, 20); weltkugel(m, 'Tischglobus', 'Ground', (-5.12, H+1.38, 4.64), .155, 1, 0); m.use('Ground'); m.tube('Brass', [(-5.12, H+1.17, 4.64), (-5.12-1.18*.155*math.sin(.38), H+1.38-1.18*.155*math.cos(.38), 4.64)], .012, 8)
    m.tube('Trim', [(-5.2, 4.98, 4.5), (-3.3, 4.98, 4.5)], .024, 8); [m.tube('Trim', [(x, 4.98, 4.5), (x, 5.27, 4.5)], .016, 6) for x in (-5.1, -3.4)]                       # Pfannenleiste
    for i, (x, r, f) in enumerate(((-4.85, .15, 'Copper'), (-4.42, .12, 'Copper'), (-4.02, .16, 'Trim'), (-3.62, .11, 'Copper'))): m.tube('Trim', [(x, 5.0, 4.5), (x, 4.70, 4.5)], .013, 6); m.lathe(f, [(0, 0), (r, 0), (r+.02, .055), (r+.005, .055), (r-.01, .015), (0, .015)], (x, 4.72-r, 4.47), Z, 20, 40)
    wuerfel(m, 'Tank_Stoff', (-3.35, H-.02, 5.05), (-1.62, H+.010, 5.80), .008, seg=1); wuerfel(m, 'Cream_Stoff', (-3.23, H-.01, 5.16), (-1.74, H+.018, 5.69), .006, seg=1)
def schlafzimmer(m):
    # Bretterwaende, Tuerdurchgang in der Vorderwand
    def bretter(O, U, u0, u1, y0, y1, seed):
        z = random.Random(seed); n = max(1, round((u1-u0)/(.30*(1, 1.6, 3)[m.lod]))); w = (u1-u0)/n
        for i in range(n): m.box(HOLZ[z.randrange(4)], add((O[0], (y0+y1)/2, O[2]), mul(U, u0+(i+.5)*w)), (w-.012, y1-y0, .12), .018, U=U, V=Y, W=cross(U, Y), seg=1, cs=1)
    bretter((0, 0, MZ), X, 1.45, 1.86, H-.02, 5.28, 1); bretter((0, 0, MZ), X, 2.94, 5.66, H-.02, 5.28, 2); bretter((0, 0, MZ), X, 1.86, 2.94, 4.96, 5.28, 3); bretter((1.45, 0, 0), Z, MZ+.07, 6.66, H-.02, 5.28, 4)
    rahmen(m, (0, 0, MZ), X, (0, 0, -1), 1.84, 2.96, H, 4.94, 'WoodDark', .22, .13, False); wuerfel(m, 'Cream', (3.0, 4.93, 2.80), (5.5, 5.03, 2.85), .01, seg=1)
    blatt(m, 'Schlafzimmertuer', 'Ground', (2.86, H+.02, MZ+.10), .94, 2.02, quat(Y, 1.75), 'Mustard', -1)
    m.lathe('Tank_Stoff', [(0, -.02), (1.05, -.02), (1.05, .008), (0, .010)], (3.55, H, 4.05), Y, 36); m.lathe('Cream_Stoff', [(0, -.013), (.90, -.013), (.90, .015), (0, .017)], (3.55, H, 4.05), Y, 34); m.lathe('Accent_Stoff', [(0, -.006), (.52, -.006), (.52, .022), (0, .024)], (3.55, H, 4.05), Y, 28)
    bett(m, 2.42, 5.50, H-.005, 'Orange'); bett(m, 4.82, 5.50, H-.005, 'Violet')
    wuerfel(m, 'Wood', (3.30, H-.01, 6.10), (3.94, H+.52, 6.55), .035); wuerfel(m, 'Cream', (3.36, H+.12, 6.07), (3.88, H+.42, 6.12), .02); m.ball('Brass', (3.62, H+.27, 6.055), .03, 8, 6); m.lathe('Brass', [(0, 0), (.09, 0), (.09, .02), (.025, .05), (.02, .20), (0, .20)], (3.62, H+.515, 6.33), Y, 14); m.lathe('Lamp', [(0, .18), (.17, .18), (.10, .36), (0, .36)], (3.62, H+.515, 6.33), Y, 18)
    wuerfel(m, 'Tank', (4.42, H-.01, 3.02), (5.58, H+1.92, 3.52), .05, seg=3); wuerfel(m, 'Holz2', (4.36, H+1.88, 2.99), (5.62, H+1.99, 3.58), .03); [wuerfel(m, 'Cream', (x-.25, H+.14, 3.50), (x+.25, H+1.76, 3.555), .025) for x in (4.72, 5.28)]; [m.ball('Brass', (x, H+.95, 3.575), .032, 9, 6) for x in (4.93, 5.07)]
def galerie(m):
    wuerfel(m, 'WoodDark', (-5.62, 5.32, MZ), (5.62, 5.40, 6.64), .01, seg=1); dielen(m, -5.60, 5.60, MZ+.02, 6.62, 5.45, 'z', .5, .06, 5, 41); dielen(m, -5.60, 5.60, MZ+.02, 6.62, 5.34, 'x', .6, .09, 20, 42, ('Cream', 'Putz', 'Shade'))
    wuerfel(m, 'Wood', (-5.66, 5.06, MZ-.15), (5.66, 5.48, MZ+.13), .05)
    wuerfel(m, 'Wood', (-1.62, H-.02, MZ-.12), (-1.36, 5.10, MZ+.14), .035); [strebe(m, (-1.49+d*.08, 4.35, MZ), (-1.49+d*.80, 5.10, MZ), .15, .15, 'Holz2') for d in (-1, 1)]
    E = [-4.15, -2.6, -.9, .9, 2.9, 4.9]
    for x in E: wuerfel(m, 'Wood', (x-.06, 5.44, MZ-.06), (x+.06, 6.42, MZ+.06), .018, seg=1); m.ball('Accent', (x, 6.47, MZ), .085, 10, 6)
    for a, b in zip(E, E[1:]): strebe(m, (a, 6.34, MZ), (b, 6.34, MZ), .10, .09, 'Cream', Y); strebe(m, (a, 5.92, MZ), (b, 5.92, MZ), .08, .07, 'Cream', Y)
    kiste(m, 3.1, 5.44, 5.2, .72, .2); kiste(m, 3.15, 6.16, 5.2, .5, -.2, 'Tank'); fass(m, 2.1, 5.44, 5.6, .32, .82); kiste(m, -3.2, 5.44, 4.9, .6, -.15, 'Mustard')
    # Fernrohr auf Dreibein
    p = (-2.2, 6.62, 3.9); D = norm((-.12, .30, -1)); [m.tube('Wood', [p, (p[0]+.36*math.cos(a), 5.44, p[2]+.36*math.sin(a))], .024, 7) for a in (0, 2.09, 4.19)]; m.ball('Trim', p, .07, 10, 7); o = add(p, (0, .08, 0))
    m.lathe('Brass', [(0, -.45), (.05, -.45), (.05, -.10), (.065, -.10), (.065, .25), (.085, .25), (.085, .62), (.07, .62), (.07, .58), (0, .58)], o, D, 18, 40)
def aussen(m):
    for i, (x, z, r, h) in enumerate(((-5.6, -7.95, (1.5, .75), .55), (5.95, -7.75, (.95, .6), .45), (-5.6, 7.55, (.9, .6), .5), (-2.2, 7.65, (2.4, .6), .55), (3.6, 7.6, (1.9, .5), .45), (2.35, -12.6, (.45, 1.9), .35), (-2.35, -10.2, (.5, 1.6), .4))): schnee(m, (x, -.05, z), r, h, 40+i, X, Y)
    # Schneemann mit Schal, Brennholz und Schlitten vor dem Sockel
    x, z = -4.1, -8.75; m.ball('Snow', (x, .38, z), (.52, .50, .52), 20, 12); m.ball('Snow', (x, 1.05, z), (.37, .36, .37), 18, 11); m.ball('Snow', (x, 1.58, z), .26, 16, 10); ring(m, 'Accent', (x, 1.30, z), Y, .16, .27, .11, 22, .04); m.box('Accent', (x+.14, 1.10, z-.33), (.13, .40, .05), .02); m.lathe('Orange', [(0, 0), (.045, 0), (.035, .10), (0, .28)], (x, 1.57, z-.23), (0, 0, -1), 10, 60)
    for s in (-1, 1): m.ball('Dark', (x+s*.09, 1.66, z-.225), .032, 8, 6); m.tube('WoodDark', [(x+s*.28, 1.10, z), (x+s*.62, 1.42, z-.08), (x+s*.78, 1.60, z-.06)], .022, 6)
    [m.ball('Dark', (x, y, z-q), .035, 8, 6) for y, q in ((1.16, .345), (.98, .355), (.62, .455))]; m.lathe('Tank', [(0, 0), (.27, 0), (.27, .05), (.18, .07), (.16, .26), (0, .28)], (x, 1.76, z), Y, 20, 45); ring(m, 'Mustard', (x, 1.83, z), Y, .15, .185, .06, 20)
    holzstapel(m, 5.35, -.06, -7.95, 6, 4, .55, .11)
def homebase(lod):
    m = Cozy(lod); m.node('Ground')
    for f in (sockel, rampe, boden, waende, dach, veranda, halle, kaminblock, kueche, schlafzimmer, galerie, aussen): m.use('Ground'); f(m)
    m.use('Ground'); wimpel(m, 'Wimpel_0', 'Ground', (-5.85, 5.48, -7.69), 2.2, 1.35, 'Accent', 'Cream', 0); wimpel(m, 'Wimpel_1', 'Ground', (5.85, 5.48, -7.69), 2.2, 1.35, 'Tank', 'Cream', 1.7)
    return m
if __name__ == '__main__': lods(homebase, 'base/models', 'homebase', lambda l: f'base/models/homebase_lod{l}.glb')
