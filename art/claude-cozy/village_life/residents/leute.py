"""Formen der Bewohner. Jede Figur ist eine Liste von Teilen: eigenes Feld, eigener Stoff, eigene Netzweite."""
from skelett import *
from stoffe import *
class Teil:
    def __init__(s, name, farbe, gew, feld=None, box=None, h=None, netz=None, dichte=1., anteil=1., starr=False, decke=True, raus=.006, backlage=None, grob=None): s.__dict__.update(grob=grob, backlage=backlage, name=name, farbe=farbe, gew=gew, feld=feld, box=box, h=h, netz=netz, dichte=dichte, anteil=anteil, starr=starr, decke=decke, raus=raus)
def auf(f, P, r, t0=-.12, t1=.25, n=60):
    """schiebt Punkte entlang r (von aussen kommend) auf die Flaeche f=0"""
    P = np.atleast_2d(A(P, float)); r = np.broadcast_to(norm(r), P.shape); a, b = np.full(len(P), t0), np.full(len(P), t1); T = np.linspace(t1, t0, n); D = np.stack([f(P+r*t) for t in T], 1); k = np.argmax(D < 0, 1); k = np.where((D < 0).any(1), np.maximum(k, 1), 1); a, b = T[k], T[k-1]
    for _ in range(22): c = (a+b)/2; d = f(P+r*c[:, None]); a, b = np.where(d < 0, c, a), np.where(d < 0, b, c)
    return P+r*a[:, None]
