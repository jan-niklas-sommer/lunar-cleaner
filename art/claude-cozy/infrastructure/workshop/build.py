"""Werkstatt: Fachwerkhalle mit Ziegeldach, Schmiedeterrasse mit Lavatopf, laufendem Zahnradschild, Hebebuehne und Schwingtor.
Marker, 8 COL_*, Joint_Lift, Joint_GarageDoor und beide Service-Clips byte-genau aus art/infrastructure/workshop. python -B workshop/build.py [--lod N] [--nur left|right]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from bau import *
PH = .136          # Zahnluecke steht dem Nachbarzahn gegenueber
X0, X1, H = -26.25, -6.70, 2.8                      # linke Variante; rechts = Spiegelbild
def werkstatt(lod):
    m = Cozy(lod); R = 'WorkshopAssembly'; m.node(R)
    # Deck mit echter Hubbuehnenoeffnung
    loch = (-12.64, -6.59, -7.76, -1.72)
    m.extr('WoodDark', rect(X0+.02, -6.98, X1-.02, 6.98), 2.57, 2.72, (0, 0, 0), X, Z, Y, [rect(loch[0]-.09, loch[1]-.09, loch[2]+.09, loch[3]+.09)], .02, 1)
    for a, b in (((X0, 2.55, -7), (X0+.2, H, 7)), ((X1-.2, 2.55, -7), (X1, H, 7)), ((X0+.2, 2.55, -7), (X1-.2, H, -6.8)), ((X0+.2, 2.55, 6.8), (X1-.2, H, 7)), ((loch[0]-.16, 2.55, loch[1]-.16), (loch[2]+.16, H, loch[1])), ((loch[0]-.16, 2.55, loch[3]), (loch[2]+.16, H, loch[3]+.16)), ((loch[0]-.155, 2.555, loch[1]-.05), (loch[0], H-.003, loch[3]+.05)), ((loch[2], 2.555, loch[1]-.05), (loch[2]+.155, H-.003, loch[3]+.05))): wuerfel(m, 'Accent' if abs(a[0]) < 26 and a[2] > -6.8 and b[2] < 6 else 'Mustard', a, b, .025, seg=1)
    z0, z1 = loch[1]-.17, loch[3]+.17; a, b = X0+.21, X1-.21
    dielen(m, a, b, z1, 6.79, H, 'x', .52, .08, 5.2, 11); dielen(m, a, loch[0]-.17, z0, z1, H, 'x', .52, .08, 5.2, 12); dielen(m, loch[2]+.17, b, z0, z1, H, 'x', .52, .08, 5.2, 13); dielen(m, a, b, -6.79, z0, H, 'x', .2, .08, 5.2, 14)
    for c in (-15.9, -21.6):                              # Stellplaetze als flache Einlegeleisten
        for s in (-1, 1): wuerfel(m, 'Cream', (c+s*2.55-.06, H-.03, -6.3), (c+s*2.55+.06, H+.007, -1.6), .006, seg=1, cs=1)
        for s in (-1, 1): wuerfel(m, 'Accent', (c+s*1.0-.55, H-.03, -6.475), (c+s*1.0+.55, H+.007, -6.275), .006, seg=1, cs=1)
    # Vollbreite Rampe
    a, b = (0, H, 7.0), (0, -.3705, 23.3); V = norm(sub(b, a)); L = math.dist(a, b); N = norm(cross(V, X)); N = N if N[1] > 0 else mul(N, -1); n = (30, 15, 8)[lod]; q = L/n; z = random.Random(4)
    for x in (X0+.25, -21.4, -16.48, -11.5, X1-.25): m.extr('WoodDark', rect(x-.2, 0, x+.2, L-.35), -.25, -.08, a, X, V, N, bevel=.02, seg=1)
    m.extr('WoodDark', rect(X0+.06, 0, X1-.06, L-.06), -.20, -.07, a, X, V, N, bevel=.02, seg=1)
    for i in range(n):
        e = [X0]+([X0+(X1-X0)*(j+z.uniform(-.2, .2))/4 for j in (1, 2, 3)] if lod == 0 else [])+[X1]
        for u, v in zip(e, e[1:]): m.extr('Mustard' if i % 5 == 0 else ('Wood', 'Holz2', 'WoodDark')[z.randrange(3)], rect(u+.008, i*q+.012, v-.008, (i+1)*q-.012), -.09, 0, a, X, V, N, bevel=.016, seg=1)
    # Stuetzen genau auf den Collidern, Kopfbaender ausserhalb der Fahr- und Torzonen
    for x, f in ((-7.35, -.08), (-25.6, -.23)):
        for s in (-1, 1):
            pfosten(m, x, s*6.35, f+.10, 9.38); wuerfel(m, 'Trim', (x-.18, H, s*6.35-.18), (x+.18, H+.16, s*6.35+.18), .02)
            strebe(m, (x, 1.35, s*6.27), (x, 2.55, s*5.25), .18, .18); d = 1 if x < -20 else -1; strebe(m, (x+d*.08, 1.35, s*6.35), (x+d*1.1, 2.55, s*6.35), .18, .18)
    for y0, y1, f in ((2.33, 2.55, 'WoodDark'), (9.14, 9.38, 'Wood')):
        for s in (-1, 1): wuerfel(m, f, (X0+.4, y0, s*6.35-.13), (X1-.4, y1, s*6.35+.13), .03) if not (s > 0 and y0 > 9) else None
        for x in (-7.35, -25.6): wuerfel(m, f, (x-.13, y0+.01, -6.2), (x+.13, y1-.005, 6.2), .03)
    wuerfel(m, 'Wood', (X0+.1, 9.06, 6.80), (X1-.1, 9.39, 7.12), .05)
    # Rueck- und Seitenwand stehen aussen vor der Deckkante, Stellzonen bleiben frei
    wand(m, (X0-.10, 0, -7.16), X, X1-X0+.10, H-.25, 9.40, 6, (0, 0, -1), .26, (0, 1, 2, 3, 4, 5), .9)
    wand(m, (X0-.16, 0, -7.0), Z, 13.4, H-.25, 9.40, 4, (-1, 0, 0), .26, (1, 2), .9, kreuz=(0, 3))
    for y0, y1 in ((2.40, 2.562), (9.40, 9.50)): wuerfel(m, 'WoodDark', (X0-.12, y0, -7.13), (X1-.05, y1, -6.90), .02, seg=1); wuerfel(m, 'WoodDark', (X0-.13, y0+.006, -6.85), (X0+.12, y1-.006, 6.35), .02, seg=1)        # Streichbalken: Waende an Deck und Dach
    m.extr('Putz', rect(-6.6, 7.2, 6.3, 9.47, .1, 2), -.10, .10, (X1-.13, 0, 0), Z, Y, X, bevel=.03, seg=2); m.extr('Wood', rect(-6.75, 7.05, 6.45, 7.28, .04, 2), -.15, .15, (X1-.16, 0, 0), Z, Y, X, bevel=.03, seg=2)
    if m.bis(1): flake(m, (X1-.03, 8.25, 0), Z, Y, X, 3.0, 0)
    # Dachplatte in Colliderlage; Satteldach darueber, aussen bleibt die Schmiedeterrasse offen
    wuerfel(m, 'WoodDark', (X0+.02, 9.44, -6.98), (X1-.02, 9.57, 6.98), .02, seg=1); dielen(m, X0+.03, X1-.03, -6.97, 6.97, 9.46, 'x', .7, .08, 20, 9, ('Cream', 'Putz', 'Shade'))
    G0, G1, F, T_ = -20.6, X1+.12, 13.35, 9.62; E = 7.42
    for s in (-1, 1): wuerfel(m, 'Wood', (G0+.05, 9.50, s*6.86-.16), (G1-.10, 9.90, s*6.86+.16), .03)          # Fusspfette traegt die Sparrenflaeche
    for s in (-1, 1):
        D = norm((0, F-T_, -s*E)); L_ = math.hypot(F-T_, E); N_ = norm((0, E, s*(F-T_))); o = (G0-.15 if s > 0 else G1+.15, T_, s*E); schindeln(m, o, (s, 0, 0), G1-G0+.30, D, N_, L_, 'Paint', 'DachRot', .92, .95, 20+s, .11)
        strebe(m, (G0-.15, T_-.03, s*(E+.03)), (G1+.15, T_-.03, s*(E+.03)), .24, .16, 'Cream'); zapfen(m, (G0, T_-.13, s*(E+.03)), (G1, T_-.13, s*(E+.03)), 34, .5, 5+s)
        for x in (G0-.22, G1+.22): strebe(m, (x, T_+.05, s*(E+.10)), (x, F+.16, 0), .34, .16, 'Cream', X)
        for i, (x, t, r) in enumerate(((-18.7, .75, (1.2, .6)), (-9.2, .35, (.8, .6)), (-13.4, .85, (1.5, .45)))): schnee(m, (x+s*.8, T_+t*(F-T_)+.16, s*E*(1-t)), r, .17, i+5*s, X, N_)
    for x, w in ((G0, -1), (G1, 1)):                       # Giebel mit Fachwerk und Rundfenster
        K_ = dict(O=(x, 0, 0), U=Z, V=Y, W=(w, 0, 0)); m.extr('Putz', [(-E+.35, T_-.05), (E-.35, T_-.05), (0, F-.12)], -.55, -.04, bevel=.02, seg=1, **K_)
        m.extr('Wood', circle(0, 11.0, .92, 30), -.10, .10, holes=[circle(0, 11.0, .72, 26)], bevel=.03, seg=2, **K_); m.extr('Lamp_Fenster', circle(0, 11.0, .75, 24), -.10, .02, bevel=.01, seg=1, **K_); wuerfel(m, 'Wood', (x-.05 if w > 0 else x-.06, 10.25, -.05), (x+.06 if w > 0 else x+.05, 11.75, .05), .02); wuerfel(m, 'Wood', (x-.05, 10.95, -.75), (x+.05, 11.05, .75), .02)
        strebe(m, (x, T_+.12, -E+.5), (x, T_+.12, E-.5), .22, .20, 'Wood', X)
        for s in (-1, 1): strebe(m, (x, T_+.2, s*3.6), (x, 11.6, s*2.95), .18, .18, 'Holz2', X); strebe(m, (x, T_+.2, s*1.3), (x, 10.35, s*.85), .18, .18, 'Holz2', X)
    m.tube('Cream', [(G0-.30, F+.20, 0), (G1+.30, F+.20, 0)], .19, 12); [m.ball('Brass', (x, F+.20, 0), .26, 14, 9) for x in (G0-.35, G1+.35)]
    # Zahnradschild ueber der Einfahrt
    c = (-13.6, 11.15, 6.55); W = norm((0, .10, 1)); V_ = norm((0, 1, -.10)); [m.tube('Wood', [(c[0]+s*1.7, 9.6, 6.6), (c[0]+s*1.7, 11.0, 6.45), (c[0]+s*1.7, 11.0, 4.6)], .10, 10, .2) for s in (-1, 1)]
    m.extr('Wood', rect(-2.6, -.78, 2.6, .78, .4, 8), -.14, .08, c, X, V_, W, bevel=.05, seg=3); m.extr('Cream', rect(-2.42, -.60, 2.42, .60, .3, 8), 0, .115, c, X, V_, W, bevel=.02, seg=2)
    for s in (-1, 1): m.box('Wood', add(c, (s*2.70, 0, -.03)), (.62, .46, .16), .04, seg=2); m.tube('Brass', [add(c, (s*2.75, 0, 0)), add(c, add((s*2.75, 0, 0), mul(W, .30)))], .07, 12)
    w = lambda x, y: (x*.83-y*.56, x*.56+y*.83); k = [w(x, y) for x, y in ((-1.05, -.13), (.45, -.13), (.62, -.34), (.98, -.34), (.80, -.12), (.80, .12), (.98, .34), (.62, .34), (.45, .13), (-1.05, .13))]; m.extr('Tank', fillet([(x, y, .07) for x, y in k]), .10, .20, c, X, V_, W, bevel=.03, seg=2)
    for i, (x, r, z_, f, u) in enumerate(((-2.75, .98, 12, 'Accent', 1), (2.75, .98, 12, 'Mustard', -1), (3.985, .52, 6, 'Tank', 2))):
        q = f'Zahnrad_{i}'; m.node(q, R, add(c, add(mul(W, .26), (x, (.0 if i < 2 else .79), 0)))); zahnrad(m, f, (0, 0, 0), W, r, z_, .18, phase=PH if i == 2 else 0.); dreht(m, q, W, u); m.use(R)
    m.tube('Wood', [(c[0]+3.98, 9.6, 6.3), (c[0]+3.98, 11.85, 6.36), (c[0]+3.985, 11.94, 6.70)], .09, 9)
    # Schmiedeterrasse: Steinplatten, Gelaender, Lavatopf am Kranbalken, Kamin
    dielen(m, X0+.05, G0-.45, -6.95, 6.95, 9.66, 'z', 1.15, .10, 1.2, 31, ('Stone', 'Fels', 'StoneDark', 'Stone')); P = [(X0+.12, 6.85), (X0+.12, 3.4), (X0+.12, 0), (X0+.12, -3.4), (X0+.12, -6.85)]; P = [(G0-.6, 6.85), (-23.5, 6.85)]+P+[(-23.5, -6.85), (G0-.6, -6.85)]
    for x, z_ in P: wuerfel(m, 'Wood', (x-.09, 9.62, z_-.09), (x+.09, 10.62, z_+.09), .025, seg=1); m.ball('Accent', (x, 10.68, z_), .12, 10, 6)
    for (x, z_), (u, v) in zip(P, P[1:]): strebe(m, (x, 10.5, z_), (u, 10.5, v), .11, .10, 'Cream', Y); strebe(m, (x, 10.08, z_), (u, 10.08, v), .09, .08, 'Cream', Y)
    lavatopf(m, 'Lavatopf', R, (-23.55, 9.66, 3.9), 1.42); m.use(R)
    for s in (-1, 1): strebe(m, (-23.55, 9.6, 3.9+s*2.35), (-23.55, 13.9, 3.9+s*.35), .24, .24, 'Wood', X)
    strebe(m, (-23.55, 13.75, 3.15), (-23.55, 13.75, 4.65), .30, .30, 'Holz2', X)
    q = 'Kranhaken'; m.node(q, R, (-23.55, 13.63, 3.9)); m.tube('Trim', [(0, 0, 0), (0, -.72, 0)], .035, 8); m.ball('Brass', (0, -.74, 0), .13, 12, 7); m.tube('Steel', [(0, -.80, 0), (0, -.98, 0), (0, -1.12, .11), (0, -1.02, .22), (0, -.95, .20)], .04, 8, .05); pendelt(m, q, X, .10, 3); m.use(R)
    kamin(m, 'Rauch', R, -23.4, -4.4, 9.6, 14.2, 1.45); fass(m, -21.9, 9.66, -1.2, .42, 1.05); fass(m, -22.0, 9.66, -2.2, .36, .9, 'Holz2'); kiste(m, -25.2, 9.66, -1.4, .95, .15); kiste(m, -25.1, 9.66, .0, .7, -.2, 'Tank'); kiste(m, -25.2, 10.61, -1.4, .6, .5, 'Mustard')
    for i in range(3): m.ball('Basalt' if i else 'Lava', (-22.1+.33*i, 9.80, 1.5+.2*(i % 2)), (.24, .18, .22), 10, 6)
    # Laternen und Wimpel nur oberhalb der Rampenzone (y > 7,8)
    for i, x in enumerate((-25.0, -19.0, -9.0)): laterne(m, f'Laterne_{i}', R, (x, 9.10, 7.02 if False else 7.24), .95, i*1.4, Z, .18)
    wuerfel(m, 'Trim', (X0+.3, 9.02, 7.10), (X1-.3, 9.10, 7.28), .02)
    wimpel(m, 'Wimpel_0', R, (G1-.3, F+.2, 0), 2.3, 1.7, 'Mustard', 'Cream', .4); wimpel(m, 'Wimpel_1', R, (X0+.12, 10.6, 6.85), 2.0, 1.3, 'Accent', 'Cream', 2.0)
    for i in range(3):                                    # Deckenleuchten zwischen den Balken
        x = -10.2-5.7*i; m.lathe('Brass', [(0, 9.40), (.62, 9.40), (.66, 9.32), (.55, 9.27), (0, 9.27)], (x, 0, -4.15), Y, 28); m.lathe('Lamp', [(0, 9.30), (.50, 9.30), (.44, 9.245), (0, 9.24)], (x, 0, -4.15), Y, 24)
    # Hebebuehne: feste Huelsen, bewegte Plattform mit Kolben
    for x in (-11.6, -8.8):
        m.extr('Stone', rect(x-.34, -4.49, x+.34, -3.81, .08, 4), -.05, .17, (0, 0, 0), X, Z, Y, bevel=.04, seg=2); m.lathe('Tank', [(.124, .15), (.20, .15), (.20, .26), (.178, .30), (.178, 2.26), (.198, 2.28), (.198, 2.38), (.124, 2.38)], (x, 0, -4.15), Y, 26, 35); ring(m, 'Cream', (x, 1.3, -4.15), Y, .17, .19, .12, 26, .003)
    wuerfel(m, 'Trim', (loch[0], 2.47, loch[1]+.16), (loch[0]+.18, 2.565, loch[3]), .01); wuerfel(m, 'Trim', (loch[2]-.18, 2.47, loch[1]+.16), (loch[2], 2.565, loch[3]), .01)
    m.use('Joint_Lift'); m.extr('Trim', rect(-2.40, -2.40, 2.40, 2.40, .10, 3), -.20, -.045, (0, 0, 0), X, Z, Y, bevel=.03, seg=2); m.extr('Mustard', rect(-2.39, -2.39, 2.39, 2.39, .10, 3), -.07, 0, (0, 0, 0), X, Z, Y, [rect(-2.12, -2.12, 2.12, 2.12, .05, 2)], .018, 2)
    dielen(m, -2.10, 2.10, -2.10, 2.10, -.004, 'x', .42, .05, 9, 3, ('Tank', 'TankDeep')); [m.tube('Steel', [(x, -.18, 0), (x, -1.85, 0)], .107, 24) for x in (-1.4, 1.4)]
    for s in (-1, 1): wuerfel(m, 'Accent', (s*1.05-.32, -.02, -1.5), (s*1.05+.32, .004, 1.5), .004, seg=1, cs=1)
    # Schwingtor: gleiche Huelle, warme Paneele; Unterseite ist geschlossen die Schauseite
    m.use('Joint_GarageDoor'); n = 9; q = 6.36/n
    for i in range(n):
        z_ = -.03-q*(i+.5); m.box('Mustard' if i in (0, 8) else 'Cream' if i % 2 else 'Putz', (0, .0, z_), (17.70, .105, q-.022), .030, seg=2, cs=2)
        if lod < 2 and i % 2: wuerfel(m, 'Wood', (-8.76, .045, z_-.05), (8.76, .066, z_+.05), .008, seg=1, cs=1)
    for s in (-1, 1): wuerfel(m, 'Wood', (s*8.80-.06, -.066, -6.38), (s*8.80+.06, .066, -.03), .015, seg=1); m.tube('Steel', [(s*8.72, 0, 0), (s*8.875, 0, 0)], .028, 12)
    for x in (-6.4, -3.9, 3.9, 6.4): m.extr('Wood', circle(x, -2.15, .55, 26), -.072, .072, (0, 0, 0), X, Z, Y, [circle(x, -2.15, .42, 22)], .018, 2); m.extr('Lamp_Fenster', circle(x, -2.15, .44, 20), -.060, .060, (0, 0, 0), X, Z, Y, bevel=.008, seg=1)
    if m.bis(1): m.extr('Accent', circle(0, -2.9, 1.35, 36), -.070, -.04, (0, 0, 0), X, Z, Y, [circle(0, -2.9, 1.18, 32)], .010, 1); flake(m, (0, -.052, -2.9), X, Z, (0, -1, 0), 4.6, 0, 'Tank')
    m.extr('Accent', rect(-8.86, -6.41, 8.86, -6.33, .02, 1), -.066, .066, (0, 0, 0), X, Z, Y, bevel=.012, seg=1)
    m.use(R)
    for x in (-25.67, -7.28): wuerfel(m, 'Trim', (x-.09, 9.12, 6.56), (x+.09, 9.35, 6.80), .02)
    for a, b in ((-25.62, -25.34), (-7.61, -7.33)): m.tube('Steel', [(a, 9.24, 6.68), (b, 9.24, 6.68)], .020, 10)
    # Werkbank in der Collidergroesse 0,8 x 1,1 x 2
    x0, x1, z0, z1 = -25.6, -24.8, -6.65, -4.65; wuerfel(m, 'WoodDark', (x0+.03, H-.015, z0+.05), (x1-.09, H+.15, z1-.05), .02); wuerfel(m, 'Tank', (x0+.02, H+.13, z0+.03), (x1-.05, H+.98, z1-.03), .045); m.extr('Wood', rect(x0, z0, x1, z1, .05, 3), H+.96, H+1.1, (0, 0, 0), X, Z, Y, bevel=.028, seg=2)
    for i in range(3):
        for j in (0, 1): c_ = z0+.36+i*.64; wuerfel(m, 'Cream', (x1-.08, H+.20+j*.37, c_-.28), (x1-.02, H+.53+j*.37, c_+.28), .02); m.tube('Brass', [(x1-.03, H+.38+j*.37, c_-.10), (x1-.004, H+.38+j*.37, c_-.10), (x1-.004, H+.38+j*.37, c_+.10), (x1-.03, H+.38+j*.37, c_+.10)], .012, 7, .008)
    return m
if __name__ == '__main__':
    w = sys.argv[sys.argv.index('--nur')+1] if '--nur' in sys.argv else ''
    for s in ('left', 'right'):
        if w in ('', s): lods(lambda l: werkstatt(l) if s == 'left' else spiegeln(werkstatt(l)), 'workshop', 'workshop_'+s, lambda l: f'workshop/workshop_{s}_lod{l}.glb', **K)
