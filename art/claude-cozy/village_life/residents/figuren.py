"""Anglerin, Koechin und Nachbar. Bausteine und Holzhacker stehen in leute.py."""
from leute import *
import leute
# ---------------------------------------------------------------- Bausteine
def grund(F, haar, lippe='8E3B34', brauen=(1., 0.), aermel=.55, hand=.0050):
    """Kopfhaut, Gesicht, Haende"""
    m = F.m; s = F.s; kc, k = s.kc, m['ks']; b = lambda *p: tuple(kc+k*A(p)); hf = lambda P, N: haut_farbe(F, P, N, m, *m['haut'])
    F.koerperteil('Kopf', hf, lambda P: s.gesicht(s.gewichte(P, 'haut'), P), F.kopf, (b(-.155, -.265, -.165), b(.155, .165, .150)), .0056, dichte=1.9, anteil=1.5); F.gesicht(haar, lippe=lippe, brauen=brauen)
    for q, n in SEITEN:
        S, E, H = s.__dict__[f'arm{n}']; Z = H+s.__dict__[f'hand{n}'][1]@A([0, 0, -.22]); F.koerperteil(f'Hand_{n}', hf, f'hand_{n}', lambda P, n=n: F.hand(P, n, aermel), (np.minimum(E, Z)-.07, np.maximum(E, Z)+.07), hand, dichte=1.15, anteil=1.4, raus=.012)
        if m.get('wimpern'):
            c = A(m['auge'][n]); rb, rh = m['ar']; X = []
            for x, y, dx, dy in ((.98, .30, .0075, .0050), (.86, .66, .0062, .0072)): a = auf(F.kopf, c*A([1, 1, 0])+A([q*rb*x, rh*y, 0]), (0, 0, -1), 0, .25)[0]-A([0, 0, .0012]); X.append((a, a+A([q*dx, dy, .0010])))
            wf = lambda P, X=X: np.minimum(*[kapsel(P, a_, b_, .0017, .0007) for a_, b_ in X]); lo = np.min(X, (0, 1)); hi = np.max(X, (0, 1)); F.koerperteil(f'Wimpern_{n}', lambda P, N: (voll(P, '2A1A14'), 0*P[:, 0], .6+0*P[:, 0]), 'Kopf', wf, (lo-.005, hi+.005), .0011, starr=True, decke=False, anteil=.12)
def oberteil(F, rs, ende, saum, d0=0., falt=.0055, rock=None, hals=.008, schnitt=None):
    """Rumpf mit Aermeln; ende = Anteil des Unterarms, rock = Feld unter der Taille"""
    m = F.m; s = F.s
    def f(P, e0=0.):
        d = F.rumpf(P, d0+e0); d = vmin(d, rock(P)-e0, .045) if rock else d
        for q, n in SEITEN: S, E, H = s.__dict__[f'arm{n}']; L = laenge(H-E); u = norm(H-E); e = E+(H-E)*ende; a = vmin(kapsel(P, S, E, rs[0]+e0, rs[1]+e0), kapsel(P, E, e, rs[1]+e0, rs[2]+e0), .03)+falten(P, S+(E-S)*.35, e, .06, 3, falt); a = vmax(a, (P-E)@u-L*min(ende+.08, .93), .006); d = vmin(d, a, .045)
        d = vmax(d, saum-P[:, 1], .010); d = vmax(d, -kapsel(P, (0, m['sy']+.055, .010), (0, m['sy']+.20, .0), m['hals']+hals), .012); return schnitt(P, d) if schnitt else d
    return f
def rockfeld(F, dick, unten, vorn=.0, rs=(.100, .092)):
    """Schoss von Kittel oder Jacke: folgt beiden Oberschenkeln, dazwischen ueberspannt"""
    m = F.m
    def f(P):
        O = [kapsel(P, s_[0]+A([0, .02, .004]), s_[1], rs[0]+dick, rs[1]+dick) for s_ in (F.s.beinL, F.s.beinR)]; d = vmin(O[0], O[1], .15); d = vmin(d, kasten(P, (0, (m['hy']+unten)/2, .006), (m['hx']*.8, (m['hy']-unten)/2+.05, .070+dick), .05), .05); d = vmin(d, ei(P, (0, m['hy']+.045, .010), A(m['becken'])+dick), .055)-vorn*st(-P[:, 2], 0, .08)*st(m['hy']+.02-P[:, 1], 0, .15)
        w = np.arctan2(P[:, 0], -P[:, 2]); t = st(m['hy']+.04-P[:, 1], 0, .16); return vmax(d+.0045*t*np.sin(w*8+.6), unten-P[:, 1], .008)
    return f
def hohl(innen, oben):
    """Schoss innen offen wie ein echter Saum"""
    return lambda P, d: vmax(d, -vmax(innen(P)+.017, P[:, 1]-oben, .012), .003)
def hosenfeld(F, rs, taille, unten, dick=.0, breit=.82, tief=.0050):
    m = F.m; s = F.s
    def f(P):
        d = F.beine(P, 0, rs, breit)
        for q, n in SEITEN: Hf, Kn, Fu, Z = s.__dict__[f'bein{n}']; d = d+falten(P, Kn+A([0, .10, 0]), Kn-A([0, .10, 0]), .07, 2, tief)*st(q*P[:, 0], 0, .02)+falten(P, Kn-A([0, .10, 0]), Fu+A([0, .04, 0]), .07, 2, tief)*st(q*P[:, 0], 0, .02)
        d = vmax(d, .009-np.abs(P[:, 0])-.7*np.maximum(P[:, 1]-m['hy']+.105, 0), .006); d = vmax(d, P[:, 1]-taille, .010); return vmax(d, unten-P[:, 1], .008)
    return f
def ringe(F, name, farbe, frac, R, r, hoch, h=.0062):
    """Buendchen oder Umschlag am Unterarm"""
    for q, n in SEITEN:
        S, E, H = F.s.__dict__[f'arm{n}']; d = norm(H-E); c = E+(H-E)*frac
        def f(P, c=c, d=d): q_ = P-c; t = q_@d; l = laenge(q_-t[:, None]*d); return (np.hypot(l-R, t/hoch)-r)*.8
        e = R+r+.02; F.koerperteil(f'{name}_{n}', (lambda P, N, a=S, b=H: farbe(P, N, a, b)), f'arm_{n}', f, (c-e, c+e), h)
