"""Gemeinsames Skelett aller Bewohner. Ruhelage: A-Haltung, alle Gelenke ohne Drehung. Nur die Bindelaengen unterscheiden sich je Figur."""
from kern import *
SEITEN = ((-1, 'L'), (1, 'R')); FINGER = ('Daumen', 'Zeige', 'Mittel', 'Ring', 'Klein')
# Hand im eigenen Rahmen (rechts): Ursprung Handgelenk, -Z Finger, +Y Daumenseite, Handflaeche nach -X. Gelenk1, Gelenk2, Spitze, Radien
HAND = dict(Daumen=((-.010, .026, -.026), (-.031, .046, -.060), (-.040, .052, -.090), .0150, .0135, .0118), Zeige=((0, .031, -.092), (-.003, .036, -.134), (-.009, .038, -.166), .0128, .0118, .0104),
            Mittel=((.002, .0095, -.098), (-.001, .0110, -.144), (-.008, .0115, -.180), .0130, .0120, .0106), Ring=((.001, -.0125, -.095), (-.002, -.0150, -.138), (-.009, -.0165, -.172), .0126, .0116, .0102), Klein=((-.001, -.0325, -.086), (-.004, -.0385, -.121), (-.010, -.0415, -.148), .0114, .0104, .0094))
GRIFF_POS = A([-.0345, .002, -.080]); GRIFF_NEIGUNG = 14.                         # Griffachse +Y, zur Fingerseite geneigt
def handrahmen(d, s, vorn=(0, 0, -1)):
    """Drehung: Handrahmen -> Welt, Finger entlang d, Daumen nach vorn"""
    z = -norm(d); y = A(vorn, float); y = norm(y-z*(y@z)); return np.stack([np.cross(y, z), y, z], 1)