class Figur:
    HAND = HAND
    def __init__(s, name, m):
        s.name = name; s.m = m; m['auge'] = dict(L=(0, 0, 0), R=(0, 0, 0)); s.s = Skelett(m); k = m['ks']; r = m['ar']
        for q, n in SEITEN: p = auf(s.kopf, s.s.kc+k*A([q*m['ax'], m['ay'], 0]), (0, 0, -1), 0, .25)[0]; m['auge'][n] = (p[0], p[1], p[2]+r[1]*.60)
        s.s = Skelett(m); s.teile = []; s.bau()
    # ---------------- Koerperformen
    def kopf(s, P):
        m = s.m; k = m['ks']; p = (P-s.s.kc)/k; q = p*A([1, 1, 1]); q[:, 0] = np.abs(q[:, 0]); g = m.get('gesicht', {}); w = g.get('wange', 1.); b = g.get('breit', 1.)
        d = ver(.045, ei(q, (0, .012, .004), (.112*b, .124, .118)), ei(q, (0, -.062, -.018), (.086*b, .070*g.get('kinn', 1), .088))); d = vmin(d, ei(q, (.050*b, -.046, -.064), (.042*w, .036*w, .036*w)), .035); d = vmin(d, ei(q, (0, -.104, -.070), (.030, .022, .026)), .035)
        d = vmin(d, kapsel(q, (.018, .036, -.106), (.060, .038, -.088), .012, .010), .030); d = vmax(d, -ei(q, (m['ax'], m['ay'], -.142), (.026, .024, .018)), .022)
        n = g.get('nase', 1.); d = vmin(d, kapsel(q, (0, .010, -.108), (0, -.020, -.124), .009, .014*n), .022); d = vmin(d, ei(q, (0, -.026, -.128), (.0215*n, .0185*n, .0215*n)), .012); d = vmin(d, ei(q, (.0135*n, -.030, -.118), (.0115*n, .0105*n, .012*n)), .010)
        o = drehung((0, 1, 0), -.35); d = vmin(d, ei(q, (.114*b, -.012, .012), (.012, .034, .024), o), .010); d = vmax(d, -ei(q, (.127*b, -.010, .004), (.0085, .021, .013), o), .010); d = d*k; r = s.s.ruhe; j = s.s.ix
        return vmin(d, kapsel(P, (0, s.s.kc[1]-.085*k, .008), (0, m['sy']+.005, .024), m['hals'], m['hals']*1.12), .030)
    def arm(s, P, n, r0, r1, r2): S, E, H = s.s.__dict__[f'arm{n}']; return vmin(kapsel(P, S, E, r0, r1), kapsel(P, E, H, r1, r2), .03)
    def hand(s, P, n, aermel=.55):
        """Hand mit fuenf Fingern und Unterarm als eine Haut"""
        m = s.m; p = s.s.lokal(n, P); d = vmin(kasten(p, (.001, .000, -.052), (.0145, .0385, .046), .0142), ei(p, (-.008, .026, -.040), (.017, .021, .034)), .016); d = vmin(d, ei(p, (-.007, -.026, -.050), (.014, .016, .034)), .014)
        for g in FINGER:
            a, b, c, ra, rb, rc = HAND[g]; f = vmin(kapsel(p, a, b, ra, rb*1.02), kapsel(p, b, c, rb*1.02, rc), .006); f = vmin(f, ei(p, tuple(A(b)+A([.002, 0, 0])), (rb*1.10, rb*1.06, rb*1.05)), .006) if g != 'Daumen' else f; w = norm(A(c)-A(b)); no = A(c)+w*rc*.05; d = vmin(d, f, .014 if g == 'Daumen' else .0065)
        d = vmin(d, ei(p, (0, 0, .012), (.0195, .0262, .040)), .024)*m['hs']; S, E, H = s.s.__dict__[f'arm{n}']; return vmin(d, kapsel(P, E+(H-E)*aermel, H, m['ur'], m['ur']*.74), .02)
    def rumpf(s, P, dick=0.):
        m = s.m; r = m['rumpf']; d = ver(.075, ei(P, (0, r['b'][0], r['b'][1]), A(r['b'][2:])+dick), ei(P, (0, r['t'][0], r['t'][1]), A(r['t'][2:])+dick), ei(P, (0, r['p'][0], r['p'][1]), A(r['p'][2:])+dick)); y = m['sy']
        return vmin(d, ver(.03, *[kapsel(P, (q*.03, y+.028, .018), (q*m['sx']*.97, y-.010, .012), .052+dick, m['or']-.002+dick) for q, _ in SEITEN]), .055)
    def beine(s, P, dick, rs, unten=None):
        m = s.m; O = []
        for q, n in SEITEN: Hf, K, F, Z = s.s.__dict__[f'bein{n}']; u = F if unten is None else K+(F-K)*unten; O.append(vmin(kapsel(P, Hf+A([q*.002, .01, .004]), K, rs[0]+dick, rs[1]+dick), kapsel(P, K, u, rs[1]+dick, rs[2]+dick), .03))
        return vmin(vmin(O[0], O[1], .016), ei(P, (0, m['hy']+.045, .010), A(m['becken'])+dick), .055)
    def stiefel(s, P, n, schaft, rs, breit=1.):
        """Lederstiefel mit Rahmensohle; schaft = Oberkante"""
        q = 1 if n == 'R' else -1; H, K, F, Z = s.s.__dict__[f'bein{n}']; p = P-A([F[0], 0, 0]); p = p*A([q, 1, 1]); w = math.radians(5); c, si = math.cos(w), math.sin(w); x = p[:, 0]*c+p[:, 2]*si; z = -p[:, 0]*si+p[:, 2]*c; p = np.stack([x/breit, p[:, 1], z], 1)
        d = ver(.045, ei(p, (0, .054, -.098), (.052, .050, .072)), ei(p, (0, .066, .030), (.046, .062, .052)), kapsel(p, (0, .085, -.060), (0, .110, .010), .040, .046)); d = vmin(d, kapsel(p, (0, .10, .014), (0, schaft-rs*.2, .012), .047, rs), .035); d = vmax(d, p[:, 1]-schaft, .012); d = vmax(d, -kapsel(p, (0, schaft-.03, .012), (0, schaft+.10, .012), rs-.014), .008)
        u = vmin(kapsel(p*A([1, 0, 1]), (0, 0, -.106), (0, 0, .040), .0560, .0470), kapsel(p*A([1, 0, 1]), (.004, 0, -.080), (.002, 0, -.112), .058, .052), .02); so = lambda e, a, b, r: vmax(u-e, np.maximum(a-p[:, 1], p[:, 1]-b), r); absatz = -vmin(np.abs(p[:, 2]+.008)-.012, p[:, 1]*3-.0, .002)
        d = vmax(vmin(d, so(.0005, .018, .034, .006), .004), .010-p[:, 1], .003); sohle = so(.005, .0, .026, .010); sohle = vmax(sohle, -kasten(p, (0, 0, -.012), (.1, .009, .022), .005), .006); return vmin(d, sohle, .0025)
    # ---------------- Gesichtsteile
    def gesicht(s, haar, lippe='8E3B34', brauen=(1., 0.)):
        m = s.m; k = m['ks']; F = s; ax, ay = m['ax'], m['ay']; rb, rh = m['ar']; kc = s.s.kc
        for q, n in SEITEN:
            c = A(m['auge'][n]); R = drehung((0, 1, 0), -q*.20)
            def fa(P, N, c=c, q=q, R=R):
                p = (P-c)@R; y = p[:, 1]/rh; x = p[:, 0]/rb; C = voll(P, '24150F'); C = misch(C, m.get('iris', '6B4324'), .85*st(-y, -.10, .85)*st(1.05-np.hypot(x*.9, y+.1), 0, .5)); g = np.hypot((x+.30)/.34, (y-.42)/.27); g2 = np.hypot((x-.28)/.17, (y+.42)/.13); C = misch(C, 'FFFDF6', st(1-g, -.10, .10)); C = misch(C, 'E9D3B4', .75*st(1-g2, -.2, .2)); return C, 0*x, .10+0*x
            s.teile.append(Teil(f'Auge_{n}', fa, 'Kopf', netz=kugel(c, (rb, rh, rh), 26, 16, R), dichte=3.2, starr=True, decke=False))
            def lid(P, c=c, R=R, q=q):
                p = (P-c)@R; o = ei(p, (0, 0, 0), (rb+.0042, rh+.0042, rh+.0042)); i = ei(p, (0, 0, 0), (rb+.0014, rh+.0014, rh+.0014)); w = math.radians(m.get('lid', 40)); return vmax(vmax(o, -i, .0008), -(p[:, 1]*math.cos(w)+p[:, 2]*math.sin(w))+0*o, .0012)
            def lf(P, N, c=c, R=R): p = (P-c)@R; w = math.radians(m.get('lid', 40)); C, h, r = haut_farbe(F, P, N, m, *m['haut']); return misch(misch(C, m['haut'][1], .22+0*r), '3A221A', st(.0042-(p[:, 1]*math.cos(w)+p[:, 2]*math.sin(w)), -.0010, .0010)), h*0, r
            e = rh+.008; s.teile.append(Teil(f'Lid_{n}', lf, f'Lid_{n}', feld=lid, box=(c-e, c+e), h=.0016, dichte=1.8, starr=True, decke=False, anteil=.34))
            B = [auf(s.kopf, kc+k*A([q*x, y+brauen[1]*(x-.044), 0]), (0, 0, -1), 0, .25)[0] for x, y in ((.022, .0475), (.034, .0535), (.046, .0555), (.058, .0530), (.069, .0460))]; b0 = brauen[0]; rr = [.0050*b0*k, .0066*b0*k, .0066*b0*k, .0054*b0*k, .0030*b0*k]
            bf = lambda P, B=B, rr=rr: ver(.004, *[kapsel(P, B[i], B[i+1], rr[i], rr[i+1]) for i in range(4)])-.0006*np.sin(P[:, 0]*900+P[:, 1]*500)
            s.teile.append(Teil(f'Braue_{n}', haar, f'Braue_{n}', feld=bf, box=(np.min(B, 0)-.012, np.max(B, 0)+.012), h=.0026, dichte=1.5, starr=True, decke=False, anteil=.22))
        # Mund: Flaeche knapp vor der Haut, Oberrand am Kopf, Unterrand am Kiefer; in Ruhe eine laechelnde Linie
        y0, w0 = m.get('mund', (-.066, .032)); U = np.linspace(-1, 1, 21); V = np.linspace(0, 1, 7); G = []; W = []; L = m.get('laecheln', .011)
        vor = m.get('mundvor', .0016); mf = m.get('mundfeld', s.kopf)
        for v in V:
            for u in U: h = .0042*(1-abs(u)**2.2)+.0004; G.append(kc+k*A([u*w0, y0+L*u*u+h*(.5-v)*1.0, 0])); W.append((u, v))
        G = auf(mf, A(G), (0, 0, -1), 0, .25)-A([0, 0, 1])*vor; W = A(W); G[:, 2] -= .0010*np.sin(np.pi*W[:, 1])*(1-W[:, 0]**2); nu = len(U); T = [t for i in range(len(V)-1) for j in range(nu-1) for a, b, c, d in ((i*nu+j, i*nu+j+1, (i+1)*nu+j+1, (i+1)*nu+j),) for t in ((a, b, c), (a, c, d))]; Nn = np.tile([0, 0, -1.], (len(G), 1)); netz = richten(G, Nn, A(T)); s.mund_uv = W
        def mg(P, N=None):
            i = np.argmin(((P[:, None]-G[None])**2).sum(-1), 1); u, v = W[i, 0], W[i, 1]; X = np.zeros((len(P), s.s.n)); j = s.s.ix; e = np.abs(u)**3*.92; X[:, j['Kopf']] = (1-e)*(1-v); X[:, j['Kiefer']] = (1-e)*v
            for q, n in SEITEN: X[:, j[f'Mund_{n}']] += e*(q*u > 0)
            return X
        def lage(P): i = np.argmin(((P[:, None]-G[None])**2).sum(-1), 1); return A([[-W[j, 0]*w0*k*1.15, -W[j, 1]*.026*k, 0] for j in i])   # Atlas und Farbe sehen den geoeffneten Mund
        def mfarbe(P, N):
            u, v = -P[:, 0]/(w0*k*1.15), -P[:, 1]/(.026*k); C = voll(P, '4E1719'); C = misch(C, 'C4605A', st(v+.25*u*u, .66, .80)); C = misch(C, 'FFF4E2', st(.34-.10*u*u-v, -.02, .02)*st(.80-np.abs(u), 0, .03)*m.get('zaehne', 1)); C = misch(C, lippe, st(.05-v, 0, .03)); C = misch(C, lippe, st(v, .93, .97)); return C, 0*u, .40+0*u
        s.teile.append(Teil('Mund', mfarbe, mg, netz=netz, dichte=2.2, decke=False, backlage=lage))
    def koerperteil(s, name, farbe, art, feld, box, h, **k): s.teile.append(Teil(name, farbe, art, feld=feld, box=box, h=h, **k))
    def auflage(s, feld, name, farbe, art, pfad, breite, dicke, n=60, zu=False, richtung=None, tief=.0015, dichte=1.2, starr=False):
        """Band auf einer Flaeche: pfad = Punkte nahe der Flaeche, dicht nachgezogen"""
        Q = A(pfad, float); t = np.linspace(0, len(Q)-(0 if zu else 1), n, endpoint=not zu); i = np.floor(t).astype(int); f = (t-i)[:, None]; m = len(Q); g = lambda k: Q[k % m] if zu else Q[np.clip(k, 0, m-1)]; a, b, c, d = g(i-1), g(i), g(i+1), g(i+2); X = .5*(2*b+(c-a)*f+(2*a-5*b+4*c-d)*f**2+(3*b-a-3*c+d)*f**3)
        for _ in range(12): X = X-grad(feld, X, .003)*np.clip(feld(X), -.02, .02)[:, None]
        N = grad(feld, X, .006); X = X-N*tief; s.teile.append(Teil(name, farbe, art, netz=band(X, N, breite, dicke+tief, zu), dichte=dichte, starr=starr, decke=False)); return X, N
    def knopf(s, name, p, n, r, farbe, art, h=.006): s.teile.append(Teil(name, farbe, art, netz=dreh([(0, -.002), (r*.96, -.002), (r, h*.45), (r*.86, h), (r*.55, h*.8), (0, h*.72)], p, n, 14), starr=True, decke=False, dichte=1.3))
    def bau(s): BAU[s.name](s)
