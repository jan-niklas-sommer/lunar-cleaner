"""Rotfuchs. blender -b --factory-startup -P fuchs.py -- alles"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from tierkit import *
OHR = {q: Ohr((v*.040, .492, -.262), (v*.066, .600, -.250), (v*.42, .10, -1.), (.030, .035, .033, .027, .018, .006), .0075, .016, .006) for v, q in ((-1, 'L'), (1, 'R'))}
SCHWANZ = [(0, .338, .222), (0, .322, .282), (0, .292, .342), (0, .258, .404), (0, .230, .470), (0, .214, .540), (0, .210, .612)]
M = dict(Huefte=(0, .312, .165), Ruecken1=(0, .322, .080), Ruecken2=(0, .322, -.010), Brust=(0, .315, -.095), Hals=(0, .345, -.165), Hals2=(0, .392, -.212), Kopf=(0, .436, -.250), Kiefer=(0, .428, -.300), Nase=(0, .428, -.372),
         Schulter=(.036, .345, -.120), Oberarm=(.043, .272, -.160), Unterarm=(.047, .196, -.112), Mittelhand=(.046, .086, -.126), Zehen=(.046, .022, -.134), Schenkel=(.043, .305, .172), Bein=(.054, .206, .118), Lauf=(.051, .112, .206), Fuss=(.050, .022, .184))
def formen():
    F = [ei('Huefte', 'rumpf', (0, .303, .168), (.060, .066, .074)), ei('Ruecken1', 'rumpf', (0, .306, .080), (.053, .058, .085)), ei('Ruecken2', 'rumpf', (0, .298, -.008), (.060, .070, .085)), ei('Brust', 'rumpf', (0, .290, -.100), (.064, .084, .085)),
         kapsel('Hals', 'rumpf', (0, .318, -.150), (0, .372, -.200), .068, .062), kapsel('Hals2', 'rumpf', (0, .372, -.200), (0, .425, -.248), .062, .054),
         ei('Kopf', 'kopf', (0, .456, -.278), (.068, .058, .064)), ei('Kopf', 'kopf', (0, .438, -.306), (.052, .042, .052)), kapsel('Kopf', 'kopf', (0, .446, -.318), (0, .432, -.386), .031, .0165), kapsel('Kiefer', 'kopf', (0, .423, -.306), (0, .4185, -.374), .024, .0115),
         ei('Nase', 'nase', (0, .4385, -.4015), (.0104, .0080, .0088))]
    for v, q in ((-1, 'L'), (1, 'R')):
        m = lambda n: (v*M[n][0], *M[n][1:]); o = lambda x, y, z: (v*x, y, z)
        F += [ei('Kopf', 'kopf', o(.040, .434, -.284), (.036, .034, .042)), kapsel('Kopf', 'backe', o(.048, .430, -.276), o(.086, .404, -.226), .028, .0045), kapsel('Kopf', 'backe', o(.040, .418, -.274), o(.062, .380, -.232), .026, .0045)]
        F += [OHR[q].form(f'Ohr_{q}', f'ohr{q}')]
        F += [kapsel(f'Schulter_{q}', f'v{q}', o(.036, .335, -.112), m('Oberarm'), .038, .036), kapsel(f'Oberarm_{q}', f'v{q}', m('Oberarm'), m('Unterarm'), .037, .025), kapsel(f'Unterarm_{q}', f'v{q}', m('Unterarm'), m('Mittelhand'), .0250, .0165), kapsel(f'Mittelhand_{q}', f'v{q}', m('Mittelhand'), m('Zehen'), .0165, .0150)]
        F += [ei(f'Schenkel_{q}', f'h{q}', o(.046, .262, .160), (.034, .070, .056), kipp=-.45), kapsel(f'Schenkel_{q}', f'h{q}', o(.044, .285, .165), m('Bein'), .044, .029), kapsel(f'Bein_{q}', f'h{q}', m('Bein'), m('Lauf'), .0300, .0165), kapsel(f'Lauf_{q}', f'h{q}', m('Lauf'), m('Fuss'), .0165, .0145)]
        for n in ('Zehen', 'Fuss'):
            x, y, z = M[n]; F += [ei(f'{n}_{q}', f'pf{n[0]}{q}', o(x, .0155, z-.006), (.0168, .0160, .0220))]+[kapsel(f'{n}_{q}', f'pf{n[0]}{q}', o(x+d*.7, .0135, z-.012), o(x+d, .0082, z-e), .0088, .0082) for d, e in ((-.0120, .0225), (-.0042, .0300), (.0042, .0300), (.0120, .0225))]
    r = (.026, .040, .053, .060, .056, .038, .016)
    F += [kapsel(f'Schwanz{i}', 'schwanz', SCHWANZ[i], SCHWANZ[i+1], r[i], r[i+1]) for i in range(6)]
    # Brustlatz: weiche, dicke Buesche statt Kugelbauch
    F += [kapsel('Hals', 'latz', (x, .345, -.205), (x*1.5, y, z), .026, .005) for x, y, z in ((-.022, .262, -.206), (.022, .262, -.206), (0, .238, -.198))]
    return F
class Fuchs(Tier):
    name = 'fuchs'; kopfmass = 1.13; zellen = .0036; ohren = OHR; schwanz = SCHWANZ; knochen = vierbeiner(M, OHR, SCHWANZ); formen = formen(); gruppen = dict(rumpf=(52, 0), latz=(110, .030), kopf=(90, .030), backe=(90, .030), nase=(200, .004), ohrL=(200, .016), ohrR=(200, .016), vL=(150, .034), vR=(150, .034), hL=(140, .034), hR=(140, .034), pfZL=(420, .014), pfZR=(420, .014), pfFL=(420, .014), pfFR=(420, .014), schwanz=(60, .030))
    augen = dict(x=.026, y=.4615, z=-.300, gier=.60, kipp=.16, schraeg=.10, r=.0182, tief=.50, oben=.80, unten=-.72); schulter_h = .38; haarfarbe = '3A2A24'
    schnurr = [((.012, .430+.004*i, -.378), (.86, .10*i-.05, .30), .058-.006*abs(i)) for i in (-1, 0, 1)]
    def malen(s, P, N, w):
        f = Farbe(s, P, N, w, 'D8752E'); mix, x, y, z, ax, wob, wf, kopf, rumpf, sw = f.mix, f.x, f.y, f.z, f.ax, f.wob, f.wf, f.kopf, f.rumpf, f.sw
        mix('E99A55', rumpf*st(.265-y+.012*wob, -.03, .05)*.75); mix('B4531F', (rumpf+sw*.7)*st(N[:, 1]+.10*wob, .45, 1.)*.62); mix('F0A862', kopf*st(ax, .040, .07)*.35); mix('B9561F', kopf*st(y+.004*wob, .478, .515)*st(.03-ax, 0, .022)*.55)
        latz = st(.044-ax*(1+.2*wob)+.004*wf, 0, .016)*st(-z+.006*wob, .155, .185)*st(.402-y, 0, .03)*(1-kopf); bauch = rumpf*st(-N[:, 1]+.12*wob, .55, .86)*st(.27-y, 0, .02)
        wange = kopf*st(.447-.30*np.maximum(0, ax-.035)+.0018*wf-y, 0, .010)*st(ax*.9-z*.25-.062+.10*(.447-y), 0, .012); schnauze = kopf*st(.4335-y+.002*wf, 0, .007); braue = kopf*st(.0125-np.hypot((ax-.024)*.75, (y-.4895)*1.25), 0, .011)*st(-z, .285, .305)*.22
        mix('F8F0E2', np.clip(np.maximum.reduce([latz, bauch, wange, schnauze, braue]), 0, 1)); mix('7A3A1C', kopf*st(.0060-np.abs((ax-.019)-(-.352-z)*-.22), 0, .005)*st(y, .430, .437)*st(-z, .325, .345)*st(-z, .392, .380)*.38)
        spitze = sw*st(z+.012*wob+.006*wf, .505, .530); mix('8E431E', sw*st(z+.012*wob, .455, .505)*(1-spitze)*.55); mix('F8F0E2', spitze)
        strumpf = np.maximum(f.vb*st(.168-y+.014*wf+.006*wob, 0, .030), f.hb*st(.150-y+.014*wf+.35*np.maximum(0, z-.17), 0, .030)*st(z+.02*wob, .135, .165)); strumpf = np.maximum(strumpf, f.hb*st(.080-y+.010*wf, 0, .02)); mix('33251F', strumpf*.96)
        f.ohren('F3DCC0', 'B98672', '33251F', .86); f.nase((0, .4385, -.4015), (.0104, .0080, .0088)); f.mund(.4245, -.340, -.4015, unter=.4315); return f.fertig()
    def laenge(s, P, w): return 1-.55*s.an(w, 'Kopf', 'Kiefer', 'Nase', 'Mittelhand', 'Zehen', 'Lauf', 'Fuss', 'Unterarm')+.35*s.an(w, *[f'Schwanz{i}' for i in range(6)])
    def auge_malen(s, q, p): return auge_standard(s, q, p, 'A8621F', pupille=.66)
def ruhe(t, tief=0.):
    w = {'hy': -.004+.0012*sin(2*t), 'hx': .003*sin(t), 'Huefte.z': .012*sin(t), 'Brust.x': .008*sin(2*t, .1), 'Hals.x': -.008*sin(2*t, .1)}; schwanz(w, [.42, .22, .06, -.12, -.24, -.24], a=.07, t=t); return w
def stehen(t):
    w = ruhe(t); k = rund(t, (0, 0), (.14, 0), (.24, .42), (.40, .38), (.52, -.30), (.66, -.34), (.80, 0), (.99, 0)); n = rund(t, (0, 0), (.24, .06), (.52, -.03), (.80, 0), (.99, 0)); w.update({'Hals.y': .35*k, 'Hals2.y': .25*k, 'Kopf.y': .55*k, 'Kopf.x': n, 'Kopf.z': .10*rund(t, (0, 0), (.45, 0), (.55, 1), (.64, 1), (.76, 0), (.99, 0))})
    for q, v, z in (('L', -1, (.18, .21, .58)), ('R', 1, (.44, .60, .84))): w[f'Ohr_{q}.y'] = v*sum(.38*puls(t, m, .013) for m in z)+.18*k; w[f'Ohr_{q}.x'] = .12*puls(t, z[0], .02)
    w['lid'] = min(1, sum(puls(t, m, .009) for m in (.10, .47, .505, .86))); return w
def schnuppern(t):
    n = sin(2*t); w = {'hy': -.012, 'hz': .012, 'Huefte.x': -.10, 'Ruecken1.x': -.05, 'Ruecken2.x': -.06, 'Brust.x': -.24, 'Hals.x': -.66+.03*sin(t, .2), 'Hals2.x': -.46+.03*sin(2*t), 'Kopf.x': .42-.04*sin(2*t, .1), 'Hals.y': .22*sin(t), 'Kopf.y': .20*sin(t, -.06), 'Nase.x': .10*sin(8*t), 'Schulter_L.x': -.06, 'Schulter_R.x': -.06, 'vL.z': -.035, 'vR.z': .018, 'hR.z': .02}
    schwanz(w, [.02, .02, .06, .10, .10, .08], a=.10, t=t)
    for q, v in (('L', -1), ('R', 1)): w[f'Ohr_{q}.y'] = v*(.12+.28*puls(t, .3 if v > 0 else .7, .03)); w[f'Ohr_{q}.x'] = .22
    w['lid'] = min(1, .22+puls(t, .55, .014)); return w
def aufmerken(t):
    e = lauf(t, (0, 0), (.10, -.10), (.42, 1.06), (.60, 1), (1, 1)); a = max(0, e); p = lauf(t, (0, 0), (.34, 0), (.66, 1), (1, 1)); w = ruhe(0); at = .3*lauf(t, (0, 0), (.6, 0), (.8, 1), (1, 0))
    for k, v in {'hy': .006, 'hz': -.006, 'Huefte.x': .05, 'Brust.x': .06, 'Hals.x': .20, 'Hals2.x': .12, 'Kopf.x': -.30, 'Hals.z': 0}.items(): w[k] = w.get(k, 0)+v*e
    w['Kopf.y'] = .10*e; w['Brust.x'] += .02*at; schwanz(w, [-.12*e, -.05*e, .02*e, .04*e, .04*e, .02*e])
    for q, v in (('L', -1), ('R', 1)): w[f'Ohr_{q}.y'] = -v*.30*a; w[f'Ohr_{q}.x'] = -.10*a
    w.update({'vR.y': .062*p, 'vR.z': -.012*p, 'vR.b': 1.05*p, 'vR.f': -1.15*p, 'hx': -.008*p+.0, 'lid': min(1, puls(t, .12, .035))-.12*a}); return w
S_TRAB, S_RENN = .44, 1.30                                  # Meter je Durchlauf
def traben(t):
    s2, c2 = sin(2*t, .02), sin(2*t, .27); w = {'hy': -.022-.009*c2, 'Huefte.y': .05*sin(t, .23), 'Huefte.z': .03*sin(t), 'Ruecken2.y': -.05*sin(t, .23), 'Brust.y': -.04*sin(t, .23), 'Brust.z': -.03*sin(t), 'Hals.x': -.10+.03*s2, 'Hals2.x': -.10, 'Kopf.x': .17-.03*s2, 'Kopf.y': .03*sin(t, .23), 'Ohr_L.x': .12+.05*s2, 'Ohr_R.x': .12+.05*s2, 'Ohr_L.y': -.10, 'Ohr_R.y': .10}
    schwanz(w, [.10, .02, -.04, -.08, -.08, -.06], a=.09, t=t, vers=.09); [w.__setitem__(f'Schwanz{i}.x', w[f'Schwanz{i}.x']+.05*sin(2*t, -.10*i)) for i in range(6)]
    return beine(w, t, (0, .5, .5, 0), S_TRAB, (.42, .42), (.052, .046), zc=(-.004, -.012))
def rennen(t):
    sp = rund(t, (.02, .75), (.16, -.2), (.33, -1), (.50, -.45), (.66, .4), (.86, 1)); y = rund(t, (.02, .15), (.13, -.45), (.33, 1.), (.50, -.8), (.64, -.2), (.84, .9)); p = rund(t, (.05, .3), (.20, 1), (.36, .25), (.54, -1), (.72, -.5), (.90, .2))
    w = {'hy': -.028+.020*y-.012*max(0, sp), 'hz': -.018*sp, 'Huefte.x': .26*sp+.10*p, 'Ruecken1.x': -.26*sp, 'Ruecken2.x': -.22*sp, 'Brust.x': -.08*sp, 'Hals.x': -.30+.10*sp-.07*p, 'Hals2.x': -.20+.06*sp-.02*p, 'Kopf.x': .42+.10*sp-.03*p, 'Ohr_L.x': .62, 'Ohr_R.x': .62, 'Ohr_L.y': .25, 'Ohr_R.y': -.25, 'Ohrspitze_L.x': .10+.08*p, 'Ohrspitze_R.x': .10+.08*p, 'lid': .10}
    schwanz(w, [.10+.20*sp, -.02, -.06, -.08, -.08, -.06], a=.05, t=t); [w.__setitem__(f'Schwanz{i}.x', w[f'Schwanz{i}.x']+.09*sin(t, -.13*i-.15)) for i in range(6)]
    return beine(w, t, (.44, .54, .02, .10), S_RENN, (.21, .21), (.095, .080), zc=(-.012, -.045), b=(1.9, .5), f=(1.3, 1.1), schulter=.34)
Fuchs.clips = {'Stehen': (stehen, 6., 120, True), 'Schnuppern': (schnuppern, 4., 96, True), 'Aufmerken': (aufmerken, 1.2, 48, False), 'Traben': (traben, .38, 24, True, S_TRAB), 'Rennen': (rennen, .36, 72, True, S_RENN)}
Fuchs.tempo = dict(walk=round(S_TRAB/.38, 2), flee=round(S_RENN/.36, 2))
TIER = Fuchs().fertig()
if __name__ == '__main__': start(TIER)
