"""Cozy-Texturen: gemalt per numpy, kachelbar, ohne Fremdbilder. python -B malen.py [name ...]
Je Name: *_basecolor.png (sRGB, heller Toenungsfaktor: Materialfarbe x Textur), *_normal.png (linear, +Y oben), *_orm.png (linear, R AO, G Rauheit, B Metall)."""
import os, sys, json, concurrent.futures as cf
if os.environ.get('E240_DEPS'): sys.path.insert(0, os.environ['E240_DEPS'])
import numpy as np
from PIL import Image, ImageDraw
H = os.path.dirname(os.path.abspath(__file__))
def gitter(n): return np.meshgrid((np.arange(n)+.5)/n, (np.arange(n)+.5)/n)                  # u nach rechts, v nach unten
def rau(n, seed, fu, fv=None):
    """kachelbares weiches Rauschen, fu/fv = Flecken je Kachel; Mittel 0, Streuung 1"""
    fv = fv or fu; z = np.random.default_rng(seed).standard_normal((n, n)); a = np.fft.fftfreq(n)*n; X, Y = np.meshgrid(a, a); f = np.fft.ifft2(np.fft.fft2(z)*np.exp(-.5*((X/fu)**2+(Y/fv)**2))*((X != 0) | (Y != 0))).real; return f/f.std()
def weich(a, r):
    n = a.shape[0]; f = np.fft.fftfreq(n)*n; X, Y = np.meshgrid(f, f); g = np.exp(-2*(np.pi*r/n)**2*(X*X+Y*Y)); return np.fft.ifft2(np.fft.fft2(a, axes=(0, 1))*(g if a.ndim == 2 else g[..., None]), axes=(0, 1)).real
def stufe(a, lo, hi): t = np.clip((a-lo)/(hi-lo), 0, 1); return t*t*(3-2*t)
def misch(a, b, t): t = t[..., None] if np.ndim(t) == 2 else t; return np.asarray(a)*(1-t)+np.asarray(b)*t
def hexf(s): return np.array([int(s[i:i+2], 16)/255 for i in (0, 2, 4)])
def zellen(n, seed, k, kv=None, streu=.8):
    """kachelbare Voronoizellen: (Abstand zum Rand, Zellnummer, Versatz zur Mitte)"""
    kv = kv or k; r = np.random.default_rng(seed); U, V = gitter(n); P = np.stack([(np.tile(np.arange(k), kv)+.5+r.uniform(-.5, .5, k*kv)*streu)/k, (np.repeat(np.arange(kv), k)+.5+r.uniform(-.5, .5, k*kv)*streu)/kv], 1)
    d1 = np.full((n, n), 9.); d2 = d1.copy(); ix = np.zeros((n, n), int); mx = np.zeros((n, n)); my = np.zeros((n, n))
    for i, (x, y) in enumerate(P):
        dx = (U-x+.5) % 1-.5; dy = (V-y+.5) % 1-.5; d = np.hypot(dx*k, dy*kv); neu = d < d1; d2 = np.where(neu, d1, np.minimum(d2, d)); ix[neu] = i; mx[neu] = dx[neu]*k; my[neu] = dy[neu]*kv; d1 = np.minimum(d1, d)
    return d2-d1, ix, mx, my
def normale(h, st):
    """h in Kachelbreiten-nahen Einheiten; gruen zeigt im Bild nach oben"""
    gx = (np.roll(h, -1, 1)-np.roll(h, 1, 1))/2*st; gy = (np.roll(h, -1, 0)-np.roll(h, 1, 0))/2*st; N = np.stack([-gx, gy, np.ones_like(h)], -1); return N/np.linalg.norm(N, axis=-1, keepdims=True)
def sichern(name, farbe, h, st, rauheit, ao=None, metall=0., extra=None):
    n = h.shape[0]; ao = np.clip(1-.55*np.clip(weich(h, n/90)-h, 0, None)/(h.std()+1e-6)*.6, .45, 1) if ao is None else ao
    def png(a, art): Image.fromarray((np.clip(a, 0, 1)*255+.5).astype(np.uint8)).save(os.path.join(H, f'{name}_{art}.png'), optimize=True)
    png(farbe, 'basecolor'); png(normale(h, st)*.5+.5, 'normal'); png(np.stack([ao, np.broadcast_to(rauheit, h.shape), np.broadcast_to(metall, h.shape)], -1), 'orm')
    for k, v in (extra or {}).items(): png(v, k)
    lin = np.where(farbe > .04045, ((np.clip(farbe, 0, 1)+.055)/1.055)**2.4, farbe/12.92); return dict(name=name, groesse=n, mittel_linear=[round(float(x), 4) for x in lin.reshape(-1, 3).mean(0)], rauheit=round(float(np.mean(rauheit)), 4), metall=round(float(np.mean(metall)), 4), extra=sorted(extra or {}))
