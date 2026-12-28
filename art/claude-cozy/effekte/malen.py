"""Malt die Cozy-Effektatlanten (PNG, sRGB, gerades Alpha) und atlas.json. python -B malen.py. Deterministisch, stufige Farbbaender passend zu den Modellen."""
import json, os, sys, hashlib
import concurrent.futures as cf
sys.path.insert(0, os.environ.get('E240_DEPS', ''))
import numpy as np
from PIL import Image, ImageDraw
HIER = os.path.dirname(os.path.abspath(__file__)); K, SS = 256, 2; N = K*SS; TAU = 2*np.pi
Y, X = np.mgrid[0:N, 0:N].astype(np.float32); X, Y = (X+.5)/N, 1-(Y+.5)/N                                             # Y zeigt nach oben
stufe = lambda x, a, b: (lambda t: t*t*(3-2*t))(np.clip((x-a)/(b-a), 0, 1)); hx = lambda s: np.array([int(s[i:i+2], 16)/255 for i in (0, 2, 4)])
PAL = dict(feuer=['A52A12', 'E4501A', 'FF8A1E', 'FFC23C', 'FFF1B8'], gas=['2C57C8', '3E8BEA', 'FF8A1E', 'FFC23C', 'FFF1B8'], lava=['6E1A12', 'C7331A', 'FF6A1A', 'FFB02E', 'FFE79A'], plasma=['1C5FA8', '1E9FD6', '3FD8EC', 'A5F5F2', 'F4FFFC'], plasmaball=['43208F', '7432CF', 'A65AF0', 'DDA4FF', 'FFF2FF'])
def welle(x, y, t, seed, f, zug=(0, 1.), n=9):
    """nahtlos in der Zeit: jede Welle durchlaeuft ganze Perioden; zug = Laufrichtung"""
    r = np.random.default_rng(seed); s = 0
    for _ in range(n): a = r.uniform(0, TAU); k = f*r.uniform(.6, 1.6)*TAU; kx, ky = np.cos(a)*k, np.sin(a)*k; p = kx*zug[0]+ky*zug[1]; m = int(np.sign(p) or 1)*max(1, int(round(abs(p)/TAU/2))); s = s+np.sin(kx*x+ky*y+r.uniform(0, TAU)-TAU*m*t)
    return s/np.sqrt(n/2)
def hitze(f, pal, grenzen=(.0, .16, .36, .60, .84), weich=.045):
    """Feld -> gestufte Farbe und Alpha"""
    C = np.ones((N, N, 3))*hx(PAL[pal][0])
    for g, c in zip(grenzen[1:], PAL[pal][1:]): w = stufe(f, g-weich, g+weich)[..., None]; C = C*(1-w)+hx(c)*w
    return C, stufe(f, 0, .07)
def kugeln(P):
    s = 0
    for x, y, r in P:
        if r > .002: s = s+np.exp(-((X-x)**2+(Y-y)**2)/(r*r)*1.2)
    return s
def rand(d=.03): return stufe(np.minimum(np.minimum(X, 1-X), np.minimum(Y, 1-Y)), .012, .012+d)
aus = lambda t: 1-(1-t)**2.6
def flamme(pal, t, s=0):
    y = (Y-.05)/.88; sw = .055*np.sin(TAU*(t-y*.9))*np.clip(y, 0, 1)**1.3+.03*np.sin(TAU*(2*t-y*1.7)+1); w = .30*np.clip(y, 0, 1)**.5*np.clip(1-y, 0, 1)**.80*1.15+1e-4; f = 1-np.abs(X-.5-sw)/w; n = welle(X, Y, t, 5+s, 2.6, (0, 1.)); f = f+.20*n*np.clip(y+.15, 0, 1)-.42*np.clip(y, 0, 1)**1.5; f = np.where((y < 0) | (y > 1), -1, f)*rand(); f = f*1.12
    C, a = hitze(f, 'feuer' if pal == 'gas' else pal)
    if pal == 'gas': b = np.maximum(stufe(.42-y+.05*n, 0, .16)*stufe(.80-f, 0, .25), stufe(.20-y, 0, .1)*.85); C = C*(1-b[..., None])+(hx('3E8BEA')*.6+hx('8FD0FF')*.4*np.clip(f*2, 0, 1)[..., None])*b[..., None]
    return C, a
