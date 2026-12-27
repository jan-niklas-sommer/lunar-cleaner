"""Eigenes, markenfreies Arbeits-Hovercraft mit Gasbrennern. +X rechts, +Y oben, -Z vorn, Meter. Boden liegt bei y = -0,5 (Schwebehoehe)."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from meshkit import *

MATS = {
 'Paint':   ('7F9C7A', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Rubber':  ('2F323A', .0, .9), 'Steel': ('8D97A1', .55, .42), 'Accent': ('C8553A', .0, .5),
 'Lamp':    ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)), 'Tail': ('D92F2A', .0, .3, dict(glow=.3)),
 'Seat':    ('9A5B3C', .0, .8), 'Cabin': ('59606B', .0, .8), 'Wood': ('B87B4B', .0, .75), 'Tank': ('4F9A97', .0, .45), 'Yellow': ('DDA032', .0, .42),
 'Copper':  ('C27A4E', .6, .38), 'Screen': ('7FD6D0', .0, .4, dict(glow=.4)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
m = Model(); m.node('Ground')
FWD = (0, 0, -1)
def sd(s): return dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0))

# ---------------------------------------------------------------- Rumpf und Luftkissen-Schuerze
HWI, HL, RC, NF, Q = 2.50, 3.80, 1.35, 60, 8
def perim(n):   # gleichmaessig verteilte Punkte mit Normalen auf dem gerundeten Rechteck
    a, b = 2*(HWI-RC), 2*(HL-RC); c = math.pi*RC/2; per = 2*(a+b)+4*c; out = []
    for i in range(n):
        s = per*i/n
        for ln, x0, z0, dx, dz, k in ((b, HWI, -HL+RC, 0, 1, None), (c, HWI-RC, HL-RC, 0, 0, 0), (a, HWI-RC, HL, -1, 0, None), (c, -HWI+RC, HL-RC, 0, 0, 1), (b, -HWI, HL-RC, 0, -1, None), (c, -HWI+RC, -HL+RC, 0, 0, 2), (a, -HWI+RC, -HL, 1, 0, None), (c, HWI-RC, -HL+RC, 0, 0, 3)):
            if s < ln: break
            s -= ln
        if k is None: out.append((x0+dx*s, z0+dz*s, dz, -dx))
        else: t = math.pi/2*k+s/RC; out.append((x0+RC*math.cos(t), z0+RC*math.sin(t), math.cos(t), math.sin(t)))
    return out
PF, PH = perim(NF*Q), perim(120)
def lay(P, off, y, amp=0): return [(x+nx*(off+amp*abs(math.sin(math.pi*i/Q))**.7), y, z+nz*(off+amp*abs(math.sin(math.pi*i/Q))**.7)) for i, (x, z, nx, nz) in enumerate(P)]
SK = [(-.36, -.39, .05), (-.31, -.385, .07), (-.19, -.24, .085), (-.06, -.09, .08), (.02, .02, .06), (.07, .10, .03), (.115, .17, .008), (.13, .24, 0), (.11, .31, 0), (.05, .365, 0), (-.05, .38, 0)]
m.loft('Rubber', [lay(PF, o, y, a) for o, y, a in SK], 32)
def hullmat(k, i): return ('Trim', 'Trim', 'Trim', 'Cream', 'Accent', 'Paint', 'Paint', 'Paint', 'Paint')[k]
m.loft(hullmat, [lay(PH, o, y) for o, y in ((-.02, .33), (.055, .35), (.055, .43), (.0, .445), (.0, .535), (.0, .595), (.0, .70), (-.02, .745), (-.06, .765), (-.12, .77))])
m.loft('Trim', [lay(PH, o, y) for o, y in ((-.30, .74), (-.30, .785), (-.315, .795))])
for x, z, nx, nz in perim(40): m.disc('Steel', (x+nx*.05, .39, z+nz*.05), (nx, 0, nz), .024, .02, .006, 8)
for s in (-1, 1):   # Klampen und Fender
    for z in (-2.75, 2.75):
        m.box('Steel', (s*2.27, .805, z), (.07, .08, .10), .012); m.tube('Steel', [(s*2.27, .865, z-.13), (s*2.27, .865, z+.13)], .022, 10)
    for i in range(4): m.box('Wood', (s*(1.40+i*.215), .81, -1.90), (.19, .05, 2.0), .012)
    for z in (-2.7, -1.9, -1.1): m.box('Trim', (s*1.7225, .790, z), (.80, .045, .08), .006)

# ---------------------------------------------------------------- Kabine
CW, FZ, BZ = 1.16, -3.02, -.72
WB, WT = (FZ, 1.33), (-2.64, 2.45); G = .007; D0, D1 = -2.28, -1.32
wf = fillet([(-2.86, 1.45), (-2.40, 1.45), (-2.40, 2.32), (-2.575, 2.32)], .08, 7)
def off(p, d):   # Kontur gleichmaessig versetzen
    n = len(p); s = 1 if area(p) > 0 else -1; o = []
    for i in range(n):
        a, b, c = p[i-1], p[i], p[(i+1) % n]; u = (b[1]-a[1], a[0]-b[0]); v = (c[1]-b[1], b[0]-c[0]); lu, lv = math.hypot(*u) or 1, math.hypot(*v) or 1
        q = (u[0]/lu+v[0]/lv, u[1]/lu+v[1]/lv); f = d*s/max(.25, 1+(u[0]*v[0]+u[1]*v[1])/lu/lv); o.append((b[0]+q[0]*f, b[1]+q[1]*f))
    return o
wd = rect(-2.17, 1.42, -1.43, 2.32, .10, 7); wr = rect(-1.20, 1.42, -.86, 2.32, .10, 7)
for s in (-1, 1):
    B = sd(s); a, b = CW-.045, CW
    m.extr('Paint', [(FZ, .77), (D0-G, .77), (D0-G, 2.45), WT, WB], a, b, holes=[wf], bevel=.008, **B)
    m.extr('Paint', rect(D0+G, .84, D1-G, 2.45, .02), a, b, holes=[wd], bevel=.008, **B); m.extr('Paint', rect(D0+.0, .77, D1-.0, .826), a, b, bevel=.008, **B)
    m.extr('Paint', rect(D1+G, .77, BZ, 2.45), a, b, holes=[wr], bevel=.008, **B)
    m.extr('Cabin', [(FZ+.03, .78), (BZ-.012, .78), (BZ-.012, 2.44), (WT[0]+.04, 2.44), (FZ+.03, 1.31)], CW-.085, CW-.055, holes=[wf, wd, wr], bevel=.004, **B)
    for h in (wf, wd, wr): m.extr('Trim', off(h, .03), CW-.075, CW+.016, holes=[off(h, -.018)], bevel=.010, **B); m.extr('Glass', off(h, -.001), CW-.032, CW-.020, bevel=.002, **B)
    m.box('Trim', (s*(CW+.012), 1.26, -1.45), (.034, .075, .20), .012); m.box('Steel', (s*(CW+.036), 1.27, -1.45), (.026, .032, .15), .011)
    for y in (1.0, 2.38): m.tube('Trim', [(s*(CW+.008), y-.05, D0), (s*(CW+.008), y+.05, D0)], .019, 10)
    m.tube('Trim', [(s*(CW-.01), 1.35, D1+.06), (s*(CW+.075), 1.37, D1+.06), (s*(CW+.075), 2.05, D1+.06), (s*(CW-.01), 2.07, D1+.06)], .016, 10, .04)
    m.extr('Accent', rect(D1+.06, .98, BZ-.06, 1.05, .02), CW-.01, CW+.010, bevel=.006, **B)
    # Spiegel
    m.tube('Trim', [(s*(CW-.02), 2.20, -2.68), (s*(CW+.24), 2.23, -2.80), (s*(CW+.24), 1.70, -2.84), (s*(CW-.02), 1.60, -2.86)], .016, 10, .06); m.box('Trim', (s*(CW+.25), 1.97, -2.82), (.17, .32, .07), .03); m.box('Steel', (s*(CW+.25), 1.97, -2.779), (.13, .27, .012), .005)
m.extr('Paint', rect(-CW, .77, CW, 2.45), BZ-.045, BZ, holes=[rect(-.72, 1.55, .72, 2.28, .10, 7)], bevel=.008)
m.extr('Trim', rect(-.75, 1.52, .75, 2.31, .13, 7), BZ-.075, BZ+.016, holes=[rect(-.702, 1.568, .702, 2.262, .085, 7)], bevel=.010); m.extr('Glass', rect(-.719, 1.551, .719, 2.279, .10, 7), BZ-.032, BZ-.020, bevel=.002)
# Frontscheibe
L = math.hypot(WT[0]-WB[0], WT[1]-WB[1]); dv = (0, (WT[1]-WB[1])/L, (WT[0]-WB[0])/L); dn = (0, dv[2], -dv[1]); W_ = dict(O=(0, WB[1], WB[0]), U=X, V=dv, W=dn)
h = rect(-CW+.085, .075, CW-.085, L-.085, .10, 7)
m.extr('Paint', rect(-CW-.004, -.02, CW+.004, L+.01, .03), -.04, .014, holes=[h], bevel=.010, **W_); m.extr('Trim', off(h, .021), -.06, .030, holes=[off(h, -.02)], bevel=.010, **W_); m.extr('Glass', off(h, -.001), -.014, -.002, bevel=.002, **W_)
for s in (-1, 1): m.tube('Dark', [add(W_['O'], add(mul(dv, .04), add(mul(dn, .05), (s*.62, 0, 0)))), add(W_['O'], add(mul(dv, .13), add(mul(dn, .05), (s*.60, 0, 0)))), add(W_['O'], add(mul(dv, .42), add(mul(dn, .045), (s*.12, 0, 0))))], .013, 8, .05); m.box('Trim', add(W_['O'], add(mul(dv, .035), add(mul(dn, .03), (s*.62, 0, 0)))), (.07, .06, .06), .012, V=dv, W=dn)
# Dach mit Blende, Lichtleiste, Rundumleuchten, Radar
RY = 2.44
m.extr('Cream', rect(-CW-.05, -2.74, CW+.05, BZ+.10, .14, 7), RY, RY+.115, (0, 0, 0), X, Z, Y, bevel=.045, seg=4)
for i in range(4): m.box('Cream', (-.66+i*.44, RY+.115, -1.45), (.07, .03, 1.05), .012)
m.extr('Trim', [(-1.10, -2.98), (1.10, -2.98), (1.16, -2.64), (-1.16, -2.64)], RY-.012, RY+.03, (0, 0, 0), X, Z, Y, bevel=.012)
m.tube('Trim', [(-.92, RY+.09, -2.45), (-.92, RY+.22, -2.47), (.92, RY+.22, -2.47), (.92, RY+.09, -2.45)], .026, 12, .07)
for x in (-.66, -.22, .22, .66): m.lathe('Trim', [(0, -.09), (.05, -.085), (.095, -.02), (.098, .05), (.082, .055), (.078, .03), (0, .03)], (x, RY+.25, -2.49), FWD, 24, 40); m.disc('Lamp', (x, RY+.25, -2.51), FWD, .078, .035, .012, 24)
for s in (-1, 1): m.disc('Trim', (s*.92, RY+.10, -1.0), Y, .10, .045, .01, 24); m.lathe('Amber', [(.078, 0), (.078, .075), (.066, .11), (.035, .13), (0, .134)], (s*.92, RY+.143, -1.0), Y, 24, 40)
m.lathe('Trim', [(0, 0), (.09, 0), (.05, .05), (.035, .22), (0, .22)], (0, RY+.10, -.95), Y, 20, 40); m.box('Cream', (0, RY+.355, -.95), (.62, .085, .11), .035, seg=4); m.box('Accent', (0, RY+.355, -1.006), (.40, .025, .020), .004)
m.tube('Trim', [(.55, RY+.09, -.80), (.55, RY+.95, -.72)], .010, 8)

# ---------------------------------------------------------------- Gesicht: Familienband, Lampen, Schneeflocke
F = dict(O=(0, 0, 0), U=X, V=Y, W=FWD); YL, ZF = 1.055, -FZ
m.extr('Paint', fillet([(-CW-.004, .775, .06), (CW+.004, .775, .06), (CW+.004, 1.335, .05), (-CW-.004, 1.335, .05)], 0, 6), ZF-.05, ZF+.10, holes=[rect(-1.02, YL-.20, 1.02, YL+.20, .12, 7)], bevel=.04, seg=4, **F)
m.extr('Dark', rect(-1.05, YL-.235, 1.05, YL+.23, .1), ZF-.07, ZF-.005, bevel=.004, **F)
m.extr('Trim', rect(-1.026, YL-.206, 1.026, YL+.206, .12, 7), ZF-.02, ZF+.078, holes=[rect(-.99, YL-.172, .99, YL+.172, .10, 7)], bevel=.013, **F)
for y in (YL-.105, YL, YL+.105): m.extr('Cream', rect(-.52, y-.023, .52, y+.023, .02), ZF-.017, ZF+.07, bevel=.015, **F)
m.extr('Trim', circle(0, 0, .165, 6), ZF-.01, ZF+.088, (0, YL, 0), X, Y, FWD, bevel=.018)
for k in range(6):
    t = math.pi/6+math.pi/3*k; D = (math.cos(t), math.sin(t), 0); T = (-math.sin(t), math.cos(t), 0); O = (0, YL, 0)
    m.extr('Accent', [(0, -.012), (.115, -.012), (.115, .012), (0, .012)], ZF+.07, ZF+.102, O, D, T, FWD, bevel=.006, seg=2)
    for q in (-1, 1): m.extr('Accent', [(0, -.009), (.045, -.009), (.045, .009), (0, .009)], ZF+.07, ZF+.100, add(O, mul(D, .068)), norm(add(D, mul(T, q))), norm(add(T, mul(D, -q))), FWD, bevel=.005, seg=2)
for s in (-1, 1):
    c = s*.755
    m.extr('Trim', rect(c-.168, YL-.168, c+.168, YL+.168, .10, 8), ZF-.02, ZF+.125, holes=[rect(c-.13, YL-.13, c+.13, YL+.13, .075, 8)], bevel=.018, seg=4, **F)
    m.extr('Lamp', rect(c-.135, YL-.135, c+.135, YL+.135, .078, 8), ZF-.02, ZF+.092, bevel=.04, seg=4, **F); m.extr('Cream', rect(c-.135, YL-.014, c+.135, YL+.014, .009), ZF+.07, ZF+.103, bevel=.009, **F)
    m.extr('Amber', rect(s*.957-.022, YL-.11, s*.957+.022, YL+.11, .02), ZF-.02, ZF+.072, bevel=.014, **F)

# ---------------------------------------------------------------- Zwei Gastanks mit Saetteln, Gurten, Armaturen
TX, TY, TR, T0, T1 = 1.47, 1.36, .44, -.18, 2.16
q = [(TR*math.sin(t*math.pi/20), T0+.22-.22*math.cos(t*math.pi/20)) for t in range(11)]; q2 = [(r, T0+T1-h_) for r, h_ in reversed(q)]
for s in (-1, 1):
    m.lathe('Tank', q+q2, (s*TX, TY, 0), Z, 40, 60)
    for z in (.28, 1.70):
        m.lathe('Dark', [(TR-.004, -.04), (TR+.016, -.036), (TR+.016, .036), (TR-.004, .04)], (s*TX, TY, z), Z, 40, 50)
        sad = [(-.42, .78), (.42, .78)]+[((TR+.011)*math.sin(a), TY-(TR+.011)*math.cos(a)) for a in (math.radians(56-112*i/14) for i in range(15))]
        m.extr('Trim', [(x+s*TX, y) for x, y in sad], z-.08, z+.08, bevel=.014)
    for z in (.72, 1.0): m.lathe('Cream', [(TR-.004, -.045), (TR+.007, -.041), (TR+.007, .041), (TR-.004, .045)], (s*TX, TY, z), Z, 40, 50)
    m.disc('Steel', (s*TX, TY+TR-.03, 1.32), Y, .12, .06, .012, 26); m.tube('Steel', [(s*TX, TY+TR+.02, 1.32), (s*TX, TY+TR+.12, 1.32)], .028, 12)
    m.tube('Accent', [(s*TX+.075*math.cos(t*math.pi/10), TY+TR+.125, 1.32+.075*math.sin(t*math.pi/10)) for t in range(20)], .012, 8, 0, True); m.tube('Accent', [(s*TX-.072, TY+TR+.125, 1.32), (s*TX+.072, TY+TR+.125, 1.32)], .008, 6)
    m.disc('Trim', (s*TX+.16, TY+.08, T0+.09), FWD, .075, .09, .01, 24); m.disc('Cream', (s*TX+.16, TY+.08, T0+.02), FWD, .06, .028, .005, 24); m.box('Accent', (s*TX+.165, TY+.095, T0-.012), (.010, .05, .008), .002)
    m.disc('Steel', (s*TX, TY-.18, T0+.10), FWD, .055, .12, .01, 20); m.tube('Copper', [(s*TX, TY-.18, T0+.0), (s*TX, TY-.18, T0-.16), (s*TX, .90, T0-.16), (-1.10, .90, T0-.16)] if s > 0 else [(s*TX, TY-.18, T0+.0), (s*TX, TY-.18, T0-.16), (s*TX, .90, T0-.16)], .026, 12, .08)
m.box('Trim', (.35, .84, T0-.16), (.08, .12, .07), .012)
VZ = T0-.16   # Absperrventil links, Schlauch ueber Deck und Bug zum Verteiler
m.box('Steel', (-1.29, .885, VZ), (.42, .16, .15), .03); m.disc('Accent', (-1.29, .96, VZ), Y, .06, .045, .01, 20)
m.tube('Accent', [(-1.285, .885, VZ-.04), (-1.285, .84, VZ-.30), (-1.285, .84, -3.42), (-.45, .84, -3.42), (-.45, .84, -4.02), (-.45, .464, -4.42), (-.45, .464, -4.76), (-.31, .462, -4.905), (-.06, .425, -4.905)], .028, 14, .14)
m.lathe('Steel', [(0, 0), (.042, 0), (.042, .05), (0, .05)], (-1.285, .88, VZ-.07), FWD, 6, 20); m.lathe('Steel', [(0, 0), (.038, 0), (.038, .05), (0, .05)], (-.125, .4315, -4.905), X, 6, 20)
for z in (-.95, -1.75, -2.55): m.lathe('Steel', [(.024, -.016), (.037, -.013), (.037, .013), (.024, .016)], (-1.285, .84, z), Z, 20, 40); m.box('Trim', (-1.285, .790, z), (.10, .035, .05), .008)
m.lathe('Steel', [(.024, -.016), (.037, -.013), (.037, .013), (.024, .016)], (-.45, .84, -3.68), Z, 20, 40); m.box('Trim', (-.45, .79, -3.68), (.10, .05, .05), .008)

# ---------------------------------------------------------------- Motorhaus, Luefterturm, Mantelpropeller
PY, PZ = 2.12, 3.24
m.box('Paint', (0, 1.13, 1.42), (1.46, .72, 1.70), .07, seg=4); m.box('Cream', (0, 1.50, 1.42), (1.30, .06, 1.52), .025)
for s in (-1, 1):
    m.extr('Trim', rect(.80, .95, 2.05, 1.33, .05), .715, .752, bevel=.010, **sd(s))
    for i in range(5): m.extr('Dark', rect(.86, .985+i*.066, 1.99, 1.020+i*.066, .012), .73, .764, bevel=.005, **sd(s))
for i in range(6): m.box('Trim', (0, 1.532, 1.0+i*.13), (.70, .022, .07), .008)
m.tube('Steel', [(.46, 1.40, .92), (.46, 1.98, .92), (.46, 2.10, 1.06)], .055, 16, .08); m.lathe('Trim', [(.058, 0), (.078, .01), (.078, .30), (.058, .31)], (.46, 1.60, .92), Y, 20, 40)
m.extr('Trim', fillet([(2.05, .78), (3.02, .78), (2.98, 2.10), (2.66, 2.10), (2.30, 1.55), (2.05, 1.50)], .05), -.13, .13, (0, 0, 0), Z, Y, X, bevel=.035)
m.lathe('Paint', [(0, 2.36), (.09, 2.38), (.18, 2.47), (.235, 2.62), (.24, 3.04), (.22, 3.07), (0, 3.07)], (0, PY, 0), Z, 32, 40)
m.lathe('Accent', [(1.325, 2.98), (1.36, 2.84), (1.42, 2.79), (1.475, 2.83), (1.49, 2.95), (1.465, 3.60), (1.44, 3.63), (1.41, 3.60), (1.325, 3.40), (1.325, 2.98)], (0, PY, 0), Z, 64, 50)
m.lathe('Cream', [(1.478, 3.10), (1.496, 3.11), (1.489, 3.30), (1.468, 3.31)], (0, PY, 0), Z, 64, 50)
for s in (-1, 1):   # Stuetzen des Mantels
    m.extr('Trim', fillet([(s*.55, .77), (s*1.48, .77), (s*1.40, 1.62), (s*1.24, 1.42), (s*1.02, 1.12), (s*.70, .86)], .04), 3.02, 3.42, bevel=.03)
    m.tube('Trim', [(s*1.40, 1.50, 3.05), (s*1.20, .80, 2.40)], .035, 12)
for z, r0, rr in ((2.86, .235, (.55, .95)), (3.615, 0, (.50, .95))):   # Schutzgitter vorn und hinten
    for r in rr: m.tube('Trim', [(r*math.cos(2*math.pi*i/40), PY+r*math.sin(2*math.pi*i/40), z) for i in range(40)], .013, 8, 0, True)
    for i in range(8): a = math.pi/4*i+math.pi/8; c, d = math.cos(a), math.sin(a); m.tube('Trim', [(r0*c, PY+r0*d, z), (1.44*c, PY+1.44*d, z)], .014, 8)
m.disc('Trim', (0, PY, 3.595), Z, .12, .05, .012)
for y in (-1, 1): m.box('Trim', (0, PY+y*.985, 3.68), (2.04, .055, .10), .014); [m.tube('Trim', [(x, PY+y*.985, 3.68), (x, PY+y*.985, 3.50)], .032, 12) for x in (-.985, .985)]   # Ruderlager
for x in (-.62, 0, .62):
    m.extr('Cream', [(3.66, -.006), (3.69, -.032), (3.76, -.040), (4.02, -.012), (4.04, 0), (4.02, .012), (3.76, .040), (3.69, .032), (3.66, .006)], -.93, .93, (x, PY, 0), Z, X, Y, bevel=.004)
    for y in (-1, 1): m.tube('Steel', [(x, PY+y*.90, 3.70), (x, PY+y*.985, 3.70)], .018, 10)
    m.extr('Accent', [(3.90, -.030), (4.044, -.012), (4.044, .012), (3.90, .030)], .55, .80, (x, PY, 0), Z, X, Y, bevel=.003)
m.tube('Steel', [(-.62, PY-.80, 3.93), (.62, PY-.80, 3.93)], .013, 8)
# Hubgeblaese im Vordeck hinter der Kabine
for r0, r1, y1, mt in ((.40, .47, .87, 'Trim'),): m.lathe(mt, [(r1, .78), (r1, y1-.02), (r1-.02, y1), (r0+.01, y1), (r0, y1-.02), (r0, .78)], (0, 0, .10), Y, 40, 40)
m.disc('Dark', (0, .775, .10), Y, .41, .03, .004, 32)
for i in range(6): a = math.pi/3*i; m.box('Steel', (.21*math.cos(a), .822, .10+.21*math.sin(a)), (.30, .010, .11), .004, U=(math.cos(a), .0, math.sin(a)), V=norm((.35*math.sin(a), 1, -.35*math.cos(a))), W=cross((math.cos(a), 0, math.sin(a)), norm((.35*math.sin(a), 1, -.35*math.cos(a)))))
m.disc('Accent', (0, .795, .10), Y, .07, .05, .012)
for i in range(4): m.tube('Trim', [(-.42*math.cos(math.pi/4*i), .862, .10-.42*math.sin(math.pi/4*i)), (.42*math.cos(math.pi/4*i), .862, .10+.42*math.sin(math.pi/4*i))], .010, 8)
# Reling mit Rettungsringen
for s in (-1, 1):
    zs = [-.55, .35, 1.25, 2.15]
    m.tube('Steel', [(s*2.13, .78, zs[0]), (s*2.13, 1.48, zs[0]), (s*2.13, 1.48, zs[-1]), (s*2.13, .78, zs[-1])], .024, 12, .10); m.tube('Steel', [(s*2.13, 1.14, zs[0]), (s*2.13, 1.14, zs[-1])], .016, 10)
    for z in zs[1:3]: m.tube('Steel', [(s*2.13, .78, z), (s*2.13, 1.48, z)], .020, 10)
    for z in zs: m.disc('Trim', (s*2.13, .772, z), Y, .055, .043, .008, 18)
    O = (s*2.195, 1.16, .80); m.tube('Accent', [add(O, (0, .235*math.cos(t), .235*math.sin(t))) for t in (2*math.pi*i/36 for i in range(36))], .052, 14, 0, True)
    for k in range(4):
        a = math.pi/4+math.pi/2*k; m.tube('Cream', [add(O, (0, .235*math.cos(a+d), .235*math.sin(a+d))) for d in (-.22, -.11, 0, .11, .22)], .059, 14)
    m.tube('Trim', [(s*2.13, 1.43, .80), (s*2.195, 1.43, .80)], .014, 8)
for s in (-1, 1): m.extr('Trim', rect(s*1.75-.17, .60, s*1.75+.17, .72, .04, 6), 3.70, 3.81, bevel=.012); m.extr('Tail', rect(s*1.79-.085, .62, s*1.79+.085, .70, .03, 6), 3.72, 3.835, bevel=.014); m.extr('Amber', rect(s*1.645-.035, .62, s*1.645+.035, .70, .025, 6), 3.72, 3.835, bevel=.014)

# ---------------------------------------------------------------- Brennertraeger am Bug: Ausleger, Fuehrung, festes Innenrohr
BY, BZ_ = .28, -5.0
for s in (-1, 1):
    m.box('Trim', (s*1.05, .59, -3.80), (.30, .24, .16), .03)
    m.tube('Trim', [(s*1.05, .60, -3.75), (s*1.05, .60, -4.22), (s*1.05, .325, -4.55), (s*1.05, .325, -4.75)], .075, 16, .16)
    m.tube('Steel', [(s*1.05, .56, -4.15), (s*2.55, .33, -4.76)], .035, 12); m.tube('Trim', [(s*1.05, .60, -4.02), (-s*.0, .36, -4.72)], .028, 12)
m.box('Trim', (0, .325, -4.775), (6.40, .20, .15), .035)
for x in (-3.12, -2.1, -1.05, 0, 1.05, 2.1, 3.12): m.box('Accent' if abs(x) > 3 else 'Dark', (x, .325, -4.775), (.11, .235, .185), .02)
m.box('Steel', (0, BY, BZ_), (9.0, .11, .125), .02); m.box('Trim', (0, BY+.01, BZ_+.09), (.075, .15, .20), .02)
m.box('Trim', (0, .415, -4.905), (.16, .10, .09), .015); m.box('Steel', (0, .37, -4.93), (.06, .11, .055), .01)
m.tube('Steel', [(.045, .45, -4.905), (.045, .495, -4.905)], .014, 10); m.box('Accent', (.075, .50, -4.905), (.12, .018, .028), .006)

# ---------------------------------------------------------------- Innenraum
IW = CW-.085
m.box('Cabin', (0, .80, (FZ+BZ)/2+.02), (2*IW-.004, .05, BZ-FZ-.10), .008); m.box('Cabin', (0, 2.425, -1.70), (2*IW-.004, .03, 1.86), .008)
m.extr('Cabin', rect(-IW, .80, IW, 2.43), BZ-.085, BZ-.055, holes=[rect(-.72, 1.55, .72, 2.28, .10, 7)], bevel=.004)
m.extr('Cabin', fillet([(-2.93, .82), (-2.72, .82), (-2.60, 1.28), (-2.52, 1.33), (-2.50, 1.52), (-2.60, 1.57), (-2.86, 1.40), (-2.93, 1.33)], .03), -IW+.002, IW-.002, (0, 0, 0), Z, Y, X, bevel=.012)
m.extr('Wood', rect(-IW+.05, 1.335, IW-.05, 1.385, .015), 2.44, 2.52, (0, 0, 0), X, Y, FWD, bevel=.006)
m.box('Trim', (-.60, 1.655, -2.60), (.52, .24, .13), .035); m.box('Screen', (.22, 1.475, -2.497), (.30, .10, .03), .008); m.box('Trim', (.66, 1.475, -2.50), (.30, .10, .04), .012)
for i in range(5): m.disc('Steel' if i % 2 else 'Accent', (.56+i*.05, 1.475, -2.482), Z, .015, .025, .004, 10)
for x in (-.60, .60):
    m.box('Trim', (x, 1.06, -1.78), (.40, .50, .42), .03); m.box('Seat', (x, 1.36, -1.80), (.54, .15, .52), .055, seg=4); m.box('Seat', (x, 1.72, -1.49), (.52, .66, .14), .06, V=norm((0, 1, .14)), W=norm((0, -.14, 1)), seg=4); m.box('Seat', (x, 2.15, -1.425), (.28, .16, .10), .04, seg=4)
    for dx in (-.07, .07): m.tube('Steel', [(x+dx, 2.0, -1.45), (x+dx, 2.12, -1.43)], .009, 6)
m.box('Trim', (0, 1.05, -1.80), (.24, .46, .74), .04)
for x, z in ((-.05, -2.02), (.05, -1.94)): m.tube('Steel', [(x, 1.26, z), (x, 1.43, z-.03)], .011, 8); m.lathe('Accent', [(0, -.028), (.022, -.02), (.028, 0), (.022, .02), (0, .028)], (x, 1.445, z-.03), Y, 14, 60)
m.box('Wood', (0, 1.0, -1.0), (1.70, .36, .30), .02); m.box('Seat', (0, 1.21, -1.0), (1.66, .08, .32), .03)   # Truhenbank

for name, at in (('Seat_Driver', (-.60, 1.46, -1.80)), ('Seat_Helper', (-.60, 1.46, -1.80)), ('Camera', (-.60, 2.20, -1.96)), ('Nozzle', (0, -.38, -5.0)), ('Effect', (0, -.38, -5.0)), ('NozzlePivot', (0, -.38, -5.0))): m.node(name, 'Ground', at)
for name, x, y, r in (('Joint_Gauge_Speed', -.735, 1.665, .072), ('Joint_Gauge_Energy', -.465, 1.665, .072), ('Joint_Gauge_Work', -.60, 1.715, .040)):
    m.node(name, 'Ground', (x, y, -2.523)); m.disc('Cream', (0, 0, -.018), Z, r, .014, .003); m.box('Tail', (0, r*.3, .004), (.008, r*.75, .006), .001)
m.node('Joint_Control', 'Ground', (-.60, 1.545, -2.29)); A = norm((0, .48, .88)); V = cross(A, X)
m.tube('Trim', [add(mul(X, .175*math.cos(2*math.pi*k/36)), mul(V, .175*math.sin(2*math.pi*k/36))) for k in range(36)], .018, 10, 0, True); m.disc('Trim', mul(A, -.02), A, .055, .035, .01)
for t in (90, 210, 330): t = math.radians(t); m.tube('Trim', [(0, 0, 0), add(mul(X, .17*math.cos(t)), mul(V, .17*math.sin(t)))], .013, 8)
for n, x in (('ControlGrip_L', -.175), ('ControlGrip_R', .175)): m.node(n, 'Joint_Control', (x, 0, 0))
m.use('Ground'); m.tube('Dark', [(-.60, 1.41, -2.54), (-.60, 1.535, -2.305)], .028, 12)

# ---------------------------------------------------------------- Propeller (dreht um Z)
m.node('Joint_Propeller', 'Ground', (0, PY, PZ))
m.lathe('Steel', [(0, -.18), (.07, -.18), (.07, -.09), (.19, -.09), (.20, -.06), (.20, .06), (.15, .14), (.08, .19), (0, .20)], (0, 0, 0), Z, 32, 40)
for b in range(5):
    a = math.pi/2+2*math.pi*b/5; R_ = (math.cos(a), math.sin(a), 0); T = (-math.sin(a), math.cos(a), 0); rg = []
    for r, w, t, g in ((.14, .07, .04, 55), (.26, .10, .032, 50), (.50, .145, .024, 40), (.80, .155, .018, 31), (1.06, .145, .014, 26), (1.10, .143, .0135, 25.5), (1.22, .13, .011, 24), (1.265, .10, .009, 23), (1.28, .06, .006, 23)):
        g = math.radians(g); e1 = add(mul(T, math.cos(g)), mul(Z, math.sin(g))); e2 = cross(R_, e1); rg.append([add(mul(R_, r), add(mul(e1, w*math.cos(q)), mul(e2, t*math.sin(q)))) for q in (2*math.pi*i/20 for i in range(20))])
    m.loft(lambda k, i: 'Yellow' if k >= 5 else 'Trim', rg, 60)

# ---------------------------------------------------------------- Bewegliche Balkenhaelften und neun Duesen
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Beam_'+side, 'Ground', (0, BY, BZ_))
    m.box('Yellow', (s*2.505, 0, 0), (4.92, .15, .17), .028); m.box('Steel', (s*2.505, .098, .0), (4.91, .06, .07), .014)
    m.tube('Copper', [(s*.06, .055, -.115), (s*4.92, .055, -.115)], .026, 12); m.box('Steel', (s*.115, .05, -.105), (.07, .078, .08), .012)
    for i in range(9): m.box('Trim', (s*(.30+i*.52), .05, -.105), (.06, .085, .075), .012)
    for i in range(3): m.box('Cream' if i % 2 else 'Accent', (s*(4.945-i*.11), 0, 0), (.11, .172, .192), .012)
    m.disc('Amber', (s*4.94, .095, 0), Y, .04, .06, .015)
for i in range(9):
    m.node(f'Joint_Nozzle_{i}', 'Ground', (((i+.5)/9-.5)*10, BY-.22, BZ_))
    m.box('Trim', (0, .125, 0), (.13, .07, .235), .018); m.box('Trim', (0, .20, .1135), (.13, .19, .035), .012)
    m.lathe('Steel', [(0, .10), (.05, .10), (.055, .085), (.055, .02), (.045, .0), (0, .0)], (0, 0, 0), Y, 22, 40)
    m.lathe('Copper', [(0, .012), (.046, .012), (.052, -.03), (.075, -.09), (.088, -.17), (.088, -.195), (.078, -.195), (.076, -.17), (.062, -.09), (0, -.05)], (0, 0, 0), Y, 26, 50)
    m.lathe('Dark', [(.0885, -.028), (.097, -.022), (.097, .008), (.0885, .014)], (0, -.165, 0), Y, 26, 50); m.disc('Amber', (0, -.10, 0), (0, -1, 0), .058, .03, .008, 20)
    m.tube('Dark', [(0, .06, -.045), (0, .06, -.15), (0, .20, -.165), (0, .262, -.13)], .014, 8, .05); m.tube('Steel', [(0, .264, -.137), (0, .235, -.05)], .019, 10)

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'hovercraft.glb')
m.save(out, MATS); print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
if '--schweben' in sys.argv: m.schwebend((0, .795, -.4))
