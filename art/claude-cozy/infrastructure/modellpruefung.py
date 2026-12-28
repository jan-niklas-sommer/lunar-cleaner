"""E240-Pruefung an den fertigen GLBs. python -B modellpruefung.py [gruppe/name ...]   (laeuft parallel, schreibt review/pruefung.json)
Vertrag: Anker, Hierarchie, Transformationen, Skins, COL-Netze, Clips gegen art/infrastructure. Geometrie: endlich, nicht entartet,
keine doppelten Dreiecke, geschlossene Huellen je Knoten, Z-Fighting, schwebende Teile, Gelenk- und Zonenfreigang, LOD-Abstufung."""
import hashlib, re, sys, concurrent.futures as cf
from geo import *
from cozykit import ALT, HERE
MODELLE = {**{f'robots/{n}': ('robots/%s_lod{}.glb' % n, 'robots/%s_lod{}.glb' % n) for n in ('kleiner_roboter', 'grosser_roboter')}, 'robots/helper': ('robots/helper_lod{}.glb', 'robots/helper_lod0.glb'),
 **{f'supply/{n}': (f'supply/{n}_lod{{}}.glb',)*2 for n in ('gasanschluss', 'pipeline', 'pipe', 'coupling', 'pipe_support', 'solarzelle', 'speicher', 'gasfeld')},
 **{f'player/{n}': (f'player/{n}_lod{{}}.glb', f'player/models/{n}_lod{{}}.glb') for n in ('host', 'guest', 'host_seated', 'guest_seated')}, **{f'equipment/{n}': (f'equipment/{n}_lod{{}}.glb',)*2 for n in ('hand_l', 'hand_r', 'jetpack')},
 **{f'workshop/workshop_{n}': (f'workshop/workshop_{n}_lod{{}}.glb',)*2 for n in ('left', 'right')}, **{f'hangar/hangar_{n}': (f'hangar/hangar_{n}{{}}.glb',)*2 for n in ('left', 'right', 'rear_left', 'rear_right')}, 'base/homebase': ('base/models/homebase_lod{}.glb',)*2}
def datei(k, l, alt=False): p = MODELLE[k][alt]; return os.path.join(ALT if alt else HERE, p.format(('' if l == 0 else f'_lod{l}') if 'hangar' in k else l))
def vertrag(neu, alt):
    d, b = neu; o, c = alt; P, Q = paths(d), paths(o); N = {v: k for k, v in P.items()}; F = []; z = dict(anker=0, skins=0, col=0, netze=0, clips=0)
    for i, p in Q.items():
        n = o['nodes'][i]; col = n['name'].startswith('COL_')
        if 'mesh' in n and 'skin' not in n and not col and p not in N: continue          # sichtbares Altnetz, wird ersetzt
        if p not in N: F.append(f'fehlt: {p}'); continue
        e = d['nodes'][N[p]]
        for k in ('translation', 'rotation', 'scale'):
            if n.get(k) != e.get(k): F.append(f'{k} geaendert: {p}')
        if 'mesh' not in n: z['anker'] += 1; continue
        if 'mesh' not in e: continue                                                     # Torsektion: Knoten bleibt, Form neu
        for x, y in zip(o['meshes'][n['mesh']]['primitives'], d['meshes'][e['mesh']]['primitives'], strict=True):
            for k, v in y['attributes'].items():
                if not np.array_equal(acc(d, b, v), acc(o, c, x['attributes'][k])): F.append(f'{k} geaendert: {p}')
            if not np.array_equal(acc(d, b, y['indices']), acc(o, c, x['indices'])): F.append(f'Index geaendert: {p}')
        z['col' if col else 'skins' if 'skin' in n else 'netze'] += 1
        if 'skin' in n:
            s, t = o['skins'][n['skin']], d['skins'][e['skin']]
            if [Q[j] for j in s['joints']] != [P[j] for j in t['joints']] or not np.array_equal(acc(o, c, s['inverseBindMatrices']), acc(d, b, t['inverseBindMatrices'])): F.append(f'Skin geaendert: {p}')
            g = acc(d, b, d['meshes'][e['mesh']]['primitives'][0]['attributes']['WEIGHTS_0'])
            if abs(g.sum(1)-1).max() > 1e-5: F.append(f'Gewichte: {p}')
    A = {a['name']: a for a in d.get('animations', [])}
    for a in o.get('animations', []):
        x = {(Q[q['target']['node']], q['target']['path']): a['samplers'][q['sampler']] for q in a['channels']}; y = {(P[q['target']['node']], q['target']['path']): A[a['name']]['samplers'][q['sampler']] for q in A[a['name']]['channels']} if a['name'] in A else {}
        if set(x) != set(y) or any(not np.array_equal(acc(o, c, x[k][u]), acc(d, b, y[k][u])) for k in x for u in ('input', 'output')): F.append('Clip geaendert: '+a['name'])
        z['clips'] += 1
    return F, z
