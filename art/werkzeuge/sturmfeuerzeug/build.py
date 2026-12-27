"""Sturmfeuerzeug: runde Gaskartusche, Druckzuendung mit Zuendnadel, offener Windschutzkorb. Dezimeter, -Z vorn."""
import os, sys
D_ = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(os.path.dirname(D_)))
from handkit import *
m = Model(); m.node('Ground'); FW = (0, 0, -1); RB = .325
def ringp(a, r, y): return (r*math.sin(a), y, r*math.cos(a))   # a = 0 zeigt zum Spieler (+Z)

# ---------------------------------------------------------------- Kartusche mit Gummischutz oben und unten
m.lathe('Tank', [(0, -.58), (.29, -.58), (RB, -.52), (RB, .33), (.30, .385), (.27, .40), (0, .40)], (0, 0, 0), Y, 64, 40)
for y0, y1, up in ((-.64, -.43, 0), (.20, .33, 1)):
    m.lathe('Trim', [(0, y0), (.325, y0), (.360, y0+.030), (.372, y0+.055), (.372, y1-.035), (.360, y1-.012), (.335, y1), (.30, y1)], (0, 0, 0), Y, 64, 30)
    for i in range(12): a = 2*math.pi*(i+.5)/12; m.box('Trim', ringp(a, .372, (y0+y1)/2), (.085, (y1-y0)*.52, .036), .014, U=(math.cos(a), 0, -math.sin(a)), V=Y, W=(math.sin(a), 0, math.cos(a)), seg=3)
for y in (-.395, .165): m.lathe('Cream', [(RB-.02, y-.024), (RB+.010, y-.020), (RB+.010, y+.020), (RB-.02, y+.024)], (0, 0, 0), Y, 64, 40)
m.lathe('Brass', [(0, 0), (.10, 0), (.10, .018), (.088, .030), (.045, .030), (.045, .012), (0, .012)], (0, -.64, -.06), (0, -1, 0), 32, 40)   # Fuellventil
# Fingernoppen vorn
for c in range(-2, 3):
    for r in range(5 if c % 2 == 0 else 4): a = math.pi+c*.27; y = -.315+r*.10+(0 if c % 2 == 0 else .05); m.lathe('Trim', [(0, -.02), (.034, -.02), (.034, .010), (.026, .020), (0, .023)], ringp(a, RB, y), (math.sin(a), 0, math.cos(a)), 6, 20)

# ---------------------------------------------------------------- Rueckseite: Schneeflocke und Druckanzeige
m.disc('Cream', (0, .040, .27), Z, .105, .072, .012, 40); flake(m, (0, .040, .342), X, Y, Z, .70, .0)
G = (0, -.225, .345); m.lathe('Brass', [(.0, -.09), (.135, -.09), (.140, -.080), (.140, .012), (.130, .022), (.112, .022), (.106, .012), (.106, -.012), (0, -.012)], G, Z, 44, 40)
m.disc('Cream', add(G, (0, 0, -.020)), Z, .108, .018, .003, 40)
def arcb(mat, a0, a1, r0, r1, d0, d1, n=14):
    P = [(r1*math.cos(a0+(a1-a0)*i/n), r1*math.sin(a0+(a1-a0)*i/n)) for i in range(n+1)]+[(r0*math.cos(a1-(a1-a0)*i/n), r0*math.sin(a1-(a1-a0)*i/n)) for i in range(n+1)]; m.extr(mat, P, d0, d1, G, X, Y, Z, bevel=.002)
arcb('Tank', math.radians(20), math.radians(150), .070, .092, -.006, .006); arcb('Accent', math.radians(165), math.radians(215), .070, .092, -.006, .006)
for i in range(7): a = math.radians(-35+i*41.6); m.box('Trim', add(G, (.060*math.cos(a), .060*math.sin(a), .0)), (.020, .007, .012), .002, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0), W=Z)
a = math.radians(58); m.box('Accent', add(G, (.028*math.cos(a), .028*math.sin(a), .004)), (.092, .013, .008), .003, U=(math.cos(a), math.sin(a), 0), V=(-math.sin(a), math.cos(a), 0), W=Z); m.disc('Dark', add(G, (0, 0, -.006)), Z, .018, .022, .005, 20)
m.disc('GlassClear', add(G, (0, 0, .018)), Z, .108, .007, .002, 40)

# ---------------------------------------------------------------- Kopf: Kragen, Sockel, Zuendgehaeuse
Yc = .83
m.lathe('Steel', [(0, .38), (.265, .38), (.285, .395), (.285, .46), (.268, .485), (.20, .500), (0, .500)], (0, 0, 0), Y, 56, 30)
m.extr('Steel', fillet([(-.085, .47), (.125, .47), (.105, .80), (-.065, .80)], .02, 4), -.105, .105, (0, 0, 0), Z, Y, X, bevel=.022, seg=4)
m.lathe('Steel', [(0, -.125), (.150, -.125), (.160, -.115), (.160, -.085), (.150, -.075), (.150, .075), (.160, .085), (.160, .125), (.148, .137), (.112, .137), (.104, .127), (.104, .070), (0, .070)], (0, Yc, .02), Z, 48, 30)
for z in (-.045, -.005, .035): m.lathe('Iron', [(.145, -.010), (.162, -.007), (.162, .007), (.145, .010)], (0, Yc, .02+z), Z, 48, 40)   # Kuehlrippen
# Gasleitung vom Tank ins Gehaeuse
m.tube('Copper', [(.205, .455, .02), (.205, Yc-.02, .02), (.13, Yc-.02, .02)], .030, 16, .07)
for O, A in (((.205, .478, .02), Y), ((.190, Yc-.02, .02), (-1, 0, 0))): m.lathe('Brass', [(0, 0), (.050, 0), (.050, .036), (.040, .046), (0, .046)], O, A, 6, 20)

