"""Versorgung: Gasanschluss, Verteiler, Rohr, Muffe, Auflager, Solarzelle, Speicher, Gasfeld.
Anker und Anzeigeebenen wie src/models/supply.rs. +X rechts, +Y oben, -Z vorn, Meter. python -B supply/build.py [--lod N] [--nur name]"""
import os, sys, random
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from cozykit import *
V_ = (0, 0, -1)

def sockel(m, w, d, y0=-.05, h=.21, r=.16, farbe='Stone'):
    """Gegossenes Fundament mit Fase, dunkler Fuge und Bodenplatte"""
    m.extr(farbe, rect(-w/2, -d/2, w/2, d/2, r, 7), y0, y0+h, (0, 0, 0), X, Z, Y, bevel=.055, seg=4)
    m.extr('Trim', rect(-w/2+.10, -d/2+.10, w/2-.10, d/2-.10, r*.7, 6), y0+h-.03, y0+h+.022, (0, 0, 0), X, Z, Y, bevel=.012, seg=2)
    for sx in (-1, 1):
        for sz in (-1, 1): schraube(m, (sx*(w/2-.19), y0+h+.022, sz*(d/2-.19)), Y, .030, .016)

def schirm(m, c, w, h, vorn, rahmen='Trim', tiefe=.09, dick=.035, r=.05):
    """Anzeige: Glas exakt auf Ebene `vorn`, Rahmen steht rundum davor, Laufzeitzeichen bleiben frei."""
    O = (c[0], c[1], 0); d = -vorn
    m.extr(rahmen, rect(-w/2-dick, -h/2-dick, w/2+dick, h/2+dick, r, 7), d-tiefe, d+.022, O, X, Y, V_, [rect(-w/2, -h/2, w/2, h/2, r*.6, 6)], .010, 3)
    m.extr('Screen', rect(-w/2-.008, -h/2-.008, w/2+.008, h/2+.008, r*.6, 6), d-tiefe+.012, d, O, X, Y, V_, bevel=.002, seg=1)

