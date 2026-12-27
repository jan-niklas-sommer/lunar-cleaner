"""Lavawerfer als kleiner Vulkan: Schmelztiegel - Trommel mit fuenf Lavakugeln - Schlagfeder (Abzug) - Krater. Dezimeter, -Z vorn."""
import os, random, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); YB = .60; B = (0, YB, 0); D = math.radians; rnd = random.Random(7)
YT, RT, ZB, RK = .05, .55, -1.294, .255   # Trommelachse, Teilkreis, Kugelmitte, Kugelradius
def side(mat, poly, hw, **k): m.extr(mat, poly, -hw, hw, (0, 0, 0), Z, Y, mul(X, -1), **k)
def kreis(x, y, r, n=32): return [(x+r*math.cos(2*math.pi*i/n), y+r*math.sin(2*math.pi*i/n)) for i in range(n)]
def torus(mat, r, t, k, O, A, n=48): m.lathe(mat, [(r+k*math.cos(a), t+k*math.sin(a)) for a in (2*math.pi*i/12 for i in range(13))], O, A, n, 60)
def kugel(mat, O, r, n=32, k=14): m.lathe(mat, [(r*math.sin(math.pi*i/k), -r*math.cos(math.pi*i/k)) for i in range(k+1)], O, Z, n, 60)
def huelle(r1, r2, n=80):   # Umriss um Trommelkreis (unten) und Vulkanfuss (oben)
    P = []
    for i in range(n):
        a = 2*math.pi*i/n; s = math.sin(a); y, r = (YT, r1) if YT*s+r1 >= .35*s+r2 else (.35, r2); P.append((r*math.cos(a), y+r*s))
    return P

# ---------------------------------------------------------------- Rumpf: Kasten mit Federfenster, hinterer und vorderer Schild, Bruecke
FE = rect(-.60, .42, .46, .78, .09, 6)
side('Tanne', fillet([(.70, .30), (.70, .84), (.56, 1.02), (-.92, 1.02), (-.92, .17), (.56, .17)], .10, 6), .36, holes=[FE], bevel=.05, seg=4)
for s in (-1, 1): m.extr('Brass', rect(-.655, .365, .515, .835, .13, 6), .33, .392, (0, 0, 0), Z, Y, (s, 0, 0), holes=[rect(-.592, .428, .452, .772, .085, 6)], bevel=.012)
m.extr('Tanne', huelle(.90, .84), -1.0, -.88, holes=[kreis(0, YB, .10)], bevel=.045, seg=4)
m.extr('Tanne', huelle(.90, .84), -1.95, -1.66, holes=[kreis(0, YB, .30, 40)], bevel=.055, seg=4)
m.box('Tanne', (0, 1.095, -1.33), (.34, .15, .80), .030)
for z in (-1.07, -1.56):
    for x in (-.10, .10): m.lathe('Brass', [(0, 1.15), (.034, 1.15), (.034, 1.192), (.026, 1.200), (0, 1.200)], (x, 0, z), Y, 6, 20)
for i in range(9):
    a = D(-160+i*17.5)
    m.lathe('Brass', [(0, 1.93), (.034, 1.93), (.034, 1.968), (.024, 1.978), (0, 1.978)], (.815*math.cos(a), YT+.815*math.sin(a), 0), FW, 14, 30)
m.lathe('Brass', [(0, .68), (.150, .68), (.160, .692), (.160, .745), (.146, .760), (.090, .760), (.090, .72), (0, .72)], B, Z, 32, 30)
m.disc('Cream', (0, .99, .10), Y, .245, .062, .012, 48); m.lathe('Brass', [(.235, .01), (.272, .012), (.278, .024), (.278, .060), (.264, .072), (.246, .072), (.238, .060)], (0, .99, .10), Y, 48, 40); flake(m, (0, 1.052, .10), X, FW, Y, 1.5, .0)

