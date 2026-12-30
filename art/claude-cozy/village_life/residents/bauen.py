"""Baut Bewohner und Requisiten. blender -b --factory-startup -P bauen.py -- <figur> <lod> [--schnell]"""
import os, sys, time, pickle
HIER = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HIER); sys.dont_write_bytecode = True
from leute import *
from clips import *
CACHE = os.environ.get('E331_CACHE', os.path.join(os.path.expanduser('~'), 'AppData', 'Local', 'Temp', 'e331_cache')); os.makedirs(CACHE, exist_ok=True)
ZIEL = (52000, 19000, 7800); BILD = (1024, 1024, 512)
def felder_ao(F, P, N):
    """weiche Kontaktschatten aus den Formfeldern"""
    f = [t for t in F.teile if t.feld is not None and t.decke]; o = np.zeros(len(P)); g = 0
    for d, w in ((.012, 1.), (.030, .8), (.065, .6)):
        Q = P+N*d; D = np.full(len(P), 1e9)
        for t in f: lo, hi = A(t.box[0])-.07, A(t.box[1])+.07; m = ((Q > lo) & (Q < hi)).all(1); D[m] = np.minimum(D[m], stueck(t.feld, Q[m])) if m.any() else D[m]
        o += w*np.clip((d-D)/d, 0, 1.2); g += w
    b = st(P[:, 1], .0, .12)*.12+.88; return np.clip(1-o/g, .25, 1)*b
def formen(name):
    """volle Netze aller Teile (einmal je Figur)"""
    F = Figur(name, dict(MASSE[name])); aus = []; f = [t for t in F.teile if t.feld is not None and t.decke]
    for t in F.teile:
        if t.netz is not None: P, N, T = t.netz
        else:
            P, T = flaechennetz(t.feld, *t.box, t.h)
            weg = np.zeros(len(P), bool)
            for u in f:
                if u is t or t.starr: continue
                m = ((P > A(u.box[0])) & (P < A(u.box[1]))).all(1)
                if m.any(): weg[np.flatnonzero(m)] |= u.feld(P[m]) < -(t.raus+.004)
            T = T[~weg[T].all(1)]
        P, T, _ = saeubern(P, T); aus.append((P, T))
    return F, aus
def gew(F, t, P, T, runden):
    W = t.gew(P) if callable(t.gew) else (np.eye(F.s.n)[[F.s.ix[t.gew]]*len(P)] if t.gew in F.s.ix else F.s.gewichte(P, t.gew))
    if t.starr: W = np.tile(W.mean(0), (len(P), 1))
    elif t.feld is not None and t.gew != 'kopf': W = glaetten(W, T, runden)
    return W
def netz(name, lod):
    F, S = formen(name); n = A([len(T) for _, T in S], float); fest = A([t.netz is not None for t in F.teile]); an = A([t.anteil for t in F.teile]); O = []
    if lod == 0: frei = ZIEL[0]-n[fest].sum(); gewicht = n*an*~fest; ziel = np.where(fest, n, np.minimum(n, gewicht/gewicht.sum()*frei*1.0))
    else:
        klein = A([t.dichte < 1 and t.netz is not None for t in F.teile]); g = np.where(fest, n*1.5, n*an); g = np.where(klein, g*(.5 if lod == 1 else 0), g); ziel = np.maximum(g/g.sum()*ZIEL[lod], 0)
    weg = {'Knopf', 'Oese', 'Schnur', 'Schleife', 'Clip', 'Bundknopf'} if lod == 2 else set(); k = 0; P_, N_, T_, W_, I_, D_ = [], [], [], [], [], []
    for i, (t, (P, T)) in enumerate(zip(F.teile, S)):
        if ziel[i] < 6 or any(t.name.startswith(w) for w in weg): continue
        P, T = verringern(P, T, int(max(ziel[i], 24))) if ziel[i] < len(T) else (P, T); P, T, u = saeubern(P, T)
        N = grad(t.feld, P, .0014) if t.feld is not None else None
        if N is None: N = t.netz[1][u] if len(P) == len(t.netz[0]) else eckennormalen(P, T)
        e = eckennormalen(P, T); f = (N*e).sum(1) < .2; N[f] = e[f]; X = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); X = X/np.maximum(laenge(X), 1e-12)[:, None]
        for _ in range(20):                                 # nach dem Vereinfachen darf keine Ecknormale gegen ihre Flaeche zeigen
            s_ = (N[T]*X[:, None]).sum(-1); q = s_.max(1) < .02
            if not q.any(): break
            Z = np.zeros_like(N); np.add.at(Z, T[q].ravel(), np.repeat(X[q], 3, 0)); i_ = laenge(Z) > 0; N[i_] = N[i_]+.6*Z[i_]; N[i_] /= np.maximum(laenge(N[i_]), 1e-9)[:, None]
        W = gew(F, t, P, T, (5, 3, 1)[lod]); P_.append(P); N_.append(N); T_.append(T+k); W_.append(W); I_.append(np.full(len(T), i)); D_.append(np.full(len(T), t.dichte)); k += len(P)
    P, N, T, W, I, D = map(np.concatenate, (P_, N_, T_, W_, I_, D_)); return F, P, N, T, W, I, D
