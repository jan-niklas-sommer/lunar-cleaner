"""Prueft alle Dorfmodelle. python -B pruefen.py [filter ...] -> daten/pruefung.json
Netz: endlich, nicht entartet, keine doppelten Dreiecke, Z-Fighting, schwebende Teile, UV, Tangenten, Texturpfade. Vertrag: Root, Anker in allen Stufen gleich,
Frostknoten deckungsgleich zu den Ankern. Kollision: Modell durch Koerper gedeckt, Moebel ueberschneiden sich nicht, Tuerschwenk frei, Raeume mit Radius 0,35 m erreichbar."""
import concurrent.futures as cf, sys, warnings; warnings.filterwarnings('ignore')
from dorfkit import *
from geo import np, load, acc, paths, matrizen, welt, grenzen
from modellpruefung import huelle, flimmern, lose
from plan import proben
from kollision import in_kasten, in_rund, dreh
RS = .35; DAT = os.path.join(HIER, 'daten'); DREI = ('Hocker', 'Tisch', 'Bett', 'Sessel', 'Kueche', 'Regal', 'Kiste', 'Fass', 'Kamin_innen', 'Webstuhl', 'Holz', 'Heu', 'Leiter', 'Box', 'Topf', 'Backofen')
NUR_PFOSTEN = ('waescheleine', 'steg', 'handkarren', 'wegweiser', 'vogelhaus', 'hackklotz', 'holzlager')          # Schilder, Tuecher, Seile und lose Scheite bewusst ohne Koerper
def pfad(k, o, l, frost=False): return os.path.join(HIER, o, f'{k}{"_frost" if frost else ""}_lod{l}.glb')
def uv(D, B, p):
    F = []
    for M in D['meshes']:
        for q in M['primitives']:
            m = D['materials'][q['material']]; at = q['attributes']; I = acc(D, B, q['indices']).astype(int).reshape(-1, 3); P = acc(D, B, at['POSITION']).astype(float); N = acc(D, B, at['NORMAL']).astype(float)
            if I.max() >= len(P) or not np.isfinite(P).all() or not np.isfinite(N).all(): F.append('Netzdaten '+m['name'])
            if np.abs(np.linalg.norm(N, axis=1)-1).max() > 2e-3: F.append('Normale '+m['name'])
            if 'baseColorTexture' not in m['pbrMetallicRoughness']: continue
            if not {'TEXCOORD_0', 'TANGENT'} <= set(at): F.append('UV fehlt '+m['name']); continue
            u, t = acc(D, B, at['TEXCOORD_0']).astype(float), acc(D, B, at['TANGENT']).astype(float)
            if not np.isfinite(u).all() or np.abs(np.linalg.norm(t[:, :3], axis=1)-1).max() > 1e-3 or not np.isin(t[:, 3], (-1, 1)).all() or np.abs((t[:, :3]*N).sum(1)).max() > 2e-3: F.append('UV/Tangente '+m['name'])
            U = u[I]; e = (U[:, 1, 0]-U[:, 0, 0])*(U[:, 2, 1]-U[:, 0, 1])-(U[:, 2, 0]-U[:, 0, 0])*(U[:, 1, 1]-U[:, 0, 1]); T = P[I]; A = np.linalg.norm(np.cross(T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]), axis=1); k = (np.abs(e) < 1e-10) & (A > 1e-5)
            if A[k].sum() > .004*A.sum(): F.append(f'entartete UV {m["name"]} {A[k].sum()/A.sum():.3f}')
            if not {'normalTexture', 'occlusionTexture'} <= set(m) or 'metallicRoughnessTexture' not in m['pbrMetallicRoughness']: F.append('PBR unvollstaendig '+m['name'])
    for i in D.get('images', []):
        if not os.path.exists(os.path.normpath(os.path.join(os.path.dirname(p), i['uri']))): F.append('Textur fehlt '+i['uri'])
    return F
def tuerpruefung(k, J, g):
    F = []; M = proben(g, -.2, 3.2, lambda p: any(n in p for n in J['tueren']), 700); Fr = g.replace('_lod0', '_frost_lod0')
    if os.path.exists(Fr): M = np.concatenate([M, proben(Fr, -.2, 3.2, lambda p: False, 500)])
    for n, t in J['tueren'].items():
        p = np.array(t['gelenk']); a0, a1, h0, h1 = t['blatt']; s = -1 if a0 < -1e-6 else 1; eng = 0; wo = []
        Q = M[np.hypot(M[:, 0]-p[0], M[:, 2]-p[2]) < max(-a0, a1)+.1]
        for w in np.linspace(t['geschlossen'], t['offen'], 31):
            L = dreh(Q-p, -w); b = L[:, 0]*s; h = (b > .06) & (b < max(-a0, a1)-.005) & (np.abs(L[:, 2]) < .040) & (L[:, 1] > .015) & (L[:, 1] < h1-.005)
            if h.sum() > eng: eng = int(h.sum()); wo = Q[h].mean(0).round(2).tolist()+[round(float(w))]
        if eng > 3: F.append(f'{n}: Schwenk trifft {eng} Punkte bei {wo}')
    return F
