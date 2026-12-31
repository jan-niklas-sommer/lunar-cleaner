"""Prueft die fertigen GLB-Dateien samt tiere.json, ohne Blender.  python tierpruefung.py [tier ...]   Rueckgabe 1 bei Verstoessen."""
import importlib, os, sys, time
HIER = os.path.dirname(os.path.abspath(__file__)); W = os.path.dirname(HIER); sys.path[:0] = [W, HIER, os.path.join(W, 'pets'), os.path.join(W, 'birds')]
from tierkit import *
from concurrent.futures import ProcessPoolExecutor
G = dict(rutsch=.003, boden=-.003, schleife=1e-4, ruck=.030, ruck_lauf=.075, tief=.020, silhouette=.955)
RUMPF = ('Huefte', 'Ruecken1', 'Ruecken2', 'Brust'); GLIED = ('Unterarm', 'Mittelhand', 'Zehen', 'Bein', 'Lauf', 'Fuss')
def fuesse(m):
    """je Fuss die Punkte, die fest am Zehengelenk haengen und im Stand den Boden beruehren"""
    F = {}; h = m.W.argmax(1); k = m.J[np.arange(len(h)), h]
    for i, n in enumerate(m.namen):
        if n.split('_')[0] in ('Zehen', 'Fuss'):
            g = k == i
            if g.any(): F[n] = np.flatnonzero(g & (m.P[:, 1] < m.P[g, 1].min()+.005))
    return {n: v for n, v in F.items() if len(v)}
def netz(a):
    leise(); o, n, l = a; m = Lesen(os.path.join(W, o, f'{n}_lod{l}.glb')); r = {}; f = []; _, v = np.unique(np.round(m.P*1e6).astype(np.int64), axis=0, return_inverse=True); T = v.ravel()[m.T]; E = np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]); u, z = np.unique(E, axis=0, return_counts=True); hin = {tuple(e) for e in u.tolist()}; offen = sum((b, a_) not in hin for a_, b in hin); r['offene_kanten'] = offen; r['mehrfach_kanten'] = int((z > 1).sum())
    X = np.cross(m.P[m.T[:, 1]]-m.P[m.T[:, 0]], m.P[m.T[:, 2]]-m.P[m.T[:, 0]]); fl = np.linalg.norm(X, axis=1)/2; r['entartet'] = int((fl < 1e-11).sum()); r['doppelt'] = len(T)-len(np.unique(np.sort(T, 1), axis=0)); s = ((X/np.maximum(2*fl, 1e-12)[:, None])[:, None]*m.N[m.T]).sum(2); r['normale_gegen'] = int((s.max(1) < 0).sum()); r['normale_laenge'] = float(np.abs(np.linalg.norm(m.N, axis=1)-1).max()); r['gewicht'] = float(np.abs(m.W.sum(1)-1).max()); r['gelenke'] = len(m.namen); r['dreiecke'] = len(m.T)
    for k in ('offene_kanten', 'mehrfach_kanten', 'entartet', 'doppelt', 'normale_gegen'):
        if r[k]: f.append(f'{k}={r[k]}')
    if r['gewicht'] > 1e-4 or r['normale_laenge'] > 1e-3 or r['gelenke'] > 45 or len(m.d['materials']) != 1 or len(m.d['images']) != 3: f.append('Gewicht/Normale/Gelenke/Material')
    B = []
    g = .27 if n == 'vogel' else 1.6                                             # Bildfenster zur Tiergroesse
    for ax in ((2, 1), (0, 1), (0, 2)):
        q = m.P[:, ax]/g+(A([.47, .125]) if ax[1] == 1 else .47)
        B.append(np.packbits(rastern(q[m.T], 512)[0] >= 0))
    return ('netz', n, l, r, f, B)
