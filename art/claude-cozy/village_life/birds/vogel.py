"""Singvogel zum Kronenvogel des Spiels. Bindelage: waagerecht mit offenen Fluegeln; Sitzen faltet sie.
blender -b --factory-startup -P vogel.py -- alles"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from tierkit import *
C = .050                                                            # Hoehe der Rumpfmitte in der Bindelage
SCHIEFER, JADE, TIEF, CREME, KUPFER, GOLD = '5C8790', '6FA09B', '3C545C', 'F3E2C2', 'DE8A55', 'F0B45E'
S_, E_, W_, H_ = A([.0165, C+.0095, -.016]), A([.0355, C+.0105, -.008]), A([.0560, C+.0115, -.0175]), A([.0715, C+.0115, -.0120])
wink = lambda a, b: math.atan2(b[2]-a[2], b[0]-a[0])                  # 0 = nach aussen, pi/2 = nach hinten
O0, U0, HA0 = wink(S_, E_), wink(E_, W_), wink(W_, H_); O1, U1, HA1 = 1.42, -1.42, 1.52      # Winkel offen / gefaltet
P_ = lambda s: (W_+(H_-W_)*(1-s), .30+.88*s, .050+.006*math.sin(math.pi*s)-.010*s)          # Handschwinge: Ansatz, Winkel, Laenge
def A_(s): return ((W_+(E_-W_)*s) if s <= 1 else E_+(S_-E_)*(s-1)), 1.24+.34*min(s, 1.2), .040-.005*s   # Armschwinge, s > 1 am Oberarm
PF, AF = 1.60, 1.56
def knochen():
    K = [('Wurzel', None, (0, 0, 0)), ('Huefte', 'Wurzel', (0, C, .002)), ('Brust', 'Huefte', (0, C, -.008)), ('Hals', 'Brust', (0, C+.006, -.022)), ('Kehle', 'Hals', (0, C+.008, -.026)), ('Kopf', 'Hals', (0, C+.012, -.034)), ('Kiefer', 'Kopf', (0, C+.0125, -.0525)), ('Schwanz', 'Huefte', (0, C+.004, .034)), ('SchwanzL', 'Schwanz', (-.002, C+.004, .037)), ('SchwanzR', 'Schwanz', (.002, C+.004, .037))]
    for v, q in ((-1, 'L'), (1, 'R')):
        m = lambda p: (float(v*p[0]), float(p[1]), float(p[2])); K += [(f'Ober_{q}', 'Brust', m(S_)), (f'Unter_{q}', f'Ober_{q}', m(E_)), (f'Hand_{q}', f'Unter_{q}', m(W_))]
        K += [(f'Schwinge{i}_{q}', f'Hand_{q}', m(P_(i/2)[0])) for i in range(3)]+[(f'Decke{i}_{q}', f'Unter_{q}', m(A_(i)[0])) for i in range(2)]
        K += [(f'Schenkel_{q}', 'Huefte', (v*.0095, C-.012, .008)), (f'Lauf_{q}', f'Schenkel_{q}', (v*.0105, C-.030, .016)), (f'Zehen_{q}', f'Lauf_{q}', (v*.0105, .0022, .008))]
    return K
def formen():
    F = [ei('Huefte', 'rumpf', (0, C-.0005, .010), (.0185, .0190, .0260)), ei('Brust', 'rumpf', (0, C-.0025, -.010), (.0198, .0205, .0215)), ei('Huefte', 'rumpf', (0, C+.002, .033), (.0088, .0070, .0130)), kapsel('Hals', 'rumpf', (0, C+.004, -.020), (0, C+.011, -.032), .0160, .0148),
         ei('Kehle', 'rumpf', (0, C+.0045, -.034), (.0100, .0085, .0095)), ei('Kopf', 'kopf', (0, C+.0165, -.0400), (.0165, .0155, .0168)), ei('Kopf', 'kopf', (0, C+.0140, -.0510), (.0090, .0082, .0070))]
    for v, q in ((-1, 'L'), (1, 'R')): F.append(kapsel(f'Schenkel_{q}', f's{q}', (v*.0085, C-.009, .006), (v*.0103, C-.0265, .0142), .0085, .0030))
    return F
def blatt(fuss, winkel, L, breite, profil, wolb, hebung, nu, nv, dick, v, typ, neig=0.):
    """geschlossene Feder: Ober- und Unterseite teilen sich den Rand. -> P, N, T, (u, laengs, typ)"""
    d = A([math.cos(winkel), 0, math.sin(winkel)]); q = A([-math.sin(winkel), 0, math.cos(winkel)]); pu = np.interp(np.linspace(0, 1, nv+1), np.linspace(0, 1, len(profil)), profil); P, X, R = [], [], []
    for i in range(nv+1):
        s = i/nv
        for j in range(nu+1): u = -1+2*j/nu; P.append(fuss+d*(L*s)+q*(breite*pu[i]*(u+.18*(s > 0)))+A([0, 1., 0])*(hebung+wolb*L*s*(1-s)*4-wolb*L*1.3*s*s-breite*.22*u*u+neig*u*breite)); X.append((u, s, typ)); R.append(i in (0, nv) or j in (0, nu))
    P, X, R = A(P), A(X, float), A(R); n = len(P); un = np.full(n, -1); inn = np.flatnonzero(~R); un[inn] = n+np.arange(len(inn)); un[R] = np.flatnonzero(R); PP = np.concatenate([P+A([0, dick/2, 0])*(~R)[:, None], P[inn]-A([0, dick/2, 0])]); XX = np.concatenate([X, X[inn]]); T = []
    g = lambda i, j: i*(nu+1)+j
    for i in range(nv):
        for j in range(nu): 
            a, b, c, e = g(i, j), g(i, j+1), g(i+1, j+1), g(i+1, j); D = [(a, b, c), (a, c, e)] if (i < nv/2) == (j < nu/2) else [(a, b, e), (b, c, e)]      # Diagonale stets zum Innenpunkt
            for x, y, z in D: T += [(x, y, z), (un[x], un[z], un[y])]
    T = A(T); f = np.cross(PP[T[:, 1]]-PP[T[:, 0]], PP[T[:, 2]]-PP[T[:, 0]])
    if f[::2, 1].sum() < 0: T = T[:, ::-1]; f = -f
    if v < 0: PP = PP*A([-1, 1, 1]); T = T[:, ::-1]; f = f*A([-1, 1, 1])
    N = np.zeros_like(PP); [np.add.at(N, T[:, i], f) for i in range(3)]; N[np.flatnonzero(R), 1] += np.abs(f).max(); return PP, nrm(N), T, XX
class Vogel(Tier):
    name = 'vogel'; ordner = 'birds'; zellen = .00125; glatt_w = .0024; runden = 6; ohren = None; knochen = knochen(); formen = formen(); gruppen = dict(rumpf=(260, 0), kopf=(420, .010), sL=(500, .008), sR=(500, .008)); strichmass = (.0010, .0070, .0042, .0130); fellkraft = .75; relief = .28; ao_mass = .22; netzmass = 12.; schulter_h = .075; dreiecke = (8000, 3500, 1700); fussrand = .004
    augen = dict(x=.0118, y=C+.0190, z=-.0465, gier=1.02, kipp=.05, r=.0036, tief=.42, oben=.95, unten=-.85, suche=(-.0005, .02), rand='1C2224')
    def fluss(s, P, N, w): return A([0, -.25, 1.])+0*P
    def malen(s, P, N, w):
        x, y, z = P.T; y = y-C; ax = np.abs(x); wob = (rausch(P/.0045, 5)-.5)*2; wf = (rausch(P*A([1, 1, .3])/.0016, 8)-.5)*2; CO = np.tile(hx(SCHIEFER), (len(P), 1)); kopf = s.an(w, 'Kopf')
        def mix(c, k): nonlocal CO; CO = CO*(1-k[:, None])+hx(c)*k[:, None]
        mix(JADE, st(N[:, 1]+.2*wob, .2, 1.)*.65*(1-kopf)); mix(JADE, st(z, .018, .034)*.55)
        kehle = st(.0145-y-.40*np.maximum(0, -z-.046)+.0007*wf+.0004*wob, 0, .0016)*st(-z-.35*np.maximum(0, y)+.0010*wf-.55*np.maximum(0, ax-.012), .008, .0135)*st(y-.95*(z+.022)*0+.022, .0, .004); kehle = kehle*np.where(z < -.03, 1, st(.0040-y+.0006*wf, 0, .002)); bauch = st(-.0040-y+.0008*wf-.0*z, 0, .0025)*st(z+.0010*wf+.0006*wob, -.0165, -.0110)
        bauch = np.maximum(bauch, st(-.0070-y+.0006*wf, 0, .0030)*st(.030-z, 0, .01)); mix(CREME, bauch); mix(KUPFER, kehle); mix('C46F40', kehle*st(-z, .026, .046)*.45); kappe = kopf*st(y-.0205+.0009*wf*0+.45*np.maximum(0, z+.047)*-1+.0004*wob, -.0010, .0008); mix(TIEF, kappe); zuegel = kopf*st(.0021-np.abs(y-.0182-.10*(z+.047)), 0, .0009)*st(-z, .035, .041); mix('2C3B41', zuegel*.85)
        mix(GOLD, kopf*st(.0011-np.abs(y-.0225-.10*(z+.047)-.0010), 0, .0008)*st(-z, .036, .041)*st(.0535+z, 0, .003)*.75); mix(CREME, s.an(w, 'Schenkel')*.6); mix(CREME, st(.016-z*0-np.hypot(x*1.2, (z-.038)), 0, .004)*st(-N[:, 1], .1, .6)*.9); return np.clip(CO, 0, 1), np.full(len(P), .72), np.zeros(len(P))
    def auge_malen(s, q, p): return auge_standard(s, q, p, '3A2A20', pupille=.80)
    def teil_malen(s, art, aux, p, no):
        if art == 'schnabel': k = st(aux[:, 1], .35, 1.); return hx(GOLD)*(1-k[:, None]*.45)+hx('8A5A34')*k[:, None]*.45, np.full(len(p), .42)
        if art == 'bein': k = st(p[:, 1], .001, .012); return hx('6A5146')*(1-k[:, None])+hx('8C6A55')*k[:, None], np.full(len(p), .6)
        u, v, ty = aux.T; ty = np.round(ty); CO = np.zeros((len(p), 3)); oben = no[:, 1] > 0; schaft = st(.09-np.abs(u-.05), 0, .05); bart = .5+.5*np.sin((v*26+np.abs(u)*7)*2.2); rand = st(np.abs(u), .70, .92)
        for t, (c, r, sp) in {0: (TIEF, JADE, None), 1: (TIEF, JADE, None), 2: (SCHIEFER, JADE, GOLD), 3: (SCHIEFER, JADE, None), 4: (TIEF, SCHIEFER, None), 5: (SCHIEFER, SCHIEFER, None)}.items():
            m = ty == t
            if not m.any(): continue
            k = CO[m]*0+hx(c); aussen = (st(u[m], .30, .75) if t in (0, 1, 4) else rand[m]*.8)*st(v[m], .0, .25)*(1-.55*st(v[m], .7, 1)); k = k*(1-aussen[:, None])+hx(r)*aussen[:, None]
            if sp: q = st(v[m], .70, .84); k = k*(1-q[:, None])+hx(sp)*q[:, None]
            if t in (0, 1, 4): q = st(v[m], .955, .99)*.55; k = k*(1-q[:, None])+hx(CREME)*q[:, None]
            CO[m] = k
        CO = CO*(1-.10*bart[:, None])*(1-.30*schaft[:, None]*(ty < 3)[:, None]); CO = CO*(.80+.20*st(v, 0, .3))[:, None]; unter = CO*.45+hx('C9CFC4')*.55; return np.clip(np.where(oben[:, None], CO, unter), 0, 1), np.full(len(p), .62)
    def beiwerk(s, lod):
        L = Tier.beiwerk(s, lod+1); IX = s.IX; nu, nv = 2, (5, 3, 2)[lod]; n1 = (8, 8, 4)[lod]; n2 = (7, 7, 4)[lod]; n3 = (6, 6, 3)[lod]; n4 = (5, 4, 3)[lod]; n5 = (7, 5, 3)[lod]; e0 = np.zeros
        def dazu_(teil, g): P, N, T, X = teil; w = e0((len(P), len(s.K))); [w.__setitem__((slice(None), IX[k]), a) for k, a in g.items() if a > 0]; L.append(('feder', w, P, N, T, X))
        zw = lambda s_, n: {n(min(1, int(s_*2))): 1-(s_*2-min(1, int(s_*2))), n(min(1, int(s_*2))+1): s_*2-min(1, int(s_*2))}
        for v, q in ((-1, 'L'), (1, 'R')):
            hand = lambda s_: zw(s_, lambda i: f'Schwinge{i}_{q}'); arm = lambda s_: {f'Decke0_{q}': 1-min(1, s_), f'Decke1_{q}': min(1, s_)}
            for i in range(n1): s_ = i/(n1-1); f, w, l = P_(s_); dazu_(blatt(f, w, l, .0052*(8/n1)**.78*(1+.15*s_), (.45, .85, 1, 1, .85, .32), .05, -.0010-.00028*(8/n1)*(n1-1-i), nu, nv, .0005, v, 0), hand(s_))
            for i in range(n2): s_ = 1.42*i/(n2-1); f, w, l = A_(s_); dazu_(blatt(f, w, l, .0056*(7/n2)**.78, (.5, .9, 1, 1, .92, .50), .05, .0002+.00028*(7/n2)*i, nu, nv, .0005, v, 1), arm(s_))
            for i in range(4 if lod < 2 else 2): s_ = i/(3 if lod < 2 else 1); f, w, l = P_(s_); dazu_(blatt(f-A([0, 0, .0010]), w, .019, .0052*(1 if lod < 2 else 1.35), (.6, 1, 1, .95, .5), .04, .0010+.00025*i, nu, max(2, nv-2), .0005, v, 3), hand(s_))
            for i in range(n3): s_ = 1.40*i/(n3-1); f, w, l = A_(s_); dazu_(blatt(f-A([0, 0, .0012]), w, .0190, .0055*(6/n3)**.55, (.6, 1, 1, .95, .5), .05, .0024+.00028*(6/n3)*i, nu, max(2, nv-2), .0005, v, 2), arm(s_))
            for i in range(n4): s_ = 1.42*i/(n4-1); f, w, l = A_(s_); dazu_(blatt(f-A([0, 0, .0022]), w, .0125, .0062*(5/n4)**.45, (.6, 1, 1, .95, .5), .05, .0040+.00028*(5/n4)*i, nu, max(2, nv-2), .0005, v, 3), arm(s_))
            for a, b, r, k in ((S_-A([.004, 0, 0]), E_, .0036, 'Ober'), (E_, W_, .0031, 'Unter'), (W_, H_, .0023, 'Hand')):
                P, N, T = kugel(1., (12, 8, 5)[lod], (6, 5, 3)[lod]); d = b-a; l = np.linalg.norm(d); R = richte((0, 0, 1), d/l) if True else 0; Q_ = (P*A([r, r*.72, l*.56]))@R.T+(a+b)/2+A([0, .0012, 0]); n = nrm((P/A([r, r*.72, l*.56]))@R.T); Q_, n = Q_*A([v, 1, 1]), n*A([v, 1, 1]); T = T if v > 0 else T[:, ::-1]; w = e0((len(P), len(s.K))); w[:, IX[f'{k}_{q}']] = 1; L.append(('feder', w, Q_, n, T, np.tile((0., .5, 5.), (len(P), 1))))
            m = lambda n: A([v*abs(s.RUHE[IX[f'{n}_{q}']][0]), *s.RUHE[IX[f'{n}_{q}']][1:]]); n = (6, 5, 3)[lod]; z = m('Zehen'); L.append(('bein', f'Lauf_{q}', *rohr([m('Lauf')+A([0, .001, -.0003]), (m('Lauf')+z)/2, z], .00135, .00115, n)))
            for a, l in ((-.42, .0125), (0, .0140), (.42, .0125), (math.pi, .0095)): d = A([math.sin(a), 0, -math.cos(a)]); L.append(('bein', f'Zehen_{q}', *rohr([z+A([0, -.0002, 0])-d*.0008, A([z[0], .00125, z[2]])+d*l*.55, A([z[0], .0007, z[2]])+d*l], .00115, .0006, n if lod < 2 else 3)))
        for i in range(n5): s_ = -1+2*i/(n5-1); a = abs(s_); dazu_(blatt(A([.0040*s_, C+.004-.0004*a, .034]), math.pi/2-.10*s_, .050-.004*(1-a), .0050*(7/n5)**.2, (.55, .8, .95, 1, 1, .62), .02, .0016-.0003*(7/n5)*a*3+.00012*i, nu, nv, .0005, 1, 4), {'Schwanz': 1-a, 'SchwanzR' if s_ > 0 else 'SchwanzL': a})
        n = (12, 8, 6)[lod]
        for k, h, hoch in (('Kopf', .0040, 1), ('Kiefer', .0024, -1)):
            P, N, T = kugel(1., n, (8, 5, 4)[lod]); t_ = (P[:, 2]*-1+1)/2; b = (.0041 if hoch > 0 else .0034)*(1-.88*t_**1.3); y = np.where(P[:, 1]*hoch > 0, P[:, 1]*h*(1-.80*t_**1.5), P[:, 1]*.0004); Q_ = np.stack([P[:, 0]*b, y+C+.0126-(.0014*t_**3 if hoch > 0 else .0006*t_)+.00045*hoch, -.0525-(.0165 if hoch > 0 else .0148)*t_+.001], 1); f = np.cross(Q_[T[:, 1]]-Q_[T[:, 0]], Q_[T[:, 2]]-Q_[T[:, 0]]); N = np.zeros_like(Q_); [np.add.at(N, T[:, i], f) for i in range(3)]; L.append(('schnabel', k, Q_, nrm(N), T, np.stack([0*t_, t_, 0*t_], 1)))
        return L
    def pose(s, w):
        """wie Tier.pose; dazu f (Faltung 0..1), auf (Fluegelschlag, rad), dreh (Anstellung), hand (Nachlauf der Hand), je mit Zusatz L/R, faecher, b = Beine angezogen 0..1, <hL|hR>.x .y .z Fusslage"""
        q = [A([0, 0, 0, 1.]) for _ in s.K]; t = A([w.get('hx', 0), w.get('hy', 0), w.get('hz', 0)], float); B = {}; I = s.IX
        for k, v in w.items():
            if '.' in k:
                n, a = k.rsplit('.', 1)
                if n in I: B.setdefault(n, [0, 0, 0])['xyz'.index(a)] += v
        for n, v in B.items(): q[I[n]] = eul(*v)
        e = s.augen
        for n, _, R, _ in s.AUG: q[I[f'Lid_{n}']] = Q(R@A([1., 0, 0]), -np.clip(w.get('lid', 0), -.2, 1)*(e['oben']-e['unten']-.06))
        for v, d in ((-1, 'L'), (1, 'R')):
            g = lambda k: w.get(k, 0)+w.get(k+d, 0); f = g('f'); yo, yu, yh = -(O1-O0)*f, -(U1-U0)*f, -(HA1-HA0)*f; Y = lambda a: Q((0, 1, 0), a*v); Z = lambda a: Q((0, 0, 1), a*v)
            q[I[f'Ober_{d}']] = qm(Z(g('auf')*(1-f)-.98*f-g('ab')), qm(Q((1, 0, 0), g('dreh')*(1-f)+.10*f), Y(yo))); q[I[f'Unter_{d}']] = qm(Z(g('hand')*.4*(1-f)), Y(yu-yo)); q[I[f'Hand_{d}']] = qm(Z(g('hand')*.6*(1-f)), Y(yh-yu))
            for i in range(3): q[I[f'Schwinge{i}_{d}']] = Y(-(PF-P_(i/2)[1])*f-yh+w.get('spreiz', 0)*(i-1)*-.10*(1-f))
            for i in range(2): q[I[f'Decke{i}_{d}']] = Y(-(AF-A_(i)[1])*f-yu)
            q[I[f'Schwanz{d}']] = Q((0, 1, 0), v*(w.get('faecher', 0)))
            R, P = s.lage(q, t); L = [I[f'{n}_{d}'] for n in ('Schenkel', 'Lauf', 'Zehen')]; H = s.RUHE; o = P[L[0]]; Re = R[s.ELTERN[L[0]]]; z = H[L[2]]+A([v*w.get(f'h{d}.x', 0), w.get(f'h{d}.y', 0), w.get(f'h{d}.z', 0)]); a0, b0 = H[L[1]]-H[L[0]], H[L[2]]-H[L[1]]; la, lb = np.linalg.norm(a0), np.linalg.norm(b0); u = z-o; l0 = np.linalg.norm(u); l = min(max(l0, abs(la-lb)*1.03+.004), (la+lb)*.998); u = u/l0; pol = A([0, .15, 1.]); vor = nrm(pol-u*(pol@u)); c = (la*la+l*l-lb*lb)/(2*la*l); k = o+u*la*c+vor*la*math.sqrt(max(0, 1-c*c)); en = o+u*l; p0 = A([0, 0, 1.])
            n0, n1 = nrm(np.cross(a0+b0, p0)), nrm(np.cross(u, vor)); a0, b0 = [x_-n0*(x_@n0) for x_ in (a0, b0)]
            def rahmen(a, n): a = nrm(a); return np.stack([a, np.cross(n, a), n], 1)
            G = [rahmen(k-o, n1)@rahmen(a0, n0).T, rahmen(en-k, n1)@rahmen(b0, n0).T, np.eye(3)]; b = w.get('b', 0); frei = [eul(*x) for x in ((-.92, 0, 0), (-.80, 0, 0), (-.95, 0, 0))]; e_ = Re
            for i, x, fr in zip(L, G, frei): r = aus(e_.T@x); fr = fr if fr@r >= 0 else -fr; q[i] = nrm(r*(1-b)+fr*b); e_ = x
        return q, t
def sitz(): return {'hy': -.0105, 'hz': -.0010, 'Huefte.x': .62, 'Brust.x': .04, 'Hals.x': -.16, 'Kopf.x': -.46, 'Schwanz.x': -.16, 'f': 1., 'hL.z': -.008, 'hR.z': -.008, 'hL.x': .0, 'hR.x': .0}
def atem(w, t, n): a = .5-.5*math.cos(TAU*n*t); return dazu(w, hy=.0003*a, Brust__x=.014*a, Kehle__x=-.05*a, Kopf__x=-.014*a)
def ruck(t, *k):
    """Vogelblick: schnelle Wendung, dann Halt"""
    r = k[0][1]
    for (a, x), (b, y) in zip(k, k[1:]): r = r+(y-x)*st(t, b-.012, b+.012)
    return r
def sitzen(t):
    w = atem(sitz(), t, 5); b = ruck(t, (0, 0), (.13, .45), (.30, .15), (.47, -.55), (.62, -.20), (.78, .25), (.91, 0)); dazu(w, Kopf__y=.72*b, Hals__y=.28*b, Kopf__z=ruck(t, (0, 0), (.30, .22), (.47, 0), (.62, -.18), (.78, 0), (.9, 0)), Schwanz__x=-.10*(puls(t, .31, .014)+puls(t, .35, .014)), lid=min(1, sum(puls(t, m, .007) for m in (.13, .47, .70, .91)))); return w
def singen(t):
    w = atem(sitz(), t, 0); e = rund(t, (0, 0), (.07, 0), (.14, 1), (.80, 1), (.90, 0)); tr = rund(t, (0, 0), (.12, 0), (.16, 1), (.24, .25), (.29, 1), (.37, .2), (.42, .9), (.46, .45), (.50, .95), (.54, .45), (.58, .95), (.62, .45), (.70, 1), (.79, .7), (.86, 0)); z = tr*(.86+.14*sin(27*t))
    dazu(w, Huefte__x=.12*e, Hals__x=.10*e, Kopf__x=.16*e+.05*tr, Kopf__y=.12*sin(t)*e, Kiefer__x=-.46*z, Kehle__x=-.16*e-.24*z+.07*sin(27*t)*e, Schwanz__x=-.20*e+.05*z, hy=.0004*e, ab=-.03*e*z, lid=.35*e*(tr > 2)+min(1, puls(t, .93, .014))); return w
def putzen(t):
    e = rund(t, (0, 0), (.06, 0), (.15, 1), (.42, 1), (.50, .15), (.56, .15), (.64, 1), (.86, 1), (.95, 0)); k = sin(18*t)*e; w = atem(sitz(), t, 4); o = rund(t, (0, 0), (.05, 0), (.14, 1), (.88, 1), (.96, 0)); tief = rund(t, (0, 0), (.16, .2), (.40, 1), (.62, .1), (.84, .9), (.96, 0))
    dazu(w, Hals__y=-.75*e, Hals__x=-.12*e, Kopf__y=-1.30*e-.05*k, Kopf__x=-.34*e-.25*tief*e+.07*k, Kopf__z=.25*e, Kiefer__x=-.10*e*(.5+.5*sin(18*t, .2)), Brust__y=-.12*e, fR=-.07*o, abR=-.16*o, Huefte__z=.05*o, lid=min(1., .45*e+puls(t, .53, .01))); return w
def flug(t):
    c = math.cos(TAU*t); ab = max(0, -math.sin(TAU*(t+.0))); hoch = max(0, math.sin(TAU*(t-.55))) if .5 < t % 1 else 0
    return {'hy': -.004-.0032*c, 'Huefte.x': .10+.03*sin(t), 'Hals.x': -.02, 'Kopf.x': -.10-.03*sin(t), 'auf': .20+.86*c, 'hand': -.42*math.cos(TAU*(t-.17))*1., 'dreh': .22*sin(t), 'f': .30*hoch, 'faecher': .10+.04*c, 'Schwanz.x': .02-.06*c, 'spreiz': 1., 'b': 1.}
def fliegen(t): return flug(t)
def gleiten(t): return {'hy': -.004+.0010*sin(t), 'Huefte.x': .07+.015*sin(t, .2), 'Huefte.z': .035*sin(t), 'Kopf.x': -.08, 'Kopf.z': -.03*sin(t), 'auf': .13+.025*sin(t, .1), 'hand': .10+.03*sin(2*t), 'f': .06, 'faecher': .20+.02*sin(t), 'Schwanz.y': .03*sin(t, .3), 'spreiz': 1.2, 'b': 1.}
def abflug(t):
    a = lauf(t, (0, 0), (.16, 1), (.27, 0), (1, 0)); s_ = st(t, .20, .42); w = mischen(dazu(sitz(), hy=-.0050*a, Huefte__x=-.20*a, Hals__x=.08*a, Kopf__x=.12*a), flug(0), s_); o = st(t, .14, .34); w['f'] = 1-o
    ph = np.clip((t-.34)/.66, 0, 1)*2; F = flug(ph % 1 if ph < 2 else 0.); k = st(t, .30, .40)
    for n in ('auf', 'hand', 'dreh', 'f'): w[n] = {'auf': 1.25, 'hand': .05, 'dreh': .0, 'f': 1-o}[n]*(1-k)+F[n]*k*(1 if n != 'auf' else 1.)
    w['hy'] = w['hy']+.020*math.sin(math.pi*st(t, .14, .66))+.007*math.sin(math.pi*st(t, .64, 1)); w['b'] = st(t, .30, .55); w['Huefte.x'] += .25*math.sin(math.pi*st(t, .2, .9)); w['Kopf.x'] -= .22*math.sin(math.pi*st(t, .2, .9)); w['faecher'] = .10+.25*math.sin(math.pi*st(t, .15, .7))+.04*k if t < 1 else F['faecher']; w['faecher'] *= st(t, .10, .2); w['lid'] = 0
    if t > .999: return flug(0)
    return w
def landen(t):
    a = st(t, 0, .30); s_ = st(t, .42, .62); G_ = gleiten(0); w = mischen(G_, sitz(), s_); auf = math.sin(math.pi*st(t, .0, .85)); w['Huefte.x'] = G_['Huefte.x']*(1-a)+a*.95+(.62-.95)*st(t, .50, .75); w['Kopf.x'] = -.08-.52*a+(-.46+.60)*st(t, .5, .8); w['hy'] = -.004+.021*math.sin(math.pi*st(t, .0, .60))-.0065*st(t, .45, .60)-.0040*math.sin(math.pi*st(t, .52, .78)); w['b'] = 1-st(t, .06, .36)
    fl = st(t, .04, .16)*(1-st(t, .52, .62)); c = math.cos(TAU*(t-.14)/.20); w['auf'] = (.13+(.55+.62*c-.13)*fl)+.25*st(t, .56, .66); w['hand'] = .10*(1-fl)-.38*math.cos(TAU*(t-.175)/.20)*fl; w['dreh'] = .45*fl; w['f'] = .06+.94*st(t, .58, .86); w['faecher'] = .20+.35*auf*(1-st(t, .55, .85))-.20*st(t, .6, .9); w['spreiz'] = 1.2*(1-s_); w['Schwanz.x'] = -.16*st(t, .4, .7)-.42*math.sin(math.pi*st(t, .32, .82)); w['hy'] += .0025*math.sin(math.pi*st(t, .62, .92)); w['Huefte.z'] = 0
    if t < .001: return G_
    if t > .999: return sitzen(0)
    return w
Vogel.clips = {'Sitzen': (sitzen, 6., 240, True), 'Singen': (singen, 3., 180, True), 'Putzen': (putzen, 5., 240, True), 'Abflug': (abflug, .60, 48, False), 'Fliegen': (fliegen, .20, 24, True), 'Gleiten': (gleiten, 1., 30, True), 'Landen': (landen, .70, 56, False)}
Vogel.tempo = dict(fly=4.0, glide=5.0)
TIER = Vogel().fertig()
if __name__ == '__main__': start(TIER)
