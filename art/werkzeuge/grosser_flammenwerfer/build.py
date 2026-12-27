"""Grosser Flammenwerfer als kleine Dampflok. Weg: Kessel (Dampfdruck) - Dom - Brennstofftank rechts - Ventil (Abzug) - Duesenkranz;
gezuendet wird am Glutkorb in der Muendung. Dezimeter, -Z vorn."""
import os, random, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0); RB = .50; rnd = random.Random(4)
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def mutter(O, A, r=.060, h=.045): m.lathe('Brass', [(0, 0), (r, 0), (r, h), (r*.8, h+.012), (0, h+.012)], O, A, 6, 20)
def pol(r, a, t=0): return (r*math.cos(a), YB+r*math.sin(a), -t)
def torus(mat, r, t, k, O=B, A=FW, n=48): m.lathe(mat, [(r+k*math.cos(a), t+k*math.sin(a)) for a in (2*math.pi*i/12 for i in range(13))], O, A, n, 60)

# ---------------------------------------------------------------- Kessel mit Baendern und Nieten
m.lathe('Tank', [(0, -.80), (.44, -.80), (RB, -.74), (RB, 2.98), (0, 2.98)], B, FW, 72, 30)
for t in (-.52, .42, 1.52, 2.52): m.lathe('Brass', [(RB-.02, t-.050), (RB+.018, t-.044), (RB+.018, t+.044), (RB-.02, t+.050)], B, FW, 72, 40)
for t in (-.62, .54, 1.40, 2.64):
    for i in range(18): a = 2*math.pi*(i+.5)/18; m.lathe('Tank', [(.020, -.01), (.020, .005), (.013, .013), (0, .015)], pol(RB, a, t), (math.cos(a), math.sin(a), 0), 10, 60)

# ---------------------------------------------------------------- Armaturentafel hinten: Manometer, Schneeflocke, Handrad
m.lathe('Trim', [(0, .76), (.455, .76), (.465, .775), (.465, .815), (.450, .830), (0, .830)], B, Z, 64, 30); m.lathe('Brass', [(.440, .78), (.440, .845), (.452, .858), (.490, .850), (.514, .820), (.518, .80), (.518, .715), (.510, .705), (.48, .70)], B, Z, 64, 40)
G = (-.200, YB+.115, .83); m.lathe('Brass', [(.150, -.01), (.200, -.01), (.200, .040), (.188, .052), (.168, .052), (.160, .040), (.160, .012)], G, Z, 44, 40); m.disc('Cream', add(G, (0, 0, -.019)), Z, .165, .039, .003, 44)
def arcb(mat, a0, a1, r0, r1, d0, d1, O, n=14):
    a0, a1 = math.radians(a0), math.radians(a1); Q = [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)]; m.extr(mat, Q, d0, d1, O, bevel=.002, seg=2)
arcb('Accent', -40, 20, .112, .142, -.030, .030, G); arcb('Moss', 30, 130, .112, .142, -.030, .030, G)
for i in range(9): a = math.radians(-40+i*32.5); m.box('Trim', add(G, (.092*math.cos(a), .092*math.sin(a), .020)), (.026, .009, .020), .002, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0))
a = math.radians(62); m.box('Accent', add(G, (.052*math.cos(a), .052*math.sin(a), .036)), (.112, .017, .010), .003, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0)); m.disc('Dark', G, Z, .025, .052, .005, 20)
S = (.205, YB+.115, .83); m.disc('Cream', add(S, (0, 0, -.02)), Z, .165, .055, .010, 44); m.lathe('Brass', [(.160, -.01), (.190, -.01), (.190, .030), (.180, .040), (.160, .040)], S, Z, 44, 40); flake(m, add(S, (0, 0, .035)), X, Y, Z, 1.05, .0)
for a in (200, 250, 290, 340): m.disc('Brass', pol(.385, math.radians(a), -.825), Z, .026, .022, .007, 16)

# ---------------------------------------------------------------- Griff mit Leder, Abzug und Buegel
side('Iron', fillet([(-.80, .20), (-.80, .07), (-.74, .03), (.22, .03), (.28, .20)], .03, 4), .16, bevel=.02)
P = [(0, .08-1.05*t, .030+.215*t) for t in (i/12 for i in range(13))]; PD = sub(P[-1], P[0]); GD = norm(PD); GF = norm(cross(X, GD)); GF = GF if GF[2] < 0 else mul(GF, -1)
wi, th = (lambda t: .35+.035*math.sin(math.pi*t)+.03*t), (lambda t: .41+.045*math.sin(math.pi*min(1, t*1.15))+.03*t)
sweep(m, 'Leather', P, X, wi, th, .46, n=6)
sweep(m, 'Iron', [add(add(P[0], mul(PD, t)), mul(GF, -th(t)/2+.012)) for t in (.098*i for i in range(11))], X, .125, .055, .3)   # Rueckenschiene
for t in (.2, .5, .8): m.disc('Brass', add(add(P[0], mul(PD, t)), mul(GF, -th(t)/2-.012)), mul(GF, -1), .026, .018, .006, 16)
for i in range(4): t = .32+i*.13; m.box('Leather', add(add(P[0], mul(PD, t)), mul(GF, th(t)/2-.028)), (.21, .070, .098), .022, V=GD, W=GF, seg=3)
sweep(m, 'Brass', [add(P[-1], mul(GD, d)) for d in (-.03, -.015, .045, .06)], X, lambda t: .45 if .1 < t < .9 else .42, lambda t: .51 if .1 < t < .9 else .48, .44, n=6)
sweep(m, 'Brass', [(0, .06, -.64), (0, -.14, -.64), (0, -.26, -.60), (0, -.335, -.50), (0, -.355, -.38), (0, -.355, -.02)], X, .12, .036, .3)

