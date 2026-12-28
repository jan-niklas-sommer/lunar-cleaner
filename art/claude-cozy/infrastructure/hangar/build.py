"""Vier Hangars: Tonnendaecher, Fachwerk-Rueckwand, Propellerschild, Robotergesichter, Radar, Windsack, Brennstoffkessel.
Marker, 9 COL_*, Torknoten und Clip byte-genau aus art/infrastructure/hangar. python -B hangar/build.py [--lod N] [--nur left,...]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from bau import *
VAR = dict(left=(0, 0, 0), right=(0, 0, 1), rear_left=(6.0, 13.99, 0), rear_right=(6.0, 13.99, 1))
PX = (-6.85, -20.23, -27.61, -35.17); U_, O_ = 3.416, 3.616      # Pfostenachsen, Dachplatte unten/oben
BUCHT = (('Aircraft', -13.63, 6.62, 2.55, 'Tank', 'DachTeal'), ('RobotLeft', -23.92, 3.68, 1.85, 'Mustard', 'DachSenf'), ('RobotRight', -31.39, 3.86, 1.85, 'Paint', 'DachRot'))
def bogen(a, h, n, x=0, y=0): return [(x+a*math.cos(math.pi*i/n), y+h*abs(math.sin(math.pi*i/n))**.82) for i in range(n+1)]
def roboterkopf(m, k, eltern, at, s, f, phase):
    """Gesicht wie bei den Robotern; Lider blinzeln, Antenne wippt"""
    c = m.cur; m.node(k, eltern, at); S = lambda *v: tuple(q*s for q in v); W = Z
    m.extr(f, rect(-.80*s, -.50*s, .80*s, .50*s, .26*s, 8), -.14*s, .16*s, (0, 0, 0), X, Y, W, bevel=.07*s, seg=4); m.extr('Screen', rect(-.62*s, -.32*s, .62*s, .30*s, .16*s, 6), 0, .185*s, (0, 0, 0), X, Y, W, bevel=.02*s, seg=1)
    for q in (-1, 1):
        m.disc('Lamp', S(q*.30, .02, .16), Z, .155*s, .055*s, .015*s, 22); m.disc('Trim', S(q*.88, 0, 0), (q, 0, 0), .14*s, .12*s, .03*s, 16) if False else m.tube('Trim', [S(q*.76, 0, 0), S(q*.93, 0, 0)], .15*s, 14)
        l = f'{k}_Lid_{"L" if q < 0 else "R"}'; m.node(l, k, S(q*.30, .19, .20)); m.extr(f, rect(-.18*s, -.34*s, .18*s, .02*s, .06*s, 4), .02*s, .055*s, (0, 0, 0), X, Y, W, bevel=.01*s, seg=1); m.scl[l] = .001
        zyklus(m, l, 'scale', lambda t: (1, 1, 1) if .90 < t < .97 else (1, .001, 1), 3, phase, 30); m.use(k)
    m.tube('Trim', [S(-.16, -.20, .185), S(0, -.235, .185), S(.16, -.20, .185)], .022*s, 8)
    a = k+'_Antenne'; m.node(a, k, S(.36, .48, 0)); m.tube('Steel', [(0, 0, 0), S(0, .42, 0)], .028*s, 8); m.ball('Accent' if f != 'Paint' else 'Mustard', S(0, .47, 0), .085*s, 12, 8); pendelt(m, a, Z, .16, 4, phase*5); m.use(c)

def hangar(lod, v):
    m = Cozy(lod); dx, dz, sp = VAR[v]; D, _ = load(os.path.join(ALT, f'hangar/hangar_{v}.glb')); FF = {n['name']: n['translation'][1] for n in D['nodes'] if n['name'].startswith('Post_Foot_')}
    m.node('HangarRoot'); R = 'Architektur'; m.node(R, 'HangarRoot', (dx, 0, dz)); feet = [FF[f'Post_Foot_{i}'] for i in range(8)]; tief = min(feet)
    # Stuetzen auf den Collidern, Kopfbaender liegen in den Wandachsen
    for i, y in enumerate(feet):
        x, z = PX[i//2], (-1, 1)[i % 2]*6.14; pfosten(m, x, z, y+.10, U_); d = -1 if z > 0 else 1; strebe(m, (x, 2.35, z+d*.08), (x, 3.32, z+d*1.05), .17, .17)
    # Dachplatte in Colliderlage, Deckenbalken innerhalb der Platte
    L0, L1 = -35.32, -6.70; wuerfel(m, 'WoodDark', (L0+.02, U_+.06, -6.27), (L1-.02, O_, 6.27), .02, seg=1); dielen(m, L0+.03, L1-.03, -6.26, 6.26, U_+.09, 'x', .7, .088, 24, 9, ('Cream', 'Putz', 'Shade'))
    # Rueckwand und Stirnwaende: ausserhalb aller Stell- und Fahrzonen
    B0 = tief-.12
    wand(m, (-19.95, 0, -6.14), X, 12.9, B0, U_, 5, (0, 0, -1), .24, (0, 2, 4), .62, kreuz=(1, 3)); wand(m, (-27.42, 0, -6.14), X, 7.0, B0, U_, 3, (0, 0, -1), .24, (1,), .62, kreuz=(0, 2)); wand(m, (-34.98, 0, -6.14), X, 7.2, B0, U_, 3, (0, 0, -1), .24, (1,), .62, kreuz=(0, 2))
    for x, w in ((-35.17, -1), (-6.85, 1)): wand(m, (x, 0, -5.95), Z, 11.9, B0, U_, 5, (w, 0, 0), .24, (1, 3), .62, kreuz=(0, 4))
    n = (26, 16, 10)[lod]
    for id_, x, a, h, f1, f2 in BUCHT:
        # Tonne mit Rippen, Giebelfeld vorn und hinten
        m.extr(f1, bogen(a-.10, h, n, x, O_-.02), -6.10, 6.20, bevel=.03, seg=1, crease=50); k = (13, 7, 4)[lod]
        for i in range(k): z = -5.9+11.8*i/(k-1); m.extr('Cream' if i in (0, k-1) else f2, bogen(a-.04, h+.075, n, x, O_-.015), z-(.24 if i in (0, k-1) else .13), z+(.24 if i in (0, k-1) else .13), bevel=.045, seg=2, crease=50)
        for s in (-1, 1): zf = 6.16 if s > 0 else -6.07; m.extr('Putz', bogen(a-.32, h-.24, n, x, O_+.02), min(zf, zf+.10*s), max(zf, zf+.10*s), bevel=.02, seg=1, crease=50); [strebe(m, (x+.35*math.cos(q), O_+.10, zf+.10*s), (x+(a-.36)*math.cos(q), O_+(h-.27)*math.sin(q)**.82, zf+.10*s), .16, .12+.01*j, 'Holz2', Z) for j, q in enumerate((.42, 1.02, math.pi-1.02, math.pi-.42))]
        for i, (t, z, r) in enumerate(((.62, -2.6, (1.2, .55)), (.36, 2.4, (.9, .5)))):
            an = math.pi*t; p = (x+(a-.04)*math.cos(an), O_+(h+.07)*math.sin(an)**.82, z); N_ = norm((math.cos(an)*h, math.sin(an)*a, 0)); schnee(m, add(p, mul(N_, .03)), r, .15, i+int(a*3), Z, N_)
        # Tor: Fuehrungen, Haube, Sektionen (eigene Vertragsknoten)
        jx = -13.63 if id_ == 'Aircraft' else -23.92 if id_ == 'RobotLeft' else -31.30; b = 6.335 if id_ == 'Aircraft' else 3.425
        for s in (-1, 1):
            g = jx+s*(b+.065); wuerfel(m, 'Trim', (g-.045, 0, 6.29), (g+.045, 4.12, 6.61), .015, seg=1); wuerfel(m, 'Wood', (g+s*.0-.075, -.06, 6.60), (g+.075, 4.12, 6.68), .02, seg=1)
        wuerfel(m, 'Wood', (jx-b-.16, 4.07, 6.18), (jx+b+.16, 4.30, 6.66), .05, seg=3); wuerfel(m, 'Accent' if f1 != 'Paint' else 'Mustard', (jx-b-.10, 4.13, 6.64), (jx+b+.10, 4.24, 6.72), .025); zapfen(m, (jx-b, 4.09, 6.70), (jx+b, 4.09, 6.70), int(b*4), .10, int(a*7))
        for i in range(1, 7):
            m.use(f'{id_} nested door section {i}'); wuerfel(m, ('Mustard', 'Cream')[i % 2] if f1 != 'Mustard' else ('Tank', 'Cream')[i % 2], (-b, -.292, -.0165), (b, .292, .0165), .008, seg=1, cs=2)
            for s in (-1, 1): [m.tube('Steel', [(s*(b-.05), q, 0), (s*(b+.045), q, 0)], .012, 8) for q in (-.17, .17)]        # Laufrollen in den Schienen
            if i == 6: wuerfel(m, 'Rubber', (-b+.03, -.294, .012), (b-.03, -.235, .030), .006, seg=1); wuerfel(m, 'Accent', (-b*.72, -.20, .012), (b*.72, -.15, .026), .005, seg=1)
        m.use(R)
        for i, s in enumerate((-1, 1)): laterne(m, f'Laterne_{id_}_{i}', R, (jx+s*(b-.55), 4.62, 6.85), .62, i*2+a, Z, .06); m.tube('Trim', [(jx+s*(b-.55), 4.66, 6.18), (jx+s*(b-.55), 4.66, 6.88)], .035, 8)
    # Flugzeugbucht: laufender Propeller mit Fluegeln als Schild
    c = (-13.63, 5.06, 6.36); m.extr('Wood', circle(c[0], c[1], .98, 36), 6.20, 6.38, holes=[circle(c[0], c[1], .78, 30)], bevel=.04, seg=2); m.extr('Himmel', circle(c[0], c[1], .81, 30), 6.2, 6.31, bevel=.01, seg=1)
    for s in (-1, 1):
        for i, (l, y) in enumerate(((2.9, .22), (2.3, -.08), (1.65, -.36))): m.extr(('Tank', 'Mustard', 'Accent')[i], fillet([(s*.95, y-.13, .02), (s*l, y+.02, .10), (s*(l-.25), y+.17, .10), (s*.95, y+.15, .02)]), 6.24, 6.42-.03*i, (c[0], c[1], 0), X, Y, Z, bevel=.025, seg=2)
    m.node('Propeller', R, (c[0], c[1], 6.50)); m.ball('Accent', (0, 0, .05), (.17, .17, .22), 18, 10); m.tube('Trim', [(0, 0, -.24), (0, 0, .02)], .06, 12)
    for i in range(3):
        a = 2*math.pi*i/3; U = (math.cos(a), math.sin(a), 0); V_ = norm((-math.sin(a), math.cos(a), .35)); m.extr('Wood', fillet([(.10, -.06, .02), (.40, -.13, .08), (.70, -.09, .08), (.70, .07, .08), (.40, .11, .08), (.10, .06, .02)]), -.022, .022, (0, 0, 0), U, V_, norm(cross(U, V_)), bevel=.012, seg=2); m.extr('Cream', fillet([(.60, -.10, .02), (.715, -.08, .06), (.715, .06, .06), (.60, .085, .02)]), -.027, .027, (0, 0, 0), U, V_, norm(cross(U, V_)), bevel=.01, seg=1)
    dreht(m, 'Propeller', Z, -6); m.use(R)
    for i, (x, f, ph) in enumerate(((-23.92, 'Mustard', .1), (-31.39, 'Paint', .55))): roboterkopf(m, f'Robotergesicht_{i}', R, (x, 4.78, 6.365), .88, f, ph)
    # Lagerdaecher hinten: gestreifte Markisen ueber den Collider-freien Lagern
    for x in (-23.92, -31.30):
        o = (x-2.36, 4.02, -6.05); V_ = norm((0, 3.60-4.02, -5.12)); L_ = math.dist((0, 4.02, -6.05), (0, 3.60, -11.17)); N_ = norm(cross(V_, X)); N_ = N_ if N_[1] > 0 else mul(N_, -1); k = (8, 8, 4)[lod]; q = 4.72/k
        for s in (-1, 1): strebe(m, (x+s*2.20, 3.525, -5.7), (x+s*2.20, 3.525, -11.10), .16, .15, 'Wood', X); strebe(m, (x+s*2.20, 3.52, -11.0), (x+s*2.20, 3.60, -6.2), .10, .10, 'Holz2', X)
        strebe(m, (x-2.3, 3.50, -11.08), (x+2.3, 3.50, -11.08), .15, .13, 'Wood', Z)
        for i in range(k): f = ('Cream', 'Accent' if x > -30 else 'Tank')[i % 2]; m.extr(f, rect(i*q+.004, 0, (i+1)*q-.004, L_, .02, 1), -.035, .035+.02*(i % 2), o, X, V_, N_, bevel=.018, seg=2); u = (i+.5)*q; m.extr(f, fillet([(u-q/2+.004, .06, 0), (u-q/2+.004, -.16, .13), (u+q/2-.004, -.16, .13), (u+q/2-.004, .06, 0)]), 11.17, 11.23, (o[0], 3.60, 0), X, Y, (0, 0, -1), bevel=.012, seg=1)
        for s in (-1, 1): strebe(m, (x+s*2.20, 3.56, -6.3), (x+s*2.20, 3.92, -6.3), .14, .12, 'Wood', X)
        schnee(m, (x+.9, 3.94, -7.6), (.9, .5), .13, int(-x), X, N_)
    # Radarschuessel, Windsack, Wimpel und Kamin auf den Daechern
    m.lathe('Trim', [(0, 0), (.55, 0), (.50, .12), (.16, .20), (.13, 1.62), (0, 1.62)], (-9.6, 5.55, -3.9), Y, 24); m.node('Radar', R, (-9.6, 7.14, -3.9)); m.box('Trim', (0, .06, 0), (.34, .20, .30), .05); A = norm((0, .42, 1))
    m.lathe('Cream', [(0, .16), (.35, .19), (.75, .34), (1.02, .58), (1.06, .57), (.78, .28), (.36, .11), (0, .07)], (0, .20, 0), A, 34, 40); m.tube('Steel', [add((0, .20, 0), mul(A, .12)), add((0, .20, 0), mul(A, .82))], .035, 8); m.ball('Accent', add((0, .20, 0), mul(A, .86)), .10, 12, 8); ring(m, 'Tank', add((0, .20, 0), mul(A, .545)), A, 1.0, 1.085, .06, 34); dreht(m, 'Radar', Y, 1); m.use(R)
    y = 5.0; m.tube('Wood', [(-18.6, 4.4, -4.8), (-18.6, 8.2, -4.8)], .07, 10); m.ball('Brass', (-18.6, 8.26, -4.8), .12, 12, 8); e = R; p = (-18.6, 7.8, -4.8); r0 = .40
    for i in range(4):
        q = f'Windsack_{i}'; m.node(q, e, p); l, r1 = .52, r0*.82; k = (16, 10, 7)[lod]; m.lathe(('Accent', 'Cream')[i % 2], [(r0-.03, 0), (r0, 0), (r1, l+.02), (r1-.03, l+.02)], (.16 if i == 0 else 0, 0, 0), X, 18, 40); pendelt(m, q, Z, .05+.035*i, 4, -.9*i, -.10); e = q; p = (l+(.16 if i == 0 else 0), 0, 0); r0 = r1
        if i == 0: ring(m, 'Trim', (.13, 0, 0), X, .36, .43, .06, 18); m.tube('Trim', [(0, 0, 0), (.16, .39, 0)], .02, 6); m.tube('Trim', [(0, 0, 0), (.16, -.39, 0)], .02, 6)
    m.use(R); wimpel(m, 'Wimpel_0', R, (-27.62, 3.55, 5.7), 3.05, 1.4, 'Accent', 'Cream', .8); wimpel(m, 'Wimpel_1', R, (-20.27, 3.55, 5.7), 3.35, 1.4, 'Tank', 'Cream', 2.2)
    kamin(m, 'Rauch', R, -34.2, -4.4, 4.2, 6.7, 1.05)
    # Brennstoffkessel mit steigenden Blasen im Schauglas, frei hinter den Roboterplaetzen
    for j, (x, f) in enumerate(((-25.9, 'Tank'), (-33.2, 'Paint'))):
        y = feet[4+2*j]-.05; m.extr('Stone', rect(x-.75, -5.75, x+.75, -4.25, .14, 5), y, y+.32, (0, 0, 0), X, Z, Y, bevel=.05, seg=2); m.lathe(f, [(0, .30), (.50, .30), (.58, .38), (.58, 1.75), (.50, 2.02), (.28, 2.20), (0, 2.24)], (x, y, -5.0), Y, 34, 34)
        for h in (.55, 1.62): ring(m, 'Cream', (x, y+h, -5.0), Y, .57, .605, .09, 34, .008)
        m.tube('Copper', [(x, y+2.2, -5.0), (x, y+2.62, -5.0), (x+.95, y+2.62, -5.0), (x+.95, y+2.62, -5.92)], .062, 12, .16); handrad(m, (x-.10, y+1.98, -4.62), norm((0, .5, 1)), .15)
        m.extr('Trim', rect(-.17, .72, .17, 1.46, .10, 5), .50, .64, (x, y, -5.0), X, Y, Z, [rect(-.115, .775, .115, 1.405, .07, 4)], .012, 2); m.extr('TankDeep', rect(-.12, .77, .12, 1.41, .07, 4), .50, .585, (x, y, -5.0), X, Y, Z, bevel=.004, seg=1)
        for i in range(4):
            q = f'Kessel_{j}_Blase_{i}'; u = (-.05, .045, 0, .06)[i]; m.node(q, R, (x+u, y+.8, -4.385)); m.ball('Crystal', (0, 0, 0), .035+.006*(i % 2), 10, 6); zyklus(m, q, 'translation', lambda t: (x+u+.015*math.sin(12*t), y+.82+.54*t, -4.385), 4, i/4, 10); zyklus(m, q, 'scale', lambda t: (max(.001, min(1, 6*t, 6*(1-t))),)*3, 4, i/4, 10); m.use(R)
    # Werkzeugbank und Vorrat in den freien Rueckstreifen
    y = feet[2]-.02
    for x, z, s, f in ((-21.5, -5.35, .85, 'Wood'), (-21.55, -4.45, .6, 'Mustard'), (-29.0, -5.35, .9, 'Tank'), (-30.0, -5.45, .65, 'Wood')): kiste(m, x, y-(.1 if x < -27 else 0), z, s, .1*x, f)
    fass(m, -22.5, y, -5.4, .34, .92); fass(m, -30.75, y-.1, -5.35, .34, .92, 'Holz2'); kiste(m, -21.5, y+.838, -5.35, .5, .5, 'Tank')
    return spiegeln(m) if sp else m
def handrad(m, O, A, r):
    U = norm(cross(A, X)); V = cross(A, U); n = (18, 12, 8)[m.lod]; m.tube('Accent', [add(O, add(mul(U, r*math.cos(6.2832*i/n)), mul(V, r*math.sin(6.2832*i/n)))) for i in range(n)], r*.16, 8, closed=True); m.tube('Brass', [add(O, mul(A, -.16)), add(O, mul(A, .03))], .03, 8)
    for D in (U, V): m.tube('Accent', [add(O, mul(D, -r)), add(O, mul(D, r))], r*.11, 6)
if __name__ == '__main__':
    for v in (sys.argv[sys.argv.index('--nur')+1].split(',') if '--nur' in sys.argv else VAR):
        for l in ([int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else (0, 1, 2)):
            e = '' if l == 0 else f'_lod{l}'; export(hangar(l, v), os.path.join(HERE, f'hangar/hangar_{v}{e}.glb'), os.path.join(ALT, f'hangar/hangar_{v}{e}.glb'), **K)
