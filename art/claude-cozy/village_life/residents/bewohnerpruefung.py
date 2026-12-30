"""Prueft die fertigen GLBs unabhaengig vom Erzeuger. python bewohnerpruefung.py [figur ...]   (hoechstens 4 Prozesse, niedrige Prioritaet)"""
import os, sys, time, hashlib
from concurrent.futures import ProcessPoolExecutor
sys.dont_write_bytecode = True
from glblauf import *
from clips import CLIPS, EREIGNISSE, LINKS, KLOTZ, BANK, BOOT, TOPF
D = os.path.join(HIER, '..', '..', 'villages'); RUMPF = ('Huefte', 'Bauch', 'Brust', 'Hals', 'Kopf', 'Kiefer', 'Schenkel_L', 'Schenkel_R'); GRENZE = dict(sohle=.003, rutsch=.004, hand=.008, koerper=.012, sitz=.010, ding=.012)
def leiser():
    try: import ctypes; ctypes.windll.kernel32.SetPriorityClass(ctypes.windll.kernel32.GetCurrentProcess(), 0x4000)
    except Exception: pass
def proben(P, T, n, saat=1):
    a, b, c = P[T[:, 0]], P[T[:, 1]], P[T[:, 2]]; N = np.cross(b-a, c-a); f = np.linalg.norm(N, axis=1); r = np.random.default_rng(saat); i = r.choice(len(T), n, p=f/f.sum()); u, v = r.random(n), r.random(n); m = u+v > 1; u[m], v[m] = 1-u[m], 1-v[m]; return a[i]+(b[i]-a[i])*u[:, None]+(c[i]-a[i])*v[:, None], N[i]/np.maximum(f[i], 1e-12)[:, None]
def netz_szene(pfad):
    d, acc = lies(pfad); P, T = [], []; k = 0
    for m in d['meshes']:
        for p in m['primitives']: q = acc(p['attributes']['POSITION']).astype(float); P.append(q); T.append(acc(p['indices']).reshape(-1, 3).astype(int)+k); k += len(q)
    return np.concatenate(P), np.concatenate(T)
def tiefe(V, Q, N, weit=.045):
    """groesste Eindringtiefe der Punkte V in den Koerper, den die Proben Q mit Normalen N beschreiben; dazu kleinster Abstand"""
    lo, hi = Q.min(0)-weit, Q.max(0)+weit; V = V[((V > lo) & (V < hi)).all(1)]
    if not len(V): return 0., 9.
    lo, hi = V.min(0)-weit, V.max(0)+weit; m = ((Q > lo) & (Q < hi)).all(1); Q, N = Q[m], N[m]
    if not len(Q): return 0., 9.
    ti, ab = 0., 9.; q2 = (Q*Q).sum(1)
    for W in np.array_split(V, max(1, len(V)*len(Q)//12_000_000+1)):
        d = (W*W).sum(1)[:, None]+q2-2*W@Q.T; i = np.argmin(d, 1); r = W-Q[i]; e = np.sqrt((r*r).sum(1)); s = (r*N[i]).sum(1); ab = min(ab, float(e.min())); f = np.flatnonzero((s < -.8*e) & (e < weit) & (e > max(ti, .004)))
        if len(f):                                          # Tiefe quer zum Stoff: kleinster Weg nach aussen unter den benachbarten Flaechen
            n_ = min(32, len(Q)-1); j = np.argpartition(d[f], n_, 1)[:, :n_]; r = W[f][:, None]-Q[j]; l = np.sqrt((r*r).sum(-1)); s = (r*N[j]).sum(-1); nb = l < 1.8*e[f][:, None]; ne = nb & (s < 0); gut = ne.sum(1) > .5*nb.sum(1); t = np.where(ne, -s, 9.).min(1); ti = max(ti, float((np.minimum(np.where(t > 8, 0, t), e[f])*gut).max()))       # innen nur, wenn der naechste Flaechenpunkt wirklich quer darueber liegt (offene Raender zaehlen nicht)
    return ti, ab
def statisch(a):
    leiser(); f, l = a; p = os.path.join(HIER, f'{f}_lod{l}.glb'); m = Modell(p); F = []; P, T = m.P, m.T; X = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); fl = np.linalg.norm(X, axis=1)/2; ent = int((fl < 1e-10).sum()); r = np.unique(np.round(P, 6), axis=0, return_inverse=True)[1].ravel()[T]; dop = len(T)-len(np.unique(np.sort(r, 1), axis=0)); zus = int(((r[:, 0] == r[:, 1]) | (r[:, 1] == r[:, 2]) | (r[:, 0] == r[:, 2])).sum()); s = (m.N[T]*(X/np.maximum(fl*2, 1e-12)[:, None])[:, None]).sum(-1); um = int((s.max(1) < 0).sum()); nl = float(np.abs(np.linalg.norm(m.N, axis=1)-1).max()); g = float(np.abs(m.G.sum(1)-1).max()); uv = m.UV.min() >= 0 and m.UV.max() <= 1
    for k, w in (('entartet', ent), ('doppelt', dop), ('zusammenfallend', zus), ('Normale gegen Flaeche', um)):
        if w: F.append(f'{f} lod{l}: {k} {w}')
    if g > 1e-4 or nl > 1e-3 or not uv or len(m.gel) > 60: F.append(f'{f} lod{l}: Gewichte {g:.1e} Normalen {nl:.1e} UV {uv} Gelenke {len(m.gel)}')
    return F, f'{f} lod{l}: {len(T)} Dreiecke, {len(m.gel)} Gelenke, Hoehe {P[:, 1].max():.3f} m'
def requisite(a):
    leiser(); d, l = a; m = Modell(os.path.join(HIER, l['datei'])); P, T = m.P, m.T; X = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); fl = np.linalg.norm(X, axis=1); r = np.unique(np.round(P, 6), axis=0, return_inverse=True)[1].ravel()[T]; w = dict(entartet=int((fl < 2e-10).sum()), doppelt=len(T)-len(np.unique(np.sort(r, 1), axis=0)), Normale=int(((m.N[T]*X[:, None]).sum(-1).max(1) < 0).sum())); h = A(d['huelle']); F = [f"{l['datei']}: {k} {v}" for k, v in w.items() if v]
    if (P.min(0) < h[:3]).any() or (P.max(0) > h[3:]).any(): F.append(f"{l['datei']}: Huelle zu klein")
    return F