# ---------------------------------------------------------------- Dampfdom, Brennstofftank rechts mit Standglas
DO = (0, YB+RB-.04, -.98); m.lathe('Brass', [(0, 0), (.225, 0), (.235, .02), (.225, .055), (.185, .075), (.180, .20), (.165, .265), (.120, .315), (.060, .340), (0, .345)], DO, Y, 48, 45)
m.lathe('Accent', [(0, .33), (.030, .33), (.030, .37), (.044, .385), (.044, .42), (.030, .435), (0, .435)], DO, Y, 20, 40)
Q = rect(.42, .30, .82, .94, .11, 6); m.extr('Accent', Q, -2.36, -.62, bevel=.045, seg=4)
for z in (-.94, -2.04): m.extr('Brass', rect(.40, .284, .836, .956, .125, 6), z-.038, z+.038, bevel=.010); m.box('Brass', (.43, .29, z), (.16, .05, .076), .012)
m.lathe('Brass', [(0, 0), (.095, 0), (.095, .035), (.110, .042), (.110, .095), (.098, .108), (0, .108)], (.64, .93, -1.66), Y, 24, 30)
SX, SZ = .872, -1.49
for y in (.415, .800): m.box('Brass', (SX-.028, y, SZ), (.10, .050, .070), .012)
m.tube('Fuel', [(SX, .43, SZ), (SX, .675, SZ)], .020, 14); m.tube('GlassClear', [(SX, .418, SZ), (SX, .79, SZ)], .032, 18); m.box('Cream', (.822, .610, SZ), (.020, .33, .16), .006)
mutter((.17, YB+RB+.10, -.98), X); m.tube('Copper', [(.19, YB+RB+.10, -.98), (.64, YB+RB+.10, -.98), (.64, .92, -.98)], .036, 16, .11); mutter((.64, .955, -.98), Y)
mutter((.64, .46, -2.34), FW); m.tube('Copper', [(.64, .46, -2.38), (.64, .46, -2.56), (.69, .46, -2.76), (.69, .46, -4.02), (.50, .50, -4.02)], .038, 16, .10)

# ---------------------------------------------------------------- Rauchkammer mit Glutfenster, Schornstein
RS = .58; m.lathe('Iron', [(0, 2.90), (RS-.02, 2.90), (RS, 2.92), (RS, 3.86), (RS-.02, 3.88), (0, 3.88)], B, FW, 72, 30)
for t in (3.00, 3.78):
    for i in range(16): a = 2*math.pi*(i+.5)/16; m.disc('Steel', pol(RS-.01, a, t), (math.cos(a), math.sin(a), 0), .022, .026, .007, 12)
W = (0, YB, -3.44); L_ = mul(X, -1)
m.lathe('Brass', [(.165, .50), (.245, .50), (.245, .600), (.232, .616), (.186, .616), (.172, .600), (.172, .55)], W, L_, 44, 40); m.disc('Glow', W, L_, .175, .575, .004, 40)
for y in (-.10, 0, .10): m.box('Iron', (-.592, YB+y, -3.44), (.026, .026, 2*math.sqrt(.180**2-y*y)), .007)
m.box('Brass', (-.600, YB, -3.185), (.05, .13, .06), .012); m.box('Brass', (-.605, YB, -3.70), (.05, .05, .09), .012)
CH = (0, YB+RS-.05, -3.42); m.lathe('Iron', [(0, 0), (.215, 0), (.225, .02), (.215, .05), (.150, .085), (.138, .12), (.138, .30), (.165, .38), (.205, .44), (.200, .46), (.165, .46), (.120, .36), (.110, .28), (0, .28)], CH, Y, 48, 40); torus('Brass', .190, .455, .026, CH, Y); m.disc('Dark', add(CH, (0, .27, 0)), Y, .115, .020, .003, 28)

