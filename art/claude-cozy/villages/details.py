"""Dorfdetails, je Modell ein eigenes GLB mit Root in Bodenmitte. Zaun-, Steg- und Verandamodul reihen sich entlang X (Zaun, Veranda) bzw. Z (Steg)."""
from haeuser import *
from cozykit import _n
G = lambda f: (lambda lod: (lambda m: (aussen.__setitem__(0, True), f(m), aussen.__setitem__(0, False), m)[-1])(Dorf(lod)))
def detail(f): g = G(f); g.__doc__ = f.__doc__; g.__name__ = f.__name__; return g
def blumen(m, x, z, y, r, n, seed, f=('Mustard', 'Violet', 'Cream', 'Orange')):
    q = random.Random(seed)
    for i in range(n): a, d = 2.4*i+q.uniform(-.3, .3), r*math.sqrt((i+.5)/n); p = (x+d*math.cos(a), y, z+d*math.sin(a)); g = q.uniform(.09, .13); m.ball(('Moos', 'Meadow')[i % 2], p, (g, g*1.1, g), 8, 5); m.ball(f[i % len(f)], add(p, (0, g*1.15, 0)), .045, 7, 4) if m.lod < 2 and i % 3 else None
def schindeldach(m, B, T, hw, p, ue, f1, f2, seed, zapf=.28, **k): dach(m, 'Dach', [[(-B/2-ue, hw-p*ue), (0, hw+p*B/2)], [(B/2+ue, hw-p*ue), (0, hw+p*B/2)]], -T/2, T/2, f1, f2, seed=seed, reihe=.5, breite=.5, zapf=zapf, kugel=False, **k)
@detail
def brunnen(m):
    """Dorfbrunnen mit Schindeldach, Winde und Eimer"""
    z = random.Random(2); n = 12
    m.lathe('StoneDark', [(.62, -.5), (.90, -.5), (.90, .80), (.62, .80)], (0, 0, 0), Y, 24)
    for r in range(3):
        for i in range(n): a = 2*math.pi*(i+(r % 2)*.5)/n; d = (math.cos(a), 0, math.sin(a)); m.box(STEIN[z.randrange(5)], add(mul(d, .84), (0, -.10+.31*r, 0)), (.32+z.uniform(0, .04), .30, 2*math.pi*.98/n-.02), .06, U=d, V=Y, W=cross(d, Y), seg=1, cs=2)
    ring(m, 'Fels', (0, .74, 0), Y, .60, 1.06, .14, 28, .04); m.lathe('IceDeep', [(0, .30), (.64, .30), (.64, .36), (0, .36)], (0, 0, 0), Y, 20)
    for s in (-1, 1): wuerfel(m, 'Wood', (s*.86-.08, .80, -.08), (s*.86+.08, 2.36, .08), .03); strebe(m, (s*.80, 1.95, 0), (s*.40, 2.34, 0), .09, .09, 'Holz2', Z)
    m.tube('Holz2', [(-1.04, 1.62, 0), (1.04, 1.62, 0)], .075, 12); ring(m, 'Shade', (-.16, 1.62, 0), X, .07, .115, .32, 16); m.tube('Trim', [(1.03, 1.62, 0), (1.14, 1.62, 0), (1.14, 1.34, 0), (1.32, 1.34, 0)], .025, 8, .03); m.ball('Accent', (1.32, 1.34, 0), .05, 9, 6)
    wuerfel(m, 'Wood', (-1.15, 2.30, -.09), (1.15, 2.45, .09), .03); c = m.cur; m.node('Eimer', R0, (0, 1.51, -.0)); m.tube('Shade', [(0, .04, 0), (0, -.28, 0)], .014, 6); m.tube('Trim', [(-.15, -.50, 0), (-.13, -.32, 0), (0, -.27, 0), (.13, -.32, 0), (.15, -.50, 0)], .012, 6, .05); m.lathe('Wood', [(0, -.74), (.13, -.74), (.17, -.46), (.14, -.46), (.115, -.70), (0, -.70)], (0, 0, 0), Y, 16, 40); ring(m, 'Trim', (0, -.56, 0), Y, .13, .170, .04, 16); pendelt(m, 'Eimer', Z, .05, 3); m.use(c)
    m2 = 1.15; dachq = [[(-.98, 2.28), (0, 3.02)], [(.98, 2.28), (0, 3.02)]]; q0 = m.nodes[R0]['prims']; m.nodes[R0]['prims'] = {}
    # First entlang X: Dach entlang Z bauen und drehen
    w = Dorf(m.lod); dach(w, 'Dach', dachq, -1.32, 1.32, 'Paint', 'DachRot', seed=31, reihe=.55, breite=.55, zapf=.26, kugel=False); [w.extr('Holz2', [(-.80, 2.28), (.80, 2.28), (0, 2.88)], -.03, .03, (0, 0, s*.86), X, Y, Z, bevel=.01, seg=1) for s in (-1, 1)]; dreh90(w); m.nodes[R0]['prims'] = q0; anfuegen(m, w, 'D_')
    m.Z('Brunnen', 0, 0, 1.06, -.5, .90); haube(m, 'Rand', (-.52, .87, -.66), (.34, .16), .12, 1, norm((.78, 0, -.62))); haube(m, 'Rand', (.40, .87, .74), (.34, .16), .12, 2, norm((.88, 0, -.47)))
