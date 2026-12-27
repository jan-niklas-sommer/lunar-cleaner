"""Flammenwerfer. Weg: Druckluftflasche - Brennstofftrommel - Ventil im Koerper (Abzug) - Kuehlrohr - Duese - Gluehwendel im Trichter.
Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0)
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def mutter(O, A, r=.060, h=.045): m.lathe('Brass', [(0, 0), (r, 0), (r, h), (r*.8, h+.012), (0, h+.012)], O, A, 6, 20)
def helix(r, t0, t1, n, a0, step=20): N = int(n*step); return [(r*math.cos(a0+2*math.pi*i/step), YB+r*math.sin(a0+2*math.pi*i/step), -(t0+(t1-t0)*i/N)) for i in range(N+1)]

# ---------------------------------------------------------------- Koerper: runde Haut, heller Bauch, Messingnaht
KEY = [(-.34, .235, .215), (-.325, .275, .255), (-.27, .325, .305), (-.15, .365, .340), (.2, .400, .370), (.9, .440, .400), (1.5, .435, .395), (1.85, .390, .355), (2.08, .310, .285), (2.20, .235, .220), (2.24, .20, .19)]
def wh(t):
    for i in range(len(KEY)-1):
        if t <= KEY[i+1][0]:
            a, b = KEY[i], KEY[i+1]; q, c = KEY[max(0, i-1)], KEY[min(len(KEY)-1, i+2)]; u = (t-a[0])/(b[0]-a[0]); L = b[0]-a[0]
            def f(k):
                m0, m1 = (b[k]-q[k])/(b[0]-q[0])*L, (c[k]-a[k])/(c[0]-a[0])*L
                return (2*u**3-3*u*u+1)*a[k]+(u**3-2*u*u+u)*m0+(3*u*u-2*u**3)*b[k]+(u**3-u*u)*m1
            return f(1), f(2)
    return KEY[-1][1:]
TS = [-.34, -.332, -.325, -.30, -.27, -.21, -.15]+[-.05+.1*i for i in range(20)]+[1.92, 1.98, 2.03, 2.08, 2.12, 2.16, 2.20, 2.24]
R = []
for t in TS: w, h = wh(t); R.append([(u, YB+v, -t) for u, v in rect(-w, -h, w, h, min(w, h)*.80, 8)])
n = len(R[0]); mid = R[12]; hell = [((mid[i][1]+mid[(i+1) % n][1])/2) < YB-.16 for i in range(n)]
m.loft(lambda k, i: 'Cream' if hell[i % n] else 'Accent', R, 40)
NJ = [i for i in range(n) if hell[i] != hell[i-1]]; m.tube('Brass', [R[k][NJ[0]] for k in range(len(R)-1, -1, -1)]+[R[k][NJ[1]] for k in range(len(R))], .017, 10)   # Naht, laeuft hinten herum
m.disc('Cream', (0, YB, .312), Z, .185, .056, .010, 48); m.lathe('Brass', [(.18, -.02), (.212, -.018), (.216, .036), (.206, .050), (.186, .050), (.180, .036)], (0, YB, .325), Z, 48, 40); flake(m, (0, YB, .368), X, Y, Z, 1.18, .0)
for i, (t, h) in enumerate(((.16, .15), (.50, .21), (.86, .25), (1.22, .22), (1.55, .16))):   # Rueckenkamm = Kuehlrippen
    y = YB+wh(t)[1]-.03; side('Cream', fillet([(-t+.13, y), (-t-.13, y), (-t-.06, y+h*.55), (-t+.075, y+h+.02), (-t+.085, y+h*.45)], .022, 4), .026, bevel=.010); m.box('Brass', (0, y+.034, -t), (.085, .034, .27), .010)

# ---------------------------------------------------------------- Griff mit Holzschalen, Abzugsbuegel
side('Trim', fillet([(-.76, .30), (-.76, .185), (-.70, .15), (.20, .15), (.24, .30)], .03, 4), .135, bevel=.018)
P = [(0, .20-1.14*t, .030+.225*t) for t in (i/12 for i in range(13))]; PD = sub(P[-1], P[0])
wi, th = (lambda t: .32+.03*math.sin(math.pi*t)+.03*t), (lambda t: .40+.04*math.sin(math.pi*min(1, t*1.15))+.03*t)
sweep(m, 'Trim', P, X, wi, th, .44, n=6); GD = norm(PD); GF = norm(cross(X, GD)); GF = GF if GF[2] < 0 else mul(GF, -1)
for s in (-1, 1):
    m.extr('Wood', fillet([(.17, -.125), (.40, -.140), (.98, -.165), (1.02, -.10), (1.02, .13), (.98, .165), (.40, .125), (.17, .11), (.13, .0)], .04, 4), -.03, .030, (s*.170, P[0][1], P[0][2]), GD, mul(GF, -1), (s, 0, 0), bevel=.020, seg=4)
    for d in (.27, .90): m.disc('Brass', add((s*.193, P[0][1], P[0][2]), mul(GD, d)), (s, 0, 0), .032, .020, .007, 18)
sweep(m, 'Brass', [add(P[-1], mul(GD, d)) for d in (-.02, -.008, .040, .052)], X, lambda t: .43 if .1 < t < .9 else .40, lambda t: .50 if .1 < t < .9 else .47, .44, n=6)
m.tube('Brass', [(0, .17, -.66), (0, -.25, -.66), (0, -.25, -.02)], .027, 14, .14)

# ---------------------------------------------------------------- Brennstofftrommel mit Schauglas, Druckluftflasche
C = (0, -.20, -1.42); RD = .50
m.lathe('Yellow', [(0, -.265), (.44, -.265), (.475, -.25), (RD-.02, -.20), (RD-.02, .20), (.475, .25), (.44, .265), (0, .265)], C, X, 64, 40)
for s in (-1, 1): m.lathe('Trim', [(.41, .235), (.43, .285), (.46, .290), (.505, .265), (.525, .225), (.525, .165), (.505, .145), (.47, .145)], C, (s, 0, 0), 64, 40)
m.lathe('Trim', [(.47, -.035), (.505, -.030), (.505, .030), (.47, .035)], C, X, 64, 40)
def arc(mat, a0, a1, r0, r1, d0, d1, s, n=28, bevel=.004):
    U = (0, 0, -s); Q = [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)]
    m.extr(mat, Q, d0, d1, C, U, Y, (s, 0, 0), bevel=bevel, seg=2)
D = math.radians
for s in (-1, 1):
    arc('Brass', D(-228), D(48), .262, .398, .25, .279, s); arc('Dark', D(-222), D(42), .280, .380, .236, .288, s, bevel=.002); arc('Fuel', D(-196), D(16), .291, .369, .222, .298, s, bevel=.003)
    arc('GlassClear', D(-222), D(42), .280, .380, .299, .309, s, bevel=.002)
    m.disc('Cream', add(C, (s*.25, 0, 0)), (s, 0, 0), .225, .050, .010, 48); U = (0, 0, -s); O = add(C, (s*.300, 0, 0))
    if s > 0: m.lathe('Brass', [(.150, .29), (.150, .312), (.158, .318), (.178, .318), (.186, .312), (.186, .29)], C, X, 48, 40); continue   # rechts sitzt der Luftanschluss
    m.extr('Accent', fillet([(0, -.150), (.075, -.130), (.115, -.060), (.100, .020), (.062, .075), (.050, .020), (.015, .160), (-.045, .085), (-.095, .010), (-.115, -.060), (-.075, -.130)], .010, 3), -.02, .012, O, U, Y, (s, 0, 0), bevel=.006)
    m.extr('Yellow', fillet([(0, -.118), (.048, -.100), (.060, -.050), (.030, .0), (.004, .055), (-.032, .005), (-.058, -.050), (-.046, -.100)], .010, 3), -.01, .024, O, U, Y, (s, 0, 0), bevel=.005)
m.box('Steel', (0, .235, -1.42), (.40, .16, .36), .030, seg=3); mutter((0, .150, -1.10), (0, 0, 1), .05)   # Kupplung Trommel - Koerper
side('Steel', fillet([(-1.12, .30), (-1.12, .12), (-1.06, .10), (-1.0, .30)], .015, 3), .06, bevel=.010)
AF = (.605, .62, 0); m.lathe('Tank', [(0, .50), (.09, .51), (.135, .56), (.145, .62), (.145, 1.58), (.125, 1.66), (.07, 1.71), (0, 1.71)], AF, FW, 40, 40); m.lathe('Cream', [(.13, .98), (.153, .983), (.153, 1.217), (.13, 1.22)], AF, FW, 40, 40)
for t in (.76, 1.44): m.lathe('Brass', [(.13, t-.032), (.160, t-.028), (.160, t+.028), (.13, t+.032)], AF, FW, 40, 40); m.box('Brass', (.445, .62, -t), (.13, .10, .062), .012)
mutter((.605, .62, -1.70), FW, .048); m.tube('Copper', [(.605, .62, -1.73), (.605, .62, -1.98), (.605, -.20, -1.98), (.605, -.20, -1.42), (.33, -.20, -1.42)], .026, 14, .12); mutter((.294, -.20, -1.42), X, .085, .05)

# ---------------------------------------------------------------- Zweiter Griff links
HX, HZ = -1.10, -1.80; m.tube('Steel', [(-.30, .40, HZ), (HX, .40, HZ)], .062, 20); m.lathe('Brass', [(0, 0), (.115, 0), (.115, .04), (.095, .055), (0, .055)], (-.355, .40, HZ), mul(X, -1), 28, 30)
m.box('Accent', (HX, .375, HZ), (.31, .29, .31), .055, seg=4); H = (HX, 0, HZ)
m.lathe('Brass', [(.10, .175), (.150, .175), (.158, .19), (.158, .235), (.10, .24)], H, Y, 40, 40)
m.lathe('Wood', [(0, .19), (.125, .19), (.135, .15), (.150, .05), (.170, -.10), (.172, -.22), (.158, -.36), (.145, -.46), (.150, -.54), (.172, -.60), (.172, -.64), (0, -.64)], H, Y, 44, 50)
for y in (-.02, -.13, -.24): m.lathe('Trim', [(.12, y-.022), (.180, y-.016), (.182, y), (.180, y+.016), (.12, y+.022)], H, Y, 44, 50)
m.lathe('Brass', [(0, -.70), (.13, -.70), (.180, -.685), (.186, -.665), (.186, -.635), (.176, -.62), (.12, -.615)], H, Y, 40, 40)

# ---------------------------------------------------------------- Kuehlrohr, Trichter, Duese, Gluehwendel
m.lathe('Steel', [(0, 2.10), (.155, 2.10), (.155, 3.10), (0, 3.10)], B, FW, 40, 30); m.lathe('Brass', [(.12, 2.19), (.235, 2.19), (.245, 2.20), (.245, 2.25), (.225, 2.27), (.12, 2.27)], B, FW, 48, 30)
for i in range(6): t = 2.37+i*.115; r = .275-.008*i; m.lathe('Iron', [(.14, t-.026), (r-.01, t-.022), (r, t-.012), (r, t+.012), (r-.01, t+.022), (.14, t+.026)], B, FW, 48, 40)
BELL = [(.14, 3.03), (.205, 3.03), (.215, 3.045), (.215, 3.20), (.235, 3.42), (.290, 3.66), (.385, 3.88), (.505, 4.05), (.610, 4.15), (.650, 4.18), (.640, 4.195), (.600, 4.175), (.490, 4.08), (.365, 3.91), (.265, 3.68), (.212, 3.43), (.192, 3.26), (0, 3.26)]
def glatt(Q, a, b, k=4):
    out = Q[:a+1]
    for i in range(a, b):
        p0, p1, p2, p3 = Q[max(a, i-1)], Q[i], Q[i+1], Q[min(b, i+2)]
        for j in range(1, k+1): u = j/k; out.append(tuple(.5*(2*p1[c]+(p2[c]-p0[c])*u+(2*p0[c]-5*p1[c]+4*p2[c]-p3[c])*u*u+(3*p1[c]-p0[c]-3*p2[c]+p3[c])*u**3) for c in (0, 1)))
    return out+Q[b+1:]
m.lathe('Copper', glatt(glatt(BELL, 10, 16), 3, 9), B, FW, 64, 50)
m.lathe('Brass', [(.648+.030*math.cos(a), 4.186+.030*math.sin(a)) for a in (2*math.pi*i/14 for i in range(15))], B, FW, 64, 60)
for t in (3.10, 3.36): m.lathe('Brass', [(.20, t-.026), (.246, t-.022), (.246, t+.022), (.20, t+.026)], B, FW, 48, 40)
m.disc('Iron', (0, YB, -3.25), FW, .188, .025, .004, 40)
m.lathe('Brass', [(0, 3.26), (.085, 3.26), (.085, 3.34), (.066, 3.37), (.066, 3.50), (.048, 3.55), (.026, 3.55), (.026, 3.50), (0, 3.50)], B, FW, 28, 30)
for a, r in ((90, .118), (-90, .158)):   # Keramikhalter der Wendel
    O = (r*math.cos(D(a)), YB+r*math.sin(D(a)), 0); m.lathe('Cream', [(0, 3.26), (.022, 3.26), (.022, 3.56 if a > 0 else 3.62), (.014, 3.58 if a > 0 else 3.64), (0, 3.58 if a > 0 else 3.64)], O, FW, 14, 50)
W = helix(.118, 3.60, 3.80, 3.5, D(90)); m.tube('Glow', [(0, YB+.118, -3.565)]+W+[(0, YB-.158, -3.80), (0, YB-.158, -3.63)], .0125, 10)
m.box('Trim', (0, YB+.255, -3.10), (.13, .11, .12), .020, seg=3); mutter((0, YB+.345, -1.93), FW, .042, .16)
m.tube('Trim', [(0, YB+.345, -2.05), (0, YB+.345, -2.98), (0, YB+.275, -3.10)], .021, 12, .08)

m.node('Joint_Trigger', 'Ground', (0, .16, -.34))   # Abzug, Hub 0,4 nach hinten
side('Cream', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .062, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.1, .2, -1.8)), ('Nozzle', (0, .6, -4.2)), ('NozzlePivot', (0, .6, -4.2)), ('Effect', (0, .6, -4.2))): m.node(n_, 'Ground', p)
finish(m, D_, (0, YB, .33))