def clip(a):
    leise(); o, n, l, c, M = a; m = Lesen(os.path.join(W, o, f'{n}_lod{l}.glb')); r = {}; f = []; d = m.dauer(c); info = m.clips[c]['extras']; weg = info['stride_m']; k = max(8, int(round(d*60))); ti = np.linspace(0, d, k+1); idx = np.arange(0, len(m.P), 1 if l else 2); V = [m.haut(m.matrizen(c, t), idx) for t in ti]; A0 = A(V)
    if info['loop']: r['schleife_mm'] = float(np.abs(A0[0]-A0[-1]).max()*1e3); A1 = np.concatenate([A0, A0[1:2]]); f += ['Schleife offen'] if r['schleife_mm'] > G['schleife']*1e3 else []
    else: A1 = A0
    r['ruck_mm'] = float(np.linalg.norm(A1[2:]-2*A1[1:-1]+A1[:-2], axis=2).max()*1e3)
    if r['ruck_mm'] > 1e3*(G['ruck_lauf'] if weg or c in ('Fliegen', 'Abflug', 'Landen') else G['ruck']): f.append(f"Ruck {r['ruck_mm']:.1f} mm")
    vogel = n == 'vogel'; r['tiefster_mm'] = float(A0[..., 1].min()*1e3); r['hoechster_tiefpunkt_mm'] = float(A0[..., 1].min(1).max()*1e3)
    if not (vogel and c in ('Fliegen', 'Gleiten')) and r['tiefster_mm'] < G['boden']*1e3: f.append(f"Boden {r['tiefster_mm']:.1f} mm")
    if not vogel and not weg and r['hoechster_tiefpunkt_mm'] > 4: f.append(f"schwebt {r['hoechster_tiefpunkt_mm']:.1f} mm")
    # Fussrutschen: Standphase = Sohle unten; dort muss z - v t fest sein
    F = fuesse(m); fein = np.linspace(0, d, max(k, 60)*4+1); S = {x: [] for x in F}; alle = np.concatenate(list(F.values())) if F else A([], int)
    if not vogel and (weg or c in ('Stehen', 'Sitzen', 'Schnuppern', 'Fressen', 'Liegen', 'LiegenKopfHeben', 'Schlafen')):
        for t in fein:
            v = m.haut(m.matrizen(c, t), alle); j = 0
            for x, i in F.items(): S[x].append(v[j:j+len(i)]); j += len(i)
        rut = 0; stand = 0
        for x, i in F.items():
            v = A(S[x]); u = np.abs(v[..., 1]-m.P[i][:, 1]).max(1) < .0008; v = v-A([0, 0, 1.])*(weg/d*fein)[:, None, None]; j = 0
            while j < len(u):
                e = j
                while e < len(u) and u[e]: e += 1
                if e-j > 3: q = v[j:e]; rut = max(rut, float((q.max(0)-q.min(0))[:, [0, 2]].max())); stand += e-j
                j = max(e, j+1)
        r['rutschen_mm'] = rut*1e3; r['standanteil'] = stand/len(fein)/len(F)
        if rut > G['rutsch']: f.append(f'Rutschen {rut*1e3:.1f} mm')
        if weg and stand == 0: f.append('kein Bodenkontakt')
    # Gliedmassen im Rumpf: Punkte in die Ruhelage der Rumpfknochen zurueckgerechnet
    if l == 0 and not vogel:
        t_ = importlib.import_module(n).TIER; h = m.J[np.arange(len(m.P)), m.W.argmax(1)]; gl = np.flatnonzero(A([m.namen[i].split('_')[0] in GLIED for i in h]) & (m.W.max(1) > .9))[::3]; schl = 0; wo = ''
        def tief(M_):
            v = m.haut(M_, gl); D = np.full(len(gl), .1)
            for b in RUMPF:
                i = m.namen.index(b); q = (v-M_[1][i])@M_[0][i]
                for F_ in t_.formen:
                    if F_[0] == b and F_[1] == 'rumpf': D = np.minimum(D, F_[2](q))
            return D
        d0 = np.minimum(tief((np.tile(np.eye(3), (len(m.namen), 1, 1)), np.zeros((len(m.namen), 3)))), 0)
        for t in np.linspace(0, d, 25):
            D = d0-tief(m.matrizen(c, t)); j = int(D.argmax())
            if D[j] > schl: schl = float(D[j]); wo = f'{m.namen[h[gl[j]]]} t={t/d:.2f}'
        r['glied_im_rumpf_mm'] = schl*1e3
        if schl > G['tief']: f.append(f'Glied im Rumpf {schl*1e3:.0f} mm {wo}')
    H = M['clips'][c]['hull']; rng = np.random.default_rng(7); lo, hi = A([9.]*3), A([-9.]*3)
    for t in rng.uniform(0, d, 60): v = m.haut(m.matrizen(c, t)); lo = np.minimum(lo, v.min(0)); hi = np.maximum(hi, v.max(0))
    r['huelle_luft_mm'] = float(min((lo-H[:3]).min(), (A(H[3:])-hi).min())*1e3)
    if r['huelle_luft_mm'] < 0: f.append('Huelle verletzt')
    return ('clip', n, l, c, r, f)
if __name__ == '__main__':
    t0 = time.time(); leise(); J = json.load(open(os.path.join(W, 'tiere.json'), encoding='utf-8')); wahl = [x for x in sys.argv[1:] if x in J['models']] or list(J['models']); import hashlib; fehler = 0; A_, B_ = [], []
    for n in wahl:
        for l, e in enumerate(J['models'][n]['lods']):
            o = e['file'].split('/')[0]
            if hashlib.sha256(open(os.path.join(W, e['file']), 'rb').read()).hexdigest() != e['sha256']: print('FEHLER', n, l, 'Pruefsumme passt nicht zum Manifest'); fehler += 1
            A_.append((o, n, l)); B_ += [(o, n, l, c, e) for c in e['clips']]
    with ProcessPoolExecutor(4) as ex: N = [ex.submit(netz, a) for a in A_]; C = [ex.submit(clip, a) for a in sorted(B_, key=lambda x: (x[2], -x[4]['clips'][x[3]]['seconds']))]; N = [x.result() for x in N]; C = sorted((x.result() for x in C), key=lambda x: (wahl.index(x[1]), x[2]))
    bild = {}
    for _, n, l, r, f, b in N: bild[n, l] = [np.unpackbits(x) for x in b]; print(f"{'FEHLER' if f else 'ok    '} {n} lod{l} "+' '.join(f'{k}={v:.2g}' if isinstance(v, float) else f'{k}={v}' for k, v in r.items()), *f); fehler += bool(f)
    for n in wahl:
        for l in (1, 2):
            u = [float((a & b).sum()/(a | b).sum()) for a, b in zip(bild[n, 0], bild[n, l])]; s = min(u) < G['silhouette']; fehler += s; print('FEHLER' if s else 'ok    ', n, f'Umriss lod{l} zu lod0 (Seite, vorn, oben)', *[f'{x:.3f}' for x in u])
    for _, n, l, c, r, f in C: print(f"{'FEHLER' if f else 'ok    '} {n} lod{l} {c}: "+' '.join(f'{k}={v:.2f}' for k, v in r.items()), *f); fehler += bool(f)
    print(f'{fehler} Verstoesse, {len(C)} Clips, {time.time()-t0:.1f} s'); sys.exit(fehler > 0)