def fertig(name, lod, schnell=False):
    t0 = time.time(); F, P, N, T, W, I, D = netz(name, lod); t1 = time.time(); n = BILD[lod] if not schnell else 768; Q = P.copy()
    for i, t in enumerate(F.teile):
        if t.backlage is not None and (I == i).any(): j = np.unique(T[I == i]); Q[j] = t.backlage(P[j])
    U = auffalten(Q, T, D, 2.5/n, I); t2 = time.time()
    g = laenge(np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]])); gu = np.abs(np.cross(U[:, 1]-U[:, 0], U[:, 2]-U[:, 0])); s = np.sqrt(np.maximum(g, 1e-12)/np.maximum(gu, 1e-12))/n; AO = glaetten(felder_ao(F, P, N)[:, None], T, (8, 4, 1)[lod])[:, 0]; starr = np.unique(T[np.isin(I, [i for i, t in enumerate(F.teile) if t.name.startswith('Lid')])]); AO[starr] = 1; bilder, fuell = backen(Q, N, T, U, I, AO, {i: t.farbe for i, t in enumerate(F.teile)}, n, np.clip(s, 2e-4, .02))
    o, UV, T2 = ecken_trennen(T, U); J, G = vier(W); r = dict(P=P[o], N=N[o], T=T2, UV=UV, J=J[o], G=G[o], teil=I, namen=[t.name for t in F.teile], bilder=bilder, mund=None); r['Tg'] = tangenten(r['P'], r['N'], UV, T2); print(f'{name} lod{lod}: {len(T)} Dreiecke, {len(o)} Punkte, Atlas {fuell:.2f}, Texel {np.median(s)*1000:.1f} mm, Netz {t1-t0:.0f}s UV {t2-t1:.0f}s Backen {time.time()-t2:.0f}s', flush=True); return F, r