def haarkappe(F, vorn, seite=.62, unten=-.108, dick=0., scheitel=True):
    kc, k = F.s.kc, F.m['ks']; ob = F.m['gesicht'].get('breit', 1)
    def f(P):
        p = (P-kc)/k; d = ei(p, (0, .012, .010), (.1215+dick, .1300+dick, .1250+dick)); cut = np.minimum(.014-p[:, 2]-.35*np.maximum(-p[:, 1], 0), vorn-seite*np.abs(p[:, 0])-p[:, 1]); d = vmax(d, cut, .014); d = vmax(d, unten-p[:, 1], .016); d = vmax(d, -ei(p*A([1, 1, 1])-A([0, 0, 0]), (0, -.010, .010), (.30, .044, .033)), .008); d = d+(.0045*np.exp(-(p[:, 0]/.0045)**2)*st(p[:, 1], .05, .09) if scheitel else 0); return d*k+strang_haar(p, 60, .0036)
    return f
def linie(C, y, y0, b, c, t=.8): return misch(C, c, t*st(b-np.abs(y-y0), -.0012, .0012))
def ohrring(F, r=.0062):
    for q, n in SEITEN: p = auf(F.kopf, F.s.kc+F.m['ks']*A([q*.02, -.040, .002]), (q, 0, 0), .06, .20)[0]+A([q*r*.35, 0, 0]); F.teile.append(Teil(f'Ohrring_{n}', MESSING, 'Kopf', netz=kugel(p, r, 10, 6), starr=True, decke=False))
# ---------------------------------------------------------------- Koechin
MASSE['koechin'] = dict(titel='Koechin', ks=1.10, ky=1.432, sy=1.182, sx=.176, hy=.775, hx=.100, kn=.448, fy=.095, ao=.242, au=.215, hs=1.03, hals=.057, ur=.040, ax=.0450, ay=.004, ar=(.0172, .0242), lid=50, iris='5B4A2E', haut=('F0BE9A', 'E2705F', 'B04A4C'), gesicht=dict(nase=.95, breit=1.06, wange=1.22, kinn=.95), mund=(-.0650, .031), laecheln=.013, zaehne=1, wimpern=1,
    rumpf=dict(b=(1.075, .006, .186, .165, .158), t=(.950, -.016, .206, .172, .184), p=(.850, .004, .194, .120, .160)), becken=(.190, .115, .158), bauchz=.215, seite=.205, schossr=.127, sohl=.001, huft=-.055, weit=.205, zupol=(1., -.1, -.2), schosspol=(1.2, .1, 0), axtvor=(-.05, .03, -.10), axtpol=2.0, angelsitz=(-.08, 0, 0), hub=.0062, kosthub=.06, schossvor=.13, angel=(-.07, .06, -.05), schritt=.52, hacktief=.92, **{'or': .068})