WARM, KUEHL = np.array([1., .985, .955]), np.array([.945, .97, 1.])

def maserung(n, seed, jahr, astn, warp=.55):
    """Holz mit Faser entlang v: weiche Baender, dunkle Linien, Aeste"""
    U, V = gitter(n); r = np.random.default_rng(seed); rest = warp*rau(n, seed, 2.2, .9)+.16*rau(n, seed+1, 7, 1.6); g = U*jahr+rest; A = np.zeros((n, n))
    for i in range(astn):
        x, y = r.uniform(0, 1, 2); s = r.uniform(.022, .036); dx = (U-x+.5) % 1-.5; dy = ((V-y+.5) % 1-.5)*.62; d = np.hypot(dx, dy); e = np.exp(-(d/(s*2.3))**2); g = g+(d/s*2.1-(jahr*(x+dx)+rest))*e; A = np.maximum(A, stufe(s*1.15-d, 0, s*.5))
    f = g % 1; band = np.where(f < .78, f/.78, (1-f)/.22); linie = np.exp(-((f-.80)/.085)**2); return band, linie, A, rau(n, seed+2, 90, 3.5), rau(n, seed+3, 3, 1.2)
def holz():
    n = 1024; b, l, A, fa, gr = maserung(n, 11, 8, 3, .34); C = misch(np.array([1., .985, .95]), np.array([.83, .78, .72]), .55*b+.12*stufe(gr, -1, 1.5)); C = misch(C, np.array([.50, .40, .34]), .40*l*(.45+.55*stufe(gr, -1, 1))); C = misch(C, np.array([.42, .32, .27]), .60*A); C *= 1+.022*fa[..., None]
    C = misch(C, [1., .97, .90], .28*stufe(rau(n, 15, 5, 1.5), .9, 2.1)); h = -.9*l+.35*b-.6*A+.10*fa; return sichern('holz', C, h, 2.2, np.clip(.88+.10*l-.05*b, 0, 1))
def lackholz():
    """gestrichene Bretter: Pinselstriche, durchscheinende Maserung, wenige abgegriffene Stellen"""
    n = 1024; b, l, A, fa, gr = maserung(n, 23, 6, 2, .4); s = rau(n, 25, 60, 2.2); C = np.ones((n, n, 3))*(.955+.018*np.clip(s, -2, 2)-.10*l-.03*b)[..., None]; C *= misch(WARM*1.01, KUEHL*1.02, stufe(rau(n, 27, 2.2), -1.4, 1.4))
    k = stufe(rau(n, 28, 16, 3)+.9*l, 2.15, 2.6); C = misch(C, [.99, .93, .84], .55*k); h = -.55*l+.10*s-.5*k; return sichern('lackholz', C, h, 1.5, np.clip(.78+.05*l+.18*k+.03*s, 0, 1))
def email():
    """glatt lackiertes Blech: grosse weiche Wolken, feine Kratzer, winzige Abplatzer"""
    n = 1024; w = rau(n, 31, 2.5); C = np.ones((n, n, 3))*.965*misch(WARM*1.015, KUEHL*1.02, stufe(w, -1.6, 1.6)); C *= (1+.005*rau(n, 32, 40))[..., None]; im = Image.new('L', (n, n), 0); d = ImageDraw.Draw(im); r = np.random.default_rng(33)
    for _ in range(46):
        x, y = r.uniform(0, n, 2); a = r.uniform(-.5, .5); q = r.uniform(20, 80)
        for ox in (-n, 0, n):
            for oy in (-n, 0, n): d.line([(x+ox, y+oy), (x+ox+q*np.cos(a), y+oy+q*np.sin(a))], int(r.uniform(90, 200)) if 0 else 150, 2)
    z = weich(np.asarray(im)/255., 1.1); p = stufe(rau(n, 34, 22), 3.7, 4.0); C = misch(C, [1., .99, .96], .5*z); C = misch(C, [.60, .56, .55], .75*p); h = .10*rau(n, 35, 5)-.35*z-1.2*p; return sichern('email', C, h, .9, np.clip(.80+.05*w*.4+.12*z+.15*p, 0, 1))