def kaminfeuer(pal, t, s=0):
    """breites Feuer: bauchige Zungen verschmelzen weich ueber einem runden Glutbett, dazu abreissende Flaemmchen; ganze Perioden, nahtlos"""
    S = np.zeros((N, N)); k = 7.; F = np.full((N, N), -1.); n = welle(X, Y, t, 151+s, 2.6, (0, 1.)); sin = lambda q, p: np.sin(TAU*(q*t)+p)
    for i, (x, h, b) in enumerate(((.50, .76, .200), (.335, .56, .160), (.670, .61, .165), (.215, .35, .120), (.790, .38, .125))):
        p = i*2.4+s; L = h*(1+.10*sin(1, p)+.07*sin(2, 1.7*p)); y = (Y-.05)/L; u = np.clip(y, 0, 1)
        mitte = x+(.5-x)*.16*u**1.5+(.060*np.sin(TAU*(t-y*.80)+p)+.020*np.sin(TAU*(2*t-y*1.5)+2*p))*u**1.3; w = b*1.30*(u+.10)**.38*(1-u)**.95+1e-4          # spitz zulaufend, unten bauchig
        g = np.where(y < 1, (1-np.abs(X-mitte)/w)*(1-.42*u), -1.5); S = S+np.exp(k*np.clip(g, -1.5, 1.2))
        z = (t+i*.37) % 1.; r = b*.20*np.sin(np.pi*z)**.8; cy = .05+h*(.92+.30*z); cx = x+(.5-x)*.16+.040*np.sin(TAU*z+p)                                    # abgerissene Flamme steigt auf und vergeht
        if r > .004: v = (Y-cy)/(r*2.1); F = np.maximum(F, .66*(1-np.hypot((X-cx-.010*np.sin(TAU*t+v*2))/(r*np.clip(1.02-.55*v, .15, 1.6)), v)))
    f = np.log(S)/k-.10; unten = 1-np.clip((.115-Y)/.075, 0, 1)**2*(.35+2.6*np.clip(np.abs(X-.5)/.42, 0, 1)**2); f = f+.10*n*np.clip(Y*1.5, .15, 1)-(1-unten)                    # Glutbett laeuft rund aus
    return hitze((np.maximum(f, F)+1)*stufe(Y, .040, .066)*rand(.02)-1+1e-6, pal, (.0, .15, .33, .56, .80))
def muendung(pal, t, s=0):
    g = aus(min(1, (t+.12)/.42)); z = np.clip((t-.30)/.70, 0, 1); r = np.random.default_rng(20+s); f = np.full((N, N), -1.); x0 = .07
    for i, (a, l, b) in enumerate(((0, .86, .125), (.42, .56, .085), (-.40, .60, .085), (.86, .36, .062), (-.88, .34, .062))):
        l = l*g*r.uniform(.92, 1.06); dx, dy = X-x0, Y-.5; u = (dx*np.cos(a)+dy*np.sin(a))/l; v = -dx*np.sin(a)+dy*np.cos(a); w = b*(1.15-.35*z)*np.clip(u+.10, 0, 1)**.45*np.clip(1-u, 0, 1)**.8+1e-4; f = np.maximum(f, np.where((u > -.1) & (u < 1), 1-np.abs(v)/w-.30*np.clip(u, 0, 1), -1))
    f = np.maximum(f, 1.15-np.hypot(X-x0-.06, Y-.5)/(.13*(1-.5*z))); n = welle(X, Y, t*.5, 31+s, 4.2, (1, 0)); f = f+.10*n-z*1.25*(.62+.30*stufe(n, -1.2, 1.2)+.35*(1-X)); return hitze(f*rand(), pal)
def projektil(pal, t, s=0):
    cx, cy, R = .66, .5, .20; dx = cx-X; u = dx/.58; w = R*.92*np.clip(1-u, 0, 1)**.75; m = Y-cy-.035*np.sin(TAU*(t+u*1.2))*np.clip(u, 0, 1); n = welle(X, Y, t, 41+s, 3.4, (-1, 0)); schweif = np.where((u > 0) & (u < 1), 1-np.abs(m)/(w+1e-4)-.62*np.clip(u, 0, 1)+.24*n*np.clip(u*1.6, 0, 1), -1); r = np.hypot(X-cx, Y-cy); f = np.maximum(schweif*.78, (1.06-r/R)*1.25+.05*n*(r < R*1.1)); C, a = hitze(f*rand(), pal); q = welle(X, Y, t, 47+s, 4.6, (-.6, .3), 7)
    if pal == 'lava': k = stufe(q, .45, .75)*stufe(R*.98-r, 0, .03); C = C*(1-.80*k[..., None])+hx('5A2320')*.80*k[..., None]                                       # Krustenschollen
    else: k = np.exp(-(q/.13)**2)*stufe(R*.95-r, 0, .05); C = C*(1-.8*k[..., None])+hx(PAL[pal][4])*.8*k[..., None]; g = np.exp(-((r-R*1.22)/.012)**2)*stufe(np.cos(np.arctan2(Y-cy, X-cx)*2-TAU*t), .1, .7); C = C*(1-g[..., None])+hx(PAL[pal][3])*g[..., None]; a = np.maximum(a, g*.9)
    gl = stufe(.055-np.hypot((X-cx+.065), (Y-cy-.075)*1.5), 0, .02); C = C*(1-.75*gl[..., None])+.75*gl[..., None]*np.array([1, 1, .96]); return C, a
