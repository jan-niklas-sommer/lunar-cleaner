"""Handlungen der Bewohner. Jede Funktion liefert die Haltung zur Phase t (0..1). Masse der Gegenstaende stehen in ORTE."""
from haltung import *
# Zielpunkte in Figurkoordinaten, fuer alle Figuren gleich
AXT = dict(r=.0165, links=-.155, ende=-.235, kopf=.500, schneide=.118, oben=.050, bogen=.010)
KLOTZ = A([0., .500, -.860]); BANK = .465; BOOT = .333-.060; TOPF = A([0, .913, -.590]); TOPFR = .130; RAND = 1.113; THEKE = (.915, -.270)
LOEFFEL = dict(r=.0085, spitze=-.262); RUTE = dict(r=.0135, links=-.140, laenge=2.05, neig=44.); SCHEIT = dict(r=.058, l=.30, boden=A([.30, .152, -.42]))
rot = lambda ax, a: drehung(ax, a)
def blinzeln(t, *z): return min(1, sum(max(0, 1-abs((t-m+.5) % 1-.5)/b) for m, b in z)*1.6)
def basis(h, t, atem=2, last=0., tief=.004, breit=1.05, vz=(-.012, .016)):
    """Stand mit Atmung und Gewicht auf einem Bein"""
    h.t = A([.030*last, -tief-.004*abs(last)+.0018*sin(atem*t), .004*sin(t)]); h.d('Huefte', z=-.040*last, y=.03*last); h.rumpf(x=.02+.010*sin(atem*t, .05), z=.050*last, y=-.03*last); h.stand(breit=breit, vz=vz); h.kopf(z=-.015*last); h.lach = .25
def schwenk(h, t, l=.0): return
def stehen(h, t):
    l = .75+.25*sin(t); basis(h, t, 2, l*.8); h.kopf(y=.10*sin(t, .2), x=.02*sin(2*t, .1)); h.haengen('R', .16, .06+.015*sin(2*t, .1), .34); h.haengen('L', .15, .03+.015*sin(2*t, .2), .28); h.lid = blinzeln(t, (.18, .018), (.63, .018), (.67, .018))
def umschauen(h, t):
    w = weg(t, [(0, 0), (.10, 0), (.24, .62), (.40, .56), (.58, -.55), (.76, -.62), (.92, 0), (1, 0)]); basis(h, t, 2, .6-.9*float(w)); w = float(w); h.d('Huefte', y=.07*w); h.stand(breit=1.05, vz=(-.012, .016)); h.rumpf(y=.26*w, z=-.02*w); h.kopf(y=.62*w, x=-.04*abs(w)+.03*sin(2*t)); s = huegel(t, .55, .64, .74, .84)
    h.haengen('L', .15, .05, .30); h.haengen('R', .16, .06, .34); R, P = h.kette('Kopf'); H = P+R@((h.s.kc+h.s.m['ks']*A([.122, .054, -.170]))-h.s.ruhe[h.s.ix['Kopf']])
    if s > 0:                                               # Hand als Sonnenschild
        h0 = Haltung(h.s); h0.R = list(h.R); h0.t = h.t; a = h.kette('Hand_R')[1]; o = R@quer((-.92, .10, .30), (-.55, .55, -.55)); z = R@norm(A([-.93, .10, -.34])); ho = R@norm(A([.12, .80, .30])); zz = -z; yy = R@A([0, 0, 1.]); yy = norm(yy-zz*(yy@zz)); Rz = np.stack([np.cross(yy, zz), yy, zz], 1); ge = h.kette('Hand_R')[0]@h.s.handR[1]; ziel = weg(s, [(0, a), (.5, (a+H)/2+R@A([.13, .0, -.16]), 1), (1, H)]); h.arm('R', ziel, (Rz, sm(s), -60), .8); h.finger('R', fmix(LOCKER, FLACH, s))
    h.braue = .5*abs(w); h.lid = max(.0, blinzeln(t, (.13, .016), (.48, .018), (.88, .016)))
def mund_reden(t, n, p=0.): a = abs(sin(n*t, p)); return float(np.clip(.15+.75*a*(.55+.45*sin(3*t, .2))*(.75+.25*sin((n+4)*t, .1)), 0, 1))
def geste(h, n, s, vor=-.30, hoch=.30, seit=.10, auf=.4, o=0.):
    """Unterarm hebt sich zur offenen Handgeste; s 0..1"""
    q = 1 if n == 'R' else -1; m = h.s.m; R, P = h.kette(f'Hand_{n}'); Rb, Pb = h.kette('Brust'); S = Pb+Rb@(h.s.__dict__[f'arm{n}'][0]-h.s.ruhe[h.s.ix['Brust']]); z = S+Rb@A([q*seit, -m['ao']-.02+hoch*.55, vor]); f = Rb@norm(A([-q*.25+q*o, .35, -1])); ha = Rb@norm(A([-q*.25, math.sin(auf), -.2])); zz = -f; pa = norm(ha-zz*(ha@zz)); xx = -q*pa; Rz = np.stack([xx, np.cross(zz, xx), zz], 1); ge = R@h.s.__dict__[f'hand{n}'][1]; e = sm(s); h.arm(n, P*(1-e)+z*e, (Rz, e), A(getattr(h, 'schosspol', {}).get(n, (q*.45, -.6, .55)))*(1-e)+A([q*.45, -.6, .55])*e); h.finger(n, fmix(h.fing[n], dict(Daumen=(-.10, .10, .05), Zeige=(.12, .16), Mittel=(.20, .24), Ring=(.26, .30), Klein=(.24, .28)), e))
