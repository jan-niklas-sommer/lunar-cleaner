"""Dorfhund, mittelgross. blender -b --factory-startup -P hund.py -- alles"""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from tierkit import *
OHR = {q: Ohr((v*.062, .655, -.296), (v*.118, .548, -.314), (v*1., .30, -.35), (.024, .035, .040, .038, .030, .014), .0074, -.012, -.020) for v, q in ((-1, 'L'), (1, 'R'))}
SCHWANZ = [(0, .468, .262), (0, .492, .312), (0, .532, .352), (0, .584, .372), (0, .636, .366), (0, .680, .338), (0, .706, .300)]
M = dict(Huefte=(0, .440, .190), Ruecken1=(0, .452, .095), Ruecken2=(0, .450, -.010), Brust=(0, .445, -.115), Hals=(0, .470, -.190), Hals2=(0, .525, -.238), Kopf=(0, .575, -.272), Kiefer=(0, .572, -.330), Nase=(0, .584, -.410),
         Schulter=(.050, .480, -.140), Oberarm=(.060, .378, -.188), Unterarm=(.066, .278, -.128), Mittelhand=(.064, .118, -.146), Zehen=(.064, .030, -.154), Schenkel=(.058, .425, .198), Bein=(.074, .288, .130), Lauf=(.070, .152, .240), Fuss=(.068, .030, .212))
def formen():
    F = [ei('Huefte', 'rumpf', (0, .425, .190), (.086, .090, .096)), ei('Ruecken1', 'rumpf', (0, .428, .090), (.080, .084, .108)), ei('Ruecken2', 'rumpf', (0, .415, -.015), (.088, .098, .112)), ei('Brust', 'rumpf', (0, .405, -.122), (.090, .112, .108)),
         kapsel('Hals', 'rumpf', (0, .440, -.170), (0, .520, -.232), .090, .078), kapsel('Hals2', 'rumpf', (0, .520, -.232), (0, .585, -.280), .078, .066),
         ei('Kopf', 'kopf', (0, .614, -.312), (.078, .068, .074)), ei('Kopf', 'kopf', (0, .588, -.345), (.054, .046, .050)), kapsel('Kopf', 'kopf', (0, .586, -.370), (0, .578, -.424), .037, .0300), kapsel('Kiefer', 'kopf', (0, .561, -.345), (0, .5565, -.412), .029, .0200), ei('Nase', 'nase', (0, .5985, -.4490), (.0170, .0128, .0115))]
    for v, q in ((-1, 'L'), (1, 'R')):
        m = lambda n: (v*M[n][0], *M[n][1:]); o = lambda x, y, z: (v*x, y, z)
        F += [ei('Kopf', 'kopf', o(.040, .582, -.318), (.042, .040, .046)), ei('Nase', 'kopf', o(.0145, .570, -.4290), (.0200, .0170, .0190)), OHR[q].form(f'Ohr_{q}', f'ohr{q}')]
        F += [kapsel(f'Schulter_{q}', f'v{q}', o(.050, .460, -.135), m('Oberarm'), .056, .052), kapsel(f'Oberarm_{q}', f'v{q}', m('Oberarm'), m('Unterarm'), .052, .037), kapsel(f'Unterarm_{q}', f'v{q}', m('Unterarm'), m('Mittelhand'), .0360, .0250), kapsel(f'Mittelhand_{q}', f'v{q}', m('Mittelhand'), m('Zehen'), .0250, .0235)]
        F += [ei(f'Schenkel_{q}', f'h{q}', o(.056, .365, .178), (.046, .096, .076), kipp=-.45), kapsel(f'Schenkel_{q}', f'h{q}', o(.056, .400, .190), m('Bein'), .060, .041), kapsel(f'Bein_{q}', f'h{q}', m('Bein'), m('Lauf'), .0410, .0240), kapsel(f'Lauf_{q}', f'h{q}', m('Lauf'), m('Fuss'), .0235, .0220)]
        for n in ('Zehen', 'Fuss'):
            x, y, z = M[n]; F += [ei(f'{n}_{q}', f'pf{n[0]}{q}', o(x, .0235, z-.010), (.0270, .0235, .0330))]+[kapsel(f'{n}_{q}', f'pf{n[0]}{q}', o(x+d*.7, .0205, z-.020), o(x+d, .0125, z-e), .0130, .0120) for d, e in ((-.0190, .034), (-.0066, .045), (.0066, .045), (.0190, .034))]
    r = (.030, .040, .050, .054, .048, .036, .018); F += [kapsel(f'Schwanz{i}', 'schwanz', SCHWANZ[i], SCHWANZ[i+1], r[i], r[i+1]) for i in range(6)]
    F += [kapsel('Brust' if y < .33 else 'Hals', 'latz', (x, .455, -.215), (x*1.5, y, z), .042, .008) for x, y, z in ((-.034, .345, -.222), (.034, .345, -.222), (0, .310, -.215))]
    return F