# ---------------------------------------------------------------- Vulkankegel mit Lavarinnen, glattes Rohr innen
NS = 26; RG = [(-1.88, .80, .35), (-2.06, .80, .36), (-2.28, .700, .43), (-2.54, .585, .51), (-2.86, .505, .57), (-3.20, .460, .60), (-3.54, .432, .60), (-3.88, .420, .60), (-4.14, .430, .60), (-4.36, .475, .60), (-4.52, .490, .60), (-4.60, .430, .60), (-4.55, .350, .60), (-4.42, .285, .60), (-4.34, .272, .60)]
RINGE = []
for k, (z, r, y) in enumerate(RG):
    j = .030 if 1 <= k <= 9 else (.016 if k in (10, 11) else 0)
    RINGE.append([((r+rnd.uniform(-j, j)+(.022 if i % 4 == 1 and 0 < k < 9 else 0))*math.cos(2*math.pi*(i+.5*(k % 2)*(j > 0))/NS), y+(r+rnd.uniform(-j, j))*math.sin(2*math.pi*(i+.5*(k % 2)*(j > 0))/NS), z+(rnd.uniform(-.035, .035) if j else 0)) for i in range(NS)])
LA = {2: 6, 3: 7, 7: 3, 8: 5, 12: 6, 13: 8, 17: 4, 18: 7, 22: 5, 23: 7}   # Segment: ab welchem Ring die Rinne beginnt
m.loft(lambda k, i: 'Lava' if k >= 12 or (i in LA and k >= LA[i]) else 'Basalt', RINGE, 12, False)
m.lathe('Iron', [(.290, 4.40), (.290, 1.80)], B, FW, 48, 30)

# ---------------------------------------------------------------- Schmelztiegel rechts oben, giesst in die rechte Kammer
T = (.90, 0, ZB)
m.lathe('Iron', [(0, .76), (.16, .77), (.27, .83), (.345, .95), (.365, 1.08), (.345, 1.21), (.315, 1.28), (.335, 1.32), (.385, 1.345), (.395, 1.365), (.385, 1.385), (.335, 1.385), (.310, 1.36), (.295, 1.29), (0, 1.29)], T, Y, 48, 40)
m.disc('Lava', (T[0], 1.27, T[2]), Y, .300, .052, .006, 40)
for a, q, r in ((40, .15, .095), (165, .13, .075), (280, .16, .085)):
    m.lathe('Basalt', [(0, -.02), (r, -.02), (r*.86, .020), (0, .026)], (T[0]+q*math.cos(D(a)), 1.322, T[2]+q*math.sin(D(a))), Y, 7, 20)
torus('Brass', .368, 1.08, .024, T, Y); torus('Glow', .318, .905, .026, T, Y); torus('Glow', .268, .835, .024, T, Y)
m.tube('Accent', [(.62, .90, ZB+.10), (.50, .90, -1.10), (.50, .86, -.96)], .028, 14, .06)   # Heizleitung
m.box('Tanne', (.33, 1.10, ZB), (.44, .085, .17), .020)
m.lathe('Iron', [(0, .54), (.055, .54), (.080, .535), (.092, .55), (.092, .62), (.110, .80), (0, .80)], T, Y, 24, 40)
c18 = (RT*math.cos(D(18)), YT+RT*math.sin(D(18)), ZB); ri = norm(sub((.90, .54, ZB), c18)); m.tube('Lava', [(.90, .60, ZB), (.90, .54, ZB), add(c18, mul(ri, RK-.02))], .034, 14, .05)
for s in (-1, 1): m.tube('Steel', [(T[0]-.10, 1.20, ZB+s*.31), (T[0]-.10, 1.20, ZB+s*.45), (T[0]+.10, 1.20, ZB+s*.45), (T[0]+.10, 1.20, ZB+s*.31)], .024, 12, .04)

