"""Plasmawerfer als kleines U-Boot: Reaktor im Rumpf (Bullaugen) - Kupferleitungen - drei Greifarme halten den Plasmaball. Dezimeter, -Z vorn."""
import os, random, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0); D = math.radians; rnd = random.Random(9)
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def pol(r, a, t=0): return (r*math.cos(a), YB+r*math.sin(a), -t)
def torus(mat, r, t, k, O=B, A=FW, n=48): m.lathe(mat, [(r+k*math.cos(a), t+k*math.sin(a)) for a in (2*math.pi*i/12 for i in range(13))], O, A, n, 60)
def kugel(mat, O, r, n=32, k=16): m.lathe(mat, [(r*math.sin(math.pi*i/k), -r*math.cos(math.pi*i/k)) for i in range(k+1)], O, Z, n, 60)
def cat(K, n):   # glatte Kurve durch Stuetzpunkte
    out = []; Q = [K[0]]+list(K)+[K[-1]]; L = len(K)-1
    for i in range(n+1):
        u = i/n*L; j = min(L-1, int(u)); f = u-j; p0, p1, p2, p3 = Q[j:j+4]
        out.append(tuple(.5*(2*b+(c-a)*f+(2*a-5*b+4*c-d)*f*f+(3*b-a-3*c+d)*f**3) for a, b, c, d in zip(p0, p1, p2, p3)))
    return out

# ---------------------------------------------------------------- Rumpf: oben gelb, Wasserlinie, unten rot
PR = cat([(-.90, .15), (-.80, .22), (-.45, .32), (-.05, .40), (.25, .455), (.60, .555), (1.0, .69), (1.45, .775), (1.9, .80), (2.35, .775), (2.75, .70), (2.98, .63)], 44)
def R(t):
    for (a, x), (b, y) in zip(PR, PR[1:]):
        if a <= t <= b: return x+(y-x)*(t-a)/(b-a)
    return PR[-1][1]
NS = 72; GR = lambda i: math.degrees(2*math.pi*(i+.5)/NS)   # Winkel des Segments
m.loft(lambda k, i: 'Yellow' if GR(i) < 200 or GR(i) > 340 else ('Cream' if GR(i) < 205 or GR(i) > 335 else 'Accent'), [[pol(r, 2*math.pi*i/NS, t) for i in range(NS)] for t, r in PR], 40, True)
for t in (.98, 2.62):
    m.lathe('Steel', [(R(t)-.05, t-.052), (R(t-.052)+.020, t-.046), (R(t+.046)+.020, t+.046), (R(t)-.05, t+.052)], B, FW, 72, 40)
    for i in range(20): a = 2*math.pi*(i+.5)/20; m.lathe('Brass', [(.022, -.02), (.022, .008), (.014, .018), (0, .020)], pol(R(t)+.018, a, t), (math.cos(a), math.sin(a), 0), 8, 60)
# Bullaugen in den Reaktor
for s in (-1, 1):
    for t in (1.32, 1.82, 2.30):
        a = D(24) if s > 0 else D(156); d = (math.cos(a), math.sin(a), 0); O = pol(R(t)-.06, a, t)
        m.lathe('Steel', [(.120, -.03), (.175, -.03), (.175, .096), (.162, .114), (.134, .114), (.120, .100), (.120, -.03)], O, d, 32, 30); m.disc('Plasma', O, d, .126, .086, .003, 28)
        for i in range(6): b = 2*math.pi*i/6; v = cross(d, FW); m.disc('Brass', add(O, add(mul(FW, .150*math.cos(b)), mul(v, .150*math.sin(b)))), d, .013, .126, .004, 8)