def bau_koechin(F):
    m = F.m; s = F.s; kc, k = s.kc, m['ks']; K = lambda P: (P-kc)/k; b = lambda *p: tuple(kc+k*A(p)); T = F.koerperteil; HB = haarfarbe(F, '5E3A24', '8A5A34', 'A06C40'); hy = m['hy']
    grund(F, HB, 'B8464C', (.90, -.07), aermel=.10); ohrring(F)
    T('Haar', HB, 'kopf', haarkappe(F, .106, .40, dick=.0024, scheitel=False), (b(-.16, -.14, -.16), b(.16, .17, .17)), .0080, dichte=1.1)
    for q, n in SEITEN:                                     # geschwungener Pony und Schlaefenlocke unter dem Tuch hervor
        W_ = []
        for pts, r in ((((.004, .110, -.072), (.034, .098, -.080), (.066, .076, -.078), (.090, .046, -.066)), (.0080, .0112, .0112, .0040)), (((.040, .112, -.055), (.072, .092, -.058), (.096, .064, -.050), (.108, .030, -.040)), (.0080, .0112, .0112, .0040)), (((.085, .090, -.034), (.103, .062, -.030), (.114, .020, -.026), (.113, -.022, -.028)), (.0075, .0110, .0095, .0025))):
            X = [auf(F.kopf, kc, norm(A([q*x, y, z])), .06, .24)[0] for x, y, z in pts]; t = np.linspace(0, 1, 13); i = np.minimum((t*3).astype(int), 2); g = t*3-i; Q = A(X); E_ = lambda j: Q[np.clip(j, 0, 3)]; g = g[:, None]; Y = .5*(2*E_(i)+(E_(i+1)-E_(i-1))*g+(2*E_(i-1)-5*E_(i)+4*E_(i+1)-E_(i+2))*g**2+(3*E_(i)-E_(i-1)-3*E_(i+1)+E_(i+2))*g**3); W_.append((Y, np.interp(t*3, range(4), r)*k*.92))
        sf_ = lambda P, W_=W_: ver(.0025, *[ver(.003, *[kapsel(P, Y[j], Y[j+1], R[j], R[j+1]) for j in range(12)]) for Y, R in W_])-.0005*np.sin((P[:, 1]+.6*np.abs(P[:, 0]))*1400)
        Z = np.concatenate([w[0] for w in W_]); T(f'Pony_{n}', HB, 'kopf', sf_, (Z.min(0)-.022, Z.max(0)+.022), .0046, dichte=1.2, anteil=.7)
    def dutt(P): p = K(P)-A([0, .150, .060]); w = np.arctan2(p[:, 0], p[:, 2]); return (ei(p, (0, 0, 0), (.054, .047, .054))+.0035*np.sin(w*5+p[:, 1]*70+3*np.sin(w)))*k
    T('Dutt', HB, 'kopf', dutt, (b(-.07, .085, -.01), b(.07, .215, .135)), .0062, dichte=1.1)
    # Tupfentuch als breites Band, vorn geknotet
    ne = lambda p: p[:, 1]-.062+.42*p[:, 2]
    def tuch(P): p = K(P); d = ei(p, (0, .012, .010), (.1312, .1397, .1347)); w = np.arctan2(p[:, 0], -p[:, 2]); return vmax(vmax(np.abs(d+.0015)-.0040-.0012*np.sin(ne(p)*230+1.2*np.sin(w*3)), np.abs(ne(p)-.012)-.0290, .006), -p[:, 1]-.105, .006)*k
    def tupf(P, N):
        p = K(P); w = np.arctan2(p[:, 0], -p[:, 2]); u = w*.128; v = ne(p); z = np.round(v/.0165); x = (u/.0190+.5*(z % 2)); r = np.hypot((x-np.round(x))*.0190, v-z*.0165); C = voll(P, '2F7F86'); C = misch(C, '1F5E68', .35*st(rauschen(P, 30, 2), 0, .8)); C = misch(C, 'F6E9CC', .95*st(.0042-r, -.0007, .0007)); return fleck(P, C, .05), leinen(P, P[:, 0], P[:, 1], .0003), .9+0*u
    T('Tuch', tupf, 'kopf', tuch, (b(-.17, -.13, -.17), b(.17, .20, .19)), .0070, dichte=1.2)
    X = K(auf(tuch, kc+k*A([.030, .110, -.05]), (0, .35, -1), -.05, .2))[0]
    def knoten(P):
        p = K(P)-X; d = ei(p, (0, 0, -.004), (.0155, .0135, .0125))
        for q, w in ((-1, .70), (1, .35)): R = drehung((0, 0, 1), q*w); e = (p@R)*A([q, 1, 1]); d = vmin(d, ei(e, (.034, .004, -.003), (.028, .0135+.0, .0075))+.0010*np.sin(e[:, 1]*420), .006)
        return d*k
    T('Knoten', tupf, 'kopf', knoten, (tuple(kc+k*(X-.075)), tuple(kc+k*(X+.075))), .0044, dichte=1.2)
    # Kittel
    ro = rockfeld(F, .020, hy-.095, .010); kit = oberteil(F, (.0660, .0600, .0560), .10, hy-.095, rock=ro, schnitt=hohl(rockfeld(F, .020, hy-.5, .010), hy-.030))
    def beere(P, N):
        u, v, arm, na = koord(F, P); nu = np.where(arm > .5, 7, 24); um_ = np.where(arm > .5, .40, 1.20); z = np.round(v/.044); x = u*nu+.5*(z % 2); r = np.hypot((x-np.round(x))*um_/nu, v-z*.044); C = voll(P, '9C3F55'); C = misch(C, '7C2C46', .40*st(rauschen(P, 13, 2), 0, .9)); C = misch(C, 'F0CBB0', .9*st(.0046-r, -.0008, .0008)); C = misch(C, '6E2A40', .5*naht(P[:, 1]-(hy-.080), .0016)); return fleck(P, C, .06), leinen(P, P[:, 0]+P[:, 2], P[:, 1], .0004)-.0020*na**6, .90+0*u
    T('Kittel', beere, 'kittel', kit, ((-.56, hy-.12, -.23), (.56, 1.30, .22)), .0108, raus=.010, anteil=1.1)
    ringe(F, 'Umschlag', lambda P, N, a, c: (misch(beere(P, N)[0], 'D98A86', .45+0*P[:, 0]), leinen(P, P[:, 0], P[:, 1], .0004), .9+0*P[:, 0]), .15, .0560, .0125, 1.9)
    T('Kragen', lambda P, N: (fleck(P, voll(P, 'F3E4C8'), .05), leinen(P, P[:, 0], P[:, 1], .0004), .9+0*P[:, 0]), 'rumpf', lambda P: kragen(F, P, m['sy']+.076, m['sy']+.030, m['hals']+.012, .70, .018, .30, .0052), ((-.15, m['sy']-.05, -.16), (.15, m['sy']+.10, .17)), .0050, anteil=1.4)
    # Schuerze
    ro2 = rockfeld(F, .031, hy-.29, .014); gr = lambda P: vmin(kit(P), ro2(P), .012)
    def latz(P): w = np.arctan2(P[:, 0], -P[:, 2])*.19; x = np.abs(P[:, 0]); y = P[:, 1]; u_ = vmax(np.abs(w)-.205, np.maximum(y-(hy+.150), hy-.270-y), .030); o = vmax(x-.105-.10*np.maximum(m['sy']-.10-y, 0), np.maximum(y-(m['sy']-.075), hy+.10-y), .020); return vmin(u_, o, .012)
    def schuerze(P): g = gr(P); return vmax(vmax(g-.0072, -g-.0050, .002), np.maximum(latz(P), P[:, 2]), .004)
    def creme(P, N): y = P[:, 1]; C = voll(P, 'F2E6CB'); C = misch(C, 'DCC59C', .35*st(rauschen(P, 9, 5), 0, .9)); C = linie(C, y, hy-.235, .0042, '2F7F86'); C = linie(C, y, hy-.222, .0018, '2F7F86'); C = linie(C, y, m['sy']-.094, .0030, '2F7F86'); g = np.abs(latz(P)+.009); C = misch(C, 'B99A6A', .5*naht(g, .0011)*(np.sin((P[:, 0]+y)*750) > -.2)); return fleck(P, C, .05), leinen(P, P[:, 0], y, .0005)-.0008*naht(g, .002), .92+0*y
    T('Schuerze', creme, 'kittel', schuerze, ((-.25, hy-.30, -.27), (.25, m['sy']-.05, .02)), .0085, raus=.012, anteil=1.2)
    ta = tasche(lambda P: gr(P)-.0060, (0, hy+.005, -.16), (.078, .058, .12), .0048, .016); T('Tasche', lambda P, N: (lambda C: (linie(C, P[:, 1], hy+.050, .0032, '2F7F86'), leinen(P, P[:, 0], P[:, 1], .0005), .92+0*P[:, 0]))(fleck(P, voll(P, 'E9DAB8'), .05)), 'kittel', ta, ((-.09, hy-.07, -.28), (.09, hy+.08, -.06)), .0070)
    ho = lambda P: vmin(kit(P), schuerze(P), .006); cr = lambda P, N: (fleck(P, voll(P, 'EBDCB9'), .05), leinen(P, P[:, 0], P[:, 1], .0004), .92+0*P[:, 0]); yb = hy+.140
    gurt(F, 'Schuerzenband', ho, [(math.sin(w)*.25, yb+.004*math.sin(w*2), -math.cos(w)*.22) for w in np.linspace(0, TAU, 14, endpoint=False)], .026, .0042, cr, 'kittel', n=72, zu=True)
    for q, n in SEITEN: gurt(F, f'Halsband_{n}', ho, [(q*.090, m['sy']-.095, -.18), (q*.092, m['sy']-.03, -.15), (q*.088, m['sy']+.045, -.07), (q*.080, m['sy']+.065, .015), (q*.050, m['sy']+.030, .12), (q*.004, m['sy']+.005, .15)], .024, .0045, cr, 'rumpf', n=44)
    a = A([0, yb, .20])
    for q, n in SEITEN: gurt(F, f'Schleife_{n}', kit, [a+A([q*.004, 0, 0]), a+A([q*.040, .026, 0]), a+A([q*.078, .012, 0]), a+A([q*.060, -.014, 0]), a+A([q*.008, -.003, 0])], .020, .0085, cr, 'kittel', n=26, tief=.0); gurt(F, f'Bandende_{n}', kit, [a+A([q*.006, -.004, 0]), a+A([q*.024, -.050, 0]), a+A([q*.030, -.110, 0])], .022, .0060, cr, 'kittel', n=16)
    F.knopf('Schleifenknoten', auf(kit, a*A([1, 1, 0]), (0, 0, 1), 0, .3)[0], (0, 0, 1), .014, cr, 'rumpf', .012)
    hose = hosenfeld(F, (.094, .084, .077), hy+.05, .135, breit=.86)
    T('Hose', lambda P, N: (lambda C: (fleck(P, misch(C, '4A4038', .40*st(.34-P[:, 1], 0, .16)), .07), leinen(P, P[:, 0]+P[:, 2], P[:, 1], .0005), .92+0*P[:, 0]))(misch(voll(P, '75655A'), '9A8876', .3*st(rauschen(P, 12, 4), 0, .9))), 'beine', hose, ((-.23, .11, -.21), (.23, hy+.08, .21)), .0125, raus=.060)
    for q, n in SEITEN:
        Fu = s.__dict__[f'bein{n}'][2]; sf = lambda P, n=n: F.stiefel(P, n, .165, .0560, 1.03); T(f'Stiefel_{n}', sohle_leder(F, n, '8E4A3A', kappe='74392E'), 'alles', sf, ((Fu[0]-.09, -.01, -.20), (Fu[0]+.09, .19, .11)), .0066, raus=.010); schnuerung(F, n, sf, .092, .128, 3, lambda P, N: (voll(P, 'EAD9B5'), .0004*np.sin(P[:, 0]*2500), .85+0*P[:, 0]))
