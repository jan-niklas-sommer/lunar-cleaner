"""Feuerstock: Feuerstein (linke Hand) und Schlagstahl (rechte Hand). Masse in Dezimetern, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground')

# ---------------------------------------------------------------- Feuerstein: helle Rinde, dunkle Bruchflaechen
FL = [((1, .05, .05), .50), ((.80, .62, -.10), .535), ((.42, .80, -.45), .60), ((.62, .10, -.80), .515), ((.75, -.50, -.45), .50), ((.72, .25, .66), .53), ((.62, -.66, .42), .54), ((.20, -.45, -.90), .60), ((.35, .72, .62), .61)]
RD = [((-1, .15, .1), .56), ((-.60, .85, .05), .62), ((-.45, -.92, .1), .54), ((-.55, .15, -.90), .61), ((-.45, -.05, .95), .57), ((-.15, .70, .80), .64), ((-.1, -.70, .75), .61), ((-.75, -.4, -.65), .60)]
TB, SD = -.62, .515; SN = (-.17/SD, math.sqrt(1-(.17/SD)**2)*math.cos(TB), math.sqrt(1-(.17/SD)**2)*math.sin(TB))   # ebene Auflage fuer die Schnalle
RD.append((SN, SD))
PL = [(norm(n), d, 1) for n, d in FL]+[(norm(n), d, 0) for n, d in RD]
def rad(u):   # weiches Minimum der Ebenen: Bruchflaechen kantig mit flacher Mulde, Rinde rundlich
    q = [max(0, dot(u, n))/d for n, d, _ in PL]; P_ = 38; r = sum(v**P_ for v in q)**(-1/P_)
    for n, d, f in PL:
        if f: c = dot(u, n); r -= .030*math.exp(-((1-c)/.045)**2) if c > .5 else 0
    return r*(1+.007*math.sin(9*u[1]+4*u[2])*math.sin(8*u[2]-3*u[0]))
def dirn(a, b): return (math.cos(b), math.sin(b)*math.cos(a), math.sin(b)*math.sin(a))
def surf(a, b): u = dirn(a, b); return mul(u, rad(u))
def snorm(a, b):
    h = .010; b = min(math.pi-.02, max(.02, b)); n = norm(cross(sub(surf(a+h, b), surf(a-h, b)), sub(surf(a, b+h), surf(a, b-h)))); return n if dot(n, dirn(a, b)) > 0 else mul(n, -1)
def field(a, b):   # > 0 Bruchflaeche, < 0 Rinde
    u = dirn(a, b); return max(dot(u, n)/d for n, d, f in PL if f)-max(dot(u, n)/d for n, d, f in PL if not f)+.018*math.sin(7*u[1]+2*u[0])*math.sin(6*u[2]+1)
def split(T, h):   # Dreieck an field = h teilen: (Teil darueber, Teil darunter)
    up, lo = [], []
    for i in range(3):
        a, b = T[i], T[(i+1) % 3]; (up if a[2] >= h else lo).append(a)
        if (a[2] >= h) != (b[2] >= h):
            t = (h-a[2])/(b[2]-a[2]); c = (add(a[0], mul(sub(b[0], a[0]), t)), norm(add(a[1], mul(sub(b[1], a[1]), t))), h); up.append(c); lo.append(c)
    fan = lambda P: [(P[0], P[i], P[i+1]) for i in range(1, len(P)-1)]
    return fan(up), fan(lo)
m.node('Joint_Stone', 'Ground', (-1.80, .22, -.43)); m.parts.append((m.cur, 'Stein', []))
A, B = 176, 88; G = [[(surf(2*math.pi*i/A, math.pi*k/B), snorm(2*math.pi*i/A, math.pi*k/B), field(2*math.pi*i/A, math.pi*k/B)) for i in range(A+1)] for k in range(B+1)]
for k in range(B):
    for i in range(A):
        for T in ((G[k][i], G[k][i+1], G[k+1][i+1]), (G[k][i], G[k+1][i+1], G[k+1][i])):
            hi, lo = split(T, .0)
            for t in lo: m.tri('Rind', [v[0] for v in t], [v[1] for v in t])
            for t in hi:
                a, b = split(t, .075)
                for q, mt in ((a, 'Flint'), (b, 'FlintLight')):
                    for w in q: m.tri(mt, [v[0] for v in w], [v[1] for v in w])
# Lederriemen mit Messingschnalle: alles liegt laengs und quer auf der Steinkontur auf
def hull(x, t):
    lo, hi = .1, 1.2
    for _ in range(26):
        c = (lo+hi)/2; q = (x, c*math.cos(t), c*math.sin(t)); l = math.sqrt(dot(q, q)); lo, hi = (c, hi) if l < rad(mul(q, 1/l)) else (lo, c)
    return (x, lo*math.cos(t), lo*math.sin(t))
def on(x, t, d, h=.045):   # Punkt mit Abstand d ueber dem Stein, Normale leicht geglaettet
    n = norm(cross(sub(hull(x+h, t), hull(x-h, t)), sub(hull(x, t+h), hull(x, t-h)))); q = hull(x, t)
    if dot(n, q) < 0: n = mul(n, -1)
    return add(q, mul(n, d))
XB = -.17
def prof(w, lo, hi, n=8):   # Querschnitt mit vielen Punkten quer, damit sich der Riemen ueber die Steinkante legt
    e = min(.018, w*.4); us = [-w+e+(2*w-2*e)*i/n for i in range(n+1)]; return [(-w, lo)]+[(u, lo) for u in us[1:-1]]+[(w, lo), (w, hi-e), (w-e*.3, hi-e*.3)]+[(u, hi) for u in us[::-1]]+[(-w+e*.3, hi-e*.3), (-w, hi-e)]
def strap(t0, t1, n, wid, lo, hi, closed=False):   # wid(k) = halbe Breite
    R = []
    for i in range(n+1):
        k = i/n; w = wid(k); R.append([on(XB+u, t0+(t1-t0)*k, v) for u, v in prof(w, lo, hi)])
    m.loft('Leather', R, 50, caps=not closed)
strap(0, 2*math.pi, 170, lambda k: .10, -.03, .040, True)
for e in (-.074, .074): m.tube('Cream', [on(XB+e, 2*math.pi*i/120, .044) for i in range(120)], .009, 6, closed=True)
RB = .515   # Lage der Schnalle, mittlerer Radius fuer Bogenlaengen
strap(TB+.0, TB+.98, 34, lambda k: .091 if k < .82 else max(.012, .091*math.sqrt(max(0, 1-((k-.82)/.18)**2))), .030, .062)   # Riemenzunge
for k in (.80,): O = on(XB, TB+k, .054); m.disc('Brass', O, norm(sub(on(XB, TB+k, .1), O)), .016, .018, .004, 14)
def fine(P, st=.012, closed=True):
    P = P+P[:1] if closed else P; return [(a[0]+(b[0]-a[0])*q/n, a[1]+(b[1]-a[1])*q/n) for a, b in zip(P, P[1:]) for n in [max(1, math.ceil(math.dist(a, b)/st))] for q in range(n)]
SO = mul(SN, SD); ST = norm(cross(SN, X)); ST = ST if dot(ST, (0, -math.sin(TB), math.cos(TB))) > 0 else mul(ST, -1); SU = cross(ST, SN); SU = SU if SU[0] > 0 else mul(SU, -1)
B_ = lambda u, v, h: add(SO, add(mul(SU, u), add(mul(ST, v), mul(SN, h))))   # Schnalle ist starr und eben
m.tube('Brass', [B_(u, v, .087) for u, v in fine(rect(-.148, -.118, .148, .128, .045, 8))], .025, 14, closed=True)
m.tube('Brass', [B_(-.148, .0, .087), B_(.148, .0, .087)], .017, 14)
m.lathe('Brass', [(.012, -.026), (.030, -.022), (.030, .022), (.012, .026)], B_(0, 0, .087), SU, 20, 40); m.tube('Brass', [B_(0, .0, .106), B_(0, .162, .124)], .014, 12)
print('Auflage: Stein unter der Schnalle weicht hoechstens', round(max(abs(dot(sub(hull(q[0], math.atan2(q[2], q[1])), SO), SN)) for q in (B_(u, v, 0) for u in (-.148, 0, .148) for v in (-.118, 0, .128)))*10, 2), 'mm von der Ebene ab')
lp = [(-.119, .0), (-.119, .055), (-.085, .078), (.085, .078), (.119, .055), (.119, .0)]
sweep(m, 'Leather', [on(XB+u, TB+.55, d, .07) for u, d in fine(fillet(lp+[(.119, -.05), (-.119, -.05)], .024, 6), .014)], sub(on(XB, TB+.61, .05), on(XB, TB+.49, .05)), .062, .024, closed=True)   # Schlaufe haelt die Zunge

# ---------------------------------------------------------------- Schlagstahl: geschmiedeter Buegel mit eingerollten Enden, Holzgriff
m.node('Joint_Strike', 'Ground'); YC = .10
def spiral(x, z, s, r0=.165, r1=.062, turns=1.05, n=44):   # vom Arm aus nach aussen einrollen
    return [(x+(r0+(r1-r0)*t)*math.sin(2*math.pi*turns*t), YC, z+s*(r0-(r0+(r1-r0)*t)*math.cos(2*math.pi*turns*t))) for t in (i/n for i in range(n+1))]
ZF, ZR, XS, RC = -.66, .46, -.375, .17
cor = lambda cx, cz, a0, a1: [(cx+RC*math.cos(a0+(a1-a0)*i/9), YC, cz+RC*math.sin(a0+(a1-a0)*i/9)) for i in range(10)]
ln = lambda a, b, n: [add(a, mul(sub(b, a), i/n)) for i in range(1, n)]
C1, C2 = cor(XS+RC, ZF+RC, -math.pi/2, -math.pi), cor(XS+RC, ZR-RC, math.pi, math.pi/2); S1, S2 = spiral(.28, ZF, -1), spiral(.28, ZR, 1)
P = S1[::-1]+ln(S1[0], C1[0], 6)+C1+ln(C1[-1], C2[0], 12)+C2+ln(C2[-1], S2[0], 6)+S2; nS = len(S1); N_ = len(P)
def mid(t): return max(0, 1-abs(t-.5)/.5)
sweep(m, 'Iron', P, Y, lambda t: .10+.09*min(1, mid(t)*1.7), lambda t: .05+.12*min(1, mid(t)*1.25)**1.3, r=.30)
m.box('Edge', (XS-.082, YC, -.10), (.045, .125, .66), .014)
for i in range(9): m.box('Iron', (XS-.103, YC, -.36+i*.065), (.016, .128, .014), .004)
m.tube('Iron', [(.20, YC, ZF-.01), (.20, YC, ZR+.01)], .045, 14)
g = [(.10, -.60), (.155, -.585), (.165, -.50), (.185, -.44), (.212, -.30), (.218, -.12), (.205, .06), (.185, .20), (.17, .27), (.165, .34), (.155, .40), (.10, .415)]
m.lathe('Wood', [(0, -.52)]+[(r, h) for r, h in g if -.5 <= h <= .3]+[(0, .30)], (.20, YC, 0), Z, 40, 50)
for a, b in ((-.61, -.46), (.24, .41)):
    m.lathe('Copper', [(0, a), (.135, a), (.165, a+.03), (.186, a+.05), (.186, b-.05), (.198, b-.035), (.198, b-.012), (.186, b), (0, b)], (.20, YC, 0), Z, 40, 40)
for z in (-.36, .15): m.lathe('Leather', [(.18, -.018), (.222, -.014), (.224, .014), (.18, .018)], (.20, YC, z), Z, 40, 60)
m.disc('Cream', (.20, YC+.19, -.10), Y, .125, .052, .012, 32); flake(m, (.20, YC, -.10), X, Z, Y, .82, .242)
# Schlaufe mit Perle am hinteren Ring
cz = ZR+.165; m.tube('Accent', [(.28, YC+.02, cz-.01), (.31, YC+.12, cz+.06), (.35, YC+.05, cz+.21), (.36, YC-.16, cz+.23), (.35, YC-.34, cz+.18)], .022, 10, .08); m.tube('Accent', [(.28, YC+.02, cz-.01), (.27, YC-.10, cz+.05), (.31, YC-.24, cz+.13), (.35, YC-.34, cz+.18)], .022, 10, .08)
O = (.35, YC-.38, cz+.18); m.lathe('Wood', [(0, -.075), (.05, -.068), (.082, -.03), (.082, .03), (.05, .068), (0, .075)], O, Y, 24, 60)
for i in range(5): a = 2*math.pi*i/5; m.tube('Accent', [add(O, (.012*math.cos(a), -.06, .012*math.sin(a))), add(O, (.028*math.cos(a), -.16, .028*math.sin(a))), add(O, (.045*math.cos(a), -.25, .045*math.sin(a)))], .014, 7, .03)

for n, p in (('Grip_R', (0, 0, 0)), ('Grip_L', (-1.80, .22, -.43)), ('Nozzle', (-1.30, .22, -.43)), ('NozzlePivot', (-1.30, .22, -.43)), ('Effect', (-1.30, .22, -.43))): m.node(n, 'Ground', p)
finish(m, D_, (0, .1, 0))