class Skelett:
    def __init__(s, m):
        s.m = m; K = [('Wurzel', None, (0, 0, 0)), ('Huefte', 'Wurzel', (0, m['hy']+.05, .005)), ('Bauch', 'Huefte', (0, m['hy']+.15, .010)), ('Brust', 'Bauch', (0, m['sy']-.19, .015)), ('Hals', 'Brust', (0, m['sy']+.040, .018)), ('Kopf', 'Hals', (0, m['ky']-.115, .010))]
        k = m['ks']; s.kc = A([0, m['ky'], -.012]); f = lambda x, y, z: tuple(s.kc+k*A([x, y, z])); K += [('Kiefer', 'Kopf', f(0, -.040, .020))]
        for q, n in SEITEN: K += [(f'Mund_{n}', 'Kopf', f(q*.034, -.062, -.105)), (f'Braue_{n}', 'Kopf', f(q*.044, .052, -.105)), (f'Lid_{n}', 'Kopf', tuple(m['auge'][n]))]
        for q, n in SEITEN:
            S = A([q*m['sx'], m['sy'], .012]); w = math.radians(m.get('arm_grad', 45)); d1 = A([q*math.sin(w), -math.cos(w), .03]); d2 = A([q*math.sin(w), -math.cos(w), -.16]); E = S+norm(d1)*m['ao']; H = E+norm(d2)*m['au']; s.__dict__.update({f'arm{n}': (S, E, H)})
            K += [(f'Schulter_{n}', 'Brust', (q*.045, m['sy']-.008, .014)), (f'Oberarm_{n}', f'Schulter_{n}', S), (f'Unterarm_{n}', f'Oberarm_{n}', E), (f'Elle_{n}', f'Unterarm_{n}', E+(H-E)*.5), (f'Hand_{n}', f'Elle_{n}', H)]; R = handrahmen(norm(d2), q); s.__dict__[f'hand{n}'] = (H, R)
            for g in FINGER:
                for i in (0, 1): p = A(HAND[g][i])*m['hs']; p[0] *= q; K.append((f'{g}{i+1}_{n}', f'Hand_{n}' if i == 0 else f'{g}1_{n}', tuple(H+R@p)))
        for q, n in SEITEN:
            b = q*m['hx']; s.__dict__[f'bein{n}'] = tuple(A(v) for v in ((b, m['hy'], .008), (b+q*.004, m['kn'], -.006), (b+q*.006, m['fy'], .016), (b+q*.012, .026, -.098))); K += [(f'{t}_{n}', e, tuple(p)) for t, e, p in zip(('Schenkel', 'Schienbein', 'Fuss', 'Zehen'), ('Huefte', f'Schenkel_{n}', f'Schienbein_{n}', f'Fuss_{n}'), s.__dict__[f'bein{n}'])]
        s.namen = [k_[0] for k_ in K]; s.ix = {n: i for i, n in enumerate(s.namen)}; s.eltern = [-1 if k_[1] is None else s.ix[k_[1]] for k_ in K]; s.ruhe = A([k_[2] for k_ in K], float); s.n = len(K); s.griff = {}
        for q, n in SEITEN: g = GRIFF_POS*m['hs']; s.griff[n] = (A([g[0]*q, g[1], g[2]]), drehung((1, 0, 0), -math.radians(GRIFF_NEIGUNG)))
    def lokal(s, n, P): H, R = s.__dict__[f'hand{n}']; q = 1 if n == 'R' else -1; p = (P-H)@R/s.m['hs']; return p*A([q, 1, 1])          # Handrahmen, immer als rechte Hand
    # ---------------- Gewichte als Funktion des Ortes: uebereinanderliegende Kleidung verformt sich dadurch gleich
    def arm_anteil(s, P, n):
        S, E, H = s.__dict__[f'arm{n}']; q = 1 if n == 'R' else -1; m = s.m; d = norm(E-S); t = (P-S)@d; da = kapsel(P, S, H, .05); y = P[:, 1]; x = P[:, 0]*q
        rumpf = x-(m['sx']-.028-.10*np.clip((m['sy']-.05-y)/.25, 0, 1)*0); a = st(rumpf, -.022, .042)*st(t, -.045, .040)*st(x-(m['sx']-.018+.45*np.maximum(m['sy']-y, 0)), -.060, .028); fern = st(da, .115, .060); return a*np.maximum(fern, st(t, .06, .14)*st(da, .14, .10))
    def gewichte(s, P, art):
        W = np.zeros((len(P), s.n)); j = s.ix; y = P[:, 1]; x = P[:, 0]; m = s.m
        def zu(n, a): nonlocal W; W *= (1-a)[:, None]; W[:, j[n]] += a
        if art == 'kopf': W[:, j['Kopf']] = 1; return W
        W[:, j['Huefte']] = 1; r = s.ruhe
        if art in ('rumpf', 'alles', 'haut', 'kittel'):
            zu('Bauch', st(y, r[j['Bauch'], 1]-.055, r[j['Bauch'], 1]+.055)); zu('Brust', st(y, r[j['Brust'], 1]-.075, r[j['Brust'], 1]+.065)); zu('Hals', st(y, r[j['Hals'], 1]-.022, r[j['Hals'], 1]+.030)*st(np.abs(x), .115, .075)); zu('Kopf', st(y, r[j['Kopf'], 1]-.026, r[j['Kopf'], 1]+.022)*st(np.abs(x), .150, .110))
        for q, n in SEITEN:
            if art in ('rumpf', 'alles', 'kittel'):
                zu(f'Schulter_{n}', .65*st(q*x, .035, m['sx']*.8)*st(y, m['sy']-.17, m['sy']-.02)); a = s.arm_anteil(P, n); S, E, H = s.__dict__[f'arm{n}']
            elif art == f'arm_{n}': a = np.ones(len(P)); S, E, H = s.__dict__[f'arm{n}']
            else: a = None
            if a is not None:
                zu(f'Oberarm_{n}', a); d = norm(norm(E-S)+norm(H-E)); t = (P-E)@d; zu(f'Unterarm_{n}', a*st(t, -.045, .045)); d2 = norm(H-E); u = (P-E)@d2/laenge(H-E); zu(f'Elle_{n}', a*st(u, .22, .80)); zu(f'Hand_{n}', a*st((P-H)@d2, -.022, .016))
            if art in ('beine', 'alles', 'kittel'):
                Hf, Kn, Fu, Ze = s.__dict__[f'bein{n}']; b = .022 if art != 'kittel' else .085; sei = st(q*x, -b, b); hoch = Hf[1]+.050-y-.10*np.clip(np.abs(x)-.03, 0, .2); w = st(hoch, -.035, .125)*(.86 if art == 'kittel' else 1)*sei
                zu(f'Schenkel_{n}', np.minimum(1, w/np.maximum(1-W[:, j['Schenkel_L']]*(q > 0), 1e-6)) if art == 'kittel' else w)
                if art != 'kittel': zu(f'Schienbein_{n}', sei*st(Kn[1]-y, -.050, .050)); zu(f'Fuss_{n}', sei*st(Fu[1]+.012-y, -.030, .030)); zu(f'Zehen_{n}', sei*st(Ze[2]-P[:, 2], -.016, .020)*st(y, .14, .10))
            if art == f'hand_{n}':
                p = s.lokal(n, P); D = [vmin(kasten(p, (0, 0, -.055), (.013, .038, .040), .013), kapsel(p, (0, 0, .06), (0, 0, -.02), .02), .01)]; N = [f'Hand_{n}']
                for g in FINGER: a_, b_, c_, ra, rb, rc = HAND[g]; D += [kapsel(p, a_, b_, ra, rb), kapsel(p, b_, c_, rb, rc)]; N += [f'{g}1_{n}', f'{g}2_{n}']
                D = np.stack(D, 1); w = np.exp(-(D-D.min(1, keepdims=True))/.0030); w /= w.sum(1, keepdims=True); W[:] = 0; H, R = s.__dict__[f'hand{n}']; el = st(p[:, 2], -.016, .022); u = st(p[:, 2]*m['hs']/laenge(s.__dict__[f'arm{n}'][2]-s.__dict__[f'arm{n}'][1]), .20, .78)
                for k, g in enumerate(N): W[:, j[g]] += w[:, k]*(1-el)
                W[:, j[f'Elle_{n}']] += el*(1-u); W[:, j[f'Unterarm_{n}']] += el*u
        return W
    def gesicht(s, W, P, bart=1.):
        """Kiefer und Mundwinkel auf Kopfhaut oder Bart"""
        k = s.m['ks']; p = (P-s.kc)/k; j = s.ix; a = bart*st(-.064-p[:, 1], -.003, .010)*st(-p[:, 2], -.02, .05)*st(p[:, 1], -.150, -.115)
        W = W*(1-a)[:, None]; W[:, j['Kiefer']] += a
        for q, n in SEITEN: b = .75*np.exp(-((p[:, 0]-q*.036)**2+(p[:, 1]+.060)**2)/.017**2)*st(-p[:, 2], .04, .07); W = W*(1-b)[:, None]; W[:, j[f'Mund_{n}']] += b
        return W