# ---------------------------------------------------------------- Anglerin
MASSE['anglerin'] = dict(titel='Anglerin', ks=1.06, ky=1.440, sy=1.190, sx=.166, hy=.790, hx=.094, kn=.455, fy=.095, ao=.245, au=.218, hs=1.03, hals=.052, ur=.038, ax=.0430, ay=.002, ar=(.0150, .0215), lid=56, iris='4A6E73', haut=('E8B794', 'D67C68', 'A84C48'), gesicht=dict(nase=1.10, breit=.99, wange=1.05, kinn=1.05), mund=(-.0660, .030), laecheln=.012, zaehne=1, wimpern=1,
    rumpf=dict(b=(1.090, .012, .176, .155, .146), t=(.970, -.004, .172, .165, .148), p=(.860, .004, .172, .110, .140)), becken=(.172, .108, .146), bauchz=.185, seite=.190, schossr=.140, schosspol=(1.2, .1, 0), sitzz_bank=-.036, sohl=.006, huft=-.035, weit=.225, axtvor=(-.03, .03, -.04), axtpol=1.6, angel=(-.07, .03, 0), angelsitz=(-.05, 0, 0), hub=.0062, schossvor=-.12, stirn=(0, .010, -.062), schritt=.54, hacktief=.96, **{'or': .066})