def gesten(h, t, st_=1.):
    a = huegel(t, .04, .15, .40, .52); geste(h, 'R', a, -.27+.02*sin(6*t), .26+.05*sin(5*t, .1), .07+.05*sin(3*t, .3), .9, .10*sin(4*t)) if a > 0 else None; b = huegel(t, .50, .62, .84, .96); geste(h, 'L', b, -.26, .22+.05*sin(5*t, .4), .09+.03*sin(4*t), .8, .08*sin(3*t)) if b > 0 else None
def reden(h, t):
    basis(h, t, 2, .55*sin(t, .1)); h.kopf(y=.12*sin(t, .15), x=.05*sin(4*t)+.02, z=.05*sin(3*t, .2)); h.rumpf(y=.06*sin(t, .3)); h.haengen('R', .16, .08, .42); h.haengen('L', .15, .05, .36); gesten(h, t); h.kiefer = mund_reden(t, 14)*(1-.9*huegel(t, .43, .46, .50, .53)); h.lach = .45+.2*sin(2*t); h.braue = .35+.5*puls(t, .22, .07)+.4*puls(t, .70, .08); h.lid = blinzeln(t, (.11, .02), (.47, .02), (.86, .02))
def zuhoeren(h, t):
    l = float(weg(t, [(0, .8), (.30, .8), (.48, -.7), (.80, -.7), (1, .8)])); basis(h, t, 2, l); n = .13*(puls(t, .20, .022)+.8*puls(t, .265, .022)+puls(t, .70, .025)); h.kopf(x=.03+n, z=.11*float(weg(t, [(0, 0), (.32, 0), (.45, 1), (.62, 1), (.75, 0), (1, 0)])), y=.05*sin(t))
    # Haende locker vor dem Bauch uebereinander
    m = h.s.m; b = m.get('bauchz', .20); R, P = h.kette('Bauch'); y = m['hy']+.115-P[1]; c = P+A([0, y, -b-.055]); z = lambda q, d: -norm(A([-q*.92, .16, -.36+d]))
    for q, n, v, w in ((-1, 'L', 0, 0), (1, 'R', -.036, .014)):
        zz = z(q, .06); pa = A([0, 0, 1.]); pa = norm(pa-zz*(pa@zz)); xx = -q*pa; Rh = np.stack([xx, np.cross(zz, xx), zz], 1); h.arm(n, c+A([q*(.090*m['hs']+m.get('zuseit', 0.)), w-.01+m.get('zuhoch', 0.), v-m.get('zuvor', 0.)]), Rh, A(m.get('zupol', (.9, -.3, .1)))*A([q, 1, 1]), folg=.4); h.finger(n, AUFLAGE)
    h.lach = .40+.3*puls(t, .24, .10)+.3*puls(t, .72, .1); h.braue = .30+.5*puls(t, .70, .08); h.lid = blinzeln(t, (.10, .02), (.41, .02), (.58, .018), (.90, .02))
def lachen(h, t):
    s = huegel(t, .02, .18, .74, .98); w = sin(9*t)*s; basis(h, t, 1, .3); h.t[1] += .005*w; h.rumpf(x=-.10*s+.030*w); h.kopf(x=-.16*s+.05*w, z=.05*sin(2*t)*s); h.haengen('R', .16+.05*s, .06, .34); h.haengen('L', .15, .05, .30); m = h.s.m; R, P = h.kette('Bauch'); b = m.get('bauchz', .20); c = P+R@A([.05, .03, -b-.045]); zz = -norm(A([-.90, .05, -.30])); pa = A([0, 0, 1.]); pa = norm(pa-zz*(pa@zz)); xx = -pa; Rz = R@np.stack([xx, np.cross(zz, xx), zz], 1); Rg, Pg = h.kette('Hand_R'); ge = Rg@h.s.handR[1]; e = sm(s); ziel = c+R@A([.105*m['hs'], 0, 0]); h.arm('R', Pg*(1-e)+ziel*e+A([.05, 0, -.10])*math.sin(math.pi*e), (Rz, e), (.85, -.3, .35)); h.finger('R', fmix(LOCKER, AUFLAGE, e))
    h.stand(breit=1.05, vz=(-.012, .016)); h.kiefer = s*(.70+.25*sin(9*t, .1)); h.lach = .25+.75*s; h.lid = max(.78*s, 0); h.braue = .7*s