class Hund(Tier):
    name = 'hund'; ordner = 'pets'; kopfmass = 1.10; zellen = .0044; glatt_w = .012; ohren = OHR; schwanz = SCHWANZ; knochen = vierbeiner(M, OHR, SCHWANZ); formen = formen(); strichmass = (.0036, .038, .015, .070); fellkraft = 1.1; schulter_h = .50; haarfarbe = '4A372C'; dreiecke = (36000, 14500, 6200)
    gruppen = dict(rumpf=(42, 0), latz=(90, .045), kopf=(85, .036), nase=(200, .005), ohrL=(170, .012), ohrR=(170, .012), vL=(110, .045), vR=(110, .045), hL=(105, .045), hR=(105, .045), pfZL=(300, .018), pfZR=(300, .018), pfFL=(300, .018), pfFR=(300, .018), schwanz=(55, .035))
    augen = dict(x=.034, y=.6200, z=-.352, gier=.42, kipp=.06, schraeg=-.10, r=.0178, tief=.46, oben=.82, unten=-.74, rand='1E1512'); schnurr = [((.024, .571+.005*i, -.436), (.88, .12*i-.10, .22), .036) for i in (-1, 0, 1)]
    def malen(s, P, N, w):
        f = Farbe(s, P, N, w, '9A6238'); mix, x, y, z, ax, wob, wf, kopf, rumpf, sw = f.mix, f.x, f.y, f.z, f.ax, f.wob, f.wf, f.kopf, f.rumpf, f.sw
        mix('B97F4C', rumpf*st(.40-y+.02*wob, -.05, .07)*.65); mix('5F3A25', (rumpf+sw*.6)*st(N[:, 1]+.25*wob+1.4*(y-.47), .30, 1.)*.72); mix('6B4229', kopf*st(y+.006*wob, .615, .665)*.55)
        latz = st(.060-ax*(1+.2*wob)+.006*wf, 0, .022)*st(-z+.010*wob, .135, .185)*st(.565-y, 0, .04)*(1-kopf); bauch = rumpf*st(-N[:, 1]+.12*wob, .55, .88)*st(.36-y, 0, .03); kragen = f.hals*st(.030-np.abs(y-.52+.55*(z+.235))+.010*wob, 0, .020)*0
        blesse = kopf*st(.0105+.060*np.maximum(0, .600-y)+.12*np.maximum(0, -z-.365)+.0022*wf+.0025*wob-ax, 0, .011)*st(-z+.002*wob, .318, .345); maul = kopf*st(.6000-y+.0025*wf+.003*wob, 0, .010)*st(-z+.004*wob, .345, .378); kinn = kopf*st(.566-y+.0025*wf, 0, .010)
        mix('F6ECDA', np.clip(np.maximum.reduce([latz, bauch, blesse, maul, kinn]), 0, 1)); fleck = kopf*st(.0085-np.hypot((ax-.031)*.8, (y-.6525)*1.15), 0, .007)*st(-z, .33, .345); mix('C98F58', fleck*.85)
        pf = np.maximum(f.vb*st(.125-y+.014*wf+.012*wob, 0, .025), f.hb*st(.095-y+.014*wf+.012*wob, 0, .025)); mix('F6ECDA', pf); sp = sw*st(y-.55*(z-.34)+.02*wob+.010*wf, .655, .690); mix('F6ECDA', sp)
        for q in 'LR': u, v, W, e, h = OHR[q].lokal(f.H); m = st(w[:, [s.IX[f'Ohr_{q}'], s.IX[f'Ohrspitze_{q}']]].sum(1), .2, .7); mix('5A3622', m*(.55+.40*st(v, .1, .8))); mix('C98E74', m*st(-h*(1 if q == 'x' else 1), .001, .004)*st(.75-np.abs(e), 0, .3)*st(v, .1, .3)*st(.95-v, 0, .15)*.75)
        f.nase((0, .5985, -.4490), (.0170, .0128, .0115), '211716'); f.mund(.5640, -.375, -.4490, bogen=.004, unter=.5880, dicke=.0018); f.rauh = f.rauh*1.; return f.fertig()
    def laenge(s, P, w): return 1-.55*s.an(w, 'Kopf', 'Kiefer', 'Nase', 'Mittelhand', 'Zehen', 'Lauf', 'Fuss')+.35*s.an(w, *[f'Schwanz{i}' for i in range(6)], 'Hals')
    def auge_malen(s, q, p): return auge_standard(s, q, p, '7A4522', pupille=.70)
