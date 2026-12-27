"""Lava-Gun nach dem Prinzip der Heissklebepistole: Basaltstab - Vorschub (Abzug) - Schmelzkammer - Keramikspitze. Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0); D = math.radians
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def platte(mat, poly, s, d0, d1, **k): m.extr(mat, poly, d0, d1, (0, 0, 0), (0, 0, -s), Y, (s, 0, 0), **k)   # u = Laenge nach vorn mal s
def mutter(O, A, r=.060, h=.045): m.lathe('Brass', [(0, 0), (r, 0), (r, h), (r*.8, h+.012), (0, h+.012)], O, A, 6, 20)
def pol(r, a, t=0): return (r*math.cos(a), YB+r*math.sin(a), -t)
def arc(mat, a0, a1, r0, r1, d0, d1, O, U=X, V=Y, W=Z, n=14, bevel=.003):
    Q = [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)]; m.extr(mat, Q, d0, d1, O, U, V, W, bevel=bevel, seg=2)

# ---------------------------------------------------------------- Gehaeuse aus zwei Schalen mit umlaufender Naht, Griff in einem Stueck
K = [(.30, .32), (.30, .86), (.14, 1.03), (-1.85, 1.03), (-2.45, .92), (-2.45, .30), (-2.20, .17), (.12, .17)]
side('Plum', fillet(K, .13, 6), .34, bevel=.12, seg=6)
def weit(P_, d):
    u0, u1 = min(p[0] for p in P_), max(p[0] for p in P_); v0, v1 = min(p[1] for p in P_), max(p[1] for p in P_); a, b = (u0+u1)/2, (v0+v1)/2; return [(a+(p[0]-a)*(1+2*d/(u1-u0)), b+(p[1]-b)*(1+2*d/(v1-v0))) for p in P_]
side('Trim', fillet(weit(K, .014), .135, 6), .031, bevel=.006, seg=2)
GR = [(-.17, .26), (.24, .26), (.30, -.10), (.44, -.86), (.42, -1.02), (.30, -1.07), (.02, -1.03), (-.05, -.95), (-.13, -.30)]
side('Plum', fillet(GR, .07, 5), .185, bevel=.085, seg=6); side('Trim', fillet(weit(GR, .012), .075, 5), .031, bevel=.006, seg=2)
for s in (-1, 1):
    platte('Trim', fillet([(-s*z, y) for z, y in ((-.02, .02), (.17, .02), (.215, -.22), (.33, -.86), (.10, -.86), (.0, -.30))], .05, 4), s, .15, .200, bevel=.014)
    for i in range(6): y = -.09-i*.125; z = .100+.155*(-y-.05); m.box('Trim', (s*.200, y, z), (.030, .040, .17), .010)
    for z, y in ((.17, .72), (-.45, .30), (-1.75, .30), (-1.95, .86)): m.disc('Brass', (s*.332, y, z), (s, 0, 0), .040, .022, .007, 20); m.box('Dark', (s*.353, y, z), (.016, .052, .012), .002)
for i in range(4): t = -.38-i*.135; m.box('Trim', (0, t, -.112+.155*(-t-.35)*.9), (.20, .060, .09), .020, seg=3)

# ---------------------------------------------------------------- Basaltstab hinten, Sichtfenster auf den Vorschub links, Ersatzstaebe rechts
m.lathe('Brass', [(0, .26), (.235, .26), (.245, .275), (.245, .345), (.225, .365), (.174, .365), (.174, .328), (0, .328)], B, Z, 40, 30)
platte('Brass', rect(-1.62, .455, -.62, .745, .10, 6), -1, .30, .405, holes=[rect(-1.57, .500, -.67, .700, .06, 6)], bevel=.008)   # Rahmen mit echter Oeffnung
platte('Dark', rect(-1.595, .478, -.645, .722, .08, 6), -1, .28, .354, bevel=.003)
platte('Basalt', rect(-1.605, .530, -.635, .670, .012, 2), -1, .27, .384, bevel=.010)
for i in range(3):
    z = -.86-i*.26; m.lathe('Steel', [(0, .33), (.062, .33), (.062, .405), (.052, .415), (0, .415)], (0, .60, z), mul(X, -1), 12, 20); m.disc('Brass', (-.410, .60, z), mul(X, -1), .024, .018, .005, 14)
R6 = lambda mat, O, A, r, L: m.lathe(mat, [(0, 0), (r-.018, 0), (r, .018), (r, L-.018), (r-.018, L), (0, L)], O, A, 6, 20)
for y in (.46, .74):
    R6('Basalt', (.475, y, -.46), FW, .118, 1.44)
    for z in (-.80, -1.56): m.lathe('Brass', [(.09, -.045), (.130, -.045), (.137, -.036), (.137, .036), (.130, .045), (.09, .045)], (.475, y, z), Z, 32, 30)
for z in (-.80, -1.56): m.box('Brass', (.365, .60, z), (.07, .36, .080), .014)
platte('Cream', rect(.86, .565, 1.50, .635, .03, 4), 1, .30, .356, bevel=.006)

# ---------------------------------------------------------------- Thermometer zum Spieler, Schneeflocke oben
N = norm((0, .52, .854)); V = norm(sub(Y, mul(N, dot(Y, N)))); T = (0, 1.225, -.03)
m.lathe('Plum', [(0, -.22), (.17, -.22), (.215, -.10), (.215, .0), (0, .0)], T, N, 44, 40); m.lathe('Brass', [(.165, -.02), (.222, -.02), (.226, -.01), (.226, .035), (.214, .048), (.190, .048), (.180, .036), (.180, .012)], T, N, 44, 40)
m.disc('Cream', add(T, mul(N, -.03)), N, .185, .046, .003, 44)
arc('Tank', D(175), D(228), .118, .156, -.045, .026, T, X, V, N); arc('Yellow', D(75), D(170), .118, .156, -.045, .026, T, X, V, N); arc('Lava', D(-48), D(70), .118, .156, -.045, .026, T, X, V, N)
for i in range(9): a = D(-48+i*34.5); U_ = add(mul(X, math.cos(a)), mul(V, math.sin(a))); m.box('Trim', add(T, add(mul(U_, .096), mul(N, .016))), (.024, .009, .020), .002, U=U_, V=cross(N, U_), W=N)
a = D(22); U_ = add(mul(X, math.cos(a)), mul(V, math.sin(a))); m.box('Accent', add(T, add(mul(U_, .050), mul(N, .032))), (.110, .017, .010), .003, U=U_, V=cross(N, U_), W=N); m.disc('Dark', add(T, mul(N, -.005)), N, .026, .052, .005, 20)
m.disc('Cream', (0, 1.00, -1.05), Y, .235, .058, .012, 48); m.lathe('Brass', [(.225, .02), (.262, .022), (.266, .034), (.266, .054), (.254, .066), (.236, .066), (.228, .054)], (0, 1.00, -1.05), Y, 48, 40); flake(m, (0, 1.058, -1.05), X, FW, Y, 1.45, .0)

# ---------------------------------------------------------------- Schmelzkammer: Keramikflansch, Lava im Glas, Kaefig
m.lathe('Cream', [(0, 2.40), (.40, 2.40), (.445, 2.42), (.455, 2.45), (.455, 2.52), (.435, 2.56), (.37, 2.59), (.35, 2.64), (0, 2.64)], B, FW, 64, 40)
m.lathe('Basalt', [(0, 2.62), (.335, 2.62), (.345, 2.635), (.345, 2.72), (.335, 2.735), (0, 2.735)], B, FW, 56, 30)
m.lathe('Lava', [(0, 2.70)]+[(.232+.012*math.sin(t*9.3)+.007*math.sin(t*23), t) for t in (2.72+.05*i for i in range(23))]+[(0, 3.84)], B, FW, 48, 50)
for i, (a, t, w, l) in enumerate(((20, 2.86, 26, .13), (75, 3.18, 20, .20), (130, 2.95, 30, .15), (170, 3.42, 22, .18), (215, 3.08, 28, .14), (265, 3.36, 20, .16), (310, 2.92, 24, .18), (345, 3.46, 26, .12), (100, 3.60, 24, .10), (240, 3.66, 22, .10))):   # erkaltete Schollen
    arc('Basalt', D(a-w), D(a+w), .20, .262, -t-l/2, -t+l/2, B, n=6, bevel=.012)
m.lathe('GlassClear', [(.300, 2.73), (.300, 3.80)], B, FW, 56, 40)
m.lathe('Basalt', [(0, 3.80), (.335, 3.80), (.345, 3.815), (.345, 3.90), (.335, 3.915), (0, 3.915)], B, FW, 56, 30)
for i in range(6):
    a = D(30+60*i); O = pol(.330, a); m.tube('Brass', [(O[0], O[1], -2.60), (O[0], O[1], -3.93)], .026, 14)
    m.lathe('Brass', [(0, 3.90), (.046, 3.90), (.046, 3.945), (.036, 3.957), (0, 3.957)], O, FW, 6, 20)
for x, mat in ((-.085, 'Accent'), (.085, 'Trim')):   # Heizkabel ueber den Flansch zur Kammer
    mutter((x, .985, -2.10), Y, .040, .05); m.tube(mat, [(x, 1.00, -2.10), (x, 1.17, -2.10), (x, 1.17, -2.75), (x, .985, -3.86)], .024, 14, .13)
m.box('Basalt', (0, .968, -3.858), (.27, .09, .10), .018)

# ---------------------------------------------------------------- Keramikspitze mit Messingmundstueck und Lavatropfen
m.lathe('Cream', [(0, 3.90), (.275, 3.90), (.290, 3.915), (.290, 3.99), (.270, 4.03), (.225, 4.14), (.190, 4.30), (.165, 4.50), (.140, 4.75), (.122, 4.96), (.115, 5.02), (0, 5.02)], B, FW, 48, 35)
for t, r in ((4.10, .252), (4.24, .216), (4.38, .194)): m.lathe('Accent', [(r-.04, t-.026), (r+.016, t-.020), (r+.016, t+.020), (r-.04, t+.026)], B, FW, 48, 50)
m.lathe('Brass', [(0, 4.94), (.135, 4.94), (.145, 4.955), (.145, 5.04), (.130, 5.06), (.085, 5.10), (.070, 5.20), (.066, 5.28), (.058, 5.30), (.042, 5.30), (.036, 5.285), (.036, 5.22), (0, 5.22)], B, FW, 40, 35)
m.disc('Lava', (0, YB, -5.225), FW, .034, .050, .012, 20)
m.lathe('Lava', [(0, -.005), (.012, .0), (.016, .02), (.024, .05), (.034, .075), (.036, .095), (.026, .118), (0, .128)], (0, YB-.046, -5.275), mul(Y, -1), 20, 60)

# ---------------------------------------------------------------- Drahtstaender wie bei der Klebepistole
ST = [(-.30, .30, -2.12), (-.36, .13, -2.14), (-.36, -.92, -2.62), (.36, -.92, -2.62), (.36, .13, -2.14), (.30, .30, -2.12)]; m.tube('Steel', ST, .034, 16, .12)
for s in (-1, 1): m.lathe('Brass', [(0, .30), (.075, .30), (.075, .385), (.062, .400), (0, .400)], (0, .235, -2.12), (s, 0, 0), 24, 30)
m.lathe('Trim', [(.02, -.20), (.050, -.20), (.056, -.19), (.056, .19), (.050, .20), (.02, .20)], (0, -.92, -2.62), X, 20, 40)

# ---------------------------------------------------------------- Griff links mit Hitzeteller
HX, HZ = -1.40, -2.30; m.tube('Steel', [(-.28, .56, HZ), (HX, .56, HZ), (HX, .20, HZ)], .066, 20, .16); m.lathe('Brass', [(0, 0), (.125, 0), (.125, .045), (.105, .062), (0, .062)], (-.325, .56, HZ), mul(X, -1), 32, 30)
H = (HX, 0, HZ); m.lathe('Cream', [(0, .245), (.20, .245), (.235, .255), (.245, .275), (.235, .300), (.10, .335), (.08, .36), (0, .36)], H, Y, 48, 40)
HP = [(HX, .27-1.0*t, HZ) for t in (i/12 for i in range(13))]; wq, tq = (lambda t: .27+.05*math.sin(math.pi*t)+.03*t*t), (lambda t: .33+.05*math.sin(math.pi*t)+.05*t*t)
sweep(m, 'Plum', HP, X, wq, tq, .46, n=6)
for i in range(6): t = .16+i*.125; sweep(m, 'Trim', [(HX, .27-t-d, HZ) for d in (-.036, -.022, .022, .036)], X, lambda u, t=t: wq(t)+(.026 if .1 < u < .9 else -.02), lambda u, t=t: tq(t)+(.026 if .1 < u < .9 else -.02), .46, n=6)
sweep(m, 'Brass', [(HX, y, HZ) for y in (-.70, -.715, -.765, -.78)], X, lambda u: .345 if .1 < u < .9 else .31, lambda u: .425 if .1 < u < .9 else .39, .46, n=6)

m.node('Joint_Rod', 'Ground', (0, YB, .30))   # Basaltstab, wandert beim Druecken nach -Z
R6('Basalt', (0, 0, -.02), Z, .150, .56)
for z in (.17, .32): m.lathe('Cream', [(.12, z-.018), (.1590, z-.014), (.1590, z+.014), (.12, z+.018)], (0, 0, 0), Z, 6, 20)
m.node('Joint_Trigger', 'Ground', (0, .16, -.36))   # langer Vorschubhebel fuer drei Finger, Hub 0,4 nach hinten
side('Accent', fillet([(.03, .06), (.05, -.05), (.035, -.22), (.075, -.44), (.045, -.50), (-.015, -.49), (-.070, -.25), (-.085, .06)], .025, 4), .085, bevel=.026, seg=4)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.4, .3, -2.3)), ('Nozzle', (0, .6, -5.3)), ('NozzlePivot', (0, .6, -5.3)), ('Effect', (0, .6, -5.3))): m.node(n_, 'Ground', p)
finish(m, D_, (0, 1.03, -.6))