@detail
def zaun(m):
    """Zaunfeld 2,0 m entlang X, Pfosten nur am Anfang; Reihe mit zaun_pfosten abschliessen"""
    pf(m, -1.0); z = random.Random(3)
    for y in (.30, .72): strebe(m, (-1.0, y, .05), (1.0, y, .05), .10, .06, 'Holz2', Z)
    for i in range(7): x = -.79+i*.262; h = .96+z.uniform(-.05, .04); m.extr('Cream', [(x-.08, .05), (x+.08, .05), (x+.08, h-.10), (x, h), (x-.08, h-.10)], -.035, .012, bevel=.012, seg=1); schneefeld(m, 'Latte', (x-.075, h-.085, -.045), X, Z, Y, [(0, 0), (.15, 0), (.15, .07), (0, .07)], .11, i, .03, .012) if i % 2 == 0 else None
    m.K('Zaun', -1.06, 1.0, 0, 1.0, -.07, .10)
def pf(m, x): wuerfel(m, 'Wood', (x-.075, -.55, -.03), (x+.075, 1.08, .12), .03); m.ball('Accent', (x, 1.12, .045), .085, 12, 8); haube(m, 'Pfosten', (x, 1.17, .045), .075, .07, 3)
@detail
def zaun_pfosten(m):
    """Endpfosten fuer Zaunreihen"""
    pf(m, 0.); m.K('Pfosten', -.09, .09, 0, 1.1, -.05, .14)
@detail
def gartentor(m):
    """Gartentor mit Bogen, lichte Breite 1,3 m"""
    for s in (-1, 1): wuerfel(m, 'Wood', (s*.78-.09, -.55, -.09), (s*.78+.09, 2.05, .09), .035); strebe(m, (s*.72, 1.62, 0), (s*.34, 2.02, 0), .09, .09, 'Holz2', Z); m.K('Pfosten', s*.78-.10, s*.78+.10, 0, 2.1, -.10, .10); m.ball('Accent', (s*.98, 2.13, 0), .09, 10, 7)
    wuerfel(m, 'Wood', (-1.0, 2.02, -.10), (1.0, 2.20, .10), .04); schneefeld(m, 'Sturz', (-1.0, 2.185, -.10), X, Z, Y, [(.10, 0), (1.90, 0), (1.90, .20), (.10, .20)], .15, 4, .08, .03); zapfen_reihe(m, (-.9, 2.03, -.07), (.9, 2.03, -.07), 3, .22, 5)
    [m.box('Trim', (-.655, y, -.005), (.09, .06, .05), .008, seg=1) for y in (.32, .72)]; c = m.cur; m.node('Tor', R0, (-.61, .10, -.02), quat(Y, 0)); m.extras['Tor'] = dict(art='tuer', winkel_geschlossen=0, winkel_offen=-86, achse=[0, 1, 0], dauer_s=.65); [m.box('Holz2', (.64, y, .04), (1.24, .09, .05), .015, seg=1) for y in (.20, .62)]; strebe(m, (.10, .24, .045), (1.20, .58, .045), .08, .045, 'Holz2', Z)
    for i in range(6): x = .11+i*.212; h = .78+.16*math.sin(math.pi*(i+.5)/6); m.extr('Cream', [(x-.08, .04), (x+.08, .04), (x+.08, h-.08), (x, h), (x-.08, h-.08)], -.035, .02, bevel=.012, seg=1)
    m.tube('Trim', [(0, .1, .04), (0, .75, .04)], .025, 7); m.ball('Brass', (1.20, .52, -.06), .035, 8, 6); m.use(c); m.swing('Tuer', 'Tor', 'rotation', [.65*i/8 for i in range(9)], [quat(Y, math.radians(-86*t*t*(3-2*t))) for t in (i/8 for i in range(9))]); m.tueren['Tor'] = dict(gelenk=[-.61, .10, -.02], geschlossen=0, offen=-86, blatt=[0, 1.28, 0, .95]); m.anker('Anker_Tor', (0, 0, -.9), quat(Y, math.pi), zweck='Tor benutzen', lichte_breite_m=1.3)
