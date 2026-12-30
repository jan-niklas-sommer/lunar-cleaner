"""Stoffe und Haut als Funktionen des Ortes (rgb 0..1, Hoehe m, Rauheit). Keine Nahtlinien, weil nichts an UV haengt."""
from kern import *
def um(P, a, b, vorn=(0, 0, -1)):
    """Winkel (0 vorn, 0..1) und Laenge entlang der Achse a->b"""
    d = norm(A(b, float)-A(a, float)); v = norm(A(vorn, float)-d*(A(vorn, float)@d)); w = np.cross(d, v); q = P-A(a, float); return (np.arctan2(q@w, q@v)/TAU) % 1, q@d
def misch(C, c, t): c = hx(c) if isinstance(c, str) else c; return C*(1-t[:, None])+c*t[:, None]
def voll(P, c): return np.ones((len(P), 3))*hx(c)
def tri(x): return np.abs((x % 1)*2-1)
def fleck(P, C, t=.05): return np.clip(C*(1+t*rauschen(P, 9, 3)+.6*t*rauschen(P, 23, 5))[:, None], 0, 1)          # handgemalte Unruhe
def wellen(P, C, y0, y1, oben=1.05, unten=.88): return np.clip(C*(unten+(oben-unten)*st(P[:, 1], y0, y1))[:, None]*A([1, 1, 1]), 0, 1)
def strick(u, v, n, reihe, tief=.0016):
    """glatt rechts: u 0..1 rundum mit n Maschen, v in m, reihe = Maschenhoehe. Liefert Hoehe 0..1 und Schatten"""
    x = (u*n) % 1; b = np.abs(x-.5)*2; k = ((v/reihe)+.72*(1-b)) % 1; f = (1-np.abs(k*2-1)**2.2)*(1-b**6)*(.35+.65*np.sin(np.clip(b*1.15+.12, 0, 1)*math.pi)**.6); return f*tief, f
def rippe(u, n, tief=.0022): f = np.abs(np.sin(u*n*math.pi))**.7; return f*tief, f
def leinen(P, u, v, tief=.00045): return tief*(np.sin(u*TAU/.0052)*np.sin(v*TAU/.0052)+.7*rauschen(P, 160, 2))
def naht(d, b=.0016): return np.exp(-(d/b)**2)
def karo(u, v, nu, pv, F):
    """gewebtes Karo: u 0..1 rundum mit nu Rapporten, v m mit Rapport pv. F = Grund, Dunkel, Hell, Faden"""
    a, b = (u*nu) % 1, (v/pv) % 1; s = lambda x, m, w: st(w-np.abs(((x-m+.5) % 1)-.5), -.012, .012); br = lambda x: s(x, .25, .17); du = lambda x: s(x, .75, .035); C = np.ones((len(u), 3))*hx(F[0])
    C = misch(C, F[1], .52*br(a)); C = misch(C, F[1], .52*br(b)); C = misch(C, F[2], .62*du(a)); C = misch(C, F[2], .62*du(b)); C = misch(C, F[3], .40*s(a, .25, .02)); return misch(C, F[3], .40*s(b, .25, .02))
def leder(P, c, tief=.0005): n = rauschen(P, 210, 4)+.6*rauschen(P, 95, 6); return fleck(P, voll(P, c), .09), tief*n, .55+.06*n
def haut_farbe(F, P, N, m, ton, wange, lippe):
    k = m['ks']; p = (P-F.s.kc)/k; C = voll(P, ton); C = misch(C, wange, .10*st(-N[:, 1], -.2, .9)); s = np.abs(p[:, 0]); v = st(-p[:, 2], .03, .08)
    C = misch(C, wange, v*.62*np.exp(-(((s-.063)/.024)**2+((p[:, 1]+.036)/.020)**2))); C = misch(C, wange, v*.52*np.exp(-((s/.022)**2+((p[:, 1]+.026)/.018)**2))); C = misch(C, wange, .45*st(s, .100, .118)*st(-np.abs(p[:, 1]+.02), -.05, -.02))
    mu = m.get('mund', (-.066, .032)); bogen = mu[0]+.012*(s/mu[1])**2; C = misch(C, lippe, v*.5*np.exp(-((p[:, 1]-bogen+.004)/.0065)**2)*st(mu[1]*.95-s, 0, .012)); C = misch(C, lippe, v*.18*np.exp(-(((s-.044)/.024)**2+((p[:, 1]-.034)/.008)**2)))
    h = .00016*rauschen(P, 330, 8); r = .56+0*s
    for n in 'LR':                                          # Fingernaegel und Knoechel
        q = F.s.lokal(n, P); nah = laenge(q-A([0, 0, -.10])) < .16
        if nah.any():
            for g in ('Daumen', 'Zeige', 'Mittel', 'Ring', 'Klein'):
                a, b, c = (A(v) for v in F.HAND[g][:3]); w = norm(c-b); o = A([1., 0, 0]) if g != 'Daumen' else norm(A([.45, .85, 0])); o = norm(o-w*(o@w)); e = np.cross(w, o); d = q[nah]-(c-w*.0015); x, y, z = d@e/.0068, d@w/.0085, d@o; k2 = np.hypot(x, y)-1; f = np.zeros(len(P)); f[nah] = st(-k2, 0, .16)*st(z, .001, .004); C = misch(C, 'F0BFA6', .55*f); g2 = np.zeros(len(P)); g2[nah] = np.exp(-(k2/.13)**2)*st(z, .001, .004); C = misch(C, wange, .35*g2); h = h-.0004*g2; r = r-.18*f; d = q[nah]-b; g3 = np.zeros(len(P)); g3[nah] = np.exp(-(laenge(d)/.012)**2)*st(d@o, 0, .008); C = misch(C, wange, .30*g3)
    return fleck(P, C, .025), h, r