def stein():
    """gehauener Stein: breite Schlagflaechen, helle Kanten, Sprenkel, Moosschimmer"""
    n = 1024; U, V = gitter(n); e, ix, x, y = zellen(n, 41, 6, 6, .9); r = np.random.default_rng(42); t = r.uniform(-1, 1, (36, 3)); ebene = t[ix, 0]*x+t[ix, 1]*y; e = e+.10*rau(n, 43, 14)
    hell = .90+.055*t[ix, 2]+.075*np.clip(ebene, -1, 1); C = np.ones((n, n, 3))*hell[..., None]; C *= misch(WARM*1.0, KUEHL*1.02, stufe(rau(n, 44, 3), -1.2, 1.2)); kante = np.exp(-(e/.07)**2); C = misch(C, [1., .99, .96], .30*kante)
    s = rau(n, 45, 95); C = misch(C, [.60, .59, .62], .55*stufe(s, 2.0, 2.8)); C = misch(C, [1., 1., .98], .55*stufe(-s, 2.1, 2.8)); C = misch(C, [.80, .88, .66], .34*stufe(rau(n, 46, 5)+.4*rau(n, 47, 26), 1.2, 2.1)); q = np.exp(-(rau(n, 48, 4)/.028)**2)*stufe(rau(n, 49, 3), .5, 1.2); C = misch(C, [.55, .53, .56], .6*q)
    h = .8*np.clip(ebene, -1, 1)+.5*np.clip(e, 0, .35)+.10*rau(n, 50, 45)-.7*q; return sichern('stein', C, h, 2.6, np.clip(.92+.03*s*.5-.05*kante, 0, 1))
def schindel():
    """einzelne Schindel: gespaltene Fasern, Wetterflecken, etwas Moos"""
    n = 1024; b, l, A, fa, gr = maserung(n, 61, 11, 0, .35); C = np.ones((n, n, 3))*(.985-.13*b*.6-.26*l+.03*fa)[..., None]; C *= misch([1., .955, .90], [.94, .97, 1.], stufe(rau(n, 63, 3, 2), -1.3, 1.3)); w = stufe(rau(n, 64, 5, 3)+.3*fa, 1.0, 2.2); C = misch(C, [1., .97, .88], .45*w); C = misch(C, [.70, .78, .58], .42*stufe(rau(n, 65, 9)+.5*rau(n, 66, 40), 1.7, 2.4))
    h = -.95*l+.35*b+.16*fa; return sichern('schindel', C, h, 2.4, np.clip(.86+.09*l+.05*w, 0, 1))
def schindelfeld():
    """Dachfeld fuer ferne Stufen und glatte Gauben: 4 Reihen zu 4 runden Schindeln je Kachel, unten = Traufe"""
    n = 1024; U, V = gitter(n); k = 4; R = np.random.default_rng(71); f = R.uniform(-1, 1, (k*2, k*2, 3)); y = (1-V)*k; best = np.full((n, n), -9.); T = np.zeros((n, n, 3)); hh = np.zeros((n, n)); rand = np.zeros((n, n))
    for lage in (1, 0):                                                                       # obere Reihe zuerst, die untere liegt darauf
        r = np.floor(y)-lage+1; t = y-np.floor(y)+lage-1+0.; r = np.floor(y)+(0 if lage == 0 else -1); t = y-r; o = np.where(r % 2 > .5, .5, 0); c = np.floor(U*k+o); x = U*k+o-c-.5
        a = np.clip(1-np.abs(x)/.485, 0, 1); boden = .16*(1-np.sqrt(np.clip(1-(np.abs(x)/.5)**2.6, 0, 1))); innen = np.minimum(stufe(.488-np.abs(x), 0, .022), stufe(t-boden+0.0 if lage == 0 else np.ones_like(t), 0, .03)); ri, ci = (r % k).astype(int), (c % k).astype(int); w = f[ri, ci]; ho = (1.0-.55*t)*1.0+.2*np.sqrt(a)
        if lage == 1: T[:] = w; hh = ho*innen; rand = innen; tt = t.copy()
        else: m = innen > .5; T[m] = w[m]; hh = np.where(m, ho*innen, hh*.92); rand = np.where(m, innen, rand*(.45+.55*stufe(boden-t, .0, .16))); tt = np.where(m, t, tt)
    b, l, A, fa, gr = maserung(n, 73, 22, 0, .3); C = np.ones((n, n, 3))*(.93+.055*T[..., :1]); C *= 1+.045*T[..., 1:2]*np.array([.4, -.2, -1.]); C *= (1-.12*l+.025*fa)[..., None]; C = misch(np.array([.40, .33, .33])*np.ones((n, n, 3)), C, stufe(rand, .1, .95)); C = misch(C, [1., .98, .92], .30*np.exp(-((tt-.12)/.09)**2)*stufe(rand, .8, 1)); return sichern('schindelfeld', C, weich(hh, 1.5)*3-.12*l, 3.2, .90, np.clip(.45+.55*rand, 0, 1))
