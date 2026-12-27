"""Eigenes, markenfreies Plasma-Arbeitsschiff mit Tropfennase und Panoramakanzel. +X rechts, +Y oben, -Z vorn, Meter. Schwebt im Spiel rund 5 m ueber dem Boden."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from meshkit import *

MATS = {
 'Paint':   ('8F80B2', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Steel':   ('8D97A1', .55, .42), 'Accent': ('C8553A', .0, .5), 'Lamp': ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)),
 'Tail':    ('D92F2A', .0, .3, dict(glow=.3)), 'Seat': ('9A5B3C', .0, .8), 'Cabin': ('59606B', .0, .8), 'Wood': ('B87B4B', .0, .75), 'Tank': ('4F9A97', .0, .45),
 'Copper':  ('C27A4E', .6, .38), 'Screen': ('7FD6D0', .0, .4, dict(glow=.4)), 'Plasma': ('8FF3EA', .0, .3, dict(glow=1.0)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
m = Model(); m.node('Ground'); FWD = (0, 0, -1)
def sd(s, x=0): return dict(O=(s*x, 0, 0), U=Z, V=Y, W=(s, 0, 0))
def smooth(S, q=6):   # Catmull-Rom ueber die Stuetzquerschnitte
    out = []
    for i in range(len(S)-1):
        a, b, c, d = S[max(0, i-1)], S[i], S[i+1], S[min(len(S)-1, i+2)]; h = c[0]-b[0]
        m0 = [(c[j]-a[j])/((c[0]-a[0]) or 1)*h for j in range(len(b))]; m1 = [(d[j]-b[j])/((d[0]-b[0]) or 1)*h for j in range(len(b))]
        for t in (e/q for e in range(q)):
            out.append([(2*t**3-3*t*t+1)*b[j]+(t**3-2*t*t+t)*m0[j]+(-2*t**3+3*t*t)*c[j]+(t**3-t*t)*m1[j] for j in range(len(b))])
    return out+[list(S[-1])]
def foil(c0, c1, t, camber=.02, n=13):
    """Profilausschnitt c0..c1 (Anteil der Tiefe): Punkte (x/c, y/c)."""
    f = lambda x: 5*t*(.2969*math.sqrt(x)-.126*x-.3516*x*x+.2843*x**3-.1015*x**4)+.0025*x
    cm = lambda x: camber*(1-((x-.4)/(.4 if x < .4 else .6))**2)
    xs = [c0+(c1-c0)*(1-math.cos(math.pi*(i/n if c0 else .5*i/n if c1 < 1 else i/n)))/(2 if c0 or c1 == 1 else 1) for i in range(n+1)]
    up = [(x, cm(x)+f(x)) for x in xs]; lo = [(x, cm(x)-f(x)) for x in xs]
    if c0:   # gerundete Nase der Ruderflaeche
        q = f(c0); up[0] = (c0+.004, cm(c0)+q*.75); lo[0] = (c0+.004, cm(c0)-q*.75); up.insert(0, (c0-.004, cm(c0)+q*.3)); lo.insert(0, (c0-.004, cm(c0)-q*.3))
    return up+(lo[::-1] if c0 else lo[:0:-1])

def off(p, d):
    n = len(p); s = 1 if area(p) > 0 else -1; o = []
    for i in range(n):
        a, b, c = p[i-1], p[i], p[(i+1) % n]; u = (b[1]-a[1], a[0]-b[0]); v = (c[1]-b[1], b[0]-c[0]); lu, lv = math.hypot(*u) or 1, math.hypot(*v) or 1
        q = (u[0]/lu+v[0]/lv, u[1]/lu+v[1]/lv); f = d*s/max(.25, 1+(u[0]*v[0]+u[1]*v[1])/lu/lv); o.append((b[0]+q[0]*f, b[1]+q[1]*f))
    return o

# ---------------------------------------------------------------- Rumpf als eine durchgehende Flaeche: Tropfennase, Panoramakanzel, Laderaum
SH, ZN, ZT, YN = .07, -4.0, -9.45, 1.28
CARGO = [(-.5, 2.95, .34, 3.66, .60, .75, 1.60), (3.5, 2.95, .36, 3.60, .60, .75, 1.62), (6.5, 2.60, .60, 3.38, .55, .68, 1.72), (8.3, 2.02, .98, 3.02, .45, .52, 1.84), (8.95, 1.66, 1.18, 2.80, .40, .45, 1.90)]
SC = smooth(CARGO)
def nose(z):
    e = min(1, max(0, (ZN-z)/(ZN-ZT))); g = lambda p, q: max(0, 1-e**p)**q
    hw = 2.62*g(2.1, .56); y1 = YN+2.50*g(1.55, .72); y0 = YN-.90*g(2.3, .55); ys = YN+.30*g(1.3, 1.1); k = e**1.5
    sh = min(SH, (y1-ys)*.35, (ys-y0)*.35)
    return [hw, y0, y1, hw*(.30+.70*k), (ys-sh-y0)*(.62+.38*k), hw*(.66+.34*k), (y1-ys-sh)*(.80+.20*k), ys, sh]
def dims(z):   # hw, y0, y1, Eckradien unten x/y, oben x/y, Gurtlinie, halbe Streifenhoehe
    if z <= ZN: return nose(z)
    for a, b in zip(SC, SC[1:]):
        if z >= SC[0][0] and z <= b[0]+1e-9: t = (z-a[0])/(b[0]-a[0]); _, hw, y0, y1, rb, rt, ys = [p+(q-p)*t for p, q in zip(a, b)]; return [hw, y0, y1, rb, rb, rt, rt, ys, SH]
    a, b = nose(ZN), dims(SC[0][0]); t = (z-ZN)/(SC[0][0]-ZN); t = t*t*(3-2*t); return [p+(q-p)*t for p, q in zip(a, b)]
def at(z): d = dims(z); return [z, d[0], d[1], d[2], d[3], d[5], d[7]]
def sec(z, f, low=False):   # Punkt und 2D-Normale; f 0..1 von rechts ueber die Mitte nach links
    hw, y0, y1, bx, by, tx, ty, ys, sh = dims(z); s = 1 if f <= .5 else -1; w = 2*f if f <= .5 else 2-2*f
    rx, ry, ya, H = (bx, by, ys-sh, ys-sh-y0) if low else (tx, ty, ys+sh, y1-ys-sh)
    La, Lb, Lc = H-ry+1e-5, math.pi/2*math.sqrt((rx*rx+ry*ry)/2)+1e-5, hw-rx+1e-5; A, B = La/(La+Lb+Lc), (La+Lb)/(La+Lb+Lc)   # nach Bogenlaenge
    if w < A: x, y, n = hw, (H-ry)*w/A, (1, 0)
    elif w <= B: t = (w-A)/(B-A)*math.pi/2; x, y = hw-rx+rx*math.cos(t), H-ry+ry*math.sin(t); n = (math.cos(t)*(ry+1e-6), math.sin(t)*(rx+1e-6))
    else: x, y, n = (hw-rx)*(1-w)/(1-B), H, (0, 1)
    l = math.hypot(*n); v = -1 if low else 1; return s*x, ya+v*y, s*n[0]/l, v*n[1]/l
def sf(z, f, d=0, low=False):   # Flaechenpunkt mit Versatz d, dazu Normale
    x, y, nx, ny = sec(z, f, low); h = .004; za, zb = max(ZT+1e-4, z-h), min(8.95, max(z+h, ZT+2*h)); a, b = sec(za, f, low), sec(zb, f, low)
    n = norm((nx, ny, -(nx*(b[0]-a[0])+ny*(b[1]-a[1]))/(zb-za))); return (x+n[0]*d, y+n[1]*d, z+n[2]*d), n
def fy(z, y):   # f-Wert der rechten Seite fuer die Hoehe y ueber der Gurtlinie
    a, b = 0, .5
    for _ in range(40): c = (a+b)/2; a, b = (c, b) if sec(z, c)[1] < y else (a, c)
    return a
def on(s, z, y, d=0):
    f = fy(z, y); return sf(z, f if s > 0 else 1-f, d)
def grid(mat, R):
    m.parts.append((m.cur, mat, []))
    for a, b in zip(R, R[1:]):
        for i in range(len(a)-1): q = (a[i], a[i+1], b[i+1], b[i]); m.quad(mat, [p for p, _ in q], [n for _, n in q])
ZA, ZB, NF = -8.75, -3.80, 44; FS = [i/NF for i in range(NF+1)]
Z0 = [ZN-(ZN-ZT)*math.sin(math.pi/2*(1-.32*(i/16)**1.0)) for i in range(17)]; Z0 = [ZT]+[z for z in Z0[1:] if z < ZA-.03]+[ZA]
Z1 = [ZA+(ZB-ZA)*i/40 for i in range(41)]; Z2 = [ZB+(-.5-ZB)*i/18 for i in range(19)]; Z3 = [q[0] for q in SC]
for zz in (Z0, Z2, Z3): grid('Paint', [[sf(z, f) for f in FS] for z in zz])
for zz in (Z0, Z1, Z2, Z3):
    grid('Cream', [[sf(z, f, 0, True) for f in FS] for z in zz])
    for f in (0, 1): grid('Accent', [[sf(z, f, 0, True), sf(z, f)] for z in zz])
R9 = [sf(8.95, f)[0] for f in FS]+[sf(8.95, f, 0, True)[0] for f in FS[::-1]]
m.parts.append((m.cur, 'Cream', []))
for a, b in zip(R9, R9[1:]+R9[:1]): m.tri('Cream', ((0, 2.0, 8.95), a, b), (Z, Z, Z))
# Kanzelausschnitt: Ueberellipse auf der Flaeche, Seiten nach hinten gezogen
WZ, WL, WF = -6.42, 1.80, .385
def wpt(a, k=1):
    c, s = math.cos(a), math.sin(a); r = k*(abs(c)**2.5+abs(s)**2.5)**(-1/2.5); u, v = r*c, r*s; return WZ+WL*u+.50*v*v, .5+WF*v
bd = [(z, 0) for z in Z1[:-1]]+[(ZB, f) for f in FS[:-1]]+[(z, 1) for z in Z1[:0:-1]]+[(ZA, f) for f in FS[:0:-1]]; bd.append(bd[0])
AL = [math.atan2((f-.5)/WF, (z-WZ)/WL) for z, f in bd]
def skinring(k): return [(o[0]+(w[0]-o[0])*k, o[1]+(w[1]-o[1])*k) for o, w in ((o, wpt(a)) for o, a in zip(bd, AL))]
RK = [skinring(k/9) for k in range(10)]
grid('Paint', [[sf(z, f) for z, f in r] for r in RK])
inn = lambda q: (q[0], mul(q[1], -1))
grid('Cabin', [[inn(sf(z, f, -.075)) for z, f in r] for r in RK]); grid('Cabin', [[inn(sf(z, f, -.075)) for f in FS] for z in (ZB, -3.7, -3.6, -3.5)])
for f in (0, 1): grid('Cabin', [[inn(sf(z, f, -.075, True)), inn(sf(z, f, -.075))] for z in Z1+[-3.5]])
C_ = [2*math.pi*i/96 for i in range(97)]
grid('Glass', [[sf(*wpt(a, k), -.022) for a in C_] for k in (1, .9, .8, .7, .6, .5, .4, .3, .2, .1, .001)])
m.tube('Trim', [sf(*wpt(a), -.012)[0] for a in C_[:-1]], .068, 14, closed=True)
m.tube('Accent', [sf(*wpt(a, 1.055), -.006)[0] for a in C_[:-1]], .022, 10, closed=True)
def bow(z0, r):   # Spant quer ueber die Kanzel
    F_ = [f for f in (i/240 for i in range(241)) if abs((z0-WZ-.5*((f-.5)/WF)**2)/WL)**2.5+abs((f-.5)/WF)**2.5 < 1.0]; F_ = F_[::4]+[F_[-1]]; m.tube('Trim', [sf(z0, f, -.02)[0] for f in F_], r, 12)
bow(-5.35, .045)
# Lichtband rund um die Nase
def belt(z0, n=30):
    e0 = (ZN-z0)/(ZN-ZT); a0 = math.asin(e0); H = [ZN-(ZN-ZT)*math.sin(a0+(math.pi/2-a0)*i/n) for i in range(n+1)]
    r = [(dims(z)[0], dims(z)[7], z) for z in H]; return [r[0]]+r[1:]+[(-x, y, z) for x, y, z in r[-2::-1]]
def sweep(mat, P, hh, th, d, taper=5):
    R = []; n = len(P)
    for i, p in enumerate(P):
        T = norm(sub(P[min(n-1, i+1)], P[max(0, i-1)])); o = norm(cross(T, Y)); o = o if o[2] < 0 or o[0]*p[0] > 0 else mul(o, -1); k = min(1, (min(i, n-1-i)+.4)/taper)**.5
        c = add(p, mul(o, d)); R.append([add(c, add(mul(o, th*k*math.cos(a)), (0, hh*k*math.sin(a), 0))) for a in (2*math.pi*j/20 for j in range(20))])
    m.loft(mat, R)
sweep('Trim', belt(-7.7), .155, .075, .0); sweep('Plasma', belt(-7.85), .036, .060, .040)
def nosept(x0):   # Gurtpunkt der Nase bei x0
    a, b = ZT, ZN
    for _ in range(40): c = (a+b)/2; a, b = (c, b) if dims(c)[0] < x0 else (a, c)
    return a
for s in (-1, 1):   # Scheinwerferaugen im Lichtband
    x0 = 1.02; z = nosept(x0); h = .02; dz = (nosept(x0+h)-nosept(x0-h))/(2*h); A = norm((s*dz, 0, -1)); U = norm(cross(Y, A)); O = (s*x0, dims(z)[7], z)
    e_ = lambda a, b: [(a*math.cos(t), b*math.sin(t)) for t in (2*math.pi*i/40 for i in range(40))]
    m.extr('Trim', e_(.36, .215), -.16, .125, O, U, Y, A, bevel=.05, seg=5); m.extr('Lamp', e_(.285, .145), .0, .165, O, U, Y, A, bevel=.05, seg=5)
# Einstiegsluke, Trittstufen, Leuchtlinie
def porthole(s, z, y, r=1):
    O, A = on(s, z, y); U = norm(cross(Y, A)); V = cross(A, U)
    m.lathe('Trim', [(.22*r, -.08), (.31*r, -.08), (.31*r, .03), (.285*r, .055), (.235*r, .055), (.22*r, .03)], O, A, 32, 40); m.disc('Lamp', sub(O, mul(A, .06)), A, .226*r, .080, .008, 32)
    for b in ((.028, .44), (.44, .028)): m.box('Trim', add(O, mul(A, .027)), (b[0]*r, b[1]*r, .03), .008, U=U, V=V, W=A)
for s in (-1, 1):
    D_ = rect(-3.36, 1.76, -2.40, 3.02, .24, 7); D_ = [(a[0]+(b[0]-a[0])*k/8, a[1]+(b[1]-a[1])*k/8) for a, b in zip(D_, D_[1:]+D_[:1]) for k in range(8 if math.dist(a, b) > .3 else 1)]
    m.tube('Trim', [on(s, z, y, .002)[0] for z, y in D_], .020, 8, closed=True)
    porthole(s, -2.88, 2.55, .8); O, A = on(s, -2.88, 2.02); m.box('Trim', O, (.30, .09, .06), .02, U=norm(cross(Y, A)), V=cross(A, norm(cross(Y, A))), W=A); m.box('Steel', add(O, mul(A, .035)), (.22, .035, .04), .012, U=norm(cross(Y, A)), V=cross(A, norm(cross(Y, A))), W=A)
    for y, x in ((.30, 2.72), (-.02, 2.80)):
        for z in (-3.14, -2.62): m.tube('Trim', [(s*2.05, .60, z), (s*(x-.10), y, z)], .028, 10)
        m.box('Trim', (s*(x-.07), y, -2.88), (.26, .05, .70), .02); m.box('Dark', (s*(x-.07), y+.030, -2.88), (.17, .022, .58), .006)
    for z0, z1 in ((-7.2, -3.5), (-2.2, 7.6)): m.tube('Plasma', [on(s, z0+(z1-z0)*i/40, dims(z0+(z1-z0)*i/40)[7]+.17, .002)[0] for i in range(41)], .020, 8)
    O, A = sf(-6.6, .30 if s > 0 else .70, 0, True); m.disc('Trim', sub(O, mul(A, .06)), A, .20, .10, .025, 28); m.disc('Lamp', sub(O, mul(A, .04)), A, .15, .10, .025, 28)
# Sensorhutze hinter der Kanzel
YR = dims(-3.0)[2]
m.lathe('Cream', [(0, -.95)]+[(.30*math.sin(math.pi*t)**.7*(1-.35*t), -.95+1.9*t) for t in (i/20 for i in range(1, 20))]+[(0, .95)], (0, YR+.02, -2.75), Z, 32, 60)
m.lathe('Plasma', [(0, 0), (.075, 0), (.075, .05), (.045, .09), (0, .10)], (0, YR+.27, -3.0), Y, 20, 50)
for s in (-1, 1): m.tube('Trim', [(s*.12, YR+.10, -2.6), (s*.42, YR+.95, -1.75)], .014, 8); m.lathe('Amber', [(0, -.035), (.035, 0), (0, .035)], (s*.42, YR+.95, -1.75), Y, 12, 60)

def flake(O, U, V, W, k_, d):
    for k in range(6):
        t = math.pi/6+math.pi/3*k; D = add(mul(U, math.cos(t)), mul(V, math.sin(t))); T = add(mul(U, -math.sin(t)), mul(V, math.cos(t)))
        m.extr('Accent', [(0, -.012*k_), (.115*k_, -.012*k_), (.115*k_, .012*k_), (0, .012*k_)], d-.03, d+.014, O, D, T, W, bevel=.008, seg=2)
        for e in (-1, 1): m.extr('Accent', [(0, -.009*k_), (.045*k_, -.009*k_), (.045*k_, .009*k_), (0, .009*k_)], d-.03, d+.011, add(O, mul(D, .068*k_)), norm(add(D, mul(T, e))), norm(add(T, mul(D, -e))), W, bevel=.007, seg=2)

# ---------------------------------------------------------------- Tandemfluegel, Streben, Drehlager, Schwenktriebwerke
P1, P2 = foil(0, .72, .17), foil(.735, 1, .17); PB = 1.38
def wing(z, tip, root, tipc):
    ch = lambda x: root+(tipc-root)*max(0, abs(x)-2.5)/(tip-2.5); S = lambda x, P: [(x, PB+y*ch(x)-.02, z-.42*ch(x)+c*ch(x)) for c, y in P]
    xs = [-tip, -tip+.75, -tip/2-1, -2.5, 0, 2.5, tip/2+1, tip-.75, tip]
    m.loft(lambda k, i: 'Accent' if k in (0, 7) else 'Cream', [S(x, P1) for x in xs])
    for s in (-1, 1):
        m.loft('Paint', [S(s*x, P2) for x in (2.62, (tip+1.85)/2, tip-.80)]); m.loft('Accent', [S(s*x, P2) for x in (tip-.75, tip)])
        for x in (3.4, tip-1.3): m.box('Trim', (s*x, PB-.13, z+.33*ch(x)), (.06, .13, .42), .018)
        x0 = at(z)[1]; a, b = (s*(x0-.22), at(z)[2]+.42, z), (s*(tip-2.2), PB-.10, z); d = norm(sub(b, a)); u = norm(sub(Z, mul(d, d[2]))); v = cross(d, u)
        m.extr('Cream', [(.15*math.cos(t), .058*math.sin(t)) for t in (2*math.pi*i/28 for i in range(28))], 0, math.dist(a, b), a, u, v, d, bevel=.006); m.box('Trim', add(a, mul(d, .24)), (.40, .17, .22), .035, U=u, V=v, W=d); m.box('Trim', (b[0]-s*.10, PB-.17, z), (.48, .12, .42), .03)
        m.lathe('Trim', [(0, -.55), (.20, -.52), (.40, -.36), (.46, -.12), (.46, .16), (.42, .20), (0, .20)], (s*tip, PB, z), (s, 0, 0), 32, 40)
        m.tube('Steel', [(s*tip, PB, z), (s*(tip+.62), PB, z)], .17, 20)
        x = s*(tip-.35); m.lathe('Tail' if s < 0 else 'Screen', [(0, 0), (.07, 0), (.07, .05), (.045, .09), (0, .10)], (x, PB+.25, z-.18), Y, 18, 50); m.disc('Trim', (x, PB+.15, z-.18), Y, .10, .11, .012, 20)
EN = (('F', -1.1, 8.85, 7.55), ('R', 6.0, 9.95, 8.65))
wing(-1.1, 7.55, 2.45, 1.95); wing(6.0, 8.65, 2.45, 1.95)
for side, s in (('L', -1), ('R', 1)):
    for nm, z, x, tip in EN:
        m.node(f'Joint_Engine_{side}_{nm}', 'Ground', (s*x, PB, z))
        m.lathe('Paint', [(.62, .98), (.74, .94), (.82, .78), (.865, .40), (.86, .0), (.82, -.34), (.80, -.36)], (0, 0, 0), Y, 44, 40); m.lathe('Cream', [(.80, -.34), (.835, -.345), (.80, -.58), (.74, -.76), (.70, -.78)], (0, 0, 0), Y, 44, 40)
        m.lathe('Accent', [(.60, .93), (.60, 1.02), (.65, 1.075), (.72, 1.06), (.765, .99), (.765, .93)], (0, 0, 0), Y, 44, 60)
        m.lathe('Dark', [(0, .55), (.63, .55), (.63, .97), (.61, .97), (.61, .57), (0, .57)], (0, 0, 0), Y, 36, 40); m.lathe('Accent', [(0, .56), (.17, .56), (.155, .76), (.09, .90), (0, .95)], (0, 0, 0), Y, 26, 50)
        for i in range(9): a = 2*math.pi*i/9; m.box('Steel', (.39*math.cos(a), .70, .39*math.sin(a)), (.46, .022, .17), .006, U=(math.cos(a), 0, math.sin(a)), V=norm((.5*math.sin(a), 1, -.5*math.cos(a))), W=cross((math.cos(a), 0, math.sin(a)), norm((.5*math.sin(a), 1, -.5*math.cos(a)))))
        m.lathe('Steel', [(.0, -.72), (.70, -.72), (.72, -.80), (.66, -1.02), (.57, -1.16), (.53, -1.16), (.60, -1.0), (.60, -.94), (0, -.94)], (0, 0, 0), Y, 44, 40); m.disc('Plasma', (0, -.93, 0), (0, -1, 0), .50, .07, .02, 36)
        m.lathe('Plasma', [(.855, .10), (.885, .11), (.885, .17), (.855, .18)], (0, 0, 0), Y, 44, 40)
        for i in range(16): a = 2*math.pi*i/16; m.box('Trim', (.69*math.cos(a), -.90, .69*math.sin(a)), (.045, .22, .10), .012, U=(math.cos(a), 0, math.sin(a)), V=Y, W=cross((math.cos(a), 0, math.sin(a)), Y))
        m.lathe('Trim', [(0, .74), (.40, .74), (.40, .98), (.34, 1.02), (0, 1.02)], (0, 0, 0), (-s, 0, 0), 32, 40)
        for i in range(8): a = 2*math.pi*i/8; m.disc('Steel', (-s*1.01, .27*math.cos(a), .27*math.sin(a)), (-s, 0, 0), .032, .03, .008, 8)
        m.box('Trim', (s*.86, .0, 0), (.07, .46, .34), .025)
        for i in range(4): m.box('Dark', (s*.893, -.13+i*.09, 0), (.022, .05, .25), .006)
m.use('Ground')

# ---------------------------------------------------------------- Bullaugen, Ladeluke, Kuehlschlitze, Heck
for s in (-1, 1):
    for z in (-.95, .95, 2.05): porthole(s, z, 2.42)
    O, A = on(s, 4.2, 2.34); VB = dict(O=O, U=norm(cross(Y, A)), V=cross(A, norm(cross(Y, A))), W=A); m.extr('Trim', rect(-.85, -.36, .85, .36, .10), -.12, .050, bevel=.018, **VB)
    for i in range(6): m.extr('Dark', rect(-.74, -.285+i*.10, .74, -.23+i*.10, .02), -.02, .064, bevel=.008, **VB)
    # Lagerdeckel und Haltegriffe
    for z in (-1.95, -.35): m.tube('Trim', [(s*(at(z)[1]-.02), 1.95, z), (s*(at(z)[1]+.09), 1.97, z), (s*(at(z)[1]+.09), 1.97, z+.40), (s*(at(z)[1]-.02), 1.95, z+.40)], .022, 10, .05)
for s in (-1, 1):
    m.lathe('Trim', [(0, -.08), (.60, -.08), (.60, .02), (.565, .07), (.50, .07), (0, .07)], (s*.64, 2.0, 8.95), Z, 44, 40); m.lathe('Steel', [(.50, .04), (.535, .05), (.50, .30), (.455, .34), (.425, .33), (.455, .06), (.40, .04)], (s*.64, 2.0, 8.95), Z, 44, 40)
    m.lathe('Accent', [(.505, .20), (.532, .20), (.522, .265), (.495, .265)], (s*.64, 2.0, 8.95), Z, 44, 40); m.disc('Plasma', (s*.64, 2.0, 8.97), Z, .43, .09, .02, 40)
    for i in range(12): a = 2*math.pi*i/12; m.box('Trim', (s*.64+.525*math.cos(a), 2.0+.525*math.sin(a), 9.10), (.05, .09, .14), .012, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0), W=Z)
for s in (-1, 1): m.extr('Trim', rect(s*1.43-.10, 1.72, s*1.43+.10, 2.32, .06, 6), 8.84, 9.02, bevel=.018); m.extr('Tail', rect(s*1.43-.065, 1.95, s*1.43+.065, 2.28, .04, 6), 8.92, 9.045, bevel=.02); m.extr('Amber', rect(s*1.43-.065, 1.76, s*1.43+.065, 1.90, .04, 6), 8.92, 9.045, bevel=.02)

# ---------------------------------------------------------------- Doppelleitwerk mit Schneeflocke
S1, S2 = foil(0, .64, .10, 0), foil(.66, 1, .10, 0)
def fin(s, st, P): return [[(s*(1.35+.16*(q-3))+y*(z1-z0)*t, q, z0+c*(z1-z0)) for c, y in P] for q, z0, z1, t in st]
FV = [(2.85, 5.4, 8.3, 1), (3.6, 6.45, 8.72, 1), (4.5, 7.55, 9.22, 1), (4.9, 8.03, 9.44, .92), (5.08, 8.30, 9.52, .7), (5.16, 8.60, 9.52, .3)]
for s in (-1, 1):
    m.loft('Paint', fin(s, FV, S1)); m.loft('Accent', fin(s, FV[1:], S2)); W = norm((s, -.16, 0)); V = norm((s*.16, 1, 0))
    E = (s*(1.35+.16*1.0), 4.0, 7.62)
    for w in (1, -1): m.extr('Cream', circle(0, 0, .30, 44), 0, .135, E, Z, V, mul(W, w), bevel=.015); flake(E, Z, V, mul(W, w), 1.95, .137)
    m.lathe('Amber', [(.05, 0), (.05, .06), (.035, .10), (0, .115)], (s*(1.35+.16*2.14), 5.13, 8.95), Y, 20, 50)

# ---------------------------------------------------------------- Plasmaspeicher auf dem Ruecken, Leitungen zum Balken
TY, TR, TX, T0, T1 = 3.88, .55, .82, 1.05, 4.75
q = [(TR*math.sin(t*math.pi/20), T0+.28-.28*math.cos(t*math.pi/20)) for t in range(11)]; q2 = [(r, T0+T1-h) for r, h in reversed(q)]
m.extr('Trim', rect(-1.62, .80, 1.62, 5.0, .25, 7), 3.45, 3.70, (0, 0, 0), X, Z, Y, bevel=.05)
for s in (-1, 1):
    m.lathe('Tank', q+q2, (s*TX, TY, 0), Z, 44, 60)
    for z in (1.65, 4.15):
        m.lathe('Dark', [(TR-.005, -.055), (TR+.022, -.05), (TR+.022, .05), (TR-.005, .055)], (s*TX, TY, z), Z, 44, 50)
        m.extr('Trim', [(s*TX+x, y) for x, y in [(-.60, 3.22), (.60, 3.22)]+[((TR+.014)*math.sin(a), TY-(TR+.014)*math.cos(a)) for a in (math.radians(66-132*i/14) for i in range(15))]], z-.11, z+.11, bevel=.02)
    for z in (2.35, 2.75): m.lathe('Cream', [(TR-.005, -.065), (TR+.010, -.06), (TR+.010, .06), (TR-.005, .065)], (s*TX, TY, z), Z, 44, 50)
    m.lathe('Plasma', [(TR-.005, -.03), (TR+.016, -.026), (TR+.016, .026), (TR-.005, .03)], (s*TX, TY, 3.45), Z, 44, 50)
    m.disc('Steel', (s*TX, TY, T0+.10), FWD, .11, .17, .02, 24)
    _, hw, y0, y1, rb, rt, _y = at(.42); e = .055   # Schlauch liegt auf der Rumpfkontur auf
    top = [(s*(hw-rt+(rt+e)*math.sin(t)), y1-rt+(rt+e)*math.cos(t), .42) for t in (math.pi/2*i/10 for i in range(11))]
    bot = [(s*(hw-rb+(rb+e)*math.cos(t)), y0+rb-(rb+e)*math.sin(t), .42) for t in (math.pi/2*i/10 for i in range(11))]
    m.tube('Accent', [(s*TX, TY, T0-.02), (s*TX, TY, .74), (s*(TX+.42), y1+e, .42), (s*(hw-rt-.25), y1+e, .42)]+top+bot+[(s*2.2, y0-e, .42)], .055, 16, .25)
    m.lathe('Steel', [(0, 0), (.085, 0), (.085, .08), (0, .08)], (s*TX, TY, T0-.15), Z, 6, 20)
    for y in (2.85, 1.90, 1.10): m.lathe('Steel', [(.048, -.03), (.070, -.025), (.070, .025), (.048, .03)], (s*(hw+e), y, .42), Y, 22, 40); m.box('Trim', (s*(hw-.01), y, .42), (.10, .08, .10), .015)
m.box('Steel', (0, 3.84, 1.20), (.34, .34, .40), .05); m.disc('Accent', (0, 4.0, 1.20), Y, .11, .06, .015, 22); m.tube('Copper', [(-.45, 3.80, 1.30), (.45, 3.80, 1.30)], .035, 12)

# ---------------------------------------------------------------- Bauchschacht: Fuehrung fuer den Plasmabalken
BY = -.17
m.box('Trim', (0, .27, 0), (4.70, .36, 1.62), .06); m.box('Dark', (0, .10, 0), (4.36, .06, .86), .015)
for s in (-1, 1):
    m.box('Trim', (s*1.55, .02, 0), (.26, .30, .56), .03); m.box('Accent', (s*1.55, -.072, 0), (.30, .06, .40), .015)
    v = norm((0, -1, s*.42)); w = cross(X, v); m.extr('Paint', rect(-2.22, 0, 2.22, .52, .08), 0, .05, (0, .16, s*.72), X, v, w, bevel=.018)   # offene Schachtklappen
    for x in (-1.9, 0, 1.9): m.box('Steel', (x, .115, s*.72), (.16, .07, .10), .015)
    m.disc('Lamp', (s*2.05, .10, -.62), (0, -1, 0), .09, .05, .015, 22)
m.box('Trim', (0, -.02, 0), (.30, .26, .46), .03)

# ---------------------------------------------------------------- Innenraum
def hx(z, y): return abs(sec(z, fy(z, y))[0]) if y > dims(z)[7]+dims(z)[8] else dims(z)[0]
def deck(mat, y0, y1, za, zb, g, n=18):
    q = [za+(zb-za)*i/n for i in range(n+1)]; m.extr(mat, [(hx(z, y1)-g, z) for z in q]+[(-hx(z, y1)+g, z) for z in q[::-1]], y0, y1, (0, 0, 0), X, Z, Y, bevel=.012)
deck('Cabin', 1.46, 1.54, -8.2, -3.52, .06); deck('Cabin', 2.00, 2.12, -8.52, -6.05, .085)
m.extr('Cabin', [(x-(.03 if x > 0 else -.03 if x < 0 else 0), y-.03) for x, y, _ in (sf(-3.55, f, -.06)[0] for f in FS)]+[(-dims(-3.55)[0]+.09, 1.50), (dims(-3.55)[0]-.09, 1.50)], -3.58, -3.53, bevel=.008)
IW = 1.52
m.extr('Cabin', fillet([(-6.44, 1.52), (-6.20, 1.52), (-6.02, 2.12), (-5.98, 2.38), (-6.08, 2.445), (-6.44, 2.40)], .04), -IW, IW, (0, 0, 0), Z, Y, X, bevel=.05)
m.extr('Wood', rect(-IW+.08, 2.14, IW-.08, 2.20, .02), 5.92, 6.02, (0, 0, 0), X, Y, FWD, bevel=.008)
SX = .65
m.box('Trim', (-SX, 2.485, -6.02), (.60, .26, .15), .04); m.box('Trim', (0, 2.44, -6.03), (.26, .24, .13), .035); m.box('Screen', (.55, 2.31, -5.972), (.46, .16, .04), .010); m.box('Trim', (1.15, 2.31, -5.985), (.46, .16, .06), .016)
for i in range(6): m.disc('Steel' if i % 2 else 'Accent', (.96+i*.075, 2.31, -5.96), Z, .022, .035, .005, 12)
for x in (-SX, SX):
    m.box('Trim', (x, 1.78, -5.18), (.46, .56, .48), .035); m.box('Seat', (x, 2.13, -5.20), (.60, .17, .58), .06, seg=4); m.box('Seat', (x, 2.52, -4.86), (.58, .74, .16), .065, V=norm((0, 1, .14)), W=norm((0, -.14, 1)), seg=4); m.box('Seat', (x, 3.0, -4.785), (.32, .18, .11), .045, seg=4)
    for dx in (-.08, .08): m.tube('Steel', [(x+dx, 2.83, -4.82), (x+dx, 2.97, -4.79)], .010, 6)
m.box('Trim', (0, 1.78, -5.30), (.30, .56, .90), .045)
for x, z in ((-.06, -5.60), (.06, -5.50)): m.tube('Steel', [(x, 2.04, z), (x, 2.24, z-.03)], .013, 8); m.lathe('Accent', [(0, -.034), (.027, -.024), (.034, 0), (.027, .024), (0, .034)], (x, 2.255, z-.03), Y, 14, 60)
for s in (-1, 1): m.box('Wood', (s*1.45, 1.75, -3.95), (1.10, .44, .56), .025); m.box('Seat', (s*1.45, 2.01, -3.95), (1.06, .10, .54), .035)

for name, p in (('Seat_Driver', (-SX, 2.25, -5.20)), ('Seat_Helper', (-SX, 2.25, -5.20)), ('Camera', (-SX, 3.03, -5.36)), ('Nozzle', (0, -.60, 0)), ('Effect', (0, -.60, 0)), ('NozzlePivot', (0, -.60, 0))): m.node(name, 'Ground', p)
for name, x, y, r in (('Joint_Gauge_Speed', -.80, 2.49, .082), ('Joint_Gauge_Energy', -.50, 2.49, .082), ('Joint_Gauge_Work', -.65, 2.555, .040), ('Joint_Gauge_Height', 0, 2.445, .085)):
    m.node(name, 'Ground', (x, y, -5.932 if x else -5.950)); m.disc('Cream', (0, 0, -.022), Z, r, .018, .004); m.box('Tail', (0, r*.3, .005), (.009, r*.75, .007), .001)
m.node('Joint_Control', 'Ground', (-SX, 2.30, -5.68))
m.tube('Steel', [(0, 0, -.02), (0, 0, -.36)], .020, 12); m.box('Trim', (0, 0, 0), (.14, .08, .055), .02)
for s in (-1, 1): m.tube('Trim', [(s*.05, 0, 0), (s*.18, 0, 0), (s*.19, .14, .012)], .020, 12, .05)
for n, x in (('ControlGrip_L', -.185), ('ControlGrip_R', .185)): m.node(n, 'Joint_Control', (x, .07, .01))

# ---------------------------------------------------------------- Plasmabalken (wird im Spiel ueber scale.x ein- und ausgefahren) und elf Duesen
for side, s in (('L', -1), ('R', 1)):
    m.node('Joint_Beam_'+side, 'Ground', (0, BY, 0))
    m.box('Cream', (s*5.0, 0, 0), (9.96, .20, .24), .035); m.box('Steel', (s*5.0, .115, .06), (9.90, .08, .09), .016); m.box('Plasma', (s*4.75, .02, -.122), (9.10, .045, .030), .010)
    for i in range(10): m.box('Trim', (s*(.55+i*.98), 0, 0), (.10, .235, .310), .016)
    for i in range(3): m.box('Cream' if i % 2 else 'Accent', (s*(9.92-i*.20), 0, 0), (.20, .222, .262), .016)
for i in range(11):
    m.node(f'Joint_Nozzle_{i}', 'Ground', (((i+.5)/11-.5)*20, BY-.22, 0))
    m.box('Trim', (0, .095, 0), (.17, .07, .22), .018); m.lathe('Steel', [(0, .08), (.07, .08), (.075, .06), (.075, .0), (.06, -.02), (0, -.02)], (0, 0, 0), Y, 24, 40)
    m.lathe('Trim', [(0, -.01), (.062, -.01), (.075, -.06), (.105, -.14), (.115, -.22), (.112, -.245), (.096, -.245), (.09, -.15), (0, -.12)], (0, 0, 0), Y, 28, 50); m.lathe('Accent', [(.112, -.205), (.123, -.20), (.123, -.165), (.108, -.16)], (0, 0, 0), Y, 28, 50); m.disc('Plasma', (0, -.14, 0), (0, -1, 0), .078, .06, .015, 22)

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'raumschiff.glb')
m.save(out, MATS); print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
if '--schweben' in sys.argv: m.schwebend((0, 1.5, -5), .02)
