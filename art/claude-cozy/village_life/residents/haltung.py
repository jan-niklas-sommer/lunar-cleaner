"""Haltungen: Vorwaertsrechnung, Bein- und Arm-IK, Griffe, Mimik. Alle Angaben in Figurkoordinaten (Fuesse auf y=0)."""
from skelett import *
sm = lambda x: x*x*(3-2*x)
sin = lambda t, p=0.: math.sin(TAU*(t+p))
def puls(t, m, b): return math.exp(-(((t-m+.5) % 1-.5)/b)**2)
def huegel(t, a, b, c, d):
    """0 -> 1 zwischen a und b, zurueck zwischen c und d"""
    f = lambda x, p, q: sm(min(1, max(0, (x-p)/(q-p)))); return f(t, a, b)*(1-f(t, c, d))
def weg(t, K):
    """ruhige Fahrt durch Stuetzpunkte [(t, wert, ...)], in jedem Punkt kurz verweilend; Zusatz 'v' = ohne Halt durchlaufen"""
    if t <= K[0][0]: return A(K[0][1], float)
    if t >= K[-1][0]: return A(K[-1][1], float)
    i = max(j for j in range(len(K)-1) if K[j][0] <= t); a, b = K[i], K[i+1]; h = b[0]-a[0]; u = (t-a[0])/h; p, q = A(a[1], float), A(b[1], float)
    def m(j):
        if len(K[j]) < 3 or j in (0, len(K)-1): return 0*p
        return (A(K[j+1][1], float)-A(K[j-1][1], float))/(K[j+1][0]-K[j-1][0])*(K[j][2] if isinstance(K[j][2], (int, float)) else 1.)
    return p*(1+2*u)*(1-u)**2+m(i)*h*u*(1-u)**2+q*u*u*(3-2*u)+m(i+1)*h*u*u*(u-1)
def rahmen(u, v): u = norm(u); w = norm(np.cross(u, v)); return np.stack([u, np.cross(w, u), w], 1)
def quer(d, o=(0, 1, 0)):
    """Drehung mit +Y entlang d; -Z moeglichst entlang o"""
    y = norm(d); z = -A(o, float); z = norm(z-y*(z@y)); return np.stack([np.cross(y, z), y, z], 1)
def misch_R(a, b, t):
    q, r = aus(a), aus(b); r = -r if q@r < 0 else r; w = q@r
    if w > .9995: s = q*(1-t)+r*t
    else: o = math.acos(min(1, w)); s = (math.sin((1-t)*o)*q+math.sin(t*o)*r)/math.sin(o)
    return qR(s/np.linalg.norm(s))
# ---------------------------------------------------------------- Griffe: Finger bis zum Stiel schliessen
_griff = {}
def griffwinkel(hs, r, neig=GRIFF_NEIGUNG, pos=None):
    """Beugung je Finger, sodass die Glieder den Stiel vom Radius r beruehren (rechter Handrahmen)"""
    k = (round(hs, 3), round(r, 4), neig, None if pos is None else tuple(np.round(pos, 4)))
    if k in _griff: return _griff[k]
    r = r/hs; g = GRIFF_POS if pos is None else A(pos, float); d = drehung((1, 0, 0), -math.radians(neig))@A([0, 1., 0]); W = {}; TT = np.linspace(0, 1, 7)[:, None]
    def ab(a, b): p = a*(1-TT)+b*TT-g; return laenge(p-(p@d)[:, None]*d)
    def y(a): return drehung((0, 1, 0), a)
    for f in FINGER[1:]:
        a, b, c, ra, rb, rc = HAND[f]; a, b, c = A(a), A(b), A(c); w1 = 0.; R_ = np.linspace(ra, rb, 7)*.96
        for w in np.arange(0, 1.62, .03):
            if (ab(a, a+y(w)@(b-a)) < r+R_).any(): break
            w1 = w
        w2 = 0.; e = a+y(w1)@(b-a); R_ = np.linspace(rb, rc, 7)*.96
        for w in np.arange(0, 1.75, .03):
            if (ab(e, e+y(w1+w)@(c-b))[2:] < (r+R_)[2:]).any(): break
            w2 = w
        W[f] = (w1, w2)
    a, b, c, ra, rb, rc = HAND['Daumen']; a, b, c = A(a), A(b), A(c); best = (9,)
    for w in np.arange(-.3, 1.2, .1):
        for z in np.arange(-1.5, .5, .1):
            R1 = drehung((0, 0, 1), 0)@y(w)@drehung((1, 0, 0), z); e = a+R1@(b-a); d1 = ab(a, e)-r-np.linspace(ra, rb, 7)
            if d1[2:].min() < -.003: continue
            for w2 in np.arange(0, 1.2, .1):
                s = e+R1@y(w2)@(c-b); d2 = ab(e, s)-r-np.linspace(rb, rc, 7); q = s-g; q = q-d*(q@d); ko = abs(d2[3:]).mean()*60+max(0, -d2.min())*400+.10*abs(w)+.22*abs(z)+.10*w2+.25*max(0, q[2]/.02+.2)+30*max(0, (s-g)@d-.075)+60*max(0, .035-(s-g)@d)
                if ko < best[0]: best = (ko, w, z, w2)
    W['Daumen'] = best[1:]; _griff[k] = W; return W
