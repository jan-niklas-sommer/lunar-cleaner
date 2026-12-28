"""Prueft alle Fundstuecke in drei Stufen und schreibt masken/*.png, pruefung.json und manifest.json. python -B pruefen.py [--gleich]
Netz: endlich, nicht entartet, keine doppelten Dreiecke, UV/Tangenten/Texturen, Z-Fighting, schwebende Teile. Vertrag: einzige Wurzel 'Ground' ohne Verschiebung, tiefster Punkt 0, Radius und Hoehe
innerhalb der festen Huelle, gleiche Knoten in allen Stufen. Die Aufsicht-Maske liegt im gleichen Rahmen wie bei den bisherigen Modellen (256 px, Kante = 2 x Radius)."""
import concurrent.futures as cf, hashlib, importlib.util, warnings; warnings.filterwarnings('ignore')
from fundkit import *
sys.path.append(os.path.join(CO, 'villages'))
from geo import np, load, acc, welt, grenzen
from modellpruefung import huelle, flimmern, lose
from funde import ALLE
import re
q = open(os.path.join(CO, 'villages', 'pruefen.py'), encoding='utf-8').read(); exec(q[q.index('def uv('):q.index('def tuerpruefung')])          # gleiche UV-Pruefung wie beim Dorf
GRUND = ('Untergrund',); datei = lambda k, l: os.path.join(HIER, f'{k}_lod{l}.glb'); sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest()
def maske(k):
    from PIL import Image, ImageDraw
    R = HUELLE[k][0]; b = Image.new('L', (1024, 1024)); d = ImageDraw.Draw(b)
    for p, m, t in welt(datei(k, 0)):
        if any(g in p for g in GRUND): continue
        for a in (t[:, :, [0, 2]]/R*.5+.5)*1024: d.polygon([tuple(v) for v in a], fill=255)
    a = b.resize((256, 256), Image.LANCZOS); o = Image.new('RGBA', (256, 256), (255, 255, 255, 0)); o.putalpha(a); os.makedirs(os.path.join(HIER, 'masken'), exist_ok=True); o.save(os.path.join(HIER, 'masken', f'{k}_silhouette.png')); return round(float(np.asarray(a).mean()/255), 4)
def eins(k):
    F = []; N0 = None; dr = []; H = []; zl = []; sl = []; clips = []
    for l in range(3):
        p = datei(k, l); D, B = load(p); t = f'LOD{l} '; F += [t+x for x in uv(D, B, p)]; e, dp, _ = huelle(D, B); F += [t+f'{e} entartet'] if e else []; F += [t+f'{dp} doppelte Dreiecke'] if dp else []
        w = D['scenes'][0]['nodes']; r = D['nodes'][w[0]]; F += [t+'Wurzel'] if len(w) != 1 or r['name'] != 'Ground' or any(abs(v) > 0 for v in r.get('translation', [0])) or 'rotation' in r or 'scale' in r else []
        n = sorted((x['name'], str(x.get('translation')), str(x.get('rotation'))) for x in D['nodes'] if not x['name'].startswith('Art / ')); N0 = N0 or n; F += [t+'andere Knoten'] if n != N0 else []; clips = [a['name'] for a in D.get('animations', [])]
        L = welt(p); lo, hi = grenzen(L); P = np.concatenate([x[2].reshape(-1, 3) for x in L]); ra = float(np.hypot(P[:, 0], P[:, 2]).max()); H.append([round(ra, 4), round(float(hi[1]), 4), round(float(lo[1]), 6)])
        F += [t+f'Radius {ra:.3f}'] if ra >= HUELLE[k][0] else []; F += [t+f'Hoehe {hi[1]:.3f}'] if hi[1] >= HUELLE[k][1] else []; F += [t+f'Boden {lo[1]:.4f}'] if abs(lo[1]) > 1e-6 else []; dr.append(sum(len(x[2]) for x in L))
        if l < 2:
            z = flimmern(L, .0008, 6e-5); zl += [[l, *q, round(float(v[0])*1e4, 2), round(float(v[1])*1e3, 2)] for q, v in sorted(z.items(), key=lambda x: -x[1][0])][:6]; F += [t+f'Z-Fighting {len(z)}'] if z else []
        if l == 0:
            s = [x for x in lose(D, B, .003)]; s = [x for x in s if x[4] > .02 and x[3] > .004]; sl = [str(x)[:230] for x in s[:8]]; F += [f'schwebend {len(s)}'] if s else []
    if not (dr[0] > dr[1]*1.3 > dr[2]*1.6): F.append(f'LOD-Abstufung {dr}')
    return k, dict(dreiecke=dr, huelle_ist=H, maske_deckung=maske(k), clips=clips, z_fighting=zl, schwebend=sl, fehler=F)
if __name__ == '__main__':
    mp = os.path.join(HIER, 'manifest.json')
    if '--gleich' in sys.argv:
        F = [n for v in json.load(open(mp, encoding='utf-8'))['modelle'].values() for n, h in v['dateien'].items() if sha(os.path.join(HIER, n)) != h['sha256']]; print('bytegleich' if not F else F); sys.exit(bool(F))
    with cf.ProcessPoolExecutor(min(6, len(ALLE))) as ex: E = dict(ex.map(eins, ALLE))
    for k, r in E.items(): print('ok    ' if not r['fehler'] else 'FEHLER', k, r['dreiecke'], r['huelle_ist'][0], 'erlaubt', HUELLE[k], r['maske_deckung'], *r['fehler'], *r['z_fighting'], *r['schwebend'], sep=' | ')
    M = {k: dict(beschreibung=ALLE[k].__doc__.strip(), ersetzt=f'assets/models/discoveries/{k}.glb', erlaubte_huelle_m=HUELLE[k], **r, dateien={n: dict(sha256=sha(os.path.join(HIER, n)), bytes=os.path.getsize(os.path.join(HIER, n))) for n in [f'{k}_lod{l}.glb' for l in range(3)]+[f'masken/{k}_silhouette.png']}) for k, r in E.items()}
    json.dump(dict(eigentum='Eigene prozedurale Geometrie und eigene Texturen aus diesem Repository, ohne Fremdmodelle.', einheiten="Meter, +Y oben, -Z vorn, Wurzel 'Ground' = Bodenmitte", modelle=M), open(mp, 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False); print('Fehler gesamt:', sum(bool(r['fehler']) for r in E.values()))
