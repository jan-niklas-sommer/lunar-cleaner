"""Eigener, markenfreier Arbeits-Lkw mit Gasbrennern. Achsen: +X rechts, +Y oben, -Z vorn, Meter, Ursprung am Boden."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from meshkit import *

MATS = {
 'Paint':   ('DDA032', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Rubber':  ('2A2C33', .0, .93), 'Steel': ('8D97A1', .55, .42), 'Rim': ('F1E4CB', .0, .45), 'Accent': ('C8553A', .0, .5),
 'Lamp':    ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)), 'Tail': ('D92F2A', .0, .3, dict(glow=.3)),
 'Seat':    ('9A5B3C', .0, .8), 'Cabin': ('59606B', .0, .8), 'Wood': ('B87B4B', .0, .75), 'Tank': ('4F9A97', .0, .45),
 'Copper':  ('C27A4E', .6, .38), 'Screen': ('7FD6D0', .0, .4, dict(glow=.4)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
R, AX, WX, YB, YR, TH = .70, 1.55, 1.22, 2.08, 2.88, .09
WY = R
m = Model()

def wheel(O, A):
    w = .19; k = R/.48; P = lambda r, h: (r*k, h*w)
    m.lathe('Rubber', [P(.27, -.8), P(.29, -1), P(.385, -1), P(.425, -.86), P(.442, -.6), P(.442, .6), P(.425, .86), P(.385, 1), P(.29, 1), P(.27, .8)], O, A, 52, 50)
    U = norm(cross(A, Y if abs(A[1]) < .9 else X)); V = cross(A, U)
    for i in range(16):   # grobe, versetzte Pfeilstollen
        for s in (-1, 1):
            t = 2*math.pi*(i+(.25 if s > 0 else -.25))/16; D = add(mul(U, math.cos(t)), mul(V, math.sin(t))); T = cross(A, D)
            a = norm(add(A, mul(T, s*.38))); q = cross(a, D)
            m.box('Rubber', add(O, add(mul(D, .4495*k), mul(A, s*.093))), (.09, .125, .17), .016, U=D, V=q, W=a, seg=1, cs=1)
    m.lathe('Rim', [P(.25, -.8), P(.28, -.8), P(.28, .72), P(.295, .86), P(.283, .98), P(.268, .9), P(.255, .5), P(.245, .1), P(.245, -.8)], O, A, 52, 50)
    holes = [circle(.17*k*math.cos(a), .17*k*math.sin(a), .032*k, 16) for a in (2*math.pi*i/10 for i in range(10))]
    m.extr('Rim', circle(0, 0, .250*k, 52), 0, .05, O, U, V, A, holes, .012, 2)
    m.disc('Dark', add(O, mul(A, -.10)), A, .245*k, .04)
    m.lathe('Rim', [(.175, .045), (.165, .085), (.14, .105), (0, .105)], O, A, 32, 40)
    for i in range(8):
        t = 2*math.pi*i/8; m.extr('Steel', circle(0, 0, .017, 6), 0, .03, add(O, add(add(mul(U, .135*math.cos(t)), mul(V, .135*math.sin(t))), mul(A, .09))), U, V, A, bevel=.005, seg=2)
    m.extr('Accent', circle(0, 0, .085, 6), .09, .165, O, U, V, A, bevel=.016)

m.node('Ground')
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Steer_F'+side, 'Ground', (s*WX, WY, -AX)); m.node('Joint_Wheel_F'+side, 'Joint_Steer_F'+side); wheel((0, 0, 0), (s, 0, 0))
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Wheel_R'+side, 'Ground', (s*WX, WY, AX)); wheel((0, 0, 0), (s, 0, 0))
m.node('Joint_Chassis', 'Ground')
def sx(s): return dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0))

# ---------------------------------------------------------------- Leiterrahmen, Portalachsen, Federn
for s in (-1, 1): m.box('Dark', (s*.42, 1.13, -.10), (.13, .22, 5.72), .025)
for z in (-2.7, -.75, .3, 1.0, 2.3): m.box('Dark', (0, 1.13, z), (.80, .13, .12), .02)
for z in (-AX, AX):
    m.tube('Steel', [(-.92, .86, z), (.92, .86, z)], .085, 16)                                              # hochgelegte Achse
    m.lathe('Steel', [(0, -.21), (.13, -.18), (.20, -.06), (.20, .06), (.13, .18), (0, .21)], (.10, .86, z), Z, 24, 60)
    for s in (-1, 1):
        m.box('Trim', (s*.93, .78, z), (.12, .34, .22), .05); m.tube('Steel', [(s*.93, WY, z), (s*1.12, WY, z)], .07, 14)   # Portalgetriebe
        coil = [(s*.56+.075*math.cos(t*.7), .96+t*.0085, z+.075*math.sin(t*.7)) for t in range(46)]
        m.tube('Accent', coil, .017, 8); m.tube('Dark', [(s*.56, .92, z), (s*.56, 1.38, z)], .035, 12); m.box('Trim', (s*.52, 1.29, z), (.15, .22, .15), .02)
        m.tube('Trim', [(s*.62, .80, z), (s*.46, 1.06, z-math.copysign(.62, z))], .03, 10)
m.tube('Steel', [(.10, .86, -AX+.2), (.05, 1.0, -.45), (.05, 1.0, .45), (.10, .86, AX-.2)], .05, 14, .25)
m.box('Trim', (.03, 1.02, -.05), (.44, .34, .62), .07)

# ---------------------------------------------------------------- Kabine unten: Radausschnitt, Tuer, Fugen
def arch(zc, g=0): return [(zc-.80-g, .98), (zc-.72-g, 1.30+g*.4), (zc-.42-g*.5, 1.57+g), (zc+.42+g*.5, 1.57+g), (zc+.72+g, 1.30+g*.4), (zc+.80+g, .98)]
def ay(z): d = abs(z+AX); return 1.57 if d < .42 else 1.57-(d-.42)*.9
G, KH, ZH, ZF, ZB = .008, .36, -2.30, -2.98, -.50
hy = lambda z: 1.86+KH*(z-ZH)                 # Unterkante der Haube
A = arch(-AX)
nose = [(ZF, 1.12, .05), (ZF, hy(ZF)-G, .02), (ZH-G, hy(ZH)-G, .02), (ZH-G, YB, .01), (-2.02-G, YB, .02), (-2.02-G, ay(-2.02), .01), (A[1][0], A[1][1], .07), (-2.335, 1.12, .03)]
door = [(-2.02+G, ay(-2.02)+.006, .01), (A[2][0], 1.57, .07), (A[3][0], 1.57, .07), (-.98-G, ay(-.98), .02), (-.98-G, YB, .02), (-2.02+G, YB, .02)]
rear = [(-.98+G, ay(-.98)-.014, .01), (A[4][0], A[4][1], .07), (-.785, 1.06, .03), (ZB, 1.06, .06), (ZB, YB, .02), (-.98+G, YB, .02)]
for s in (-1, 1):
    B = sx(s)
    for p in (nose, door, rear): m.extr('Paint', fillet(p, 0, 5), 1.01, 1.105, bevel=.02, **B)
    m.extr('Dark', [(-2.12, 1.66), (-.90, 1.66), (-.90, 2.05), (-2.12, 2.05)], .955, 1.02, bevel=.005, **B)
    out = [(-AX-.94, 1.00, .03), (-AX-.84, 1.37, .11), (-AX-.48, 1.69, .11), (-AX+.48, 1.69, .11), (-AX+.84, 1.37, .11), (-AX+.94, 1.00, .03)]
    inn = [(p[0], p[1], .08) for p in arch(-AX, -.02)]; inn[0] = (-AX-.785, 1.00, .02); inn[-1] = (-AX+.785, 1.00, .02)
    m.extr('Trim', fillet(out+inn[::-1], 0, 5), 1.03, 1.42, bevel=.04, seg=4, **B)
    lin = [p[:2] for p in arch(-AX, .016)]; lo = [(-AX+(p[0]+AX)*1.05, p[1]+(.03 if p[1] > 1.1 else 0)) for p in lin]
    m.extr('Dark', lo+lin[::-1], .60, 1.06, bevel=.004, **B); m.extr('Dark', [(p[0], max(p[1], 1.24)) for p in lo], .55, .61, bevel=.004, **B)
    for t in (-.30, 0, .30): m.disc('Dark', (s*1.417, 1.635, -AX+t), (s, 0, 0), .017, .014, .005, 10)
    # Tuergriff, Scharniere, Sicke, Luftschlitze
    m.box('Trim', (s*1.112, 1.98, -1.14), (.03, .075, .22), .012); m.box('Steel', (s*1.136, 1.99, -1.14), (.026, .032, .165), .011)
    for y in (1.72, 1.96): m.tube('Trim', [(s*1.115, y-.05, -2.01), (s*1.115, y+.05, -2.01)], .019, 10)
    m.extr('Paint', rect(-1.93, 1.80, -1.06, 1.86, .028), 1.095, 1.122, bevel=.012, **B)
    m.extr('Trim', rect(-.90, 1.62, -.60, 1.94, .04), 1.09, 1.118, bevel=.01, **B)
    for i in range(4): m.extr('Dark', rect(-.86, 1.665+i*.066, -.64, 1.70+i*.066, .012), 1.10, 1.128, bevel=.006, **B)
    # Trittleiter hinter dem Vorderrad
    for x in (-.70, -.36):
        m.tube('Trim', [(s*.97, 1.03, x), (s*1.17, 1.03, x), (s*1.17, .58, x)], .024, 10, .06)
        m.box('Trim', (s*.69, 1.045, x), (.62, .075, .075), .015); m.tube('Trim', [(s*.46, 1.04, x), (s*1.16, .70, x)], .017, 10)   # Ausleger und Strebe zum Rahmen
    for y in (.60, .84): m.box('Trim', (s*1.17, y, -.53), (.17, .035, .38), .014); m.box('Dark', (s*1.17, y+.022, -.53), (.11, .016, .28), .005)
m.box('Dark', (0, 1.42, -1.52), (1.10, .34, 1.98), .04); m.box('Dark', (0, 1.42, -2.64), (1.96, .46, .58), .04)
m.box('Cabin', (0, 1.625, -1.40), (2.0, .05, 1.72), .02)

# ---------------------------------------------------------------- Kurze abfallende Haube
hood = [(-1.105, 1.86, 0), (-1.105, 1.975, .08), (-.74, 2.005, .04), (-.62, 2.09, .05), (.62, 2.09, .05), (.74, 2.005, .04), (1.105, 1.975, .08), (1.105, 1.86, 0)]
m.extr('Paint', fillet(hood, 0, 6), ZF-ZH, 0, (0, 0, ZH), X, Y, (0, KH, 1), bevel=.05, seg=5)
m.extr('Trim', rect(-1.06, -2.29, 1.06, -2.16, .03), 2.0, 2.07, (0, 0, 0), X, Z, Y, bevel=.015)
nn = norm((0, 1, -KH)); nv = norm((0, KH, 1))
def onhood(x, z, up=0): return add((x, 2.09+KH*(z-ZH), z), mul(nn, up))
m.extr('Trim', rect(-.42, -.085, .42, .085, .045), -.02, .014, onhood(0, -2.50), X, nv, nn, bevel=.008)
for i in range(9): m.box('Dark', onhood(-.32+.08*i, -2.50, .014), (.034, .016, .115), .004, U=X, V=nn, W=nv)
for s in (-1, 1):
    b = (s*.92, 1.985+KH*(-2.80-ZH), -2.80); m.box('Trim', add(b, mul(nn, .02)), (.055, .055, .12), .014, U=X, V=nn, W=nv); m.tube('Steel', [add(b, add(mul(nn, .058), mul(nv, -.05))), add(b, add(mul(nn, .058), mul(nv, .05)))], .013, 8)

# ---------------------------------------------------------------- Gesicht: Familienband, drei Streben, Schneeflocke
F = dict(O=(0, 0, 0), U=X, V=Y, W=(0, 0, -1)); YL = 1.445
band = rect(-1.02, 1.245, 1.02, 1.645, .12, 7)
m.extr('Paint', fillet([(-1.105, 1.10, .07), (1.105, 1.10, .07), (1.105, 1.725, .08), (-1.105, 1.725, .08)], 0, 6), 2.90, 3.03, holes=[band], bevel=.04, seg=4, **F)
m.extr('Dark', rect(-1.05, 1.21, 1.05, 1.675, .1), 2.88, 2.925, bevel=.004, **F)
m.extr('Trim', rect(-1.026, 1.239, 1.026, 1.651, .12, 7), 2.91, 3.008, holes=[rect(-.99, 1.273, .99, 1.617, .10, 7)], bevel=.013, **F)
for y in (YL-.105, YL, YL+.105): m.extr('Cream', rect(-.52, y-.023, .52, y+.023, .02), 2.913, 3.0, bevel=.015, **F)
m.extr('Trim', circle(0, 0, .165, 6), 2.92, 3.018, (0, YL, 0), X, Y, (0, 0, -1), bevel=.018)
for k in range(6):
    t = math.pi/6+math.pi/3*k; D = (math.cos(t), math.sin(t), 0); T = (-math.sin(t), math.cos(t), 0); O = (0, YL, 0)
    m.extr('Accent', [(0, -.012), (.115, -.012), (.115, .012), (0, .012)], 3.0, 3.032, O, D, T, (0, 0, -1), bevel=.006, seg=2)
    for q in (-1, 1): m.extr('Accent', [(0, -.009), (.045, -.009), (.045, .009), (0, .009)], 3.0, 3.030, add(O, mul(D, .068)), norm(add(D, mul(T, q))), norm(add(T, mul(D, -q))), (0, 0, -1), bevel=.005, seg=2)
for s in (-1, 1):
    c = s*.755
    m.extr('Trim', rect(c-.168, YL-.168, c+.168, YL+.168, .10, 8), 2.91, 3.055, holes=[rect(c-.13, YL-.13, c+.13, YL+.13, .075, 8)], bevel=.018, seg=4, **F)
    m.extr('Lamp', rect(c-.135, YL-.135, c+.135, YL+.135, .078, 8), 2.91, 3.022, bevel=.04, seg=4, **F)
    m.extr('Cream', rect(c-.135, YL-.014, c+.135, YL+.014, .009), 3.0, 3.033, bevel=.009, **F)
    m.extr('Amber', rect(s*.957-.022, YL-.11, s*.957+.022, YL+.11, .02), 2.91, 3.002, bevel=.014, **F)

# ---------------------------------------------------------------- Stossfaenger vorn und hinten
def bumper(z, d, y0, y1, w, back):
    p = [(-w, z+d*.55, .05), (-w+.18, z, .08), (w-.18, z, .08), (w, z+d*.55, .05), (w, z+d*1.35, .03), (w-.12, z+d*1.35, .03), (w-.14, z+d, .03), (-w+.14, z+d, .03), (-w+.12, z+d*1.35, .03), (-w, z+d*1.35, .03)]
    m.extr('Trim', fillet(p, 0, 5), y0, y1, (0, 0, 0), X, (0, 0, back), Y, bevel=.04, seg=4)
bumper(-3.21, .26, .90, 1.19, 1.22, 1); bumper(-2.98, .22, 1.00, 1.24, 1.22, -1)
for s in (-1, 1):
    m.disc('Cream', (s*.86, 1.045, -3.175), (0, 0, -1), .088, .06, .016); m.disc('Lamp', (s*.86, 1.045, -3.185), (0, 0, -1), .066, .06, .016)
    m.tube('Accent', [(s*.50, .97, -3.20), (s*.50, .97, -3.30), (s*.50, 1.12, -3.30), (s*.50, 1.12, -3.20)], .022, 10, .06)
    m.tube('Accent', [(s*.60, 1.05, 2.96), (s*.60, 1.05, 3.05), (s*.60, 1.19, 3.05), (s*.60, 1.19, 2.96)], .022, 10, .06)
    m.extr('Trim', rect(s*.95-.17, 1.05, s*.95+.17, 1.19, .04, 6), 2.96, 3.0, bevel=.012)
    m.extr('Tail', rect(s*1.0-.095, 1.075, s*1.0+.095, 1.165, .03, 6), 2.98, 3.022, bevel=.016); m.extr('Amber', rect(s*.85-.04, 1.075, s*.85+.04, 1.165, .03, 6), 2.98, 3.022, bevel=.016)
m.box('Dark', (0, .985, 2.99), (.20, .12, .20), .03); m.lathe('Steel', [(0, 0), (.035, 0), (.035, .07), (.06, .10), (.055, .15), (0, .17)], (0, 1.04, 3.03), Y, 18, 40)

# ---------------------------------------------------------------- Kabine oben
def cab(mat, poly, holes, s, a=1.03, b=1.083, **k): m.extr(mat, poly, a, b, (s*TH*YB, 0, 0), Z, (-s*TH, 1, 0), (s, 0, 0), holes, **k)
SL = .30
def ws(y): return -2.24+SL*(y-YB)
top = YR+.04; H = top-YB
def scaled(h, f):
    c = sum(q[0] for q in h)/len(h), sum(q[1] for q in h)/len(h); return [(c[0]+(q[0]-c[0])*f, c[1]+(q[1]-c[1])*f) for q in h]
for s in (-1, 1):
    dp = [(ws(YB)+.02, YB+.004, .01), (-.98-G, YB+.004, .01), (-.98-G, top, .01), (ws(top)+.02, top, .01)]
    dw = fillet([(ws(2.17)+.14, 2.17), (-1.08, 2.17), (-1.08, 2.81), (ws(2.81)+.14, 2.81)], .08, 6)
    qp = [(-.98+G, YB+.004, .01), (ZB, YB+.004, .03), (ZB-.02, top, .03), (-.98+G, top, .01)]; qw = rect(-.87, 2.20, -.62, 2.78, .09, 7)
    for p, h in ((dp, dw), (qp, qw)):
        cab('Paint', fillet(p), [h], s, bevel=.015)
        f = .94 if h is dw else .86
        cab('Trim', scaled(h, 1.03 if h is dw else 1.06), [scaled(h, f)], s, 1.037, 1.071, bevel=.006, seg=2); cab('Glass', scaled(h, (f+1.03)/2), [], s, 1.052, 1.058, bevel=0)
    cab('Dark', rect(-1.03, YB+.03, -.93, top-.05), [], s, 1.02, 1.045, bevel=.002)
    cab('Trim', rect(ws(YB)+.03, YB-.018, ZB-.01, YB+.022, .01), [], s, 1.033, 1.095, bevel=.01)
    # Haltegriff, grosse Spiegel
    m.tube('Trim', [(s*1.09, 2.16, -.94), (s*1.13, 2.19, -.94), (s*1.09, 2.66, -.94), (s*1.045, 2.69, -.94)], .015, 8, .03)
    m.tube('Trim', [(s*1.04, 2.70, -2.02), (s*1.24, 2.74, -2.12), (s*1.30, 2.68, -2.12), (s*1.30, 2.24, -2.12), (s*1.24, 2.20, -2.12), (s*1.07, 2.18, -2.10)], .018, 10, .05)
    m.box('Trim', (s*1.31, 2.53, -2.115), (.20, .33, .09), .035, .05, seg=4); m.box('Steel', (s*1.31, 2.53, -2.067), (.155, .28, .014), .005, .035)
    m.box('Trim', (s*1.31, 2.285, -2.115), (.18, .12, .08), .03, .035, seg=4); m.box('Steel', (s*1.31, 2.285, -2.072), (.14, .085, .014), .005, .025)
def front(mat, poly, a, b, holes=(), **k): m.extr(mat, poly, a, b, (0, YB, ws(YB)), X, (0, 1, SL), (0, 0, -1), holes, **k)
def trap(y0, y1, i, r): return fillet([(-(1.083-TH*y0)+i, y0), ((1.083-TH*y0)-i, y0), ((1.083-TH*y1)-i, y1), (-(1.083-TH*y1)+i, y1)], r, 6)
front('Paint', trap(0, H, 0, .03), -.03, .038, [trap(.085, .745, .09, .08)], bevel=.017)
front('Trim', trap(.075, .755, .08, .085), -.02, .02, [trap(.112, .718, .117, .068)], bevel=.006); front('Glass', trap(.093, .737, .098, .076), 0, .006, bevel=0)
for x in (-.66, .10): m.tube('Dark', [(x, YB+.02, ws(YB)-.055), (x+.05, YB+.10, ws(YB+.1)-.047), (x+.52, YB+.18, ws(YB+.18)-.043)], .013, 8, .03); m.disc('Dark', (x, YB, ws(YB)-.055), Y, .028, .035)
def back(mat, poly, a, b, holes=(), **k): m.extr(mat, poly, a, b, (0, YB, ZB-.04), X, (0, 1, -.025), Z, holes, **k)
back('Paint', trap(.004, H, 0, .03), -.02, .045, [trap(.14, .68, .28, .09)], bevel=.016)
back('Trim', trap(.13, .69, .27, .09), -.01, .035, [trap(.165, .655, .305, .07)], bevel=.006); back('Glass', trap(.1475, .6725, .2875, .08), .008, .014, bevel=0)
m.extr('Paint', rect(-1.09, 1.10, 1.09, YB, .05, 6), ZB-.07, ZB+.01, bevel=.02); m.extr('Trim', rect(-.95, 1.98, .95, 2.03, .02), ZB, ZB+.028, bevel=.01)

# ---------------------------------------------------------------- Dach, Blende, Lampen, Rundumleuchten
m.extr('Cream', rect(-1.03, ws(top)-.13, 1.03, ZB+.07, .14, 8), YR, YR+.125, (0, 0, 0), X, Z, Y, bevel=.06, seg=5)
m.extr('Trim', rect(-1.01, ws(top)-.09, 1.01, ZB+.045, .12, 8), YR-.02, YR+.012, (0, 0, 0), X, Z, Y, bevel=.008)
for x in (-.54, -.18, .18, .54): m.extr('Cream', rect(x-.05, -1.62, x+.05, -.62, .04), YR+.11, YR+.142, (0, 0, 0), X, Z, Y, bevel=.013)
m.extr('Trim', fillet([(ws(top)-.30, YR+.035, .02), (ws(top)-.02, YR+.09, .02), (ws(top)-.02, YR+.05, .01), (ws(top)-.30, YR-.005, .015)]), -.92, .92, (0, 0, 0), Z, Y, X, bevel=.012)   # Sonnenblende
m.tube('Trim', [(-.80, YR+.10, -1.93), (-.80, YR+.215, -1.93), (.80, YR+.215, -1.93), (.80, YR+.10, -1.93)], .026, 12, .07)
for x in (-.57, -.19, .19, .57):
    m.lathe('Trim', [(0, .11), (.06, .10), (.10, .035), (.107, -.03), (.093, -.037)], (x, YR+.24, -1.955), Z, 26, 50); m.disc('Lamp', (x, YR+.24, -1.975), (0, 0, -1), .093, .028, .013)
for s in (-1, 1):
    m.disc('Trim', (s*.80, YR+.115, -.78), Y, .10, .035, .01, 24); m.lathe('Amber', [(.078, 0), (.078, .075), (.066, .11), (.035, .13), (0, .134)], (s*.80, YR+.148, -.78), Y, 24, 40)
m.lathe('Steel', [(0, .30), (.022, .30), (.028, .10), (.045, .03), (.075, 0), (.066, .004), (0, .03)], (.0, YR+.19, -1.60), Z, 20, 40); m.box('Trim', (0, YR+.15, -1.42), (.05, .06, .08), .012)   # Horn
# Auspuff rechts, Ansaugung links
m.tube('Steel', [(.52, 1.05, -.15), (.96, 1.05, -.24), (.96, 3.18, -.30), (.96, 3.30, -.22)], .055, 16, .10)
m.lathe('Trim', [(.062, 0), (.085, .01), (.085, .92), (.062, .93)], (.96, 1.75, -.26), norm((0, 1, -.028)), 22, 40)
for i in range(5): m.lathe('Dark', [(.084, 0), (.096, .004), (.096, .036), (.084, .04)], (.96, 1.86+i*.16, -.263-i*.0045), norm((0, 1, -.028)), 22, 30)
m.tube('Trim', [(-.96, 1.62, -.30), (-.96, 2.95, -.30)], .062, 16); m.lathe('Trim', [(0, 0), (.09, 0), (.115, .03), (.115, .16), (.09, .20), (0, .215)], (-.96, 2.95, -.30), Y, 24, 50)
m.box('Trim', (-.92, 1.58, -.28), (.28, .34, .28), .06)

# Hilfsrahmen hinter der Kabine: traegt Ansaugung und Auspuff, abgestuetzt auf Leiterrahmen und Pritschenstirnwand
m.box('Trim', (0, 1.285, -.30), (2.08, .11, .11), .02); m.box('Trim', (-.92, 1.38, -.29), (.20, .12, .16), .02)
for s in (-1, 1):
    m.box('Trim', (s*.42, 1.24, -.30), (.20, .10, .22), .02)
    m.tube('Trim', [(s*.78, 1.30, -.30), (s*.78, 2.86, -.30)], .034, 14)
    m.tube('Trim', [(s*.78, 1.96, -.30), (s*.78, 1.96, -.02)], .026, 12); m.tube('Trim', [(s*.78, 2.66, -.30), (s*.78, 2.17, -.02)], .022, 12)
    m.box('Trim', (s*.78, 1.96, -.045), (.13, .11, .03), .01); m.box('Trim', (s*.78, 2.16, -.045), (.10, .09, .03), .01)
    m.tube('Trim', [(s*.46, 1.31, -.30), (s*.78, 1.62, -.30)], .022, 10)
for y in (1.96, 2.86): m.tube('Trim', [(-.94, y, -.30), (.94, y, -.30)], .028, 12)
for y in (1.96, 2.86):   # Schellen
    m.lathe('Steel', [(.060, -.035), (.078, -.030), (.078, .030), (.060, .035)], (-.96, y, -.30), Y, 24, 40)
    e = .083 if y < 2 else .053; m.lathe('Steel', [(e, -.032), (e+.02, -.027), (e+.02, .027), (e, .032)], (.96, y, -.24-.06*(y-1.05)/2.13), norm((0, 1, -.028)), 24, 40)
    for x in (-.875, .865 if y < 2 else .89): m.box('Steel', (x, y, -.29), (.05, .045, .10), .01)

# ---------------------------------------------------------------- Pritsche
D0, D1, YD = -.04, 2.82, 1.76
m.box('Trim', (0, YD-.055, (D0+D1)/2), (2.38, .11, D1-D0), .03)
for z in (.12, .72, 2.35): m.box('Dark', (0, 1.44, z), (1.0 if z == .72 else 1.2, .43, .13), .025)
for i in range(9): m.box('Wood', (-1.04+i*.26, YD+.018, (D0+D1)/2), (.235, .04, D1-D0-.10), .01)
for s in (-1, 1):
    for j in (0, 1): m.box('Wood', (s*1.155, YD+.135+j*.165, (D0+D1)/2), (.045, .15, D1-D0-.12), .014)
    for z in (D0+.03, .66, 1.36, 2.06, D1-.03): m.box('Trim', (s*1.187, YD+.16, z), (.055, .46, .075), .014)
    for z in (1.0, 1.72): m.box('Steel', (s*1.187, YD+.235, z), (.04, .06, .12), .012)
    # hintere Radlaeufe als eigene Kotfluegel
    out = [(AX-.94, 1.10, .03), (AX-.84, 1.37, .11), (AX-.50, 1.63, .09), (AX+.50, 1.63, .09), (AX+.84, 1.37, .11), (AX+.94, 1.10, .03)]
    inn = [(p[0], p[1], .08) for p in arch(AX, -.02)]; inn[0] = (AX-.76, 1.10, .02); inn[-1] = (AX+.76, 1.10, .02)
    m.extr('Trim', fillet(out+inn[::-1], 0, 5), .98, 1.42, bevel=.04, seg=4, **sx(s))
    for z in (AX-.32, AX+.32): m.box('Trim', (s*.78, 1.605, z), (.52, .055, .09), .015); m.tube('Trim', [(s*.46, 1.20, z), (s*.86, 1.59, z)], .022, 10)
    m.extr('Dark', rect(-.18, .46, .18, 1.12, .03), 2.42, 2.445, (s*1.20, 0, 0), bevel=.007)
for j in (0, 1): m.box('Wood', (0, YD+.135+j*.165, D1-.035), (2.20, .15, .045), .014)
for x in (-.75, 0, .75): m.box('Trim', (x, YD+.16, D1-.004), (.08, .44, .05), .014)
m.box('Trim', (0, YD+.24, D0+.03), (2.30, .46, .06), .02)
# Dieseltank links, Werkzeugkasten rechts
for s in (-1, 1):
    for z in (.02, .44):   # Konsolen am Rahmen
        m.box('Trim', (s*(.75 if s < 0 else .768), 1.0, z), (.80 if s < 0 else .836, .07, .085), .015); m.box('Trim', (s*.535, 1.14, z), (.12, .30, .085), .015)
        m.tube('Trim', [(s*.55, 1.26, z), (s*.76, 1.33, z)], .024, 10); m.box('Trim', (s*(1.135 if s < 0 else 1.17), 1.04, z), (.035, .15, .085), .012)
for z in (.02, .44): m.extr('Trim', [(-1.10, 1.02), (-.76, 1.02), (-.76, 1.13)]+[(-.93+.20*math.sin(a), 1.24-.20*math.cos(a)) for a in (math.radians(50-100*i/10) for i in range(11))]+[(-1.10, 1.13)], z-.04, z+.04, bevel=.008)
m.tube('Steel', [(-.93, 1.24, -.12), (-.93, 1.24, .58)], .205, 26)
for z in (.02, .44): m.lathe('Dark', [(.20, -.025), (.214, -.022), (.214, .022), (.20, .025)], (-.93, 1.24, z), Z, 26, 50)
m.disc('Accent', (-1.02, 1.42, .23), norm((-.45, 1, 0)), .05, .05)
m.box('Accent', (.94, 1.24, .23), (.40, .42, .56), .04); m.box('Trim', (1.142, 1.29, .23), (.022, .05, .18), .01); m.box('Steel', (.94, 1.455, .23), (.34, .03, .50), .008)
for z in (.02, .44): m.extr('Dark', rect(.728, 1.02, 1.152, 1.482, .045), z-.022, z+.022, holes=[rect(.75, 1.055, 1.13, 1.46, .035)], bevel=.006)   # Spannbaender genau ueber den Konsolen

# ---------------------------------------------------------------- Gastank mit Sattel, Gurten, Armaturen
TY, TR, T0, T1 = 2.50, .60, .52, 2.56
q = [(TR*math.sin(t*math.pi/20), T0+.30-.30*math.cos(t*math.pi/20)) for t in range(11)]; q2 = [(r, T0+T1-h) for r, h in reversed(q)]
m.lathe('Tank', q+q2, (0, TY, 0), Z, 48, 60)
for z in (.98, 2.10):
    m.lathe('Dark', [(TR-.004, -.045), (TR+.018, -.04), (TR+.018, .04), (TR-.004, .045)], (0, TY, z), Z, 48, 50)
    sad = [(-.56, YD+.03, .02), (.56, YD+.03, .02)]+[((TR+.012)*math.sin(a), TY-(TR+.012)*math.cos(a)) for a in (math.radians(58-116*i/14) for i in range(15))]
    m.extr('Trim', fillet(sad), z-.09, z+.09, bevel=.016)
    for s in (-1, 1): m.tube('Steel', [(s*.60, YD+.04, z), (s*.612, TY-.05, z)], .022, 10)
for z in (1.36, 1.72): m.lathe('Cream', [(TR-.004, -.05), (TR+.007, -.046), (TR+.007, .046), (TR-.004, .05)], (0, TY, z), Z, 48, 50)
m.disc('Steel', (0, TY+TR-.03, 1.54), Y, .16, .07, .015, 30)
for i in range(8): t = math.pi/4*i; m.extr('Dark', circle(0, 0, .014, 6), 0, .02, (.128*math.cos(t), TY+TR+.036, 1.54+.128*math.sin(t)), X, Z, Y, bevel=.004, seg=1)
m.tube('Steel', [(0, TY+TR+.03, 1.54), (0, TY+TR+.16, 1.54)], .035, 14)
wh = [(.095*math.cos(t*math.pi/12), TY+TR+.165, 1.54+.095*math.sin(t*math.pi/12)) for t in range(24)]
m.tube('Accent', wh, .014, 8, 0, True)
for t in (0, 60, 120): a = math.radians(t); m.tube('Accent', [(-.09*math.cos(a), TY+TR+.165, 1.54-.09*math.sin(a)), (.09*math.cos(a), TY+TR+.165, 1.54+.09*math.sin(a))], .009, 6)
for s in (-1, 1): m.tube('Trim', [(s*.21, TY+.555, 1.28), (s*.21, TY+TR+.22, 1.28), (s*.21, TY+TR+.22, 1.80), (s*.21, TY+.555, 1.80)], .017, 10, .06)
# Manometer am Heck, Leitung nach vorn
m.disc('Trim', (.22, TY+.10, T1-.10), Z, .10, .10, .012); m.disc('Cream', (.22, TY+.10, T1-.02), Z, .08, .03, .005); m.box('Accent', (.235, TY+.125, T1+.016), (.012, .07, .008), .002, U=norm((1, -.5, 0)), V=norm((.5, 1, 0)))
m.disc('Steel', (-.18, TY-.12, T1-.13), Z, .07, .11, .012); m.tube('Copper', [(-.18, TY-.12, T1-.04), (-.18, TY-.12, T1+.09), (-.18, YD+.12, T1+.09), (-.72, YD+.12, T1+.09), (-.72, YD+.12, .14)], .028, 12, .09)
m.box('Steel', (-.72, YD+.13, .13), (.16, .17, .14), .03); m.disc('Accent', (-.72, YD+.21, .13), Y, .055, .04)

# ---------------------------------------------------------------- Brennertraeger: feste Fuehrungsschiene am Rahmen
for s in (-1, 1):
    m.tube('Trim', [(s*.42, 1.06, -2.84), (s*.42, .78, -3.10)], .075, 14); m.tube('Steel', [(s*.70, 1.00, -2.99), (s*.70, .82, -3.14)], .035, 12)
    m.tube('Dark', [(s*.18, 1.10, -2.85), (s*.18, .92, -2.95), (s*.18, .60, -3.02), (s*.18, .60, -3.12)], .032, 12, .08)
m.box('Trim', (0, .725, -3.175), (3.30, .20, .15), .035)
for x in (-1.56, -.78, 0, .78, 1.56): m.box('Accent' if abs(x) > 1 else 'Dark', (x, .725, -3.175), (.11, .235, .185), .02)

m.box('Steel', (0, .68, -3.4), (3.44, .11, .125), .02); m.box('Trim', (0, .69, -3.31), (.075, .15, .20), .02)   # festes Innenrohr, Balkenhaelften teleskopieren darauf

# Gasschlauch: Absperrventil -> Stirnwand -> linker Rahmen -> Verteiler am festen Innenrohr (Balken schiebt, Schlauch bleibt ruhig)
HX, HY = -.70, 1.11
m.tube('Accent', [(HX, 1.85, .08), (HX, 1.85, -.17), (HX, HY, -.17), (HX, HY, -2.66), (-.58, .862, -2.86), (-.58, .862, -3.16), (-.44, .862, -3.305), (-.06, .825, -3.305)], .028, 14, .12)
m.lathe('Steel', [(0, -.012), (.052, -.012), (.052, .012), (.040, .016), (.040, .045), (0, .045)], (HX, 1.85, -.045), (0, 0, -1), 6, 20)   # Durchfuehrung mit Verschraubung
m.lathe('Steel', [(0, 0), (.038, 0), (.038, .05), (0, .05)], (-.125, .8315, -3.305), X, 6, 20)
for z in (-1.02, -2.12):   # Halter am Rahmen
    m.box('Trim', (-.585, HY, z), (.25, .035, .05), .008); m.lathe('Steel', [(.024, -.016), (.036, -.013), (.036, .013), (.024, .016)], (HX, HY, z), Z, 20, 40)
m.box('Trim', (-.625, 1.50, -.225), (.05, .05, .08), .01); m.box('Trim', (-.625, 1.50, -.265), (.05, .10, .03), .008); m.box('Trim', (-.665, 1.50, -.18), (.07, .045, .03), .008); m.lathe('Steel', [(.024, -.016), (.036, -.013), (.036, .013), (.024, .016)], (HX, 1.50, -.17), Y, 20, 40)
m.box('Trim', (0, .815, -3.305), (.16, .10, .09), .015); m.box('Steel', (0, .77, -3.33), (.06, .11, .055), .01)   # Verteiler, speist das Innenrohr
m.tube('Steel', [(.045, .85, -3.305), (.045, .895, -3.305)], .014, 10); m.box('Accent', (.075, .90, -3.305), (.12, .018, .028), .006)

# ---------------------------------------------------------------- Innenraum
m.extr('Cabin', fillet([(-2.20, 1.64), (-2.02, 1.64), (-1.99, 1.96), (-2.05, 2.09), (-2.18, 2.09)], .05), -.97, .97, (0, 0, 0), Z, Y, X, bevel=.02)
m.extr('Wood', rect(-.92, 1.90, .92, 1.965, .02), 1.975, 2.03, (0, 0, 0), X, Y, (0, 0, -1), bevel=.006)
m.box('Trim', (-.52, 2.15, -2.135), (.44, .18, .12), .035); m.box('Screen', (-.02, 2.03, -2.005), (.22, .11, .03), .008)
for x in (-.52, .52):
    m.box('Trim', (x, 1.70, -1.36), (.44, .12, .42), .03); m.box('Seat', (x, 1.80, -1.38), (.52, .15, .52), .055, seg=4)
    m.box('Seat', (x, 2.16, -1.06), (.50, .66, .15), .06, V=norm((0, 1, .14)), W=norm((0, -.14, 1)), seg=4); m.box('Seat', (x, 2.60, -.995), (.28, .17, .10), .04, seg=4)
    for dx in (-.07, .07): m.tube('Steel', [(x+dx, 2.46, -1.02), (x+dx, 2.56, -1.0)], .009, 6)
m.box('Trim', (0, 1.74, -1.40), (.24, .20, .72), .04)
for x, z in ((-.05, -1.60), (.05, -1.52)): m.tube('Steel', [(x, 1.83, z), (x, 2.00, z-.03)], .011, 8); m.lathe('Accent', [(0, -.028), (.022, -.02), (.028, 0), (.022, .02), (0, .028)], (x, 2.015, z-.03), Y, 14, 60)
m.tube('Dark', [(-.52, 1.98, -2.08), (-.52, 2.14, -1.965)], .03, 12)

for name, at in (('Seat_Driver', (-.52, 1.85, -1.5)), ('Seat_Helper', (-.52, 1.85, -1.5)), ('Camera', (-.52, 2.63, -1.66)), ('Nozzle', (0, .30, -3.4)), ('Effect', (0, .30, -3.4)), ('NozzlePivot', (0, .30, -3.4))): m.node(name, 'Joint_Chassis', at)
for name, x in (('Joint_Gauge_Speed', -.62), ('Joint_Gauge_Load', -.42)):
    m.node(name, 'Joint_Chassis', (x, 2.16, -2.069)); m.disc('Cream', (0, 0, -.004), Z, .066, .012, .003); m.box('Tail', (0, .02, .016), (.008, .05, .006), .001)
m.node('Joint_Control', 'Joint_Chassis', (-.52, 2.15, -1.95))
A = norm((0, .48, .88)); U = X; V = cross(A, U)
ring = [add(mul(U, .20*math.cos(2*math.pi*k/36)), mul(V, .20*math.sin(2*math.pi*k/36))) for k in range(36)]
m.tube('Trim', ring, .019, 10, 0, True); m.disc('Trim', mul(A, -.02), A, .06, .035, .01)
for t in (90, 210, 330): t = math.radians(t); m.tube('Trim', [(0, 0, 0), add(mul(U, .195*math.cos(t)), mul(V, .195*math.sin(t)))], .014, 8)
for n, x in (('ControlGrip_L', -.20), ('ControlGrip_R', .20)): m.node(n, 'Joint_Control', (x, 0, 0))

# ---------------------------------------------------------------- Bewegliche Balkenhaelften und neun Duesen (gleiche Namen wie bisher)
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Beam_'+side, 'Ground', (0, .68, -3.4)); dy = 0 if s < 0 else .0
    m.box('Paint', (s*1.255, 0, 0), (2.42, .15, .17), .028); m.box('Steel', (s*1.255, .098, .0), (2.41, .06, .07), .014)
    m.tube('Copper', [(s*.06, .055, -.115), (s*2.42, .055, -.115)], .026, 12)
    m.box('Steel', (s*.115, .05, -.105), (.07, .078, .08), .012)   # Einspeisung aus dem Innenrohr
    for i in range(5): m.box('Trim', (s*(.28+i*.5), .05, -.105), (.06, .085, .075), .012)
    for i in range(3): m.box('Cream' if i % 2 else 'Accent', (s*(2.445-i*.11), 0, 0), (.11, .172, .192), .012)
    m.disc('Amber', (s*2.44, .095, 0), Y, .04, .06, .015)
for i in range(9):
    m.node(f'Joint_Nozzle_{i}', 'Ground', (((i+.5)/9-.5)*5, .46, -3.4))
    m.box('Trim', (0, .125, 0), (.13, .07, .235), .018)
    m.box('Trim', (0, .20, .1135), (.13, .19, .035), .012)
    m.lathe('Steel', [(0, .10), (.05, .10), (.055, .085), (.055, .02), (.045, .0), (0, .0)], (0, 0, 0), Y, 22, 40)
    m.lathe('Copper', [(0, .012), (.046, .012), (.052, -.03), (.075, -.09), (.088, -.17), (.088, -.195), (.078, -.195), (.076, -.17), (.062, -.09), (0, -.05)], (0, 0, 0), Y, 26, 50)
    m.lathe('Dark', [(.0885, -.028), (.097, -.022), (.097, .008), (.0885, .014)], (0, -.165, 0), Y, 26, 50); m.disc('Amber', (0, -.10, 0), (0, -1, 0), .058, .03, .008, 20)
    m.tube('Dark', [(0, .06, -.045), (0, .06, -.15), (0, .20, -.165), (0, .262, -.13)], .014, 8, .05); m.tube('Steel', [(0, .264, -.137), (0, .235, -.05)], .019, 10)   # Anschluss, auch bei ausgefahrenem Balken

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'unimog.glb')
m.save(out, MATS); print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
if '--schweben' in sys.argv: m.schwebend((.42, 1.13, 0))
