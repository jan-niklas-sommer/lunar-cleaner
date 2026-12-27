"""Plasmapistole: Batterie links - Elektrode in der Glaskugel - Blitze - drei Beschleunigerspulen - Muendung. Dezimeter, -Z vorn."""
import os, random, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0); D = math.radians; rnd = random.Random(5)
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def pol(r, a, t=0): return (r*math.cos(a), YB+r*math.sin(a), -t)
def torus(mat, r, t, k, O=B, A=FW, n=48): m.lathe(mat, [(r+k*math.cos(a), t+k*math.sin(a)) for a in (2*math.pi*i/14 for i in range(15))], O, A, n, 60)

# ---------------------------------------------------------------- Rumpf als Tropfen, Anzeige hinten
m.lathe('Himmel', [(0, -.74), (.335, -.74), (.372, -.70), (.415, -.56), (.445, -.36), (.455, -.12), (.440, .12), (.405, .34), (.360, .52), (.335, .60), (0, .60)], B, FW, 64, 35)
for t, r in ((-.47, .431), (.27, .418)): m.lathe('Cream', [(r-.05, t-.050), (r+.020, t-.044), (r+.020, t+.044), (r-.05, t+.050)], B, FW, 64, 40)
m.lathe('Brass', [(.300, .70), (.300, .800), (.314, .815), (.352, .806), (.370, .780), (.370, .70)], B, Z, 56, 40); m.disc('Trim', (0, YB, .70), Z, .310, .070, .004, 48)
m.disc('Cream', (0, YB-.045, .74), Z, .185, .055, .010, 44); flake(m, (0, YB-.045, .796), X, Y, Z, 1.15, .0)
for i in range(5):   # Ladeanzeige: vier Lampen an, eine aus
    a = D(150-30*i); O = (.250*math.cos(a), YB+.010+.235*math.sin(a), .75); m.disc('Brass', O, Z, .036, .030, .005, 18); m.disc('Plasma' if i < 4 else 'Dark', add(O, (0, 0, -.012)), Z, .025, .056, .008, 16)
for z, y, h in ((.36, .435, .12), (-.44, .395, .15)): m.box('Brass', (0, YB+y, z), (.055, h, .11), .014)

# ---------------------------------------------------------------- Batterie links mit Blitzzeichen
A = (-.640, YB-.02, 0)
m.lathe('Yellow', [(0, -.44), (.150, -.44), (.165, -.425), (.165, .325), (.150, .34), (0, .34)], A, FW, 40, 30)
m.lathe('Trim', [(0, -.50), (.120, -.50), (.172, -.48), (.178, -.46), (.178, -.33), (.150, -.32)], A, FW, 40, 30); m.lathe('Trim', [(.150, .22), (.178, .23), (.178, .36), (.172, .38), (.10, .40), (0, .40)], A, FW, 40, 30)
m.lathe('Brass', [(0, .38), (.060, .38), (.060, .44), (.050, .452), (0, .452)], A, FW, 20, 30)
for z in (.20, -.10):
    m.lathe('Steel', [(.150, -.030), (.184, -.030), (.190, -.022), (.190, .022), (.184, .030), (.150, .030)], (A[0], A[1], z), Z, 40, 30); m.box('Steel', (-.455, A[1], z), (.12, .12, .056), .012)
m.extr('Trim', [(-.045, -.005), (.012, .075), (.004, .016), (.045, .016), (-.012, -.075), (-.004, -.005)], .150, .177, (A[0], A[1], .05), mul(FW, -1), Y, mul(X, -1), bevel=.003)
m.tube('Copper', [(A[0], A[1], -.44), (A[0], A[1], -.56), (-.30, A[1]+.02, -.62)], .030, 14, .08)

# ---------------------------------------------------------------- Glaskugel mit Fassungen und drei Buegeln
ZK, RK = 1.10, .440
m.lathe('Brass', [(0, .56), (.345, .56), (.362, .575), (.362, .70), (.345, .725), (.300, .735), (0, .735)], B, FW, 56, 35)
m.lathe('Dark', [(0, .72), (.24, .72), (.24, .752), (.10, .775), (.055, .82), (0, .82)], B, FW, 40, 35)
a0, a1 = math.asin(.27/RK), math.pi-math.asin(.150/RK)
m.lathe('GlassClear', [(RK*math.sin(a0+(a1-a0)*i/18), ZK-RK*math.cos(a0+(a1-a0)*i/18)) for i in range(19)], B, FW, 56, 60)
m.lathe('Brass', [(.120, 1.475), (.250, 1.475), (.300, 1.478), (.345, 1.49), (.362, 1.510), (.362, 1.610), (.345, 1.630), (.300, 1.640), (.135, 1.640), (.120, 1.625), (.120, 1.475)], B, FW, 56, 35)
for i in range(3):
    a = D(90+120*i); m.tube('Himmel', [pol(.355, a, .64)]+[pol(.120+.415*math.sin(w), a, ZK-.475*math.cos(w)) for w in (D(40+100*k/10) for k in range(11))]+[pol(.350, a, 1.56)], .036, 16)
    for t in (.64, 1.56): m.disc('Brass', pol(.350, a, t), (math.cos(a), math.sin(a), 0), .052, .062, .012, 20)
m.tube('Copper', [(0, YB, -.80), (0, YB, -1.06)], .026, 16)

