"""Homebase: Pavillon mit Weltkugel auf dem Dach (Fortschritt), Schmelztopf, Laternen und Wimpeln.
Deck 12x14 auf 2,80 m, Rampe, Stuetzen, Gelaender und Dachunterkante wie art/infrastructure/base. python -B base/build.py [--lod N]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from bau import *
from geo import welt, grenzen
def gelaender():
    D = {}
    for p, a, t in welt(os.path.join(ALT, 'base/models/homebase_lod0.glb')):
        if p.startswith(('Rail handgrip', 'Rail post')): D.setdefault(p, []).append((p, a, t))
    return [(p, *grenzen(l)) for p, l in D.items()]
GEL = gelaender()
def homebase(lod):
    m = Cozy(lod); m.node('Ground'); H = 2.8
    # Deck: Balkenrost, Dielen, Laufteppich als Einlage in Deckhoehe
    m.extr('WoodDark', rect(-5.98, -6.98, 5.98, 6.98), 2.57, 2.73, (0, 0, 0), X, Z, Y, bevel=.02, seg=1)
    for a, b in (((-6.0, 2.55, -7.0), (-5.80, H, 7.0)), ((5.80, 2.55, -7.0), (6.0, H, 7.0)), ((-5.80, 2.55, 6.80), (5.80, H, 7.0)), ((-5.80, 2.55, -7.0), (5.80, H, -6.80))): wuerfel(m, 'Mustard', a, b, .03, seg=2)
    dielen(m, -5.79, -1.52, -6.79, 6.79, H, seed=1); dielen(m, 1.52, 5.79, -6.79, 6.79, H, seed=2)
    for i in range((17, 9, 5)[lod]): n = (17, 9, 5)[lod]; q = 13.58/n; wuerfel(m, ('Cream', 'Accent', 'Cream', 'Tank')[i % 4], (-1.505, H-.08, -6.79+i*q+.008), (1.505, H, -6.79+(i+1)*q-.008), .014, seg=1, cs=1)
    # Rampe 4 m, Querdielen auf zwei Wangen
    a, b = (0, H, -7.0), (0, -.10, -17.0); V = norm(sub(b, a)); L = math.dist(a, b); N = norm(cross(V, X)); N = N if N[1] > 0 else mul(N, -1); n = (34, 17, 8)[lod]
    for s in (-1, 1): m.extr('WoodDark', rect(min(s*1.66, s*1.94), 0, max(s*1.66, s*1.94), L-.12), -.25, -.075, a, X, V, N, bevel=.02, seg=1)
    for i in range(n): q = L/n; m.extr(('Wood', 'Holz2')[i % 2] if i % 4 else 'Mustard', rect(-1.995, i*q+.012, 1.995, (i+1)*q-.012, .03, 1), -.085, 0, a, X, V, N, bevel=.016, seg=1)
    # Stuetzen mit Steinfuss, Kopfbaendern
    for sx in (-1, 1):
        for sz in (-1, 1):
            pfosten(m, sx*5.65, sz*6.65, .05, 5.27)
            for d, l in (((-sx, 0, 0), .95), ((0, 0, -sz), .95)):
                o = (sx*5.65, 0, sz*6.65); strebe(m, add(o, add(mul(d, .10), (0, 5.20-l, 0))), add(o, add(mul(d, l), (0, 5.22, 0))), .15, .15); strebe(m, add(o, add(mul(d, .10), (0, 1.55, 0))), add(o, add(mul(d, l), (0, 2.52, 0))), .15, .15)
    # Gelaender: gleiche Lage und Hoehe, Holzholm und durchhaengendes Tau
    for p, lo, hi in GEL:
        c = [(u+v)/2 for u, v in zip(lo, hi)]
        if 'post' in p: wuerfel(m, 'Wood', (c[0]-.055, lo[1], c[2]-.055), (c[0]+.055, hi[1]-.10, c[2]+.055), .018, seg=1); wuerfel(m, 'Accent', (c[0]-.07, hi[1]-.12, c[2]-.07), (c[0]+.07, hi[1], c[2]+.07), .025) if lod < 2 else None; continue
        lx = hi[0]-lo[0] > hi[2]-lo[2]; sl = not lx and hi[1]-lo[1] > .2; q = .045
        A, B = ((lo[0]-q, hi[1]-.05, c[2]), (hi[0]+q, hi[1]-.05, c[2])) if lx else ((c[0], (lo[1] if sl else hi[1]-.10)+.05, lo[2]-q), (c[0], hi[1]-.05, hi[2]+q))
        strebe(m, A, B, .085, .085, 'Cream', Y); g = lambda t, d: add(add(A, mul(sub(B, A), t)), (0, d, 0)); k = (6, 3, 2)[lod]
        for d in ((-.42, -.70) if lod < 2 else (-.55,)): m.tube('Shade', [g(i/k, d-.32*(i/k)*(1-i/k)) for i in range(k+1)], .024, 7)
    # Dach: Platte in alter Lage, darueber Walmdach mit Schindeln und Plattform
    wuerfel(m, 'WoodDark', (-5.98, 5.30, -6.98), (5.98, 5.45, 6.98), .02, seg=1); dielen(m, -5.96, 5.96, -6.96, 6.96, 5.34, 'x', .62, .09, 20, 7, ('Cream', 'Putz', 'Shade'))
    E, P = (6.42, 7.42, 5.46), (2.55, 2.55, 7.05); q = lambda x, y, z: [(-x, z, -y), (x, z, -y), (x, z, y), (-x, z, y)]
    m.loft('WoodDark', [q(E[0]-.02, E[1]-.02, E[2]-.06), q(E[0], E[1], E[2]+.02), q(P[0], P[1], P[2])], 10)
    for (o, U, L_, D) in (((-E[0], E[2], -E[1]), X, 2*E[0], (0, P[2]-E[2], E[1]-P[1])), ((E[0], E[2], E[1]), (-1, 0, 0), 2*E[0], (0, P[2]-E[2], P[1]-E[1])), ((-E[0], E[2], E[1]), (0, 0, -1), 2*E[1], (E[0]-P[0], P[2]-E[2], 0)), ((E[0], E[2], -E[1]), Z, 2*E[1], (P[0]-E[0], P[2]-E[2], 0))):
        hh = math.sqrt(dot(D, D)); V_ = norm(D); N_ = norm(cross(U, V_)); N_ = N_ if N_[1] > 0 else mul(N_, -1); e = (L_-2*P[0])/2; schindeln(m, o, U, L_, V_, N_, hh, 'Mustard', 'DachSenf', .86, .92, int(L_*10), .10, (e, e))
        l0 = add(o, mul(V_, -.05)); strebe(m, add(l0, (0, -.02, 0)), add(add(l0, mul(U, L_)), (0, -.02, 0)), .22, .14, 'Accent'); zapfen(m, add(l0, add(mul(U, .4), (0, -.10, 0))), add(l0, add(mul(U, L_-.4), (0, -.10, 0))), 22, .34, int(L_))
    for sx in (-1, 1):
        for sz in (-1, 1): strebe(m, (sx*(E[0]+.03), E[2]+.12, sz*(E[1]+.03)), (sx*(P[0]-.05), P[2]+.19, sz*(P[1]-.05)), .24, .36, 'Cream', norm((sz*1., 0, -sx*(E[0]-P[0])/(E[1]-P[1])))); m.ball('Brass', (sx*(E[0]+.05), E[2]+.14, sz*(E[1]+.05)), .15, 14, 8)
    for x, z, r, s in ((-3.4, -4.7, (.95, .6), 1), (4.7, -1.6, (.55, 1.0), 2), (-5.1, 3.2, (.6, 1.1), 3), (1.6, 5.6, (1.1, .5), 4)):
        d = (0, P[2]-E[2], (E[1]-P[1])*(-1 if z > 0 else 1)) if abs(z) > abs(x)+.5 or abs(x) < 3 else ((E[0]-P[0])*(-1 if x > 0 else 1), P[2]-E[2], 0); t = (E[1]-abs(z))/(E[1]-P[1]) if d[0] == 0 else (E[0]-abs(x))/(E[0]-P[0]); D = norm(d); U = Z if d[0] else X; N_ = norm(cross(U, D)); N_ = N_ if N_[1] > 0 else mul(N_, -1)
        schnee(m, (x, E[2]+t*(P[2]-E[2])+.17, z), r if d[0] == 0 else (r[1], r[0]), .16, s, U, N_)
    # Sockel und Weltkugel genau ueber der Mitte
    m.extr('Trim', rect(-2.62, -2.62, 2.62, 2.62, .5, 6), 6.98, 7.16, (0, 0, 0), X, Z, Y, bevel=.04, seg=2); m.extr('Cream', rect(-2.45, -2.45, 2.45, 2.45, .45, 6), 7.10, 7.30, (0, 0, 0), X, Z, Y, bevel=.06, seg=3)
    m.lathe('Stone', [(0, 7.24), (1.62, 7.24), (1.66, 7.32), (1.58, 7.50), (1.24, 7.58), (1.02, 7.76), (.94, 8.05), (0, 8.05)], (0, 0, 0), Y, 40, 32); ring(m, 'Brass', (0, 7.86, 0), Y, .92, 1.06, .13, 36); m.lathe('Mustard', [(0, 8.0), (.98, 8.0), (1.04, 8.06), (.98, 8.16), (.52, 8.26), (.30, 8.42), (0, 8.42)], (0, 0, 0), Y, 32, 40)
    r = 1.62; c = (0, 8.36+1.24*r, 0); m.tube('Brass', [(0, 8.2, 0), (-1.18*r*math.sin(.38), c[1]-1.18*r*math.cos(.38), 0)], .085, 12); weltkugel(m, 'Weltkugel', 'Ground', c, r, 2, 24); m.node('Anzeige_Weltkugel', 'Ground', (0, c[1]+1.75*r, 0)); m.use('Ground')
    for i in range(4): a = math.pi*(i/2+.25); d = (math.cos(a), 0, math.sin(a)); m.tube('Brass', [add(mul(d, .90), (0, 8.10, 0)), add(mul(d, 1.75), (0, 8.55, 0)), add(mul(d, 1.36*r), (0, c[1]-.10, 0))], .055, 9, .3)
    # Schild mit Schneeflocke, zwei laufende Zahnraeder
    for s in (-1, 1): m.tube('Wood', [(s*1.35, 5.50, -6.95), (s*1.35, 6.75, -7.42)], .07, 10)
    U, V_, W = X, norm((0, 1, -.16)), norm((0, -.16, -1)); O = (0, 6.35, -7.46); m.extr('Wood', rect(-1.95, -.55, 1.95, .55, .30, 7), -.09, .06, O, U, V_, W, bevel=.035, seg=3); m.extr('Cream', rect(-1.80, -.41, 1.80, .41, .22, 7), 0, .085, O, U, V_, W, bevel=.015, seg=2)
    if m.bis(1): flake(m, add(O, mul(W, .085)), U, V_, W, 2.5, 0)
    for s in (-1, 1):
        q = f'Zahnrad_{"L" if s < 0 else "R"}'; m.node(q, 'Ground', add(O, add(mul(U, s*1.95), mul(W, .20))), rot=quat(X, math.atan2(-.16, 1)*-1)); zahnrad(m, 'Tank' if s < 0 else 'Accent', (0, 0, 0), (0, 0, -1), .52, 10, .13); base = m.rot[q]
        n = 8; m.swing(LEBEN, q, 'rotation', [T*i/n for i in range(n+1)], [qmul(base, quat(Z, s*math.pi/2*i)) for i in range(n+1)]); m.use('Ground')
    for i, (x, z) in enumerate(((-2.75, -7.22), (2.75, -7.22), (-6.2, 0), (6.2, 0))): laterne(m, f'Laterne_{i}', 'Ground', (x, 5.44, z), .85, i*1.3, Z if abs(x) < 4 else X, .25)
    for i, (sx, sz) in enumerate(((-1, -1), (1, -1), (-1, 1), (1, 1))): wimpel(m, f'Wimpel_{i}', 'Ground', (sx*5.75, 5.62, sz*6.75), 2.5, 1.35, ('Accent', 'Tank')[i % 2], 'Cream', i*1.7)
    # Schmelzecke: Kessel, Haube, Kamin durchs Dach
    lavatopf(m, 'Lavatopf', 'Ground', (4.55, H, 5.25), .62); collider(m, 'COL_Lavatopf', (3.75, H, 4.45), (5.35, 4.0, 6.05)); m.use('Ground')
    m.lathe('Copper', [(.80, 4.55), (.84, 4.55), (.86, 4.62), (.80, 4.68), (.42, 5.02), (.26, 5.14), (.26, 5.30), (.20, 5.30), (.20, 5.12), (.38, 4.98), (.76, 4.64)], (4.55, 0, 5.25), Y, 32, 40); ring(m, 'Trim', (4.55, 5.17, 5.25), Y, .25, .36, .09, 24)
    kamin(m, 'Rauch', 'Ground', 4.35, 4.6, 5.6, 8.0, .9)
    # Werkbank in alter Lage, Arbeitsflaeche frei, kleine Weltkugel hinten links
    wuerfel(m, 'WoodDark', (-5.34, H, 4.18), (-3.46, H+.14, 4.88), .02); wuerfel(m, 'Tank', (-5.38, H+.12, 4.14), (-3.42, H+.98, 4.88), .05, seg=3); m.extr('Wood', rect(-5.4, 4.1, -3.4, 4.9, .06, 4), H+.97, H+1.1, (0, 0, 0), X, Z, Y, bevel=.03, seg=3)
    for i in range(3): x = -5.05+i*.65; [(wuerfel(m, 'Cream', (x-.29, H+.20+j*.36, 4.105), (x+.29, H+.52+j*.36, 4.17), .025), m.tube('Brass', [(x-.10, H+.38+j*.36, 4.11), (x-.10, H+.38+j*.36, 4.075), (x+.10, H+.38+j*.36, 4.075), (x+.10, H+.38+j*.36, 4.11)], .013, 7, .012)) for j in (0, 1)]
    m.lathe('Wood', [(0, 0), (.12, 0), (.12, .03), (.05, .05), (.035, .10), (0, .10)], (-5.12, H+1.1, 4.64), Y, 20); weltkugel(m, 'Tischglobus', 'Ground', (-5.12, H+1.38, 4.64), .155, 1, 0); m.use('Ground'); m.tube('Brass', [(-5.12, H+1.17, 4.64), (-5.12-1.18*.155*math.sin(.38), H+1.38-1.18*.155*math.cos(.38), 4.64)], .012, 8)
    # Leuchten an den Ankern, Vorratsecke
    for s in (-1, 1): m.lathe('Brass', [(0, 5.255), (.26, 5.255), (.27, 5.22), (.22, 5.19), (0, 5.19)], (s*2.1, 0, -2.52), Y, 26); m.lathe('Lamp', [(0, 5.20), (.19, 5.20), (.15, 5.172), (0, 5.17)], (s*2.1, 0, -2.52), Y, 22)
    fass(m, 5.30, H, -6.0, .30, .80); fass(m, 4.72, H, -6.30, .25, .62, 'Holz2'); kiste(m, -5.25, H, -6.05, .62, .12); kiste(m, -4.60, H, -6.30, .46, -.2, 'Mustard'); kiste(m, -5.22, H+.62, -6.05, .38, .5, 'Tank')
    return m
if __name__ == '__main__': lods(homebase, 'base/models', 'homebase', lambda l: f'base/models/homebase_lod{l}.glb')
