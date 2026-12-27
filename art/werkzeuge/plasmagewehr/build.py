"""Plasmagewehr als Roehrenradio: Blockbatterie rechts - zwei Kipproehren (links/rechts im Wechsel) - zwei Glaslaeufe mit Spulen. Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB, XB = .60, .19; D = math.radians
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def kreis(x, y, r, n=36): return [(x+r*math.cos(2*math.pi*i/n), y+r*math.sin(2*math.pi*i/n)) for i in range(n)]
def torus(mat, r, t, k, O, A=FW, n=40): m.lathe(mat, [(r+k*math.cos(a), t+k*math.sin(a)) for a in (2*math.pi*i/12 for i in range(13))], O, A, n, 60)
def bogen(w, u=.18, ys=.68, h=.36, r=.06, n=28):   # Radioform: gerade Seiten, runder Bogen oben
    return [(-w+r, u), (w-r, u), (w-r*.3, u+r*.3), (w, u+r)]+[(w*math.cos(math.pi*i/n), ys+h*math.sin(math.pi*i/n)) for i in range(n+1)]+[(-w, u+r), (-w+r*.3, u+r*.3)]
def stadion(r, n=20): return [(XB+r*math.cos(a), YB+r*math.sin(a)) for a in (-math.pi/2+math.pi*i/n for i in range(n+1))]+[(-XB+r*math.cos(a), YB+r*math.sin(a)) for a in (math.pi/2+math.pi*i/n for i in range(n+1))]
def arc(mat, a0, a1, r0, r1, d0, d1, O, n=20):
    a0, a1 = D(a0), D(a1); m.extr(mat, [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)], d0, d1, O, bevel=.003, seg=2)

# ---------------------------------------------------------------- Radiogehaeuse mit Zierleisten
m.extr('Nuss', bogen(.42), -1.45, .60, bevel=.05, seg=4)
for z in (.44, -1.29): m.extr('Brass', bogen(.436, .164, .68, .376), z-.045, z+.045, bevel=.012)
m.extr('Brass', bogen(.385, .215, .68, .325), .525, .640, holes=[bogen(.345, .255, .68, .285)[::-1]], bevel=.010)
m.extr('Trim', bogen(.36, .24, .68, .30), .54, .618, bevel=.003)
# Skala mit Zeiger, Schneeflocke, zwei Drehknoepfe
SK = (0, .640, .60); m.extr('Cream', [(.285*math.cos(math.pi*i/24), .285*math.sin(math.pi*i/24)) for i in range(25)], .0, .032, SK, bevel=.004)
arc('Accent', 8, 42, .205, .245, .010, .042, SK, 8); arc('Tank', 46, 172, .205, .245, .010, .042, SK)
for i in range(9): a = D(10+20*i); m.box('Trim', add(SK, (.170*math.cos(a), .170*math.sin(a), .034)), (.034, .010, .020), .002, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0))
a = D(118); m.box('Accent', add(SK, (.100*math.cos(a), .100*math.sin(a), .052)), (.190, .016, .012), .003, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0)); m.disc('Brass', add(SK, (0, .012, -.012)), Z, .032, .082, .008, 20)
m.disc('Cream', (0, .425, .60), Z, .135, .050, .008, 40); flake(m, (0, .425, .651), X, Y, Z, .84, .0)
for s in (-1, 1):
    O = (s*.235, .405, .60); m.disc('Brass', O, Z, .080, .032, .006, 28); m.lathe('Cream', [(0, .02), (.060, .02), (.064, .03), (.058, .085), (.050, .095), (0, .095)], O, Z, 12, 25); m.box('Accent', add(O, (0, .030, .096)), (.012, .040, .018), .003)
# Lautsprecher links
m.extr('Brass', rect(-1.13, .27, -.17, .67, .10, 6), .40, .452, (0, 0, 0), Z, Y, (-1, 0, 0), holes=[rect(-1.08, .32, -.22, .62, .06, 6)], bevel=.010)
m.extr('Cream', rect(-1.10, .30, -.20, .64, .08, 6), .39, .428, (0, 0, 0), Z, Y, (-1, 0, 0), bevel=.003)
for i in range(7): m.box('Nuss', (-.434, .47, -.65+(i-3)*.118), (.034, .33, .036), .010)

# ---------------------------------------------------------------- Blockbatterie rechts mit Druckknoepfen
BZ = -.62; m.box('Moss', (.575, .46, BZ), (.31, .46, .84), .040, seg=4); m.box('Trim', (.575, .46, BZ-.38), (.330, .480, .13), .040, seg=4)
for z in (BZ+.30, BZ-.18): m.box('Steel', (.560, .46, z), (.360, .492, .060), .020)
m.extr('Cream', [(-.075, -.008), (.020, .125), (.007, .027), (.075, .027), (-.020, -.125), (-.007, -.008)], .720, .752, (0, .46, BZ+.08), FW, Y, X, bevel=.004)
for y, mat, n in ((.57, 'Accent', 24), (.35, 'Dark', 6)):
    m.lathe('Brass', [(0, .42), (.062, .42), (.062, .50), (.050, .515), (0, .515)], (.575, y, BZ), FW, n, 30); m.lathe('Trim', [(0, .49), (.078, .49), (.084, .50), (.084, .555), (.074, .568), (0, .568)], (.575, y, BZ), FW, 28, 30)
    m.tube(mat, [(.575, y, BZ-.55), (.575, y, BZ-.70), (.33, y, BZ-.76)], .026, 14, .09)

# ---------------------------------------------------------------- Zwei Kipproehren oben: Sockel und Glas
for s in (-1, 1):
    O = (s*.18, .96, -.55); m.lathe('Brass', [(0, -.07), (.128, -.07), (.128, .070), (.118, .082), (0, .082)], O, Y, 32, 30); m.lathe('Cream', [(0, .07), (.100, .07), (.106, .08), (.106, .120), (.096, .130), (0, .130)], O, Y, 32, 30)
    m.lathe('GlassClear', [(.084, .125), (.098, .16), (.100, .34), (.090, .40), (.064, .44), (.026, .462), (.012, .490), (0, .495)], O, Y, 32, 60)
    for t in (-1, 1): m.tube('Steel', [(O[0]+t*.048, 1.08, O[2]), (O[0]+t*.048, 1.335, O[2])], .008, 8)
    m.disc('Steel', (O[0], 1.330, O[2]), Y, .066, .016, .003, 20)

# ---------------------------------------------------------------- Zwei Glaslaeufe, Schellen, Spulen
KL = (-1.51, -2.40, -3.40, -4.40)
for s in (-1, 1):
    A = (s*XB, YB, 0); m.lathe('GlassClear', [(.120, 1.40), (.120, 5.32)], A, FW, 32, 60)
    m.lathe('Dark', [(0, 1.44), (.108, 1.44), (.108, 1.585), (.060, 1.61), (.030, 1.66), (0, 1.66)], A, FW, 28, 30)
    for a, b in zip(KL, KL[1:]+(-5.18,)):
        n = 7 if b != -5.18 else 5; m.tube('Copper', [(A[0]+.147*math.cos(2*math.pi*n*i/(n*14)), YB+s*.147*math.sin(2*math.pi*n*i/(n*14)), a+(b-a)*i/(n*14)) for i in range(n*14+1)], .0155, 8, .0)
for i, z in enumerate(KL):
    m.extr('Brass', stadion(.215 if i == 0 else .195), z-.060, z+.060, holes=[kreis(x, YB, .130) for x in (XB, -XB)], bevel=.012)
    m.box('Brass', (0, .385, z), (.16, .11, .115), .012)
side('Nuss', fillet([(-1.40, .44-.02), (-3.46, .42), (-3.56, .36), (-3.42, .24), (-2.60, .20), (-1.40, .20)], .04, 4), .23, bevel=.07, seg=5)
for i in range(4): side('Trim', rect(-2.12-i*.10-.018, .30, -2.12-i*.10+.018, .345, .010, 3), .237, bevel=.004)
m.tube('Steel', [(0, .350, -3.3), (0, .350, -5.36)], .042, 18)
m.extr('Cream', stadion(.235), -5.50, -5.14, holes=[kreis(x, YB, .130) for x in (XB, -XB)], bevel=.016)
m.extr('Brass', stadion(.265), -5.60, -5.42, holes=[kreis(x, YB, .158) for x in (XB, -XB)], bevel=.016)
for s in (-1, 1): torus('Plasma', .138, 5.512, .019, (s*XB, YB, 0))
# Teleskopantenne
m.box('Brass', (0, 1.055, -1.13), (.13, .12, .17), .020); m.lathe('Steel', [(0, -.085), (.030, -.085), (.030, .085), (0, .085)], (0, 1.075, -1.13), X, 16, 30)
for a, b, r in ((1.17, 2.35, .034), (2.30, 3.50, .026), (3.45, 4.62, .018)): m.lathe('Steel', [(0, a), (r, a), (r, b-.02), (r+.007, b-.015), (r+.007, b), (0, b)], (0, 1.075, 0), FW, 18, 30)
m.lathe('Accent', [(.046*math.sin(math.pi*i/10), 4.655-.046*math.cos(math.pi*i/10)) for i in range(11)], (0, 1.075, 0), FW, 20, 60)
m.box('Brass', (0, .915, -3.40), (.055, .27, .075), .010); m.lathe('Brass', [(.018, -.04), (.046, -.04), (.052, -.03), (.052, .03), (.046, .04), (.018, .04)], (0, 1.075, -3.40), Z, 20, 30)

# ---------------------------------------------------------------- Griff aus Bakelit, Buegel
side('Brass', fillet([(-.72, .26), (-.72, .11), (-.64, .05), (.22, .05), (.34, .14), (.34, .26)], .04, 4), .15, bevel=.03)
P = [(0, .10-1.06*t, .035+.225*t) for t in (i/16 for i in range(17))]; PD = sub(P[-1], P[0]); GD = norm(PD); GF = norm(cross(X, GD)); GF = GF if GF[2] < 0 else mul(GF, -1)
w_, t_ = (lambda t: .33+.035*math.sin(math.pi*t)+.03*t), (lambda t: .40+.035*math.sin(math.pi*t)+.05*t)
sweep(m, 'Trim', P, X, w_, t_, .46, n=6)
for i in range(7):
    q = .20+i*.095; sweep(m, 'Trim', [add(P[0], mul(PD, q+u)) for u in (-.022, -.012, .012, .022)], X, lambda u, q=q: w_(q)+(.026 if .1 < u < .9 else -.02), lambda u, q=q: t_(q)+(.026 if .1 < u < .9 else -.02), .46, n=6)
sweep(m, 'Nuss', [add(P[-1], mul(GD, d)) for d in (-.04, -.02, .055, .075)], X, lambda t: .44 if .1 < t < .9 else .40, lambda t: .53 if .1 < t < .9 else .49, .44, n=6)
sweep(m, 'Brass', [(0, .08, -.64), (0, -.14, -.64), (0, -.26, -.60), (0, -.335, -.50), (0, -.355, -.38), (0, -.355, -.02)], X, .11, .036, .3)

# ---------------------------------------------------------------- Griff links: altes Mikrofon
HX, HZ = -1.30, -2.40; H = (HX, 0, HZ); m.tube('Steel', [(-.33, YB, HZ), (HX, YB, HZ), (HX, .40, HZ)], .062, 20, .15); m.lathe('Brass', [(0, 0), (.120, 0), (.120, .050), (.100, .066), (0, .066)], (-.365, YB, HZ), mul(X, -1), 30, 30)
m.lathe('Dark', [(0, .19), (.180, .19), (.195, .28), (.185, .38), (.140, .45), (0, .47)], H, Y, 40, 50)
for i in range(12):   # Korbrippen
    a = 2*math.pi*i/12; m.tube('Steel', [(HX+r*math.cos(a), y, HZ+r*math.sin(a)) for r, y in ((.175, .19), (.200, .28), (.190, .38), (.145, .452), (.08, .478))], .017, 8, .05)
for y0, y1, r in ((.15, .215, .205), (.255, .295, .216), (.445, .500, .105)): m.lathe('Steel', [(.05, y0), (r-.01, y0), (r, y0+.01), (r, y1-.01), (r-.01, y1), (.05, y1)], H, Y, 40, 30)
m.lathe('Trim', [(0, .17), (.175, .17), (.165, .10), (.158, -.10), (.158, -.40), (.166, -.64), (0, -.64)], H, Y, 40, 30)
for i in range(7): y = .03-i*.095; m.lathe('Trim', [(.14, y-.024), (.170, y-.018), (.174, y), (.170, y+.018), (.14, y+.024)], H, Y, 40, 40)
m.lathe('Brass', [(0, -.70), (.170, -.70), (.184, -.688), (.184, -.632), (.172, -.62), (0, -.62)], H, Y, 40, 30)

# ---------------------------------------------------------------- bewegte Teile
for s, n_ in ((-1, 'L'), (1, 'R')):
    m.node('Joint_Cell_'+n_, 'Ground', (s*XB, YB, 0))   # Plasmafaden im Lauf, wird beim Schuss dicker
    m.tube('Plasma', [(0, 0, -1.70), (0, 0, -5.30)], .013, 10); m.lathe('Plasma', [(.046*math.sin(math.pi*i/10), 1.70-.046*math.cos(math.pi*i/10)) for i in range(11)], (0, 0, 0), FW, 20, 60)
    m.node('Joint_Tube_'+n_, 'Ground', (s*.18, 0, -.55))   # Gluehwendel der Kippstufe
    m.lathe('Glow', [(0, 1.095), (.024, 1.105), (.030, 1.20), (.024, 1.30), (0, 1.315)], (0, 0, 0), Y, 16, 50)
m.node('Joint_Trigger', 'Ground', (0, .06, -.35))
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .066, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.3, .3, -2.4)), ('Nozzle', (0, .6, -5.6)), ('NozzlePivot', (0, .6, -5.6)), ('Effect', (0, .6, -5.6))): m.node(n_, 'Ground', p)
finish(m, D_, (0, 1.0, -.2))