def putz():
    n = 512; a = rau(n, 81, 9, 6); b = rau(n, 82, 30, 22); C = np.ones((n, n, 3))*(.955+.010*a+.006*b)[..., None]; C *= misch(WARM*1.01, KUEHL*1.02, stufe(rau(n, 83, 2), -1.8, 1.8)); C = misch(C, [.86, .78, .68], .12*stufe(rau(n, 84, 4), 1.2, 2.4)); return sichern('putz', C, .7*a+.25*b+.06*rau(n, 85, 90), 1.1, .94)
def metall():
    """geschmiedet: flache Hammerschlaege, angelaufene Senken, blanke Hoehen"""
    n = 512; e, ix, x, y = zellen(n, 91, 9, 9, .8); d = np.hypot(x, y); t = np.random.default_rng(92).uniform(-1, 1, 81)[ix]; C = np.ones((n, n, 3))*(.90+.05*t+.08*np.clip(d-.35, -.4, .4))[..., None]; C *= misch(WARM, KUEHL*1.02, stufe(rau(n, 93, 3), -1.4, 1.4)); s = rau(n, 94, 70, 5); C *= (1+.018*s)[..., None]; p = stufe(rau(n, 95, 6)+.4*rau(n, 96, 30), 1.3, 2.3); C = misch(C, [.62, .60, .60], .45*p)
    return sichern('metall', C, 1.1*np.minimum(d, .7)**2+.03*s, 2.2, np.clip(.72+.08*t+.22*p, 0, 1), metall=np.clip(1-.35*p, 0, 1))
def stoff():
    """grobes Strickgewebe mit Rippen"""
    n = 512; U, V = gitter(n); k = 24; x = U*k; y = V*k; z = np.abs((x % 1)-.5)*2; ph = (y+.9*np.where((x % 1) < .5, x % 1, 1-(x % 1))) % 1; m = np.sin(np.pi*ph)**.7*(1-.55*z**3); w = rau(n, 103, 3); C = np.ones((n, n, 3))*(.74+.24*m+.015*w+.012*rau(n, 104, 120))[..., None]; C *= misch(WARM*1.02, KUEHL*1.02, stufe(w, -1.6, 1.6)); return sichern('stoff', C, m*1.3, 1.8, .97)
def leder():
    """weiches Glattleder: feine Narbung, Knitterfalten, abgegriffene helle Stellen"""
    n = 512; e, ix, _, _ = zellen(n, 401, 46, 46, .95); g = stufe(e, .0, .45); f1 = np.abs(rau(n, 402, 5, 9)); f2 = np.abs(rau(n, 403, 11, 7)); knick = weich(np.maximum(1-stufe(f1, .0, .16), .6*(1-stufe(f2, .0, .14)))*stufe(rau(n, 404, 3), .0, 1.4), 2.5)
    w = rau(n, 405, 3); C = np.ones((n, n, 3))*(.87+.035*g+.035*w)[..., None]; C = misch(C, C*[.86, .80, .75], .30*knick); C = misch(C, [1., .97, .90], .30*stufe(rau(n, 406, 5), .7, 2.)); C *= misch(WARM*1.02, KUEHL*1.01, stufe(rau(n, 407, 3), -1.5, 1.5)); return sichern('leder', C, .22*g-.40*knick+.10*w, 1.7, np.clip(.86-.10*g+.10*knick, 0, 1))