@detail
def laternenmast(m):
    """Wegelaterne"""
    [m.box('Fels' if i % 2 else 'Stone', (.17*math.cos(a), .04, .17*math.sin(a)), (.22, .30, .24), .06, U=(math.cos(a), 0, math.sin(a)), V=Y, W=(-math.sin(a), 0, math.cos(a)), seg=1) for i, a in enumerate(math.pi*2*k/5 for k in range(5))]; wuerfel(m, 'Wood', (-.075, -.55, -.075), (.075, 2.75, .075), .03); strebe(m, (0, 2.52, 0), (.72, 2.52, 0), .10, .10, 'Wood', Z); strebe(m, (.05, 2.08, 0), (.44, 2.47, 0), .08, .08, 'Holz2', Z); m.ball('Accent', (0, 2.80, 0), .10, 12, 8); lampe(m, 0, (.60, 2.47, 0), .85); m.Z('Mast', 0, 0, .28, -.2, 2.8); haube(m, 'Kopf', (0, 2.87, 0), .09, .08, 1); schneefeld(m, 'Arm', (.10, 2.56, -.05), X, Z, Y, [(0, 0), (.58, 0), (.58, .10), (0, .10)], .12, 2, .04, .015); haube(m, 'Fuss', (-.12, .17, -.12), (.17, .11), .10, 3)
@detail
def wegweiser(m):
    """Wegweiser mit drei Pfeilbrettern; Schriftflaechen als Anker Schrift_0..2"""
    wuerfel(m, 'Wood', (-.08, -.55, -.08), (.08, 2.42, .08), .03); [m.box(STEIN[i], (.16*math.cos(i*1.57+.5), .02, .16*math.sin(i*1.57+.5)), (.26, .22, .22), .07, seg=1) for i in range(4)]
    for i, (y, s, a, f) in enumerate(((2.06, 1, .10, 'Mustard'), (1.68, -1, -.12, 'Tank'), (1.32, 1, .28, 'Accent'))): U = (math.cos(a), 0, math.sin(a)); W = cross(U, Y); W = mul(W, -1) if W[2] > 0 else W; o = add((0, y, 0), mul(W, .095)); m.extr(f, [(-s*.28, -.13), (s*.62, -.13), (s*.82, 0), (s*.62, .13), (-s*.28, .13)], -.03, .03, o, U, Y, W, bevel=.018, seg=2); m.extr('Cream', [(-s*.20, -.08), (s*.58, -.08), (s*.69, 0), (s*.58, .08), (-s*.20, .08)], 0, .037, o, U, Y, W, bevel=.004, seg=1); m.anker(f'Schrift_{i}', add(add(o, mul(U, s*.20)), mul(W, .04)), quat(Y, math.atan2(W[0], W[2])), zweck='Ortsname', breite_m=.75, hoehe_m=.15); schneefeld(m, 'Brett', add(o, add(mul(U, s*.17-.42), add((0, .122, 0), mul(W, -.025)))), U, W, Y, [(0, 0), (.84, 0), (.84, .05), (0, .05)], .10, i, .02, .012)
    m.extr('Paint', [(-.17, 2.40), (.17, 2.40), (0, 2.62)], -.17, .17, bevel=.02, seg=1); m.Z('Pfahl', 0, 0, .22, 0, 2.5); haube(m, 'Kopf', (0, 2.56, 0), (.09, .13), .11, 3)