def wedel(w, t, a, f, x=(.05, .02, 0, 0, 0, 0)): schwanz(w, x, a=a, f=f, t=t, vers=.07)
def stehen(t):
    w = {'hy': -.008+.002*sin(2*t), 'hx': .004*sin(t), 'Huefte.z': .012*sin(t), 'Huefte.y': .02*sin(9*t), 'Brust.x': .010*sin(3*t), 'Hals.x': -.010*sin(3*t), 'hL.z': .020, 'hR.z': -.016}; wedel(w, t, .20, 9); k = rund(t, (0, 0), (.22, 0), (.34, .45), (.52, .4), (.64, -.3), (.80, -.3), (.92, 0))
    dazu(w, Hals__y=.3*k, Hals2__y=.2*k, Kopf__y=.5*k, Kopf__z=.20*rund(t, (0, 0), (.36, 0), (.42, 1), (.50, 1), (.58, 0), (.95, 0)), Kopf__x=.03*sin(2*t)-.03*0, Ohr_L__z=.05*sin(3*t), Ohr_R__z=-.05*sin(3*t)); hecheln(w, t, 14, .5); w['lid'] = min(1, sum(puls(t, m, .009) for m in (.12, .58, .90))); return w
def hecheln(w, t, f, a): w['Kiefer.x'] = w.get('Kiefer.x', 0)-a*(.13+.05*sin(f*t))
def lager(kopf=0.):
    """Bauchlage; kopf 0 = Kinn auf den Pfoten, 1 = erhoben"""
    w = {'hy': -.283, 'hz': .02, 'Huefte.x': -.02, 'Huefte.z': .0, 'Ruecken1.x': .02, 'Ruecken2.x': .02, 'Brust.x': -.01, 'Schulter_L.x': .10, 'Schulter_R.x': .10, 'Hals.x': -1.04+1.12*kopf, 'Hals2.x': -.60+.62*kopf, 'Kopf.x': 1.53-1.63*kopf, 'Ohr_L.z': .10*(1-kopf), 'Ohr_R.z': -.10*(1-kopf)}
    for q, d in (('L', 0), ('R', .035)): w.update({f'v{q}.x': .012, f'v{q}.y': .012, f'v{q}.z': -.205+d, f'v{q}.l': 1.42, f'v{q}.m': 1., f'v{q}.f': .0, f'v{q}.s': -.05, f'v{q}.k': .25, f'h{q}.x': .052, f'h{q}.y': .0, f'h{q}.z': -.100+d*.6, f'h{q}.l': 1.36, f'h{q}.m': 1., f'h{q}.s': .22, f'h{q}.k': .45})
    x = [1.02, .42, .40, .34, .22, .10]
    for i in range(6): w[f'Schwanz{i}.x'] = x[i]; w[f'Schwanz{i}.y'] = .22 if i else .1
    return w
def atmen(w, t, f, a=1.): b = a*(.5-.5*math.cos(TAU*f*t)); return dazu(w, hy=.0016*b, Ruecken1__x=.012*b, Ruecken2__x=-.006*b, Brust__x=-.006*b, Hals__x=.004*b)
def klopfen(w, t, zeiten, b=.016, a=.42):
    k = sum(puls(t, m, b) for m in zeiten)
    for i in range(6): dazu(w, **{f'Schwanz{i}__y': -a*k*(.3+.14*i), f'Schwanz{i}__x': -.05*k*(i == 0)})