def huelle(d, b):
    """entartet, doppelt, offene Kanten je Knotennetz (Kante muss gleich oft in beide Richtungen laufen)"""
    ent = dop = 0; offen = {}
    for i, n in enumerate(d['nodes']):
        if 'mesh' not in n or 'skin' in n: continue
        T = []
        for p in d['meshes'][n['mesh']]['primitives']: v = acc(d, b, p['attributes']['POSITION']); assert np.isfinite(v).all() and np.isfinite(acc(d, b, p['attributes']['NORMAL'])).all(); T.append(v[acc(d, b, p['indices']).astype(int)].reshape(-1, 3, 3))
        T = np.concatenate(T).astype(float); ent += int((np.linalg.norm(np.cross(T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]), axis=1) < 1e-9).sum())
        q = np.round(T*2e4).astype(np.int64); _, k = np.unique(q.reshape(-1, 3), axis=0, return_inverse=True); k = k.reshape(-1, 3); s = np.sort(k, 1); s = s[(s[:, 0] != s[:, 1]) & (s[:, 1] != s[:, 2])]; dop += len(s)-len(np.unique(s, axis=0))
        E = np.concatenate([k[:, [0, 1]], k[:, [1, 2]], k[:, [2, 0]]]); E = E[E[:, 0] != E[:, 1]]; M = k.max()+1; h, c = np.unique(np.concatenate([E[:, 0]*M+E[:, 1], E[:, 1]*M+E[:, 0]]), return_inverse=True); g = np.bincount(c, np.r_[np.ones(len(E)), -np.ones(len(E))]); o = int((np.abs(g) > .5).sum()//2)
        if o: offen[n.get('name', '?')] = o
    return ent, dop, offen
def flimmern(L, tol, flaeche):
    """gleichgerichtete, fast koplanare, ueberlappende Flaechen verschiedener Farbe (Abstand < tol)"""
    M = {}; N = []; W = []; T = []
    for p, m, t in L:
        if m == 'collider_hidden': continue
        c = np.cross(t[:, 1]-t[:, 0], t[:, 2]-t[:, 0]); a = np.linalg.norm(c, axis=1); ok = a > flaeche*.4; T.append(t[ok]); N.append(c[ok]/a[ok, None]); W.append(np.full(ok.sum(), M.setdefault(m, len(M))))
    T, N, W = np.concatenate(T), np.concatenate(N), np.concatenate(W); D = (N*T[:, 0]).sum(1); nam = {v: k for k, v in M.items()}; R = {}
    key = np.round(N*12).astype(int); _, g = np.unique(key, axis=0, return_inverse=True); g = g.ravel(); o = np.lexsort((D, g)); o_g = g[o]; gr = np.flatnonzero(np.diff(np.r_[-1, o_g, -2])); tot = 0
    def clip(P, Q):
        for i in range(3):
            a, c = Q[i], Q[(i+1) % 3]; f = lambda p: (c[0]-a[0])*(p[1]-a[1])-(c[1]-a[1])*(p[0]-a[0]); S = []
            for k in range(len(P)):
                p, q = P[k-1], P[k]; x, y = f(p), f(q)
                if (x >= 0) != (y >= 0): s = x/(x-y); S.append((p[0]+(q[0]-p[0])*s, p[1]+(q[1]-p[1])*s))
                if y >= 0: S.append(q)
            P = S
            if len(P) < 3: return []
        return P
    lo3, hi3 = T.min(1), T.max(1); cache = {}
    def verdeckt(T, N, W, D, uv, ax, c, w, n0):
        """liegt der Punkt knapp vor der Flaeche im Inneren eines geschlossenen Koerpers (oder am Boden), ist nichts zu sehen"""
        p = np.zeros(3); p[uv], p[ax] = c, (max(w) if n0[ax] > 0 else min(w)); p = p+n0*(tol*.5+1e-5); k = tuple(np.round(p/tol/4).astype(int))
        if k in cache: return cache[k]
        inn = 0
        for r in (n0+.31*np.roll(n0, 1)+(.013, .027, .041), n0-.37*np.roll(n0, 2)+(.031, -.017, .023), n0+(.41, .29, -.33)):
            r = r/np.linalg.norm(r); dn = N@r; ok = abs(dn) > 1e-6; t = np.where(ok, (D-N@p)/np.where(ok, dn, 1), -1); m = np.flatnonzero((t > 1e-7) & (t < 12)); q = p+t[m, None]*r; m2 = ((q >= lo3[m]-1e-6) & (q <= hi3[m]+1e-6)).all(1); m, q = m[m2], q[m2]; tr = T[m]; h = np.ones(len(m), bool)
            for i in range(3): h &= (np.cross(tr[:, (i+1) % 3]-tr[:, i], q-tr[:, i])*N[m]).sum(1) >= -1e-12
            m = m[h]; inn += len(m) > 0 and dn[m[t[m].argmin()]] > 0
        cache[k] = inn >= 2; return cache[k]
    ar = lambda P: sum(P[i-1][0]*P[i][1]-P[i][0]*P[i-1][1] for i in range(len(P)))/2
    for a, e in zip(gr[:-1], gr[1:]):
        I = o[a:e]
        if len(I) < 2: continue
        d = D[I]; n0 = N[I[0]]; ax = int(abs(n0).argmax()); uv = [q for q in range(3) if q != ax]; t2 = T[I][:, :, uv]; lo, hi = t2.min(1), t2.max(1); ext = .02+tol
        for i in range(len(I)):
            j = np.arange(i+1, np.searchsorted(d, d[i]+ext, 'right'))
            if not len(j): continue
            j = j[(W[I[j]] != W[I[i]]) & (lo[j] < hi[i]).all(1) & (hi[j] > lo[i]).all(1) & ((N[I[j]]*N[I[i]]).sum(1) > .9996)]
            for k in j:
                P, Q = [tuple(x) for x in t2[i]], [tuple(x) for x in t2[k]]; P = P if ar(P) > 0 else P[::-1]; Q = Q if ar(Q) > 0 else Q[::-1]; s = clip(P, Q)
                if len(s) < 3 or ar(s) < flaeche: continue
                c = np.mean(s, 0); w = [(D[I[x]]-(N[I[x]][uv]*c).sum())/N[I[x]][ax] for x in (i, k)]; ab = abs(w[0]-w[1])*abs(n0[ax])
                if ab < tol and not verdeckt(T, N, W, D, uv, ax, c, w, n0): pt = [0.]*3; pt[uv[0]], pt[uv[1]], pt[ax] = *c, w[0]; q = tuple(sorted((nam[W[I[i]]], nam[W[I[k]]])))+tuple(np.round(pt, 1).tolist()); R.setdefault(q, [0, 9]); R[q][0] += ar(s); R[q][1] = min(R[q][1], ab)
    return R
def lose(d, b, nah):
    """zusammenhaengende Teile je Knotennetz bilden Inseln; Insel ohne Kontakt (Kasten + Punkt-/Flaechenabstand) = schwebend"""
    I = []
    for p, m, t in welt((d, b)):
        if m in ('collider_hidden',): continue
        q = np.round(t.reshape(-1, 3)*1e4).astype(np.int64); _, k = np.unique(q, axis=0, return_inverse=True); k = k.reshape(-1, 3); par = np.arange(k.max()+1)
        while True:
            lo = par[k].min(1); new = par.copy(); np.minimum.at(new, k.ravel(), np.repeat(lo, 3)); new = new[new]
            if (new == par).all(): break
            par = new
        r = par[k[:, 0]]
        for g in np.unique(r): I.append((p, m, t[r == g]))
    lo = np.array([t.reshape(-1, 3).min(0) for _, _, t in I])-nah; hi = np.array([t.reshape(-1, 3).max(0) for _, _, t in I])+nah; n = len(I); par = list(range(n))
    def f(x):
        while par[x] != x: par[x] = par[par[x]]; x = par[x]
        return x
    def beruehrt(a, c):
        A, B = I[a][2], I[c][2]; l, h = np.maximum(lo[a], lo[c]), np.minimum(hi[a], hi[c]); A = A[(A.min(1) <= h).all(1) & (A.max(1) >= l).all(1)]; B = B[(B.min(1) <= h).all(1) & (B.max(1) >= l).all(1)]
        if not len(A) or not len(B): return False
        def pk(T): u = [(1, 0, 0), (0, 1, 0), (0, 0, 1), (.5, .5, 0), (0, .5, .5), (.5, 0, .5), (1/3,)*3, (.6, .2, .2), (.2, .6, .2), (.2, .2, .6)]; return np.einsum('ij,njk->nik', np.array(u), T).reshape(-1, 3)
        for S, T in ((A, B), (B, A)):
            p = pk(S); p = p[(p >= l).all(1) & (p <= h).all(1)][:1500]; T = T[:2500]
            if not len(p): continue
            nn = np.cross(T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]); nn /= np.linalg.norm(nn, axis=1)[:, None]+1e-30
            for x in range(0, len(p), 300):
                v = p[x:x+300, None]-T[None, :, 0]; ds = (v*nn).sum(2); q = p[x:x+300, None]-ds[..., None]*nn; ins = np.ones(ds.shape, bool)
                for i in range(3): a_, b_ = T[:, i], T[:, (i+1) % 3]; e = b_-a_; ins &= (np.cross(e[None], q-a_[None])*nn).sum(2) >= -nah*np.linalg.norm(e, axis=1)
                if (ins & (abs(ds) < nah)).any(): return True
        # Strahlentest: Kanten von A durch Dreiecke von B und umgekehrt
        for S, T in ((A, B), (B, A)):
            o = np.concatenate([S[:, 0], S[:, 1], S[:, 2]])[:900]; dr = np.concatenate([S[:, 1]-S[:, 0], S[:, 2]-S[:, 1], S[:, 0]-S[:, 2]])[:900]; T = T[:1500]; e1, e2 = T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]
            for x in range(0, len(o), 200):
                D_ = dr[x:x+200, None]; h_ = np.cross(D_, e2[None]); det = (h_*e1).sum(2); det = np.where(abs(det) < 1e-14, np.nan, det); s = o[x:x+200, None]-T[None, :, 0]; u = (s*h_).sum(2)/det; q = np.cross(s, e1[None]); w = (D_*q).sum(2)/det; tt = (e2*q).sum(2)/det
                if ((u >= -1e-6) & (w >= -1e-6) & (u+w <= 1+1e-6) & (tt >= -1e-6) & (tt <= 1+1e-6)).any(): return True
        return False
    for a in range(n):
        for c in np.flatnonzero((lo[a+1:] <= hi[a]).all(1) & (hi[a+1:] >= lo[a]).all(1))+a+1:
            if f(a) != f(c) and beruehrt(a, c): par[f(a)] = f(c)
    G = {}
    for i in range(n): G.setdefault(f(i), []).append(i)
    ha = max(G.values(), key=lambda g: sum(len(I[i][2]) for i in g)); return [(I[g[0]][0].split('/')[-3:], sorted({I[i][1] for i in g}), np.round((lo[g].min(0)+hi[g].max(0))/2, 2).tolist(), float((hi[g].max(0)-lo[g].min(0)).max()-2*nah), float(lo[g].min(0)[1])) for g in G.values() if g is not ha]