@detail
def bank(m):
    """Dorfbank mit Lehne, blickt nach -Z"""
    for s in (-1, 1): wuerfel(m, 'WoodDark', (s*.62-.07, -.12, -.20), (s*.62+.07, .40, .20), .03); strebe(m, (s*.62, .30, .17), (s*.62, .96, .30), .10, .10, 'WoodDark', X)
    [m.box('Holz2', (0, .43, z), (1.56, .07, .145), .02) for z in (-.17, 0, .17)]; [m.box('Wood', (0, y, .19+.197*(y-.40)-.02*0), (1.56, .15, .055), .02, V=norm((0, 1, .197)), W=norm((0, -.197, 1))) for y in (.64, .84)]
    m.K('Bank', -.80, .80, 0, .48, -.26, .34); m.anker('Anker_Sitz_0', (-.38, .465, -.02), quat(Y, math.pi), zweck='sitzen'); m.anker('Anker_Sitz_1', (.38, .465, -.02), quat(Y, math.pi), zweck='sitzen'); schneefeld(m, 'Sitz', (-.78, .455, -.24), X, Z, Y, [(.02, 0), (1.54, 0), (1.54, .42), (.02, .42)], .14, 4, .12, .03); schneefeld(m, 'Lehne', (-.78, .905, .26), X, Z, Y, [(.02, 0), (1.54, 0), (1.54, .055), (.02, .055)], .10, 5, .02, .012)
@detail
def holzlager(m):
    """ueberdachter Brennholzstapel"""
    for x in (-1.12, 1.12): [wuerfel(m, 'Wood', (x-.06, -.4, z-.06), (x+.06, 1.62 if z > 0 else 1.42, z+.06), .02, seg=1) for z in (-.34, .34)]; strebe(m, (x, 1.36, -.55), (x, 1.68, .58), .10, .10, 'WoodDark', X)
    [wuerfel(m, 'WoodDark', (-1.10, .06, z-.05), (1.10, .16, z+.05), .02, seg=1) for z in (-.24, .24)]; holzstapel(m, 0, .15, 0, 10, 7, .62, .10, Z, 5); V_ = norm((0, .32, 1.13)); N = norm((0, 1.13, -.32)); O = (-1.36, 1.41, -.60); L = 1.24; m.extr('WoodDark', rect(0, 0, 2.72, L), 0, .06, O, X, V_, N, bevel=.015, seg=1); schindeln(m, add(O, mul(N, .04)), X, 2.72, V_, N, L, 'Tank', 'DachTeal', .5, .5, 7, .08); schneefeld(m, 'Dach', add(O, mul(N, .07)), X, V_, N, [(-.02, -.06), (2.74, -.06), (2.74, L), (-.02, L)], .28, 8, .1); zapfen_reihe(m, add(O, (.1, .0, 0)), add(O, (2.62, .0, 0)), 3, .24, 6); m.K('Holzlager', -1.20, 1.20, 0, 1.7, -.42, .42)
@detail
def hackklotz(m):
    """Hackklotz mit Beil und Scheiten"""
    stamm(m, (0, -.08, 0), (0, .50, 0), .30, 'WoodDark'); m.tube('Holz2', [(.02, .58, 0), (-.42, .98, .04)], .024, 8); D = norm((-.74, .67, .07)); U = norm(cross(D, Z)); m.extr('Steel', [(-.03, -.05), (.08, -.05), (.20, -.10), (.20, .10), (.08, .05), (-.03, .05)], -.022, .022, (.03, .575, 0), mul(U, 1 if U[1] < 0 else -1), D, norm(cross(U, D)), bevel=.008, seg=1)
    for x, z, a in ((.62, .14, .4), (.55, -.38, 1.2), (-.52, -.42, 2.3), (-.62, .34, .2)): d = (math.cos(a), 0, math.sin(a)); stamm(m, add((x, .08, z), mul(d, -.21)), add((x, .08, z), mul(d, .21)), .09, 'Holz2')
    m.Z('Klotz', 0, 0, .32, 0, .5); haube(m, 'Klotz', (-.08, .495, .05), (.20, .17), .12, 2); haube(m, 'Scheit', (.62, .15, .14), (.17, .07), .08, 3, norm((.92, 0, .39)))