def gewebe():
    """robustes Koepergewebe: dicke schraege Faeden, leicht verblichen"""
    n = 512; U, V = gitter(n); k = 24; x, y = U*k, V*k; i, j = np.floor(x), np.floor(y); oben = ((i+j) % 4) < 2; fx, fy = x-i-.5, y-j-.5; quer = np.where(oben, fy, fx); laengs = np.where(oben, fx, fy); h = np.sqrt(np.clip(1-(quer*2)**2, 0, 1))*(1-.35*(laengs*2)**2)
    t = np.random.default_rng(411).uniform(-1, 1, (k, k))[j.astype(int), i.astype(int)]; w = rau(n, 412, 4); C = np.ones((n, n, 3))*(.66+.26*h+.035*t+.04*w)[..., None]; C *= np.where(oben, 1.04, .95)[..., None]; C *= misch(WARM*1.02, KUEHL*1.02, stufe(rau(n, 413, 3), -1.5, 1.5)); return sichern('gewebe', C, h+.15*oben, 1.9, .95)
def hirnholz():
    """Stammende: Jahresringe, Trockenriss, Rindenrand. Einmal auf die Scheibe gelegt."""
    n = 512; U, V = gitter(n); x, y = (U-.5)*2, (V-.5)*2; r = np.hypot(x, y); a = np.arctan2(y, x); q = r*(1+.035*np.sin(2*a+.6)+.02*np.sin(5*a))+.012*rau(n, 111, 5); f = (q*7.5) % 1; l = np.exp(-((f-.8)/.12)**2); C = misch(np.array([1., .93, .80]), np.array([.86, .70, .52]), np.clip(q, 0, 1)**1.5*.7); C = misch(C, [.58, .40, .27], .6*l*stufe(q, .04, .12)); C = misch(C, [.50, .34, .23], stufe(q, .90, .97)*.85)
    riss = np.exp(-((a-.9+.12*np.sin(9*r))*r/.022)**2)*stufe(r, .10, .3)*stufe(.86-r, 0, .2)*(np.cos(a-.9) > 0); C = misch(C, [.32, .21, .15], .85*riss); C *= (1+.02*rau(n, 112, 60))[..., None]; return sichern('hirnholz', C, -.5*l-1.5*riss, 1.8, .93)
def schnee():
    n = 512; a = rau(n, 121, 4); b = rau(n, 122, 60); C = misch(np.array([.90, .955, 1.]), np.array([1., 1., 1.]), stufe(a, -1.6, .8)); C = misch(C, [1., 1., 1.], stufe(b, 2.2, 2.8)); return sichern('schnee', C, .8*a+.10*b, 1.3, np.clip(.95-.35*stufe(b, 2.3, 2.9), 0, 1))
def eis():
    n = 512; e, ix, x, y = zellen(n, 131, 4, 4, .9); a = rau(n, 132, 3); s = np.exp(-((e+.05*rau(n, 133, 12))/.05)**2); C = misch(np.array([.80, .92, 1.]), np.array([1., 1., 1.]), stufe(a, -1.4, 1.4)); C = misch(C, [1., 1., 1.], .7*s); C = misch(C, [.68, .86, .96], .4*stufe(rau(n, 134, 14), 1.3, 2.2)); return sichern('eis', C, .5*s+.3*a, 1.4, np.clip(.75+.25*s, 0, 1))
def lava():
    """zaehe Schollen mit gluehenden Fugen; Farbe zugleich Leuchtkarte"""
    n = 512; e, ix, x, y = zellen(n, 141, 4, 4, .9); e = e+.09*rau(n, 142, 9); t = np.random.default_rng(143).uniform(0, 1, 16)[ix]; g = np.exp(-(np.clip(e, 0, None)/.16)**2); C = misch(np.array([.72, .52, .42])*np.ones((n, n, 3)), np.array([.92, .80, .70])*np.ones((n, n, 3)), stufe(rau(n, 144, 5)+t, -.8, 1.6)); C = misch(C, [1., 1., .92], g); return sichern('lava', C, .9*np.clip(e, 0, .4), 2., np.clip(.95-.35*g, 0, 1))
def moos():
    n = 512; e, ix, x, y = zellen(n, 151, 11, 11, .9); d = np.hypot(x, y); t = np.random.default_rng(152).uniform(-1, 1, 121)[ix]; C = np.ones((n, n, 3))*np.clip(1.0-.30*d**1.5+.05*t, 0, 1)[..., None]; C *= 1+.05*rau(n, 153, 3)[..., None]*np.array([.6, .1, -1.]); C = misch(C, [1., 1., .80], .35*stufe(.32-d, 0, .3)); return sichern('moos', C, 1.3*(1-d), 1.8, .96)