# ---------------------------------------------------------------- Turm mit Schneeflocke, Periskop, Reling, Ladelampen
TU = fillet([(-.21, 1.10), (.21, 1.10), (.21, 1.72), (.10, 1.98), (-.10, 1.98), (-.21, 1.72)], .085, 6)
m.extr('Yellow', TU, 1.18, 1.76, (0, 0, 0), X, FW, Y, bevel=.045, seg=4)
m.extr('Accent', [(x*1.09, 1.52+(z-1.52)*1.06) for x, z in TU], 1.665, 1.725, (0, 0, 0), X, FW, Y, bevel=.014)
m.disc('Cream', (0, 1.530, -1.13), Z, .150, .062, .010, 44); m.lathe('Steel', [(.140, -.02), (.168, -.02), (.172, .04), (.172, .058), (.160, .070), (.146, .070), (.140, .058)], (0, 1.530, -1.13), Z, 44, 40); flake(m, (0, 1.530, -1.068), X, Y, Z, .92, .0)
m.disc('Steel', (.0, 1.74, -1.34), Y, .115, .055, .012, 32); torus('Accent', .060, .075, .016, (0, 1.74, -1.34), Y, 28); m.disc('Steel', (0, 1.74, -1.34), Y, .020, .085, .005, 12); m.box('Accent', (0, 1.822, -1.34), (.12, .022, .018), .004)
m.lathe('Steel', [(0, 0), (.075, 0), (.075, .05), (.058, .065), (0, .065)], (0, 1.74, -1.66), Y, 28, 30); m.tube('Steel', [(0, 1.76, -1.66), (0, 2.03, -1.66), (0, 2.03, -1.86)], .042, 18, .07)
m.lathe('Trim', [(0, 0), (.058, 0), (.066, .010), (.066, .105), (.052, .105), (.048, .080), (0, .080)], (0, 2.03, -1.82), FW, 28, 30); m.disc('Tank', (0, 2.03, -1.88), FW, .046, .034, .006, 24)
for s in (-1, 1): m.tube('Steel', [(s*.33, YB+math.sqrt(R(t)**2-.33**2)-.11 if e else 1.47, -t) for t, e in ((1.25, 1), (1.25, 0), (2.42, 0), (2.42, 1))], .020, 12, .06)
for i in range(5): t = -.42+.24*i; m.disc('Steel', (0, YB+R(t)-.03, -t), Y, .058, .052, .008, 24); m.disc('Plasma', (0, YB+R(t)-.045, -t), Y, .040, .083, .010, 20)

# ---------------------------------------------------------------- Heck: Ruder, Ring um den Propeller
m.lathe('Accent', [(.505, .92), (.560, .92), (.585, .94), (.590, 1.14), (.572, 1.36), (.558, 1.375), (.525, 1.375), (.512, 1.36), (.505, .92)], B, Z, 64, 35)
for i in range(4):
    a = D(45+90*i); U_ = (math.cos(a), math.sin(a), 0); m.extr('Yellow', fillet([(.14, .52), (.30, .58), (.545, .95), (.545, 1.07), (.12, 1.07)], .03, 3), -.028, .028, B, U_, Z, cross(U_, Z), bevel=.012)
m.lathe('Steel', [(0, .84), (.125, .84), (.125, 1.06), (.110, 1.075), (0, 1.075)], B, Z, 28, 30)

# ---------------------------------------------------------------- Bug: Fassung, Schuessel, Elektrode, Leuchtring
m.lathe('Steel', [(0, 2.90), (.665, 2.90), (.695, 2.925), (.705, 2.96), (.705, 3.20), (.690, 3.235), (.660, 3.25), (.605, 3.25), (.585, 3.235), (.52, 3.13), (.40, 3.05), (.25, 3.01), (0, 3.00)], B, FW, 72, 30)
torus('Plasma', .555, 3.205, .024); torus('Copper', .33, 3.045, .030); torus('Copper', .22, 3.030, .026)
m.lathe('Cream', [(0, 2.98), (.115, 2.98), (.105, 3.07), (.070, 3.12), (.070, 3.20), (0, 3.20)], B, FW, 28, 30); m.lathe('Copper', [(0, 3.18), (.040, 3.18), (.040, 3.40), (0, 3.40)], B, FW, 18, 30); kugel('Copper', (0, YB, -3.44), .080, 28, 12)
for s in (-1, 1):   # Kupferleitungen vom Turm zur Fassung
    a = D(90-s*24); m.tube('Copper', [(s*.16, 1.36, -1.80)]+[pol(R(t)+.045, a, t) for t in (1.98, 2.15, 2.35, 2.55, 2.75)]+[pol(.735, a, 2.95), pol(.735, a, 3.06), pol(.66, a, 3.10)], .034, 14, .05)
    m.box('Steel', pol(R(2.33)+.040, a, 2.33), (.125, .075, .06), .012, U=(math.sin(a), -math.cos(a), 0), V=(math.cos(a), math.sin(a), 0), W=Z)