@detail
def handkarren(m):
    """Handkarren mit Milchkannen"""
    y = .52; dielen(m, -.42, .42, -.80, .62, y, 'z', .21, .06, 9, 2); [wuerfel(m, 'Tank', (s*.46-.03, y-.08, -.82), (s*.46+.03, y+.30, .64), .015, seg=1) for s in (-1, 1)]; [wuerfel(m, 'Tank', (-.43, y-.07, z-.03), (.43, y+.28, z+.03), .015, seg=1) for z in (-.79, .61)]
    m.tube('Trim', [(-.68, .40, .0), (.68, .40, .0)], .035, 9); [wuerfel(m, 'WoodDark', (s*.34-.04, .36, -.75), (s*.34+.04, y-.05, 1.42), .02, seg=1) for s in (-1, 1)]; m.tube('Wood', [(-.40, .41, 1.40), (.40, .41, 1.40)], .032, 9); wuerfel(m, 'WoodDark', (-.05, .0, .54), (.05, .47, .62), .02, seg=1)
    for s in (-1, 1):
        o = (s*.60, .40, 0); ring(m, 'Wood', (s*.60-.035, .40, 0), X, .31, .39, .07, 28); ring(m, 'Trim', (s*.60-.04, .40, 0), X, .385, .405, .08, 28); m.lathe('Holz2', [(0, -.07), (.08, -.07), (.08, .07), (0, .07)], o, X, 14)
        for i in range(8 if m.lod < 2 else 4): a = math.pi*2*i/(8 if m.lod < 2 else 4); d = (0, math.cos(a), math.sin(a)); m.tube('Holz2', [add(o, mul(d, .06)), add(o, mul(d, .33))], .020, 6)
    for x, z in ((-.20, -.42), (.18, -.30), (-.06, .14)): m.lathe('Steel', [(0, 0), (.14, 0), (.15, .02), (.15, .34), (.09, .44), (.09, .50), (.11, .52), (.11, .57), (0, .58)], (x, y-.005, z), Y, 18, 40); haube(m, 'Kanne', (x, y+.565, z), .09, .07, int(z*9))
    m.K('Karren', -.70, .70, 0, 1.0, -.84, 1.44); schneefeld(m, 'Ladung', (-.42, y-.01, -.76), X, Z, Y, [(.0, .56+.40), (.84, .56+.40), (.84, 1.34), (.0, 1.34)], .13, 5, .1, .0)
@detail
def briefkasten(m):
    """Briefkasten auf Pfosten"""
    wuerfel(m, 'Wood', (-.055, -.5, -.055), (.055, 1.02, .055), .02); m.box('Holz2', (0, 1.03, 0), (.32, .06, .50), .015, seg=1); P = [(-.15, 0), (.15, 0), (.15, .16)]+[(.15*math.cos(a), .16+.15*math.sin(a)) for a in (math.pi*(i+1)/9 for i in range(8))]+[(-.15, .16)]; m.extr('Accent_Email', P, -.26, .26, (0, 1.055, 0), X, Y, Z, bevel=.02, seg=2); m.extr('Cream', rect(-.10, .13, .10, .17), .255, .272, (0, 1.055, 0), X, Y, (0, 0, -1), bevel=.004, seg=1); m.ball('Brass', (0, 1.13, -.275), .022, 7, 5)
    m.tube('Trim', [(.16, 1.16, .10), (.175, 1.42, .10)], .012, 6); m.extr('Mustard_Email', rect(0, 0, .16, .11), -.008, .008, (.172, 1.33, .10), Z, Y, X, bevel=.004, seg=1); m.Z('Pfahl', 0, 0, .20, 0, 1.4); haube(m, 'Kasten', (0, 1.345, 0), (.13, .25), .12, 3)
@detail
def hochbeet(m):
    """Hochbeet mit Kohl und Blumen"""
    [m.box('Wood', (0, .13+.22*i, s*.44), (1.72, .20, .07), .02, seg=1) for i in range(2) for s in (-1, 1)]; [m.box('Wood', (s*.86, .13+.22*i, 0), (.07, .20, .82), .02, seg=1) for i in range(2) for s in (-1, 1)]; [wuerfel(m, 'Holz2', (a*.84-.05, -.3, b*.42-.05), (a*.84+.05, .54, b*.42+.05), .015, seg=1) for a in (-1, 1) for b in (-1, 1)]; wuerfel(m, 'Dark', (-.83, -.05, -.41), (.83, .40, .41), .03, seg=1)
    for i, x in enumerate((-.60, -.20)):
        for z in (-.18, .20): m.ball('Meadow', (x, .50, z), (.15, .13, .15), 12, 7); [m.ball('Moos', (x+.13*math.cos(a), .46, z+.13*math.sin(a)), (.10, .07, .10), 8, 5) for a in (.4, 1.66, 2.9, 4.2, 5.4)] if m.lod < 2 else None
    blumen(m, .45, 0, .44, .30, 11, 5); m.K('Beet', -.92, .92, 0, .55, -.50, .50); schneefeld(m, 'Beet', (-.80, .385, -.38), X, Z, Y, [(0, 0), (1.60, 0), (1.60, .76), (0, .76)], .13, 6, .1, .0); [haube(m, 'Rand', (x, .445, s*.44), (.36, .035), .08, int(x*9)+s, X) for x in (-.4, .4) for s in (-1, 1)]
