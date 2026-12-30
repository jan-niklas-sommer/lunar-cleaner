"""Feldhase, Ruhelage ist der geduckte Sitz. blender -b --factory-startup -P hase.py -- alles"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from tierkit import *
OHR = {q: Ohr((v*.017, .322, -.176), (v*.050, .470, -.128), (v*.80, .12, -1.), (.012, .017, .0215, .0235, .020, .007), .0044, .013, .012) for v, q in ((-1, 'L'), (1, 'R'))}
SCHWANZ = [(0, .200, .178), (0, .200, .206), (0, .188, .230), (0, .168, .244)]
M = dict(Huefte=(0, .200, .115), Ruecken1=(0, .222, .055), Ruecken2=(0, .214, -.012), Brust=(0, .190, -.072), Hals=(0, .205, -.118), Hals2=(0, .238, -.146), Kopf=(0, .270, -.166), Kiefer=(0, .266, -.200), Nase=(0, .270, -.236),
         Schulter=(.028, .212, -.078), Oberarm=(.034, .150, -.112), Unterarm=(.038, .104, -.076), Mittelhand=(.036, .044, -.100), Zehen=(.036, .014, -.106), Schenkel=(.040, .180, .118), Bein=(.060, .112, .040), Lauf=(.058, .042, .146), Fuss=(.058, .015, .058))
def formen():
    F = [ei('Huefte', 'rumpf', (0, .186, .112), (.068, .076, .080)), ei('Ruecken1', 'rumpf', (0, .200, .045), (.064, .072, .080)), ei('Ruecken2', 'rumpf', (0, .186, -.015), (.057, .068, .072)), ei('Brust', 'rumpf', (0, .170, -.070), (.050, .060, .060)),
         kapsel('Hals', 'rumpf', (0, .186, -.096), (0, .222, -.136), .050, .044), kapsel('Hals2', 'rumpf', (0, .222, -.136), (0, .264, -.166), .044, .038),
         ei('Kopf', 'kopf', (0, .291, -.188), (.040, .042, .050)), ei('Kopf', 'kopf', (0, .284, -.222), (.028, .030, .038)), ei('Nase', 'kopf', (0, .2785, -.249), (.0200, .0180, .0170)), ei('Kiefer', 'kopf', (0, .264, -.226), (.0170, .0125, .0240)), ei('Nase', 'nase', (0, .2885, -.2655), (.0088, .0060, .0055))]
    for v, q in ((-1, 'L'), (1, 'R')):
        m = lambda n: (v*M[n][0], *M[n][1:]); o = lambda x, y, z: (v*x, y, z)
        F += [ei('Kopf', 'kopf', o(.017, .276, -.206), (.025, .027, .032)), ei('Nase', 'kopf', o(.0088, .2735, -.2545), (.0120, .0105, .0115)), OHR[q].form(f'Ohr_{q}', f'ohr{q}')]
        F += [kapsel(f'Schulter_{q}', f'v{q}', o(.026, .200, -.074), m('Oberarm'), .032, .028), kapsel(f'Oberarm_{q}', f'v{q}', m('Oberarm'), m('Unterarm'), .029, .020), kapsel(f'Unterarm_{q}', f'v{q}', m('Unterarm'), m('Mittelhand'), .0195, .0135), kapsel(f'Mittelhand_{q}', f'v{q}', m('Mittelhand'), m('Zehen'), .0135, .0125)]
        F += [ei(f'Schenkel_{q}', f'h{q}', o(.046, .152, .088), (.032, .068, .062), kipp=-.55), kapsel(f'Schenkel_{q}', f'h{q}', o(.044, .172, .110), m('Bein'), .040, .029), kapsel(f'Bein_{q}', f'h{q}', m('Bein'), m('Lauf'), .029, .0165), kapsel(f'Lauf_{q}', f'h{q}', m('Lauf'), o(.058, .0175, .062), .0170, .0150)]
        F += [ei(f'Zehen_{q}', f'pfZ{q}', o(.036, .0125, -.112), (.0135, .0125, .0190))]+[kapsel(f'Zehen_{q}', f'pfZ{q}', o(.036+d*.7, .0110, -.116), o(.036+d, .0068, -.1285-e), .0068, .0064) for d, e in ((-.0085, 0), (0, .005), (.0085, 0))]
        F += [ei(f'Fuss_{q}', f'pfF{q}', o(.058, .0140, .044), (.0170, .0140, .0260))]+[kapsel(f'Fuss_{q}', f'pfF{q}', o(.058+d*.7, .0125, .036), o(.058+d, .0078, .0165-e), .0078, .0072) for d, e in ((-.0105, 0), (0, .006), (.0105, 0))]
    r = (.020, .022, .021, .013); F += [kapsel(f'Schwanz{i}', 'schwanz', SCHWANZ[i], SCHWANZ[i+1], r[i], r[i+1]) for i in range(3)]
    return F
class Hase(Tier):
    name = 'hase'; kopfmass = 1.14; zellen = .0031; glatt_w = .008; ohren = OHR; schwanz = SCHWANZ; knochen = vierbeiner(M, OHR, SCHWANZ); formen = formen(); strichmass = (.0024, .020, .0085, .034); schulter_h = .28; haarfarbe = 'EDE3D2'; dreiecke = (30000, 12500, 5000)
    gruppen = dict(rumpf=(60, 0), kopf=(150, .024), nase=(260, .003), ohrL=(260, .010), ohrR=(260, .010), vL=(170, .026), vR=(170, .026), hL=(150, .026), hR=(150, .026), pfZL=(460, .012), pfZR=(460, .012), pfFL=(460, .014), pfFR=(460, .014), schwanz=(120, .014))
    augen = dict(x=.0255, y=.2965, z=-.204, gier=1.08, kipp=.10, schraeg=.06, r=.0142, tief=.50, oben=.92, unten=-.80); schnurr = [((.014, .2745+.003*i, -.252), (.88, .16*i, .22), .052-.005*abs(i)) for i in (-1, 0, 1)]
    def malen(s, P, N, w):
        f = Farbe(s, P, N, w, 'B08651'); mix, x, y, z, ax, wob, wf, kopf, rumpf, sw = f.mix, f.x, f.y, f.z, f.ax, f.wob, f.wf, f.kopf, f.rumpf, f.sw; stich = (rausch(P*A([1, .45, .40])/.0015, 31)+rausch(P*A([1, .5, .4])/.0028, 32))/2
        mix('7E5D3A', (rumpf+kopf*.6)*st(N[:, 1]+.12*wob, .15, .95)*.62); mix('C99A5C', rumpf*st(.185-y+.008*wob, -.02, .05)*.55); mix('C98F4E', f.hals*st(-N[:, 1]+.3-.6*N[:, 2], .1, .9)*.6); mix('4B3626', (rumpf+kopf*.8)*st(stich, .50, .72)*st(N[:, 1]+.25, 0, .8)*.42); mix('E3C48F', (rumpf+kopf*.7)*st(1-stich, .52, .74)*.30)
        bauch = np.maximum(rumpf*st(-N[:, 1]+.10*wob, .40, .80)*st(.165-y, 0, .02), (f.hb+f.vb)*st(-N[:, 0]*np.sign(x)+.1*wob, .45, .9)*.75); kinn = kopf*st(.2700-y+.0015*wf, 0, .006); wange = kopf*st(.0125-np.hypot((y-.272)*.9, (z+.215)*.55), 0, .010)*.45
        mix('F6EDDD', np.clip(np.maximum(bauch, kinn), 0, 1)); mix('E8D3AC', wange); mix('F1E3C8', kopf*st(.0150-np.hypot((ax-.0105)*.85, y-.2750), 0, .009)*st(-z, .238, .252)*.85); mix('D9B47C', (f.vb+f.hb)*st(.06-y, 0, .05)*.5)
        for q, v, R, c in s.AUG: d = np.linalg.norm((P-c)@R*A([.80, 1.05, 1.]), axis=1)/s.augen['r']; mix('EFDDB8', kopf*st(1.72-d+.05*wf, 0, .38)*.80)
        ob = st(N[:, 2]*-.6+N[:, 1]*.8, -.25, .15); mix('F8F1E4', sw*(1-ob)); mix('2C211C', sw*ob*.92)
        f.ohren('E3C3A0', 'B98A72', '2A1F1B', .74, ab=.70, rand_ab=.74); f.nase((0, .2885, -.2655), (.0088, .0060, .0055), '7A4A3E', .42); f.mund(.2700, -.238, -.2655, bogen=-.003, unter=.2850, dicke=.0012, farbe='5A3A2C'); return f.fertig()
    def laenge(s, P, w): return 1-.50*s.an(w, 'Kopf', 'Kiefer', 'Nase', 'Mittelhand', 'Zehen', 'Lauf', 'Fuss', 'Unterarm', 'Ohr', 'Ohrspitze')
    def auge_malen(s, q, p): return auge_standard(s, q, p, '9A5E22', pupille=.72)
SW = [0, 0, 0]
def ruhe(t):
    n = max(0, sin(t*2))*sin(18*t); a = .5+.5*sin(4*t); return {'hy': .0012*a, 'Ruecken1.x': .010*a, 'Brust.x': -.012*a, 'Hals.x': .004*a, 'Nase.x': .10*n, 'Ohr_L.x': .28, 'Ohr_R.x': .28, 'Schwanz0.x': .05}
def hocke(g=1.):
    return {'hy': 0, 'hz': -.004*g, 'Huefte.x': .16*g, 'Ruecken2.x': -.10*g, 'Hals.x': .06*g, 'Hals2.x': .05*g, 'Kopf.x': -.17*g, 'Schwanz1.x': -.1*g}
def sitzen(t):
    w = {**hocke(), **ruhe(t)}; k = rund(t, (0, 0), (.20, 0), (.30, .5), (.46, .5), (.56, -.45), (.74, -.45), (.86, 0)); dazu(w, Hals__y=.3*k, Hals2__y=.2*k, Kopf__y=.4*k, Kopf__x=.05*rund(t, (0, 0), (.38, 1), (.65, -.5), (.9, 0)))
    dazu(w, Ohr_L__y=-.55*rund(t, (0, 0), (.12, 0), (.18, 1), (.36, 1), (.42, 0), (.95, 0)), Ohr_R__y=.55*rund(t, (0, 0), (.50, 0), (.56, 1), (.72, 1), (.80, 0), (.95, 0)), Ohr_L__x=.14*k, Ohr_R__x=-.14*k)
    w['lid'] = min(1, sum(puls(t, m, .009) for m in (.08, .42, .80))); return w
def fressen(t):
    k = sin(16*t); u = rund(t, (0, 0), (.55, 0), (.66, 1), (.84, 1), (.94, 0)); w = ruhe(t); dazu(w, Huefte__x=-.05, Ruecken2__x=-.10+.05*u, Brust__x=-.20+.08*u, Hals__x=-.62+.42*u, Hals2__x=-.45+.30*u, Kopf__x=.36-.24*u+.02*k, Kopf__y=.10*sin(t)*(1-u), Ohr_L__x=.75-.35*u, Ohr_R__x=.75-.35*u, Ohr_L__y=.3*puls(t, .3, .03), Ohr_R__y=-.4*puls(t, .75, .04))
    w['Kiefer.x'] = -.10+.10*k; w['Kiefer.y'] = .07*sin(8*t); w['Nase.x'] = .05*k; w['lid'] = min(1, .12+puls(t, .48, .012)+puls(t, .9, .012)); w['vL.z'] = .006; w['vR.z'] = -.010; return w
def aufmerken(t):
    e = lauf(t, (0, 0), (.12, -.07), (.55, 1.05), (.72, 1), (1, 1)); a = lauf(t, (0, 0), (.15, 0), (.42, 1), (1, 1)); w = {**hocke(1-a), **ruhe(0)}; o = lauf(t, (0, 0), (.30, 1), (1, 1))
    dazu(w, hy=.012*e, hz=-.012*e, Huefte__x=.82*e, Ruecken1__x=.16*e, Ruecken2__x=.02*e, Brust__x=-.08*e, Hals__x=-.06*e, Hals2__x=-.18*e, Kopf__x=-.62*e, Ohr_L__x=-.34*o, Ohr_R__x=-.34*o, Ohr_L__y=-.42*o, Ohr_R__y=.42*o, Schwanz0__x=-.35*e, Schwanz1__x=-.2*e)
    for b, d in (('vL', 0), ('vR', .12)): w.update({f'{b}.frei': a, f'{b}.fo': -.30+d, f'{b}.fu': .85-d, f'{b}.fm': -.75, f'{b}.ff': -.85})
    w['lid'] = min(1, puls(t, .10, .03))-.15*max(0, e); return w
S_HOP, S_RENN = .34, 1.15
def hoppeln(t):
    sp = rund(t, (.02, .8), (.22, .55), (.50, -1), (.66, -.6), (.86, .5)); z = rund(t, (.02, -.016), (.26, .036), (.50, -.018), (.72, -.026)); y = rund(t, (.02, .1), (.18, -.35), (.36, -.1), (.52, .5), (.72, 1.), (.90, .6)); w = ruhe(t)
    dazu(w, hy=.006+.024*y, hz=z, Huefte__x=.12*sp-.20*max(0, y)+.05, Ruecken1__x=-.12*sp+.02, Ruecken2__x=-.12*sp, Brust__x=-.05*sp+.10*max(0, y), Hals__x=.02+.06*sp, Kopf__x=-.03+.08*max(0, y), Ohr_L__x=.30+.10*sin(t, -.3), Ohr_R__x=.30+.10*sin(t, -.34), Schwanz0__x=-.2)
    beine(w, t, (.36, .42, .0, .0), S_HOP, (.60, .52), (.034, .050), zc=(-.012, .010), b=(1.0, .30), f=(.8, .7), schulter=.12); w['vL.z'] -= 0; return w
def rennen(t):
    sp = rund(t, (.02, .85), (.15, -.1), (.32, -1), (.48, -.6), (.64, .35), (.84, 1)); y = rund(t, (.02, .15), (.12, -.4), (.32, 1), (.50, -.5), (.62, -.1), (.82, 1)); p = rund(t, (.04, .2), (.18, 1), (.36, .3), (.52, -1), (.70, -.6), (.90, .1)); w = {}
    dazu(w, hy=.026+.030*y, hz=-.020*sp, Huefte__x=.04+.34*sp+.12*p, Ruecken1__x=.02-.34*sp, Ruecken2__x=.02-.26*sp, Brust__x=.02-.08*sp, Hals__x=-.24+.08*sp-.08*p, Hals2__x=-.12, Kopf__x=.16+.12*sp-.04*p, Ohr_L__x=1.02+.10*sin(t, .1), Ohr_R__x=1.02+.10*sin(t, .1), Ohr_L__y=.20, Ohr_R__y=-.20, Ohrspitze_L__x=.12+.10*p, Ohrspitze_R__x=.12+.10*p, Schwanz0__x=-.25)
    return beine(w, t, (.44, .55, .0, .04), S_RENN, (.19, .19), (.062, .070), zc=(-.020, -.022), b=(1.7, .3), f=(1.2, 1.0), schulter=.34)
Hase.clips = {'Sitzen': (sitzen, 6., 144, True), 'Fressen': (fressen, 5., 160, True), 'Aufmerken': (aufmerken, .9, 40, False), 'Hoppeln': (hoppeln, .70, 42, True, S_HOP), 'Rennen': (rennen, .30, 36, True, S_RENN)}
Hase.tempo = dict(walk=round(S_HOP/.70, 2), flee=round(S_RENN/.30, 2))
TIER = Hase().fertig()
if __name__ == '__main__': start(TIER)
