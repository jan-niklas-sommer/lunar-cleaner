"""Eigenes, markenfreies Buschflugzeug. Achsen: +X rechts, +Y oben, -Z vorn, Meter, Ursprung am Boden."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from meshkit import *

MATS = {
 'Paint':   ('4F97B8', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Rubber':  ('2A2C33', .0, .93), 'Steel': ('8D97A1', .55, .42), 'Rim': ('F1E4CB', .0, .45), 'Accent': ('C8553A', .0, .5),
 'Lamp':    ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)), 'Tail': ('D92F2A', .0, .3, dict(glow=.3)),
 'Seat':    ('9A5B3C', .0, .8), 'Cabin': ('59606B', .0, .8), 'Wood': ('B87B4B', .0, .75), 'Bag': ('6F8F6A', .0, .85),
 'Copper':  ('C27A4E', .6, .38), 'Screen': ('7FD6D0', .0, .4, dict(glow=.4)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
m = Model()
RM, RN, MX, MZ, NZ = .37, .30, 1.24, .23, -2.44

def wheel(R, w, A=X):
    P = lambda r, h: (r*R, h*w)
    m.lathe('Rubber', [P(.50, -.62), P(.60, -.92), P(.76, -1), P(.90, -.86), P(.975, -.5), P(.985, -.2), P(.985, .2), P(.975, .5), P(.90, .86), P(.76, 1), P(.60, .92), P(.50, .62)], (0, 0, 0), A, 44, 60)
    U = norm(cross(A, Y)); V = cross(A, U)
    for i in range(22):   # flache Ballonreifen-Stollen
        t = 2*math.pi*(i+.25*(-1)**i)/22; D = add(mul(U, math.cos(t)), mul(V, math.sin(t)))
        m.box('Rubber', add(mul(D, .975*R), mul(A, .30*w*(-1)**i)), (.05*R, .17*R, .62*w), .008, U=D, V=cross(A, D), W=A, seg=1, cs=1)
    for s in (-1, 1):
        B = mul(A, s)
        m.lathe('Rim', [P(.44, .30), P(.52, .60), P(.56, .80), P(.53, .88), P(.49, .82), P(.40, .55), P(.20, .62), (0, .62*w)], (0, 0, 0), B, 36, 45)
        m.disc('Accent', mul(B, .58*w), B, .17*R, .30*w, .008, 20)
        for i in range(5):
            t = 2*math.pi*i/5; m.disc('Steel', add(mul(B, .55*w), add(mul(U, .29*R*math.cos(t)), mul(V, .29*R*math.sin(t)))), B, .042*R, .14*w, .003, 8)

m.node('Ground')
for side, s in (('L', -1), ('R', 1)): m.node('Joint_Wheel_M'+side, 'Ground', (s*MX, RM, MZ)); wheel(RM, .15)
m.node('Joint_Steer_N', 'Ground', (0, RN, NZ))
for s in (-1, 1):
    m.extr('Trim', fillet([(-.045, -.05), (.045, -.05), (.04, .37), (-.04, .37)], .035), s*.142, s*.172, (0, 0, 0), Z, Y, X, bevel=.008)
m.box('Trim', (0, .375, 0), (.36, .06, .12), .02); m.tube('Steel', [(-.185, 0, 0), (.185, 0, 0)], .022, 14); m.tube('Steel', [(0, .37, 0), (0, .62, .02)], .036, 16)
m.node('Joint_Wheel_N', 'Joint_Steer_N'); wheel(RN, .115)
m.use('Ground')

# ---------------------------------------------------------------- Rumpfquerschnitte
SH, HW, C0, C1, YS = .045, .68, -1.62, 1.05, 1.32
def ring(z, hw, y0, y1, rb, rt, ys):
    a = 7; h = [(0, y0)]+[(hw-rb+rb*math.sin(t), y0+rb-rb*math.cos(t)) for t in (math.pi/2*i/a for i in range(a+1))]
    h += [(hw, ys-SH), (hw, ys+SH)]+[(hw-rt+rt*math.cos(t), y1-rt+rt*math.sin(t)) for t in (math.pi/2*i/a for i in range(a+1))]+[(0, y1)]
    return [(x, y, z) for x, y in h]+[(-x, y, z) for x, y in h[-2:0:-1]]
N1 = 9; NH = 1+8+2+8+1
def skin(k, i):
    i = i if i < NH-1 else 2*(NH-1)-1-i
    return 'Cream' if i < N1-0 else 'Accent' if i == N1 else 'Paint'
def smooth(S, q=6):   # Catmull-Rom ueber die Stuetzquerschnitte
    out = []
    for i in range(len(S)-1):
        a, b, c, d = S[max(0, i-1)], S[i], S[i+1], S[min(len(S)-1, i+2)]; h = c[0]-b[0]
        m0 = [(c[j]-a[j])/((c[0]-a[0]) or 1)*h for j in range(len(b))]; m1 = [(d[j]-b[j])/((d[0]-b[0]) or 1)*h for j in range(len(b))]
        for t in (e/q for e in range(q)):
            out.append([(2*t**3-3*t*t+1)*b[j]+(t**3-2*t*t+t)*m0[j]+(-2*t**3+3*t*t)*c[j]+(t**3-t*t)*m1[j] for j in range(len(b))])
    return out+[list(S[-1])]
#        z     hw   y0    y1    rb   rt   Streifen
NOSE = [(-3.12, .37, 1.03, 1.71, .27, .27, 1.37), (-3.07, .43, .97, 1.77, .31, .31, 1.37), (-2.85, .52, .89, 1.84, .31, .30, 1.36), (-2.25, .62, .80, 1.93, .26, .24, 1.34), (C0, HW, .74, 1.985, .20, .17, YS)]
TAIL = [(C1, HW, .74, 2.575, .20, .10, YS), (1.55, .615, .80, 2.33, .22, .20, 1.35), (2.25, .47, .93, 2.03, .22, .21, 1.43), (3.2, .31, 1.11, 1.87, .19, .19, 1.52), (4.15, .18, 1.28, 1.81, .13, .13, 1.56), (4.62, .10, 1.39, 1.75, .08, .08, 1.575)]
m.loft(skin, [ring(*q) for q in smooth(NOSE)]); m.loft(skin, [ring(*q) for q in smooth(TAIL)])

# ---------------------------------------------------------------- Kabine: Wanne, Seiten mit echter Tuer, Dach
arc = [(HW-.20+.20*math.sin(t), .94-.20*math.cos(t)) for t in (math.pi/2*i/8 for i in range(9))]; inr = [(HW-.20+.16*math.sin(t), .94-.16*math.cos(t)) for t in (math.pi/2*i/8 for i in range(9))]
U_ = [(-x, y) for x, y in reversed(arc)]+arc+inr[::-1]+[(-x, y) for x, y in inr]
m.extr('Cream', U_, C0, C1, bevel=0)
def sd(s): return dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0))
WB, WT = (C0, 1.975), (-1.02, 2.52)
G = .007; D0, D1 = -.99, .13
def grow(p, d):
    c = sum(q[0] for q in p)/len(p), sum(q[1] for q in p)/len(p); return [(q[0]+math.copysign(d, q[0]-c[0]), q[1]+math.copysign(d, q[1]-c[1])) for q in p]
quart = fillet([(-1.45, 2.01), (-1.075, 2.01), (-1.075, 2.35)], .035); quartO = fillet([(-1.515, 1.985), (-1.05, 1.985), (-1.05, 2.405)], .05); quartI = fillet([(-1.40, 2.028), (-1.093, 2.028), (-1.093, 2.305)], .03)
wd = lambda e: rect(-.915-e, 1.81-e, .055+e, 2.42+e, .10+e, 7); wr = lambda e: rect(.265-e, 1.85-e, .925+e, 2.40+e, .10+e, 7)
WIN = [(quartO, quart, quartI), (wd(.028), wd(0), wd(-.018)), (wr(.028), wr(0), wr(-.018))]
for s in (-1, 1):
    B = sd(s); a, b = .64, HW
    for z0, z1 in ((C0, D0-G), (D0+G, D1-G), (D1+G, C1)):
        m.extr('Cream', [(z0, .942), (z1, .942), (z1, YS-SH), (z0, YS-SH)], a, b, bevel=.005, **B); m.extr('Accent', [(z0, YS-SH), (z1, YS-SH), (z1, YS+SH), (z0, YS+SH)], a, b, bevel=.005, **B)
    m.extr('Paint', [(C0, YS+SH), (D0-G, YS+SH), (D0-G, 2.52), (WT[0], 2.52), WB], a, b, holes=[quart], bevel=.005, **B)
    m.extr('Paint', rect(D0+G, YS+SH, D1-G, 2.52), a, b, holes=[wd(0)], bevel=.005, **B); m.extr('Paint', rect(D1+G, YS+SH, C1, 2.52), a, b, holes=[wr(0)], bevel=.005, **B)
    m.extr('Cabin', [(C0+.01, .90), (C1-.02, .90), (C1-.02, 2.50), (WT[0]+.03, 2.50), (C0+.01, 1.958)], .60, .628, holes=[quart, wd(0), wr(0)], bevel=.004, **B)
    for O, H, I in WIN:
        m.extr('Trim', O, .612, HW+.014, holes=[I], bevel=.009, **B); m.extr('Glass', H, .650, .660, bevel=.002, **B)
    # Tuergriff, Scharniere, Tritt, Einstiegsgriff
    m.box('Trim', (s*.690, 1.60, -.04), (.03, .07, .20), .012); m.box('Steel', (s*.712, 1.61, -.04), (.026, .03, .15), .011)
    for y in (1.12, 1.58): m.tube('Trim', [(s*.686, y-.05, D0), (s*.686, y+.05, D0)], .018, 10)
    m.tube('Trim', [(s*.67, 1.82, .185), (s*.735, 1.84, .185), (s*.735, 2.32, .185), (s*.67, 2.34, .185)], .015, 10, .04)
    m.tube('Trim', [(s*.55, .80, -.62), (s*.86, .66, -.62)], .018, 10); m.tube('Trim', [(s*.55, .80, -.40), (s*.86, .66, -.40)], .018, 10); m.box('Trim', (s*.87, .66, -.51), (.14, .03, .32), .012); m.box('Dark', (s*.87, .678, -.51), (.09, .014, .24), .004)
m.box('Paint', (0, 2.537, (C1-1.05)/2), (2*HW, .076, C1+1.05), .012)
# Frontscheibe mit Mittelsteg
L = math.hypot(WT[0]-WB[0], WT[1]-WB[1]); dv = (0, (WT[1]-WB[1])/L, (WT[0]-WB[0])/L); dn = (0, dv[2], -dv[1]); O = (0, WB[1], WB[0])
F = dict(O=O, U=X, V=dv, W=dn); half = lambda e: rect(-.61-e, .055-e, .61+e, L-.05+e, .09+e, 7)
m.extr('Paint', rect(-HW-.006, -.03, HW+.006, L+.03, .03), -.03, .014, holes=[half(0)], bevel=.008, **F)
m.extr('Trim', half(.026), -.04, .028, holes=[half(-.02)], bevel=.009, **F); m.extr('Glass', half(-.004), -.012, -.002, bevel=.002, **F)
m.extr('Trim', rect(-.018, .035, .018, L-.015), -.043, .02, bevel=.008, **F)
m.extr('Trim', rect(-.64, C0-.075, .64, C0+.02, .02), 1.96, 2.004, (0, 0, 0), X, Z, Y, bevel=.012)

# ---------------------------------------------------------------- Bug: Lufteinlaesse, Lampe, Haube, Auspuff
NF = dict(O=(0, 0, 0), U=X, V=Y, W=(0, 0, -1))
for s in (-1, 1):
    c = s*.262
    m.extr('Trim', rect(c-.092, 1.335, c+.092, 1.535, .07, 7), 3.08, 3.152, holes=[rect(c-.066, 1.361, c+.066, 1.509, .05, 7)], bevel=.010, **NF)
    m.extr('Dark', rect(c-.08, 1.347, c+.08, 1.523, .055, 7), 3.09, 3.128, bevel=.003, **NF)
    for y in (1.40, 1.435, 1.47): m.box('Steel', (c, y, -3.128), (.125, .010, .016), .003)
    # Luftschlitze und Haubenverschluesse, Ausrichtung folgt der Haut
    t = norm((s*.115, 0, 1)); n_ = norm((s*1, 0, -.115)); C = (s*.605, 1.56, -2.27)
    m.extr('Trim', rect(-.20, -.10, .20, .10, .035), -.03, .022, C, t, Y, n_, bevel=.01)
    for i in range(5): m.extr('Dark', rect(-.165+i*.07, -.072, -.120+i*.07, .072, .014), .0, .032, C, t, Y, n_, bevel=.004)
m.extr('Trim', rect(-.125, 1.035, .125, 1.185, .06, 7), 3.06, 3.165, holes=[rect(-.097, 1.063, .097, 1.157, .042, 7)], bevel=.011, **NF); m.extr('Lamp', rect(-.105, 1.055, .105, 1.165, .045, 7), 3.08, 3.142, bevel=.018, **NF)
m.tube('Steel', [(-.20, .92, -2.12), (-.20, .76, -2.10), (-.20, .69, -1.90)], .045, 16, .08); m.lathe('Dark', [(0, 0), (.034, 0), (.034, .006), (0, .006)], (-.20, .69, -1.90), norm((0, -.33, 1)), 16)
m.box('Trim', (0, 1.925, -2.27), (.20, .03, .22), .01, V=norm((0, 1, -.12)), W=norm((0, .12, 1))); m.box('Steel', (0, 1.944, -2.19), (.07, .014, .03), .004)
# Bugbein
m.lathe('Trim', [(0, 0), (.10, 0), (.085, .06), (.062, .10), (.062, .34), (0, .34)], (0, .71, NZ+.01), Y, 22, 40); m.lathe('Steel', [(.030, -.025), (.05, -.025), (.05, .03), (.030, .03)], (0, .70, NZ+.01), Y, 20)
m.tube('Trim', [(0, .76, NZ+.03), (0, .84, NZ+.42)], .026, 12)

# ---------------------------------------------------------------- Hauptfahrwerk: Federbeine
for s in (-1, 1):
    a, b = (s*.40, .80, MZ), (s*1.055, RM+.02, MZ); d = norm(sub(b, a)); le = math.dist(a, b); u = Z; v = cross(d, u)
    m.extr('Cream', rect(-.105, -.026, .105, .026, .024), 0, le, a, u, v, d, bevel=.01)
    m.box('Trim', (s*.60, .79, MZ), (.20, .10, .30), .025); m.box('Trim', (s*1.05, RM, MZ), (.05, .13, .18), .015); m.tube('Steel', [(s*1.04, RM, MZ), (s*1.18, RM, MZ)], .034, 14)
# Gepaeckwanne unter dem Rumpf
pod = [(-1.12, .20, .64, .76, .05, .05), (-1.02, .30, .56, .76, .08, .05), (-.70, .35, .52, .76, .10, .05), (.70, .35, .52, .76, .10, .05), (1.25, .26, .60, .77, .08, .05), (1.42, .16, .68, .79, .05, .05)]
def pr(z, hw, y0, y1, rb, rt): return ring(z, hw, y0, y1, rb, rt, (y0+rb+y1-rt)/2)
SH0, SH = SH, .0005; m.loft('Trim', [pr(*q) for q in smooth(pod, 5)]); SH = SH0
for s in (-1, 1):
    m.extr('Accent', rect(-.42, .625, .42, .705, .025), .335, .385, bevel=.008, **sd(s)); m.box('Steel', (s*.390, .665, 0), (.02, .03, .12), .006)

# ---------------------------------------------------------------- Tragflaeche mit getrennten Klappen und Querrudern
def foil(c0, c1, t, camber=.02, n=13):
    """Profilausschnitt c0..c1 (Anteil der Tiefe): Punkte (x/c, y/c)."""
    f = lambda x: 5*t*(.2969*math.sqrt(x)-.126*x-.3516*x*x+.2843*x**3-.1015*x**4)+.0025*x
    cm = lambda x: camber*(1-((x-.4)/(.4 if x < .4 else .6))**2)
    xs = [c0+(c1-c0)*(1-math.cos(math.pi*(i/n if c0 else .5*i/n if c1 < 1 else i/n)))/(2 if c0 or c1 == 1 else 1) for i in range(n+1)]
    up = [(x, cm(x)+f(x)) for x in xs]; lo = [(x, cm(x)-f(x)) for x in xs]
    if c0:   # gerundete Nase der Ruderflaeche
        q = f(c0); up[0] = (c0+.004, cm(c0)+q*.75); lo[0] = (c0+.004, cm(c0)-q*.75); up.insert(0, (c0-.004, cm(c0)+q*.3)); lo.insert(0, (c0-.004, cm(c0)-q*.3))
    return up+(lo[::-1] if c0 else lo[:0:-1])
ZL, CH, WY_ = -1.12, 1.66, 2.655
def sec(x, P):
    q = abs(x); k = 1-.20*max(0, (q-2.9)/2.55)**1.3; dy = .035*max(0, q-.7); f = 1; tf = 1
    if q > 5.2: e = min(1, (q-5.2)/.30); f = math.sqrt(max(0, 1-(e*.93)**2)); tf = f; k *= .62+.38*f
    z0 = ZL+(CH-CH*k)*.32
    return [(x, WY_+dy+y*CH*(tf*.8+.2 if q <= 5.2 else tf)*min(1, k+.02), z0+c*CH*k) for c, y in P]
def tipmat(x0): return lambda k, i: 'Accent' if x0(k) else 'Cream'
main = foil(0, .735, .145); flap = foil(.75, 1, .145)
XS = [-5.49, -5.46, -5.40, -5.32, -5.2, -4.86, -4.0, -2.9, -1.5, -.7, 0]; XS += [-x for x in XS[-2::-1]]
m.loft(lambda k, i: 'Accent' if abs(XS[k]+XS[k+1])/2 > 4.86 else 'Cream', [sec(x, main) for x in XS])
for s in (-1, 1):
    for x0, x1, mt in ((.72, 2.86, 'Cream'), (2.885, 4.845, 'Paint')): m.loft(mt, [sec(s*x, flap) for x in (x0, (x0+x1)/2, x1)])
    for i in range(24):   # Sicken in Klappen und Querrudern
        x = .84+i*.17
        if 2.80 < x < 2.95 or x > 4.80: continue
        a_, b_ = sec(s*x, foil(.80, 1, .145)), 0; up = a_[1:11]; m.tube('Cream' if x < 2.87 else 'Paint', [add(q, (0, .001, 0)) for q in up], .009, 6)
    tx = [4.87, 5.2, 5.32, 5.40, 5.46, 5.49]; m.loft('Accent', [sec(s*x, flap) for x in tx])
    for x in (1.0, 2.55, 3.2, 4.5): y = WY_+.035*max(0, x-.7); m.box('Trim', (s*x, y-.045, ZL+CH*(.76 if x < 2.9 else .745)), (.03, .06, .22), .01)
    # Tankdeckel, Landelicht, Positionslichter
    m.disc('Steel', (s*1.7, WY_+.175, ZL+.52), Y, .06, .03, .008, 20); m.disc('Accent', (s*1.7, WY_+.2, ZL+.52), Y, .032, .02, .006, 14)
    y = WY_+.035*4.65; m.lathe('Tail' if s < 0 else 'Screen', [(0, -.06), (.035, -.05), (.045, 0), (.035, .05), (0, .06)], (s*5.45, y+.035, ZL+.42), Z, 16, 60)
    # Strebe mit Beschlaegen und Hilfsstrebe
    a, b = (s*.66, 1.02, -.36), (s*2.95, 2.665, -.47); d = norm(sub(b, a)); u = norm(sub(Z, mul(d, d[2]))); v = cross(d, u)
    m.extr('Cream', [(.085*math.cos(t), .032*math.sin(t)) for t in (2*math.pi*i/24 for i in range(24))], 0, math.dist(a, b), a, u, v, d, bevel=.004)
    m.box('Trim', add(a, mul(d, .03)), (.21, .09, .16), .02, U=u, V=v, W=d); m.box('Trim', (s*2.90, 2.655, -.468), (.22, .07, .22), .02)
    p = add(a, mul(d, 1.72)); m.tube('Trim', [p, (p[0]+s*-.10, 2.63, p[2]+.02)], .018, 10); m.box('Trim', p, (.19, .08, .06), .015, U=u, V=v, W=d)
m.tube('Steel', [(-3.6, 2.70, -.80), (-3.6, 2.56, -.82), (-3.6, 2.56, -1.16)], .014, 10, .04)   # Staurohr
for s in (-1, 1):   # Landescheinwerfer in der Fluegelnase
    x = s*3.35; m.lathe('Trim', [(0, -.10), (.075, -.10), (.09, -.02), (.09, .05), (.075, .055), (.07, .03), (0, .03)], (x, WY_+.075, ZL+.02), (0, 0, -1), 24, 40); m.disc('Lamp', (x, WY_+.075, ZL+.01), (0, 0, -1), .068, .045, .015, 24)

# ---------------------------------------------------------------- Leitwerk
def surf(st, P, pl):   # Stationen (Lage, Nase, Hinterkante, Dickenfaktor)
    return [[pl(q, z0+c*(z1-z0), y*(z1-z0)*t) for c, y in P] for q, z0, z1, t in st]
S1 = foil(0, .60, .10, 0); S2 = foil(.62, 1, .10, 0)
def hs(q): e = max(0, (abs(q)-1.62)/.20); f = math.sqrt(max(0, 1-(min(1, e)*.95)**2)); w = .88-.12*abs(q)/1.8; return (q, 3.66+.10*abs(q)/1.8+(1-f)*.22*w, 3.66+.88+.02-(1-f)*.10, max(.08, f))
Q = [-1.81, -1.78, -1.72, -1.62, -.9, 0, .9, 1.62, 1.72, 1.78, 1.81]; pl = lambda q, z, y: (q, 1.665+y, z)
m.loft('Cream', surf([hs(q) for q in Q], S1, pl))
for s in (-1, 1): m.loft('Accent', surf([hs(s*q) for q in (.115, .9, 1.62, 1.72, 1.78, 1.81)], S2, pl))
FV = [(1.66, 3.42, 4.90, 1), (2.1, 3.72, 4.93, 1), (2.55, 4.0, 4.95, 1), (2.83, 4.17, 4.95, .95), (2.93, 4.26, 4.93, .75), (2.98, 4.36, 4.89, .35)]
pv = lambda q, z, y: (y, q, z)
m.loft('Paint', surf(FV, S1, pv)); m.loft('Accent', surf(FV, S2, pv))
m.extr('Paint', [(2.55, 1.88), (3.75, 1.70), (3.86, 2.17), (3.50, 1.96), (3.05, 1.935)], -.028, .028, (0, 0, 0), Z, Y, X, bevel=.02)
m.lathe('Trim', [(0, 0), (.04, 0), (.035, .03), (0, .03)], (0, 2.965, 4.60), Y, 18); m.lathe('Amber', [(.03, 0), (.03, .04), (.02, .065), (0, .075)], (0, 2.99, 4.60), Y, 18, 50)
m.lathe('Lamp', [(0, 0), (.03, 0), (.025, .03), (0, .045)], (0, 1.565, 4.61), Z, 16, 50)
for s in (-1, 1):   # Schneeflocke am Seitenleitwerk
    E = (0, 2.33, 4.20); m.extr('Cream', circle(0, 0, .185, 40), 0, .066, E, Z, Y, (s, 0, 0), bevel=.01)
    for k in range(6):
        t = math.pi/6+math.pi/3*k; D = (0, math.sin(t), math.cos(t)); T = (0, math.cos(t), -math.sin(t))
        m.extr('Accent', [(0, -.013), (.135, -.013), (.135, .013), (0, .013)], .05, .078, E, D, T, (s, 0, 0), bevel=.005, seg=2)
        for q in (-1, 1): m.extr('Accent', [(0, -.010), (.05, -.010), (.05, .010), (0, .010)], .05, .076, add(E, mul(D, .078)), norm(add(D, mul(T, q))), norm(add(T, mul(D, -q))), (s, 0, 0), bevel=.004, seg=2)
m.tube('Trim', [(0, 1.42, 4.35), (0, 1.27, 4.45), (0, 1.27, 4.55)], .022, 10, .05)   # Hecksporn
# Antennen
m.tube('Trim', [(0, 2.40, 1.27), (0, 2.90, 1.42)], .012, 8); m.tube('Dark', [(0, 2.89, 1.417), (0, 2.90, 4.32)], .005, 6)
m.extr('Trim', fillet([(-.10, -.05), (.10, -.05), (.10, .11), (.04, .13)], .02), -.012, .012, (0, 2.80, -.30), Z, Y, X, bevel=.008)

# ---------------------------------------------------------------- Innenraum
m.box('Cabin', (0, .915, -.29), (1.235, .05, 2.63), .01); m.box('Cabin', (0, 1.68, 1.02), (1.235, 1.64, .04), .01); m.box('Cabin', (0, 1.42, -1.59), (1.235, 1.06, .04), .01)
SX = .32
m.extr('Cabin', fillet([(-1.57, 1.42), (-1.40, 1.42), (-1.34, 1.88), (-1.40, 1.955), (-1.57, 1.955)], .035), -.612, .612, (0, 0, 0), Z, Y, X, bevel=.015)
m.extr('Wood', rect(-.56, 1.555, .56, 1.60, .015), 1.30, 1.395, (0, 0, 0), X, Y, (0, 0, -1), bevel=.006)
m.box('Trim', (-SX, 1.80, -1.345), (.42, .19, .08), .03); m.box('Screen', (.12, 1.80, -1.338), (.20, .11, .03), .008); m.box('Trim', (.40, 1.80, -1.345), (.22, .13, .04), .012)
for i in range(4): m.disc('Steel' if i % 2 else 'Accent', (.33+i*.045, 1.80, -1.326), Z, .014, .025, .004, 10)
for x in (-SX, SX):
    m.box('Trim', (x, 1.17, -.64), (.36, .50, .38), .03); m.box('Seat', (x, 1.46, -.65), (.48, .14, .50), .05, seg=4)
    m.box('Seat', (x, 1.80, -.36), (.46, .62, .13), .055, V=norm((0, 1, .14)), W=norm((0, -.14, 1)), seg=4); m.box('Seat', (x, 2.21, -.295), (.26, .15, .09), .038, seg=4)
    for dx in (-.07, .07): m.tube('Steel', [(x+dx, 2.06, -.325), (x+dx, 2.18, -.30)], .009, 6)
m.tube('Steel', [(0, 1.70, -1.36), (0, 1.70, -1.24)], .012, 8); m.disc('Accent', (0, 1.70, -1.25), Z, .03, .03, .008, 14)
m.box('Wood', (.24, 1.12, .55), (.60, .40, .56), .02); m.box('Trim', (.24, 1.12, .55), (.63, .43, .07), .01)   # Gepaeck
m.tube('Bag', [(-.36, 1.075, .22), (-.36, 1.075, .84)], .15, 20)
for z in (.38, .68): m.lathe('Dark', [(.148, -.018), (.158, -.016), (.158, .016), (.148, .018)], (-.36, 1.075, z), Z, 20, 50)

for name, at in (('Seat_Driver', (-SX, 1.55, -.65)), ('Seat_Helper', (-SX, 1.55, -.65)), ('Camera', (-SX, 2.30, -.80)), ('Nozzle', (0, 1.14, 2.2)), ('Effect', (0, 1.14, 2.2)), ('NozzlePivot', (0, 1.14, 2.2))): m.node(name, 'Ground', at)
for name, x in (('Joint_Gauge_Speed', -.10), ('Joint_Gauge_Height', .10)):
    m.node(name, 'Ground', (-SX+x, 1.80, -1.293)); m.disc('Cream', (0, 0, -.016), Z, .075, .014, .003); m.box('Tail', (0, .022, .006), (.009, .055, .006), .001)
m.node('Joint_Control', 'Ground', (-SX, 1.68, -1.12))
m.tube('Steel', [(0, 0, -.02), (0, 0, -.27)], .017, 12); m.box('Trim', (0, 0, 0), (.13, .07, .05), .018)
m.tube('Trim', [(-.05, 0, 0), (-.175, .0, .0), (-.185, .13, .012)], .018, 12, .05); m.tube('Trim', [(.05, 0, 0), (.175, .0, .0), (.185, .13, .012)], .018, 12, .05)
for n, x in (('ControlGrip_L', -.18), ('ControlGrip_R', .18)): m.node(n, 'Joint_Control', (x, .07, .01))

# ---------------------------------------------------------------- Propeller (dreht um Z)
m.node('Joint_Propeller', 'Ground', (0, 1.44, -3.16)); FWD = (0, 0, -1)
m.lathe('Steel', [(0, -.08), (.06, -.08), (.06, .0), (.168, .0), (.172, .022), (.168, .04), (0, .04)], (0, 0, 0), FWD, 36, 35)
m.lathe('Accent', [(.160, .035), (.160, .09), (.152, .16), (.130, .24), (.095, .31), (.05, .355), (0, .37)], (0, 0, 0), FWD, 36, 60)
for b in range(3):
    a = math.pi/2+2*math.pi*b/3; R_ = (math.cos(a), math.sin(a), 0); T = (-math.sin(a), math.cos(a), 0); st = [(.10, .05, .042, 62), (.19, .062, .036, 55), (.32, .092, .026, 44), (.52, .105, .019, 33), (.74, .098, .014, 25), (.80, .094, .013, 23.5), (.90, .080, .011, 21), (.96, .055, .009, 20), (.985, .02, .006, 20)]
    rg = []
    for r, w, t, g in st:
        g = math.radians(g); e1 = add(mul(T, math.cos(g)), mul(Z, math.sin(g))); e2 = cross(R_, e1)
        rg.append([add(add(mul(R_, r), (0, 0, -.105)), add(mul(e1, w*math.cos(q)), mul(e2, t*math.sin(q)))) for q in (2*math.pi*i/20 for i in range(20))])
    m.loft(lambda k, i: 'Cream' if k >= 5 else 'Trim', rg, 60)

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'buschflugzeug.glb')
m.save(out, MATS); print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
if '--schweben' in sys.argv: m.schwebend((0, .90, -.29))