UMGEBUNG = {'Hacken': ('details/hackklotz', (-.13, 0, -1.03), 0), 'Sitzen': ('details/bank', (.38, 0, .10), 0), 'SitzenReden': ('details/bank', (.38, 0, .10), 0), 'Ruehren': ('haeuser/huette_foerster', (.93, -.355, 1.55), 180), 'Abschmecken': ('haeuser/huette_foerster', (.93, -.355, 1.55), 180), **{k: ('details/ruderboot', (0, -.06, -.12), 0) for k in ('AngelnSitzen', 'EinholenSitzen', 'AuswerfenSitzen')}, **{k: ('details/steg', (0, -.30, .74), 0) for k in ('Angeln', 'Einholen', 'Auswerfen')}}
def clip(a):
    leiser(); f, c, man = a; m = Modell(os.path.join(HIER, f'{f}_lod0.glb')); F = []; w = {}; fn, dauer, fps, loop, pr, pl = CLIPS[c]; n = lambda s: F.append(f'{f} {c}: {s}'); g = lambda *j: m.G[:, :][np.isin(m.J, [m.gel.index(m.ix[x]) for x in j if x in m.ix])] if 0 else (m.G*np.isin(m.J, [m.gel.index(m.ix[x]) for x in j if x in m.ix])).sum(1)
    if abs(m.dauer(c)-dauer) > 1e-3: n(f'Dauer {m.dauer(c)}')
    # Bewegung der Gelenke bei 60 Hz
    Z = np.linspace(0, dauer, int(round(dauer*60))+1); q, p = m.knoten(c, Z); G = m.gel; v = np.linalg.norm(np.diff(p[:, G], axis=0), axis=-1)*60; w['tempo'] = float(v.max()); LI = A([m.namen[x].startswith('Lid') for x in G]); dq = 2*np.degrees(np.arccos(np.clip(np.abs((q[1:, G]*q[:-1, G]).sum(-1)), 0, 1)))*np.where(LI, .4, 1); w['grad'] = float(dq.max()); a2 = np.linalg.norm(np.diff(p[:, G], 2, axis=0), axis=-1); w['ruck_mm'] = float(a2.max()*1000)
    if w['tempo'] > (14 if c == 'Hacken' else 4.5): n(f"Gelenk springt mit {w['tempo']:.1f} m/s")
    if w['grad'] > (30 if c == 'Hacken' else 16): n(f"Gelenk dreht {w['grad']:.0f} Grad je Bild ({m.namen[G[int(dq.max(0).argmax())]]})")
    if loop:
        e = float(np.abs(p[0]-p[-1]).max()); eq = 2*math.degrees(math.acos(min(1, float(np.abs((q[0]*q[-1]).sum(-1)).min())))); vs = float(np.linalg.norm((p[1]-p[0])-(p[-1]-p[-2]), axis=-1)[G].max()*60); w['naht_mm'] = e*1000; w['nahttempo'] = vs
        if e > 5e-4 or eq > .1: n(f'Schleife offen: {e*1000:.2f} mm {eq:.2f} Grad')
        if vs > (1.2 if c == 'Hacken' else .5): n(f'Tempo springt an der Schleifennaht um {vs:.2f} m/s')
    # Sohlen
    fu = [np.flatnonzero((g(f'Fuss_{s}', f'Zehen_{s}') > .98) & (m.P[:, 1] < .006)) for s in 'LR']; sitz = 'Sitzen' in c
    zz = np.linspace(0, dauer, min(len(Z), 150)); q1, p1 = m.knoten(c, zz); S = [m.haut(q1, p1, i) for i in fu]; w['sohle_mm'] = float(min(s[..., 1].min() for s in S)*1000)
    if w['sohle_mm'] < -GRENZE['sohle']*1000: n(f"Sohle {w['sohle_mm']:.1f} mm unter Boden")
    if c in ('Sitzen', 'SitzenReden') and max(float(s[..., 1].min(1).max()) for s in S) > .010: n('Fuesse erreichen auf der Bank den Boden nicht')
    tempo = man['modelle'][f]['clips'][c]['stride_m']/dauer; ru = 0.
    if not sitz:
        for s in S:
            X = s.copy(); X[..., 2] -= tempo*zz[:, None]; auf_ = s[..., 1] < .0025
            for j in range(0, s.shape[1], max(1, s.shape[1]//60)):
                k = np.flatnonzero(np.diff(np.concatenate([[0], auf_[:, j].astype(int), [0]])))
                for a0, b0 in zip(k[::2], k[1::2]):
                    if b0-a0 > 3: Y = X[a0:b0, j][:, [0, 2]]; ru = max(ru, float(np.linalg.norm(Y-Y[0], axis=1).max()) if c == 'Gehen' else float(np.linalg.norm(Y-Y[0], axis=1).max()))
        w['rutsch_mm'] = ru*1000
        if ru > GRENZE['rutsch']: n(f'Fuss rutscht {ru*1000:.1f} mm')
        if c != 'Gehen' and max(min(s[i, :, 1].min() for s in S) for i in range(len(zz))) > .004: n('Figur schwebt')
    # Volumen: Arm gegen Rumpf, Gegenstand gegen Koerper, Koerper gegen Umgebung
    ev = [min(dauer, x) for x in EREIGNISSE.get(c, {}).values()]; zt = np.unique(np.concatenate([np.linspace(0, dauer, 13)[:-1 if loop else None], ev])); q2, p2 = m.knoten(c, zt); H = m.haut(q2, p2); vn = np.zeros_like(m.P); fx = np.cross(m.P[m.T[:, 1]]-m.P[m.T[:, 0]], m.P[m.T[:, 2]]-m.P[m.T[:, 0]])
    ru_ = np.flatnonzero(g(*RUMPF) > .97); rs = m.T[np.isin(m.T, ru_).all(1)]; arm = {s: np.flatnonzero(g(f'Hand_{s}', f'Elle_{s}', f'Unterarm_{s}', *[f'{x}{i}_{s}' for x in ('Daumen', 'Zeige', 'Mittel', 'Ring', 'Klein') for i in (1, 2)]) > .97) for s in 'LR'}; hand = {s: np.flatnonzero(g(f'Hand_{s}', *[f'{x}{i}_{s}' for x in ('Daumen', 'Zeige', 'Mittel', 'Ring', 'Klein') for i in (1, 2)]) > .97) for s in 'LR'}
    X = Modell(os.path.join(HIER, pr+'_lod0.glb')) if pr else None
    if X is not None: XQ, XN = proben(X.P, X.T, 9000); nahgriff = np.abs(XQ[:, 1]) < .32; gi = m.ix['Griff_R']
    um = UMGEBUNG.get(c); 
    if um: UP, UT = netz_szene(os.path.join(D, um[0]+'_lod0.glb')); cg = -1. if um[2] else 1.; UP = UP*A([cg, 1, cg])+A(um[1]); ma = ((UP[UT].min(1) < H.max((0, 1))+.1) & (UP[UT].max(1) > H.min((0, 1))-.6*A([1, 0, 1]))).all(1); UQ, UN = proben(UP, UT[ma], 60000)
    w.update(arm_mm=0., ding_mm=0., umgebung_mm=0., greif_mm=0.); wo = {}
    def neu(k, t, z, was): 
        if t*1000 > w[k]: w[k] = t*1000; wo[k] = (round(float(z), 2), was)
    for i, z in enumerate(zt):
        RQ, RN = proben(H[i], rs, 14000)
        for s in 'LR': neu('arm_mm', tiefe(H[i][arm[s]][::2], RQ, RN)[0], z, f'Arm_{s}')
        if X is not None:
            los = c == 'HolzGreifen' and not (EREIGNISSE[c]['nimm']-1e-6 <= z <= EREIGNISSE[c]['ablegen']+1e-6)
            if not los:
                XX = qv(q2[i, gi], X.P)+p2[i, gi]; neu('ding_mm', tiefe(XX, RQ, RN)[0], z, pr); Rq = q2[i, gi]*A([-1, -1, -1, 1]); lok = lambda V: qv(Rq, V-p2[i, gi])
                for s in 'RL':
                    if s == 'L' and not any(a0-1e-6 <= z <= b0+1e-6 for a0, b0 in LINKS.get(c, [])): continue
                    t, ab = tiefe(lok(H[i][hand[s]]), XQ[nahgriff], XN[nahgriff]); neu('greif_mm', max(t, ab), z, f'Hand_{s} '+('dringt ein' if t > ab else 'Abstand'))
        if um: neu('umgebung_mm', tiefe(H[i][::2], UQ, UN)[0], z, um[0]); 
        if um and X is not None: neu('umgebung_mm', tiefe(qv(q2[i, gi], X.P)+p2[i, gi], UQ, UN)[0], z, pr+' in '+um[0])
    for k, gr in (('arm_mm', 'koerper'), ('ding_mm', 'koerper'), ('greif_mm', 'hand'), ('umgebung_mm', 'ding')):
        if w[k] > GRENZE[gr]*1000: n(f'{k} {w[k]:.1f} bei {wo[k]}')
    if c in ('Sitzen', 'SitzenReden', 'AngelnSitzen', 'EinholenSitzen', 'AuswerfenSitzen'):
        h, z0, z1 = (BANK, -.143, .30) if c.startswith('Sitzen') else (BOOT, -.110, .110); V = H[:, ru_]; ma = (np.abs(V[..., 0]) < .30) & (V[..., 2] > z0) & (V[..., 2] < z1); y = np.where(ma, V[..., 1], 9).min(1)-h; w['sitz_mm'] = float(np.abs(y).max()*1000)
        if w['sitz_mm'] > GRENZE['sitz']*1000: n(f"Sitzflaeche {y.min()*1000:.1f} bis {y.max()*1000:.1f} mm")
    if c == 'Hacken':
        ts = EREIGNISSE[c]['schlag']; qs, ps = m.knoten(c, [ts-1/60, ts, ts+.1]); Y = [qv(qs[k, gi], X.P)+ps[k, gi] for k in range(3)]; j = int(Y[1][:, 1].argmin()); w['schneide'] = [round(float(v), 4) for v in Y[1][j]]; w['schneide_vorher'] = round(float(Y[0][:, 1].min()), 4)
        if not (KLOTZ[1]-.020 < Y[1][j, 1] < KLOTZ[1]+.002 and abs(Y[1][j, 0]) < .06 and abs(Y[1][j, 2]-KLOTZ[2]) < .08): n(f"Schneide trifft {w['schneide']}")
        if Y[0][:, 1].min() < KLOTZ[1]+.02: n('Schneide schon vor dem Schlagzeitpunkt am Klotz')
    # Huelle: andere Zeiten, alle Stufen
    hu = A(man['modelle'][f]['clips'][c]['huelle']); r = np.random.default_rng(7); zr = np.sort(r.random(40))*dauer; luft = 9.
    for l in (0, 1, 2):
        mm = m if l == 0 else Modell(os.path.join(HIER, f'{f}_lod{l}.glb')); qr, pr_ = mm.knoten(c, zr); V = mm.haut(qr, pr_, slice(None, None, 3 if l == 0 else 1)); lo, hi = V.min((0, 1)), V.max((0, 1))
        if X is not None: Y = qv(qr[:, None, mm.ix['Griff_R']], X.P[None])+pr_[:, None, mm.ix['Griff_R']]; lo, hi = np.minimum(lo, Y.min((0, 1))), np.maximum(hi, Y.max((0, 1)))
        luft = min(luft, float((lo-hu[:3]).min()), float((hu[3:]-hi).min()))
    w['huelle_luft_mm'] = luft*1000
    if luft < 0: n(f'Huelle verlassen um {-luft*1000:.1f} mm')
    return F, f, c, w
def anker_frei(a):
    """Kochplaetze: weder Standpunkt noch Koerper der Figur in einem Kollisionskoerper; Schuessel liegt vor der Figur"""
    fig, man = a; from manifest import gebaeude; G = gebaeude(); F = []; w = {}
    m = Modell(os.path.join(HIER, f'{fig}_lod1.glb')); V = []
    for c in ('Ruehren', 'Abschmecken'): q, p = m.knoten(c, m.zeiten(c)[::6]); V.append(m.haut(q, p).reshape(-1, 3))
    V = np.concatenate(V); V = V[(V[:, 1] > .03) & (V[:, 1] < .86)]
    for h, x in man['anker']['herd']['haeuser'].items():
        g = math.radians(x['gier']); R = np.array([[math.cos(g), 0, math.sin(g)], [0, 1, 0], [-math.sin(g), 0, math.cos(g)]]); P = np.array(x['pos']); t = (np.array(x['topf_mitte'])-P)@R
        if np.abs(t-TOPF).max() > .002: F.append(f'{fig} Anker {h}: Schuessel bei {t.round(3)} statt {TOPF}')
        W = V@R.T+P; luft = 9.
        for n, b in G[h]:
            b = np.array(b).reshape(3, 2)
            if b[1, 1] < P[1]+.05 or b[1, 0] > P[1]+1.75: continue
            d = np.maximum(np.maximum(b[[0, 2], 0]-P[[0, 2]], P[[0, 2]]-b[[0, 2], 1]), 0); luft = min(luft, np.hypot(*d))
            if np.hypot(*d) < .2: F.append(f'{fig} Anker {h}: Standpunkt nur {np.hypot(*d)*1000:.0f} mm von {n}')
            i = np.minimum(W-b[:, 0], b[:, 1]-W).min(1).max()
            if i > .008: F.append(f'{fig} Anker {h}: Koerper {i*1000:.0f} mm in {n}')
        w[h] = round(luft*1000)
    return F, f'{fig} Kochplaetze, Abstand Standpunkt zum naechsten Kollisionskoerper mm: {w}'
def haupt():
    t0 = time.time(); leiser(); man = json.load(open(os.path.join(HIER, 'bewohner.json'), encoding='utf8')); fig = sys.argv[1:] or list(man['modelle']); F = []; anz = []
    for f in list(man['modelle'].values())+list(man['requisiten'].values()):
        for l in f['lod']:
            if hashlib.sha256(open(os.path.join(HIER, l['datei']), 'rb').read()).hexdigest() != l['sha256']: F.append(f"Manifest passt nicht zu {l['datei']}")
    namen = None
    for f in fig:
        for l in (0, 1, 2):
            m = lies(os.path.join(HIER, f'{f}_lod{l}.glb'))[0]; x = [(n.get('name') if n.get('name') != f else 'FIGUR', tuple(n.get('children', []))) for n in m['nodes']]; namen = namen or x
            if x != namen: F.append(f'{f} lod{l}: Skelett weicht ab')
            if [a['name'] for a in m['animations']] != list(CLIPS): F.append(f'{f} lod{l}: Clips fehlen')
    with ProcessPoolExecutor(4) as ex:
        A1 = [ex.submit(statisch, (f, l)) for f in fig for l in (0, 1, 2)]; A2 = [ex.submit(clip, (f, c, man)) for f in fig for c in CLIPS]
        for x in ex.map(requisite, [(d, l) for d in man['requisiten'].values() for l in d['lod']]): F += x
        for x in ex.map(anker_frei, [(f, man) for f in fig]): F += x[0]; print(x[1])
        for x in A1: a, b = x.result(); F += a; print(b)
        print(f"{'':28s}{'m/s':>6}{'Grad':>6}{'Naht':>6}{'Sohle':>7}{'Rutsch':>7}{'Arm':>6}{'Ding':>6}{'Griff':>6}{'Umgeb':>6}{'Sitz':>6}{'Luft':>6}")
        for x in A2: a, f, c, w = x.result(); F += a; k = lambda n, b=6: f"{w[n]:{b}.1f}" if n in w else ' '*(b-1)+'-'; anz.append((f, c, w)); print(f"{f+' '+c:28s}{k('tempo')}{k('grad')}{k('naht_mm')}{k('sohle_mm', 7)}{k('rutsch_mm', 7)}{k('arm_mm')}{k('ding_mm')}{k('greif_mm')}{k('umgebung_mm')}{k('sitz_mm')}{k('huelle_luft_mm')}"+(f"  Schneide {w['schneide']}" if 'schneide' in w else ''))
    print(f'{len(F)} Befunde in {time.time()-t0:.0f} s'); [print('  -', x) for x in F]; sys.exit(1 if F else 0)
if __name__ == '__main__': haupt()
