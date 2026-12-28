"""Prueft alle 44 Naturmodelle in drei Stufen und schreibt manifest.json. python -B pruefen.py [filter ...] [--gleich]
Netz: endlich, nicht entartet, keine doppelten Dreiecke, UV/Tangenten/Texturen, Z-Fighting, schwebende Teile, Umlauf. Vertrag: Dateiname, Wurzel 'Ground' in der Bodenmitte, Hoehe und Radius des freigegebenen Originals."""
import concurrent.futures as cf, hashlib, time, warnings; warnings.filterwarnings('ignore')
from bauen import *
from geo import np, load, acc, welt, grenzen
from modellpruefung import huelle, flimmern, lose
q = open(os.path.join(CO, 'villages', 'pruefen.py'), encoding='utf-8').read(); exec(q[q.index('def uv('):q.index('def tuerpruefung')])
datei = lambda k, l: os.path.join(HIER, *k.split('/'))+f'_lod{l}.glb'; sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest(); KRONE = lambda k: k.startswith(('trees/', 'conifers/'))
def anker(P):
    """drei Eiszapfenpunkte: je Drittel des Umfangs ein tiefer, weit aussen liegender Kronenpunkt"""
    w = np.arctan2(P[:, 2], P[:, 0]); r = np.hypot(P[:, 0], P[:, 2]); A = []
    for a in (.25, 2.25, 4.3): d = np.abs((w-a+math.pi) % TAU-math.pi); s = P[:, 1]*1.0-r*1.2+d*.8*r.max(); s[(d > .75) | (P[:, 1] < P[:, 1].max()*.18)] = 1e9; A.append([round(float(v), 3) for v in P[int(np.argmin(s))]])
    return A
def eins(k):
    t0 = time.time(); F = []; dr = []; M = []; AN = {}; H, R = original(k); fl = []; sl = []
    for l in range(3):
        p = datei(k, l); D, B = load(p); t = f'LOD{l} '; F += [t+x for x in uv(D, B, p)]; e, dp, _ = huelle(D, B); F += [t+f'{e} entartet'] if e else []; F += [t+f'{dp} doppelte Dreiecke'] if dp else []
        w = D['scenes'][0]['nodes']; r = D['nodes'][w[0]]; F += [t+'Wurzel'] if len(w) != 1 or r['name'] != 'Ground' or any(abs(v) > 0 for v in r.get('translation', [0])) or 'rotation' in r or 'scale' in r else []
        L = welt(p); dr.append(sum(len(x[2]) for x in L)); P = np.concatenate([x[2].reshape(-1, 3) for x in L]); F += [t+'nicht endlich'] if not np.isfinite(P).all() else []
        h, ra, fu = float(P[:, 1].max()), float(np.hypot(P[:, 0], P[:, 2]).max()), float(P[:, 1].min()); M.append([round(v, 4) for v in (h, ra, fu)]); tol = .002 if l == 0 else .26 if 'moss_patch' in k else .15; F += [t+f'Masse {h:.3f}/{H:.3f} {ra:.3f}/{R:.3f}'] if abs(h/H-1) > tol or abs(ra/R-1) > tol else []; F += [t+f'Fuss {fu:.3f}'] if fu > .003 else []
        nn = 0; na = 0                                                                            # Umlauf gegen Normalen
        for n in D['meshes']:
            for q_ in n['primitives']:
                p_, n_ = acc(D, B, q_['attributes']['POSITION']).reshape(-1, 3), acc(D, B, q_['attributes']['NORMAL']).reshape(-1, 3); i = acc(D, B, q_['indices']).reshape(-1, 3).astype(int) if 'indices' in q_ else np.arange(len(p_)).reshape(-1, 3); g = np.cross(p_[i[:, 1]]-p_[i[:, 0]], p_[i[:, 2]]-p_[i[:, 0]]); nn += int(((g*n_[i].sum(1)).sum(1) < -1e-9).sum()); na += len(i)
        F += [t+f'Umlauf {nn}/{na}'] if nn > na*(.04 if l < 2 else .17) else []
        if KRONE(k) and l < 2: C = [x[2].reshape(-1, 3) for x in L if any(s in str(x[:2]) for s in ('Laub',))]; AN[f'lod{l}'] = anker(np.concatenate(C) if C else P)
        if l == 0:
            s_ = min(1., max(H, R)/3); z = flimmern(L, .0006*s_, 2e-4*s_*s_); fl = [[l, *map(str, q_), round(float(v[0])*1e4, 2)] for q_, v in sorted(z.items(), key=lambda x: -x[1][0])][:4]; F += [f'Z-Fighting {len(z)}'] if z else []; s = [x for x in lose(D, B, .004*s_) if x[4] > .02*s_ and x[3] > .004*s_]; sl = [str(x)[:200] for x in s[:4]]; F += [f'schwebend {len(s)}'] if s else []
    F += [f'LOD-Abstufung {dr}'] if not dr[0] > dr[1]*1.5 > dr[2]*1.5 else []; return k, dict(dreiecke=dr, hoehe_radius_fuss=M, **(dict(eiszapfen=AN) if AN else {}), z_fighting=fl, schwebend=sl, fehler=F), time.time()-t0
if __name__ == '__main__':
    mp = os.path.join(HIER, 'manifest.json'); Fi = [a for a in sys.argv[1:] if not a.startswith('--')]; A = [k for k in alle() if not Fi or any(f in k for f in Fi)]
    if '--gleich' in sys.argv: F = [n for v in json.load(open(mp, encoding='utf-8'))['modelle'].values() for n, h in v['dateien'].items() if sha(os.path.join(HIER, n)) != h['sha256']]; print('bytegleich' if not F else F); sys.exit(bool(F))
    E = {}
    with cf.ProcessPoolExecutor(8) as ex:
        for k, r, t in ex.map(eins, sorted(A)): E[k] = r; print('ok    ' if not r['fehler'] else 'FEHLER', k, r['dreiecke'], r['hoehe_radius_fuss'][0], f'{t:.0f}s', *r['fehler'], *r['z_fighting'], *r['schwebend'], sep=' | ', flush=True)
    if not Fi:
        M = {k: dict(ersetzt=f'art/vegetation/{k}', **r, dateien={f'{k}_lod{l}.glb': dict(sha256=sha(datei(k, l)), bytes=os.path.getsize(datei(k, l))) for l in range(3)}) for k, r in E.items()}; json.dump(dict(eigentum='Eigene prozedurale Geometrie und eigene Texturen aus diesem Repository, ohne Fremdmodelle.', einheiten='Meter, +Y oben, -Z vorn', modelle=M), open(mp, 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False)
    print('Fehler gesamt:', sum(bool(r['fehler']) for r in E.values()), 'von', len(E))