def schreiben(F, r, lod, clips=None, pfad=None):
    s = F.s; g = Glb('Dorfbewohner'); D = g.d['nodes']; g.material('Bewohner', r['bilder'])
    for i, n in enumerate(s.namen): D.append(dict(name=n, translation=[float(x) for x in s.ruhe[i]-(s.ruhe[s.eltern[i]] if s.eltern[i] >= 0 else 0)]))
    for i, e in enumerate(s.eltern):
        if e >= 0: D[e].setdefault('children', []).append(i)
    for q, n in SEITEN: p, R = s.griff[n]; H, Rh = s.__dict__[f'hand{n}']; D.append(dict(name=f'Griff_{n}', translation=[float(x) for x in Rh@p], rotation=[float(x) for x in aus(Rh@R)])); D[s.ix[f'Hand_{n}']]['children'].append(len(D)-1)
    ibm = np.tile(np.eye(4), (s.n, 1, 1)); ibm[:, 3, :3] = -s.ruhe; g.d['skins'] = [dict(joints=list(range(s.n)), inverseBindMatrices=g.acc(ibm.reshape(-1, 16), 'MAT4'), skeleton=0)]
    m = g.netz('Bewohner', r['P'], r['N'], r['UV'], r['Tg'], r['T'], dict(JOINTS_0=g.acc(r['J'], 'VEC4', 'H', 34962), WEIGHTS_0=g.acc(r['G'], 'VEC4', ziel=34962))); D.append(dict(name=F.name, children=[0, len(D)+1])); D.append(dict(name='Koerper', mesh=m, skin=0)); g.d['scenes'][0]['nodes'] = [len(D)-2]
    if clips: clips(g, s, D)
    pfad = pfad or os.path.join(HIER, f'{F.name}_lod{lod}.glb'); g.ab(pfad); print(pfad, os.path.getsize(pfad)//1024, 'KB', flush=True)
def clips_rechnen(name, r):
    """loest die Sitzhoehen am LOD0-Netz und rechnet alle Clips; Ergebnis gilt fuer alle Stufen"""
    F = Figur.__new__(Figur); F = Figur(name, dict(MASSE[name])); s = F.s; sitz_loesen(s, r); D = {}
    for c, (f, dauer, fps, loop, *_ ) in CLIPS.items():
        n = bilderzahl(c); H = [rechne(s, c, i/n if (i < n or not loop) else 0.) for i in range(n+1)]; fe = max(h.fehler for h in H); q = A([[aus(h.R[i]) for i in range(s.n)] for h in H]); tr = A([[h.t]+[h.v[k] for k in VERSCHOBEN[1:]] for h in H]); gp = A([[h.griff[k][0] for k in 'LR'] for h in H]); gq = A([[aus(h.griff[k][1]) for k in 'LR'] for h in H]); D[c] = dict(q=q, t=tr, gp=gp, gq=gq); sp = np.linalg.norm(tr[1:, 0]-tr[:-1, 0], axis=1).max()*fps
        i = int(np.argmax([h.fehler for h in H])); print(f'  {name} {c}: {H[i].wer} {fe*1000:.0f} mm ausser Reichweite bei {i/n*dauer:.2f} s') if fe > 1e-3 else None
    D['masse'] = {k: s.m[k] for k in ('sitz_bank', 'sitz_boot')}; pickle.dump(D, open(os.path.join(CACHE, f'{name}_clips.pkl'), 'wb')); print(name, D['masse'], flush=True); return D
VERSCHOBEN = ['Huefte', 'Kiefer', 'Mund_L', 'Mund_R', 'Braue_L', 'Braue_R']
def clips_schreiben(D):
    def f(g, s, K):
        g.d['animations'] = []; ix = {k['name']: i for i, k in enumerate(K)}
        for c, (_, dauer, fps, loop, *_r) in CLIPS.items():
            d = D[c]; n = len(d['q']); ti = g.acc(np.arange(n)/(n-1)*dauer, 'SCALAR'); t2 = g.acc(A([0, dauer]), 'SCALAR'); ch, sa = [], []
            def spur(k, pfad, w):
                if pfad == 'rotation':
                    w = w.copy()
                    for j in range(1, n): w[j] *= 1 if w[j]@w[j-1] >= 0 else -1
                fest = np.abs(w-w[0]).max() < 1e-5; sa.append(dict(input=t2 if fest else ti, output=g.acc(w[[0, 0]] if fest else w, 'VEC4' if pfad == 'rotation' else 'VEC3'), interpolation='LINEAR')); ch.append(dict(sampler=len(sa)-1, target=dict(node=k, path=pfad)))
            for i in range(1, s.n): spur(i, 'rotation', d['q'][:, i])
            for j, k in enumerate(VERSCHOBEN): i = s.ix[k]; spur(i, 'translation', s.ruhe[i]-s.ruhe[s.eltern[i]]+d['t'][:, j])
            for j, k in enumerate('LR'): spur(ix[f'Griff_{k}'], 'translation', A([s.__dict__[f'hand{k}'][1]@p for p in d['gp'][:, j]])); spur(ix[f'Griff_{k}'], 'rotation', A([aus(s.__dict__[f'hand{k}'][1]@qR(q)) for q in d['gq'][:, j]]))
            g.d['animations'].append(dict(name=c, channels=ch, samplers=sa))
    return f
if __name__ == '__main__':
    a = sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else sys.argv[1:]; name = a[0]; lade = lambda l: pickle.load(open(os.path.join(CACHE, f'{name}_{l}.pkl'), 'rb')); P0 = lambda l: os.path.join(CACHE, f'{name}_{l}.pkl')
    if a[1] == 'anim': stufen = [l for l in (0, 1, 2) if os.path.exists(P0(l))] if len(a) < 3 else [int(a[2])]
    else:
        stufen = [int(a[1])]; F, r = fertig(name, stufen[0], '--schnell' in a); pickle.dump(r, open(P0(stufen[0]), 'wb'))
    cp = os.path.join(CACHE, f'{name}_clips.pkl'); D = clips_rechnen(name, lade(0)) if a[1] == 'anim' or stufen == [0] else pickle.load(open(cp, 'rb')); F = Figur(name, dict(MASSE[name]))
    for l in stufen: schreiben(F, lade(l), l, clips_schreiben(D))