# ---------------------------------------------------------------- gemeinsame Bausteine der Kleidung
def koord(F, P, R=.17):
    """Stoffkoordinaten von Hemd, Pulli, Jacke: Rumpf um die Hochachse, Aermel um den Arm. u 0..1 rundum, v in m, arm 0/1, Naht"""
    u, v = um(P, (0, 0, .01), (0, 1, .01)); arm = np.zeros(len(P)); na = np.full(len(P), 1.); gr = np.full(len(P), .5)
    for q, n in SEITEN:
        S, E, H = F.s.__dict__[f'arm{n}']; a = .5+(P[:, 0]*q-(F.m['sx']-.018+.45*np.maximum(F.m['sy']-P[:, 1], -.02)))/.16; m = a > .5; ua, va = um(P, S, H); u = np.where(m, ua, u); v = np.where(m, va, v); arm = np.where(m, 1., arm); e = np.abs(a-.5); na = np.minimum(na, e)
    return u, v, arm, st(.10-na, 0, .10)
def gurt(F, name, feld, pts, breite, dicke, farbe, art, **k): return F.auflage(feld, name, farbe, art, pts, breite, dicke, **k)
def tasche(feld, c, h, dicke, r=.012, R=None): return lambda P: vmax(vmax(feld(P)-dicke, kasten(P, c, h, r, R), .006), -feld(P)-.006, .002)
def kragen(F, P, yo, yu, r0, weit, spitz=.05, offen=.35, dicke=.0058):
    """umgelegter Hemdkragen: kegelige Schale mit zwei Spitzen"""
    x, z = P[:, 0], P[:, 2]-.020; y = P[:, 1]; w = np.abs(np.arctan2(x, -z)); s = np.hypot(x*.96, z*1.02)-(r0+weit*(yo-y)); un = yu-spitz*np.exp(-((w-.42)/.26)**2); return vmax(vmax(np.abs(s)-dicke, np.maximum(y-yo, (un-y)*.45), .004), offen*(yo+.012-y)+.004-np.abs(x)-.3*st(z, -.06, .02), .004)