def bau_anglerin(F):
    m = F.m; s = F.s; kc, k = s.kc, m['ks']; K = lambda P: (P-kc)/k; b = lambda *p: tuple(kc+k*A(p)); T = F.koerperteil; HB = haarfarbe(F, 'AAA59D', 'D3CEC4', 'ECE7DC'); hy = m['hy']
    grund(F, HB, 'A94A48', (.95, -.12), aermel=.55)
    T('Haar', HB, 'kopf', haarkappe(F, .092, .55, -.112, .001), (b(-.16, -.15, -.16), b(.16, .17, .17)), .0080, dichte=1.1)
    def dutt(P): p = K(P)-A([0, -.070, .132]); w = np.arctan2(p[:, 0], p[:, 1]); return (ei(p, (0, 0, 0), (.046, .040, .036))+.0032*np.sin(w*4+laenge(p[:, :2])*150))*k
    T('Dutt', HB, 'kopf', dutt, (b(-.06, -.13, .08), b(.06, -.01, .185)), .0060, dichte=1.1)
    # runde Brille
    R0 = .0285; bf = lambda P, N: (fleck(P, voll(P, 'A8452F'), .05), 0*P[:, 0], .32+0*P[:, 0]); W = np.linspace(0, TAU, 28, endpoint=False); I = []
    for q, n in SEITEN:
        c = A(m['auge'][n])+A([q*.001, -.0015, 0]); X = A([[math.cos(w)*R0, math.sin(w)*R0, 0] for w in W]); nei = np.stack([np.ones(28), X[:, 0], X[:, 1]], 1); zf = auf(F.kopf, c*A([1, 1, 0])+X, (0, 0, -1), 0, .25)[:, 2]; a_ = q*.20; X[:, 2] = a_*X[:, 0]; za = c[2]-m['ar'][1]*1.02
        X = X+A([c[0], c[1], min((zf-a_*(X[:, 0])).min()-.0030, za-.0035)]); F.teile.append(Teil(f'Glasrand_{n}', bf, 'Kopf', netz=strang(X, .0023, 8, True), grob=(strang(X[::2], .0024, 6, True), strang(X[::2], .0030, 4, True)), dichte=1.6, starr=True, decke=False)); I.append(X); o = X[np.argmax(q*X[:, 0])]
        B = [o+A([0, .003, 0]), auf(F.kopf, kc+k*A([q*.02, .018, -.040]), (q, 0, 0), .03, .25)[0]+A([q*.0030, 0, 0]), auf(F.kopf, kc+k*A([q*.02, .012, -.006]), (q, 0, 0), .03, .25)[0]+A([q*.0020, 0, 0])]; t = np.linspace(0, 1, 12)[:, None]; F.teile.append(Teil(f'Buegel_{n}', bf, 'Kopf', netz=strang(bo := (1-t)**2*B[0]+2*t*(1-t)*(2*B[1]-.5*B[0]-.5*B[2])+t*t*B[2], .0020, 7), grob=(strang(bo[[0, 2, 4, 6, 8, 9, 10, 11]], .0021, 5), strang(bo[[0, 3, 6, 8, 10, 11]], .0026, 4)), dichte=1.4, starr=True, decke=False))
    a, c = [X[np.argmin(q*X[:, 0])]+A([0, .006, 0]) for (q, _), X in zip(SEITEN, I)]; t = np.linspace(0, 1, 9); F.teile.append(Teil('Brillensteg', bf, 'Kopf', netz=strang([a*(1-x)+c*x+A([0, .006, -.0030])*math.sin(math.pi*x) for x in t], .0022, 7), dichte=1.5, starr=True, decke=False))
    # Eimerhut
    ne = lambda p: p[:, 1]+.10*p[:, 2]
    def krone(P): p = K(P); y = ne(p); r = np.hypot(p[:, 0]*1.03, p[:, 2]-.008); d = vmax(r-(.139-.17*np.maximum(y-.06, 0)), y-.172, .035); return vmax(d, .060-y, .006)*k*.97
    def krempe(P): p = K(P); y = ne(p); w = np.arctan2(p[:, 0], -p[:, 2]); r = np.hypot(p[:, 0]*1.03, p[:, 2]-.008); g = y-(.080-.62*(r-.130)+.006*np.sin(w*3+.8)*st(r, .13, .19)); return vmax(vmax(np.abs(g)*.86-.0066, r-.198-.004*np.sin(w*2), .006), .124-r, .004)*k
    def canvas(P, N): p = K(P); r = np.hypot(p[:, 0]*1.03, p[:, 2]-.008); w = np.arctan2(p[:, 0], -p[:, 2]); y = ne(p); C = voll(P, '7D8458'); C = misch(C, '5C6340', .45*st(rauschen(P, 14, 3), 0, .9)); g = np.where(r > .142, np.abs(((r-.142)/.0135) % 1-.5)*.0135, 1.); C = misch(C, '4E5436', .55*naht(g, .0011)); return fleck(P, C, .06), leinen(P, P[:, 0]+P[:, 2], P[:, 1], .0005)-.0008*naht(g, .0016), .93+0*r
    T('Hut', canvas, 'kopf', krone, (b(-.17, .03, -.17), b(.17, .21, .18)), .0085); T('Hutkrempe', canvas, 'kopf', krempe, (b(-.23, -.01, -.22), b(.23, .14, .23)), .0058, anteil=1.5)
    hb = [kc+k*A([math.sin(w)*.16, .098-.10*(-math.cos(w)*.139+.008), -math.cos(w)*.16+.008]) for w in np.linspace(0, TAU, 12, endpoint=False)]; gurt(F, 'Hutband', krone, hb, .026, .0042, lambda P, N: (fleck(P, voll(P, 'B4442F'), .06), leinen(P, P[:, 0], P[:, 1], .0005), .9+0*P[:, 0]), 'kopf', n=60, zu=True)
    # Koeder am Hutband: Feder und roter Schwimmer
    X = auf(krone, kc+k*A([.0, .104, .0]), (.80, 0, -.60), 0, .3)[0]; no = norm(A([.80, .1, -.60])); se = norm(np.cross(no, (0, 1, 0)))
    def feder(P): t = np.clip(((P-X)@norm(se*.35+A([0, 1., 0])))/.075, 0, 1); c = X+no*.006+t[:, None]*.075*norm(se*.35+A([0, 1., 0])); q_ = P-c; br = .0105*np.sin(np.pi*np.clip(t*.92+.06, 0, 1))**.7+.0008; return (np.hypot((q_@se)/br, np.hypot(q_@no, q_[:, 1]*.8)/.0028)-1)*.0024
    T('Feder', lambda P, N: (lambda t: (misch(misch(voll(P, 'E7D9BC'), '3E8C93', st(t, .45, .6)), '27424A', st(t, .82, .92)), .0008*np.sin(P[:, 1]*2600+(P@se)*900), .8+0*t))((P-X)@A([0, 1., 0])/.072), 'kopf', feder, (X-.06, X+.10), .0030, decke=False, anteil=.6); F.teile.append(Teil('Hutkugel', lambda P, N: (np.where(P[:, 1:2] > X[1], hx('C23B2C'), hx('F6EFDD')), 0*P[:, 0], .3+0*P[:, 0]), 'Kopf', netz=kugel(X+no*.009-se*.004, .0105, 14, 9), starr=True, decke=False))
    # Rollkragen
    def rolle(P): c = A([0, m['sy']+.052, .012]); d = ellring(P, c, m['hals']+.012, m['hals']+.012, .0135, 1.35); d = vmin(d, ellring(P, c+A([0, -.022, .0]), m['hals']+.020, m['hals']+.020, .0135, 1.2), .006); u, _ = um(P, c, c+A([0, 1, 0])); return (d-.0016*np.abs(np.sin(u*36*math.pi)))*.75
    T('Rollkragen', lambda P, N: (lambda u: (fleck(P, misch(voll(P, 'B4402F'), '7C2620', .7*(1-np.abs(np.sin(u*36*math.pi)))**2), .05), 0*u, .93+0*u))(um(P, (0, 1, .012), (0, 2, .012))[0]), 'haut', rolle, ((-.11, m['sy']-.02, -.10), (.11, m['sy']+.10, .13)), .0056, anteil=1.1)
    # Wachsjacke
    un = hy-.225; ro = rockfeld(F, .022, un, .012, (.096, .098)); jk = oberteil(F, (.0690, .0630, .0600), .84, un, d0=.004, rock=ro, falt=.0065, hals=.026, schnitt=hohl(rockfeld(F, .022, un-.4, .012, (.096, .098)), hy-.045))
    def wachs(P, N): u, v, arm, na = koord(F, P); r = rauschen(P, 11, 3); C = voll(P, 'C98E2B'); C = misch(C, 'E2B24E', .45*st(r, .1, .9)); C = misch(C, '9A651C', .45*st(-r, .1, .9)); g = P[:, 1]-(un+.014); C = misch(C, '6E4715', .6*naht(g, .0012)+.35*na**4); return fleck(P, C, .06), .0007*rauschen(P*A([1, .5, 1]), 60, 5)-.0018*na**6-.0008*naht(g, .002), .50+.10*r
    T('Jacke', wachs, 'kittel', jk, ((-.60, un-.02, -.22), (.60, 1.30, .22)), .0108, raus=.010, anteil=1.15)
    ringe(F, 'Buendchen', lambda P, N, a, c: (fleck(P, voll(P, '8A5A1C'), .06), .0006*rauschen(P, 90, 4), .55+0*P[:, 0]), .86, .0485, .0085, 2.0)
    kord = lambda P, N: (lambda w: (fleck(P, misch(voll(P, '5B3A22'), '7E5432', .5+.5*np.sin(w)), .06), .0006*np.sin(w), .95+0*w))(np.arctan2(P[:, 0], -P[:, 2])*95)
    T('Kragen', kord, 'rumpf', lambda P: kragen(F, P, m['sy']+.074, m['sy']+.020, m['hals']+.036, .62, .030, .45, .0070), ((-.18, m['sy']-.06, -.19), (.18, m['sy']+.10, .20)), .0058, anteil=1.4)
    gurt(F, 'Leiste', jk, [(0, m['sy']+.012, -.10), (0, m['sy']-.06, -.15), (0, 1.02, -.17), (0, .92, -.17), (0, hy+.02, -.17), (0, hy-.10, -.17), (0, un+.012, -.17)], .046, .0058, wachs, 'kittel', n=44, tief=.002)
    lx = lambda P: vmin(jk(P), vmax(jk(P)-.0052, np.abs(P[:, 0])-.021, .002), .002)
    for i, y in enumerate((1.150, 1.060, .970, .880, .790)): X2 = auf(lx, (0, y, 0), (0, 0, -1), 0, .3)[0]; F.knopf(f'Knopf{i}', X2, (0, .05, -1), .0105, MESSING, 'kittel')
    for q, n in SEITEN:
        X3 = auf(jk, (q*.105, hy+.010, 0), (q*.30, 0, -1), 0, .3)[0]; R3 = drehung((0, 1, 0), -q*.32); ta = tasche(jk, X3, (.052, .060, .050), .0085, .014, R3); kl = tasche(jk, X3+A([0, .050, 0]), (.057, .021, .055), .0135, .010, R3)
        T(f'Tasche_{n}', wachs, 'kittel', ta, (X3-.095, X3+.095), .0070); T(f'Klappe_{n}', wachs, 'kittel', kl, (X3+A([-.09, -.0, -.09]), X3+A([.09, .09, .09])), .0060); X4 = auf(lambda P: jk(P)-.0135, (X3[0], X3[1]+.040, 0), (q*.30, 0, -1), 0, .3)[0]; F.knopf(f'Bundknopf_{n}', X4, (q*.3, 0, -1), .0085, MESSING, 'kittel')
    h0 = hosenfeld(F, (.086, .068, .056), hy+.05, .325, breit=.82); hose = lambda P: h0(P)+.020*st(.415-P[:, 1], 0, .05); T('Hose', lambda P, N: (fleck(P, misch(voll(P, '4C4F5C'), '6B6F7C', .4*st(rauschen(P, 14, 4), 0, .9)), .07), leinen(P, P[:, 0]+P[:, 2], P[:, 1], .0005), .92+0*P[:, 0]), 'beine', hose, ((-.21, .30, -.19), (.21, hy+.08, .19)), .0130, raus=.060, anteil=.7)
    def gummi(P, N, n=''): y = P[:, 1]; C = voll(P, '3F6B4B'); C = misch(C, '5C8E62', .45*st(rauschen(P, 10, 6), 0, .9)); C = linie(C, y, .352, .009, 'D9C27A', .95); C = misch(C, '2B3A2C', st(.0165-y, -.0012, .0012)); C = misch(C, 'D9C27A', .9*st(.0278-y, -.0012, .0012)*st(y, .0150, .0170)); return fleck(P, C, .05), .0005*rauschen(P, 30, 3)+np.where(y < .0165, .0008*np.sin(P[:, 2]*420), 0), np.where(y < .0165, .8, .28+0*y)
    for q, n in SEITEN: Fu = s.__dict__[f'bein{n}'][2]; Kn = s.__dict__[f'bein{n}'][1]; T(f'Stiefel_{n}', gummi, 'alles', lambda P, n=n: F.stiefel(P, n, .366, .0700, 1.05), ((Fu[0]-.10, -.01, -.20), (Fu[0]+.10, .39, .12)), .0074, raus=.010, anteil=1.1)