def vier(W): o = np.argsort(-W, 1, kind='stable')[:, :4]; w = np.take_along_axis(W, o, 1); w[w < .012] = 0; w /= w.sum(1, keepdims=True); o[w == 0] = 0; return o, w
# ---------------------------------------------------------------- Haltung
def qR(q): x, y, z, w = q; return A([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])
def aus(m):
    t = np.trace(m); w = math.sqrt(max(0, 1+t))/2
    if w > .1: return A([(m[2, 1]-m[1, 2])/(4*w), (m[0, 2]-m[2, 0])/(4*w), (m[1, 0]-m[0, 1])/(4*w), w])
    i = int(np.argmax(np.diag(m))); j, k = (i+1) % 3, (i+2) % 3; r = math.sqrt(max(1e-12, 1+m[i, i]-m[j, j]-m[k, k])); q = np.zeros(4); q[i] = r/2; q[j] = (m[j, i]+m[i, j])/(2*r); q[k] = (m[k, i]+m[i, k])/(2*r); q[3] = (m[k, j]-m[j, k])/(2*r); return q
def eul(x=0, y=0, z=0):
    """x nicken (positiv = nach vorn unten), y drehen (positiv = nach links), z neigen (positiv = nach links kippen); erst Drehen"""
    return drehung((0, 1, 0), y)@drehung((1, 0, 0), -x)@drehung((0, 0, 1), z)