# ---------------------------------------------------------------- Bambusgriff rechts, Buegel
side('Iron', fillet([(-.80, .24), (-.80, .11), (-.74, .07), (.22, .07), (.28, .24)], .03, 4), .16, bevel=.02)
def bambus(P, X_, w, t, knoten):
    PD = sub(P[-1], P[0]); L = math.sqrt(dot(PD, PD)); GD = norm(PD); sweep(m, 'Bamboo', P, X_, w, t, .48, n=6)
    for q in knoten:
        for d, e, mat in ((.0, .030, 'Bamboo'), ): sweep(m, mat, [add(P[0], mul(GD, q*L+u)) for u in (-.040, -.014, .014, .040)], X_, lambda u, q=q: w(q)+(.036 if .1 < u < .9 else -.02), lambda u, q=q: t(q)+(.036 if .1 < u < .9 else -.02), .48, n=6)
    return GD
P = [(0, .12-1.09*t, .030+.215*t) for t in (i/12 for i in range(13))]
wi, th = (lambda t: .345+.02*math.sin(math.pi*t)+.03*t), (lambda t: .40+.03*math.sin(math.pi*t)+.03*t)
GD = bambus(P, X, wi, th, (.30, .58, .84))
for q in (.40, .435, .47): sweep(m, 'Leather', [add(P[0], mul(sub(P[-1], P[0]), q+u)) for u in (-.0165, -.008, .008, .0165)], X, lambda u, q=q: wi(q)+(.045 if .1 < u < .9 else -.02), lambda u, q=q: th(q)+(.045 if .1 < u < .9 else -.02), .48, n=6)
sweep(m, 'Brass', [add(P[-1], mul(GD, d)) for d in (-.03, -.015, .045, .06)], X, lambda t: .44 if .1 < t < .9 else .41, lambda t: .50 if .1 < t < .9 else .47, .44, n=6)
sweep(m, 'Brass', [(0, .10, -.64), (0, -.14, -.64), (0, -.26, -.60), (0, -.335, -.50), (0, -.355, -.38), (0, -.355, -.02)], X, .12, .036, .3)

# ---------------------------------------------------------------- Bambusgriff links am Vulkanfuss
HX, HZ = -1.40, -2.30; m.tube('Iron', [(-.55, .52, HZ), (HX, .52, HZ), (HX, .15, HZ)], .068, 20, .17); m.lathe('Brass', [(0, 0), (.150, 0), (.150, .070), (.125, .090), (0, .090)], (-.615, .52, HZ), mul(X, -1), 32, 30)
HP = [(HX, .28-.98*t, HZ) for t in (i/12 for i in range(13))]; w2, t2 = (lambda t: .31+.02*math.sin(math.pi*t)), (lambda t: .33+.02*math.sin(math.pi*t))
bambus(HP, X, w2, t2, (.05, .33, .64, .95))
for q in (.155, .19, .225): sweep(m, 'Leather', [(HX, .28-.98*(q+u), HZ) for u in (-.0165, -.008, .008, .0165)], X, lambda u, q=q: w2(q)+(.045 if .1 < u < .9 else -.02), lambda u, q=q: t2(q)+(.045 if .1 < u < .9 else -.02), .48, n=6)

# ---------------------------------------------------------------- Trommel: dreht um Z, 72 Grad je Schuss
m.node('Joint_Drum', 'Ground', (0, YT, ZB)); K5 = [(RT*math.cos(D(90+72*i)), RT*math.sin(D(90+72*i))) for i in range(5)]
m.extr('Steel', kreis(0, 0, .885, 80), .194, .254, holes=[kreis(x, y, .160) for x, y in K5], bevel=.014)      # hinten: Kugel liegt in der Bohrung
m.extr('Steel', kreis(0, 0, .885, 80), -.286, -.226, holes=[kreis(x, y, .280, 36) for x, y in K5], bevel=.008)  # vorn: Kugel passt durch
m.lathe('Iron', [(0, -.31), (.298, -.31), (.298, .27), (0, .27)], (0, 0, 0), Z, 48, 30)
m.lathe('Steel', [(0, -.40), (.09, -.40), (.09, .32), (0, .32)], (0, 0, 0), Z, 28, 30)
for i in range(5):
    a = D(126+72*i); m.tube('Brass', [(.735*math.cos(a), .735*math.sin(a), -.25), (.735*math.cos(a), .735*math.sin(a), .22)], .048, 16)