LOCKER = dict(Daumen=(.10, -.10, .15), Zeige=(.22, .30), Mittel=(.30, .38), Ring=(.36, .44), Klein=(.42, .46)); FLACH = dict(Daumen=(-.62, .30, -.15), Zeige=(.04, .06), Mittel=(.05, .08), Ring=(.06, .10), Klein=(.08, .12)); AUFLAGE = dict(Daumen=(-.55, .20, -.10), Zeige=(-.02, .16), Mittel=(-.03, .15), Ring=(-.02, .16), Klein=(.0, .18)); FAUST = dict(Daumen=(.6, -.5, .7), Zeige=(1.15, 1.35), Mittel=(1.2, 1.4), Ring=(1.2, 1.4), Klein=(1.2, 1.4)); ZEIGE = {**FAUST, 'Zeige': (.10, .15)}
def fmix(a, b, t): return {f: tuple((1-t)*x+t*y for x, y in zip(a[f], b[f])) for f in FINGER}
class Haltung:
    def __init__(h, s):
        h.s = s; h.R = [np.eye(3)]*s.n; h.t = np.zeros(3); h.v = {}; h.griff = {n: s.griff[n] for n in 'LR'}; h.fehler = 0.; h.wer = ''; h.G = None
        for n in 'LR': h.finger(n, LOCKER)
        h.lid = 0.; h.kiefer = 0.; h.lach = 0.; h.braue = 0.; h.bneig = 0.
    def d(h, n, x=0, y=0, z=0): i = h.s.ix[n]; h.R[i] = h.R[i]@eul(x, y, z); return h
    def rumpf(h, x=0, y=0, z=0):
        """Beugung auf Bauch und Brust verteilt"""
        h.d('Bauch', x*.5, y*.45, z*.5); h.d('Brust', x*.5, y*.55, z*.5)
    def kopf(h, x=0, y=0, z=0): h.d('Hals', x*.4, y*.4, z*.4); h.d('Kopf', x*.6, y*.6, z*.6)
    def welt(h):
        s = h.s; R, P = [None]*s.n, [None]*s.n
        for i, e in enumerate(s.eltern):
            if e < 0: R[i], P[i] = h.R[i], s.ruhe[i]; continue
            v = s.ruhe[i]-s.ruhe[e]; n = s.namen[i]; v = v+h.t if n == 'Huefte' else v+h.v[n] if n in h.v else v; R[i] = R[e]@h.R[i]; P[i] = P[e]+R[e]@v
        return R, P
    def kette(h, bis):
        """Weltlage eines Gelenks ohne die ganze Figur"""
        s = h.s; i = s.ix[bis]; K = []
        while i >= 0: K.append(i); i = s.eltern[i]
        R, P = np.eye(3), np.zeros(3)
        for i in K[::-1]:
            e = s.eltern[i]; v = s.ruhe[i]-(s.ruhe[e] if e >= 0 else 0); n = s.namen[i]; v = v+h.t if n == 'Huefte' else v; P = P+R@v; R = R@h.R[i]
        return R, P
    def _zwei(h, o, ziel, la, lb, pol, wer=''):
        d = ziel-o; l = np.linalg.norm(d); m = (la+lb)*.9985; h.wer = wer if l-m > h.fehler else h.wer; h.fehler = max(h.fehler, l-m); l = min(max(l, abs(la-lb)*1.05), m); d = norm(d); v = A(pol, float); v = norm(v-d*(v@d)); c = (la*la+l*l-lb*lb)/(2*la*l); return o+d*la*c+v*la*math.sqrt(max(0, 1-c*c)), o+d*l
    def fuss(h, n, x, z, gier=0., ferse=0., spitze=0., heb=0., knie=None, neig=0.):
        """setzt den Fuss: x, z = Lage unter dem Knoechel, ferse = Abrollwinkel ueber den Ballen, spitze = aufgestellte Fussspitze ueber der Ferse"""
        s = h.s; q = 1 if n == 'R' else -1; Hf, Kn, Fu, Ze = s.__dict__[f'bein{n}']; o = A([x, 0, z]); Y = drehung((0, 1, 0), -q*gier); u = lambda p: A([p[0]-Fu[0], p[1], p[2]-Fu[2]])
        if ferse >= 0 and spitze == 0: b = u(Ze); Rf = Y@drehung((1, 0, 0), -ferse); kn = o+Y@b+Rf@(u(Fu)-b)
        else: b = u(A([Fu[0], 0, Fu[2]+.066])); Rf = Y@drehung((1, 0, 0), spitze); kn = o+Y@b+Rf@(u(Fu)-b)
        kn = kn+A([0, heb, 0]); I = [s.ix[f'{t}_{n}'] for t in ('Schenkel', 'Schienbein', 'Fuss', 'Zehen')]; Re, Ph = h.kette('Huefte'); o_ = Ph+Re@(Hf-s.ruhe[s.ix['Huefte']]); a0, b0 = Kn-Hf, Fu-Kn; pol = Y@A(knie if knie is not None else (q*.10, 0, -1.)); k, e = h._zwei(o_, kn, laenge(a0), laenge(b0), pol, 'Bein_'+n); v0 = A([0, 0, -1.]); Ga = rahmen(k-o_, pol)@rahmen(a0, v0).T; Gb = rahmen(e-k, pol)@rahmen(b0, v0).T
        h.R[I[0]] = Re.T@Ga; h.R[I[1]] = Ga.T@Gb; h.R[I[2]] = Gb.T@Rf; h.R[I[3]] = Rf.T@Y@drehung((1, 0, 0), max(spitze, 0) if ferse <= 0 else 0) if ferse > 0 else np.eye(3); return h
    def stand(h, dx=0., breit=1., vz=(0, 0), gier=(.12, .12)):
        for (q, n), z, g in zip(SEITEN, vz, gier): h.fuss(n, h.s.__dict__[f'bein{n}'][2][0]*breit, h.s.__dict__[f'bein{n}'][2][2]+z, g)
    def finger(h, n, F):
        h.fing = getattr(h, 'fing', {}); h.fing[n] = F; s = h.s; q = 1 if n == 'R' else -1; H, Rh = s.__dict__[f'hand{n}']; k = lambda M: Rh@M@Rh.T; y = lambda a: drehung((0, 1, 0), q*a)
        for f in FINGER[1:]: h.R[s.ix[f'{f}1_{n}']] = k(y(F[f][0])); h.R[s.ix[f'{f}2_{n}']] = k(y(F[f][1]))
        w, z, w2 = F['Daumen']; h.R[s.ix[f'Daumen1_{n}']] = k(y(w)@drehung((1, 0, 0), z)); h.R[s.ix[f'Daumen2_{n}']] = k(y(w2)); return h
    def arm(h, n, ziel, Rh=None, pol=None, folg=1.):
        """Handgelenk auf ziel, Handrahmen Rh (Welt), pol = Richtung des Ellbogens. Schluesselbein geht mit."""
        s = h.s; q = 1 if n == 'R' else -1; S, E, H = s.__dict__[f'arm{n}']; _, Rr = s.__dict__[f'hand{n}']; ix = s.ix; L0 = h.R[ix[f'Elle_{n}']]@h.R[ix[f'Hand_{n}']]; h.R[ix[f'Schulter_{n}']] = np.eye(3); Rb, Pb = h.kette('Brust'); S0 = Pb+Rb@(S-s.ruhe[ix['Brust']]); ziel = A(ziel, float); r = Rb.T@(ziel-S0); l = laenge(r)/(laenge(E-S)+laenge(H-E)); r = r/laenge(r)
        if folg: h.R[ix[f'Schulter_{n}']] = drehung((0, 0, 1), q*folg*(.50*max(0, r[1]+.25)+.05*max(0, l-.8)*5))@drehung((0, 1, 0), q*folg*.42*max(0, -r[2]-.25)*min(1, l*1.1))
        Re, Pe = h.kette(f'Schulter_{n}'); o = Pe+Re@(S-s.ruhe[ix[f'Schulter_{n}']]); auto = isinstance(pol, float); pol = Rb@(rahmen(Rb.T@norm(ziel-o), A([1., 0, 0]))@rahmen(A([0, -1., 0]), A([1., 0, 0])).T@A([q*pol, 0, 1.]) if auto else A(pol if pol is not None else (q*.45, -.35, .8), float)); k, e = h._zwei(o, ziel, laenge(E-S), laenge(H-E), pol, 'Arm_'+n); v0 = A([0, 0, 1.]); Ga = rahmen(k-o, pol)@rahmen(E-S, v0).T; Gb = rahmen(e-k, pol)@rahmen(H-E, v0).T; u = norm(H-E)
        def teilen(L): Q = aus(L); w = 2*math.atan2(Q[:3]@u, Q[3]); w = (w+math.pi) % TAU-math.pi; return w, drehung(u, -w)@L
        if isinstance(Rh, tuple): (wa, Wa), (wb, Wb) = teilen(L0), teilen(Gb.T@A(Rh[0])@Rr.T); e_ = Rh[1]; hin = math.radians(Rh[2]) if len(Rh) > 2 else 0.; wb = (wb-hin+math.pi) % TAU-math.pi+hin; tw = wa*(1-e_)+wb*e_; L = drehung(u, tw)@misch_R(Wa, Wb, e_)            # Uebergang in Unterarmkoordinaten: Drehung laeuft nie rueckwaerts herum
        else: L = np.eye(3) if Rh is None else Gb.T@A(Rh)@Rr.T; tw = teilen(L)[0]
        h.R[ix[f'Oberarm_{n}']] = Re.T@Ga; h.R[ix[f'Unterarm_{n}']] = Ga.T@Gb; T = drehung(u, tw*.62); h.R[ix[f'Elle_{n}']] = T; h.R[ix[f'Hand_{n}']] = T.T@L; h.dreh = getattr(h, 'dreh', {}); h.dreh[n] = (tw, 2*math.acos(min(1, abs(aus(drehung(u, -tw)@L)[3])))); return h
    def haengen(h, n, seit=.10, vor=.05, beug=.30, dreh=0., pol=None):
        """lockerer Arm: seitliche und vordere Auslenkung des Oberarms, Beugung des Ellbogens (Bogenmass), relativ zum Brustkorb"""
        s = h.s; q = 1 if n == 'R' else -1; S, E, H = s.__dict__[f'arm{n}']; Rb, Pb = h.kette('Brust'); u = lambda se, vo: A([q*math.sin(se), -math.cos(se)*math.cos(vo), -math.cos(se)*math.sin(vo)]); w = s.m.get('weit', 0.); a = u(seit+w, vor)*laenge(E-S); b = u(seit*.35+w, vor+beug)*laenge(H-E); Rh = None
        z = Pb+Rb@(S-s.ruhe[s.ix['Brust']]+a+b); h.arm(n, z, None, pol or (q*.35, 0, 1.), folg=.0)
        if dreh: _, Rr = s.__dict__[f'hand{n}']; u_ = norm(H-E); h.R[s.ix[f'Elle_{n}']] = drehung(u_, q*dreh*.5); h.R[s.ix[f'Hand_{n}']] = h.R[s.ix[f'Hand_{n}']]@drehung(u_, q*dreh*.5)
        return h
    def halten(h, n, pos, Rp, r, pol=None, frei=False, neig=None, gpos=None, setzen=True, kraft=1.):
        """Hand greift einen Stiel: pos = Punkt auf der Stielachse, Rp = Drehung des Stiels (+Y = Daumenseite). frei: Hand dreht sich passend zum Unterarm um den Stiel"""
        s = h.s; q = 1 if n == 'R' else -1; hs = s.m['hs']; ne = GRIFF_NEIGUNG if neig is None else neig; g = (GRIFF_POS if gpos is None else A(gpos, float))*hs*A([q, 1, 1]); Rg = drehung((1, 0, 0), -math.radians(ne)); pos = A(pos, float)
        if frei:
            y = Rp[:, 1]; Rb, Pb = h.kette('Brust'); S = Pb+Rb@(s.__dict__[f'arm{n}'][0]-s.ruhe[s.ix['Brust']]); ell = S+Rb@(norm(pol if pol is not None and not isinstance(pol, float) else (q*.45, -.35, .8))*A([1, 1, 1]))*.16+A([0, -.10, 0])
            for _ in range(3): v = pos-ell; Rp2 = quer(y, v); w = pos-(Rp2@Rg.T)@g; h.arm(n, w, Rp2@Rg.T, pol); ell = h.kette(f'Unterarm_{n}')[1]
            Rp = Rp2
        Rh = Rp@Rg.T; h.arm(n, pos-Rh@g, Rh, pol)
        W = griffwinkel(hs, r, ne, None if gpos is None else gpos); h.finger(n, W if kraft == 1 else fmix(LOCKER, W, kraft))
        if setzen: h.griff[n] = (g, Rg)
        return h
    def griff_welt(h, n): R, P = h.kette(f'Hand_{n}'); _, Rr = h.s.__dict__[f'hand{n}']; p, Rg = h.griff[n]; Rh = R@Rr; return P+Rh@p, Rh@Rg
    def griff_lage(h, n, pos, Rp): R, P = h.kette(f'Hand_{n}'); _, Rr = h.s.__dict__[f'hand{n}']; Rh = R@Rr; h.griff[n] = (Rh.T@(A(pos, float)-P), Rh.T@Rp)
    def fertig(h):
        """Mimik auf Gelenke umlegen"""
        s = h.s; m = s.m; k = m['ks']; h.d('Kiefer', h.kiefer*.42); h.v['Kiefer'] = A([0, -.004*k*h.kiefer, 0])
        for q, n in SEITEN: h.v[f'Mund_{n}'] = k*A([q*.0055*h.lach, .0050*h.lach-.003*h.kiefer, .003*h.lach]); h.v[f'Braue_{n}'] = k*A([0, .0075*h.braue, 0]); h.R[s.ix[f'Braue_{n}']] = drehung((0, 0, 1), q*h.bneig); R = drehung((0, 1, 0), -q*.20); h.R[s.ix[f'Lid_{n}']] = R@drehung((1, 0, 0), -math.radians(m.get('lid', 40)+58)*min(1, max(0, h.lid)))@R.T
        h.G = h.welt(); return h
def haut_netz(s, r, h):
    """verformte Punkte des Netzes r (P, J, G) in Haltung h"""
    R, P = h.G; M = np.stack(R); t = np.stack(P)-np.einsum('nij,nj->ni', M, s.ruhe); J, G = r['J'], r['G']; return sum(G[:, k:k+1]*(np.einsum('nij,nj->ni', M[J[:, k]], r['P'])+t[J[:, k]]) for k in range(4))