SCHRITT = {}
def gehen(h, t):
    m = h.s.m; D = .60; L = m.get('schritt', .60); halb = L*D/2; sw = sin(t, .0); h.t = A([.016*sin(t, -.06), -.0150-m.get('gehtief', 0.)-.0085*math.cos(2*TAU*(t-.05)), -.006]); h.d('Huefte', z=.030*sin(t, -.08), y=-.09*math.cos(TAU*t), x=.03); h.rumpf(x=.025, y=.17*math.cos(TAU*t), z=-.045*sin(t, -.08)); h.kopf(y=-.075*math.cos(TAU*t), x=-.03+.012*math.cos(2*TAU*t))
    for q, n, ph in ((-1, 'L', 0.), (1, 'R', .5)):
        u = (t+ph) % 1; Fu = h.s.__dict__[f'bein{n}'][2]; x = q*(abs(Fu[0])*.84); f = s = hb = 0
        if u < D: v = u/D; z = -halb+2*halb*v; f = .42*sm(max(0, (v-.70)/.30)); s = .26*(1-sm(min(1, v/.16)))
        else:
            v = (u-D)/(1-D); g0 = L*(1-D); z = (1+2*v)*(1-v)**2*halb+v*v*(3-2*v)*-halb+(v*(1-v)**2+v*v*(v-1))*g0*1.; hb = .062*max(0, math.sin(math.pi*v**.75))**1.5; f = .42*(1-sm(min(1, v/.55))); s = .26*sm(max(0, (v-.62)/.38)); f = 0 if f < 1e-3 else f; s = 0 if f > 0 else s
        h.fuss(n, x, Fu[2]+z-.015, .07, f, s, hb+m.get('hub', .0045)*sm(min(1, f/.42))); a = math.cos(TAU*(t+ph)); h.haengen(n, .25, .05-.27*a, .26-.10*a)
    h.lach = .3; h.lid = blinzeln(t, (.3, .05)) if False else 0
# ---------------------------------------------------------------- Sitzen
VORN = -.050                                                # sitzt vorn auf der Bank, damit die Knie tiefer kommen und die Fuesse den Boden erreichen
def sitzbasis(h, t, hoch, z=-.365, vz=(.0, .03), breit=.92, ruecken=.0, atem=2, lehne=0.):
    k = 'boot' if hoch < .4 else 'bank'; y = h.s.m.get(f'sitz_{k}', hoch+.10); m = h.s.m; h.t = A([0, y-m['hy']+.0009*sin(atem*t), m.get(f'sitzz_{k}', 0. if k == 'boot' else VORN)]); h.d('Huefte', x=-.16-lehne); h.rumpf(x=.12+lehne*.4+ruecken+.012*sin(atem*t, .05)); h.kopf(x=.04+lehne*.4); h.fest = True
    for (q, n), v in zip(SEITEN, vz):
        Hf, Kn, Fu, Ze = h.s.__dict__[f'bein{n}']; f = hb = 0.
        if k == 'boot': hb = .030                            # Boden des Bootes steigt zum Bug
        if k == 'bank':                                     # Bank ist fuer kurze Beine hoch: Fersen angehoben, notfalls baumeln die Fuesse
            soll = BANK+m.get('knier', .085)-.004-m.get('knieab', .035)-laenge(Fu-Kn)*.985; a = Fu[1]-Ze[1]; c = Fu[2]-Ze[2]; F = np.linspace(0, .80, 60); w = Ze[1]+np.sin(F)*c+np.cos(F)*a; i = int(np.argmin(np.abs(w-soll))); f = float(F[i]); hb = max(0., soll-float(w[i])); hb = hb if hb > .004 else 0.
            v += m.get('sitzz_bank', VORN); hb = max(hb, 0.)+m.get('sohl', .0045)
        h.fuss(n, Fu[0]*breit, z+v, .10, ferse=f, heb=hb, knie=(q*(.10 if k == 'bank' else -.18), .5, -1.))
    h.lach = .3
def schoss(h, n, vor=.0, innen=0., dreh=0.):
    """Hand liegt auf dem eigenen Oberschenkel"""
    s = h.s; m_ = s.m; q = 1 if n == 'R' else -1; a = h.kette(f'Schenkel_{n}')[1]; b = h.kette(f'Schienbein_{n}')[1]; d = norm(b-a); o = norm(np.cross(np.cross(d, A([0, 1., 0])), d)); u = .56+vor+m_.get('schossvor', 0.); r = s.m.get('schossr', .094); c = a+(b-a)*u+o*(r+.016*s.m['hs']); f = norm(d+A([-q*(.55+innen), 0, 0])); zz = -f; pa = -o; pa = norm(pa-zz*(pa@zz)); xx = -q*pa; Rh = np.stack([xx, np.cross(zz, xx), zz], 1); po = A(m_.get('schosspol', (.75, -.35, .5)))*A([q, 1, 1]); h.schosspol = {**getattr(h, 'schosspol', {}), n: po}; h.arm(n, c-f*.075*s.m['hs']+o*.014, Rh, po, folg=.5); h.finger(n, AUFLAGE)