def liegen(t):
    w = atmen(lager(), t, 3); klopfen(w, t, (.30, .35, .40, .45)); dazu(w, Kopf__y=.05*rund(t, (0, 0), (.25, 0), (.35, 1), (.55, 1), (.65, 0), (.95, 0)), Ohr_L__z=.25*puls(t, .74, .012), Ohr_R__z=-.18*puls(t, .77, .012)); w['lid'] = float(np.clip(.42-.42*rund(t, (0, 0), (.26, 0), (.31, 1), (.50, .9), (.58, 0), (.95, 0))+puls(t, .16, .016)+puls(t, .44, .010)+rund(t, (0, 0), (.62, 0), (.72, .58), (.90, .58), (.98, 0)), 0, 1)); w['Nase.x'] = .05*puls(t, .36, .02)*sin(40*t); return w
def kopfheben(t):
    e = lauf(t, (0, 0), (.04, -.02), (.20, 1.04), (.27, 1), (.80, 1), (.97, 0), (1, 0)); k = lauf(t, (0, 0), (.24, 0), (.36, 1), (.48, .95), (.60, -.85), (.72, -.8), (.82, 0), (1, 0)); w = atmen(lager(e), t, 2); klopfen(w, t, (.44, .49, .54), .014)
    dazu(w, Hals__y=.25*k, Hals2__y=.25*k, Kopf__y=.55*k, Kopf__z=.16*lauf(t, (0, 0), (.36, 0), (.42, 1), (.49, 1), (.54, 0), (1, 0)), Ohr_L__z=.10*e+.2*puls(t, .32, .015), Ohr_R__z=-.10*e-.2*puls(t, .64, .015)); w['lid'] = float(np.clip(.42*(1-st(t, .02, .14)*(1-st(t, .88, .99)))+puls(t, .30, .010)+puls(t, .56, .010)+puls(t, .78, .010), 0, 1)); return w
def sitz(): 
    w = {'hy': -.262, 'hz': .015, 'Huefte.x': .74, 'Ruecken1.x': .06, 'Ruecken2.x': -.02, 'Brust.x': -.12, 'Hals.x': -.16, 'Hals2.x': -.10, 'Kopf.x': -.36, 'Schwanz0.x': .10, 'Schwanz1.x': .42, 'Schwanz2.x': .40, 'Schwanz3.x': .34, 'Schwanz4.x': .22, 'Schwanz5.x': .10, 'Schwanz0.y': .1, **{f'Schwanz{i}.y': .22 for i in range(1, 6)}}
    for q in 'LR': w.update({f'v{q}.z': .040, f'h{q}.x': .042, f'h{q}.y': 0., f'h{q}.z': -.085, f'h{q}.l': 1.36, f'h{q}.m': 1., f'h{q}.s': .22, f'h{q}.k': .4})
    return w
def wechsel(t):
    """0 = Liegen, 1 = Stehen; vorn zuerst hoch, dann hinten"""
    a, b = st(t, .06, .50), st(t, .46, .90); L = lager(0.); H = lager(1.); w = mischen(L, H, st(t, .0, .20)); w = mischen(w, sitz(), a); w = mischen(w, stehen(0.), b)
    for q, m in (('L', .24), ('R', .38)): v = max(0, 1-abs(t-m)/.13); w[f'v{q}.y'] = w.get(f'v{q}.y', 0)+.045*v*v*(3-2*v); w[f'v{q}.z'] = L[f'v{q}.z']*(1-st(t, m-.13, m+.13))+(.040*(1-b)+0*b)*st(t, m-.13, m+.13)
    for q, m in (('L', .62), ('R', .74)): v = max(0, 1-abs(t-m)/.12); w[f'h{q}.y'] = w.get(f'h{q}.y', 0)+.040*v*v*(3-2*v); g = st(t, m-.12, m+.12); w[f'h{q}.z'] = (L[f'h{q}.z']*(1-a)+-.085*a)*(1-g)+stehen(0.)[f'h{q}.z']*g; w[f'h{q}.x'] = .046*(1-g)
    for q in 'LR': u = math.sin(math.pi*st(t, .05, .5)); dazu(w, **{f'v{q}__s': -.2*u, f'v{q}__k': .6*u, f'v{q}__x': .03*u})      # Ellbogen am Brustkorb vorbei
    dazu(w, hz=-.030*math.sin(math.pi*b)); return w