def handrad(m, O, A, r, mat='Accent', sp=4):
    U = norm(cross(A, Y if abs(A[1]) < .9 else X)); V = cross(A, U); n = (24, 14, 9)[m.lod]
    m.tube(mat, [add(O, add(mul(U, r*math.cos(2*math.pi*i/n)), mul(V, r*math.sin(2*math.pi*i/n)))) for i in range(n)], r*.16, 9, closed=True)
    for i in range(sp//2): a = math.pi*i/(sp//2); D = add(mul(U, math.cos(a)), mul(V, math.sin(a))); m.tube(mat, [add(O, mul(D, -r)), add(O, mul(D, r))], r*.11, 7)
    m.disc(mat, add(O, mul(A, -r*.22)), A, r*.27, r*.44, r*.08, 16)

def gasanschluss(lod):
    m = Cozy(lod); m.node('Ground'); sockel(m, 1.50, 1.45)
    # Bauchiger Hydrant statt duenner Stange
    m.lathe('Tank', [(0, .15), (.47, .15), (.49, .18), (.49, .27), (.45, .32), (.38, .36), (.345, .46), (.335, .80), (.345, 1.02), (.36, 1.10), (.36, 1.62), (.345, 1.70), (.29, 1.80), (.255, 1.96), (.25, 2.42), (0, 2.42)], (0, 0, 0), Y, 48, 32)
    for y, r in ((.60, .335), (.86, .340)): ring(m, 'Cream', (0, y, 0), Y, r-.01, r+.012, .085, 48, .008)
    ring(m, 'Trim', (0, 1.085, 0), Y, .34, .385, .05, 48); ring(m, 'Trim', (0, 1.585, 0), Y, .34, .385, .05, 48); ring(m, 'Brass', (0, 2.05, 0), Y, .24, .275, .06, 40)
    for i in range(8): a = 2*math.pi*(i+.5)/8; schraube(m, (.43*math.cos(a), .305, .43*math.sin(a)), Y, .030, .03)
    # Abgang nach vorn: Flansch, Messingstutzen, Schutzring
    m.lathe('Tank', [(0, .20), (.215, .20), (.215, .365), (.19, .385), (0, .385)], (0, 1.36, 0), V_, 40, 40)
    ring(m, 'Trim', (0, 1.36, -.375), V_, .11, .235, .035, 40)
    m.lathe('Brass', [(.075, .30), (.075, .478), (.085, .482), (.128, .482), (.135, .474), (.135, .452), (.115, .44), (.115, .34), (.105, .30)], (0, 1.36, 0), V_, 36, 40); m.lathe('Dark', [(0, .39), (.077, .39), (.077, .40), (0, .40)], (0, 1.36, 0), V_, 24)
    for i in range(6): a = 2*math.pi*i/6; schraube(m, (.18*math.cos(a), 1.36+.18*math.sin(a), -.41), V_, .020, .012)
    # Links Handrad, rechts Manometer mit Zeiger
    m.tube('Brass', [(-.33, 1.36, 0), (-.50, 1.36, 0)], .042, 16); ring(m, 'Trim', (-.345, 1.36, 0), (-1, 0, 0), .04, .10, .03, 28); handrad(m, (-.52, 1.36, 0), (-1, 0, 0), .165)
    m.tube('Brass', [(.33, 1.36, 0), (.45, 1.36, 0)], .032, 14); O = (.44, 1.36, 0); m.lathe('Trim', [(0, 0), (.115, 0), (.125, .012), (.125, .065), (.112, .072), (.104, .058), (0, .058)], O, X, 36, 40); m.lathe('Cream', [(0, .04), (.105, .04), (.105, .062), (0, .062)], O, X, 32)
    m.box('Accent', (.505, 1.385, -.022), (.085, .014, .010), .003, U=norm((0, 1, -.85)), V=norm((0, .85, 1)), W=X, seg=1); m.disc('Trim', (.494, 1.36, 0), X, .016, .024, .003, 12)
    # Streben, sitzen in Fussschuhen und Schellen
    for a in (.25, .75, 1.25, 1.75):
        c, s = math.cos(a*math.pi), math.sin(a*math.pi); m.tube('Steel', [(.60*c, .17, .60*s), (.325*c, .74, .325*s)], .032, 12); m.box('Trim', (.60*c, .185, .60*s), (.13, .07, .13), .02, U=(c, 0, s), V=Y, W=(-s, 0, c))
    ring(m, 'Trim', (0, .705, 0), Y, .33, .362, .07, 48)
    # Kopf wie eine alte Zapfsaeule
    prof = fillet([(-.36, 2.38, .07), (.36, 2.38, .07), (.36, 2.86, .20), (.20, 3.00, .14), (-.20, 3.00, .14), (-.36, 2.86, .20)], 0, 9)
    m.extr('Cream', prof, -.355, .355, (0, 0, 0), X, Y, Z, bevel=.075, seg=7)
    m.extr('Accent', [(x*.985, y) for x, y in fillet([(-.372, 2.40, .05), (.372, 2.40, .05), (.372, 2.52, .03), (-.372, 2.52, .03)], 0, 6)], -.372, .372, (0, 0, 0), X, Y, Z, bevel=.03, seg=4)
    schirm(m, (0, 2.77), .37, .22, -.437, tiefe=.12, dick=.045)
    flake(m, (0, 2.74, .355), X, Y, Z, 1.25, 0) if m.bis(1) else m.disc('Accent', (0, 2.74, .352), Z, .13, .012)
    for s in (-1, 1):
        for i in range(4 if m.bis(1) else 0): m.extr('Trim', rect(-.13, 2.60+i*.06, .13, 2.628+i*.06, .013), .33, .364, (0, 0, 0), Z, Y, (s, 0, 0), bevel=.005, seg=1)
    # Aufgerollter Schlauch am Haken, Zapfpistole im Halter
    n = (54, 30, 16)[lod]; m.tube('Rubber', [(.0+.20*math.cos(2*math.pi*i/n*3), 1.90+.20*math.sin(2*math.pi*i/n*3)-.10, .33+.030*(i/n)*3) for i in range(n+1)], .022, 9)
    m.box('Trim', (0, 1.99, .31), (.10, .05, .30), .015); m.tube('Trim', [(0, 1.99, .44), (0, 2.05, .46)], .018, 8); m.box('Trim', (.17, 1.42, .345), (.11, .20, .10), .025, U=norm((.9, 0, -.43)), V=Y, W=norm((.43, 0, .9))); m.tube('Rubber', [(.20, 1.80, .345), (.215, 1.66, .40), (.205, 1.55, .42)], .022, 9, .05); m.tube('Brass', [(.205, 1.57, .42), (.195, 1.36, .405)], .032, 14); m.tube('Accent', [(.215, 1.53, .43), (.235, 1.50, .475), (.215, 1.42, .455)], .013, 8, .02)
    return m

def pipeline(lod):
    m = Cozy(lod); m.node('Ground'); sockel(m, 1.10, 1.10, -.05, .17, .20)
    m.lathe('Tank', [(0, .10), (.38, .10), (.40, .125), (.40, .20), (.36, .24), (.345, .30), (.345, .46), (.32, .535), (.24, .575), (0, .585)], (0, 0, 0), Y, 44, 34)
    ring(m, 'Cream', (0, .30, 0), Y, .335, .357, .06, 44, .006); ring(m, 'Trim', (0, .175, 0), Y, .33, .415, .03, 44)
    # Drei echte Anschlussstutzen auf Rohrhoehe 0,40
    for A in ((1, 0, 0), (-1, 0, 0), (0, 0, 1)):
        m.lathe('Tank', [(0, .20), (.175, .20), (.175, .43), (0, .43)], (0, .37, 0), A, 32, 40); m.lathe('Brass', [(.12, .41), (.195, .41), (.205, .42), (.205, .455), (.195, .465), (.165, .465), (.155, .50), (.12, .50)], (0, .37, 0), A, 32, 40)
        m.lathe('Dark', [(0, .44), (.124, .44), (.124, .45), (0, .45)], (0, .37, 0), A, 20)
        U, V = Y, cross(A, Y)
        for i in range(6): a = 2*math.pi*(i+.5)/6; schraube(m, add(add((0, .37, 0), mul(A, .465)), add(mul(U, .182*math.cos(a)), mul(V, .182*math.sin(a)))), A, .014, .008)
    # Gesicht: Anzeige in runder cremefarbener Haube
    m.extr('Cream', rect(-.235, .20, .235, .625, .10, 8), .10, .325, (0, 0, 0), X, Y, V_, bevel=.055, seg=6)
    schirm(m, (0, .53), .235, .125, -.339, tiefe=.06, dick=.026, r=.035); m.extr('Brass', circle(0, .345, .075, 28), .30, .333, (0, 0, 0), X, Y, V_, [circle(0, .345, .048, 24)], .006, 2); m.disc('Dark', (0, .345, -.30), V_, .05, .012, .003, 20)
    m.tube('Brass', [(0, .56, .11), (0, .625, .11)], .024, 12); handrad(m, (0, .632, .11), Y, .105)
    return m

def rohrhaut(m, prof, innen, n):
    """prof [(y, radius, material bis zum naechsten Punkt)], eine geschlossene Haut mit Farbbaendern"""
    m.parts.append((m.cur, 'Rohr', [])); D = [(math.cos(2*math.pi*k/n), math.sin(2*math.pi*k/n)) for k in range(n)]
    L = [(p[0], p[1]) for p in prof]; mat = [p[2] for p in prof[:-1]]+['Steel']*(len(innen)+1); C = L+[(y, r) for y, r in reversed(innen)]; N = len(C)
    for i in range(N):
        (y0, r0), (y1, r1) = C[i], C[(i+1) % N]; l = math.hypot(y1-y0, r1-r0); nn = ((y1-y0)/l, -(r1-r0)/l)
        for k in range(n):
            a, b = D[k], D[(k+1) % n]; P = lambda d, y, r: (d[0]*r, y, d[1]*r); G = lambda d: (d[0]*nn[0], nn[1], d[1]*nn[0])
            m.quad(mat[i] if i < len(mat) else 'Steel', (P(a, y0, r0), P(b, y0, r0), P(b, y1, r1), P(a, y1, r1)), (G(a), G(b), G(b), G(a)))
def pipe(lod):
    m = Cozy(lod); m.node('Ground')
    rohrhaut(m, [(-.5, .93, 'Brass'), (-.485, .955, 'Brass'), (-.43, .955, 'Trim'), (-.42, .985, 'Cream'), (-.408, 1.0, 'Cream'), (-.34, 1.0, 'Cream'), (-.328, .975, 'Tank'), (-.31, .965, 'Tank'), (.31, .965, 'Tank'), (.328, .975, 'Cream'), (.34, 1.0, 'Cream'), (.408, 1.0, 'Cream'), (.42, .985, 'Trim'), (.43, .955, 'Brass'), (.485, .955, 'Brass'), (.5, .93, 'Steel')], [(-.5, .76), (.5, .76)], (36, 20, 12)[lod]); return m
def coupling(lod):
    m = Cozy(lod); m.node('Ground')
    rohrhaut(m, [(-.5, 1.125, 'Trim'), (-.47, 1.15, 'Trim'), (-.40, 1.15, 'Trim'), (-.38, 1.18, 'Accent'), (-.18, 1.18, 'Accent'), (-.15, 1.14, 'Brass'), (-.12, 1.13, 'Brass'), (.12, 1.13, 'Brass'), (.15, 1.14, 'Accent'), (.18, 1.18, 'Accent'), (.38, 1.18, 'Trim'), (.40, 1.15, 'Trim'), (.47, 1.15, 'Trim'), (.5, 1.125, 'Steel')], [(-.5, 1.08), (-.15, 1.045), (.15, 1.045), (.5, 1.08)], (36, 20, 16)[lod]); return m
def pipe_support(lod):
    m = Cozy(lod); m.node('Ground')
    m.extr('Stone', rect(-.335, -.19, .335, .19, .09, 6), -.035, .085, (0, 0, 0), X, Z, Y, bevel=.03, seg=3)
    n = (18, 12, 10)[lod]; arc = lambda r, a0=-160, a1=-20: [(r*math.cos(math.radians(a0+(a1-a0)*i/n)), .40+r*math.sin(math.radians(a0+(a1-a0)*i/n))) for i in range(n+1)]
    m.extr('Rubber', arc(.202)+arc(.226)[::-1], -.105, .105, (0, 0, 0), X, Y, Z, bevel=.004, seg=2)
    m.extr('Accent', arc(.2235, -157, -23)+fillet([(.262, .33, .012), (.215, .185, .03), (.185, .075, .01), (-.185, .075, .01), (-.215, .185, .03), (-.262, .33, .012)]), -.075, .075, (0, 0, 0), X, Y, Z, bevel=.014, seg=3)
    m.extr('Trim', rect(-.265, -.125, .265, .125, .03, 4), .07, .105, (0, 0, 0), X, Z, Y, bevel=.009, seg=2)
    for s in (-1, 1):
        for z in (-.085, .085): schraube(m, (s*.232, .105, z), Y, .018, .012)
    return m

def solarzelle(lod):
    m = Cozy(lod); m.node('Ground'); sockel(m, 1.20, 1.0, -.05, .19, .18)
    m.lathe('Tank', [(0, .12), (.25, .12), (.265, .14), (.265, .20), (.20, .25), (.125, .33), (.108, .45), (.10, 1.12), (0, 1.12)], (0, 0, 0), Y, 36, 32); ring(m, 'Cream', (0, .92, 0), Y, .095, .118, .07, 32, .008)
    # Steuerkasten mit Regendach
    m.box('Mustard', (0, .63, -.095), (.44, .44, .25), .055, seg=5, cs=6); m.extr('Cream', fillet([(-.255, .80, .02), (.255, .80, .02), (.235, .875, .04), (-.235, .875, .04)]), -.055, .262, (0, 0, 0), X, Y, V_, bevel=.02, seg=3)
    schirm(m, (0, .63), .27, .155, -.2475, tiefe=.05, dick=.032, r=.04)
    m.tube('Accent', [(.20, .50, -.10), (.275, .50, -.10)], .035, 16); m.tube('Rubber', [(-.13, .43, -.10), (-.13, .30, -.14), (-.18, .15, -.20)], .020, 9, .05); m.disc('Trim', (-.18, .145, -.20), Y, .04, .03, .008, 16)
    # Kopflager: Gabel mit sichtbarer Schwenkachse
    m.box('Trim', (0, 1.13, 0), (.30, .12, .20), .03, seg=3)
    for s in (-1, 1): m.extr('Trim', fillet([(-.085, 1.10, .02), (.085, 1.10, .02), (.075, 1.36, .07), (-.075, 1.36, .07)]), min(s*.10, s*.145), max(s*.10, s*.145), (0, 0, 0), Z, Y, X, bevel=.012, seg=2); m.disc('Brass', (s*.142, 1.285, 0), (s, 0, 0), .042, .022, .006, 20)
    m.tube('Brass', [(-.15, 1.285, 0), (.15, 1.285, 0)], .026, 14)
    m.use('Joint_Panel')
    m.box('Trim', (0, -.070, 0), (.185, .075, .26), .015, seg=2)
    for x in (-.88, 0, .88): m.box('Trim', (x, -.066, 0), (.09, .055, 1.72), .014, seg=2)
    for z in (-.52, .52): m.box('Trim', (0, -.072, z), (2.55, .045, .08), .012, seg=2)
    m.extr('Cream', rect(-1.49, -.99, 1.49, .99, .13, 8), -.055, .075, (0, 0, 0), X, Z, Y, [rect(-1.40, -.90, 1.40, .90, .07, 6)], .028, 4)
    m.extr('Dark', rect(-1.42, -.92, 1.42, .92, .07, 5), -.045, .034, (0, 0, 0), X, Z, Y, bevel=.004, seg=1)
    nx, nz = ((6, 4), (6, 4), (3, 2))[lod]; sx, sz = 2.77/nx, 1.77/nz
    for i in range(nx):
        for k in range(nz):
            x, z = (i-(nx-1)/2)*sx, (k-(nz-1)/2)*sz; m.extr('PV2' if (i+k) % 2 else 'PV', rect(x-sx/2+.016, z-sz/2+.016, x+sx/2-.016, z+sz/2-.016, .045, 4), .02, .054, (0, 0, 0), X, Z, Y, bevel=.011, seg=3)
            if lod == 0:
                for q in (-.13, 0, .13): m.box('Cream', (x+q, .0545, z), (.008, .005, sz-.07), .001, seg=1, cs=1)
    m.box('Accent', (0, -.10, .70), (.42, .10, .22), .03, seg=3); m.tube('Rubber', [(0, -.12, .62), (0, -.17, .35), (0, -.12, .10)], .018, 9, .1)
    for sx in (-1, 1):
        for sz in (-1, 1): schraube(m, (sx*1.445, .075, sz*.945), Y, .018, .010)
    return m

def speicher(lod):
    m = Cozy(lod); m.node('Ground'); sockel(m, 3.05, 2.03, -.05, .23, .22)
    # Rundes Batteriegehaeuse mit cremefarbener Bauchbinde
    m.extr('Tank', rect(-1.38, .20, 1.38, 1.66, .26, 10), -.90, .90, (0, 0, 0), X, Y, Z, bevel=.17, seg=8)
    m.extr('Cream', rect(-1.402, .23, 1.402, .50, .10, 6), -.922, .922, (0, 0, 0), X, Y, Z, bevel=.10, seg=6)
    for s in (-1, 1):
        for x in (s*1.13,): m.extr('Trim', rect(-.945, .165, .945, 1.70, .20, 8), x-.05, x+.05, (0, 0, 0), Z, Y, X, [rect(-.885, .23, .885, 1.645, .15, 8)], .016, 3)
        m.tube('Trim', [(s*1.36, .85, -.35), (s*1.47, .85, -.35), (s*1.47, .85, .35), (s*1.36, .85, .35)], .030, 12, .08)
        B = dict(O=(0, 0, 0), U=Z, V=Y, W=(s, 0, 0)); m.extr('Trim', rect(-.42, 1.08, .42, 1.44, .07), 1.33, 1.395, bevel=.012, **B)
        for i in range(8 if m.bis(1) else 0): m.extr('Cream', rect(-.375+i*.098, 1.12, -.318+i*.098, 1.40, .022), 1.345, 1.408, bevel=.009, seg=2, **B)
    # Bedienpult: Laufzeitanzeige bleibt frei, Leerfelder nur dunkel eingelassen
    m.extr('Mustard', rect(-.46, 1.27, 1.00, 1.86, .13, 8), .60, 1.035, (0, 0, 0), X, Y, V_, bevel=.055, seg=6)
    schirm(m, (.26, 1.555), 1.16, .37, -1.0545, tiefe=.10, dick=.05, r=.07)
    for i in range(5): m.box('Dark', (-.16+i*.115, 1.545, -1.055), (.092, .27, .0035), .001, seg=1, cs=1)
    m.box('Steel', (.43, 1.555, -1.056), (.014, .30, .004), .001, seg=1, cs=1)
    # Zwei Ladebuchsen mit Klappdeckel, daneben Blitz-Emblem
    for x in (-.64, -.25):
        m.lathe('Brass', [(.10, .90), (.175, .90), (.175, 1.05), (.165, 1.085), (.115, 1.085), (.10, 1.07)], (x, .65, 0), V_, 36, 40); m.lathe('Dark', [(0, .96), (.104, .96), (.104, .975), (0, .975)], (x, .65, 0), V_, 24)
        for a in (.5, 1.17, 1.83): m.tube('Steel', [(x+.045*math.cos(a*math.pi), .65+.045*math.sin(a*math.pi), -.95), (x+.045*math.cos(a*math.pi), .65+.045*math.sin(a*math.pi), -1.03)], .014, 8)
        m.box('Trim', (x, .846, -1.00), (.12, .05, .12), .015); m.extr('Accent', circle(x, 0, .155, 30), 0, .03, (0, .985, -.94), X, norm((0, 1, .12)), V_, bevel=.009, seg=2)
    m.extr('Cream', circle(.62, .74, .24, 40), .88, .94, (0, 0, 0), X, Y, V_, bevel=.02, seg=3)
    m.extr('Accent', [(.66, .92), (.50, .71), (.605, .71), (.565, .55), (.74, .775), (.635, .775)], .93, .962, (0, 0, 0), X, Y, V_, bevel=.010, seg=2)
    # Dach: Keramik-Isolatoren mit Kupferspulen und Sammelschiene
    m.extr('Trim', rect(-1.02, -.02, 1.02, .66, .14, 7), 1.62, 1.695, (0, 0, 0), X, Z, Y, bevel=.02, seg=3)
    for x in (-.72, -.24, .24, .72):
        m.lathe('Cream', [(0, 1.67), (.135, 1.67), (.145, 1.69), (.135, 1.71), (.10, 1.725), (.10, 1.735), (.128, 1.75), (.128, 1.765), (.09, 1.785), (.09, 1.795), (.115, 1.81), (.115, 1.825), (.07, 1.85), (0, 1.85)], (x, 0, .32), Y, 28, 40)
        m.tube('Copper', [(x, 1.84, .32), (x, 1.935, .32)], .030, 12); m.lathe('Copper', [(0, 0), (.05, .008), (.058, .035), (.05, .062), (0, .07)], (x, 1.925, .32), Y, 20, 60)
    m.tube('Copper', [(-.72, 1.905, .32), (.72, 1.905, .32)], .020, 10)
    for x in (-.86, .86): m.tube('Rubber', [(x*.837, 1.905, .32), (x*1.08, 1.905, .32), (x*1.08, 1.66, .50)], .022, 9, .08); m.disc('Trim', (x*1.08, 1.66, .50), Y, .05, .04, .01, 16)
    for s in (-1, 1): m.disc('Trim', (s*.88, 1.64, -.28), Y, .075, .05, .012, 20); m.lathe('Amber', [(0, 0), (.055, 0), (.055, .06), (.04, .10), (0, .115)], (s*.88, 1.68, -.28), Y, 22, 60)
    # Rueckseite: Wartungsluke mit Fluegelschrauben
    m.extr('Trim', rect(-.72, .60, .72, 1.44, .12, 7), .86, .93, (0, 0, 0), X, Y, Z, bevel=.015, seg=2); m.extr('Cream', rect(-.68, .64, .68, 1.40, .10, 7), .88, .958, (0, 0, 0), X, Y, Z, bevel=.025, seg=4)
    flake(m, (0, 1.02, .958), X, Y, Z, 1.7, 0) if m.bis(1) else m.disc('Accent', (0, 1.02, .955), Z, .17, .014)
    return m

def fels(m, c, r, h, seed, kappe=None, mat='Fels'):
    """Facettierter Findling wie die freigegebenen Natursteine: Grossflaechen, helle Bruchader, Moos- oder Schneekappe aus derselben Haut."""
    z = random.Random(seed*7+3); n = (9, 8, 6)[m.lod]; ph = z.uniform(0, 6.28); w = [z.uniform(-.10, .10) for _ in range(n)]; nei = (z.uniform(-.12, .12), z.uniform(-.12, .12))
    P = [(-.30, .92), (.02, 1.0), (.34, .99), (.44, .97), (.72, .82), (.93, .50), (1.0, .16)] if m.lod < 2 else [(-.30, .92), (.05, 1.0), (.42, .98), (.78, .74), (1.0, .2)]; R = []
    for k, (y, q) in enumerate(P):
        row = []
        for j in range(n):
            a = 2*math.pi*(j+w[j])/n+ph; g = q*(1+.10*math.sin(2*a+ph)+.9*w[(j*3+k//3) % n]); t = max(0, y)
            row.append((c[0]+r*(g*math.cos(a)+nei[0]*t*2), c[1]+(h*y*(1+.16*math.sin(a+ph)*t) if y > 0 else .35*y), c[2]+r*(.9*g*math.sin(a)+nei[1]*t*2)))
        R.append(row)
    L = len(P)-1; ad = z.randrange(n)
    m.loft(lambda i, j: (kappe if kappe and i >= L-2-(1 if (j-ad) % n < n//3 and m.lod < 2 else 0) else 'FelsWarm' if m.lod < 2 and i == 2 and (j-ad-2) % n < n//2 else 'FelsBlau' if (j*5+seed) % 4 == 1 else mat), R, 8)
def kristall(m, c, r, h, nei, dreh, mat='Crystal'):
    A = norm((nei*math.cos(dreh), 1, nei*math.sin(dreh))); Model.lathe(m, mat, [(0, -.12), (r*.86, -.12), (r, h*.18), (r*.90, h*.70), (0, h)], c, A, 6, 12)
def gasfeld(lod):
    m = Cozy(lod); m.node('Ground')
    for i in range(12):                                # Hauptbrocken exakt an den Stellen des Kandidaten
        a = i*math.tau/12+.075*math.sin(1.7*i); rr = 2.3+.56*(i % 3)+.07*math.sin(i*3); h = .24+.14*((i*3) % 4)
        fels(m, (rr*math.cos(a), 0, rr*math.sin(a)), .39+(i % 3)*.035, h*1.05, i, ('Moos', 'Snow', None)[i % 3], ('Fels', 'FelsBlau', 'Fels')[i % 3])
        if i % 3 == 2:
            for q in range(3 if lod < 2 else 2): b = a+2.4+q*.7; kristall(m, (rr*math.cos(a)+.40*math.cos(b), -.02, rr*math.sin(a)+.38*math.sin(b)), .085-.015*q, .42-.09*q, .35, b)
    # Quelltopf: gestufte Sinterterrassen um ein leuchtendes Becken
    n = (40, 22, 12)[lod]
    def rg(r, y, w=1.0): return [(r*(1+w*(.07*math.sin(3*a+.7)+.045*math.cos(5*a)))*math.cos(a), y+w*.012*math.sin(4*a), .85*r*(1+w*(.07*math.sin(3*a+.7)+.045*math.cos(5*a)))*math.sin(a)) for a in (math.tau*k/n for k in range(n))]
    P = [(1.28, -.25, 'FelsBlau'), (1.34, .02, 'FelsBlau'), (1.27, .10, 'Shade'), (1.07, .115, 'Fels'), (1.02, .22, 'Shade'), (.97, .245, 'Shade'), (.78, .25, 'Fels'), (.735, .375, 'Cream'), (.69, .40, 'Cream'), (.56, .395, 'Shade'), (.50, .33, 'Shade'), (.47, .22, 'Crystal'), (.30, .20, 'Crystal'), (.10, .20, 'Crystal')]
    m.loft(lambda i, j: P[i+1][2] if i+1 < len(P) else 'Crystal', [rg(r, y, 1 if r > .4 else .5) for r, y, _ in P], 34)
    for q, (x, z, r, h, d) in enumerate(((.72, -.18, .13, .78, .1), (.90, .16, .085, .46, .5), (-.55, .46, .12, .66, 2.4), (-.78, .30, .08, .40, 2.8), (-.62, -.40, .10, .52, 3.8))): kristall(m, (x, .18, z), r, h-.16, .22, d)
    for q, (x, z, r) in enumerate(((.10, .10, .07), (-.17, -.05, .05), (.05, -.17, .045))): m.ball('Mint', (x, .205, z), r, 14, 8)
    if lod < 2:
        for i in range(4): a = .21+i*math.tau/4; fels(m, (1.62*math.cos(a), 0, 1.60*math.sin(a)), .17, .13, 30+i, 'Snow')
    return m

BAU = dict(gasanschluss=gasanschluss, pipeline=pipeline, pipe=pipe, coupling=coupling, pipe_support=pipe_support, solarzelle=solarzelle, speicher=speicher, gasfeld=gasfeld)
if __name__ == '__main__':
    w = sys.argv[sys.argv.index('--nur')+1].split(',') if '--nur' in sys.argv else BAU
    for k in w: lods(BAU[k], 'supply', k, lambda l, k=k: f'supply/{k}_lod{l}.glb')