def begehbar(k, J, g, F):
    K = J['kaesten']; R = J['zylinder']; b = np.array([v for v in K.values()]); lo, hi = b[:, [0, 4]].min(0)-2.2, b[:, [1, 5]].max(0)+2.2; s = .06; gx = np.arange(lo[0], hi[0], s); gz = np.arange(lo[1], hi[1], s); X_, Z_ = np.meshgrid(gx, gz); G = np.stack([X_.ravel(), np.zeros(X_.size), Z_.ravel()], 1); W = {}
    bo = max((v[3] for n, v in K.items() if n.startswith('Boden')), default=0); zu = np.zeros(len(G), bool)                       # Bodenplatten und Stufen (<= 0,36 m) sind Trittflaechen
    for n, v in K.items():
        if v[3] > .47 and v[2] < 1.7+bo: zu |= np.hypot(np.maximum(np.maximum(v[0]-G[:, 0], G[:, 0]-v[1]), 0), np.maximum(np.maximum(v[4]-G[:, 2], G[:, 2]-v[5]), 0)) < RS
    for x, z, r, y0, y1 in R.values(): zu |= np.hypot(G[:, 0]-x, G[:, 2]-z) < r+RS
    for t in J['tueren'].values():
        L = dreh(G-np.array(t['gelenk']), -t['offen']); a0, a1 = t['blatt'][:2]; zu |= np.hypot(np.maximum(np.maximum(a0-L[:, 0], L[:, 0]-a1), 0), np.maximum(np.abs(L[:, 2])-.045, 0)) < RS
    hoehe_ = np.zeros(len(G))
    for n, v in K.items():
        if v[3] <= .47: hoehe_[in_kasten(np.c_[G[:, 0], np.full(len(G), v[3]-.01), G[:, 2]], v)] = np.maximum(hoehe_[in_kasten(np.c_[G[:, 0], np.full(len(G), v[3]-.01), G[:, 2]], v)], v[3])
    fr = ~zu.reshape(X_.shape); H = hoehe_.reshape(X_.shape); E = np.zeros_like(fr); E[1, :] = fr[1, :]
    while True:
        N = E.copy(); N[1:] |= E[:-1] & (np.abs(H[1:]-H[:-1]) <= .35); N[:-1] |= E[1:] & (np.abs(H[1:]-H[:-1]) <= .35); N[:, 1:] |= E[:, :-1] & (np.abs(H[:, 1:]-H[:, :-1]) <= .35); N[:, :-1] |= E[:, 1:] & (np.abs(H[:, 1:]-H[:, :-1]) <= .35); N &= fr
        if (N == E).all(): break
        E = N
    for n, p in J['ziele'].items(): W[n] = bool(E[np.abs(gz-p[2]).argmin(), np.abs(gx-p[0]).argmin()]); F += [] if W[n] else ['Weg versperrt: '+n]
    return W, (gx, gz, E, H)