# ---------------------------------------------------------------- Drei Greifarme mit Kupferschiene
ARM = cat([(.665, 3.02), (.755, 3.30), (.865, 3.75), (.905, 4.25), (.870, 4.75), (.775, 5.22), (.650, 5.54)], 30)
for w0 in (30, 150, 270):
    a = D(w0); T_ = (-math.sin(a), math.cos(a), 0); wd, th = (lambda u: .235-.105*u), (lambda u: .135-.050*u)
    m.box('Trim', pol(.715, a, 3.08), (.15, .31, .24), .035, U=(math.cos(a), math.sin(a), 0), V=T_, W=Z, seg=4)
    sweep(m, 'Trim', [pol(r, a, t) for r, t in ARM], T_, wd, th, .55, n=5)
    def innen(i, d):   # Punkt auf der Innenseite des Arms
        (r0, t0), (r1, t1) = ARM[max(0, i-1)], ARM[min(30, i+1)]; l = math.hypot(r1-r0, t1-t0); n_ = (-(t1-t0)/l, (r1-r0)/l); return pol(ARM[i][0]+n_[0]*d, a, ARM[i][1]+n_[1]*d)
    sweep(m, 'Copper', [innen(i, th(i/30)/2+.004) for i in range(5, 30)], T_, lambda u: .090-.030*u, .046, .5, n=3)
    for i in (9, 16, 23):
        u = i/30; sweep(m, 'Yellow', [tuple((1-f)*p+f*q for p, q in zip(innen(i-1, 0), innen(i+1, 0))) for f in (.08, .22, .78, .92)], T_, lambda v, u=u: wd(u)+(.050 if .1 < v < .9 else .030), lambda v, u=u: th(u)+(.110 if .1 < v < .9 else .090), .5, n=5)
    r, t = ARM[-1]; kugel('Copper', pol(r-.010, a, t+.03), .090, 28, 12)

# ---------------------------------------------------------------- Ringelgriffe, Buegel
RI = lambda t, n: .1 < t < .9
side('Steel', fillet([(-.72, .22), (-.72, .08), (-.64, .02), (.22, .02), (.32, .12), (.32, .26)], .04, 4), .15, bevel=.03)
P = [(0, .10-1.06*t, .035+.225*t) for t in (i/16 for i in range(17))]; PD = sub(P[-1], P[0]); GD = norm(PD)
w_, t_ = (lambda t: .33+.035*math.sin(math.pi*t)+.03*t), (lambda t: .40+.035*math.sin(math.pi*t)+.05*t)
sweep(m, 'Cream', P, X, w_, t_, .46, n=6)
def ringel(P0, V, W_, wf, tf, qs, h):
    for q in qs: sweep(m, 'Accent', [add(P0, mul(V, q+u)) for u in (-h, -h*.7, h*.7, h)], W_, lambda u, q=q: wf(q)+(.030 if .1 < u < .9 else .012), lambda u, q=q: tf(q)+(.030 if .1 < u < .9 else .012), .46, n=6)