def strang_haar(p, f=70, t=.0035):
    w = np.arctan2(p[:, 0], -p[:, 2]); return t*(np.sin(w*f*.35+9*p[:, 1]+2.2*rauschen(p, 14, 3))*.6+.5*rauschen(p*A([1, .28, 1]), f, 5))
def haarfarbe(F, a, b, c=None):
    def f(P, N):
        p = (P-F.s.kc)/F.m['ks']; w = np.arctan2(p[:, 0], -p[:, 2]); s = np.sin(w*62+26*p[:, 1]+5*rauschen(p, 18, 3)); g = rauschen(p*A([1, .22, 1]), 120, 6); C = voll(P, a); C = misch(C, b, .55*st(s+.6*g, -.3, 1.1)); C = misch(C, c or b, .35*st(N[:, 1], .2, .9)); return fleck(P, C, .05), .0011*(s*.5+.8*g), .72+0*s
    return f
def sohle_leder(F, n, c, sohle='3A2C25', rahmen='D9B98A', kappe=None, lack=False):
    def f(P, N):
        y = P[:, 1]; Fu = F.s.__dict__[f'bein{n}'][2]; z = P[:, 2]-Fu[2]*0; C, h, r = leder(P, c); r = r*(.55 if lack else 1)
        if kappe: g = z+.112+.35*np.maximum(P[:, 1]-.06, 0)-.25*np.abs(P[:, 0]-Fu[0])**1.0; C = misch(C, kappe, st(-g, -.002, .002)); h = h-.0012*naht(g, .0022); C = misch(C, 'E8D2A8', .55*naht(g-.0055, .0011)*(np.sin(P[:, 0]*900) > 0))
        C = misch(C, rahmen, st(.0278-y, -.0012, .0012)*st(y, .0150, .0170)); C = misch(C, sohle, st(.0165-y, -.0012, .0012)); h = h-.0012*naht(y-.0278, .0018)+np.where(y < .0165, .0008*np.sin(np.arctan2(P[:, 0]-Fu[0], z+.03)*60), 0); C = C*(1-.18*st(.075-y, 0, .06))[:, None]; return C, h, np.where(y < .0165, .85, r)
    return f