def fenster():
    """warm erleuchtete Scheibe: heller Kern, kuehler Rand, Eisblumen in den Ecken. Einmal je Fenster."""
    n = 512; U, V = gitter(n); x, y = np.abs(U-.5)*2, np.abs(V-.5)*2; m = np.clip(1-.55*np.maximum(x, y)**2.2-.18*np.hypot(x, y)**2, 0, 1); C = misch(np.array([.86, .52, .25])*np.ones((n, n, 3)), np.array([1., .95, .80])*np.ones((n, n, 3)), stufe(m, .15, .95)); C *= (1+.02*rau(n, 161, 3))[..., None]
    for x0, br in ((.23, .05), (.70, .04)): C = misch(C, [1., 1., .94], .30*np.exp(-(((U-x0)+.42*(V-.5))/br)**4))
    ecke = np.clip((x**3+y**3)*.62+.10*rau(n, 162, 16, 16)+.06*rau(n, 163, 50), 0, None); f = stufe(ecke, .72, 1.05); adern = np.abs(rau(n, 164, 22)) < .22; E = C.copy(); C = misch(C, np.where(adern[..., None], [1., 1., 1.], [.80, .92, 1.]), .85*f); E = misch(E, np.array([.55, .62, .62]), .8*f); return sichern('fenster', C, .8*f+.12*f*adern, 1.6, np.clip(.35+.6*f, 0, 1), extra=dict(emissive=E))
def zellenpanel():
    """Solarzelle: Leiterbahnen und Kristallschimmer, 2 x 2 Zellen je Kachel"""
    n = 512; U, V = gitter(n); e, ix, x, y = zellen(n, 171, 7, 7, .95); t = np.random.default_rng(172).uniform(-1, 1, 49)[ix]; C = np.ones((n, n, 3))*(.84+.10*t)[..., None]*misch(np.array([.92, .97, 1.]), np.array([1., 1., 1.]), stufe(rau(n, 173, 2), -1, 1)); a = np.minimum((U*2) % 1, 1-(U*2) % 1); b = np.minimum((V*12) % 1, 1-(V*12) % 1); l = np.maximum(stufe(.022-a, 0, .010), .55*stufe(.07-b, 0, .03)); C = misch(C, [1., 1., 1.], l); return sichern('solar', C, .3*l, 1., np.clip(.75+.25*l, 0, 1))

# ---------------------------------------------------------------- Baeume
def rinde_kiefer():
    """dicke Platten mit tiefen Fugen, Stammachse = v"""
    n = 1024; U, V = gitter(n); w = .035*rau(n, 201, 5); wu = .5*rau(n, 202, 6); e, ix, x, y = zellen(n, 203, 7, 4, .85); e = e+.10*rau(n, 204, 22, 10); t = np.random.default_rng(205).uniform(-1, 1, 28)[ix]; f = stufe(e, .03, .24); s = rau(n, 206, 40, 9); st = np.sin((e*13+.7*s)); C = misch(np.array([.40, .33, .32])*np.ones((n, n, 3)), np.ones((n, n, 3))*(.90+.07*t+.035*st*f+.02*s)[..., None], f); C *= misch([1., .93, .86], [.95, .97, 1.], stufe(rau(n, 207, 3), -1.2, 1.2)); C = misch(C, [1., .97, .90], .4*np.exp(-((e-.27)/.06)**2)); C = misch(C, [.74, .82, .62], .30*stufe(rau(n, 208, 6)+.3*s, 1.2, 2.2)); return sichern('rinde_kiefer', C, 1.6*f+.12*st*f+.10*s, 3.2, np.clip(.95-.06*f, 0, 1))
def rinde_eiche():
    """lange, verzweigte Furchen, Stammachse = v"""
    n = 1024; U, V = gitter(n); g = U*9+.40*rau(n, 211, 3.2, .9)+.20*rau(n, 212, 10, 2.4); f = np.abs((g % 1)-.5)*2; f = f+.16*rau(n, 213, 20, 5); rueck = stufe(f, .10, .60); s = rau(n, 214, 55, 7); q = np.exp(-(((V*7+.5*rau(n, 215, 9, 3)) % 1-.5)/.07)**2)*stufe(rau(n, 216, 10, 5), .1, .8); rueck = rueck*(1-.7*q); C = misch(np.array([.52, .45, .42])*np.ones((n, n, 3)), np.ones((n, n, 3))*(.93+.045*s)[..., None], rueck); C *= misch([1., .95, .88], [.95, .98, 1.], stufe(rau(n, 217, 3), -1.2, 1.2)); C = misch(C, [1., .98, .92], .35*stufe(f, .75, 1.05)); C = misch(C, [.74, .84, .62], .34*stufe(rau(n, 218, 5)+.3*s, 1.2, 2.2)); return sichern('rinde_eiche', C, 1.7*rueck+.14*s, 3.2, np.clip(.96-.05*rueck, 0, 1))
