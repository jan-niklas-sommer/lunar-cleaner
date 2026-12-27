"""Feuerzeug: Reibradfeuerzeug mit Sichtfenster. Masse in Dezimetern, -Z vorn (Flamme), rechte Hand im Ursprung."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground')
A, B, R = .37, .29, .21
def sq(y, d=0, n=8): return [(x, y, z) for x, z in rect(-A+d, -B+d, A-d, B-d, max(.02, R-d), n)]

# ---------------------------------------------------------------- Lackierter Koerper mit cremefarbenem Fuss
yb, yt, e = -.62, .40, .085; Q = [math.pi/2*i/7 for i in range(8)]
low = [(yb+e*(1-math.sin(t)), e*(1-math.cos(t))) for t in Q[::-1]]; top = [(yt-e*(1-math.sin(t)), e*(1-math.cos(t))) for t in Q]
body = low+[(y, 0) for y in (-.50, -.435)]+[(y, 0) for y in (-.42, -.2, 0, .2)]+top
m.loft(lambda k, i: 'Cream' if body[k+1][0] <= -.434 else 'Paint', [sq(y, d) for y, d in body])
m.loft('Brass', [sq(y, d) for y, d in ((-.446, .02), (-.446, -.010), (-.440, -.016), (-.418, -.016), (-.412, -.010), (-.412, .02))])   # Zierring
# Boden: Fuellventil und Schraube
m.lathe('Brass', [(0, -.02), (.10, -.02), (.10, .018), (.088, .030), (.045, .030), (.045, .012), (0, .012)], (-.12, yb, 0), (0, -1, 0), 32, 40)
m.disc('Steel', (.13, yb-.0, 0), (0, -1, 0), .075, .024, .010, 28); m.box('Dark', (.13, yb-.025, 0), (.11, .012, .020), .003)

# ---------------------------------------------------------------- Rueckseite (zum Spieler): Schneeflocke und Fuellstandsfenster
BK = dict(O=(0, 0, B), U=X, V=Y, W=Z)
m.disc('Cream', (0, .185, B-.02), Z, .135, .052, .012, 40); flake(m, (0, .185, B), X, Y, Z, .90, .034)
w0, w1 = rect(-.105, -.375, .105, -.005, .105, 10), rect(-.070, -.340, .070, -.040, .070, 10)
m.extr('Brass', w0, -.03, .045, holes=[w1], bevel=.014, **BK); m.extr('Dark', rect(-.085, -.355, .085, -.025, .085, 8), -.02, .010, bevel=.002, **BK)
m.extr('Fuel', [(-.066, -.150)]+[(-.066*math.cos(t), -.270-.066*math.sin(t)) for t in (math.pi*i/14 for i in range(15))]+[(.066, -.150)], -.0, .021, bevel=.005, **BK)
m.disc('Cream', (.018, -.195, B+.019), Z, .013, .010, .003, 14); m.disc('Cream', (-.022, -.250, B+.019), Z, .009, .009, .003, 12)   # Blaeschen
m.extr('GlassClear', rect(-.072, -.342, .072, -.038, .072, 9), .029, .037, bevel=.002, **BK)
for i in range(4): m.box('Cream', (.137, -.31+i*.08, B+.002), (.034 if i % 3 else .050, .013, .018), .004)

# ---------------------------------------------------------------- Vorderseite: griffige Einlage fuer die Finger
FR = dict(O=(0, 0, -B), U=X, V=Y, W=(0, 0, -1))
m.extr('Trim', rect(-.150, -.36, .150, .27, .07, 7), -.02, .018, bevel=.012, **FR)
for i in range(7): m.box('Trim', (0, -.285+i*.080, -B-.018), (.225, .034, .034), .014, seg=4)
for s in (-1, 1):   # Seiten: vertiefte Zierlinie mit Messingnieten
    m.extr('Cream', rect(-.045, -.33, .045, .25, .045, 8), -.02, .010, O=(s*A, 0, 0), U=Z, V=Y, W=(s, 0, 0), bevel=.007)
    for y in (-.27, .19): m.disc('Brass', (s*(A+.006), y, 0), (s, 0, 0), .024, .016, .006, 18)

# ---------------------------------------------------------------- Kopf: Stahlkragen, Reibrad, Feuerstein, Gasrohr, Trichter
m.loft('Steel', [sq(y, d) for y, d in ((.36, .10), (.392, .052), (.44, .040), (.485, .040), (.505, .048), (.513, .062))])
AX, WR = (0, .765, .09), .175   # Radachse, Radius ueber den Zaehnen
PR = [(-.045, .47), (.235, .47), (.225, .60), (.185, .885), (-.005, .885), (-.045, .72)]
for s in (-1, 1): m.extr('Steel', fillet(PR, .07, 7), .125, .175, O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0), bevel=.016); m.disc('Brass', (s*.170, *AX[1:]), (s, 0, 0), .050, .026, .010, 24); m.box('Dark', (s*.194, *AX[1:]), (.020, .064, .012), .002)
# Daumentaste auf dem Gasventil
TV = norm((0, 1, -.20)); TW = norm((0, .20, 1))
m.box('Trim', (0, .565, .305), (.235, .050, .205), .020, V=TV, W=TW, seg=4); m.box('Trim', (0, .525, .215), (.20, .08, .07), .02); m.box('Accent', (0, .597, .313), (.225, .030, .175), .014, V=TV, W=TW, seg=4)
for i in range(3): z = .270+i*.045; m.box('Cream', (0, .612+(z-.313)*.20, z), (.165, .014, .016), .005, V=TV, W=TW)
# Feuerstein: drueckt unten vorn ans Rad, die Tangente dort zeigt in den Trichter
FA = math.radians(28); FD = (0, -math.cos(FA), -math.sin(FA)); FP = add(AX, mul(FD, WR+.001)); FT = (0, math.sin(FA), -math.cos(FA))
m.lathe('Dark', [(0, 0), (.022, 0), (.026, .004), (.026, .09), (0, .09)], FP, FD, 20, 40)
m.lathe('Copper', [(.026, .030), (.044, .030), (.050, .038), (.050, .060), (.042, .068), (.042, .17), (0, .17)], FP, FD, 28, 40)
m.lathe('Brass', [(0, 0), (.066, 0), (.066, .018), (.056, .028), (0, .028)], (0, .500, FP[2]+FD[2]*.12), Y, 28, 40)
# Trichter: hinten offen fuer die Funken, vorn tritt die Flamme aus
N0 = (0, .83, -.45); TA = norm((0, .055, -.25)); LT = .245; T0 = sub(N0, mul(TA, LT))
m.lathe('Copper', [(.098, .0), (.108, .008), (.108, .022), (.096, .034), (.090, .060), (.090, .150), (.098, .185), (.128, .232), (.132, .245), (.122, .250), (.112, .240), (.084, .185), (.076, .150), (.076, .060), (.086, .010), (.098, .0)], T0, TA, 44, 40)
m.lathe('Brass', [(.088, .092), (.100, .096), (.100, .124), (.088, .128)], T0, TA, 44, 40)
# Gasrohr vom Tank von unten in den Trichter, Duese innen sichtbar
GP = add(T0, mul(TA, .110)); GU = norm(cross(TA, X)); GU = GU if GU[1] > 0 else mul(GU, -1)
m.lathe('Brass', [(0, 0), (.058, 0), (.058, .022), (.046, .034), (0, .034)], (0, .500, -.185), Y, 28, 40)
m.tube('Brass', [(0, .52, -.185), (0, .585, -.185), sub(GP, mul(GU, .155)), sub(GP, mul(GU, .080))], .032, 18, .05)
m.lathe('Brass', [(.0, -.082), (.030, -.082), (.030, -.040), (.018, -.028), (.010, -.028), (0, -.032)], GP, GU, 20, 40)

m.node('Joint_Dial', 'Ground', AX)
m.lathe('Iron', [(0, -.095), (.150, -.095), (.158, -.086), (.158, .086), (.150, .095), (0, .095)], (0, 0, 0), X, 48, 40)
for i in range(26):
    a = 2*math.pi*i/26; D = (0, math.cos(a), math.sin(a)); T = (0, -math.sin(a), math.cos(a)); m.box('Edge', mul(D, .160), (.150, .030, .020), .006, U=X, V=D, W=T)
for s in (-1, 1): m.lathe('Brass', [(.10, 0), (.10, .010), (.125, .010), (.125, 0)], (s*.092, 0, 0), (s, 0, 0), 32, 40)
m.tube('Steel', [(-.14, 0, 0), (.14, 0, 0)], .035, 16)

# Freilauf: kein festes Teil darf in den Radraum ragen (Achse ausgenommen); Funkenbahn muss den Trichter treffen
def pseg(t, n=9): return [add(mul(t[0], 1-(i+j)/n), add(mul(t[1], i/n), mul(t[2], j/n))) for i in range(n+1) for j in range(n+1-i)]
frei = min((math.dist(q[1:], AX[1:])-WR, mat) for nd, mat, T in m.parts if nd == 'Ground' for t in T for q in pseg(t) if abs(q[0]) < .10)
k = dot(sub(T0, FP), TA)/dot(FT, TA); q = add(FP, mul(FT, k)); w = math.dist(q, T0)
print(f'Freiraum am Rad {frei[0]*10:.2f} mm ({frei[1]}), Funkenbahn {w*10:.2f} mm neben der Trichtermitte (Oeffnung 8.6 mm)'); assert frei[0] > 0 and w < .076

for n, p in (('Grip_R', (0, 0, 0)), ('Nozzle', (0, .83, -.45)), ('NozzlePivot', (0, .83, -.45)), ('Effect', (0, .83, -.45))): m.node(n, 'Ground', p)
finish(m, D_, (0, 0, .29))