@detail
def waescheleine(m):
    """Waescheleine mit Tuch, Decke und Socken; Stoffe wehen im Clip Leben"""
    for s in (-1, 1): wuerfel(m, 'Wood', (s*1.6-.06, -.55, -.06), (s*1.6+.06, 1.95, .06), .025); wuerfel(m, 'Holz2', (s*1.6-.05, 1.80, -.36), (s*1.6+.05, 1.90, .36), .02, seg=1); m.Z('Pfosten', s*1.6, 0, .10, 0, 2.)
    le = lambda t, z: (-1.6+3.2*t, 1.90-.16*math.sin(math.pi*t), z); [m.tube('Shade', [le(i/8, z) for i in range(9)], .010, 5) for z in (-.28, .28)]; c = m.cur
    for i, (t0, t1, h, f, z) in enumerate(((.10, .34, .86, 'Cream', -.28), (.40, .62, .70, 'Accent', -.28), (.20, .42, .60, 'Mustard', .28), (.55, .86, .92, 'Tank', .28))):
        n = 6; q = f'Tuch_{i}'; a = le((t0+t1)/2, z); m.node(q, R0, a); m.loft(f+'_Stoff', [[(x, y, .018*e+.05*math.sin(9*x+3*k)*k/3) for e, ks in ((-1, range(4)), (1, range(3, -1, -1))) for k in ks for y in (yo-h*k/3,)] for x, yo in ((le(t0+(t1-t0)*j/n, z)[0]-a[0], le(t0+(t1-t0)*j/n, z)[1]-a[1]+.018) for j in range(n+1))], 60); [m.box('Holz2', (e*(t1-t0)*1.35, le(.5*(t0+t1)+e*(t1-t0)*.42, z)[1]-a[1]+.01, 0), (.025, .09, .055), .008, seg=1) for e in (-1, 1)]; pendelt(m, q, X, .10, 3, i*.9)
    m.use(c); [haube(m, 'Pfosten', (s*1.6, 1.935, 0), (.055, .055), .06, 4) for s in (-1, 1)]; [zapfen_reihe(m, (-1.2, 1.79, z), (1.2, 1.79, z), 2.5, .14, int(z*10)+9) for z in (-.28, .28)]
@detail
def steg(m):
    """Stegmodul 2,0 m entlang Z, 1,8 m breit, Laufflaeche y 0,30; aneinanderreihbar fuer Bach und Teich"""
    n = 7; [wuerfel(m, ('Wood', 'Holz2')[i % 2], (-.90, .22, -1+2*i/n+.012), (.90, .30, -1+2*(i+1)/n-.012), .018, seg=1) for i in range(n)]; [wuerfel(m, 'WoodDark', (s*.66-.07, .06, -.998), (s*.66+.07, .225, .998), .02, seg=1) for s in (-1, 1)]
    for s in (-1, 1): stamm(m, (s*.97, -1.4, 0), (s*.97, 1.02, 0), .085, 'WoodDark'); m.tube('Shade', [(s*.97, .78, -1.0), (s*.97, .84, -.5), (s*.97, .93, 0), (s*.97, .84, .5), (s*.97, .78, 1.0)], .022, 7); haube(m, 'Pfahl', (s*.97, 1.01, 0), .075, .08, 2); m.K('Pfahl', s*.97-.09, s*.97+.09, .3, 1.0, -.09, .09)
    wuerfel(m, 'WoodDark', (-.98, .00, -.08), (.98, .10, .08), .02, seg=1); m.K('Steg', -.90, .90, .0, .30, -1., 1.); schneefeld(m, 'Steg', (-.9, .288, -1), X, Z, Y, [(.0, .0), (1.80, 0), (1.80, 2.), (0, 2.)], .14, 7, .10, .03); [zapfen_reihe(m, (s*.88, .22, -.95), (s*.88, .22, .95), 3, .22, s+4) for s in (-1, 1)]