def rinde_birke():
    """helle Rinde mit waagerechten Poren, rollenden Rissen und dunklen Astmalen"""
    n = 1024; U, V = gitter(n); a = rau(n, 221, 3, 14); C = np.ones((n, n, 3))*(.965+.022*a)[..., None]; C *= misch([1., .965, .92], [.96, .985, 1.], stufe(rau(n, 222, 2.5, 5), -1.3, 1.3)); im = Image.new('L', (n, n), 0); d = ImageDraw.Draw(im); r = np.random.default_rng(223); D = []
    for _ in range(150): D.append((r.uniform(0, n), r.uniform(0, n), r.uniform(14, 70), r.uniform(2, 5.5), int(r.uniform(90, 200))))
    for _ in range(9): D.append((r.uniform(0, n), r.uniform(0, n), r.uniform(60, 120), r.uniform(9, 20), 235))
    for x, y, l, b, w in D:
        for ox in (-n, 0, n):
            for oy in (-n, 0, n): d.polygon([(x+ox-l, y+oy), (x+ox-l*.4, y+oy-b), (x+ox+l*.5, y+oy-b*.8), (x+ox+l, y+oy+b*.2), (x+ox+l*.3, y+oy+b), (x+ox-l*.5, y+oy+b*.7)], w)
    p = np.clip(weich(np.asarray(im)/255.+0., 1.6)+.05*rau(n, 224, 60, 60)*(np.asarray(im) > 0), 0, 1); C = misch(C, [.29, .25, .25], .88*p); q = np.exp(-(((V*6+.10*rau(n, 225, 3, 3)) % 1-.5)/.012)**2)*stufe(rau(n, 226, 4, 4), .2, .9); C = misch(C, [.80, .66, .52], .6*q); hof = np.clip(weich(np.asarray(im)/255., 9)-.1, 0, 1); C = misch(C, [.86, .76, .66], .35*hof); return sichern('rinde_birke', C, .25*a-1.*p+.7*q, 2., np.clip(.86+.1*p, 0, 1))
def strich(n, S, seed, hinter):
    """malt Flaechen von hinten nach vorn: S = [(Polygon in 0..1, Farbe, Hoehe, Mittellinie|None)]; 2x ueberabgetastet"""
    m = 2*n; im = Image.new('RGB', (m, m), tuple(int(v*255) for v in hinter)); hi = Image.new('L', (m, m), 0); d, e = ImageDraw.Draw(im), ImageDraw.Draw(hi)
    for P, c, h, mitte in S:
        q = [(x*m, y*m) for x, y in P]; k = tuple(int(np.clip(v, 0, 1)*255) for v in c); d.polygon(q, k, None); e.polygon(q, int(np.clip(h, 0, 1)*255))
        dunkel = tuple(int(v*.74) for v in k); d.line(q+[q[0]], dunkel, 3); e.line(q+[q[0]], int(np.clip(h-.22, 0, 1)*255), 3)
        if mitte: a = [(x*m, y*m) for x, y in mitte]; d.line(a, tuple(int(min(255, v*1.12+14)) for v in k), 3); e.line(a, int(np.clip(h+.12, 0, 1)*255), 3)
    f = lambda i: np.asarray(i.resize((n, n), Image.LANCZOS))/255.; return f(im), f(hi)
def blattform(x, y, a, l, b, spitz=1., k=7):
    """Blattumriss ab Stiel (x,y) in Richtung a (0 = nach oben)"""
    L, R = [], []; dx, dy = np.sin(a), -np.cos(a)
    for i in range(k+1): t = i/k; w = b*np.sin(np.pi*t**(.75*spitz))**.9*(1 if i < k else 0); px, py = x+dx*l*t, y+dy*l*t; L.append((px-dy*w, py+dx*w)); R.append((px+dy*w, py-dx*w))
    return L+R[::-1], [(x+dx*l*.06, y+dy*l*.06), (x+dx*l*.9, y+dy*l*.9)]