ringel(P[0], PD, X, w_, t_, [.20+.135*i for i in range(6)], .036)
sweep(m, 'Trim', [add(P[-1], mul(GD, d)) for d in (-.03, -.015, .055, .07)], X, lambda t: .44 if .1 < t < .9 else .41, lambda t: .54 if .1 < t < .9 else .51, .44, n=6)
sweep(m, 'Steel', [(0, .05, -.64), (0, -.14, -.64), (0, -.26, -.60), (0, -.335, -.50), (0, -.355, -.38), (0, -.355, -.02)], X, .11, .036, .3)
HX, HZ = -1.30, -2.40; H = (HX, 0, HZ); m.tube('Steel', [(-.70, .52, HZ), (HX, .52, HZ), (HX, .15, HZ)], .066, 20, .17); m.lathe('Steel', [(0, 0), (.145, 0), (.145, .075), (.120, .095), (0, .095)], (-.735, .52, HZ), mul(X, -1), 32, 30)
HP = [(HX, .27-.96*t, HZ) for t in (i/12 for i in range(13))]; w2, t2 = (lambda t: .30+.03*math.sin(math.pi*t)), (lambda t: .33+.03*math.sin(math.pi*t))
sweep(m, 'Cream', HP, X, w2, t2, .48, n=6); ringel(HP[0], (0, -.96, 0), X, w2, t2, [.13+.148*i for i in range(6)], .040)
for y0, y1 in ((.255, .315), (-.755, -.675)): m.lathe('Trim', [(0, y0), (.185, y0), (.197, y0+.012), (.197, y1-.012), (.185, y1), (0, y1)], H, Y, 40, 30)

# ---------------------------------------------------------------- bewegte Teile
m.node('Joint_Prop', 'Ground', (0, YB, 1.22))   # Kuehlpropeller, dreht um Z beim Laden
m.lathe('Steel', [(0, -.17), (.050, -.17), (.050, -.07), (.120, -.065), (.125, .05), (.100, .12), (.050, .155), (0, .165)], (0, 0, 0), Z, 32, 40)
for i in range(4):
    a = 2*math.pi*i/4; U_ = (math.cos(a), math.sin(a), 0); T_ = (-math.sin(a), math.cos(a), 0); V_ = norm(add(mul(T_, .82), mul(Z, .57)))
    m.extr('Brass', fillet([(.07, -.05), (.20, -.13), (.36, -.150), (.455, -.07), (.455, .05), (.36, .125), (.20, .10), (.07, .05)], .05, 4), -.016, .016, (0, 0, 0), U_, V_, cross(U_, V_), bevel=.010)
m.node('Joint_Ball', 'Ground', (0, YB, -4.45)); kugel('Plasma', (0, 0, 0), .40, 48, 28)   # Plasmaball, waechst beim Laden von 0 auf 1
m.node('Joint_Arcs', 'Ground', (0, YB, -4.45))   # Lichtboegen halten den Ball
def blitz(p, q, k=.05, n=6, r=.013):
    u = norm(cross(sub(q, p), (.3, .5, .8))); v = norm(cross(sub(q, p), u)); m.tube('Plasma', [p]+[add(add(mul(p, 1-j/n), mul(q, j/n)), add(mul(u, rnd.uniform(-k, k)), mul(v, rnd.uniform(-k, k)))) for j in range(1, n)]+[q], r, 6)
for w0 in (30, 150, 270):
    a = D(w0); d = (math.cos(a), math.sin(a), 0)
    for t, r in ((-.72, .77), (.02, .815), (.72, .69)): blitz(add(mul(d, r), (0, 0, -t)), mul(norm(add(d, (0, 0, -t*.9))), .04), .055, 8)
blitz((0, 0, .95), (0, 0, .04), .06, 8); blitz((.03, .05, .96), (.02, .02, .05), .06, 8)
m.node('Joint_Trigger', 'Ground', (0, .04, -.35))
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .066, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.3, .3, -2.4)), ('Nozzle', (0, .6, -5.7)), ('NozzlePivot', (0, .6, -5.7)), ('Effect', (0, .6, -5.7))): m.node(n_, 'Ground', p)
finish(m, D_, (0, 1.05, -.1))
