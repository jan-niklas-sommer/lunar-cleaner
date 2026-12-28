"""Bewegungs- und Freiraumpruefung (LOD0) an der Exportgeometrie. python -B bewegung.py -> review/bewegung.json
Neue Beruehrung = Teilepaar, das sich in einer Pose durchdringt, in der Grundpose aber nicht (Achsen in Lagern beruehren sich immer)."""
import math
from modellpruefung import *
FREI_ = re.compile('Blase|Spritzer|Spiegel|Glut|Rauch')
def inseln(L):
    out = []
    for i, (p, m, t) in enumerate(L):
        if m.startswith('collider'): continue
        _, k = np.unique(np.round(t.reshape(-1, 3)*1e4).astype(np.int64), axis=0, return_inverse=True); k = k.reshape(-1, 3); par = np.arange(k.max()+1)
        while True:
            new = par.copy(); np.minimum.at(new, k.ravel(), np.repeat(par[k].min(1), 3)); new = new[new]
            if (new == par).all(): break
            par = new
        r = par[k[:, 0]]; out += [(i, r == g) for g in np.unique(r)]
    return out
def schnitt(A, B):
    """schneiden sich zwei Dreiecksmengen? -> Punkt oder None"""
    for S, T in ((A, B), (B, A)):
        lo, hi = T.reshape(-1, 3).min(0), T.reshape(-1, 3).max(0); S = S[(S.min(1) <= hi).all(1) & (S.max(1) >= lo).all(1)]
        if not len(S): return None
        lo, hi = S.reshape(-1, 3).min(0), S.reshape(-1, 3).max(0); T = T[(T.min(1) <= hi).all(1) & (T.max(1) >= lo).all(1)]
        if not len(T): return None
        o = S.reshape(-1, 3); dr = np.roll(S, -1, 1).reshape(-1, 3)-o; e1, e2 = T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]
        for x in range(0, len(o), 400):
            D = dr[x:x+400, None]; h = np.cross(D, e2[None]); det = (h*e1).sum(2); det = np.where(abs(det) < 1e-14, np.nan, det); s = o[x:x+400, None]-T[None, :, 0]; u = (s*h).sum(2)/det; q = np.cross(s, e1[None]); w = (D*q).sum(2)/det; t = (e2*q).sum(2)/det
            I = np.argwhere((u > 1e-4) & (w > 1e-4) & (u+w < 1-1e-4) & (t > 1e-4) & (t < 1-1e-4))
            if len(I): return o[x+I[0][0]]+dr[x+I[0][0]]*t[tuple(I[0])]
def paare(L, I, mo, fe):
    T = {i: L[a][2][k] for i, (a, k) in enumerate(I)}; lo = {i: t.reshape(-1, 3).min(0) for i, t in T.items()}; hi = {i: t.reshape(-1, 3).max(0) for i, t in T.items()}; F = np.array(fe); FL, FH = np.array([lo[i] for i in fe]), np.array([hi[i] for i in fe]); R = {}
    for a in mo:
        for c in F[(FL <= hi[a]).all(1) & (FH >= lo[a]).all(1)]:
            p = schnitt(T[a], T[c])
            if p is not None: R[a, int(c)] = p
    return R
def lauf(k, name, wurzel, posen, ohne=None):
    """wurzel: f(pfad)->bewegt?; posen: Liste (text, pose, clip)"""
    g = load(datei(k, 0)); L = welt(g); I = inseln(L); mo = [i for i, (a, _) in enumerate(I) if wurzel(L[a][0])]; fe = [i for i, (a, _) in enumerate(I) if not wurzel(L[a][0]) and not FREI_.search(L[a][0])]
    if not mo: return k, name, ['KEINE BEWEGTEN TEILE'], 0
    ruhe = set(paare(L, I, mo, fe)) if ohne is None else ohne; F = []
    for txt, po, cl in posen:
        for (a, c), p in paare(welt(g, po, cl), I, mo, fe).items():
            if (a, c) not in ruhe: F.append(f"{txt}: {L[I[a][0]][0].split('/')[-1]}:{L[I[a][0]][1]} x {L[I[c][0]][0].split('/')[-1]}:{L[I[c][0]][1]} {np.round(p, 2).tolist()}"); ruhe = ruhe | {(a, c)}
    return k, name, F, len(posen)
