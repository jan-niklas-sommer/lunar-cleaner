"""Bunsenbrenner als Handgeraet. Gasweg: Kartusche - Schlauch - Ventil im Gehaeuse (Abzug) - Luftring - Brennrohr. Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); Yb = .45; B = (0, Yb, 0)   # Rohrachse; Laengen t = -z
def arc(mat, a0, a1, r0, r1, z0, z1, O=B, n=10, bevel=.004):
    P = [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)]
    m.extr(mat, P, z0, z1, O, bevel=bevel, seg=2)

# ---------------------------------------------------------------- Griff aus Holz mit Metallrahmen
P = [(0, .20-1.12*t, .035+.235*t) for t in (i/12 for i in range(13))]
sweep(m, 'Wood', P, X, lambda t: .345+.035*math.sin(math.pi*t)+.03*t, lambda t: .40+.045*math.sin(math.pi*min(1, t*1.15))+.03*t*t, .46, n=6)
GD = norm(sub(P[-1], P[0])); GF = norm(cross(X, GD)); GF = GF if GF[2] < 0 else mul(GF, -1)
sweep(m, 'Trim', [add(P[-1], mul(GD, d)) for d in (-.02, .0, .055, .075)], X, lambda t: .43-.03*t, lambda t: .48-.03*t, .44, n=6)
for s in (-1, 1):
    for t, r in ((.30, .036), (.80, .036)):
        w = .345+.035*math.sin(math.pi*t)+.03*t; m.disc('Brass', (s*(w/2-.012), .20-1.12*t, .035+.235*t), (s, 0, 0), r, .028, .008, 24)
for i in range(4): t = .36+i*.115; q = add((0, .20-1.12*t, .035+.235*t), mul(GF, (.40+.045*math.sin(math.pi*min(1, t*1.15))+.03*t*t)/2-.030)); m.box('Trim', q, (.19, .042, .095), .014, V=GD, W=GF, seg=3)
m.extr('Steel', fillet([(-.60, .10), (.26, .10), (.30, .16), (.30, .26), (-.60, .26)], .03, 4), -.198, .198, (0, 0, 0), Z, Y, mul(X, -1), bevel=.018)
m.tube('Steel', [(0, .14, -.565), (0, -.27, -.565), (0, -.27, -.05), (0, -.27, .02)], .026, 14, .11)   # Abzugsbuegel

# ---------------------------------------------------------------- Gehaeuse, hinten Schneeflocke, vorn Eisenfuss als Hitzeschild
m.lathe('Cream', [(0, -.40), (.20, -.40), (.255, -.375), (.28, -.32), (.28, .64), (0, .64)], B, FW, 56, 30)
m.lathe('Brass', [(.168, -.39), (.168, -.412), (.178, -.422), (.200, -.418), (.212, -.402), (.212, -.385)], B, FW, 56, 40)
flake(m, (0, Yb, .40), X, Y, Z, 1.10, .0)
for t in (-.20, .52): m.lathe('Brass', [(.27, t-.030), (.292, t-.026), (.292, t+.026), (.27, t+.030)], B, FW, 56, 40)
m.lathe('Iron', [(0, .62), (.31, .62), (.40, .655), (.425, .680), (.425, .715), (.405, .735), (.30, .750), (.200, .785), (.175, .84), (0, .84)], B, FW, 64, 25)
for i in range(6): a = math.pi/6+i*math.pi/3; m.disc('Brass', (.345*math.cos(a), Yb+.345*math.sin(a), -.735), FW, .024, .024, .007, 18)

# ---------------------------------------------------------------- Brennrohr mit Luftschlitzen, Kupferzone, Flammkopf
m.lathe('Brass', [(0, .83), (.160, .83), (.160, .985), (.150, .995), (.128, .995), (.128, 1.48), (0, 1.48)], B, FW, 48, 30)
m.lathe('Copper', [(0, 1.44), (.150, 1.44), (.156, 1.45), (.156, 1.49), (.148, 1.50), (.120, 1.51), (.120, 1.80), (0, 1.80)], B, FW, 48, 30)
for t in (1.645, 1.70, 1.755): m.lathe('Copper', [(.11, t-.012), (.140, t-.008), (.140, t+.008), (.11, t+.012)], B, FW, 48, 40)
m.lathe('Steel', [(0, 1.785), (.125, 1.785), (.150, 1.81), (.156, 1.83), (.156, 1.96), (.150, 1.985), (.140, 2.0), (.122, 2.0), (.114, 1.985), (.114, 1.91), (0, 1.91)], B, FW, 48, 30)
m.disc('Brass', (0, Yb, -1.905), FW, .100, .040, .006, 36)
for r, n in ((.0, 1), (.036, 6), (.072, 12)):
    for i in range(n): a = 2*math.pi*i/n; m.disc('Dark', (r*math.cos(a), Yb+r*math.sin(a), -1.935), FW, .0105, .019, .002, 10)
for i in range(4): a = math.pi/4+i*math.pi/2; arc('Dark', a-math.radians(20), a+math.radians(20), .120, .137, -1.215, -1.085, bevel=.002)   # Luftschlitze

for t in (1.058, 1.242): m.lathe('Steel', [(.12, t-.018), (.147, t-.018), (.150, t-.014), (.150, t+.014), (.147, t+.018), (.12, t+.018)], B, FW, 48, 40)   # Fuehrungen des Luftrings

# ---------------------------------------------------------------- Kartusche am Haltearm unter dem Rohr
CZ = -1.16
m.extr('Steel', fillet([(-.86, .42), (-.86, .17), (-.90, .09), (-1.33, .09), (-1.33, .165), (-1.03, .165), (-.965, .22), (-.965, .42)], .025, 4), -.125, .125, (0, 0, 0), Z, Y, mul(X, -1), bevel=.016)
m.lathe('Brass', [(0, .01), (.145, .01), (.145, .080), (.130, .100), (0, .100)], (0, 0, CZ), Y, 6, 20)
m.lathe('Yellow', [(0, -.78), (.20, -.78), (.25, -.74), (.25, -.14), (.235, -.09), (.17, -.035), (.11, -.02), (.11, .02), (0, .02)], (0, 0, CZ), Y, 56, 40)
m.lathe('Cream', [(.24, -.56), (.262, -.556), (.262, -.324), (.24, -.32)], (0, 0, CZ), Y, 56, 40)
for y in (-.595, -.285): m.lathe('Accent', [(.24, y-.014), (.260, y-.011), (.260, y+.011), (.24, y+.014)], (0, 0, CZ), Y, 56, 40)
m.lathe('Trim', [(0, -.83), (.225, -.83), (.262, -.80), (.268, -.77), (.268, -.70), (.255, -.685), (.24, -.685)], (0, 0, CZ), Y, 56, 30)
for s in (-1, 1): m.extr('Accent', [(0, .085), (-.045, .015), (-.050, -.020), (-.036, -.055), (0, -.070), (.036, -.055), (.050, -.020), (.045, .015)], .0, .272, (0, -.44, CZ), (0, 0, -s), Y, (s, 0, 0), bevel=.005)   # Flammensymbol
# Schlauch: Kartuschenanschluss links - am Eisenfuss vorbei - Ventil im Gehaeuse
def tuelle(O, A):
    m.lathe('Brass', [(0, 0), (.070, 0), (.070, .045), (.055, .058), (0, .058)], O, A, 6, 20); m.lathe('Brass', [(0, .05), (.036, .05), (.036, .10), (0, .10)], O, A, 20, 40); m.lathe('Steel', [(.03, .085), (.058, .088), (.058, .122), (.03, .125)], O, A, 28, 40)
HA, HB = (-.115, .1275, CZ), (-.270, Yb, -.16); tuelle(HA, (-1, 0, 0)); tuelle(HB, (-1, 0, 0))
c0, c1, c2, c3 = add(HA, (-.07, 0, 0)), (-.78, .06, CZ-.02), (-.78, .56, -.42), add(HB, (-.07, 0, 0))
H = [add(add(mul(c0, (1-t)**3), mul(c1, 3*t*(1-t)**2)), add(mul(c2, 3*t*t*(1-t)), mul(c3, t**3))) for t in (i/36 for i in range(37))]
m.tube('Accent', H, .046, 18)

# ---------------------------------------------------------------- Zuendung: Funkengeber auf dem Gehaeuse, Kabel, Nadel vor dem Flammkopf
m.box('Trim', (0, .765, -.34), (.17, .10, .28), .026, seg=4); m.lathe('Brass', [(0, 0), (.042, 0), (.042, .03), (.034, .04), (0, .04)], (0, .775, -.475), FW, 6, 20)
m.lathe('Trim', [(0, -.092), (.050, -.092), (.056, -.082), (.056, .082), (.050, .092), (0, .092)], (0, .775, -.69), FW, 24, 40)   # Durchfuehrung im Hitzeschild
ZY = Yb+.215; m.tube('Trim', [(0, .775, -.49), (0, .775, -1.22), (0, ZY, -1.36), (0, ZY, -1.50)], .021, 14, .09)
m.lathe('Brass', [(.110, 1.545), (.146, 1.549), (.146, 1.601), (.110, 1.605)], B, FW, 48, 40); m.box('Brass', (0, Yb+.170, -1.575), (.060, .080, .050), .010)
m.lathe('Cream', [(0, 1.44), (.034, 1.44), (.040, 1.448), (.040, 1.50), (.032, 1.508), (.040, 1.516), (.040, 1.64), (.032, 1.648), (.040, 1.656), (.040, 1.70), (.032, 1.708), (.040, 1.716), (.040, 1.76), (.024, 1.785), (0, 1.785)], (0, ZY, 0), FW, 24, 50)
NT = (0, Yb+.142, -2.036); m.tube('Edge', [(0, ZY, -1.77), (0, ZY, -2.036), NT], .010, 10, .03)

m.node('Joint_Dial', 'Ground', (0, Yb, -1.15))   # Luftring, dreht um Z; 0 Grad = offen, 45 Grad = zu
for s in (-1, 1):
    m.lathe('Brass', [(.154, .068), (.188, .068), (.200, .076), (.200, .104), (.190, .112), (.154, .112), (.154, .068)], (0, 0, 0), (0, 0, s), 48, 40)
    for i in range(24): a = 2*math.pi*i/24; m.box('Brass', (.200*math.cos(a), .200*math.sin(a), s*.090), (.018, .020, .028), .005, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0))
for i in range(4): a = i*math.pi/2; arc('Brass', a-math.radians(22), a+math.radians(22), .155, .182, -.075, .075, (0, 0, 0))
m.node('Joint_Trigger', 'Ground', (0, .10, -.33))   # Abzug, Hub 0,4 (4 mm) nach hinten
m.extr('Accent', fillet([(-.050, .05), (.050, .05), (.044, -.08), (.010, -.17), (-.040, -.255), (-.080, -.235), (-.044, -.15), (-.034, -.07)], .016, 4), -.060, .060, (0, 0, 0), Z, Y, mul(X, -1), bevel=.014)

# Freilauf des Luftrings und Platz fuer Hand und Schlauch
def pseg(t, n=8): return [add(mul(t[0], 1-(i+j)/n), add(mul(t[1], i/n), mul(t[2], j/n))) for i in range(n+1) for j in range(n+1-i)]
Q = [(q, mat) for nd, mat, T in m.parts if nd == 'Ground' for t in T for q in pseg(t)]
aussen = min(math.hypot(q[0], q[1]-Yb) for q, _ in Q if -1.262 < q[2] < -1.038 and math.hypot(q[0], q[1]-Yb) > .16)-.209
innen = .154-max(math.hypot(q[0], q[1]-Yb) for q, _ in Q if -1.262 < q[2] < -1.038 and math.hypot(q[0], q[1]-Yb) < .16)
fuss = min(math.hypot(q[0], q[1]-Yb) for q in H if -.74 < q[2] < -.62)-.046-.425
print(f'Luftring: aussen {aussen*10:.1f} mm, innen {innen*10:.1f} mm frei; Schlauch {fuss*10:.1f} mm neben dem Hitzeschild; Funkenstrecke {math.dist(NT, (0, Yb+.130, -2.0))*10-.1:.1f} mm'); assert min(aussen, innen, fuss) > 0
for n, p in (('Grip_R', (0, 0, 0)), ('Nozzle', (0, .45, -2.0)), ('NozzlePivot', (0, .45, -2.0)), ('Effect', (0, .45, -2.0))): m.node(n, 'Ground', p)
finish(m, D_, (0, Yb, .40))
