"""Requisiten: Ursprung = Griffpunkt, +Y entlang des Stiels zur Daumenseite, -Z ueber die Fingerknoechel. Bau: blender -b --factory-startup -P props.py [-- name ...]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); sys.dont_write_bytecode = True
from stoffe import *
import random
def holz(P, c, d, laengs=(0, 1, 0), f=1.):
    a = norm(laengs); q = P-np.outer(P@a, a)*.86; n = rauschen(q, 34*f, 3)+.5*rauschen(q, 80*f, 5); r = np.sin((laenge(q)*230*f+3.2*n)); C = voll(P, c); C = misch(C, d, .50*st(r, .1, 1)+.22*st(n, .1, .9)); return fleck(P, C, .06), .0004*r, .62+.10*n*.5
def bauteil(name, farbe, feld=None, box=None, h=.004, netz=None, ziel=None): return dict(name=name, farbe=farbe, feld=feld, box=box, h=h, netz=netz, ziel=ziel)
def stahl(P, c='9AA3A8'): n = rauschen(P*A([1, .2, 1]), 120, 2); return fleck(P, voll(P, c), .07), .00012*n, .36+.08*n
def axt():
    K = .500
    def stiel(P):
        z = .010*np.sin((P[:, 1]+.235)*TAU/.86)*st(P[:, 1], -.12, .0)*0+P[:, 2]; y = P[:, 1]; k = st(-.185-y, 0, .05); w = np.hypot(P[:, 0]/(.0132+.0035*k), z/(.0190+.0060*k)); return vmax((w-1)*.0135, np.maximum(-.235-y, y-.552), .008)
    def kopf(P):
        x = np.abs(P[:, 0]); y = P[:, 1]-K; u = -P[:, 2]; b = .030+.024*st(u, .02, .118)-.006*st(-u, .0, .05); mi = -.004*st(u, .03, .118); d1 = np.abs(y-mi)-b; di = .0195*(1-st(u, .018, .118)**.8)+.0012; d2 = x-di; bog = np.maximum(u-(AX_S-.010*((y-mi)/.054)**2), -u-.046); return vmax(vmax(d1, d2, .006), bog, .003)
    def kf(P, N): u = -P[:, 2]; C, h, r = stahl(P, '6F7A80'); s = st(u, .088-.05*(P[:, 1]-K)**2, .093); C = misch(C, 'D9E0E0', s); C = misch(C, '8E3A2C', .85*st(.040-u, 0, .003)*st(u+.050, 0, .003)); return C, h, r*(1-.35*s)
    def hf(P, N): C, h, r = holz(P, 'C98B4E', '8A5528'); y = P[:, 1]; C = misch(C, '8E3A2C', st(-.158-y, -.001, .001)*st(y+.176, -.001, .001)*0+st(-.200-y, -.001, .001)); return C, h, r
    return [bauteil('Stiel', hf, stiel, ((-.03, -.25, -.04), (.03, .57, .04)), .0055), bauteil('Kopf', kf, kopf, ((-.035, .42, -.135), (.035, .58, .065)), .0040)], {}
AX_S = .118
def rinde(P, c='7A5230', d='4C3220'): u, v = um(P, (0, 0, 0), (0, 1, 0)); n = rauschen(np.stack([np.cos(u*TAU)*.07, v*.22, np.sin(u*TAU)*.07], 1), 95, 2); return misch(fleck(P, voll(P, c), .1), d, .7*st(n, -.1, .6)), .0016*n, .88+.05*n
def scheit(halb=False):
    R, L = .058, .30
    def f(P):
        w = np.arctan2(P[:, 0], P[:, 2]); r = np.hypot(P[:, 0], P[:, 2])-R-.0022*np.sin(3*w+1)-.0012*np.sin(9*w+P[:, 1]*14); d = vmax(r, np.abs(P[:, 1])-L/2, .006); return vmax(d, -P[:, 0]+.0012*np.sin(P[:, 1]*90)+.001*np.sin(P[:, 2]*160), .003) if halb else d
    def c(P, N):
        C, h, r = rinde(P); s = st(np.abs(N[:, 1]), .55, .75); q = np.hypot(P[:, 0]*1.05+.004, P[:, 2]-.003); g = np.sin(q*640+1.2*rauschen(P, 40, 2)); H = misch(voll(P, 'E8C48C'), 'BD8748', .6*st(g, 0, 1)); H = misch(H, '9A6434', st(q, .050, .056)); C = C*(1-s[:, None])+H*s[:, None]; h = h*(1-s)+.0003*g*s
        if halb: i = st(-N[:, 0], .6, .8)*st(.055-np.abs(P[:, 2]), 0, .003); F, h2, r2 = holz(P, 'EBC98F', 'C08A4C', f=.8); C = C*(1-i[:, None])+F*i[:, None]; h = h*(1-i)+h2*2*i
        return C, h, r
    return [bauteil('Scheit', c, f, ((-.07, -.17, -.07), (.07, .17, .07)), .0052)], {}
def loeffel():
    sp = -.262
    def f(P):
        y = P[:, 1]; s = kapsel(P, (0, .062, 0), (0, sp+.05, 0), .0088, .0066); s = vmin(s, ei(P, (0, .062, 0), (.0098, .013, .0098)), .008); l = ei(P, (0, sp+.027, 0), (.0225, .033, .0100)); d = vmin(s, l, .014); return vmax(d, -ei(P, (0, sp+.027, -.0100), (.0170, .0265, .0095)), .004)
    def c(P, N): C, h, r = holz(P, 'D6A161', '9C6732'); return misch(C, '7C4A26', .55*st(-.215-P[:, 1], 0, .02)), h, r
    return [bauteil('Loeffel', c, f, ((-.03, -.275, -.02), (.03, .085, .02)), .0026)], {}
def rute():
    L = 2.05; y = np.concatenate([np.linspace(.165, L, 40)]); bie = lambda y: A([0, y, -.030*(max(0, y)/L)**2.4]); r = np.interp(y, [.16, .5, L], [.0082, .0068, .0022]).copy()
    for i, a in enumerate(y): r[i] *= 1.0
    T = [bauteil('Rute', None, netz=strang([bie(a) for a in y], r, 12))]
    def bam(P, N): k = np.min(np.abs(P[:, 1:2]-A([[.36, .58, .82, 1.07, 1.32, 1.58, 1.82]])), 1); C = fleck(P, voll(P, 'CDA557'), .10); C = misch(C, '8A6428', .8*st(.006-k, 0, .004)); C = misch(C, 'A33A2C', st(P[:, 1], 1.985, 1.990)); C = misch(C, 'B5402E', st(.012-np.abs(P[:, 1]-.200), 0, .002)); return C, .0009*naht(k, .003), .42+0*k
    T[0]['farbe'] = bam
    def kork(P, N): n = rauschen(P, 180, 2)+.6*rauschen(P, 420, 3); C = misch(voll(P, 'D9AE77'), '9C6B3C', .6*st(n, .25, .8)); return C, .0004*n, .82+0*n
    T.append(bauteil('Kork', kork, lambda P: vmin(kapsel(P, (0, -.225, 0), (0, .115, 0), .0136, .0132), ei(P, (0, -.232, 0), (.0170, .016, .0170)), .008), ((-.025, -.26, -.025), (.025, .14, .025)), .0042))
    me = lambda P, N: stahl(P, 'C99B45'); T.append(bauteil('Huelse', me, netz=dreh([(0, .124), (.0128, .124), (.0132, .128), (.0105, .172), (0, .172)], (0, 0, 0), n=14)))
    for i, a in enumerate((.52, .95, 1.38, 1.75)): c = bie(a); rr = .0085-.0014*i; T.append(bauteil(f'Oese{i}', me, netz=strang([c+A([math.sin(TAU*j/10)*rr, 0, -.004-rr*1.1+math.cos(TAU*j/10)*rr]) for j in range(10)], .0011, 5, True)))
    T.append(bauteil('Spitzenring', me, netz=strang([bie(L)+A([math.sin(TAU*j/10)*.0045, .0045+math.cos(TAU*j/10)*.0045, 0]) for j in range(10)], .0010, 5, True))); return T, dict(Spitze=bie(L)+A([0, .004, 0]))
def schwimmer():
    def c(P, N): y = P[:, 1]; C = voll(P, 'F3E7CC'); C = misch(C, 'C93D2B', st(y, .0015, .0025)); C = misch(C, '2F3A44', st(.0022-np.abs(y-.002), 0, .0008)); C = misch(C, 'E8B63C', st(y, .036, .037)); return fleck(P, C, .05), 0*y, .28+0*y
    return [bauteil('Schwimmer', c, lambda P: ver(.008, ei(P, (0, 0, 0), (.0150, .0215, .0150)), kapsel(P, (0, 0, 0), (0, .052, 0), .0034, .0028), kapsel(P, (0, 0, 0), (0, -.040, 0), .0028, .0018)), ((-.02, -.05, -.02), (.02, .062, .02)), .0022)], dict(Leine=A([0, -.040, 0]))
def feuerstelle():
    z = random.Random(31); T = []; n = 13; w = 0; br = [z.uniform(.8, 1.25) for _ in range(n)]; su = sum(br); a = 0
    def stein(c, r, R, sd):
        ns = [norm(A([z.gauss(0, 1), z.gauss(0, .8), z.gauss(0, 1)])) for _ in range(9)]; of = [z.uniform(.74, .95) for _ in ns]
        def f(P):
            q = (P-c)@R/r; d = laenge(q)-1.0; d = vmax(d, np.max([q@k-o for k, o in zip(ns, of)], 0), .22); return d*min(r)*.85+.0035*rauschen(P, 26, sd)
        return f
    for i in range(n):
        a += br[i]/su*TAU*.5; b = br[i]/su*TAU*.5*.535; ho = z.uniform(.110, .170); r = A([.135*z.uniform(.95, 1.10), ho, math.sin(b)*.545*1.42]); R = rot3 = drehung((0, 1, 0), -a)@drehung((0, 0, 1), z.uniform(-.12, .12)); c = A([math.cos(a)*.520, .048, math.sin(a)*.520]); f = stein(c, r, R, i+3); sc = ('8B8F93', '9A938A', '7C8288', 'A39B8C', '858078')[z.randrange(5)]
        ff = lambda P, f=f: vmax(f(P), -.052-P[:, 1], .004)
        def farb(P, N, sc=sc, i=i): n_ = rauschen(P, 38, i+1); k = rauschen(P, 130, i+2); C = fleck(P, voll(P, sc), .12); C = misch(C, 'C2BDB0', .35*st(n_, .2, .9)); C = misch(C, '6E8A4A', .55*st(N[:, 1], .2, .8)*st(rauschen(P, 17, 9)+.25*k, .35, .75)*st(np.hypot(P[:, 0], P[:, 2]), .50, .58)); C = misch(C, '2A2624', .80*st(.500-np.hypot(P[:, 0], P[:, 2])+.03*n_, -.03, .07)); return C, .0011*k+.002*n_, .86+.06*k
        e = r.max()*1.12; T.append(bauteil(f'Stein{i}', farb, ff, (c-e, c+e), .0110)); a += br[i]/su*TAU*.5
    asche = lambda P: vmax(ei(P, (0, -.052, 0), (.520, .112, .520))+.006*rauschen(P, 24, 4)+.003*rauschen(P, 60, 6), -.050-P[:, 1], .004)
    def af(P, N): k = rauschen(P, 30, 7)+.7*rauschen(P, 95, 8); C = misch(voll(P, '4A4541'), '8F8982', .75*st(k, .0, .9)); C = misch(C, '1D1A19', .75*st(-k, .15, .8)); return C, .0018*rauschen(P, 170, 3)+.0012*k, .96+0*k
    T.append(bauteil('Asche', af, asche, ((-.56, -.06, -.56), (.56, .08, .56)), .0140))
    lage = [((-.30, .075, -.10), (.27, .115, .13), .046), ((.27, .078, -.17), (-.24, .125, .17), .043), ((-.06, .085, .30), (.05, .175, -.26), .042), ((-.27, .150, .16), (.21, .215, -.12), .038), ((.22, .160, .20), (-.13, .245, -.15), .036), ((-.17, .215, -.17), (.15, .255, .13), .031)]
    for i, (p, q, r) in enumerate(lage):
        p, q = A(p), A(q); d = norm(q-p)
        def f(P, p=p, q=q, d=d, r=r, i=i): t = (P-p)@d; m = P-p-t[:, None]*d; w = np.arctan2(m@norm(np.cross(d, (0, 1, 0))), m[:, 1]); k = r*(1+.05*np.sin(3*w+i)+.025*np.sin(8*w+t*20)); return vmax(laenge(m)-k, np.maximum(-t, t-laenge(q-p)), .010)+.0016*rauschen(P, 55, i)
        def farb(P, N, p=p, q=q, d=d, i=i):
            t = ((P-p)@d)/laenge(q-p); e = np.abs(t-.5)*2; k = rauschen(P, 42, i+3); m = P-p-((P-p)@d)[:, None]*d; ri = np.maximum(np.abs(np.sin(t*42+k)), np.abs(np.sin(np.arctan2(m[:, 0], m[:, 1])*7+k*.8))); C = misch(voll(P, '6B482C'), '8A6440', .5*st(k, 0, .8)); s = st(1.02-e+.22*k, .02, .34); C = misch(C, '1E1A19', s); C = misch(C, '6A6560', .60*s*st(ri, .955, .99)); C = misch(C, 'A59F97', .45*s*st(N[:, 1], .55, .95)*st(k, .1, .6)); en = st(np.abs(N@d), .7, .85); C = misch(C, '3A2C22', .6*en); return C, .0030*(1-st(ri, .90, .99))*s+.0008*k, .92-.06*s
        lo, hi = np.minimum(p, q)-.06, np.maximum(p, q)+.06; T.append(bauteil(f'Holz{i}', farb, f, (lo, hi), .0085))
    return T, dict(Flamme=A([0, .150, 0]))
REQUISITEN = {'axt': (axt, 'Griff_R', (3200, 900), 512), 'holzscheit': (scheit, 'Griff_R', (2200, 600), 512), 'holzscheit_halb': (lambda: scheit(True), None, (1800, 500), 512), 'kochloeffel': (loeffel, 'Griff_R', (1800, 520), 256), 'angelrute': (rute, 'Griff_R', (3600, 1300), 512), 'schwimmer': (schwimmer, None, (1100, 320), 128), 'feuerstelle': (feuerstelle, None, (24000, 8000, 2600), 1024)}
def baue(name):
    f, an, ziele, n = REQUISITEN[name]; T_, kn = f(); S = []
    for t in T_:
        if t['netz']: S.append((*t['netz'],))
        else: P, T = flaechennetz(t['feld'], *t['box'], t['h']); S.append((P, None, T))
    na = A([len(x[2]) for x in S], float)
    for lod, ziel in enumerate(ziele):
        P_, N_, T_2, I_, k = [], [], [], [], 0
        for i, (t, (P, N, T)) in enumerate(zip(T_, S)):
            z = int(na[i]*min(1, ziel/na.sum())); z = max(z, 40)
            if z < len(T): P, T = verringern(P, T, z); N = None
            P, T, u = saeubern(P, T); e = eckennormalen(P, T); N = grad(t['feld'], P, .0008) if t['feld'] else (N[u] if N is not None else e); m = (N*e).sum(1) < .3; N[m] = e[m]; N = normalen_ordnen(P, N, T); P_.append(P); N_.append(N); T_2.append(T+k); I_.append(np.full(len(T), i)); k += len(P)
        P, N, T, I = map(np.concatenate, (P_, N_, T_2, I_)); nn = n if lod < 2 else n//2; U = auffalten(P, T, np.ones(len(T)), 3/nn, I); g = laenge(np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]])); gu = np.abs(np.cross(U[:, 1]-U[:, 0], U[:, 2]-U[:, 0])); s = np.sqrt(np.maximum(g, 1e-12)/np.maximum(gu, 1e-12))/nn; o = np.zeros(len(P)); ff = [t for t in T_ if t['feld']]
        for d in ((.015, .04) if name == 'feuerstelle' else (.008, .02)):
            Q = P+N*d; D = np.full(len(P), 9.)
            for t in ff: m = ((Q > A(t['box'][0])-.05) & (Q < A(t['box'][1])+.05)).all(1); D[m] = np.minimum(D[m], t['feld'](Q[m])) if m.any() else D[m]
            o += .5*np.clip((d-D)/d, 0, 1.2)
        bilder, fu = backen(P, N, T, U, I, np.clip(1-o, .15, 1), {i: t['farbe'] for i, t in enumerate(T_)}, nn, np.clip(s, 2e-4, .02)); v, UV, T2 = ecken_trennen(T, U); G = Glb('Requisite der Dorfbewohner'); G.material(name, bilder); m = G.netz(name, P[v], N[v], UV, tangenten(P[v], N[v], UV, T2), T2); D = G.d['nodes']; D.append(dict(name=name, mesh=m, children=[]))
        for a, p in kn.items(): D.append(dict(name=a, translation=[float(x) for x in p])); D[0]['children'].append(len(D)-1)
        if not kn: del D[0]['children']
        G.ab(os.path.join(HIER, f'{name}_lod{lod}.glb')); print(name, lod, len(T), 'Dreiecke', f'Atlas {fu:.2f} Texel {np.median(s)*1000:.1f} mm', flush=True)
if __name__ == '__main__':
    a = sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
    for n in a or REQUISITEN: baue(n)