def schnuerung(F, n, feld, y0, y1, reihen, farbe, zv=-.10):
    q = 1 if n == 'R' else -1; Fu = F.s.__dict__[f'bein{n}'][2]; x0 = Fu[0]
    for i in range(reihen):
        t = i/(reihen-1); y = y0+(y1-y0)*t; z = -.115+.085*t**.8; w = .016+.004*t; p = [(x0-w, y-.004, z), (x0-w*.4, y, z-.006), (x0+w*.4, y+.003, z-.006), (x0+w, y+.007, z)]
        F.auflage(feld, f'Schnur{i}_{n}', farbe, 'alles', p, .0085, .0052, n=9, tief=.0002, dichte=.8)
        for s_ in (-1, 1): F.auflage(feld, f'Oese{i}{s_}_{n}', lambda P, N: (voll(P, 'C79A4B'), 0*P[:, 0], .35+0*P[:, 0]), 'alles', [(x0+s_*w-.003, y+.001*s_, z), (x0+s_*w+.003, y+.001*s_, z)], .007, .003, n=3, tief=.001, dichte=.6)
    a = A([x0, y1+.012, -.036])
    for s_ in (-1, 1): F.auflage(feld, f'Schleife{s_}_{n}', farbe, 'alles', [a+A([s_*.002, 0, -.004]), a+A([s_*.016, .008, -.004]), a+A([s_*.027, .000, 0]), a+A([s_*.018, -.010, -.002]), a+A([s_*.004, -.003, -.004])], .006, .0045, n=14, tief=.0005, dichte=.8)
MESSING = lambda P, N: (fleck(P, voll(P, 'D2A24C'), .06), 0*P[:, 0], .34+0*P[:, 0]); HOLZKNOPF = lambda c: (lambda P, N: (fleck(P, voll(P, c), .10), 0*P[:, 0], .5+0*P[:, 0]))
def LEDERBAND(c, b=None):
    def f(P, N): C, h, r = leder(P, c); return C, h, r
    return f
def falten(P, a, b, r, n, tief):
    """weiche Stoffwuelste quer zur Achse, innen staerker"""
    u, v = um(P, a, b); L = laenge(A(b)-A(a)); return -tief*st(v, 0, L*.15)*st(L-v, 0, L*.15)*(.5+.5*np.sin(v/L*TAU*n+1.7*np.sin(u*TAU)))*(.55+.45*np.cos(u*TAU))
# ---------------------------------------------------------------- Holzhacker
MASSE = {}
MASSE['holzhacker'] = dict(weit=.08, axtvor=(-.05, .03, -.08), axtpol=1.6, angel=(-.07, 0, -.06), angelsitz=(-.05, 0, 0), titel='Holzhacker', ks=1.13, ky=1.530, sy=1.275, sx=.198, hy=.830, hx=.106, kn=.475, fy=.098, ao=.262, au=.232, hs=1.14, hals=.066, ur=.044, ax=.0440, ay=.006, ar=(.0165, .0235), lid=48, iris='7A5230', haut=('E9B48E', 'D9745A', 'B4574B'), gesicht=dict(nase=1.22, breit=1.04, wange=1.06), mund=(-.0700, .030), mundvor=.0022, zaehne=1,
    rumpf=dict(b=(1.160, .018, .208, .175, .152), t=(1.030, -.016, .194, .170, .168), p=(.915, .004, .166, .110, .134)), becken=(.184, .112, .156), **{'or': .078})
