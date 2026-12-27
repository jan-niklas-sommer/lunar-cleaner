"""Unkrautbrenner. Gasweg: Quertank - Ventilblock (Abzug) - Kupferleitung - Vorwaermspirale - breiter Flammkopf.
Zuendung: Knopf hinten - Kabel - Nadel - Zuendflamme - Hauptflamme. Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YL = .40; L = (0, YL, 0)   # Lanzenachse; Laengen t = -z
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def mutter(O, A, r=.060, h=.045): m.lathe('Brass', [(0, 0), (r, 0), (r, h), (r*.8, h+.012), (0, h+.012)], O, A, 6, 20)

# ---------------------------------------------------------------- Rahmen mit geschlossenem Buegelgriff, Lederwicklung
side('Iron', fillet([(.36, .44), (.36, .20), (.21, .12), (.245, -.40), (.36, -.88), (.36, -1.05), (.10, -1.07), (-.12, -.98), (-.64, -.36), (-.80, -.04), (-.94, .16), (-1.36, .20), (-1.36, .44)], .07, 5), .10,
     holes=[fillet([(.0, .13), (-.68, .13), (-.65, -.02), (-.50, -.30), (-.04, -.84), (.13, -.86), (.08, -.50), (.01, -.20)], .05, 4)], bevel=.026, seg=4)
P = [(0, .16-1.07*t, .045+.21*t) for t in (i/12 for i in range(13))]
wi, th = (lambda t: .335+.035*math.sin(math.pi*t)), (lambda t: .385+.045*math.sin(math.pi*min(1, t*1.1)))
sweep(m, 'Leather', P, X, wi, th, .46, n=6)
for i in range(8):   # Wicklung
    t = .10+i*.115; C = [add(P[0], mul(sub(P[-1], P[0]), t+d)) for d in (-.034, -.022, .022, .034)]
    sweep(m, 'Leather', C, X, lambda u, t=t: wi(t)+(.030 if .1 < u < .9 else .0), lambda u, t=t: th(t)+(.030 if .1 < u < .9 else .0), .46, n=6)
for q in (P[0], P[-1]): d = norm(sub(P[-1], P[0])); sweep(m, 'Brass', [add(q, mul(d, e)) for e in (-.035, -.025, .025, .035)], X, lambda u: .365 if .1 < u < .9 else .34, lambda u: .425 if .1 < u < .9 else .40, .46, n=6)
for z, y in ((-.72, -.10), (-1.16, .32), (.27, -.965)):
    for s in (-1, 1): m.disc('Brass', (s*.094, y, z), (s, 0, 0), .034, .022, .007, 20)

# ---------------------------------------------------------------- Quertank im Sattel
TY, TZ, TR = .74, -.70, .27; TK = (0, TY, TZ)
side('Steel', fillet([(TZ-.24, .41), (TZ+.24, .41), (TZ+.20, .62), (TZ-.20, .62)], .03, 4), .32, bevel=.018)
m.lathe('Moss', [(0, -.60), (.20, -.60), (TR, -.52), (TR, .52), (.20, .60), (0, .60)], TK, X, 56, 40)
for s in (-1, 1):
    A = (s, 0, 0); m.lathe('Brass', [(TR-.02, .195), (TR+.018, .200), (TR+.018, .270), (TR-.02, .275)], TK, A, 56, 40)   # Spannbaender
    m.lathe('Trim', [(TR-.03, .45), (TR+.022, .455), (TR+.030, .475), (TR+.030, .545), (TR+.010, .590), (.225, .625), (.200, .625), (.195, .60), (.195, .55)], TK, A, 56, 40)
    m.disc('Cream', add(TK, (s*.59, 0, 0)), A, .197, .024, .006, 48)
    U = (0, 0, -s); O = add(TK, (s*.614, 0, 0)); blatt = [(0, -.115), (.050, -.055), (.066, .005), (.046, .065), (0, .130), (-.046, .065), (-.066, .005), (-.050, -.055)]
    for w in (-38, 38): c, k = math.cos(math.radians(w)), math.sin(math.radians(w)); V2 = add(mul(Y, c), mul(U, k)); U2 = sub(mul(U, c), mul(Y, k)); m.extr('Moss', [(u*.8, v*.8) for u, v in blatt], -.01, .014, add(O, add(mul(V2, .070), mul(Y, -.045))), U2, V2, A, bevel=.005)
    m.box('Moss', add(O, (0, -.095, 0)), (.020, .11, .028), .005, U=U, V=Y, W=A)
    m.box('Brass', (s*.235, .60, TZ+.215), (.078, .16, .05), .012); m.disc('Steel', (s*.235, .60, TZ+.235), Z, .026, .020, .006, 18)
BN = norm((0, .42, .91)); BV = norm(sub(Y, mul(BN, dot(Y, BN)))); m.disc('Cream', add(TK, mul(BN, .20)), BN, .125, .098, .012, 40); flake(m, add(TK, mul(BN, .298)), X, BV, BN, .82, .0)
m.lathe('Brass', [(0, .25), (.075, .25), (.075, .285), (.090, .290), (.090, .345), (.080, .355), (0, .355)], (.0, TY, TZ), norm((0, 1, -.35)), 28, 30)   # Fuellverschluss

# ---------------------------------------------------------------- Ventilblock, Lanze, Leitungen
m.box('Brass', (0, .35, -1.455), (.36, .27, .25), .030, seg=4)
a0 = add(TK, (0, -.04, -.255)); mutter(a0, FW); mutter((0, .478, -1.455), Y)
m.tube('Copper', [add(a0, (0, 0, .02)), (0, TY-.04, -1.455), (0, .47, -1.455)], .036, 16, .16)
m.lathe('Steel', [(0, 1.56), (.105, 1.56), (.105, 1.64), (.090, 1.655), (.072, 1.655), (.072, 3.80), (0, 3.80)], L, FW, 32, 30)
MA = (.125, YL-.060); mr = math.hypot(MA[0], .060); ma = math.atan2(-.060, .125)
mutter((MA[0], MA[1], -1.57), FW, .050); mutter((-.115, .34, -1.57), FW, .034, .035); m.disc('Trim', (-.115, .425, -1.57), FW, .032, .045, .008, 20)
N = 5*18; W0, W1 = -2.92, -3.52
m.tube('Copper', [(MA[0], MA[1], -1.58), (MA[0], MA[1], W0+.03)]+[(mr*math.cos(ma+2*math.pi*i/18), YL+mr*math.sin(ma+2*math.pi*i/18), W0+(W1-W0)*i/N) for i in range(1, N+1)]+[(MA[0], MA[1], W1-.05), (MA[0], MA[1], -3.80)], .032, 12)
PX, PY, KX, HY = -.215, .345, -.12, .675
m.tube('Copper', [(-.115, .34, -1.58), (-.115, .34, -1.66), (PX, PY, -1.80), (PX, PY, -3.50), (PX, HY, -3.86), (PX, HY, -4.70)], .017, 12, .10)
m.tube('Trim', [(-.115, .425, -1.60), (-.115, .425, -1.68), (PX, .455, -1.80), (PX, .455, -3.36), (KX, HY, -3.68), (KX, HY, -4.20)], .019, 12, .10)
for t in (2.05, 2.62): m.box('Trim', (-.040, YL, -t), (.47, .24, .085), .024, r=.07, seg=3, cs=5); m.box('Brass', (-.040, YL+.122, -t), (.10, .014, .045), .004)

# ---------------------------------------------------------------- Breiter Flammkopf
def ring(t, w, h, n=6): return [(x, YL+y, -t) for x, y in rect(-w, -h, w, h, min(w, h)*.97, n)]
m.loft('Steel', [ring(*q) for q in ((3.70, .165, .165), (3.71, .185, .185), (3.73, .195, .195), (3.82, .215, .190), (3.94, .30, .165), (4.06, .41, .145), (4.16, .475, .134), (4.24, .50, .130), (4.78, .50, .130), (4.80, .490, .120), (4.80, .470, .100), (4.78, .462, .092), (4.50, .455, .085))], 40)
def band(mat, t0, t1, w, h, d, innen=()): m.loft(mat, [ring(*q) for q in ((t0, w-.015, h-.015), (t0+.004, w+d*.8, h+d*.8), (t0+.012, w+d, h+d), (t1-.012, w+d, h+d), (t1-.004, w+d*.8, h+d*.8), (t1, w-.015, h-.015), *innen)], 40, caps=False)
band('Accent', 4.66, 4.818, .50, .130, .024, ((4.814, .479, .109), (4.790, .477, .107))); band('Brass', 4.235, 4.285, .50, .130, .016); band('Brass', 3.735, 3.785, .205, .193, .016)
m.extr('Iron', rect(-.475, -.105, .475, .105, .10, 6), 4.45, 4.515, L, mul(X, -1), Y, FW, bevel=.004)   # Rueckwand mit sieben Duesen
for i in range(7):
    x = -.36+i*.12
    for s in (-1, 1): m.box('Steel', (x, YL+s*.134, -4.47), (.026, .040, .30), .009)
    m.lathe('Brass', [(0, 4.49), (.040, 4.49), (.040, 4.56), (.028, 4.59), (.028, 4.64), (.016, 4.64), (.016, 4.60), (0, 4.60)], (x, YL, 0), FW, 20, 40); m.disc('Dark', (x, YL, -4.592), FW, .015, .017, .001, 12)

# ---------------------------------------------------------------- Zuendflamme mit Zuendnadel oben auf dem Kopf
m.box('Brass', ((PX+KX)/2, .60, -4.40), (.22, .15, .10), .018)
PA = norm((0, -.42, -1)); P0 = (PX, HY, -4.66); PE = add(P0, mul(PA, .20)); m.lathe('Brass', [(0, 0), (.026, 0), (.030, .01), (.030, .08), (.044, .10), (.044, .19), (.040, .20), (.034, .20), (.030, .19), (.030, .12), (0, .12)], P0, PA, 24, 40)
m.lathe('Cream', [(0, 4.17), (.030, 4.17), (.036, 4.178), (.036, 4.27), (.029, 4.278), (.036, 4.286), (.036, 4.48), (.029, 4.488), (.036, 4.496), (.036, 4.56), (.020, 4.58), (0, 4.58)], (KX, HY, 0), FW, 24, 50)
NT = (PX+.040, PE[1]+.004, PE[2]-.028); m.tube('Edge', [(KX, HY, -4.57), (KX, HY, -4.80), (KX+.0, PE[1]+.01, PE[2]-.03), NT], .009, 10, .03)

m.lathe('Brass', [(.068, -.02), (.100, -.02), (.100, .012), (.090, .024), (.074, .024), (.068, .015)], (0, .325, .36), Z, 36, 40)
m.node('Joint_Button', 'Ground', (0, .325, .35))   # Zuendknopf, Hub 0,35 nach vorn
m.lathe('Accent', [(0, 0), (.064, 0), (.064, .060), (.055, .074), (0, .080)], (0, 0, 0), Z, 32, 50)
m.node('Joint_Trigger', 'Ground', (0, .13, -.33))   # Abzug, Hub 0,4 nach hinten
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .058, bevel=.014)

for n, p in (('Grip_R', (0, 0, 0)), ('Nozzle', (0, .40, -4.80)), ('NozzlePivot', (0, .40, -4.80)), ('Effect', (0, .40, -4.80))): m.node(n, 'Ground', p)
print('Zuendflamme bei', [round(v, 3) for v in PE], 'Nadel', [round(v, 3) for v in NT], f'Funkenstrecke {(math.dist(NT, PE)-.037)*10:.1f} mm')
finish(m, D_, (0, .44, .1))