def eins(k):
    F = []; out = dict(dateien={}); tri = []; gb = k.split('/')[0] in ('workshop', 'hangar', 'base')
    for l in range(3):
        p = datei(k, l); neu = load(p); f, z = vertrag(neu, load(datei(k, l, True))); F += [f'LOD{l} {x}' for x in f]; e, dp, of = huelle(*neu)
        if e: F.append(f'LOD{l} {e} entartete Dreiecke')
        if dp: F.append(f'LOD{l} {dp} doppelte Dreiecke')
        L = welt(neu); g = grenzen([x for x in L if x[1] != 'collider_hidden']); ga = grenzen([x for x in welt(load(datei(k, l, True))) if not x[1].startswith('collider')]); t = sum(len(x[2]) for x in L if x[1] != 'collider_hidden'); tri.append(t)
        out['dateien'][f'lod{l}'] = dict(pfad=os.path.relpath(p, os.path.dirname(HERE)).replace('\\', '/'), sha256=hashlib.sha256(open(p, 'rb').read()).hexdigest(), original_sha256=hashlib.sha256(open(datei(k, l, True), 'rb').read()).hexdigest(), dreiecke=t, original_dreiecke=sum(len(x[2]) for x in welt(load(datei(k, l, True))) if not x[1].startswith('collider')), kb=os.path.getsize(p)//1024, huelle=np.round(g, 3).tolist(), huelle_original=np.round(ga, 3).tolist(), vertrag=z, offene_kanten=sum(of.values()))
        if of and '--offen' in sys.argv: print(k, l, dict(sorted(of.items(), key=lambda q: -q[1])[:5]))
        if l == 0:
            r = flimmern(L, .004 if gb else .0012, 2e-3 if gb else 4e-6); out['paare'] = {}
            for q, v in r.items(): z_ = out['paare'].setdefault(q[0]+'/'+q[1], [0, 0., []]); z_[0] += 1; z_[1] = round(z_[1]+v[0]*1e4, 1); z_[2] = z_[2] if len(z_[2]) > 2 else z_[2]+[q[2:]]
            out['flimmern'] = [[*q, round(float(v[0])*1e4, 2), round(float(v[1])*1e3, 2)] for q, v in sorted(r.items(), key=lambda x: -x[1][0])][:12]; F += [f'Z-Fighting {len(r)} Stellen'] if r else []
            s = [q for q in lose(*neu, .006 if gb else .012 if 'grosser' in k else .004) if not ((gb and q[4] < .15) or 'gasfeld' in k or q[3] < .006)]; out['schwebend'] = [str(x) for x in s][:12]; out['schwebend_n'] = len(s)
    if not (tri[0] > tri[1]*1.2 and tri[1] > tri[2]*1.2): F.append(f'LOD-Abstufung {tri}')
    out['fehler'] = F; return k, out
if __name__ == '__main__':
    W = [a for a in sys.argv[1:] if not a.startswith('--')] or list(MODELLE); A = {}
    with cf.ProcessPoolExecutor(min(6, len(W))) as ex:
        for k, o in ex.map(eins, sorted(W, key=lambda q: q.split('/')[0] not in ('workshop', 'hangar', 'base'))): A[k] = o; print(('ok    ' if not o['fehler'] else 'FEHLER'), k, [v['dreiecke'] for v in o['dateien'].values()], 'offen', [v['offene_kanten'] for v in o['dateien'].values()], *o['fehler'][:6], '| schwebend', o['schwebend_n'], *o['schwebend'][:4], '| flimmern', *o['flimmern'][:4])
    if '--paare' in sys.argv:
        for k, o in A.items(): print(k, o['paare'])
    p = os.path.join(HERE, 'review', 'pruefung.json'); os.makedirs(os.path.dirname(p), exist_ok=True); alt = json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}; alt.update(A); json.dump({k: alt[k] for k in sorted(alt)}, open(p, 'w', encoding='utf-8'), indent=1, ensure_ascii=False)