def sitzen(h, t):
    sitzbasis(h, t, BANK); h.kopf(y=.32*float(weg(t, [(0, 0), (.12, 0), (.26, 1), (.44, .9), (.60, -.7), (.80, -.8), (.94, 0), (1, 0)])), x=.02*sin(3*t)); schoss(h, 'R'); schoss(h, 'L', .0); h.lid = blinzeln(t, (.10, .014), (.37, .014), (.55, .014), (.85, .014))
def sitzreden(h, t):
    sitzbasis(h, t, BANK, ruecken=.04); h.rumpf(y=.10*sin(t, .1)); h.kopf(y=.20*sin(t, .15), x=.05*sin(4*t), z=.05*sin(3*t)); schoss(h, 'R'); schoss(h, 'L', .0)
    for n, a in (('R', huegel(t, .05, .17, .42, .55)), ('L', huegel(t, .52, .64, .85, .97))):
        if a > 0: geste(h, n, a, -.30, .30+.04*sin(5*t), .10+.04*sin(3*t), .9)
    h.kiefer = mund_reden(t, 15, .1)*(1-.9*huegel(t, .45, .48, .52, .55)); h.lach = .45; h.braue = .4+.4*puls(t, .25, .08); h.lid = blinzeln(t, (.13, .02), (.50, .02), (.83, .02))
# ---------------------------------------------------------------- Holz
T_SCHLAG = 1.4; HACK = 2.6
def axt_bahn(z, vor=(0, 0, 0)):
    """Griffpunkt und Neigung der Axt (0 = Kopf oben, +90 Grad = waagrecht nach vorn) zur Zeit z in s"""
    e = 91.; w = math.radians(e); gz = KLOTZ+A([0, -.010, 0])-(rot((1, 0, 0), -w)@A([0, AXT['kopf'], -AXT['schneide']])); g0 = A([.045, .955, -.325])+A(vor); K = [(0, g0), (.55, A([.045, 1.16, -.37]), 1), (1.02, A([.030, 1.585, -.280])), (1.12, A([.030, 1.585, -.280])), (1.27, A([.012, 1.30, -.455]), 1.), (T_SCHLAG, gz), (1.72, gz), (1.90, gz+A([.0, .055, .02]), 1), (HACK, g0)]
    n = [(0, 34.), (.55, 8., 1), (1.02, -40.), (1.12, -43.), (1.27, 20., 1.15), (T_SCHLAG, e), (1.72, e), (1.90, e-9, 1), (HACK, 34.)]; return weg(z, K), rot((1, 0, 0), -math.radians(float(weg(z, n))))
def axt_haende(h, g, R, hoch=0.): pr = .9; pl = h.s.m.get('axtpol', .9); h.halten('R', g, R, AXT['r'], pr, frei=True); h.griff_lage('R', g, R); h.halten('L', g+R@A([0, AXT['links'], 0]), R, AXT['r'], pl, frei=True)
def hacken(h, t):
    z = t*HACK; g, R = axt_bahn(z, h.s.m.get('axtvor', (0, 0, 0))); hoch = float(weg(z, [(0, 0), (.95, 1), (1.12, 1.), (T_SCHLAG, 0), (HACK, 0)])); ab = float(weg(z, [(0, 0), (.6, .0), (1.05, -.22), (1.14, -.20), (T_SCHLAG, 1), (1.72, .97), (2.35, .20), (HACK, 0)])); m = h.s.m; f = 1.245/m['sy']
    ba = max(0, ab); tief = m.get('hacktief', 1.); h.t = A([.008*(1-ba), -.022-.115*ba*tief+.012*hoch, .030+.035*ba]); h.d('Huefte', x=.06+.46*ba*tief-.03*hoch); h.rumpf(x=.10+.50*ba*tief-.16*hoch); h.kopf(x=.10-.42*ba*tief+.10*hoch); br = m['hx']
    for (q, n), v in zip(SEITEN, (-.060, .085)): h.fuss(n, q*.190, h.s.beinR[2][2]+v+.02, .26, knie=(q*.25, 0, -1.))
    axt_haende(h, g, R, hoch); h.lid = max(.85*huegel(z, 1.24, 1.36, 1.46, 1.60), blinzeln(t, (.10, .03))); h.braue = -.6*ba-.2*hoch; h.bneig = -.10*max(hoch, ba); h.lach = .12; h.kiefer = .35*huegel(z, 1.12, 1.30, 1.50, 1.9)
