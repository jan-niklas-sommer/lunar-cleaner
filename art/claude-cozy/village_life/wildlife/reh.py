"""Rehbock, jung, mit kurzen Spiessen. blender -b --factory-startup -P reh.py -- alles"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from tierkit import *
OHR = {q: Ohr((v*.040, .925, -.352), (v*.128, 1.030, -.322), (v*.35, .05, -1.), (.024, .038, .044, .041, .029, .009), .0070, .024, .010) for v, q in ((-1, 'L'), (1, 'R'))}
SCHWANZ = [(0, .668, .285), (0, .655, .318), (0, .630, .338), (0, .600, .344)]
M = dict(Huefte=(0, .640, .215), Ruecken1=(0, .652, .100), Ruecken2=(0, .645, -.020), Brust=(0, .635, -.140), Hals=(0, .665, -.225), Hals2=(0, .770, -.292), Kopf=(0, .870, -.345), Kiefer=(0, .872, -.400), Nase=(0, .868, -.485),
         Schulter=(.048, .675, -.160), Oberarm=(.058, .545, -.218), Unterarm=(.064, .440, -.152), Mittelhand=(.059, .235, -.168), Zehen=(.057, .052, -.174), Schenkel=(.058, .620, .225), Bein=(.074, .455, .150), Lauf=(.064, .292, .276), Fuss=(.060, .056, .246))
def formen():
    F = [ei('Huefte', 'rumpf', (0, .622, .212), (.086, .094, .100)), ei('Ruecken1', 'rumpf', (0, .622, .105), (.084, .090, .125)), ei('Ruecken2', 'rumpf', (0, .605, -.015), (.092, .110, .130)), ei('Brust', 'rumpf', (0, .598, -.130), (.086, .120, .115)),
         kapsel('Hals', 'rumpf', (0, .630, -.190), (0, .765, -.288), .078, .056), kapsel('Hals2', 'rumpf', (0, .765, -.288), (0, .872, -.350), .056, .048),
         ei('Kopf', 'kopf', (0, .905, -.385), (.056, .053, .068)), kapsel('Kopf', 'kopf', (0, .898, -.415), (0, .874, -.500), .038, .0235), kapsel('Kiefer', 'kopf', (0, .868, -.400), (0, .8580, -.486), .029, .0175), ei('Nase', 'kopf', (0, .8740, -.5080), (.0215, .0170, .0160)), ei('Nase', 'nase', (0, .8800, -.5215), (.0172, .0122, .0098))]
    for v, q in ((-1, 'L'), (1, 'R')):
        m = lambda n: (v*M[n][0], *M[n][1:]); o = lambda x, y, z: (v*x, y, z)
        F += [ei('Kopf', 'kopf', o(.028, .890, -.390), (.030, .036, .042)), OHR[q].form(f'Ohr_{q}', f'ohr{q}')]
        F += [kapsel('Kopf', 'spiess', o(.022, .946, -.382), o(.023, .963, -.381), .0125, .0125), kapsel('Kopf', 'spiess', o(.023, .960, -.381), o(.033, 1.045, -.386), .0088, .0036)]
        F += [ei(f'Schulter_{q}', f'v{q}', o(.052, .610, -.170), (.040, .092, .062), kipp=.30), kapsel(f'Oberarm_{q}', f'v{q}', m('Oberarm'), m('Unterarm'), .046, .030), kapsel(f'Unterarm_{q}', f'v{q}', m('Unterarm'), m('Mittelhand'), .0290, .0175), ei(f'Unterarm_{q}', f'v{q}', o(.059, .238, -.170), (.0185, .026, .0195)), kapsel(f'Mittelhand_{q}', f'v{q}', m('Mittelhand'), m('Zehen'), .0155, .0140)]
        F += [ei(f'Schenkel_{q}', f'h{q}', o(.054, .555, .200), (.046, .115, .082), kipp=-.42), kapsel(f'Schenkel_{q}', f'h{q}', o(.056, .590, .215), m('Bein'), .060, .036), kapsel(f'Bein_{q}', f'h{q}', m('Bein'), m('Lauf'), .0370, .0185), ei(f'Lauf_{q}', f'h{q}', o(.064, .292, .280), (.0170, .028, .0215)), kapsel(f'Lauf_{q}', f'h{q}', m('Lauf'), m('Fuss'), .0170, .0145)]
        for n in ('Zehen', 'Fuss'):
            x, y, z = M[n]; F += [kapsel(f'{n}_{q}', f'pf{n[0]}{q}', o(x, y, z), o(x, .030, z-.014), .0155, .0150)]+[kapsel(f'{n}_{q}', f'pf{n[0]}{q}', o(x+d, .030, z-.014), o(x+d*1.15, .0110, z-.028), .0112, .0098) for d in (-.0088, .0088)]+[kapsel(f'{n}_{q}', f'pf{n[0]}{q}', o(x+d*1.1, .0095, z-.012), o(x+d*.95, .0068, z-.041), .0095, .0066) for d in (-.0088, .0088)]
    r = (.022, .024, .020, .010); F += [kapsel(f'Schwanz{i}', 'schwanz', SCHWANZ[i], SCHWANZ[i+1], r[i], r[i+1]) for i in range(3)]
    return F
class Reh(Tier):
    name = 'reh'; kopfmass = 1.14; zellen = .0046; glatt_w = .013; ohren = OHR; schwanz = SCHWANZ; knochen = vierbeiner(M, OHR, SCHWANZ); formen = formen(); strichmass = (.0040, .034, .016, .070); fellkraft = .85; schulter_h = .70; dreiecke = (36000, 14500, 7000)
    gruppen = dict(rumpf=(38, 0), kopf=(100, .040), nase=(200, .005), ohrL=(150, .018), ohrR=(150, .018), spiess=(320, .010), vL=(120, .055), vR=(120, .055), hL=(110, .055), hR=(110, .055), pfZL=(420, .014), pfZR=(420, .014), pfFL=(420, .014), pfFR=(420, .014), schwanz=(120, .030))
    augen = dict(x=.040, y=.9085, z=-.408, gier=.92, kipp=.06, schraeg=.10, r=.0192, tief=.48, oben=.88, unten=-.78)
    def schonen(s, P):
        """Spiesse und Ohrspitzen"""
        h = s.kp(P); m = (h[:, 1] > .955) & (np.abs(np.abs(h[:, 0])-.0225-.1*np.maximum(0, h[:, 1]-.96)) < .014) & (np.abs(h[:, 2]+.383) < .016)
        for o in s.ohren.values(): u, v, W, e, w = o.lokal(h); m |= (v > .90) & (v < 1.2) & (np.abs(e) < 2) & (np.abs(w) < .02)
        return 1.*m
    def malen(s, P, N, w):
        f = Farbe(s, P, N, w, 'B9723A'); mix, x, y, z, ax, wob, wf, kopf, rumpf, sw = f.mix, f.x, f.y, f.z, f.ax, f.wob, f.wf, f.kopf, f.rumpf, f.sw
        mix('93532A', rumpf*st(N[:, 1]+.15*wob, .35, 1.)*.65); mix('D39A5F', rumpf*st(.58-y+.02*wob, -.05, .07)*.60); mix('A2734A', kopf*.45); mix('7A5134', kopf*st(y+.004*wob, .915, .945)*st(.045-ax, 0, .03)*.55); mix('C9935E', (f.vb+f.hb)*st(.40-y, 0, .25)*.55); mix('8E5B34', (f.vb+f.hb)*st(-N[:, 2]*1.+.15*wob, .2, .95)*st(.42-y, 0, .2)*.40)
        bauch = rumpf*st(-N[:, 1]+.12*wob, .55, .9)*st(.56-y, 0, .03)*.85; innen = (f.vb+f.hb+rumpf*st(.52-y, 0, .06))*st(-N[:, 0]*np.sign(x)+.12*wob, .45, .95)*st(y, .25, .4)*.7; mix('F1E2C6', np.clip(np.maximum(bauch, innen), 0, 1)); mix('EAD3AE', f.hals*st(.030-ax+.006*wob, 0, .025)*st(-N[:, 2], .2, .7)*st(.80-y, -.05, .06)*.45)
        spiegel = (rumpf+sw)*st(1-np.hypot(x/.088, (y-.612)/.098)+.05*wf+.03*wob, 0, .16)*st(N[:, 2]+.05*wob, .10, .42); mix('8A4F2A', (rumpf+sw)*st(1.22-np.hypot(x/.088, (y-.612)/.098)+.05*wf, 0, .22)*st(N[:, 2], .0, .35)*.5); mix('FBF5E8', np.clip(np.maximum(spiegel, sw*st(N[:, 2]+N[:, 1]*.2, -.6, -.2)), 0, 1))
        kinn = kopf*st(.8640-y+.0015*wf, 0, .008); lippe = kopf*st(.012-np.hypot((ax-.0165)*.9, (y-.8755)*.8), 0, .008)*st(-z, .490, .503); mix('4A3026', kopf*st(-z+.004*wob, .462, .500)*st(y, .866, .874)*.70); mix('F8F0E0', np.clip(np.maximum(kinn, lippe*.9), 0, 1))
        for q, v, R, c in s.AUG: l = (P-c)@R; d = np.hypot(l[:, 0], l[:, 1]*1.15)/s.augen['r']; kopf_ = kopf*st(-l[:, 2], -.012, .0); mix('EFD9B3', kopf_*st(1.95-d+.06*wf, 0, .5)*.50); mix('3A2419', kopf_*st(1.34-d, 0, .22)*.55)
        horn = st(.0165-np.hypot(ax-(.0225+.1*np.maximum(0, y-.96)), z+.383), 0, .004)*st(y, .944, .952)*kopf; mix('5B4232', horn); mix('CDB18A', horn*st(y, .985, 1.04)); f.rauh = f.rauh-.25*horn; f.tiefe = np.maximum(f.tiefe, horn*.6)
        huf = (s.an(w, 'Zehen', 'Fuss') > .5)*st(.034-f.Y+.002*wf, 0, .006); mix('2B2220', huf); f.rauh = f.rauh-.38*huf; f.tiefe = np.maximum(f.tiefe, huf)
        f.ohren('F2E6D0', 'C79E84', '4A3024', .88, ab=.62, rand_ab=.78); f.nase((0, .8800, -.5215), (.0172, .0122, .0098)); f.mund(.8655, -.462, -.5210, bogen=-.003, unter=.8715, dicke=.0016); return f.fertig()
    def laenge(s, P, w): return 1-.55*s.an(w, 'Kopf', 'Kiefer', 'Nase', 'Mittelhand', 'Zehen', 'Lauf', 'Fuss', 'Unterarm')
    def auge_malen(s, q, p): return auge_standard(s, q, p, '6B3D1E', pupille=.70)
def ruhe(t):
    w = {'hy': -.008+.002*sin(2*t), 'hx': .005*sin(t), 'Huefte.z': .010*sin(t), 'Brust.x': .006*sin(2*t, .1), 'Hals.x': -.008*sin(2*t, .1), 'hL.z': .025, 'hR.z': -.02, 'vR.z': .012}; w['Schwanz0.y'] = .5*(puls(t, .31, .010)-puls(t, .33, .010)+puls(t, .35, .010)); return w
def ohrspiel(w, t, L, R):
    for q, v, z in (('L', -1, L), ('R', 1, R)): w[f'Ohr_{q}.y'] = w.get(f'Ohr_{q}.y', 0)+v*.65*rund(t, *z); w[f'Ohr_{q}.z'] = -v*.12*rund(t, *z)
def stehen(t):
    w = ruhe(t); k = rund(t, (0, 0), (.16, 0), (.28, .5), (.44, .5), (.56, -.4), (.74, -.4), (.88, 0)); dazu(w, Hals__y=.25*k, Hals2__y=.30*k, Kopf__y=.5*k, Hals__x=.03*k*k, Kopf__x=-.06*k*k); ohrspiel(w, t, ((0, 0), (.10, 0), (.14, 1), (.30, 1), (.35, .1), (.95, 0)), ((0, 0), (.48, 0), (.53, 1), (.62, .3), (.68, 1), (.80, 0), (.95, 0))); w['Kiefer.y'] = .10*sin(10*t)*rund(t, (0, 0), (.58, 0), (.63, 1), (.74, 1), (.80, 0)); w['lid'] = min(1, sum(puls(t, m, .008) for m in (.06, .47, .92))); return w
def fressen(t):
    k = sin(10*t); u = rund(t, (0, 0), (.30, 0), (.40, 1), (.48, .2), (.55, 0), (.80, 0), (.90, .8), (.97, 0)); w = ruhe(t)
    dazu(w, hy=-.030, hz=-.010, Huefte__x=-.16, Ruecken1__x=-.05, Ruecken2__x=-.08, Brust__x=-.32, Hals__x=-1.28+.16*u, Hals2__x=-.42+.08*u, Kopf__x=.92+.05*u+.02*k, Hals__y=.12*sin(t), Kopf__y=.10*sin(t, -.08), Schulter_L__x=.05, Schulter_R__x=-.05); w['vL.z'] = -.120; w['vR.z'] = .070
    w['Kiefer.x'] = (-.07+.07*k)*(1-u); w['Kiefer.y'] = .06*sin(5*t); ohrspiel(w, t, ((0, .3), (.22, .3), (.28, 1), (.42, 1), (.5, .3)), ((0, .3), (.6, .3), (.66, 1), (.76, 1), (.84, .3))); w['lid'] = min(1, .10+sum(puls(t, m, .012) for m in (.18, .70))); return w
def aufmerken(t):
    e = lauf(t, (0, 0), (.12, -.08), (.45, 1.06), (.62, 1), (1, 1)); w = ruhe(0); p = lauf(t, (0, 0), (.5, 0), (.72, 1), (1, 1)); dazu(w, hy=.010*e, hz=-.012*e, Huefte__x=.03*e, Brust__x=.05*e, Hals__x=.24*e, Hals2__x=.12*e, Kopf__x=-.32*e, Kopf__y=.10*p, Ohr_L__y=-.18*e, Ohr_R__y=.18*e, Ohr_L__z=-.42*e, Ohr_R__z=.42*e, Schwanz0__x=-.5*e, lid=min(1, puls(t, .10, .03))-.15*max(0, e)); return w
S_GEH, S_RENN = .88, 2.60
def gehen(t):
    w = {}; dazu(w, hy=-.022+.007*sin(2*t, .05), hx=.006*sin(t, .1), Huefte__y=.045*sin(t, .2), Huefte__z=.025*sin(t), Ruecken2__y=-.05*sin(t, .2), Brust__z=-.025*sin(t), Hals__x=-.12+.05*sin(2*t, .30), Hals2__x=-.05+.03*sin(2*t, .26), Kopf__x=.16-.06*sin(2*t, .28), Schwanz0__x=.05*sin(2*t)); ohrspiel(w, t, ((0, .1), (.3, .1), (.4, .7), (.6, .7), (.7, .1)), ((0, .1), (.5, .3)))
    return beine(w, t, (.25, .75, 0, .5), S_GEH, (.62, .62), (.085, .075), zc=(-.010, -.010), b=(1.15, .22), f=(.9, .7), schulter=.17)
def rennen(t):
    y = rund(t, (.0, -.35), (.10, -.8), (.20, .0), (.40, 1), (.60, -.36), (.68, -.52), (.80, 0), (.90, .25)); sp = rund(t, (0, .8), (.12, .1), (.26, -1), (.45, -.35), (.60, 0), (.76, .6), (.90, 1)); p = rund(t, (.0, .2), (.12, 1.), (.24, .85), (.44, -.25), (.58, -1), (.72, -.75), (.90, 0)); w = {}
    dazu(w, hy=-.015+.105*y, hz=-.02*sp, Huefte__x=.14*sp+.20*p, Ruecken1__x=-.14*sp, Ruecken2__x=-.13*sp, Brust__x=-.03*sp, Hals__x=-.12-.10*p, Hals2__x=-.04-.03*p, Kopf__x=.12-.08*p+.03*sp, Ohr_L__y=.7, Ohr_R__y=-.7, Ohr_L__z=.10, Ohr_R__z=-.10, Ohr_L__x=.35+.08*y, Ohr_R__x=.35+.08*y, Schwanz0__x=-.8, Schwanz1__x=-.2)
    return beine(w, t, (.56, .62, .0, .04), S_RENN, (.20, .20), (.15, .15), zc=(-.04, -.07), b=(1.35, .45), f=(1.1, 1.0), schulter=.26, spitze=(.52, .5))
Reh.clips = {'Stehen': (stehen, 7., 168, True), 'Fressen': (fressen, 6., 180, True), 'Aufmerken': (aufmerken, 1.0, 44, False), 'Gehen': (gehen, 1.05, 42, True, S_GEH), 'Rennen': (rennen, .60, 100, True, S_RENN)}
Reh.tempo = dict(walk=round(S_GEH/1.05, 2), flee=round(S_RENN/.60, 2))
TIER = Reh().fertig()
if __name__ == '__main__': start(TIER)