def einschlag(pal, t, s=0):
    r = np.random.default_rng(60+s); e = aus(t); P = [(.5, .5, .20*(1-t)**1.2*(.55+min(1, t*5)*.45))]; A = np.sort(r.uniform(0, TAU, 12)+0)
    A = np.arange(12)/12*TAU+r.uniform(-.2, .2, 12)
    for a, l, b in zip(A, r.uniform(.22, .41, 12), r.uniform(.050, .095, 12)): d = .05+l*e; P.append((.5+np.cos(a)*d, .5+np.sin(a)*d-.05*t*t, b*(1-t)**.8)); P.append((.5+np.cos(a)*d*.62, .5+np.sin(a)*d*.62, b*.8*(1-t)**1.3))
    f = kugeln(P); n = welle(X, Y, t*.5, 71+s, 4, (0, 1)); f = (f-.42)*1.15+.06*n-.25*t; ph = np.arctan2(Y-.5, X-.5); q = np.hypot(X-.5, Y-.5); st = 1-q/(.44*min(1, t*6+.5)*(.45+.55*np.abs(np.cos(ph*4+.3))**5)+1e-4); f = np.maximum(f, st*1.2-t*6); R = .07+.37*e+.012*np.sin(ph*7+1)+.008*np.sin(ph*12); ring = (1-np.abs(q-R)/(.038*(1-t)+.004))*(1-t)*.75; f = np.maximum(f, np.where(t < .8, ring+.10*n*(1-t), -1)); return hitze(f*rand(), pal)
def licht(f, hell, mitte, tief, stark=5):
    gy, gx = np.gradient(np.clip(f, -.5, 1.2)); l = -gx*.5*N/60-(-gy)*N/60; l = np.clip(.5+stark*l*.11+.30*np.clip(f, 0, 1), 0, 1); a, b = stufe(l, .28, .40)[..., None], stufe(l, .60, .72)[..., None]; return (hx(tief)*(1-a)+hx(mitte)*a)*(1-b)+hx(hell)*b
def ballen(P, farben, glanz=False):
    """einzelne runde Ballen, von hinten nach vorn, jeder mit eigenem Licht von links oben"""
    H = np.full((N, N), -1.); L = np.zeros((N, N)); A = np.zeros((N, N))
    for k, (x, y, r) in enumerate(P):
        if r < .004: continue
        d = np.hypot(X-x, Y-y)/r; z = np.sqrt(np.clip(1-d*d, 0, 1)); h = z*r+k*.004; l = (-(X-x)/r*.50+(Y-y)/r*.70+z*.50); m = (d < 1) & (h > H); L = np.where(m, l, L); H = np.where(m, h, H); A = np.maximum(A, stufe(1-d, 0, min(.5, .010/r)))
    a, b = stufe(L, -.02, .10)[..., None], stufe(L, .52, .64)[..., None]; C = (hx(farben[2])*(1-a)+hx(farben[1])*a)*(1-b)+hx(farben[0])*b
    if glanz: g = stufe(L, .84, .90)[..., None]; C = C*(1-g)+g
    return C, A
def wolke(farben, t, s=0):
    r = np.random.default_rng(80+s); P = []; e = aus(t)
    for i in range(14):
        w = TAU*i/14+r.uniform(-.3, .3); q = r.uniform(.45, 1); v = r.uniform(.7, 1.1); b = r.uniform(.085, .135)*(1.25-.45*q); weg = np.clip((t-.30-.35*r.uniform())/.38, 0, 1); P.append((.5+np.cos(w)*q*(.05+.21*e), .20+.42*e*v+np.sin(w)*q*(.04+.13*e), b*(.45+.75*e)*(1-weg)**.7))
    P.sort(key=lambda p: -p[1]); C, a = ballen(P, farben); return C, a*rand()*(.95-.25*t)