def im_kasten(t, lo, hi):
    c, h = (lo+hi)/2, (hi-lo)/2; v = t-c; ok = ((v.min(1) < h) & (v.max(1) > -h)).all(1); v = v[ok]; ix = np.flatnonzero(ok)
    if not len(v): return ix
    e = np.roll(v, -1, 1)-v; n = np.cross(e[:, 0], e[:, 1]); s = abs((n*v[:, 0]).sum(1)) < (abs(n)*h).sum(1)
    for i in range(3):
        for a in np.eye(3): x = np.cross(e[:, i], a); q = np.einsum('nij,nj->ni', v, x); r = (abs(x)*h).sum(1); s &= (q.min(1) < r+1e-12) & (q.max(1) > -r-1e-12)
    return ix[s]
def zonen(k):
    g = load(datei(k, 0)); d, b = g; M = matrizen(d); P = {n['name']: M[i][:3, 3] for i, n in enumerate(d['nodes']) if i in M and n['name'].startswith(('Zone', 'Bay'))}; F = []; Z = []; e = np.full(3, .012)
    for n, p in P.items():
        if not n.endswith('_Min') or re.search('Structure|Roof|Join|DoorTravel', n): continue
        lo, hi = np.minimum(p, P[n[:-3]+'Max']), np.maximum(p, P[n[:-3]+'Max'])
        if 'Lift' in n or 'Parking' in n: lo[1] = 2.80
        if k.startswith('hangar'): lo[1] = .0 if False else lo[1]
        Z.append((n[:-4], lo+e, hi-e))
    if k == 'base/homebase': Z = [*[(n, np.array(a), np.array(b)) for n, a, b in (('Portal', [-1.1, 2.84, -7.], [1.1, 5.1, -3.2]), ('Umlauf links', [-2.85, 2.84, -4.6], [-1.75, 4.9, 2.6]), ('Umlauf rechts', [1.75, 2.84, -4.6], [2.85, 4.9, 2.6]),
        ('Startplaetze', [-1.65, 2.84, 1.5], [1.65, 4.75, 2.5]), ('Startplatz Mitte', [-.45, 2.84, 2.55], [.45, 4.75, 3.45]), ('Weg zur Kueche', [-3.3, 2.84, 2.5], [-2.35, 4.95, 5.0]), ('Werkbank', [-5.3, 2.84, 3.1], [-3.4, 4.75, 4.0]), ('Schlafzimmertuer', [2.05, 2.84, 2.4], [2.75, 4.85, 3.7]),
        ('Seitentuer links', [-5.4, 2.84, -3.8], [-2.9, 4.9, -2.1]), ('Seitentuer rechts', [2.9, 2.84, -3.8], [5.4, 4.9, -2.1]))], ('Rampe Kopfraum', np.array([-1.95, 2.9, -17.]), np.array([1.95, 5.0, -7.]))]
    for n, lo, hi in Z:
        for p, m, t in welt(g):
            if m.startswith('collider') or 'Workbench' in n: continue
            if ('door section' in p and 'DoorSweep' in n) or 'Joint_Lift' in p or 'Joint_GarageDoor' in p: continue
            if n == 'Zone_Ramp': t = t[(t[:, :, 1]-(2.8-(t[:, :, 2]-7)*(3.1705/16.3)) > .012).any(1)]
            if k.startswith('workshop') and 'Lift' in n: q = t.mean(1); t = t[~((abs(abs(q[:, 0])-7.35) < .20) & (abs(q[:, 2]) > 6.1))]          # Pfosten steht laut Vertrag auf der Zonengrenze
            ix = im_kasten(t, lo, hi)
            if len(ix): F.append(f"{n}: {p.split('/')[-1]}:{m} {len(ix)} Dreiecke bei {np.round(t[ix].mean((0, 1)), 2).tolist()}")
    return k, 'Freizonen', F, len(Z)