def ausruhen(h, t):
    """Axtkopf steht am Boden, rechte Hand auf dem Stielende, linke in der Seite; einmal kurz mit dem Handruecken ueber die Stirn"""
    s = h.s; m = s.m; R = rot((0, 0, 1), math.pi)@rot((1, 0, 0), 0); nei = rot((1, 0, 0), -.10)@rot((0, 0, 1), .10); R = nei@R; top = A([.250, .0, -.30])+A([0, 0, 0]); unten = -(AXT['kopf']+AXT['oben']); po = A([top[0], -(R@A([0, AXT['kopf']+AXT['oben'], 0]))[1]+.0015, top[2]]); en = po+R@A([0, AXT['ende'], 0]); l = .8+.15*sin(t); a = .5+.5*sin(2*t)
    h.t = A([.045*l, -.022, .012]); h.d('Huefte', x=.05, z=-.055); h.rumpf(x=.16+.022*a, z=-.05, y=-.06); 
    for (q, n), v, w in zip(SEITEN, (-.055, .03), (.30, .12)): h.fuss(n, q*m['hx']*1.25, s.beinR[2][2]+v, w)
    Rh = np.stack([norm(A([.02, 1, .10])), A([-1., .02, 0]), A([0, 0, 1.])], 1); Rh[:, 2] = norm(np.cross(Rh[:, 0], Rh[:, 1])); Rh[:, 1] = np.cross(Rh[:, 2], Rh[:, 0]); Rh = rot((0, 1, 0), .25)@Rh; h.arm('R', en-Rh@(A([-.0190, .000, -.062])*m['hs']), Rh, (.8, -.25, .6), folg=.7); h.finger('R', dict(Daumen=(.55, -.25, .5), Zeige=(.55, .80), Mittel=(.60, .85), Ring=(.62, .85), Klein=(.60, .80))); h.griff_lage('R', po, R)
    w = huegel(t, .30, .42, .60, .74); h.kopf(x=.02-.05*a+.10*w, y=.16*sin(t, .1)*(1-w)+.10*w, z=.03); P = h.kette('Huefte'); c = P[1]+P[0]@A([-m.get('seite', .185)-.078, .060+m.get('huft', 0.), -.02]); f = norm(A([.12, -.50, -.86])); zz = -f; pa = norm(A([1., 0, 0])-zz*zz[0]); Rs = np.stack([pa, np.cross(zz, pa), zz], 1); zs = c-f*.07*m['hs']; K, Pk = h.kette('Kopf'); st_ = Pk+K@((s.kc+m['ks']*(A([-.012+.05*sin(3*t)*w, .078, -.170])+A(m.get('stirn', (0, 0, 0)))))-s.ruhe[s.ix['Kopf']]); f2 = K@norm(A([.88, .28, -.12])); z2 = -f2; pa2 = K@A([0, 0, -1.]); pa2 = norm(pa2-z2*(pa2@z2)); R2 = np.stack([pa2, np.cross(z2, pa2), z2], 1); zi = st_-f2*.055*m['hs']
    h.arm('L', zs, Rs, (-.95, -.15, .25), folg=.6); h.arm('L', weg(w, [(0, zs), (.5, (zs+zi)/2+A([-.17, 0, -.24]), 1), (1, zi)]) if w > 0 else zs, (R2, w), (-.95, -.15, .25), folg=.6); h.finger('L', fmix(dict(Daumen=(-.1, .3, .1), Zeige=(.45, .5), Mittel=(.5, .55), Ring=(.5, .6), Klein=(.5, .6)), LOCKER, w)); h.lid = max(.75*huegel(t, .38, .45, .56, .64), blinzeln(t, (.12, .016), (.84, .016))); h.lach = .30; h.kiefer = .18*a*(1-w); h.braue = .2*w
SCHEIT_NIMM, SCHEIT_AB, SCHEIT_S = 1.5, 3.1, 4.
def holzgreifen(h, t):
    """bueckt sich zum Scheit rechts vorn, nimmt es mit beiden Haenden, stellt es auf den Klotz"""
    z = t*SCHEIT_S; m = h.s.m; b0 = SCHEIT['boden']; Rb = quer((0, 1., 0), (-.45, 0, -1.)); zi = KLOTZ+A([0, SCHEIT['l']/2+.002, 0]); Ro = quer((0, 1., 0), (0, 0, -1.)); tr = float(weg(z, [(0, 0), (SCHEIT_NIMM, 0), (2.35, .75, 1), (SCHEIT_AB, 1), (SCHEIT_S, 1)])); pos = weg(z, [(0, b0), (SCHEIT_NIMM, b0), (2.2, A([.07, .64, -.45]), 1), (2.75, zi+A([0, .06, .03]), .8), (SCHEIT_AB, zi), (SCHEIT_S, zi)]); Rp = misch_R(Rb, Ro, sm(min(1, max(0, (z-1.6)/.95)))); u = float(weg(z, [(0, 0), (.25, 0), (1.35, 1), (1.55, 1), (2.45, .10), (SCHEIT_AB, .10), (3.2, .10), (SCHEIT_S, 0)])); vo = float(weg(z, [(0, 0), (1.75, .10), (2.6, .95, .3), (SCHEIT_AB, 1), (3.25, 1), (SCHEIT_S, 0)])); re = float(weg(z, [(0, 0), (1.3, 1), (1.6, 1), (2.4, .1), (SCHEIT_S, 0)])); tief = m.get('hacktief', 1.)
    h.t = A([.045*re, -.008-.34*u-.045*vo, .050*u+.02-.150*vo]); h.d('Huefte', x=.78*u+.52*vo, y=-.26*re); h.rumpf(x=.02+.58*u+.46*vo, y=-.22*re, z=-.03*re); h.kopf(x=.05-.42*u-.30*vo, y=-.12*re)
    for (q, n), v in zip(SEITEN, (-.055, .075)): Fu = h.s.__dict__[f'bein{n}'][2]; o = min(1, u*1.2); h.fuss(n, Fu[0]*1.05+q*.040*0, Fu[2]+(-.012 if n == 'L' else .016), .12+.0*o, knie=(q*.45, 0, -1.))
    g = huegel(z, .35, SCHEIT_NIMM, SCHEIT_AB, 3.85); off = .10*(1-sm(min(1, max(0, (z-.9)/.55))))+.10*sm(min(1, max(0, (z-SCHEIT_AB)/.30))); h.haengen('R', .16+.10*u+.16*vo, .06+.8*min(1, 1.7*u), .34); v_ = min(1, 1.7*u); h.haengen('L', .20+.06*u+.16*vo, .03+1.0*v_, .28)
    for q, n in ((1, 'R'), (-1, 'L')):
        R0, P0 = h.kette(f'Hand_{n}'); ge = R0@h.s.__dict__[f'hand{n}'][1]; hs = m['hs']; Rg = np.eye(3); y = Rp[:, 1]; x = Rp[:, 0]*q; fw = -Rp[:, 2]; pa = -x; f = norm(fw-y*.9*u); zz = -f; xx = -q*pa; Rh = np.stack([xx, np.cross(zz, xx), zz], 1); c = pos+y*(.015*q)+x*(SCHEIT['r']+.0230*hs+off); w = c-f*.072*hs; e = sm(g); mi = P0*(1-e)+w*e+A([q*.12, .02, -.13])*math.sin(math.pi*e); h.arm(n, mi, (Rh, e), .9, folg=.8*e); h.finger(n, fmix(h.fing[n], dict(Daumen=(-.70, .10, .0), Zeige=(.16, .30), Mittel=(.18, .32), Ring=(.12, .24), Klein=(.04, .10)), e))
    P = pos; h.griff_lage('R', P, Rp); h.lach = .22; h.lid = blinzeln(t, (.07, .03), (.60, .03)); h.scheit = (pos, Rp)
