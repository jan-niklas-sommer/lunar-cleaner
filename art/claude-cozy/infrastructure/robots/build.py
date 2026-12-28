"""Auftauroboter. Vertrag aus art/infrastructure/robots: Anker, WheelSpin_*, NozzlePivot*, Status signal_* bleiben unveraendert.
+X rechts, +Y oben, -Z vorn, Meter. Aufruf: python -B robots/build.py [--lod N] [--nur klein|gross]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from cozykit import *

def kette(m, w, s):
    """Laufwerk: Band mit umlaufenden Stollen, drei drehende Raeder, Schwinge."""
    x, cy, zc, ro, ri = s*.37*w, .17*w, .31*w, .126*w, .0940*w; S = dict(O=(x, 0, 0), U=Z, V=Y, W=X)
    def stadion(r, n=14):
        n = max(7, round(n*FAK[m.lod])); return [(zc+r*math.sin(math.pi*i/n), cy-r*math.cos(math.pi*i/n)) for i in range(n+1)]+[(-zc-r*math.sin(math.pi*i/n), cy+r*math.cos(math.pi*i/n)) for i in range(n+1)]
    m.extr('Rubber', stadion(ro), -.112*w, .112*w, holes=[stadion(ri)], bevel=.012*w, seg=2, **S)
    L = 4*zc+2*math.pi*ro; N = (30, 22, 14)[m.lod]
    for i in range(N):
        t = (i+.5)/N*L
        if t < 2*zc: p, n = (-zc+t, cy-ro), (0, -1)
        elif t < 2*zc+math.pi*ro: a = (t-2*zc)/ro; p, n = (zc+ro*math.sin(a), cy-ro*math.cos(a)), (math.sin(a), -math.cos(a))
        elif t < 4*zc+math.pi*ro: p, n = (zc-(t-2*zc-math.pi*ro), cy+ro), (0, 1)
        else: a = (t-4*zc-math.pi*ro)/ro; p, n = (-zc-ro*math.sin(a), cy+ro*math.cos(a)), (-math.sin(a), math.cos(a))
        W = (0, n[1], n[0]); T = (0, -n[0], n[1])
        m.box('Rubber', add((x, p[1], p[0]), mul(W, .0125*w)), (.236*w, .048*w, .037*w), .009*w, U=X, V=T, W=W, seg=2, cs=2)
    m.extr('Trim', [(z*w, y*w) for z, y in fillet([(-.35, .135, .03), (.35, .135, .03), (.35, .205, .03), (-.35, .205, .03)])], -.06*w, .0*w, bevel=.01*w, seg=2, **S)
    for k, z in enumerate((-.31, 0, .31)):
        m.use('Ground'); m.tube('Steel', [(x-s*.15*w, cy, z*w), (x+s*.03*w, cy, z*w)], .03*w, 14)
        m.use(f'WheelSpin_{-1 if s < 0 else 1}_{k}'); A = (s, 0, 0); U, V = Z, Y
        h = [circle(.054*w*math.cos(a), .054*w*math.sin(a), .0155*w, 14) for a in (2*math.pi*(i+.5)/5 for i in range(5))] if m.bis(1) else []
        m.extr('Cream', circle(0, 0, .086*w, 40), -.115*w, -.022*w, (0, 0, 0), U, V, A, h, (.006, .0025, .004)[m.lod]*w, 3)
        ring(m, 'Dark', (-s*.108*w, 0, 0), A, .0855*w, .0925*w, .078*w, 40, .003*w)
        m.lathe('Cream', [(0, -.03*w), (.03*w, -.03*w), (.03*w, -.012*w), (.024*w, -.004*w), (0, -.004*w)], (0, 0, 0), A, 24, 50)
        m.extr('Accent' if w > 2 else 'Mustard', circle(0, 0, .0165*w, 6), -.02*w, .013*w, (0, 0, 0), U, V, A, bevel=.004*w, seg=2)
        for i in range(5): a = 2*math.pi*i/5; schraube(m, (-s*.022*w, .043*w*math.sin(a), .043*w*math.cos(a)), A, .0052*w, .005*w)
    m.use('Ground')

def brenner(m, w, i, x):
    """Schwenkbrenner zwischen zwei Gabelwangen; Leitung geht durch die hohle Achse."""
    piv = 'NozzlePivot' if i == 0 else f'NozzlePivot_{i+1}'; y, z = .24*w, -.63*w
    for s in (-1, 1):
        p = [(-.030, -.045, .03), (.030, -.045, .03), (.115, .035, .02), (.115, .10, .02), (.045, .10, .03), (-.030, .035, .03)]
        m.extr('Trim', [(z+a*w, y+b*w) for a, b in fillet(p)], min(s*.069, s*.093)*w, max(s*.069, s*.093)*w, (x, 0, 0), Z, Y, X, bevel=.006*w, seg=2)
        m.disc('Steel', (x+s*.09*w, y, z), (s, 0, 0), .025*w, .012*w, .003*w, 18)
    m.tube('Copper', [(x+.10*w, y, z), (x+.118*w, y, z), (x+.118*w, .30*w, z+.02*w), (x+.118*w, .315*w, -.535*w)], .0095*w, 10, .03*w)
    m.use(piv)
    m.tube('Steel', [(-.072*w, 0, 0), (.072*w, 0, 0)], .021*w, 16)
    m.box('E154_SootExterior_tech', (0, 0, -.025*w), (.098*w, .098*w, .118*w), .022*w, seg=4, cs=5)
    for q in (-.036, -.012, .012): m.box('Trim', (0, .049*w, (-.025+q)*w), (.074*w, .012*w, .011*w), .004*w, seg=1)
    A = (0, 0, -1)
    m.lathe('E154_HeatFinish', [(.026*w, .078*w), (.040*w, .080*w), (.040*w, .108*w), (.034*w, .114*w), (.034*w, .124*w), (.060*w, .196*w), (.063*w, .216*w), (.058*w, .218*w), (.052*w, .200*w), (.024*w, .128*w), (0, .128*w)], (0, 0, 0), A, 36, 35)
    ring(m, 'E151_OpticalRing_Warm', (0, 0, -.150*w), A, .026*w, .0375*w, .012*w, 28)
    m.lathe('Trim', [(.0605*w, .192*w), (.0665*w, .192*w), (.0665*w, .206*w), (.0615*w, .206*w)], (0, 0, 0), A, 36, 50)
    m.use('Ground')

def anzeige(m, w, side, rahmen, br=.375, ho=.142, tief=.05):
    """Fassung um die drei Laufzeitsignale. Schirmebene wie im Vertrag."""
    hz = .04+side*(.92*w*.375); W = (0, 0, side); O = (0, .50*w, hz); T = tief*w
    m.extr(rahmen, rect(-br/2*w, -ho/2*w, br/2*w, ho/2*w, .042*w, 7), .043*w-T, .052*w, O, X, Y, W, [rect(-.158*w, -.050*w, .158*w, .050*w, .026*w, 6)], .009*w, 4)
    m.extr('Screen', rect(-.164*w, -.056*w, .164*w, .056*w, .03*w, 6), .043*w-T+.004*w, .0385*w, O, X, Y, W, bevel=.002*w, seg=1)

def balken(m, w, farbe):
    m.box(farbe, (0, .298*w, -.535*w), (.78*w, .078*w, .078*w), .02*w, seg=4, cs=5)
    for s in (-1, 1):
        m.box('Cream', (s*.325*w, .298*w, -.535*w), (.045*w, .084*w, .084*w), .021*w, seg=3); m.box('Accent' if farbe != 'Paint' else 'Mustard', (s*.40*w, .298*w, -.535*w), (.06*w, .092*w, .092*w), .024*w, seg=4, cs=4)
        m.extr('Trim', [(z*w, y*w) for z, y in fillet([(-.56, .235, .02), (-.40, .16, .03), (-.30, .16, .02), (-.30, .27, .02), (-.44, .325, .03), (-.56, .325, .02)])], (s*.19-.024)*w, (s*.19+.024)*w, (0, 0, 0), Z, Y, X, bevel=.009*w, seg=2)

def kotfluegel(m, w, s, mat='Trim'):
    a = [(-.475, .245, .02), (-.425, .338, .05), (.425, .338, .05), (.475, .245, .02)]; b = [(.452, .238, .01), (.405, .318, .04), (-.405, .318, .04), (-.452, .238, .01)]
    m.extr(mat, [(z*w, (y+.008)*w) for z, y in fillet(a+b)], min(s*.225, s*.492)*w, max(s*.225, s*.492)*w, (0, 0, 0), Z, Y, X, bevel=.009*w, seg=3)

def klein(lod):
    m = Cozy(lod); m.node('Ground'); w = 1.0
    for s in (-1, 1): kette(m, w, s); kotfluegel(m, w, s)
    m.box('Dark', (0, .205, 0), (.47, .20, .84), .03); balken(m, w, 'Mustard'); brenner(m, w, 0, 0)
    # Rumpf: ein rundes Brot mit Gesicht, darunter cremefarbene Schuerze
    prof = fillet([(-.328, .30, .03), (.408, .30, .03), (.408, .47, .06), (.375, .575, .085), (-.285, .575, .085), (-.328, .47, .06)], 0, 8)
    m.extr('Paint', prof, -.292, .292, (0, 0, 0), Z, Y, X, bevel=.075, seg=8)
    m.extr('Cream', fillet([(-.338, .305, .03), (.418, .305, .03), (.418, .378, .02), (-.338, .378, .02)]), -.302, .302, (0, 0, 0), Z, Y, X, bevel=.028, seg=4)
    # Dachluke in dunkler Dichtung
    m.extr('Trim', rect(-.205, -.185, .205, .265, .07, 8), .55, .583, (0, 0, 0), X, Z, Y, bevel=.008, seg=2)
    m.extr('Cream', rect(-.192, -.172, .192, .252, .06, 8), .56, .604, (0, 0, 0), X, Z, Y, bevel=.02, seg=5)
    flake(m, (0, .604, .055), X, Z, Y, .85, .0) if m.bis(1) else m.disc('Accent', (0, .60, .055), Y, .07, .012)
    for s in (-1, 1):
        m.tube('Steel', [(s*.150, .592, .20), (s*.150, .622, .20), (s*.150, .622, .10), (s*.150, .592, .10)], .008, 10, .02)
        if m.bis(1): m.box('Trim', (s*.10, .588, -.183), (.07, .02, .03), .008)                                # Scharniere der Luke
    for side in (-1, 1): anzeige(m, w, side, 'Trim')
    # Augen vorn, Ruecklichter, Mund aus drei Streben
    for s in (-1, 1):
        O = (s*.232, .487, -.318); m.lathe('Trim', [(0, 0), (.055, 0), (.055, .022), (.050, .030), (.042, .030), (.040, .022), (0, .022)], O, (0, 0, -1), 32, 45)
        m.lathe('Lamp', [(0, .01), (.040, .01), (.040, .024), (.030, .036), (0, .041)], O, (0, 0, -1), 28, 60)
        m.extr('Paint', fillet([(-.062, .020, .01), (-.045, .058, .02), (.045, .058, .02), (.062, .020, .01), (.050, .020, .005), (.036, .044, .015), (-.036, .044, .015), (-.050, .020, .005)]), .008, .058, O, X, Y, (0, 0, -1), bevel=.005, seg=2)   # Lid
        m.extr('Trim', rect(s*.225-.042, .455, s*.225+.042, .535, .02), .395, .420, (0, 0, 0), X, Y, Z, bevel=.006); m.extr('Amber', rect(s*.225-.030, .467, s*.225+.030, .523, .014), .40, .430, (0, 0, 0), X, Y, Z, bevel=.008, seg=3)
    m.extr('Trim', rect(-.13, .318, .13, .366, .02), .325, .346, (0, 0, 0), X, Y, (0, 0, -1), bevel=.005)
    for i in range(-2, 3): m.box('Cream', (i*.045, .342, -.347), (.030, .026, .010), .004, seg=1)
    # Links Gasflasche auf dem Kotfluegel, rechts Werkzeugkiste
    zf = lambda h: h-.24
    m.lathe('Tank', [(0, 0), (.030, .002), (.056, .022), (.066, .055), (.066, .385), (.056, .418), (.030, .436), (0, .438)], (-.385, .418, -.215), Z, 36, 50)
    for z in (-.105, .115):
        ring(m, 'Trim', (-.385, .418, z-.014), Z, .0655, .0725, .028, 36); m.box('Trim', (-.385, .352, z), (.12, .03, .045), .008)
    m.tube('Brass', [(-.385, .418, -.212), (-.385, .418, -.245)], .022, 16); m.disc('Accent', (-.385, .438, -.236), Y, .024, .012, .003, 14); m.tube('Brass', [(-.385, .43, -.236), (-.385, .441, -.236)], .007, 8)
    m.tube('Rubber', [(-.385, .418, -.243), (-.385, .418, -.33), (-.30, .345, -.45), (-.27, .325, -.535)], .012, 10, .06)
    m.box('Wood', (.385, .405, .03), (.165, .115, .30), .014, seg=2); m.box('WoodDark', (.385, .470, .03), (.178, .024, .315), .01, seg=2)
    for z in (-.075, .135): m.box('Trim', (.385, .418, z), (.184, .138, .022), .007, seg=2)
    m.tube('Leather', [(.385, .478, -.02), (.385, .512, -.005), (.385, .512, .065), (.385, .478, .08)], .009, 10, .02)
    # Heck: Schutzbuegel, Seitenluefter mit Lamellen, Beacon
    m.tube('Trim', [(-.20, .33, .405), (-.20, .33, .445), (.20, .33, .445), (.20, .33, .405)], .014, 12, .03)
    for s in (-1, 1):
        B = dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0)); m.extr('Trim', rect(-.15, .462, .20, .535, .025), .27, .2965, bevel=.006, **B)
        if m.bis(1):
            for i in range(6): m.extr('Cream', rect(-.125+i*.052, .474, -.093+i*.052, .523, .008), .275, .301, bevel=.004, seg=1, **B)
        for z in (-.27, .36): schraube(m, (s*.302, .342, z), (s, 0, 0), .010, .005)
    m.disc('Trim', (.235, .545, .30), Y, .032, .030, .006, 20); m.lathe('Amber', [(0, 0), (.024, 0), (.024, .026), (.017, .042), (0, .049)], (.235, .573, .30), Y, 24, 60)
    return m

def gross(lod):
    m = Cozy(lod); m.node('Ground'); w = 3.0
    for s in (-1, 1): kette(m, w, s); kotfluegel(m, w, s)
    m.box('Dark', (0, .62, 0), (1.40, .56, 2.52), .07); balken(m, w, 'Mustard')
    for i, x in enumerate((-.8, 0, .8)): brenner(m, w, i, x)
    # Kopf vorn: hohe Haube mit grossen Augen
    prof = fillet([(-.985, .98, .06), (.02, .98, .06), (.02, 1.60, .16), (-.16, 1.775, .18), (-.80, 1.775, .20), (-.985, 1.50, .16)], 0, 9)
    m.extr('Mustard', prof, -.86, .86, (0, 0, 0), Z, Y, X, bevel=.17, seg=9)
    m.extr('Cream', fillet([(-1.012, .985, .05), (.045, .985, .05), (.045, 1.165, .05), (-1.012, 1.165, .05)]), -.888, .888, (0, 0, 0), Z, Y, X, bevel=.06, seg=5)
    m.extr('Trim', rect(-.60, -.76, .60, -.12, .14, 8), 1.74, 1.795, (0, 0, 0), X, Z, Y, bevel=.015, seg=2); m.extr('Cream', rect(-.565, -.725, .565, -.155, .12, 8), 1.76, 1.838, (0, 0, 0), X, Z, Y, bevel=.03, seg=5)
    flake(m, (0, 1.838, -.44), X, Z, Y, 1.75, 0) if m.bis(1) else m.disc('Accent', (0, 1.83, -.44), Y, .15, .02)
    anzeige(m, w, -1, 'Trim', tief=.06)
    for s in (-1, 1):
        O = (s*.70, 1.44, -.965); m.lathe('Trim', [(0, -.06), (.155, -.06), (.155, .045), (.142, .062), (.122, .062), (.116, .046), (0, .046)], O, (0, 0, -1), 40, 45)
        m.lathe('Lamp', [(0, .02), (.116, .02), (.116, .052), (.09, .078), (0, .092)], O, (0, 0, -1), 36, 60)
        m.extr('Mustard', fillet([(-.175, .05, .03), (-.125, .165, .06), (.125, .165, .06), (.175, .05, .03), (.145, .05, .01), (.10, .125, .05), (-.10, .125, .05), (-.145, .05, .01)]), -.04, .125, O, X, Y, (0, 0, -1), bevel=.014, seg=3)
        m.extr('Trim', rect(s*.76-.055, 1.025, s*.76+.055, 1.125, .03), 1.0, 1.027, (0, 0, 0), X, Y, (0, 0, -1), bevel=.008); m.extr('Amber', rect(s*.76-.042, 1.038, s*.76+.042, 1.112, .022), 1.005, 1.04, (0, 0, 0), X, Y, (0, 0, -1), bevel=.012)
        # Seitenluefter, Haltegriffe, Typstreifen
        B = dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0)); m.extr('Trim', rect(-.70, 1.25, -.22, 1.52, .06), .80, .872, bevel=.012, **B)
        for i in range(6 if m.bis(1) else 0): m.extr('Cream', rect(-.655+i*.07, 1.285, -.612+i*.07, 1.485, .018), .82, .884, bevel=.008, seg=2, **B)
        m.tube('Trim', [(s*.85, 1.18, -.10), (s*.93, 1.18, -.10), (s*.93, 1.52, -.10), (s*.85, 1.52, -.10)], .020, 12, .05)
        for z in (-.88, -.52, -.12): schraube(m, (s*.888, 1.075, z), (s, 0, 0), .024, .012)
    m.extr('Trim', rect(-.40, 1.02, .40, 1.135, .045), 1.0, 1.028, (0, 0, 0), X, Y, (0, 0, -1), bevel=.01)
    for i in range(-3, 4): m.box('Cream', (i*.108, 1.078, -1.03), (.074, .062, .022), .009, seg=2)
    # Heck: liegender Tank in Sattelschalen, dahinter Schaltkasten mit zweiter Anzeige
    m.extr('Trim', rect(-.80, .03, .80, 1.18, .10, 6), .98, 1.06, (0, 0, 0), X, Z, Y, bevel=.02, seg=3)
    C = (0, 1.435, .50); r = .345
    m.lathe('Tank', [(0, -.80), (.16, -.79), (.28, -.74), (r, -.62), (r, .62), (.28, .74), (.16, .79), (0, .80)], C, X, 48, 50)
    for x in (-.27, .27): ring(m, 'Cream', (x-.05, C[1], C[2]), X, r-.004, r+.007, .10, 48, .003)
    for x in (-.52, .52):
        ring(m, 'Trim', (x-.035, C[1], C[2]), X, r-.004, r+.020, .07, 48, .006)
        m.extr('Trim', [(C[2]-.31, 1.03), (C[2]+.31, 1.03)]+[(C[2]+(r-.006)*math.sin(a), C[1]-(r-.006)*math.cos(a)) for a in (.95-.19*i for i in range(11))], x-.05, x+.05, (0, 0, 0), Z, Y, X, bevel=.012, seg=2)
    m.disc('Steel', (0, C[1]+r-.012, C[2]), Y, .085, .035, .008, 24); m.tube('Steel', [(0, C[1]+r, C[2]), (0, C[1]+r+.062, C[2])], .018, 10); m.tube('Accent', [(.075*math.cos(a), C[1]+r+.062, C[2]+.075*math.sin(a)) for a in (2*math.pi*i/20 for i in range(20 if lod == 0 else 10))], .014, 10, closed=True)
    for a in (0, math.pi/2): m.tube('Accent', [(.075*math.cos(a), C[1]+r+.062, C[2]+.075*math.sin(a)), (-.075*math.cos(a), C[1]+r+.062, C[2]-.075*math.sin(a))], .010, 8)
    m.box('Mustard', (0, 1.36, 1.035), (1.30, .74, .24), .07, seg=6, cs=7); m.extr('Cream', rect(-.665, .985, .665, 1.12, .04), .90, 1.172, (0, 0, 0), X, Y, Z, bevel=.035, seg=4)
    anzeige(m, w, 1, 'Trim', tief=.05)
    for s in (-1, 1): m.extr('Trim', rect(s*.42-.11, 1.17, s*.42+.11, 1.27, .03), 1.14, 1.168, (0, 0, 0), X, Y, Z, bevel=.008); m.extr('Amber', rect(s*.42-.09, 1.19, s*.42+.09, 1.25, .022), 1.145, 1.182, (0, 0, 0), X, Y, Z, bevel=.012)
    # Leitungen: Tank -> Verteiler -> Balken, je Seite sauber auf dem Kotfluegel gefuehrt
    for s in (-1, 1):
        m.tube('Brass', [(s*.79, C[1], C[2]), (s*.86, C[1], C[2])], .055, 20); m.tube('Copper', [(s*.84, C[1], C[2]), (s*.985, C[1], C[2]), (s*.985, 1.10, C[2]), (s*.985, 1.10, -1.32), (s*.985, .98, -1.50), (s*.985, .92, -1.60)], .030, 14, .12)
        for z in (.10, -.55, -1.10): m.box('Trim', (s*.985, 1.075, z), (.10, .09, .07), .015)
    for s in (-1, 1): m.box('Trim', (s*1.18, 1.05, .30), (.30, .05, .62), .015)
    m.box('Wood', (1.18, 1.16, .30), (.40, .20, .70), .03); m.box('WoodDark', (1.18, 1.27, .30), (.43, .04, .73), .015)
    for z in (.08, .52): m.box('Trim', (1.18, 1.17, z), (.445, .25, .05), .014)
    m.lathe('Cream', [(0, 0), (.10, .005), (.14, .05), (.14, .60), (.10, .645), (0, .65)], (-1.20, 1.20, -.03), Z, 32, 50); ring(m, 'Accent', (-1.20, 1.20, .24), Z, .139, .149, .08, 32); m.tube('Brass', [(-1.20, 1.20, -.02), (-1.20, 1.20, -.09)], .035, 14)
    for z in (.12, .48): m.box('Trim', (-1.20, 1.09, z), (.24, .09, .06), .014)
    for s in (-1, 1): m.disc('Trim', (s*.62, 1.70, -.09), Y, .062, .05, .01, 20); m.lathe('Amber', [(0, 0), (.05, 0), (.05, .05), (.036, .085), (0, .10)], (s*.62, 1.745, -.09), Y, 24, 60)
    return m

K = dict(behalte=lambda p, n: n['name'].startswith('Status signal_'), farbe=lambda mt, p: 'Amber')
if __name__ == '__main__':
    n = sys.argv[sys.argv.index('--nur')+1] if '--nur' in sys.argv else ''
    if n in ('', 'klein'): lods(klein, 'robots', 'kleiner_roboter', lambda l: f'robots/kleiner_roboter_lod{l}.glb', **K)
    if n in ('', 'gross'): lods(gross, 'robots', 'grosser_roboter', lambda l: f'robots/grosser_roboter_lod{l}.glb', **K)
    if n in ('', 'helfer'):
        import figur
        lods(lambda l: figur.figur(l, 'Tank', 'Trim', 'Paint', -.92, 1, 'Pilot_Pelvis'), 'robots', 'helper', lambda l: 'robots/helper_lod0.glb', **figur.K)