def spritzer(t, s=0):
    r = np.random.default_rng(110+s); P = []
    for i in range(26):
        a = r.normal(0, .42); v = r.uniform(.55, 1.22); b = r.uniform(.018, .050)
        for k in range(3): u = max(0, t-.035*k); x, y = .5+np.sin(a)*v*u*.62, .09+np.cos(a)*v*u*1.42-1.38*u*u; P.append((x, y, b*(1-.27*k)*(1-.45*t)*(y > .05)))                    # Tropfen mit kurzem Schweif
    for i in range(7): x = (i-3)/3; P.append((.5+x*(.10+.22*aus(t)), .09+.03*(1-abs(x)), .055*(1-abs(x)*.4)*max(0, 1-2.2*t)))
    C, a = ballen(P, ('F4FFFF', '9FDDEE', '4FA6CC'), True); return C, a*rand()*(1-stufe(np.float64(t), .82, 1.))
def funke(pal, i):
    r = np.random.default_rng(130+i); a = r.uniform(-.15, .15); u, v = (X-.5)*np.cos(a)+(Y-.5)*np.sin(a), -(X-.5)*np.sin(a)+(Y-.5)*np.cos(a); L, b = ((.40, .075), (.34, .055), (.22, .16), (.42, .045), (.17, .13), (.30, .09), (.26, .26), (.12, .12))[i]
    f = 1-(np.abs(u/L)**.62+np.abs(v/b)**.62) if i in (2, 6) else 1-np.hypot(np.where(u < 0, u/L, u/(L*.45)), v/b); return hitze(f*1.25*rand(), pal)
def ring(pal, t, s=0):
    q = np.hypot(X-.5, Y-.5); ph = np.arctan2(Y-.5, X-.5); e = aus(t); n = sum(np.sin(k*ph+p) for k, p in ((5, .3), (8, 2.), (13, 4.)))/3; R = .06+.36*e+.012*n; b = .085*(1-t)**.7+.006; f = (1-np.abs(q-R)/b)*(1-t**2)+.10*n*(1-t)-.30*t; return hitze(f*rand(), pal)