def eins(j):
    k, o = j; J = json.load(open(os.path.join(DAT, k+'.json'), encoding='utf-8')); F = []; dr = []; fr = []; an = []; g = pfad(k, o, 0)
    for l in range(3):
        for frost in (False, True):
            p = pfad(k, o, l, frost); D, B = load(p); t = f'{"Frost " if frost else ""}LOD{l}'; F += [t+' '+x for x in uv(D, B, p)]; e, dp, of = huelle(D, B)
            if e: F.append(f'{t} {e} entartete Dreiecke')
            if dp: F.append(f'{t} {dp} doppelte Dreiecke')
            N = {n['name']: n for n in D['nodes']}
            if len(N) != len(D['nodes']): F.append(t+' Knotennamen doppelt')
            r = D['nodes'][D['scenes'][0]['nodes'][0]]
            if len(D['scenes'][0]['nodes']) != 1 or r['name'] != 'Root' or any(q in r for q in ('translation', 'rotation', 'scale')) and any(abs(v) > 1e-9 for v in r.get('translation', [0])): F.append(t+' Root')
            (fr if frost else dr).append(sum(D['accessors'][q['indices']]['count']//3 for n in D['nodes'] if 'mesh' in n for q in D['meshes'][n['mesh']]['primitives']))
            F += [f'{t} Frostname {n}' for n, x in N.items() if x.get('extras', {}).get('frost') and not n.startswith(('Frost_', 'Eiszapfen_'))]
            if not frost: an.append({n: (x.get('translation'), x.get('rotation'), json.dumps(x.get('extras'), sort_keys=True)) for n, x in N.items() if x.get('extras', {}).get('art') in ('anker', 'tuer')})
            else:
                for n, x in N.items():
                    if 'mesh' in x and n != 'Root':
                        a = an[l].get(n)
                        if not a: F.append(f'{t} ohne Anker {n}'); continue
                        if a[0] != x.get('translation') or a[1] != x.get('rotation'): F.append(f'{t} versetzt {n}')
                leer = [n for n in an[l] if n.startswith(('Frost_', 'Eiszapfen_')) or '_Frost_' in n or '_Eiszapfen_' in n]; leer = [n for n in leer if n not in N or 'mesh' not in N[n]]; F += [f'{t} Frostknoten leer {leer[:3]}'] if leer else []
    if not an[0] == an[1] == an[2]: F.append('Anker je LOD verschieden')
    if not (dr[0] > dr[1]*1.1 and (dr[1] > dr[2]*1.1 or dr[0] < 1500)): F.append(f'LOD-Abstufung {dr}')
    L = welt(g); gross = o != 'details'; tol, fl = (.004, 2e-3) if gross else (.0012, 1e-4); z = flimmern(L, tol, fl); F += [f'Z-Fighting {len(z)} Stellen'] if z else []; zl = [[*q, round(float(v[0])*1e4, 1), round(float(v[1])*1e3, 2)] for q, v in sorted(z.items(), key=lambda x: -x[1][0])][:8]
    Lf = welt(pfad(k, o, 0, True)); z2 = flimmern([x for x in L if x[1].split('_')[0] not in ('x',)]+Lf, tol, fl); z2 = {q: v for q, v in z2.items() if 'Snow' in q[:2] or 'Ice' in q[:2]}; F += [f'Frost Z-Fighting {len(z2)}'] if z2 else []; zl += [[*q, round(float(v[0])*1e4, 1), round(float(v[1])*1e3, 2)] for q, v in list(z2.items())[:4]]
    s = [q for q in lose(*load(g), .006 if gross else .012 if k == 'holzlager' else .004) if q[3] > .006 and not q[0][-1].startswith('Rauch') and q[4] > .12]; F += [f'schwebend {len(s)}'] if s else []
    lo, hi = grenzen(L); F += tuerpruefung(k, J, g); K = J['kaesten']; R = J['zylinder']
    # Moebel ueberschneiden sich nicht
    M = [(n, v) for n, v in K.items() if n.strip('_').startswith(DREI)]+[(n, [v[0]-v[2]*.9, v[0]+v[2]*.9, v[3], v[4], v[1]-v[2]*.9, v[1]+v[2]*.9]) for n, v in R.items() if n.strip('_').startswith(DREI)]; Wd = [(n, v) for n, v in K.items() if n.startswith('Wand')]
    for i, (n, a) in enumerate(M):
        for q, b in M[i+1:]+Wd:
            u = [min(a[2*c+1], b[2*c+1])-max(a[2*c], b[2*c]) for c in range(3)]
            if min(u) > .06 and not (q.startswith('Wand') and 'Kamin' in n): F.append(f'{n} schneidet {q} {np.round(u, 2).tolist()}')
    W, plan_ = begehbar(k, J, g, F) if J['ziele'] else ({}, None); y = max((v[3] for n, v in K.items() if n.startswith('Boden')), default=0.)
    P = proben(g, y+.15, y+1.65, lambda p: any(n in p for n in J['tueren']) or 'Lampe' in p or 'Laterne' in p, 500); d = np.zeros(len(P), bool)
    for v in K.values(): d |= in_kasten(P, (v[0], v[1], -9, 99, v[4], v[5]), .20 if gross else .12)
    for v in R.values(): d |= in_rund(P, (*v[:3], -9, 99), .14)
    q = len(P[~d])/max(1, len(P)); wo = []
    if q > .012 and k not in NUR_PFOSTEN: c, m = np.unique(np.round(P[~d][:, [0, 2]]*2)/2, axis=0, return_counts=True); wo = [(a.tolist(), int(b)) for a, b in sorted(zip(c, m), key=lambda t: -t[1])[:4]]; F.append(f'ohne Collider {q:.3f} {wo}')
    return k, dict(ordner=o, dreiecke=dr, dreiecke_frost=fr, huelle=[lo.round(3).tolist(), hi.round(3).tolist()], anker=len(an[0]), eiszapfen=sum('Eiszapfen_' in n for n in an[0]), ohne_collider=round(q, 4), wege=W, flimmern=zl, schwebend=[str(x) for x in s[:6]], fehler=F)
if __name__ == '__main__':
    A = sys.argv[1:]; N = [(f[:-5], json.load(open(os.path.join(DAT, f), encoding='utf-8'))['ordner']) for f in sorted(os.listdir(DAT)) if f.endswith('.json') and f != 'pruefung.json']; N = [n for n in N if not A or any(a in n[0] for a in A)]; N.sort(key=lambda n: n[1] == 'details'); p = os.path.join(DAT, 'pruefung.json'); alt = json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}
    with cf.ProcessPoolExecutor(min(6, len(N))) as ex:
        for k, r in ex.map(eins, N): alt[k] = r; print('ok    ' if not r['fehler'] else 'FEHLER', k, r['dreiecke'], r['dreiecke_frost'], 'Anker', r['anker'], *r['fehler'][:12], *(r['flimmern'][:5] if r['flimmern'] else ()), *r['schwebend'][:5], flush=True)
    json.dump({k: alt[k] for k in sorted(alt)}, open(p, 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False); print('Fehler gesamt:', sum(bool(v['fehler']) for v in alt.values()))
