"""Eigener, markenfreier Gelaendewagen. Achsen: +X rechts, +Y oben, -Z vorn, Meter, Ursprung am Boden."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from meshkit import *

MATS = {
 'Paint':   ('C8553A', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Rubber':  ('2A2C33', .0, .93), 'Steel': ('8D97A1', .55, .42), 'Rim': ('F1E4CB', .0, .45), 'Accent': ('F0A43A', .0, .5),
 'Lamp':    ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)), 'Tail': ('D92F2A', .0, .3, dict(glow=.3)),
 'Seat':    ('9A5B3C', .0, .8), 'Cabin': ('59606B', .0, .8), 'Wood': ('B87B4B', .0, .75), 'Canvas': ('6F8F86', .0, .9),
 'Screen':  ('7FD6D0', .0, .4, dict(glow=.4)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
R, AX, WX, YB, YR = .48, 1.42, .93, 1.42, 2.26   # Radradius, Achsen +-z, Radmitte x, Guertellinie, Fensteroberkante
TH = .11                                       # Einzug der Kabine je Meter Hoehe
m = Model()

def wheel(spare=False):
    """Um den Ursprung, Aussenseite +A."""
    def make(O, A):
        w = .155
        P = lambda r, h: (r, h)
        m.lathe('Rubber', [P(.29, -w*.8), P(.31, -w), P(.40, -w*1.0), P(.435, -w*.86), P(.448, -w*.6), P(.448, w*.6), P(.435, w*.86), P(.40, w), P(.31, w), P(.29, w*.8)], O, A, 48, 50)
        U = norm(cross(A, Y if abs(A[1]) < .9 else X)); V = cross(A, U)
        for k in range(18):
            for s in (-1, 1):
                t = 2*math.pi*(k+(.25 if s > 0 else -.25))/18; D = add(mul(U, math.cos(t)), mul(V, math.sin(t))); T = cross(A, D)
                m.box('Rubber', add(O, add(mul(D, .452), mul(A, s*.078))), (.056, .105, .135), .012, U=D, V=T, W=A, seg=1, cs=1)
        m.lathe('Rim', [P(.27, -w*.8), P(.30, -w*.8), P(.30, w*.72), P(.315, w*.86), P(.302, w*.98), P(.285, w*.9), P(.272, w*.5), P(.262, w*.1), P(.262, -w*.8)], O, A, 48, 50)
        holes = [circle(.185*math.cos(a), .185*math.sin(a), .036, 14) for a in (2*math.pi*k/8 for k in range(8))]
        m.extr('Rim', circle(0, 0, .268, 48), w*.12, w*.36, O, U, V, A, holes, .009, 2)
        m.disc('Dark', add(O, mul(A, -w*.5)), A, .26, .04)
        m.lathe('Rim', [P(.115, w*.34), P(.105, w*.5), P(.085, w*.58), P(0, w*.58)], O, A, 32, 40)
        for k in range(6):
            t = 2*math.pi*k/6; m.extr('Steel', circle(0, 0, .013, 6), 0, .022, add(O, add(add(mul(U, .086*math.cos(t)), mul(V, .086*math.sin(t))), mul(A, w*.52))), U, V, A, bevel=.004, seg=2)
        m.extr('Accent', circle(0, 0, .055, 6), w*.5, w*.82, O, U, V, A, bevel=.012)
    return make
put_wheel = wheel()

# ---------------------------------------------------------------- Knoten wie im bestehenden Fahrzeugvertrag
m.node('Ground')
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Steer_F'+side, 'Ground', (s*WX, R, -AX)); m.node('Joint_Wheel_F'+side, 'Joint_Steer_F'+side); put_wheel((0, 0, 0), (s, 0, 0))
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Wheel_R'+side, 'Ground', (s*WX, R, AX)); put_wheel((0, 0, 0), (s, 0, 0))
m.node('Joint_Chassis', 'Ground')

# ---------------------------------------------------------------- Rahmen und Achsen
for s in (-1, 1): m.box('Dark', (s*.42, .60, 0), (.10, .13, 4.3), .02)
for z in (-1.95, -.6, .6, 1.95): m.box('Dark', (0, .60, z), (.8, .09, .10), .02)
for z in (-AX, AX):
    m.tube('Steel', [(-.875, R, z), (.875, R, z)], .05, 14)
    m.lathe('Steel', [(0, -.13), (.09, -.11), (.14, -.04), (.14, .04), (.09, .11), (0, .13)], (.18, R, z), Z, 20, 60)
    for s in (-1, 1):
        m.tube('Accent', [(s*.50, .47, z+.10), (s*.455, .80, z+.05)], .032, 12); m.tube('Dark', [(s*.485, .49, z-.06), (s*.44, .80, z-.05)], .05, 12)
m.tube('Steel', [(.18, R, -AX), (.10, .60, -.3), (.18, R, AX)], .035, 12, .2)
m.tube('Steel', [(-.25, .52, -.7), (-.25, .52, .8), (-.60, .52, .95), (-.60, .50, 2.18)], .035, 12, .15); m.tube('Dark', [(-.25, .52, 0), (-.25, .52, .55)], .08, 16)
m.box('Dark', (0, .70, .02), (1.80, .08, 1.52), .02)
m.box('Dark', (0, .90, -1.50), (1.10, .50, 1.2), .04); m.box('Dark', (0, .88, 1.45), (1.10, .38, 1.3), .04)

# ---------------------------------------------------------------- Karosserieseiten, Tueren mit echten Fugen
def arch(zc, g=0):   # g weitet die Oeffnung: Radlauf < Blech < Radhausschale, damit keine Kanten aufeinander liegen
    return [(zc-.64-g, .56), (zc-.57-g, .88+g*.4), (zc-.31-g*.5, 1.09+g), (zc+.31+g*.5, 1.09+g), (zc+.57+g, .88+g*.4), (zc+.64+g, .56)]
G = .007
fender = [(-2.17, .72, .05), (-2.17, 1.205, .02), (-.86-G, 1.205, .02), (-.86-G, YB, .0), (-.72-G, YB, .02), (-.72-G, .62, .02)]+[(p[0]+(0 if i else 0), max(p[1], .62 if i == 0 else .72), .06) for i, p in enumerate(arch(-AX)[::-1])]
door_f = [(-.72+G, .62, .05), (.27-G, .62, .05), (.27-G, YB, .02), (-.72+G, YB, .02)]
A = arch(AX)
door_r = [(.27+G, .62, .05), (.775, .62, .04), (A[1][0], A[1][1], .06), (1.10-G, 1.082, .03), (1.10-G, YB, .02), (.27+G, YB, .02)]
quarter = [(1.10+G, 1.09, .01), (A[3][0], A[3][1], .06), (A[4][0], A[4][1], .06), (A[5][0]-.015, .72, .02), (2.16, .72, .05), (2.16, YB, .02), (1.10+G, YB, .02)]
for s in (-1, 1):
    B = dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0))
    for p in (fender, door_f, door_r, quarter): m.extr('Paint', fillet(p, 0, 5), .885, .975, bevel=.018, **B)
    m.extr('Dark', [(-.70, .64), (.76, .64), (.84, .9), (1.09, 1.12), (1.30, 1.12), (1.30, 1.40), (-.70, 1.40)], .84, .90, bevel=.005, **B)
    # kantige, weich gefaste Radlaeufe
    for zc in (-AX, AX):
        out = [(zc-.77, .60, .03), (zc-.67, .95, .10), (zc-.36, 1.185, .10), (zc+.36, 1.185, .10), (zc+.67, .95, .10), (zc+.77, .60, .03)]
        inn = [(p[0], p[1], .07) for p in arch(zc, -.018)]; inn[0] = (zc-.622, .60, .02); inn[-1] = (zc+.622, .60, .02)
        m.extr('Trim', fillet(out+inn[::-1], 0, 5), .90, 1.10, bevel=.032, seg=4, **B)
        lin = [(p[0]*1+0, p[1]) for p in arch(zc, .014)]; lo = [(zc+(p[0]-zc)*1.06, p[1]+(.03 if p[1] > .8 else 0)) for p in lin]
        m.extr('Dark', lo+lin[::-1], .54, .93, bevel=.004, **B)
        m.extr('Dark', [(p[0], max(p[1], .66)) for p in lo], .50, .55, bevel=.004, **B)
        for t in (-.24, 0, .24): m.disc('Dark', (s*1.097, 1.137, zc+t), (s, 0, 0), .014, .012, .004, 10)
    m.extr('Trim', fillet([(-.74, .60, .03), (.74, .60, .03), (.74, .74, .03), (-.74, .74, .03)]), .93, 1.0, bevel=.02, **B)   # Schweller
    m.box('Trim', (s*1.06, .53, 0), (.20, .05, 1.36), .02); 
    for z in (-.5, .5): m.tube('Dark', [(s*.45, .60, z), (s*1.02, .52, z)], .026, 10)
    for z in (-.42, -.14, .14, .42): m.box('Dark', (s*1.06, .557, z), (.13, .012, .16), .005)
    # Sicke, Griffe, Scharniere
    m.extr('Paint', rect(-.65, 1.215, .19, 1.265, .024), .965, .992, bevel=.012, **B); m.extr('Paint', rect(.35, 1.215, 1.02, 1.265, .024), .965, .992, bevel=.012, **B)
    m.extr('Paint', rect(1.18, 1.215, 2.05, 1.265, .024), .965, .992, bevel=.012, **B)
    for z in (.13, .96):
        m.box('Trim', (s*.982, 1.335, z), (.03, .07, .20), .012); m.box('Steel', (s*1.004, 1.345, z), (.026, .03, .15), .011)
    for z in (-.705, .285):
        for y in (.86, 1.13): m.tube('Trim', [(s*.985, y-.045, z), (s*.985, y+.045, z)], .017, 10)
    # Lufteinlass im Kotfluegel
    m.extr('Trim', rect(-.86, 1.12, -.80, 1.19, .015), .965, .985, bevel=.006, **B)

# ---------------------------------------------------------------- Haube als Muschel mit erhoehter Mitte
hood = [(-.975, 1.218, 0), (-.975, 1.325, .07), (-.66, 1.355, .04), (-.55, 1.445, .05), (.55, 1.445, .05), (.66, 1.355, .04), (.975, 1.325, .07), (.975, 1.218, 0)]
k = .035
m.extr('Paint', fillet(hood, 0, 6), -2.17, -.875, (0, k*.875, 0), X, Y, (0, k, 1), bevel=.045, seg=5)
m.box('Dark', (0, 1.17, -1.45), (1.74, .10, 1.25), .01)
m.extr('Trim', rect(-.94, -.856, .94, -.70, .03), 1.375, 1.434, (0, 0, 0), X, Z, Y, bevel=.015)            # Scheibenwurzel
for s in (-1, 1):
    m.extr('Trim', rect(-.17, -.055, .17, .055, .03), 0, .022, (s*.30, 1.424, -1.16), (1, 0, 0), norm((0, k, 1)), norm((0, 1, -k)), bevel=.008)
    for i in range(4): m.box('Dark', (s*.30-.105+.07*i, 1.449, -1.16), (.03, .012, .075), .003)
    m.box('Trim', (s*.80, 1.335, -1.95), (.05, .04, .10), .012)                                              # Haubenhalter
    m.tube('Steel', [(s*.80, 1.375, -1.99), (s*.80, 1.375, -1.90)], .012, 8)

# ---------------------------------------------------------------- Gesicht: durchgehendes Band, Squircle-Lampen, Sechseck
F = dict(O=(0, 0, 0), U=X, V=Y, W=(0, 0, -1))
band = rect(-.90, .90, .90, 1.225, .10, 7)
m.extr('Paint', fillet([(-.975, .74, .06), (.975, .74, .06), (.975, 1.295, .07), (-.975, 1.295, .07)], 0, 6), 2.10, 2.215, holes=[band], bevel=.035, seg=4, **F)
m.extr('Dark', rect(-.93, .87, .93, 1.25, .1), 2.08, 2.125, bevel=.004, **F)
m.extr('Trim', rect(-.905, .895, .905, 1.23, .10, 7), 2.11, 2.195, holes=[rect(-.875, .925, .875, 1.20, .085, 7)], bevel=.012, **F)
for y in (1.005, 1.12): m.extr('Cream', rect(-.46, y-.021, .46, y+.021, .018), 2.112, 2.19, bevel=.014, **F)
m.extr('Trim', circle(0, 0, .128, 6), 2.12, 2.205, (0, 1.0625, 0), X, Y, (0, 0, -1), bevel=.016)
for k in range(6):   # eigene Schneeflocke, keine reale Marke
    t = math.pi/6+math.pi/3*k; D = (math.cos(t), math.sin(t), 0); T = (-math.sin(t), math.cos(t), 0)
    m.extr('Accent', [(0, -.009), (.088, -.009), (.088, .009), (0, .009)], 2.19, 2.218, (0, 1.0625, 0), D, T, (0, 0, -1), bevel=.005, seg=2)
    for q in (-1, 1):
        E1 = norm(add(D, mul(T, q))); E2 = norm(add(mul(T, 1), mul(D, -q)))
        m.extr('Accent', [(0, -.007), (.034, -.007), (.034, .007), (0, .007)], 2.19, 2.216, add((0, 1.0625, 0), mul(D, .052)), E1, E2, (0, 0, -1), bevel=.004, seg=2)
for s in (-1, 1):
    c = s*.665
    m.extr('Trim', rect(c-.142, .92, c+.142, 1.204, .085, 8), 2.11, 2.235, holes=[rect(c-.108, .954, c+.108, 1.170, .062, 8)], bevel=.016, seg=4, **F)
    m.extr('Lamp', rect(c-.112, .950, c+.112, 1.174, .064, 8), 2.11, 2.205, bevel=.035, seg=4, **F)
    m.extr('Cream', rect(c-.112, 1.050, c+.112, 1.074, .008), 2.19, 2.214, bevel=.008, **F)
    m.extr('Amber', rect(s*.848-.022, .97, s*.848+.022, 1.155, .02), 2.11, 2.20, bevel=.014, **F)

# ---------------------------------------------------------------- Stossfaenger
def bumper(z, d, y0, y1, w, back):
    p = [(-w, z+d*.55, .05), (-w+.16, z, .07), (w-.16, z, .07), (w, z+d*.55, .05), (w, z+d*1.75, .03), (w-.12, z+d*1.75, .03), (w-.14, z+d, .03), (-w+.14, z+d, .03), (-w+.12, z+d*1.75, .03), (-w, z+d*1.75, .03)]
    m.extr('Trim', fillet(p, 0, 5), y0, y1, (0, 0, 0), X, (0, 0, back), Y, bevel=.035, seg=4)
bumper(-2.47, .25, .56, .80, 1.06, 1); bumper(-2.40, .22, .56, .78, 1.06, -1)
m.extr('Steel', rect(-.42, 0, .42, .34, .06), 0, .03, (0, .43, -2.32), X, norm((0, .75, -.45)), norm((0, .45, .75)), bevel=.01)
m.box('Dark', (0, .70, -2.475), (.50, .13, .03), .012); m.tube('Steel', [(-.17, .70, -2.49), (.17, .70, -2.49)], .042, 16)
for s in (-1, 1):
    m.tube('Accent', [(s*.42, .62, -2.46), (s*.42, .62, -2.545), (s*.42, .74, -2.545), (s*.42, .74, -2.46)], .018, 10, .05)
    m.disc('Cream', (s*.68, .69, -2.44), (0, 0, -1), .075, .05, .015); m.disc('Lamp', (s*.68, .69, -2.45), (0, 0, -1), .056, .05, .015)
    m.tube('Accent', [(s*.55, .62, 2.38), (s*.55, .62, 2.46), (s*.55, .73, 2.46), (s*.55, .73, 2.38)], .018, 10, .05)
    m.box('Tail', (s*.86, .68, 2.355), (.14, .055, .04), .015)
m.box('Dark', (0, .59, 2.40), (.14, .09, .12), .02)

# ---------------------------------------------------------------- Kabine
def cab(mat, poly, holes, s, a=.905, b=.955, **k): m.extr(mat, poly, a, b, (s*TH*YB, 0, 0), Z, (-s*TH, 1, 0), (s, 0, 0), holes, **k)
def ws(y): return -.83+.30*(y-YB)      # Frontscheibe z(y)
top = YR+.04
for s in (-1, 1):
    fd = [(ws(YB)+.02, YB+.004, .01), (.27-G, YB+.004, .01), (.27-G, top, .01), (ws(top)+.02, top, .01)]
    fw = fillet([(ws(1.50)+.13, 1.50), (.19, 1.50), (.19, 2.20), (ws(2.20)+.13, 2.20)], .07, 6)
    rd = [(.27+G, YB+.004, .01), (1.10-G, YB+.004, .01), (1.10-G, top, .01), (.27+G, top, .01)]; rw = rect(.36, 1.50, 1.02, 2.20, .07, 6)
    qu = [(1.10+G, YB+.004, .01), (2.13, YB+.004, .03), (2.06, top, .03), (1.10+G, top, .01)]; qw = fillet([(1.23, 1.56), (1.95, 1.56), (1.91, 2.16), (1.23, 2.16)], .12, 7)
    for p, h, mt in ((fd, fw, 'Paint'), (rd, rw, 'Paint'), (qu, qw, 'Paint')):
        cab(mt, fillet(p), [h], s, bevel=.014)
        g = sum(q[0] for q in h)/len(h), sum(q[1] for q in h)/len(h)
        big = [(g[0]+(q[0]-g[0])*1.03, g[1]+(q[1]-g[1])*1.03) for q in h]; sm = [(g[0]+(q[0]-g[0])*.94, g[1]+(q[1]-g[1])*.94) for q in h]
        cab('Trim', big, [sm], s, .912, .944, bevel=.006, seg=2); cab('Glass', [(g[0]+(q[0]-g[0])*.985, g[1]+(q[1]-g[1])*.985) for q in h], [], s, .926, .932, bevel=0)
    for z in (.27, 1.10): cab('Dark', rect(z-.05, YB, z+.05, top), [], s, .895, .915, bevel=.002)
    cab('Trim', rect(ws(YB)+.03, YB-.018, 2.12, YB+.022, .01), [], s, .908, .966, bevel=.01)                     # Fensterschacht
def front(mat, poly, a, b, holes=(), **k): m.extr(mat, poly, a, b, (0, YB, ws(YB)), X, (0, 1, .30), (0, 0, -1), holes, **k)
H = top-YB
def trap(y0, y1, i, r): return fillet([(-(.955-TH*y0)+i, y0), ((.955-TH*y0)-i, y0), ((.955-TH*y1)-i, y1), (-(.955-TH*y1)+i, y1)], r, 6)
front('Paint', trap(0, H, 0, .03), -.03, .035, [trap(.085, .775, .085, .07)], bevel=.016)
front('Trim', trap(.075, .785, .075, .075), -.02, .02, [trap(.11, .75, .11, .06)], bevel=.006); front('Glass', trap(.0925, .7675, .0925, .068), 0, .006, bevel=0)
for x in (-.52, .22): m.tube('Dark', [(x, YB+.02, ws(YB)-.05), (x+.05, YB+.10, ws(YB+.1)-.045), (x+.40, YB+.17, ws(YB+.17)-.04)], .011, 8, .03); m.disc('Dark', (x, YB-.0, ws(YB)-.05), Y, .025, .035)
def back(mat, poly, a, b, holes=(), **k): m.extr(mat, poly, a, b, (0, YB, 2.10), X, (0, 1, -.08), Z, holes, **k)
back('Paint', trap(.004, H, 0, .03), -.02, .045, [trap(.14, .73, .16, .09)], bevel=.016)
back('Trim', trap(.13, .74, .15, .09), -.01, .035, [trap(.165, .705, .185, .07)], bevel=.006); back('Glass', trap(.1475, .7225, .1675, .08), .008, .014, bevel=0)
# Heck unten: Rahmen und Klappe mit Fuge
m.extr('Dark', rect(-.93, .74, .93, 1.41), 2.06, 2.11, bevel=.004)
gate = rect(-.70, .80, .70, YB-.062, .06, 6); hole = rect(-.712, .788, .712, YB-.05, .066, 6)
m.extr('Paint', rect(-.975, .72, .975, YB, .05, 6), 2.09, 2.175, holes=[hole], bevel=.018); m.extr('Paint', gate, 2.09, 2.18, bevel=.016)
for s in (-1, 1):
    m.extr('Trim', rect(s*.845-.075, .93, s*.845+.075, 1.33, .045, 6), 2.16, 2.20, bevel=.012)
    m.extr('Tail', rect(s*.845-.05, 1.10, s*.845+.05, 1.305, .03, 6), 2.18, 2.222, bevel=.016); m.extr('Amber', rect(s*.845-.05, .955, s*.845+.05, 1.075, .03, 6), 2.18, 2.222, bevel=.016)
m.box('Trim', (.60, 1.24, 2.195), (.13, .05, .035), .014)
for y in (.95, 1.27): m.box('Trim', (-.70, y, 2.185), (.13, .06, .035), .014)
# Ersatzrad, leicht versetzt
m.box('Dark', (-.08, 1.34, 2.21), (.30, .16, .08), .02); m.tube('Steel', [(-.08, 1.34, 2.22), (-.08, 1.34, 2.335)], .075, 18); put_wheel((-.08, 1.34, 2.385), Z)

# ---------------------------------------------------------------- Dach
roof = rect(-.895, ws(top)-.10, .895, 2.15, .13, 8)
m.extr('Cream', roof, YR-.005, YR+.115, (0, 0, 0), X, Z, Y, bevel=.055, seg=5)
m.extr('Trim', rect(-.875, ws(top)-.07, .875, 2.12, .11, 8), YR-.022, YR+.01, (0, 0, 0), X, Z, Y, bevel=.008)
for x in (-.45, -.15, .15, .45): m.extr('Cream', rect(x-.04, -.42, x+.04, 1.95, .035), YR+.10, YR+.128, (0, 0, 0), X, Z, Y, bevel=.012)
# Dachtraeger
yb, yt = YR+.185, YR+.30; z0, z1 = -.28, 1.86; w = .77
for y, r in ((yb, .02), (yt, .024)): m.tube('Trim', [(-w, y, z0), (w, y, z0), (w, y, z1), (-w, y, z1)], r, 12, .14, True)
for s in (-1, 1):
    for z in (-.02, .58, 1.18, 1.62): m.tube('Trim', [(s*w, YR+.10, z), (s*w, yt, z)], .018, 10); m.box('Trim', (s*w, YR+.115, z), (.09, .03, .12), .012)
for i in range(8): m.box('Trim', (0, yb, z0+.17+i*.258), (2*w, .022, .07), .009)
m.box('Trim', (0, yt+.005, z0-.045), (1.16, .05, .05), .02)
for x in (-.45, -.15, .15, .45):
    m.lathe('Trim', [(0, .09), (.05, .085), (.085, .03), (.09, -.03), (.078, -.035)], (x, yt+.05, z0-.06), Z, 24, 50); m.disc('Lamp', (x, yt+.05, z0-.075), (0, 0, -1), .078, .025, .012)
# Ladung
m.box('Wood', (-.36, yb+.17, .46), (.56, .30, .50), .02)
for y in (yb+.075, yb+.27): m.box('Trim', (-.36, y, .46), (.575, .035, .515), .01)
for s in (-1, 1): m.box('Steel', (-.36+s*.14, yb+.19, .20), (.05, .08, .02), .008)
m.tube('Canvas', [(.36, yb+.135, .16), (.36, yb+.135, 1.02)], .125, 20)
for z in (.32, .86): m.lathe('Accent', [(.12, -.022), (.131, -.02), (.131, .02), (.12, .022)], (.36, yb+.135, z), Z, 24, 50)
for x in (-.50, -.27):
    m.box('Accent', (x, yb+.175, 1.38), (.17, .32, .42), .035); m.tube('Trim', [(x, yb+.33, 1.27), (x, yb+.385, 1.27), (x, yb+.385, 1.43), (x, yb+.33, 1.43)], .014, 8, .03)
    m.disc('Trim', (x, yb+.33, 1.53), Y, .03, .04)

# ---------------------------------------------------------------- Anbauteile
for s in (-1, 1):   # Spiegel
    m.tube('Trim', [(s*.93, 1.49, -.62), (s*1.05, 1.52, -.66), (s*1.10, 1.60, -.66)], .02, 10, .05)
    m.box('Trim', (s*1.12, 1.665, -.665), (.17, .24, .09), .035, .05, seg=4); m.box('Steel', (s*1.12, 1.665, -.617), (.13, .20, .012), .005, .035)
sx = 1.0
m.box('Trim', (.985, 1.27, -1.18), (.05, .14, .24), .02)
m.tube('Trim', [(sx, 1.27, -1.18), (sx+.03, 1.36, -1.02), (sx+.01, 1.45, -.88), (.94, 2.16, -.665), (.925, 2.42, -.63)], .042, 16, .10)   # Schnorchel
m.lathe('Trim', [(0, -.02), (.05, -.02), (.07, 0), (.07, .09), (.05, .115), (0, .12)], (.925, 2.42, -.63), Y, 20, 50)
m.tube('Steel', [(-.90, 1.33, -1.02), (-.92, 2.75, -.96)], .008, 6); m.disc('Trim', (-.90, 1.325, -1.02), Y, .025, .05)                   # Antenne
m.extr('Accent', fillet([(0, 0), (.24, .07), (0, .15)], .012), -.005, .005, (-.92, 2.58, -.955), Z, Y, X, bevel=.003, seg=2)
for z in (.93, 1.13, 1.33, 1.53, 1.73, 1.93, 2.13): m.tube('Trim', [(.60, z, 2.262 if z < 1.5 else 2.262-.08*(z-1.42)), (.84, z, 2.262 if z < 1.5 else 2.262-.08*(z-1.42))], .015, 8) if z > 1.4 else None
for x in (.60, .84): m.tube('Trim', [(x, 1.45, 2.17), (x, 1.45, 2.265), (x, 2.16, 2.215), (x, YR+.29, 2.14), (x, yt, 1.86)], .018, 10, .07)   # Heckleiter
for s in (-1, 1): m.extr('Dark', rect(-.16, .30, .16, .62, .03), 2.03, 2.05, (s*.93, 0, 0), bevel=.006)                                    # Schmutzfaenger

# ---------------------------------------------------------------- Innenraum
m.box('Cabin', (0, .80, -.09), (1.72, .06, 1.62), .02); m.box('Cabin', (0, .80, 1.33), (.98, .06, 1.24), .02)
m.box('Cabin', (0, 1.285, 1.62), (1.6, .27, .92), .05)
m.extr('Cabin', fillet([(-.86, .80), (-.52, .98), (-.50, 1.34), (-.56, 1.47), (-.82, 1.47)], .05), -.86, .86, (0, 0, 0), Z, Y, X, bevel=.02)
m.extr('Wood', rect(-.80, 1.30, .80, 1.37, .02), .485, .53, (0, 0, 0), X, Y, (0, 0, -1), bevel=.006)
m.box('Trim', (-.34, 1.53, -.66), (.42, .19, .16), .04); m.box('Screen', (0.04, 1.42, -.525), (.20, .13, .02), .008)
for x in (-.34, .34):
    m.box('Trim', (x, .93, -.12), (.42, .22, .42), .04); m.box('Seat', (x, 1.08, -.13), (.50, .15, .52), .055, seg=4)
    m.box('Seat', (x, 1.42, .19), (.48, .66, .15), .06, V=norm((0, 1, .16)), W=norm((0, -.16, 1)), seg=4); m.box('Seat', (x, 1.86, .255), (.27, .17, .10), .04, seg=4)
    for dx in (-.07, .07): m.tube('Steel', [(x+dx, 1.70, .235), (x+dx, 1.82, .25)], .009, 6)
m.box('Seat', (0, 1.08, .82), (1.04, .15, .46), .055, seg=4); m.box('Seat', (0, 1.42, 1.10), (1.34, .60, .14), .06, V=norm((0, 1, .12)), W=norm((0, -.12, 1)), seg=4)
m.box('Trim', (0, 1.0, -.10), (.16, .32, .66), .04); m.tube('Steel', [(0, 1.15, -.25), (0, 1.32, -.29)], .012, 8); m.lathe('Accent', [(0, -.03), (.024, -.02), (.03, 0), (.024, .02), (0, .03)], (0, 1.335, -.29), Y, 14, 60)
m.tube('Dark', [(-.34, 1.44, -.62), (-.34, 1.555, -.44)], .03, 12)

for name, at in (('Seat_Driver', (-.34, 1.26, -.25)), ('Seat_Helper', (-.34, 1.26, -.25)), ('Camera', (-.34, 2.04, -.41)), ('Nozzle', (0, .66, 2.48)), ('Effect', (0, .66, 2.48)), ('NozzlePivot', (0, .66, 2.48))): m.node(name, 'Joint_Chassis', at)
for name, x in (('Joint_Gauge_Speed', -.43), ('Joint_Gauge_Load', -.25)):
    m.node(name, 'Joint_Chassis', (x, 1.545, -.578)); m.disc('Cream', (0, 0, 0), Z, .062, .008, .003); m.box('Tail', (0, .02, .014), (.008, .05, .006), .001)
m.node('Joint_Control', 'Joint_Chassis', (-.34, 1.56, -.43))
A = norm((0, .5, .78)); U = X; V = cross(A, U)
ring = [add(mul(U, .185*math.cos(2*math.pi*k/36)), mul(V, .185*math.sin(2*math.pi*k/36))) for k in range(36)]
m.tube('Trim', ring, .018, 10, 0, True); m.disc('Trim', mul(A, -.02), A, .055, .035, .01)
for t in (90, 210, 330): t = math.radians(t); m.tube('Trim', [(0, 0, 0), add(mul(U, .18*math.cos(t)), mul(V, .18*math.sin(t)))], .013, 8)
for n, x in (('ControlGrip_L', -.185), ('ControlGrip_R', .185)): m.node(n, 'Joint_Control', (x, 0, 0))

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'gelaendewagen.glb')
m.save(out, MATS); print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
if '--schweben' in sys.argv: m.schwebend((.42, .60, 0))