@detail
def ruderboot(m):
    """Ruderboot der Fischerhuette, Bug nach -Z"""
    R = []; K = ((-1.45, .04, .34, .52), (-1.2, .26, .12, .47), (-.7, .47, .03, .43), (0, .55, .0, .41), (.7, .50, .02, .43), (1.15, .40, .08, .47)); W_ = lambda b, y0, y1, z, d: [(e*max(.012, b*q-d), y0+(y1-y0)*h+(d if h < .5 else 0), z) for e, L in ((-1, ((1, 1), (.90, .5), (.55, .06))), (1, ((.55, .06), (.90, .5), (1, 1)))) for q, h in L]
    A = [W_(b, y0, y1, z, 0) for z, b, y0, y1 in K]; I = [W_(b, y0, y1, z, .045) for z, b, y0, y1 in K]; m.loft('Tank', [a+i[::-1] for a, i in zip(A, I)], 50); m.extr('Tank', [(p[0], p[1]) for p in A[-1]], 0, .05, (0, 0, 1.13), X, Y, Z, bevel=.008, seg=1)
    for s in (0, -1): sweep(m, 'Cream', [add(a[s], (0, .01, 0)) for a in A], Y, .07, .05, .4, n=2)
    [m.box('Wood', (0, .31, z), (w, .045, .22), .015, seg=1) for z, w in ((-.55, .80), (.12, .94), (.78, .82))]; [m.tube('Holz2', [(s*.18, .352, -.98), (s*.22, .352, .74)], .024, 7) for s in (-1, 1)]; [m.box('Holz2', (s*.225, .352, .87), (.13, .025, .34), .01, seg=1) for s in (-1, 1)]; m.K('Boot', -.58, .58, 0, .55, -1.5, 1.2); schneefeld(m, 'Boot', (-.42, .30, -.95), X, Z, Y, [(.10, 0), (.74, 0), (.80, 1.0), (.76, 1.80), (.08, 1.80), (.04, 1.0)], .14, 5, .1, .0); [haube(m, 'Bord', (s*.53, .425, .1), (.42, .045), .07, 5+s, Z) for s in (-1, 1)]
@detail
def vogelhaus(m):
    """Futterhaus auf Pfahl"""
    wuerfel(m, 'Wood', (-.045, -.5, -.045), (.045, 1.5, .045), .018); m.box('Holz2', (0, 1.52, 0), (.52, .05, .52), .012, seg=1); [m.box('Holz2', (0, 1.56, s*.245), (.50, .06, .025), .006, seg=1) for s in (-1, 1)]; [wuerfel(m, 'Cream', (a*.19-.02, 1.54, b*.19-.02), (a*.19+.02, 1.875, b*.19+.02), .008, seg=1) for a in (-1, 1) for b in (-1, 1)]; [strebe(m, (s*.04, 1.28, 0), (s*.20, 1.50, 0), .045, .045, 'Holz2', Z) for s in (-1, 1)]
    for s in (-1, 1): V_ = norm((-s, .8, 0)); N = norm((s*.8, 1, 0)); o = (s*.34, 1.76, -.32); m.extr('Paint', rect(0, 0, .64, .43), -.02, .025, o, Z, V_, N, bevel=.012, seg=1); schneefeld(m, 'Dach', add(o, mul(N, .015)), Z, V_, N, [(0, -.02), (.64, -.02), (.64, .41), (0, .41)], .10, 3+s, .06, .02)
    [m.ball('Mustard', (.10*math.cos(i*2.4)*(i/7)**.5, 1.55, .10*math.sin(i*2.4)*(i/7)**.5), (.035, .02, .035), 6, 4) for i in range(8)] if m.lod == 0 else None; m.lathe('Accent', [(0, 0), (.028, 0), (.036, .05), (0, .10)], (.13, 1.545, -.15), Y, 10, 60); m.Z('Pfahl', 0, 0, .12, 0, 1.9)