def griff_ruhe(h): pass
# ---------------------------------------------------------------- Kochen
def koch_stand(h, t, vor=0.): basis(h, t, 2, .45*sin(t, .1), vz=(-.02, .03)); h.rumpf(x=.09+vor); h.kopf(x=.20+vor)
def theke(h):
    m = h.s.m; hs = m['hs']; f = norm(A([.30, -.04, -1.])); zz = -f; pa = A([0, -1., 0]); pa = norm(pa-zz*(pa@zz)); Rh = np.stack([pa, np.cross(zz, pa), zz], 1); h.arm('L', A([-.285, THEKE[0]+.0175*hs+.015, THEKE[1]-.005])+zz*.0, Rh, (-.7, -.2, .7), folg=.4); h.finger('L', FLACH)
def loeffel_lage(w, rs=.062, rg=.022, hub=0.): sp = TOPF+A([rs*math.cos(w)+.0, .090+hub, rs*math.sin(w)*.9]); g = A([.050+rg*math.cos(w-.25), TOPF[1]+.330+hub, -.505+rg*math.sin(w-.25)]); d = norm(g-sp); return sp-d*LOEFFEL['spitze'], d
def ruehren(h, t):
    koch_stand(h, t); w = TAU*2*t; g, d = loeffel_lage(w); h.rumpf(y=.025*math.cos(w), z=.01*math.sin(w)); h.halten('R', g, quer(d, (-.35, 0, -1)), LOEFFEL['r'], (.75, -.55, .35), frei=True); theke(h); h.kopf(y=-.03+.05*sin(t)); h.lach = .35+.1*sin(t); h.lid = max(.10, blinzeln(t, (.3, .03), (.8, .03)))
KOST = 4.2; KOSTPOL = .6
def abschmecken(h, t):
    z = t*KOST; e = huegel(z, .30, 1.45, 2.45, 3.75); koch_stand(h, t); h.kopf(x=-.13*e+.05*huegel(z, 1.3, 1.6, 2.0, 2.3)); g0, d0 = loeffel_lage(0.); K, Pk = h.kette('Kopf'); m = h.s.m; mu = Pk+K@((h.s.kc+m['ks']*A([0, m.get('mund', (-.066, 0))[0]-.004, -.135]))-h.s.ruhe[h.s.ix['Kopf']]); mu = mu+A([0, -.004, -.012]); dm = norm(A([.62, .10, -.46])); g1 = mu-dm*LOEFFEL['spitze']; mi = (g0+g1)/2+A([.05, .08+m.get('kosthub', 0.), -.05]); g = weg(e, [(0, g0), (.45, mi, 1.), (1, g1)]); d = norm(d0*(1-e)+dm*e+A([0, .55, -.1])*math.sin(math.pi*e)*.6)
    h.halten('R', g, quer(d, (-.35, 0, -1)), LOEFFEL['r'], KOSTPOL, frei=True); theke(h); auf_ = huegel(z, 1.05, 1.35, 1.55, 1.75); kau = huegel(z, 1.8, 1.95, 3.0, 3.3); h.kiefer = .75*auf_+.16*kau*(1+math.sin(z*11)); h.lach = .3+.6*huegel(z, 2.1, 2.6, 3.3, 4.); h.braue = .8*huegel(z, 1.9, 2.3, 2.9, 3.6); h.lid = max(.85*huegel(z, 1.55, 1.8, 2.25, 2.5), .05)