def zeiten(n, T): return [T*(i+.5)/n for i in range(n)]
def jobs():
    J = []; q = lambda a, w: tuple(math.sin(w/2)*x for x in a)+(math.cos(w/2),)
    for r in ('kleiner_roboter', 'grosser_roboter'):
        N = [n['name'] for n in load(datei(f'robots/{r}', 0))[0]['nodes']]
        J.append((lauf, f'robots/{r}', 'Duesen +-0,105 rad', 'NozzlePivot', [(f'{w:+.3f}', {n: q((1, 0, 0), w) for n in N if n.startswith('NozzlePivot')}, None) for w in (-.105, -.05, .05, .105)]))
        J.append((lauf, f'robots/{r}', 'Raeder volle Drehung', 'WheelSpin_', [(f'{w:.2f}', {n: q((1, 0, 0), w) for n in N if n.startswith('WheelSpin_')}, None) for w in (.26, .52, .79, 1.05, 1.31, 1.57, 2.1, 2.6, 3.14, 3.9, 4.7, 5.5)]))
    J.append((lauf, 'equipment/jetpack', 'Schwenkduesen X (Spiel 0..-0,24 rad)', 'Joint_Nozzle', [(f'{w:+.2f}', {n: q((1, 0, 0), w) for n in ('Joint_Nozzle_L', 'Joint_Nozzle_R')}, None) for w in (-.3, -.24, -.12, .15, .3)]))
    for p in ('host', 'guest'): J.append((lauf, f'player/{p}', 'Kopf drehen/nicken', 'Joint_Head', [(t, {'Joint_Head': q(a, w)}, None) for t, a, w in (('links', (0, 1, 0), .6), ('rechts', (0, 1, 0), -.6), ('runter', (1, 0, 0), -.3), ('hoch', (1, 0, 0), .3))]))
    for s in ('left', 'right'):
        k = f'workshop/workshop_{s}'; J.append((lauf, k, 'Hebebuehne', 'Joint_Lift', [(f't={t:.2f}', None, ('Lift_service_cycle', t)) for t in zeiten(8, 6)])); J.append((lauf, k, 'Schwingtor', 'Joint_GarageDoor', [(f't={t:.2f}', None, ('Door_service_cycle', t)) for t in zeiten(16, 6)]))
    for s in ('left', 'right', 'rear_left', 'rear_right'): J.append((lauf, f'hangar/hangar_{s}', 'Sektionaltore', 'nested door section', [(f't={t:.2f}', None, ('Authoring_Door_Sweep_Open_Close_Open', t)) for t in zeiten(6, 3)]))
    for k in ('workshop/workshop_left', 'hangar/hangar_left', 'base/homebase'):
        d, _ = load(datei(k, 0)); P = paths(d); A = {P[c['target']['node']] for a in d['animations'] if a['name'] == 'Leben' for c in a['channels']}
        for w in sorted(p for p in A if not any(o != p and p.startswith(o+'/') for o in A) and not FREI_.search(p)): J.append((lauf, k, 'Leben '+w.split('/')[-1], w, [(f't={t:.2f}', None, ('Leben', t)) for t in zeiten(10, 12)]))
    return J+[(zonen, k) for k in MODELLE if k.split('/')[0] in ('workshop', 'hangar', 'base')]
def tue(j): return zonen(j[1]) if j[0] is zonen else lauf(j[1], j[2], lambda p, w=j[3]: w in p if '/' not in w else (p == w or p.startswith(w+'/')), j[4])
if __name__ == '__main__':
    E = {}; J = jobs()
    with cf.ProcessPoolExecutor(8) as ex:
        for k, n, F, z in ex.map(tue, J): E.setdefault(k, {})[n] = dict(posen=z, fehler=F); print(('ok    ' if not F else 'FEHLER'), k, n, z, *F[:9], sep=' | ')
    json.dump(E, open(os.path.join(HERE, 'review', 'bewegung.json'), 'w', encoding='utf-8'), indent=1, ensure_ascii=False)