def lavakugel(O, seed):
    kugel('Lava', O, RK); q = random.Random(seed)
    N = 15; S = []   # Krustenschollen als Voronoi-Zellen, dazwischen gluehen die Risse
    for i in range(N):
        z = 1-2*(i+.5)/N; a = i*2.4+q.uniform(-.35, .35); h = math.sqrt(1-z*z); S.append(norm((h*math.cos(a)+q.uniform(-.16, .16), h*math.sin(a)+q.uniform(-.16, .16), z+q.uniform(-.12, .12))))
    for c in S:
        U_ = norm(cross(c, (.3, .2, .93))); V_ = cross(c, U_); E_ = []
        for j in range(28):
            d = add(mul(U_, math.cos(2*math.pi*j/28)), mul(V_, math.sin(2*math.pi*j/28))); w = .9
            for o in S:   # Winkel bis zur Mittellinie zum Nachbarn, minus halbe Rissbreite
                if o is c: continue
                k = sub(c, o); L = math.sqrt(dot(k, k)); x, y = dot(c, k)/L, dot(d, k)/L; g = math.sin(.050)
                if y < 0: R_ = math.hypot(x, y); w = min(w, math.asin(max(-1, min(1, x/R_)))*0+math.atan2(x, -y)-math.asin(min(1, g/R_)))
            E_.append((d, max(.02, w)))
        ring = lambda f, r: [add(O, mul(add(mul(c, math.cos(w*f)), mul(d, math.sin(w*f))), r)) for d, w in E_]
        m.loft('Basalt', [ring(1, RK-.03), ring(1, RK+.001), ring(.93, RK+.009), ring(.6, RK+.011), ring(.25, RK+.011)], 40, True)
for i in range(1, 5): lavakugel((K5[i][0], K5[i][1], 0), 3)
m.node('Joint_Ball', 'Joint_Drum', (0, RT, 0)); lavakugel((0, 0, 0), 3)   # Kugel vor dem Rohr

# ---------------------------------------------------------------- Schlagbolzen mit Knauf und Feder (gespannt)
m.node('Joint_Plunger', 'Ground', (0, YB, .10))   # Hub 0,45 nach vorn
m.tube('Steel', [(0, 0, -1.05), (0, 0, 1.18)], .058, 18); m.lathe('Accent', [(0, -.10), (.140, -.10), (.150, -.09), (.150, -.01), (.140, 0), (0, 0)], (0, 0, 0), Z, 32, 30)
m.lathe('Brass', [(0, 1.09), (.085, 1.09), (.095, 1.10), (.095, 1.135), (.08, 1.15), (0, 1.15)], (0, 0, 0), Z, 28, 30); kugel('Accent', (0, 0, 1.235), .125, 32, 14)
m.node('Joint_Spring', 'Ground', (0, YB, .465))   # in Z auf 2,25 strecken, wenn der Bolzen vorn ist
W = 5.5; m.tube('Copper', [(.112*math.cos(2*math.pi*W*i/110), .112*math.sin(2*math.pi*W*i/110), -.022-.322*i/110) for i in range(111)], .022, 8, .0)
m.node('Joint_Trigger', 'Ground', (0, .08, -.35))
side('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), .066, bevel=.014)
for n_, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.4, .3, -2.3)), ('Nozzle', (0, .6, -4.6)), ('NozzlePivot', (0, .6, -4.6)), ('Effect', (0, .6, -4.6))): m.node(n_, 'Ground', p)
finish(m, D_, (0, 1.02, -.3))