# ---------------------------------------------------------------- Angeln
def rutenlage(h, elev, seit, g): d = norm(A([-math.sin(seit)*math.cos(elev), math.sin(elev), -math.cos(seit)*math.cos(elev)])); return A(g, float)+A(h.s.m.get('angelsitz' if h.t[1] < -.2 else 'angel', (0, 0, 0))), quer(d, (0, -1., -.15))
def rute(h, g, R, links=1., ziel=None, Rl=None):
    pl = h.s.m.get('angelpol', (-1., -.2, 0.)); h.halten('R', g, R, RUTE['r'], (.75, -.55, .45), neig=RUTE['neig']); c = g+R@A([0, RUTE['links'], 0])
    if links >= 1: h.halten('L', c, R, RUTE['r'], pl, frei=True); return
    h.halten('L', c, R, RUTE['r'], pl, frei=True); a, b = h.kette('Hand_L'); ge = b; Rg = a@h.s.handL[1]; e = 1-sm(links); h.arm('L', ge*(1-e)+ziel*e+A([-.05, .10, -.07])*math.sin(math.pi*e), (Rl, e), A(pl)*(1-e)+A([-.75, -.5, .4])*e); h.finger('L', fmix(griffwinkel(h.s.m['hs'], RUTE['r']), FAUST, min(1, e*1.4)))
ANGELN = dict(elev=.40, seit=-.14, g=A([.150, .985, -.415])); HOCH = dict(elev=1.16, seit=-.08, g=A([.170, 1.060, -.380]))
SITZVOR = A([0, .205, -.010])
def angel_werte(h, sitz):
    m = h.s.m; dy = (m['sy']-1.245); f = 0
    if sitz: dy = h.kette('Brust')[1][1]-h.s.ruhe[h.s.ix['Brust']][1]+dy
    return dy
def angel_stand(h, t, sitz, dreh=0., vor=0.):
    if sitz: sitzbasis(h, t, BOOT, z=-.455, vz=(-.02, .02), breit=.62, ruecken=.05+vor); h.rumpf(y=dreh)
    else: basis(h, t, 2, .55+.25*sin(t), vz=(-.05, .035)); h.rumpf(x=vor, y=dreh)
def angeln(h, t, sitz=False):
    angel_stand(h, t, sitz); dy = angel_werte(h, sitz); g, R = rutenlage(h, ANGELN['elev']+.012*sin(2*t, .1)+.055*puls(t, .55, .028), ANGELN['seit'], ANGELN['g']+A([0, dy+.0025*sin(2*t), 0])+SITZVOR*sitz); h.kopf(x=.07-.02*sin(2*t), y=.09+.16*float(weg(t, [(0, 0), (.18, 0), (.32, -1), (.46, -.9), (.58, .3), (1, 0)]))); rute(h, g, R); h.lach = .28; h.lid = max(.12, blinzeln(t, (.16, .014), (.47, .014), (.78, .014), (.805, .014)))
def leine(h, dy): return A([-.115, 1.045+dy, -.395]), (lambda f: np.stack([norm(np.cross(np.cross(-f, A([0, 1., 0])), -f))*0+np.cross(norm(A([0, 1., 0])-f*f[1]), -f), norm(A([0, 1., 0])-f*f[1]), -f], 1))(norm(A([.42, .10, -.9])))
EINH, AUSW = 4.0, 2.6; LOS_L, FEST_L = 1.2, 1.75
def einholen(h, t, sitz=False):
    z = t*EINH; e = float(weg(z, [(0, 0), (.45, .0), (1.0, .30, 1), (2.2, 1), (EINH, 1)])); angel_stand(h, 0., sitz, 0., -.03*e); dy = angel_werte(h, sitz); a = {k: ANGELN[k]*(1-e)+HOCH[k]*e for k in ANGELN}; g, R = rutenlage(h, a['elev'], a['seit'], a['g']+A([0, dy, 0])+SITZVOR*sitz); h.kopf(x=.07+.0*e-.10*huegel(z, .8, 1.5, 2.2, 2.9)+.14*huegel(z, 2.8, 3.3, 5, 6), y=.09+.10*huegel(z, 2.8, 3.3, 5, 6)); zi, Rl = leine(h, dy+.06*sitz); rute(h, g, R, 1-float(weg(z, [(0, 0), (LOS_L, 0), (2.7, 1), (EINH, 1)])), zi, Rl); h.lach = .28+.4*huegel(z, 2.7, 3.2, 5, 6); h.braue = .5*huegel(z, .3, .7, 1.6, 2.4); h.lid = max(.12*(1-huegel(z, .3, .6, 2, 3)), blinzeln(t, (.62, .02)))