def laubwerk(name, seed, zahl, l, b, streu, spitz, farbton, n=1024, dunkel=.52, rippe=True):
    """Kachelbares, voll deckendes Laub- oder Nadelkleid: viele kleine Blaetter liegen dachziegelartig, Spitzen nach oben. Kein Alpha."""
    r = np.random.default_rng(seed); m = 2*n; im = Image.new('RGB', (m, m), (110, 125, 115)); hi = Image.new('L', (m, m), 0); d, e = ImageDraw.Draw(im), ImageDraw.Draw(hi)
    for i in range(zahl):
        t = i/zahl; x, y = r.uniform(0, 1, 2); a = r.normal(0, streu); a = np.clip(a, -1.5, 1.5); q = l*r.uniform(.75, 1.15); P, mi = blattform(x, y, a, q, b*r.uniform(.8, 1.15), spitz); ton = dunkel+(1-dunkel)*min(1, t*1.25)**.8; c = np.array(farbton[r.integers(len(farbton))])*ton*r.uniform(.92, 1.04); h = .15+.75*t; k = len(P)//2; hell, dun, rand = [tuple(int(np.clip(v*f, 0, 1)*255) for v in c) for f in (1.05, .90, .66)]
        for ox in (-1, 0, 1):
            for oy in (-1, 0, 1):
                Q = [((px+ox)*m, (py+oy)*m) for px, py in P]
                if max(p[0] for p in Q) < 0 or min(p[0] for p in Q) > m or max(p[1] for p in Q) < 0 or min(p[1] for p in Q) > m: continue
                d.polygon(Q, hell); d.polygon(Q[k:]+[Q[0]], dun); e.polygon(Q, int(h*255)); e.polygon(Q[k:]+[Q[0]], int((h-.03)*255))
                if rippe:
                    d.line(Q+[Q[0]], rand, 3); M = [((px+ox)*m, (py+oy)*m) for px, py in mi]; d.line(M, tuple(int(min(255, v*1.10+10)) for v in hell), 4); (x0, y0), (x1, y1) = M
                    for f in (.25, .45, .65):
                        g = (x0+(x1-x0)*f, y0+(y1-y0)*f)
                        for sg in (-1, 1): w = a+sg*.75; z = q*.24*(1.1-f)*m; d.line([g, (g[0]+np.sin(w)*z, g[1]-np.cos(w)*z)], tuple(int(v*(.97 if sg < 0 else 1.06) if v*(1.06) < 255 else 255) for v in hell), 2)
    f = lambda i: np.asarray(i.resize((n, n), Image.LANCZOS))/255.; C, h = f(im), f(hi); C = C*(1+.05*np.clip(rau(n, seed+9, 3), -2, 2))[..., None]*misch(WARM*1.02, KUEHL*1.02, stufe(rau(n, seed+8, 3), -1.5, 1.5)); return sichern(name, np.clip(C, 0, 1), weich(h, .7), 5., np.clip(.95-.08*h, 0, 1))
GR = [(1., 1., .90), (.92, .97, .90), (.84, .93, .88), (.98, .95, .78)]
def nadelzweig(): return laubwerk('nadelzweig', 301, 4200, .170, .0085, .26, .8, [(1., 1., .92), (.86, .95, .90), (.76, .88, .86), (.96, .97, .82)], dunkel=.50, rippe=False)
def birkenlaub(): return laubwerk('birkenlaub', 311, 520, .20, .060, .62, 1., GR)
def eichenlaub(): return laubwerk('eichenlaub', 321, 620, .20, .052, .70, .85, GR)
def weidenlaub(): return laubwerk('weidenlaub', 331, 900, .25, .026, .42, 1.05, GR)
ALLE = [holz, lackholz, email, stein, schindel, schindelfeld, putz, metall, stoff, leder, gewebe, hirnholz, schnee, eis, lava, moos, fenster, zellenpanel, rinde_kiefer, rinde_eiche, rinde_birke, nadelzweig, birkenlaub, eichenlaub, weidenlaub]
def eine(n): return next(f for f in ALLE if f.__name__ == n)()
if __name__ == '__main__':
    W = sys.argv[1:] or [f.__name__ for f in ALLE]; p = os.path.join(H, 'texturen.json'); D = json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}
    with cf.ProcessPoolExecutor(6) as ex:
        for o in ex.map(eine, W): D[o.pop('name')] = o
    json.dump({k: D[k] for k in sorted(D)}, open(p, 'w', encoding='utf-8', newline='\n'), indent=1); print(len(W), 'Texturen')