@detail
def dorfbogen(m):
    """Ortseingang mit Schild und Laternen, lichte Breite 4,0 m; Schriftflaeche als Anker Schrift_0 und Schrift_1"""
    for s in (-1, 1):
        z = random.Random(5+s); wuerfel(m, 'StoneDark', (s*2.3-.28, -.6, -.28), (s*2.3+.28, .72, .28), .04, seg=1); [m.box(STEIN[z.randrange(5)], add((s*2.3, -.12+.29*i, 0), mul(A, .27 if A[0] else .262)), (.16, .28 if A[0] else .262, .62 if A[0] else .46), .05, U=A, V=Y, W=cross(A, Y), seg=1, cs=2) for i in range(3) for A in (X, (-1, 0, 0), Z, (0, 0, -1))]; m.box('Fels', (s*2.3, .78, 0), (.80, .12, .80), .04)
        wuerfel(m, 'Wood', (s*2.3-.14, .80, -.14), (s*2.3+.14, 3.45, .14), .045); strebe(m, (s*2.22, 2.72, 0), (s*1.55, 3.36, 0), .15, .15, 'Holz2', Z); m.K('Pfeiler', s*2.3-.40, s*2.3+.40, -.6, 3.4, -.40, .40); lampe(m, (s+1)//2, (s*1.72, 3.34, -.0), .75, True, s*1.)
    wuerfel(m, 'Wood', (-2.95, 3.34, -.15), (2.95, 3.62, .15), .05); [m.ball('Accent', (s*3.0, 3.48, 0), .17, 14, 9) for s in (-1, 1)]; w = Dorf(m.lod); P = [[(-.62, 4.28), (0, 4.74)], [(.62, 4.28), (0, 4.74)]]; dach(w, 'Dach', P, -1.75, 1.75, 'Paint', 'DachRot', seed=38, reihe=.42, breite=.5, zapf=.22, kugel=False); dreh90(w); anfuegen(m, w, 'D_')
    [wuerfel(m, 'Wood', (x-.07, 3.58, -.07), (x+.07, 4.52, .07), .025) for x in (-1.40, 1.40)]; m.extr('Holz2', rect(-1.28, 3.72, 1.28, 4.24, .12, 5), -.06, .06, bevel=.03, seg=2)
    for i, s in enumerate((-1, 1)): m.extr('Cream', rect(-1.17, 3.81, 1.17, 4.15, .08, 5), .02, .072, (0, 0, 0), X, Y, (0, 0, s), bevel=.008, seg=1); m.anker(f'Schrift_{i}', (0, 3.98, s*.075), quat(Y, math.pi if s < 0 else 0), zweck='Dorfname', breite_m=2.2, hoehe_m=.3)
    [strebe(m, (s*1.33, 3.98, 0), (s*1.27, 3.98, 0), .10, .10, 'Trim', Z) for s in (-1, 1)]; [schneefeld(m, 'Balken', (a, 3.605, -.15), X, Z, Y, [(0, 0), (1.42, 0), (1.42, .30), (0, .30)], .15, 5+int(a), .12, .03) for a in (-2.92, 1.50)]; zapfen_reihe(m, (-2.8, 3.35, -.10), (2.8, 3.35, -.10), 2.4, .36, 8); [haube(m, 'Sockel', (s*2.3, .83, -.28), (.32, .09), .10, 4) for s in (-1, 1)]
@detail
def veranda_modul(m):
    """freies Verandamodul 3,0 x 1,9 m mit Pultdach zum Anbau an eine Wand bei z=+0,95; Stufe vorn, Modulraster 3,0 m entlang X"""
    B, V = 3.0, 1.9; deck(m, -B/2, B/2, -V/2, V/2, 'z', 'vlr', 9); zb = -V/2+.16; wuerfel(m, 'Wood', (-B/2-.12, 2.36, zb-.11), (B/2+.12, 2.58, zb+.11), .03); wuerfel(m, 'Wood', (-B/2-.05, 2.92, V/2-.14), (B/2+.05, 3.10, V/2-.0), .025, seg=1)
    for s in (-1, 1): pfeiler(m, s*(B/2-.12), zb, 2.38, bug=((-s, 0),)); gelaender(m, (s*(B/2-.12), zb+.14), (s*(B/2-.12), V/2-.06)); strebe(m, (s*(B/2-.12), 2.62, zb), (s*(B/2-.12), 3.0, V/2-.05), .13, .13, 'WoodDark', X)
    [gelaender(m, (s*.85, zb), (s*(B/2-.25), zb), pf=2) for s in (-1, 1)]; stufen(m, 0, -V/2-.05, 1.5); a, b = (-V/2-.32, 2.47), (V/2-.0, 3.24); w = Dorf(m.lod); dach(w, 'Dach', [[a, b]], -B/2-.12, B/2+.12, 'Paint', 'DachRot', seed=41, first=None, reihe=.8, breite=.75, zapf=.30); dreh90(w); anfuegen(m, w, 'D_'); lampe(m, 0, (0, 2.36, zb), .55); m.anker('Anbau', (0, F, V/2), quat(Y, 0), zweck='Wandanschluss')
DETAILS = {f.__name__: f for f in (brunnen, zaun, zaun_pfosten, gartentor, laternenmast, wegweiser, bank, holzlager, hackklotz, handkarren, briefkasten, hochbeet, waescheleine, steg, ruderboot, vogelhaus, dorfbogen, veranda_modul)}