def auswerfen(h, t, sitz=False):
    z = t*AUSW; el = float(weg(z, [(0, HOCH['elev']), (.70, 1.62), (.82, 1.64), (1.12, .30, .6), (1.45, .34), (AUSW, ANGELN['elev'])])); e = float(weg(z, [(0, 0), (.75, 0), (1.25, 1), (AUSW, 1)])); r = huegel(z, .1, .7, .85, 1.15); angel_stand(h, 0., sitz, 0, -.03*(1-e)-.06*r+.05*huegel(z, .95, 1.2, 1.4, 2.2)); dy = angel_werte(h, sitz); gg = HOCH['g']*(1-e)+ANGELN['g']*e+A([.02, .05, .04])*r; g, R = rutenlage(h, el, HOCH['seit']*(1-e)+ANGELN['seit']*e, gg+A([0, dy, 0])+SITZVOR*sitz); h.kopf(x=.07+.14*(1-sm(min(1, z/.5))), y=.09+.10*(1-sm(min(1, z/.5)))); zi, Rl = leine(h, dy+.06*sitz); rute(h, g, R, float(weg(z, [(0, 0), (.80, .0), (FEST_L, 1), (AUSW, 1)])), zi, Rl); h.lach = .28+.4*(1-sm(min(1, z/.6)))+.3*huegel(z, 1.3, 1.7, 2.0, AUSW); h.braue = -.3*r; h.lid = .12*sm(min(1, z/AUSW))+blinzeln(t, (.78, .02))*.88
# Name: (Funktion, Dauer, Bilder je s, Schleife, Requisite rechts, links, Kontakt)
CLIPS = {'Stehen': (stehen, 6., 12, True, None, None), 'Umschauen': (umschauen, 7., 15, True, None, None), 'Reden': (reden, 6., 24, True, None, None), 'Zuhoeren': (zuhoeren, 6., 15, True, None, None), 'Lachen': (lachen, 3., 24, True, None, None), 'Gehen': (gehen, 1.1, 60, True, None, None), 'Sitzen': (sitzen, 8., 12, True, None, None), 'SitzenReden': (sitzreden, 6., 24, True, None, None),
         'Hacken': (hacken, HACK, 40, True, 'axt', None), 'Ausruhen': (ausruhen, 7., 15, True, 'axt', None), 'HolzGreifen': (holzgreifen, SCHEIT_S, 25, False, 'holzscheit', None), 'Ruehren': (ruehren, 4., 20, True, 'kochloeffel', None), 'Abschmecken': (abschmecken, KOST, 20, False, 'kochloeffel', None),
         'Angeln': (angeln, 8., 12, True, 'angelrute', None), 'Auswerfen': (auswerfen, AUSW, 30, False, 'angelrute', None), 'Einholen': (einholen, EINH, 20, False, 'angelrute', None), 'AngelnSitzen': (lambda h, t: angeln(h, t, True), 8., 12, True, 'angelrute', None), 'AuswerfenSitzen': (lambda h, t: auswerfen(h, t, True), AUSW, 30, False, 'angelrute', None), 'EinholenSitzen': (lambda h, t: einholen(h, t, True), EINH, 20, False, 'angelrute', None)}
EREIGNISSE = {'Hacken': dict(schlag=T_SCHLAG), 'HolzGreifen': dict(nimm=SCHEIT_NIMM, ablegen=SCHEIT_AB), 'Abschmecken': dict(kosten=1.55), 'Auswerfen': dict(los=.50, platsch=1.50), 'Einholen': dict(raus=1.0, gefasst=3.0), 'AuswerfenSitzen': dict(los=.50, platsch=1.50), 'EinholenSitzen': dict(raus=1.0, gefasst=3.0)}
# Zeitraeume, in denen die linke Hand den Gegenstand haelt
LINKS = {'Hacken': [(0, HACK)], 'Angeln': [(0, 8.)], 'AngelnSitzen': [(0, 8.)], 'Einholen': [(0, LOS_L)], 'EinholenSitzen': [(0, LOS_L)], 'Auswerfen': [(FEST_L, AUSW)], 'AuswerfenSitzen': [(FEST_L, AUSW)], 'HolzGreifen': [(SCHEIT_NIMM, SCHEIT_AB)]}
def rechne(s, clip, t): h = Haltung(s); CLIPS[clip][0](h, t); return h.fertig()
def bilderzahl(clip): f = CLIPS[clip]; return int(round(f[1]*f[2]))
def sitz_loesen(s, r):
    """Hoehe und Lage des Beckens, bis das Gesaess auf Bank und Ducht aufliegt"""
    for k, c, hoch in (('bank', 'Sitzen', BANK), ('boot', 'AngelnSitzen', BOOT)):
        s.m.setdefault(f'sitz_{k}', hoch+.10)
        for i in range(12):
            h = rechne(s, c, 0.); P = haut_netz(s, r, h); w = sitzzone(P, k); y = P[w, 1].min() if w.any() else hoch; s.m[f'sitz_{k}'] += (hoch-.004-y)*(1 if i < 3 else .5)
def sitzzone(P, k): return (np.abs(P[:, 0]) < .40) & (P[:, 2] > (-.143 if k == 'bank' else -.110)) & (P[:, 2] < (.33 if k == 'bank' else .110)) & (P[:, 1] < .75)