# ---------------------------------------------------------------- Nachbar
MASSE['nachbar'] = dict(titel='Nachbar', ks=1.03, ky=1.512, sy=1.264, sx=.166, hy=.858, hx=.088, kn=.482, fy=.096, ao=.262, au=.234, hs=1.05, hals=.050, ur=.036, ax=.0440, ay=.004, ar=(.0170, .0245), lid=46, iris='6A4122', haut=('A56C46', 'A9503C', '7E3A33'), gesicht=dict(nase=1.02, breit=.98, wange=1.0, kinn=1.06), mund=(-.0660, .031), laecheln=.011, zaehne=1,
    rumpf=dict(b=(1.150, .014, .170, .162, .130), t=(1.020, .002, .150, .165, .124), p=(.915, .004, .152, .108, .124)), becken=(.150, .104, .126), bauchz=.165, seite=.172, schossr=.088, weit=.08, axtvor=(-.03, .03, -.04), angel=(-.03, 0, 0), angelsitz=(-.05, 0, 0), schritt=.64, **{'or': .062})
def bau_nachbar(F):
    m = F.m; s = F.s; kc, k = s.kc, m['ks']; K = lambda P: (P-kc)/k; b = lambda *p: tuple(kc+k*A(p)); T = F.koerperteil; HB = haarfarbe(F, '3A2620', '6A4836', '8A6148'); hy = m['hy']; sy = m['sy']
    grund(F, HB, '8A3F38', (1.10, -.06), aermel=.55)
    # Locken: viele Schnecken auf der Kopfkappe
    L = []; n = 118; z_ = np.random.default_rng(5)
    for i in range(n):
        y = 1-2*(i+.5)/n; w = i*2.39996; r = math.sqrt(1-y*y); d = A([r*math.cos(w), y, r*math.sin(w)]); p = A([0, .020, .012])+d*A([.116, .128, .118])
        if p[1] < .104-.36*abs(p[0]) and p[2] < .030 and not (abs(p[0]) > .096 and p[1] > .020): continue
        if p[1] < -.085: continue
        L.append((p+d*z_.uniform(-.002, .012), z_.uniform(.029, .039), d))
    C_ = A([l[0] for l in L]); R_ = A([l[1] for l in L]); D_ = A([l[2] for l in L])
    def locken(P):
        p = K(P); d = ei(p, (0, .018, .012), (.119, .130, .121)); d = vmax(d, np.minimum(.022-p[:, 2], .088-.45*np.abs(p[:, 0])-p[:, 1]), .015); d = vmax(d, -.085-p[:, 1], .012); q = p[:, None]-C_[None]; l = laenge(q); f = l-R_; i = np.argmin(f, 1); j = np.arange(len(p)); v = q[j, i]; n_ = D_[i]; h = (v*n_).sum(1); e = norm(np.cross(n_, A([.31, .87, .38]))); g = np.cross(n_, e); w = np.arctan2((v*g).sum(1), (v*e).sum(1)); rr = np.sqrt(np.maximum(l[j, i]**2-h*h, 0)); return vmin(d, f[j, i]+.0030*np.sin(w+rr*270), .013)*k*.85
    def lockenfarbe(P, N): p = K(P); q = p[:, None]-C_[None]; i = np.argmin(laenge(q)-R_, 1); j = np.arange(len(p)); h = (q[j, i]*D_[i]).sum(1)/R_[i]; g = rauschen(p, 70, 6); C = misch(voll(P, '35221B'), '6E4A36', st(h+.25*g, .35, 1.05)); C = misch(C, '8C6246', .5*st(N[:, 1]+.2*g, .45, 1.)); return fleck(P, C, .06), .0008*g, .66+0*h
    T('Locken', lockenfarbe, 'kopf', locken, (b(-.18, -.13, -.17), b(.18, .20, .19)), .0064, dichte=1.1, anteil=2.3)
    # Norwegerpullover
    sa = hy+.020; hose = hosenfeld(F, (.086, .068, .060), hy+.075, .165, breit=.82); pu = oberteil(F, (.0610, .0540, .0480), .84, sa, rock=lambda P: hose(P*A([1, 0, 1])+A([0, 1, 0])*np.minimum(P[:, 1:2], hy+.055))-.0085+.10*np.maximum(P[:, 1]-hy-.055, 0), d0=.008, falt=.0060, hals=.004)
    T0 = A([0, sy+.055, .010])
    def strickfarbe(P, N):
        u, v, arm, na = koord(F, P); nu = np.where(arm > .5, 26, 74); h, f = strick(u, v, nu, .0125, .0016); rho = laenge((P-T0)*A([1, 1.15, 1])); w = um(P, T0, T0+A([0, 1, 0]))[0]; C = voll(P, 'EADBBB'); x = np.abs((w*22) % 1-.5)*2; x2 = np.abs((w*44) % 1-.5)*2
        for r0, br, c in ((.108, .0060, '2F6F78'), (.196, .0060, '2F6F78'), (.216, .0035, 'B9532F')): C = linie(C, rho, r0, br, c, .95)
        ra = np.abs(rho-.152)/.030+x; C = misch(C, 'B9532F', .95*st(1-ra, -.06, .06)); C = misch(C, 'EADBBB', .95*st(.42-ra, -.06, .06)); C = misch(C, '2F6F78', .95*st(.0055-np.hypot(rho-.152, 0*x)-.004*x2, -.0008, .0008)*(x > .75)); zz = np.abs(rho-.184-.006*(x2-.5)); C = misch(C, '2F6F78', .9*st(.0030-zz, -.0010, .0010))
        nc = np.where(arm > .5, 8, 22); br = np.where(arm > .5, .34, .98)/nc; z = np.round(v/.042); xx = u*nc+.5*(z % 2); C = misch(C, '2F6F78', .9*st(.0046-np.abs(xx-np.round(xx))*br-np.abs(v-z*.042)*.9, -.0010, .0010)*(rho > .245)); C = C*(1-.26*(1-f)[:, None]); return fleck(P, C, .05), h-.0016*na**6, .95+0*u
    T('Pullover', strickfarbe, 'rumpf', pu, ((-.62, sa-.02, -.18), (.62, 1.37, .18)), .0115, raus=.010, anteil=1.1)
    bf = lambda n: (lambda P, N, a=(0, 0, .008), c=(0, 1, .008): (lambda r: (fleck(P, misch(voll(P, '3A7E86'), '1F525C', .75*(1-r)**2), .05), .0014*r, .95+0*r))(np.abs(np.sin(um(P, a, c)[0]*n*math.pi))))
    def saum(P): u, _ = um(P, (0, 0, .008), (0, 1, .008)); return vmax(np.abs(pu(P*A([1, 0, 1])+A([0, sa+.045, 0]))+.002-.0012*np.abs(np.sin(u*66*math.pi)))-.0085, np.abs(P[:, 1]-(sa+.012))-.026, .008)
    T('Saum', bf(66), 'rumpf', saum, ((-.21, sa-.03, -.18), (.21, sa+.06, .18)), .0075); ringe(F, 'Buendchen', lambda P, N, a, c: bf(26)(P, N, a, c), .88, .0420, .0090, 2.6)
    # Schal: zwei Schlingen, ein langes und ein kurzes Ende
    def schlinge(P):
        u, _ = um(P, (0, 0, .012), (0, 1, .012)); f = .0035*np.sin(u*TAU*9+P[:, 1]*60)+.0016*np.abs(np.sin(u*60*math.pi)); c = A([0, sy+.058, .010]); q = P-c; k1 = q-A([0, 1., 0])*0; a = ellring(q@drehung((1, 0, 0), .16), (0, .006, 0), .078, .080, .0255, 1.15); e = ellring(q@drehung((1, 0, 0), -.22), (.004, -.017, -.003), .089, .091, .0265, 1.12); return (vmin(a, e, .022)-f)*.8
    rost = ('B9532F', '8C3A22')
    def schalfarbe(P, N): u, v = um(P, (0, 0, .012), (0, 1, .012)); h, f = strick(u*3+P[:, 1]*4, P[:, 1]+P[:, 0]*.4, 24, .0105, .0016); C = voll(P, rost[0]); C = misch(C, rost[1], .65*(1-f)); C = misch(C, 'D97A4A', .3*st(f, .6, 1)); return fleck(P, C, .06), h, .95+0*u
    T('Schal', schalfarbe, 'haut', schlinge, ((-.16, sy-.05, -.16), (.16, sy+.14, .16)), .0066, anteil=1.1)
    def endfarbe(P, N): y = P[:, 1]; h, f = strick(P[:, 0]*8+20, y, 1.6*6, .0105, .0016); C = voll(P, rost[0]); C = misch(C, rost[1], .65*(1-f)); C = linie(C, ((y-sa) % .085), .040, .010, 'EADBBB', .9); return fleck(P, C, .06), h, .95+0*y
    for i, (x, y1, y0) in enumerate(((.052, sy-.02, sy-.345), (-.012, sy-.03, sy-.215))):
        pts = [(x*.7, y1+.010, -.13), (x*.95, y1-.06, -.16), (x, (y1+y0)/2, -.17), (x*1.05, y0, -.17)]; Xe, Ne = gurt(F, f'Schalende{i}', lambda P: pu(P)-(.004 if i else 0), pts, .062, .0125, endfarbe, 'rumpf', n=34, tief=.002, rund=0) if 0 else F.auflage(lambda P, i=i: pu(P)-(.0 if i else .004), f'Schalende{i}', endfarbe, 'rumpf', pts, .062, .0125, n=34, tief=.002)
        e, no = Xe[-1], Ne[-1]; se = norm(np.cross(A([0, 1., 0]), no))
        for j in range(6): p0 = e+se*(-.026+.0104*j)+no*.005; F.teile.append(Teil(f'Franse{i}{j}', schalfarbe, 'rumpf', feld=lambda P, p0=p0, j=j, no=no: kapsel(P, p0+A([0, .006, 0]), p0+A([.002*((j % 3)-1), -.030-.004*(j % 2), 0])+no*.001, .0042, .0050), box=(p0-A([.014, .048, .014]), p0+A([.014, .018, .014])), h=.0032, decke=False, anteil=.25))
    # Hose, Umschlag, Stiefel
    def chino(P, N): y = P[:, 1]; C = voll(P, '6F6A4A'); C = misch(C, '8D8762', .35*st(rauschen(P, 12, 4), 0, .9)); C = misch(C, '4E4A33', .4*st(.36-y, 0, .16)); g = np.where(np.abs(P[:, 0]) > m['hx'], np.abs(P[:, 2]-.004), 1.); C = misch(C, '3E3A28', .5*naht(g, .0014)); return fleck(P, C, .07), .0003*np.sin((P[:, 0]+y+P[:, 2])*TAU/.0062)-.0012*naht(g, .002), .9+0*y
    T('Hose', chino, 'beine', hose, ((-.20, .14, -.18), (.20, hy+.10, .18)), .0120, raus=.010)
    for q, n in SEITEN:
        Fu = s.__dict__[f'bein{n}'][2]; c = A([Fu[0], .186, .010]); um_ = lambda P, c=c: (lambda q_: np.hypot(np.hypot(q_[:, 0], q_[:, 2])-.0625-.0010*np.sin(np.arctan2(q_[:, 0], q_[:, 2])*4+1), q_[:, 1]/2.0)-.0092)(P-c)*.65
        T(f'Umschlag_{n}', lambda P, N: (lambda r: (misch(r[0], 'B9B28C', .5+0*P[:, 0]), r[1], r[2]))(chino(P, N)), 'alles', um_, (c-A([.085, .035, .085]), c+A([.085, .035, .085])), .0068)
        sf = lambda P, n=n: F.stiefel(P, n, .195, .0525, 1.0); T(f'Stiefel_{n}', sohle_leder(F, n, '6A3F2C', sohle='E6D8BC', rahmen='C8A878'), 'alles', sf, ((Fu[0]-.09, -.01, -.20), (Fu[0]+.09, .22, .11)), .0064, raus=.010); schnuerung(F, n, sf, .094, .150, 4, lambda P, N: (voll(P, 'F0E2C0'), .0004*np.sin(P[:, 0]*2500), .85+0*P[:, 0]))
leute.BAU.update(koechin=bau_koechin, anglerin=bau_anglerin, nachbar=bau_nachbar)