def aufstehen(t): w = wechsel(t); w['lid'] = .42*(1-st(t, 0, .2))+puls(t, .55, .03)*.9; return w
def hinlegen(t): w = wechsel(1-t); w['lid'] = .42*st(t, .8, 1)+puls(t, .45, .03)*.9; return w
_kopf = {}
def schlafkopf(w, P0):
    """Hals- und Kopfneigung, bis Kopf und Nase so tief liegen wie in der Bauchlage"""
    if not _kopf:
        I = TIER.IX; h = lambda x, y: (lambda P: A([P[I['Kopf']][1]-P0[I['Kopf']][1], P[I['Nase']][1]-P0[I['Nase']][1]]))(TIER.lage(*TIER.pose(dazu(dict(w), Hals__x=.5*x, Hals2__x=.5*x, Kopf__x=y)))[1]); v = np.zeros(2)
        for _ in range(12): f = h(*v); J = np.stack([(h(*(v+d))-f)/.02 for d in np.eye(2)*.02], 1); v = v-np.clip(np.linalg.lstsq(J, f, rcond=.02)[0], -.25, .25)
        _kopf.update(Hals__x=float(.5*v[0]), Hals2__x=float(.5*v[0]), Kopf__x=float(v[1])); print('Schlafkopf', np.round(v, 3), 'Rest mm', np.round(h(*v)*1e3, 1))
    return _kopf
def schlafen(t):
    """halb eingerollt: aus der geprueften Bauchlage, Rumpf im Bogen nach links, Kinn auf den Pfoten, Rute herumgelegt"""
    a = .5-.5*math.cos(TAU*2*t); I = TIER.IX; L = lager(0.); lage = lambda w: [A(x) for x in TIER.lage(*TIER.pose(w))]
    w = dict(L); w.update({'Huefte.y': -.42, 'Ruecken1.y': .34, 'Ruecken2.y': .36, 'Brust.y': .32, 'Hals.y': .30, 'Hals2.y': .24, 'Kopf.y': .10, 'lid': 1.}); (R0, P0), (R1, P1) = lage(L), lage(w)
    for n, k in (('Brust', 'v'), ('Huefte', 'h')):                               # Pfoten behalten ihre Lage zum Rumpf aus der Bauchlage
        g = [math.atan2(-(R[I[n]]@A([0, 0, -1.]))[0], -(R[I[n]]@A([0, 0, -1.]))[2]) for R in (R0, R1)]; D = Ry(g[1]-g[0])
        for q in 'LR': z = P0[I[f'{"Zehen" if k == "v" else "Fuss"}_{q}']]; o = P1[I[n]]*A([1, 0, 1])+D@((z-P0[I[n]])*A([1, 0, 1])); w[f'{k}{q}.ort'] = (o[0], z[1], o[2]); w[f'{k}{q}.gy'] = g[1]-g[0]
    dazu(w, **schlafkopf(w, P0)); dazu(w, hy=.0022*a, Ruecken1__x=.014*a, Ruecken2__x=-.007*a, Brust__x=-.007*a); k = puls(t, .62, .03)
    for i, y in enumerate((-.25, -.42, -.46, -.44, -.40, -.32)): w[f'Schwanz{i}.y'] = y+.05*k*i/5
    w['Ohr_L.z'] = w.get('Ohr_L.z', 0)+.12*puls(t, .30, .015); return w
Hund.clips = {'Liegen': (liegen, 8., 192, True), 'LiegenKopfHeben': (kopfheben, 6., 144, True), 'Aufstehen': (aufstehen, 1.7, 68, False), 'Hinlegen': (hinlegen, 2.0, 72, False), 'Stehen': (stehen, 6., 240, True), 'Schlafen': (schlafen, 6., 96, True)}
TIER = Hund().fertig()
if __name__ == '__main__': start(TIER)