def bau_holzhacker(F):
    m = F.m; s = F.s; kc, k = s.kc, m['ks']; K = lambda P: (P-kc)/k; b = lambda *p: tuple(kc+k*A(p)); T = F.koerperteil
    HB = haarfarbe(F, '8A4A24', 'B8703A', 'C98548'); hautf = lambda P, N: haut_farbe(F, P, N, m, *m['haut'])
    T('Kopf', hautf, lambda P: s.gesicht(s.gewichte(P, 'haut'), P), F.kopf, ((-.17, 1.23, -.19), (.17, 1.71, .16)), .0058, dichte=1.9, anteil=1.4)
    F.gesicht(HB, brauen=(1.35, -.10))
    def haar(P): p = K(P); d = ei(p, (0, .010, .012), (.121, .128, .124)); d = vmax(d, .012-p[:, 2]-.35*np.maximum(-p[:, 1], 0), .02); d = vmax(d, -.108+0*d-p[:, 1], .02); return d*k+strang_haar(p, 60, .004)
    T('Haar', HB, 'kopf', haar, (b(-.16, -.14, -.06), b(.16, .13, .17)), .0085, dichte=1.1)
    def bart(P):
        p = K(P); q = p*1.; q[:, 0] = np.abs(q[:, 0]); d = ver(.04, ei(p, (0, -.112, -.062), (.076, .062, .060)), ei(q, (.070, -.070, -.018), (.036, .064, .052)), ei(p, (0, -.158, -.072), (.052, .046, .040)), ei(p, (0, -.186, -.080), (.028, .030, .024)))
        d = vmin(d, kapsel(q, (.100, -.030, .010), (.103, .032, .012), .017, .012), .02); d = vmax(d, -ei(p, (0, -.0735, -.150), (.0345, .0130, .060)), .010); d = vmax(d, q[:, 1]+.040-.95*np.maximum(q[:, 0]-.060, 0)+0*d, .018); return d*k+strang_haar(p, 74, .0050)
    T('Bart', HB, lambda P: s.gesicht(s.gewichte(P, 'kopf'), P), bart, (b(-.15, -.25, -.17), b(.15, .06, .06)), .0070, dichte=1.25)
    def schnauz(P):
        p = K(P); q = p*1.; q[:, 0] = np.abs(q[:, 0]); d = vmin(kapsel(q, (.006, -.0480, -.1240), (.030, -.0550, -.1140), .0125, .0125), kapsel(q, (.030, -.0550, -.1140), (.056, -.0750, -.0900), .0120, .0050), .012); return d*k+.0022*np.sin(q[:, 0]*430+q[:, 1]*330)
    T('Schnauzbart', HB, 'kopf', schnauz, (b(-.08, -.10, -.16), b(.08, -.02, -.06)), .0040, dichte=1.3)
    # Strickmuetze
    ne = lambda p: p[:, 1]+.17*p[:, 2]
    def kappe(P): p = K(P); d = vmin(ei(p, (0, .066, .014), (.127, .120, .134)), ei(p, (0, .158, .050), (.068, .046, .066)), .06); u, _ = um(P, kc, kc+A([0, 1, 0])); d = d-.0022*np.abs(np.sin(u*28*math.pi))*st(.19-p[:, 1], 0, .10); return vmax(d, .070-ne(p), .01)*k
    def krempe(P): p = K(P); u, _ = um(P, kc, kc+A([0, 1, 0])); c = p*A([1, 1, 1]); c[:, 1] = ne(p); d = ellring(c, (0, .0915, .010), .1230, .1295, .0115, 2.35); return (d-.0022*np.abs(np.sin(u*42*math.pi)))*k*.62
    def wolle(P, N):
        p = K(P); u, v = um(P, kc, kc+A([0, 1, 0])); h, f = strick(u, P[:, 1]+.17*P[:, 2], 56, .0105, .0016); C = voll(P, '3F7F72'); C = misch(C, '2A5E57', .75*(1-f)); C = misch(C, '6FA796', .30*st(f, .6, 1)); return fleck(P, C, .06), h, .93+0*u
    def rippenwolle(P, N): u, v = um(P, kc, kc+A([0, 1, 0])); r = np.abs(np.sin(u*42*math.pi)); C = voll(P, '4C9080'); C = misch(C, '27594F', .7*(1-r)**2); h, f = strick(u, P[:, 1]+.17*P[:, 2], 84, .0085, .0009); C = misch(C, '2F6B60', .3*(1-f)); return fleck(P, C, .05), h, .93+0*u
    T('Muetze', wolle, 'kopf', kappe, (b(-.17, .04, -.16), b(.17, .24, .18)), .0085); T('Muetzenrand', rippenwolle, 'kopf', krempe, (b(-.17, .02, -.18), b(.17, .16, .18)), .0060, anteil=.8)
    # Flanellhemd mit aufgekrempelten Aermeln
    def hemd(P, d0=0.):
        d = F.rumpf(P, d0)
        for q, n in SEITEN:
            S, E, H = s.__dict__[f'arm{n}']; e = E+(H-E)*.16; a = vmin(kapsel(P, S, E, .0740+d0, .0640+d0), kapsel(P, E, e, .0640+d0, .0600+d0), .03)+falten(P, S+(E-S)*.35, e, .06, 3, .0055); d = vmin(d, a, .045); d = vmax(d, -kapsel(P, E+(H-E)*.26, E+(H-E)*.6, .047), .008)
        d = vmax(d, (m['hy']+.055)-P[:, 1], .01); d = vmax(d, -kapsel(P, (0, m['sy']+.055, .010), (0, m['sy']+.20, .0), m['hals']+.008), .012); y = P[:, 1]; w = np.arctan2(P[:, 0], -P[:, 2]); return d+.0040*np.sin(w*7+1.2*np.sin(y*21))*st(.115-np.abs(y-.995), 0, .07)*st(np.abs(P[:, 0]), 0, .05)
    fk = ('B8392C', '34303A', 'EBD6B0', 'E8A53C')
    def flanell(P, N): u, v, arm, na = koord(F, P); C = np.where(arm[:, None] > .5, karo(u, v+.02, 4, .098, fk), karo(u, v, 12, .098, fk)); h = leinen(P, P[:, 0]+P[:, 2], P[:, 1], .0004)-.0022*na**6; return fleck(P, C, .07), h, .90+0*u
    T('Hemd', flanell, 'rumpf', hemd, ((-.52, .87, -.21), (.52, 1.39, .21)), .0125, raus=.010)
    for q, n in SEITEN:
        S, E, H = s.__dict__[f'arm{n}']; d = norm(H-E)
        def rolle(P, E=E, H=H, d=d): c = E+(H-E)*.17; q_ = P-c; h = q_@d; r = laenge(q_-h[:, None]*d); w = .0011*np.sin(np.arctan2(q_[:, 1], q_[:, 2])*5); return vmin(np.hypot(r-.0585-w, (h+.012)/1.35)-.0125, np.hypot(r-.0570+w, (h-.014)/1.35)-.0125, .007)*.86
        def rf(P, N, S=S, H=H): u, v = um(P, S, H); C = karo(u, v, 4, .098, ('CC6C58', '6A5A5C', 'EBD6B0', 'E8B064')); return fleck(P, C, .06), leinen(P, P[:, 0], P[:, 1], .0004), .9+0*u
        c = E+(H-E)*.17; T(f'Aermelrolle_{n}', rf, f'arm_{n}', rolle, (c-.095, c+.095), .0068)
        T(f'Hand_{n}', hautf, f'hand_{n}', lambda P, n=n: F.hand(P, n, .10), (np.minimum(E, H+s.__dict__[f'hand{n}'][1]@A([0, 0, -.24]))-.075, np.maximum(E, H+s.__dict__[f'hand{n}'][1]@A([0, 0, -.24]))+.075), .0050, dichte=1.15, anteil=1.5, raus=.012)
    T('Kragen', lambda P, N: (lambda u, v: (fleck(P, karo(u, v, 5, .098, fk)*.97, .06), leinen(P, P[:, 0], P[:, 1], .0004), .9+0*u))(*um(P, (0, 1.2, .02), (0, 2., .02))), 'rumpf', lambda P: kragen(F, P, m['sy']+.082, m['sy']+.040, m['hals']+.012, .62, .045, .42), ((-.15, 1.21, -.16), (.15, 1.38, .17)), .0052, anteil=1.6)
    # Hose mit Bund und Umschlag
    def hose(P):
        d = F.beine(P, 0, (.1040, .0850, .0800), .86); d = vmin(d, F.rumpf(P, .0095)+.25*np.maximum(m['hy']+.045-P[:, 1], 0), .02)
        for q, n in SEITEN: Hf, Kn, Fu, Z = s.__dict__[f'bein{n}']; d = d+falten(P, Kn+A([0, .10, 0]), Kn-A([0, .10, 0]), .07, 2, .0045)*st(q*P[:, 0], 0, .02)+falten(P, Kn-A([0, .10, 0]), Fu+A([0, .05, 0]), .07, 2, .0050)*st(q*P[:, 0], 0, .02); d = vmax(d, -kapsel(P, Fu+A([0, .115, 0]), Fu, .062), .008)
        d = vmax(d, P[:, 1]-(m['hy']+.128), .010); return vmax(d, (m['hy']-.60)-P[:, 1], .01)
    bund = lambda P: vmax(np.abs(hose(P*A([1, .5, 1])+A([0, (m['hy']+.105)*.5, 0]))-.003)-.0060, np.abs(P[:, 1]-(m['hy']+.105))-.024, .006)
    def drell(P, N):
        u, v = um(P, (0, 0, 0), (0, 1, 0)); y = P[:, 1]; C = voll(P, '5A6270'); C = misch(C, '98A0A6', .30*np.exp(-((y-m['kn']-.01)/.075)**2)*st(-N[:, 2], .1, .9)); C = misch(C, '3F4552', .45*st(.36-y, 0, .14)); x = np.abs(P[:, 0]); g = np.where(y < m['hy']-.02, np.abs(x-m['hx']-.055-.0*y)+np.abs(P[:, 2]-.004)*0+np.where(np.abs(P[:, 2]-.004) < .02, 0, 1), 1); g = np.where(x > m['hx'], np.abs(P[:, 2]-.004), 1.); h = .00035*np.sin((P[:, 0]+P[:, 1]+P[:, 2])*TAU/.0062)-.0016*naht(g, .0022); C = misch(C, 'D9A85B', .55*naht(g-.006, .0011)*(np.sin(y*700) > -.2)); return fleck(P, C, .08), h, .88+0*y
    T('Hose', drell, 'beine', hose, ((-.23, .16, -.21), (.23, .98, .21)), .0125, raus=.010); T('Bund', drell, 'beine', bund, ((-.23, .89, -.21), (.23, .98, .21)), .0085)
    for q, n in SEITEN:
        Hf, Kn, Fu, Z = s.__dict__[f'bein{n}']; c = A([Fu[0], .222, .010])
        um_ = lambda P, c=c: (lambda q_: np.hypot(np.hypot(q_[:, 0], q_[:, 2])-.0830-.0012*np.sin(np.arctan2(q_[:, 0], q_[:, 2])*4+1), q_[:, 1]/2.3)-.0108)(P-c)*.62
        T(f'Umschlag_{n}', lambda P, N: (lambda r: (misch(r[0], '93A0AE', .55+0*P[:, 0]), r[1], r[2]))(drell(P, N)), 'alles', um_, (c-A([.10, .04, .10]), c+A([.10, .04, .10])), .0075)
        fl = tasche(hose, (Kn[0], Kn[1]+.012, -.10), (.043, .052, .08), .0050, .016); T(f'Flicken_{n}', lambda P, N: (lambda C: (C, .0004*np.sin(P[:, 0]*1100)*np.sin(P[:, 1]*1100), .9+0*P[:, 0]))(fleck(P, misch(voll(P, 'A8713C'), '7C4E28', .35*st(rauschen(P, 40, 2), 0, .8)), .08)), 'alles', fl, ((Kn[0]-.06, Kn[1]-.06, -.14), (Kn[0]+.06, Kn[1]+.08, -.02)), .0070)
        sf = lambda P, n=n: F.stiefel(P, n, .238, .0615, 1.05); T(f'Stiefel_{n}', sohle_leder(F, n, 'A8632F', kappe='8A4C24'), 'alles', sf, ((Fu[0]-.09, -.01, -.20), (Fu[0]+.09, .26, .11)), .0066, raus=.010); schnuerung(F, n, sf, .098, .172, 4, lambda P, N: (voll(P, 'EAD9B5'), .0004*np.sin(P[:, 0]*2500), .85+0*P[:, 0]))
    # Hosentraeger, Leiste, Knoepfe
    y0 = m['hy']+.10; ho = lambda P: vmin(hemd(P), bund(P), .01)
    trf = lambda P, N: (lambda C, h, r: (C, h, r))(*leder(P, '6B3F22'))
    for q, n in SEITEN: gurt(F, f'Traeger_{n}', ho, [(q*.088, y0+.010, -.17), (q*.092, y0+.10, -.17), (q*.098, 1.13, -.16), (q*.105, 1.24, -.12), (q*.108, 1.330, -.02), (q*.100, 1.315, .07), (q*.075, 1.23, .14), (q*.040, 1.13, .17), (q*.014, 1.04, .17)], .030, .0055, trf, 'rumpf', n=70); X = auf(ho, (q*.088, y0+.016, 0), (0, 0, -1), 0, .3)[0]; no = grad(ho, X[None], .01)[0]; Rc = np.stack([norm(np.cross((0, 1, 0), no)), np.cross(no, norm(np.cross((0, 1, 0), no))), no], 1); F.teile.append(Teil(f'Clip_{n}', MESSING, 'rumpf', feld=lambda P, X=X, Rc=Rc, no=no: vmin(kasten(P, X+no*.0035, (.0185, .0145, .0062), .004, Rc), kasten(P, X+no*.0065+Rc[:, 1]*.004, (.0125, .0060, .0060), .003, Rc), .003), box=(X-.03, X+.03), h=.0030, starr=True, decke=False, anteil=.45)); X = auf(ho, (q*.088, y0-.016, 0), (0, 0, -1), 0, .3)[0]; F.knopf(f'Bundknopf_{n}', X, norm((q*.3, 0, -1)), .0085, MESSING, 'rumpf')
    gurt(F, 'Traeger_M', ho, [(0, 1.085, .17), (0, 1.02, .17), (0, y0+.005, .17)], .032, .0062, trf, 'rumpf', n=16)
    gurt(F, 'Leiste', hemd, [(0, 1.292, -.10), (0, 1.23, -.13), (0, 1.13, -.15), (0, 1.03, -.16), (0, .955, -.16)], .030, .0028, flanell, 'rumpf', n=36, tief=.002)
    for y in (1.245, 1.170, 1.095, 1.020): X = auf(hemd, (0, y, 0), (0, 0, -1), 0, .3)[0]; F.knopf(f'Knopf{y}', X-A([0, 0, .0020]), (0, .1, -1), .0085, HOLZKNOPF('F0DDB4'), 'rumpf')
    t = tasche(hemd, (.098, 1.150, -.10), (.040, .042, .10), .0045, .010); T('Brusttasche', flanell, 'rumpf', t, ((.04, 1.09, -.22), (.16, 1.21, -.08)), .0070)
BAU = dict(holzhacker=bau_holzhacker)