# ---------------------------------------------------------------- Drei Spulen auf Keramikstaeben, Muendung
SP = ((1.80, .275), (2.01, .235), (2.22, .195))
for t, r in SP:
    m.lathe('Cream', [(r-.052, t-.058), (r+.048, t-.058), (r+.056, t-.050), (r+.056, t-.036), (r+.020, t-.030), (r+.020, t+.030), (r+.056, t+.036), (r+.056, t+.050), (r+.048, t+.058), (r-.052, t+.058), (r-.060, t+.050), (r-.060, t-.050), (r-.052, t-.058)], B, FW, 48, 30)
    for d in (-.018, .018): torus('Copper', r+.024, t+d, .0165)
for i in range(3): a = D(30+120*i); m.tube('Cream', [pol(.285, a, 1.60), pol(.268, a, 1.80), pol(.228, a, 2.01), pol(.188, a, 2.22), pol(.165, a, 2.36)], .026, 14)
m.lathe('Himmel', [(.105, 2.32), (.180, 2.32), (.195, 2.335), (.200, 2.42), (.212, 2.50), (.240, 2.565), (.245, 2.585), (.236, 2.600), (.200, 2.600), (.180, 2.585), (.130, 2.50), (.105, 2.44), (.105, 2.32)], B, FW, 48, 35)
torus('Plasma', .150, 2.520, .020); m.lathe('Brass', [(.17, 2.345), (.206, 2.350), (.210, 2.358), (.210, 2.392), (.206, 2.400), (.17, 2.405)], B, FW, 48, 40)
m.lathe('Brass', [(0, 0), (.052, 0), (.052, .035), (.040, .048), (0, .048)], (.375, YB+.17, -.10), norm((.9, .42, 0)), 6, 20)
m.tube('Accent', [(.385, YB+.175, -.10), (.545, YB+.245, -.12), (.560, YB+.245, -.60), (.560, YB+.245, -1.40), (.300, YB+.150, -1.80)], .026, 14, .12)
for i in range(2): (t, r), (u, q) = SP[i], SP[i+1]; m.tube('Accent', [pol(r+.02, D(28), t+.02), pol(r+.055, D(28), t+.10), pol(q+.02, D(28), u-.02)], .017, 10, .03)

# ---------------------------------------------------------------- Griff mit Fingermulden, Abzug, Buegel
side('Himmel', fillet([(-.72, .30), (-.72, .14), (-.62, .04), (.22, .04), (.36, .16), (.36, .30)], .05, 4), .15, bevel=.04)
P = [(0, .10-1.06*t, .035+.235*t) for t in (i/30 for i in range(31))]; PD = sub(P[-1], P[0]); GD = norm(PD); GF = norm(cross(X, GD)); GF = GF if GF[2] < 0 else mul(GF, -1)
w_, t_ = (lambda t: .33+.035*math.sin(math.pi*t)+.03*t), (lambda t: .40+.05*t+(.030*math.cos(2*math.pi*(t-.22)/.21) if .22 <= t <= .85 else .030*max(0, 1-abs(t-(.22 if t < .5 else .85))/.08)))
sweep(m, 'Cream', P, X, w_, t_, .46, n=6)
for s in (-1, 1):   # Gummieinlagen
    Q = [add(add(P[0], mul(PD, t)), (s*(w_(t)/2-.006), 0, 0)) for t in (.18+.62*i/12 for i in range(13))]; sweep(m, 'Himmel', Q, GF, lambda u: .19*math.sin(math.pi*(.12+.76*u))**.5, .040, .45, n=5)
sweep(m, 'Trim', [add(P[-1], mul(GD, d)) for d in (-.03, -.015, .055, .07)], X, lambda t: .44 if .1 < t < .9 else .41, lambda t: .54 if .1 < t < .9 else .51, .44, n=6)
sweep(m, 'Brass', [(0, .07, -.64), (0, -.14, -.64), (0, -.26, -.60), (0, -.335, -.50), (0, -.355, -.38), (0, -.355, -.02)], X, .11, .036, .3)

m.node('Joint_Arcs', 'Ground', (0, YB, -ZK))   # Elektrode mit Blitzen, dreht um Z
m.lathe('Plasma', [(.088*math.sin(math.pi*i/12), -.088*math.cos(math.pi*i/12)) for i in range(13)], (0, 0, 0), Z, 28, 60)
for i in range(9):
    z = -.72+1.5*i/9; a = i*2.4; h = math.sqrt(max(0, 1-z*z)); d = norm((h*math.cos(a), h*math.sin(a), -z)); u = norm(cross(d, (.31, .52, .8))); v = cross(d, u)
    W = [mul(d, .06)]+[add(mul(d, .06+.365*k/6), add(mul(u, rnd.uniform(-.045, .045)), mul(v, rnd.uniform(-.045, .045)))) for k in range(1, 6)]+[mul(d, .422)]
    m.tube('Plasma', W, .0095, 6); 
    if i % 2: m.tube('Plasma', [W[3], add(W[4], add(mul(u, .07), mul(v, .05))), add(mul(d, .39), add(mul(u, .13), mul(v, .07)))], .0070, 6)
m.node('Joint_Trigger', 'Ground', (0, .06, -.35))
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .066, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Nozzle', (0, .6, -2.6)), ('NozzlePivot', (0, .6, -2.6)), ('Effect', (0, .6, -2.6))): m.node(n_, 'Ground', p)
finish(m, D_, (0, 1.05, -.1))