STEUER = {'flamme_feuer': ('Flammenwerfer, Lagerfeuer, Feuerstock, Feuerzeuge', 'flamme', 'feuer', 4, 4, 16, True, (.5, .95), 'hoch', 'Blend', .9), 'flamme_gas': ('Bunsenbrenner, Unkrautbrenner', 'flamme', 'gas', 4, 4, 16, True, (.5, .95), 'hoch', 'Blend', .5), 'kaminfeuer': ('Kamin der Homebase', 'kaminfeuer', 'feuer', 6, 4, 24, True, (.5, .955), 'hoch', 'Blend', 1.05)}
for p, g, w in (('feuer', .9, 'Flammenwerfer beim Anzuenden'), ('lava', .8, 'Lava Gun, Lavawerfer'), ('plasma', .5, 'Plasmapistole, Plasmagewehr'), ('plasmaball', 1.4, 'Plasmawerfer')): STEUER['muendung_'+p] = (w, 'muendung', p, 4, 2, 8, False, (.07, .5), 'rechts', 'Blend', g)
for p, r_, w in (('lava', .35, 'Lava Gun, Lavawerfer'), ('plasma', .18, 'Plasmapistole, Plasmagewehr'), ('plasmaball', 1., 'Plasmawerfer')): STEUER['projektil_'+p] = (w, 'projektil', p, 4, 2, 8, True, (.66, .5), 'rechts', 'Blend', round(r_/.20, 3)); STEUER['einschlag_'+p] = (w, 'einschlag', p, 4, 4, 16, False, (.5, .5), 'frei', 'Blend', round(r_*5+.6, 2)); STEUER['bodenring_'+p] = (w, 'ring', p, 4, 2, 8, False, (.5, .5), 'boden', 'Blend', round(r_*6+.6, 2)); STEUER['funken_'+p] = (w, 'funke', p, 4, 2, 8, None, (.5, .5), 'rechts', 'Add', .12)
STEUER['dampf'] = ('Schmelzstelle, alle Werkzeuge', 'wolke', ('FFFFFF', 'E4F3F8', 'B4D6E4'), 4, 4, 16, False, (.5, .85), 'hoch', 'Blend', 1.6); STEUER['rauch'] = ('Fehlschlag, Abkuehlen', 'wolke', ('A79FA6', '7B7480', '55505E'), 4, 4, 16, False, (.5, .85), 'hoch', 'Blend', 1.2); STEUER['schmelzspritzer'] = ('Eis und Schnee getroffen', 'spritzer', None, 4, 4, 16, False, (.5, .9), 'hoch', 'Blend', 1.)
def blatt(name):
    w, art, pal, sp, ze, n, schl, piv, ri, mi, g = STEUER[name]; B = np.zeros((ze*K, sp*K, 4), np.uint8)
    for i in range(n):
        t = i/n if schl or schl is None else i/(n-1)*.96; s = int(hashlib.md5(name.encode()).hexdigest(), 16) % 7; C, a = funke(pal, i) if art == 'funke' else spritzer(t) if art == 'spritzer' else globals()[art](pal, t, 0 if art == 'wolke' and name == 'dampf' else s)
        a = np.clip(a, 0, 1); C = np.clip(C, 0, 1); q = lambda z: z.reshape(K, SS, K, SS, -1).mean((1, 3)); al = q(a[..., None]); c = np.where(al > .002, q(C*a[..., None])/np.maximum(al, .002), 0)
        m = al > .02; rgb = c*m; gew = m.astype(float)                                                               # Farbe in den durchsichtigen Rand ziehen, gegen dunkle Saeume in Mipmaps
        for _ in range(8):
            z = sum(np.roll(rgb, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0))); v = sum(np.roll(gew, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0))); neu = (gew < .5) & (v > 0); rgb = np.where(neu, z/np.maximum(v, 1), rgb); gew = np.where(neu, 1, gew)
        rgb = np.where(gew > .5, rgb, (c*al).sum((0, 1))/max(al.sum(), 1e-6)); y, x = i//sp*K, i % sp*K; B[y:y+K, x:x+K] = np.round(np.concatenate([rgb, al], 2)*255).astype(np.uint8)
    Image.fromarray(B, 'RGBA').save(os.path.join(HIER, name+'.png'), optimize=True)
    return name, dict(datei=name+'.png', sha256=hashlib.sha256(open(os.path.join(HIER, name+'.png'), 'rb').read()).hexdigest(), breite=sp*K, hoehe=ze*K, spalten=sp, zeilen=ze, kachel_px=K, bilder=n, fps={'flamme': 16, 'kaminfeuer': 16, 'projektil': 14, 'muendung': 30, 'einschlag': 28, 'ring': 18, 'wolke': 14, 'spritzer': 24, 'funke': 0}[art], ablauf='Schleife' if schl else 'Varianten' if schl is None else 'einmal', drehpunkt=list(piv), richtung=ri, mischmodus=mi, groesse_m=g, fuer=w)
def vorschau(A):
    W = 8; q = 150; H = len(A); im = Image.new('RGB', (W*q+230, H*q), (214, 232, 241)); d = ImageDraw.Draw(im); G = [Image.new('RGB', (6*170, 3*170+0), (58, 66, 92)) for _ in range(16)]
    for j, (k, m) in enumerate(A.items()):
        b = Image.open(os.path.join(HIER, m['datei'])); d.rectangle((230+4*q, j*q, W*q+230, j*q+q), (58, 66, 92)); d.text((10, j*q+60), k, (30, 36, 60)); d.text((10, j*q+76), f"{m['bilder']} Bilder, {m['ablauf']}", (30, 36, 60)); f = lambda i: b.crop((i % m['spalten']*K, i//m['spalten']*K, (i % m['spalten']+1)*K, (i//m['spalten']+1)*K))
        for i in range(W): z = f(min(m['bilder']-1, i*m['bilder']//W)).resize((q, q), Image.LANCZOS); im.paste(z, (230+i*q, j*q), z)
        if j < 18:
            for i, g in enumerate(G): z = f(i % m['bilder']).resize((170, 170), Image.LANCZOS); g.paste(z, (j % 6*170, j//6*170), z)
    im.save(os.path.join(HIER, 'vorschau.jpg'), quality=88); G[0].save(os.path.join(HIER, 'vorschau.gif'), save_all=True, append_images=G[1:], duration=65, loop=0)
if __name__ == '__main__':
    with cf.ProcessPoolExecutor(6) as ex: A = dict(ex.map(blatt, STEUER))
    json.dump(dict(farbraum='sRGB', alpha='gerade (nicht vormultipliziert)', hinweis='Drehpunkt in Kachelanteilen von links oben. groesse_m = Kantenlaenge des Quads; beim Projektil entspricht der Kern dem bisherigen Radius.', blaetter=A), open(os.path.join(HIER, 'atlas.json'), 'w', encoding='utf-8', newline='\n'), indent=1); vorschau(A); print(len(A), 'Atlanten')
