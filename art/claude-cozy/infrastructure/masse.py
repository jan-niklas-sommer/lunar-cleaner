"""Mass- und Anschlussvertraege gegen den Ausgangskandidaten, alle LODs. python -B masse.py -> review/masse.json"""
import math
from modellpruefung import *
E = {}; ok = True
def p(k, name, wert, gut):
    global ok; ok &= bool(gut); E.setdefault(k, []).append(dict(pruefung=name, wert=wert, bestanden=bool(gut))); print('ok    ' if gut else 'FEHLER', k, name, wert)
sicht = lambda k, l, alt=False, pose=None: [x for x in welt(load(datei(k, l, alt)), pose) if not x[1].startswith('collider')]
V = lambda L: np.concatenate([t.reshape(-1, 3) for _, _, t in L])
def dicht(L, n=4):
    T = np.concatenate([t for _, _, t in L]); u = np.array([(i/n, j/n, 1-(i+j)/n) for i in range(n+1) for j in range(n+1-i)]); return np.einsum('ij,njk->nik', u, T).reshape(-1, 3)
P, N = np.array((0.10865254461765289, 0.014874422699213028, 0.0024436505809426294)), np.array((.8, .3, -.5196152)); N /= np.linalg.norm(N)
for s in 'lr':
    S = np.array((1 if s == 'r' else -1, 1, 1)); k = f'equipment/hand_{s}'
    for l in range(3):
        h = {a: (V(sicht(k, l, a))-P*S) @ (N*S) for a in (True, False)}; v = V(sicht(k, l)); d = np.linalg.norm(v-P*S, axis=1); p(k, f'LOD{l} Stuetzpunkt der Handflaeche', f'naechster Punkt {d.min()*1000:.2f} mm, vorderste Ebene neu {h[False].max()*1000:.2f} / alt {h[True].max()*1000:.2f} mm', d.min() < .001 and h[False].max() < .001)
    f = {}
    for w in (.24, .48, .72):
        q = lambda a: (0, math.sin(-(1 if s == 'r' else -1)*a/2), 0, math.cos(a/2)); po = {}
        for n in load(datei(k, 0))[0]['nodes']:
            if n['name'].startswith('Joint_Finger'): b = np.array(n.get('rotation', (0, 0, 0, 1.))); r = q(w*(.76 if 'Tip' in n['name'] else 1)); x1, y1, z1, w1 = b; x2, y2, z2, w2 = r; po[n['name']] = (w1*x2+x1*w2+y1*z2-z1*y2, w1*y2-x1*z2+y1*w2+z1*x2, w1*z2+x1*y2-y1*x2+z1*w2, w1*w2-x1*x2-y1*y2-z1*z2)
        f[w] = [round(float(((V(sicht(k, 0, a, po))-P*S) @ (N*S)).max()*1000), 1) for a in (False, True)]
    p(k, 'Fingerbeugung .24/.48/.72 rad: vorderste Ebene neu/alt mm', str(f), all(a <= max(b, 0)+4 for a, b in f.values()))
for l in range(3):
    for k, r in (('supply/pipe', .76), ('supply/coupling', 1.045)): v = dicht(sicht(k, l)); q = np.hypot(v[:, 0], v[:, 2]); a = V(sicht(k, l, True)); qa = np.hypot(a[:, 0], a[:, 2]); p(k, f'LOD{l} lichte Weite / Aussenradius', f'{q.min():.3f} / {q.max():.3f} (alt {qa.max():.3f})', q.min() > r*math.cos(math.pi/12)-.02 and abs(q.max()-qa.max()) < .012)
    v = dicht(sicht('supply/pipe_support', l), 8); q = np.hypot(v[:, 0], v[:, 1]-.40); p('supply/pipe_support', f'LOD{l} Rohr r .20 bei y .40 frei', f'{q.min():.3f} m', q.min() > .199)
    for k, c, h in (('supply/gasanschluss', (0, 2.77, -.443), .20), ('supply/pipeline', (0, .53, -.346), .08), ('supply/solarzelle', (0, .63, -.258), .08), ('supply/speicher', (.60, 1.56, -1.063), .20)):
        T = np.concatenate([t for _, _, t in sicht(k, l)]); lo, hi = np.array((c[0]-h*.8, c[1]-h*.4, c[2]-.30)), np.array((c[0]+h*.8, c[1]+h*.4, c[2]-.001)); a = im = None
        from bewegung import im_kasten
        n = len(im_kasten(T, lo, hi)); p(k, f'LOD{l} Sichtfeld vor der Anzeige frei', f'{n} Dreiecke', n == 0)
for k in MODELLE:
    if k.split('/')[0] in ('workshop', 'hangar', 'base'): continue
    for l in range(3):
        a, b = grenzen(sicht(k, l)), grenzen(sicht(k, l, True)); d = max((b[0]-a[0]).max(), (a[1]-b[1]).max()); w = max((b[1]-b[0])[[0, 2]].max(), .3); p(k, f'LOD{l} Huelle: groesster Ueberstand', f'{d*1000:.0f} mm', d < .055*w)
json.dump(E, open(os.path.join(HERE, 'review', 'masse.json'), 'w', encoding='utf-8'), indent=1, ensure_ascii=False); print('GESAMT', 'ok' if ok else 'FEHLER')