# ---------------------------------------------------------------- Brenner, Zuendnadel, Windschutzkorb
m.lathe('Copper', [(0, 0), (.082, 0), (.082, .025), (.058, .038), (.058, .150), (.070, .160), (.070, .205), (.060, .215), (.046, .215), (.046, .195), (0, .195)], (0, Yc, -.095), FW, 40, 40)
m.disc('Dark', (0, Yc, -.288), FW, .047, .010, .002, 28)
for i in range(7): a = 2*math.pi*i/6; q = (0, 0) if i == 6 else (.027*math.cos(a), .027*math.sin(a)); m.disc('Plasma', (q[0], Yc+q[1], -.295), FW, .0085, .012, .003, 12)
NT = (0, Yc+.044, -.356)   # Nadelspitze vor der Duese
m.lathe('Cream', [(0, 0), (.022, 0), (.022, .030), (.017, .036), (.022, .042), (.022, .070), (.017, .076), (.022, .082), (.022, .120), (.012, .130), (0, .130)], (0, Yc+.105, -.100), FW, 20, 50)
m.tube('Edge', [(0, Yc+.105, -.20), (0, Yc+.105, -.353), NT], .0085, 10, .03)
RK, Z0, Z1 = .135, -.095, -.388
for i in range(10): a = 2*math.pi*(i+.5)/10; D = (math.cos(a), math.sin(a), 0); m.box('Steel', add((0, Yc, (Z0+Z1)/2), mul(D, RK+.004)), (.024, .036, Z0-Z1), .008, U=D, V=(-math.sin(a), math.cos(a), 0), W=Z, seg=2)
for z in (-.245,): m.lathe('Steel', [(RK-.016, -.014), (RK+.024, -.012), (RK+.024, .012), (RK-.016, .014)], (0, Yc, z), FW, 48, 40)
m.lathe('Accent', [(RK-.018, -.050), (RK+.026, -.046), (RK+.034, -.010), (RK+.050, .028), (RK+.046, .040), (RK+.030, .040), (RK+.008, .010), (RK-.018, -.010), (RK-.018, -.050)], (0, Yc, -.415), FW, 48, 40)

# ---------------------------------------------------------------- Handschlaufe an der Bodenoese
O = (0, -.655, .19); m.tube('Steel', [add(O, (0, .058*math.cos(t), .058*math.sin(t))) for t in (2*math.pi*i/24 for i in range(24))], .017, 12, closed=True)
m.tube('Accent', [add(O, q) for q in ((-.030, -.055, .0), (0, -.030, .0), (.030, -.055, .0), (.060, -.20, .015), (.050, -.36, .03), (0, -.42, .035), (-.050, -.36, .03), (-.060, -.20, .015))], .020, 12, .05, closed=True)
m.lathe('Wood', [(0, -.055), (.060, -.05), (.082, -.02), (.082, .02), (.060, .05), (0, .055)], add(O, (0, -.17, .012)), Y, 28, 60)

m.node('Joint_Dial', 'Ground', (-.150, Yc, .02))   # Flammenregler links am Gehaeuse
m.lathe('Brass', [(0, 0), (.035, 0), (.035, .030), (.078, .030), (.084, .038), (.084, .082), (.076, .092), (.050, .092), (.044, .084), (0, .084)], (0, 0, 0), (-1, 0, 0), 40, 40)
for i in range(16): a = 2*math.pi*i/16; m.box('Brass', (-.060, .084*math.cos(a), .084*math.sin(a)), (.040, .014, .012), .004, U=X, V=(0, math.cos(a), math.sin(a)), W=(0, -math.sin(a), math.cos(a)))
m.box('Accent', (-.087, .022, 0), (.012, .036, .012), .003)
m.node('Joint_Button', 'Ground', (0, Yc, .09))   # Zuendknopf, Hub 0,35 (3,5 mm) nach vorn
m.lathe('Accent', [(0, 0), (.094, 0), (.094, .120), (.084, .136), (.060, .142), (.050, .134), (0, .128)], (0, 0, 0), Z, 40, 40)
m.disc('Cream', (0, 0, .120), Z, .030, .018, .005, 24)

frei = min(math.dist(add(m.nodes['Joint_Dial']['at'], (0, 0, 0))[1:], q[1:])-.091 for nd, mat, T in m.parts if nd == 'Ground' for t in T for q in t if -.245 < q[0] < -.178 and q[1] > .55)  if any(-.245 < q[0] < -.178 and q[1] > .55 for nd, _, T in m.parts if nd == 'Ground' for t in T for q in t) else None
print('Freiraum um den Regler:', 'nichts in der Naehe' if frei is None else f'{frei*10:.1f} mm', '| Funkenstrecke Nadel-Duese', round(math.dist(NT, (0, Yc+.05, -.31))*10, 1), 'mm')
for n, p in (('Grip_R', (0, 0, 0)), ('Nozzle', (0, .83, -.45)), ('NozzlePivot', (0, .83, -.45)), ('Effect', (0, .83, -.45))): m.node(n, 'Ground', p)
finish(m, D_, (0, 0, .325))