# ---------------------------------------------------------------- Muendung: Mantel, Schlitze, Duesenkranz, Glutkorb
m.lathe('Steel', [(0, 3.84), (.53, 3.84), (.54, 3.85), (.54, 4.18), (.585, 4.30), (.62, 4.38), (.62, 5.22), (.65, 5.36), (.70, 5.58), (.735, 5.80), (.735, 5.985), (.720, 6.0), (.665, 6.0), (.650, 5.985), (.625, 5.72), (.575, 5.44), (.560, 5.28), (0, 5.28)], B, FW, 72, 30)
m.lathe('Brass', [(.52, 3.94), (.580, 3.945), (.590, 3.955), (.590, 4.085), (.580, 4.095), (.52, 4.10)], B, FW, 72, 30); m.lathe('Accent', [(.71, 5.76), (.757, 5.765), (.765, 5.775), (.765, 5.955), (.757, 5.965), (.71, 5.97)], B, FW, 72, 30)
for i in range(12):
    a = 2*math.pi*(i+.5)/12; Dd = (math.cos(a), math.sin(a), 0); T = (-math.sin(a), math.cos(a), 0)
    m.extr('Brass', rect(-.075, -.29, .075, .29, .072, 6), .60, .632, (0, YB, -4.80), T, FW, Dd, bevel=.006); m.extr('Dark', rect(-.048, -.262, .048, .262, .046, 6), .588, .642, (0, YB, -4.80), T, FW, Dd, bevel=.003)
m.disc('Iron', (0, YB, -5.26), FW, .565, .036, .004, 56); torus('Copper', .415, 5.325, .040)
for i in range(8):
    a = 2*math.pi*(i+.5)/8; O = pol(.415, a); m.lathe('Brass', [(0, 5.30), (.062, 5.30), (.062, 5.385), (.044, 5.42), (.044, 5.475), (.024, 5.475), (.024, 5.44), (0, 5.44)], O, FW, 20, 40); m.disc('Dark', (O[0], O[1], -5.43), FW, .023, .018, .001, 12)
m.lathe('Iron', [(0, 5.27), (.07, 5.27), (.05, 5.33), (.05, 5.38), (.17, 5.40), (.185, 5.415), (.17, 5.43), (0, 5.43)], B, FW, 36, 30)
for i in range(9):
    a = 2*math.pi*i/9; m.tube('Iron', [pol(.165, a, 5.41), pol(.205, a, 5.49), pol(.215, a, 5.58), pol(.190, a, 5.68), pol(.140, a, 5.75)], .013, 8, .02)
for r, t in ((.207, 5.53), (.140, 5.75)): torus('Iron', r, t, .016)
for i in range(26):   # Glut
    a = i*2.399; q = math.sqrt((i+.5)/26)*.150; t = 5.47+(i % 4)*.062-.25*q; O = pol(q, a, t); A = norm((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))); k = rnd.uniform(.040, .056)
    m.lathe('Dark' if i % 5 == 2 else ('Glow' if i % 2 else 'Fuel'), [(0, -k), (k*.75, -k*.55), (k, .1*k), (k*.6, k*.75), (0, k*.9)], O, A, 6, 15)

# ---------------------------------------------------------------- Buegel fuer die linke Hand
HX, HZ = -1.70, -3.10; m.tube('Steel', [(-.45, .80, HZ), (HX, .80, HZ), (HX, -.62, HZ), (-.92, -.62, HZ), (-.36, .18, HZ)], .058, 20, .17)
for O, A in (((-.500, .80, HZ), L_), ((-.415, .10, HZ), norm((-.56, -.80, 0)))): m.lathe('Brass', [(0, 0), (.115, 0), (.115, .045), (.095, .062), (0, .062)], O, A, 28, 30)
H = (HX, 0, HZ); m.lathe('Wood', [(0, .47), (.125, .47), (.140, .45), (.158, .30), (.166, .08), (.166, -.12), (.158, -.30), (.140, -.44), (.125, -.46), (0, -.46)], H, Y, 44, 40)
for y0, y1 in ((.455, .515), (-.505, -.445)): m.lathe('Brass', [(.05, y0), (.140, y0), (.152, y0+.012), (.152, y1-.012), (.140, y1), (.05, y1)], H, Y, 40, 30)
for y in (.24, .02, -.20): m.lathe('Leather', [(.14, y-.045), (.172, y-.040), (.178, y), (.172, y+.040), (.14, y+.045)], H, Y, 44, 50)

m.node('Joint_Dial', 'Ground', (0, YB-.185, .83))   # Handrad fuer den Dampfdruck, dreht um Z
m.lathe('Brass', [(0, -.02), (.040, -.02), (.040, .075), (.052, .080), (.052, .125), (.036, .140), (0, .140)], (0, 0, 0), Z, 24, 40); torus('Accent', .130, .100, .023, (0, 0, 0), Z)
for i in range(5): a = math.pi/2+2*math.pi*i/5; m.tube('Accent', [(.03*math.cos(a), .03*math.sin(a), .10), (.13*math.cos(a), .13*math.sin(a), .10)], .014, 10)
m.node('Joint_Trigger', 'Ground', (0, .04, -.35))   # Abzug, Hub 0,4 nach hinten
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .066, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.7, .4, -3.1)), ('Nozzle', (0, .6, -6.0)), ('NozzlePivot', (0, .6, -6.0)), ('Effect', (0, .6, -6.0))): m.node(n_, 'Ground', p)
finish(m, D_, (0, YB+RB, -.1))
