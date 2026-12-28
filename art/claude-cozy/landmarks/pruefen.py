"""Prueft Formationen (mit Frostfassung) und Vulkanobjekte in drei Stufen, schreibt manifest.json. python -B pruefen.py [--gleich]
Netz: endlich, nicht entartet, keine doppelten Dreiecke, UV/Tangenten/Texturen, Z-Fighting (auch Modell gegen Schnee), schwebende Teile. Vertrag: Wurzel, Anker, Radius, Hoehe und versenkter Fuss wie bei den bisherigen Modellen."""
import concurrent.futures as cf, hashlib, warnings; warnings.filterwarnings('ignore')
from felsen import *
from geo import np, load, acc, welt, grenzen
from modellpruefung import huelle, flimmern, lose
q = open(os.path.join(CO, 'villages', 'pruefen.py'), encoding='utf-8').read(); exec(q[q.index('def uv('):q.index('def tuerpruefung')])          # gleiche UV-Pruefung wie beim Dorf
# Radius, Hoehe, Fuss hoechstens, Fuss mindestens (Meter). Formationen: Spielreserve 6,5 m, bisherige Radien 4,61/5,45/5,01. Quellen: Werte aus reaction_runtime.rs
GRENZE = dict(twin=(4.61, 6.0, -.48, -.6), ridge=(5.45, 4.35, -.48, -.6), crescent=(5.01, 3.3, -.48, -.6), natural_geothermal_vent=(.285, .113, -.010, -.024), natural_exposed_lava_pool=(.274, .022, -.010, -.018)); QY = dict(natural_geothermal_vent=.045, natural_exposed_lava_pool=.012)
datei = lambda k, l, f='': os.path.join(HIER, f'{k}{f}_lod{l}.glb'); sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest(); dateien = lambda k: [f'{k}{f}_lod{l}.glb' for f in (('', '_frost') if k in FORM else ('',)) for l in range(3)]+([f'daten/{k}.json'] if k in FORM else [])
def eins(k):
    F = []; dr = {}; H = []; zl = []; sl = []; g = GRENZE[k]; W = 'Ground' if k in FORM else 'GroundAnchor'
    for f in ('', '_frost') if k in FORM else ('',):
        N0 = None
        for l in range(3):
            p = datei(k, l, f); D, B = load(p); t = f'{f} LOD{l} '; F += [t+x for x in uv(D, B, p)]; e, dp, _ = huelle(D, B); F += [t+f'{e} entartet'] if e else []; F += [t+f'{dp} doppelte Dreiecke'] if dp else []
            w = D['scenes'][0]['nodes']; r = D['nodes'][w[0]]; F += [t+'Wurzel'] if len(w) != 1 or r['name'] != W or any(abs(v) > 0 for v in r.get('translation', [0])) or 'rotation' in r or 'scale' in r else []
            n = sorted((x['name'], str(x.get('translation')), str(x.get('rotation'))) for x in D['nodes'] if not x['name'].startswith(('Art / ', 'Zapfenform'))); N0 = N0 or n; F += [t+'andere Knoten'] if n != N0 else []
            L = welt(p); dr.setdefault(f or 'modell', []).append(sum(len(x[2]) for x in L)); F += [t+'nicht endlich'] if not all(np.isfinite(x[2]).all() for x in L) else []
            if k in QY: q = [x for x in D['nodes'] if x['name'] == 'EnvironmentSource']; F += [t+'Quelle'] if len(q) != 1 or abs(q[0]['translation'][1]-QY[k]) > 1e-6 else []
            if not f:
                lo, hi = grenzen(L); P = np.concatenate([x[2].reshape(-1, 3) for x in L]); ra = float(np.hypot(P[:, 0], P[:, 2]).max()); H.append([round(ra, 4), round(float(hi[1]), 4), round(float(lo[1]), 4)])
                F += [t+f'Radius {ra:.4f}'] if ra > g[0] else []; F += [t+f'Hoehe {hi[1]:.4f}'] if hi[1] > g[1] else []; F += [t+f'Fuss {lo[1]:.4f}'] if not g[3] <= lo[1] <= g[2] else []
            if l < 2:
                s_ = 1. if k in FORM else .1; z = flimmern(L if not f else welt(datei(k, l))+L, .0008*s_, 6e-5*s_*s_); zl += [[f, l, *q, round(float(v[0])*1e4, 2), round(float(v[1])*1e3, 2)] for q, v in sorted(z.items(), key=lambda x: -x[1][0])][:5]; F += [t+f'Z-Fighting {len(z)}'] if z else []
            if l == 0 and not f: s = [x for x in lose(D, B, .003 if k in FORM else .0005) if x[4] > .02 and x[3] > .004]; sl = [str(x)[:230] for x in s[:10]]; F += [f'schwebend {len(s)}'] if s else []
    d = dr['modell']; F += [f'LOD-Abstufung {d}'] if not d[0] > d[1]*1.3 > d[2]*1.3 else []; return k, dict(dreiecke=dr, radius_hoehe_fuss=H, z_fighting=zl, schwebend=sl, fehler=F)
if __name__ == '__main__':
    mp = os.path.join(HIER, 'manifest.json'); A = {**FORM, **QUELLE}
    if '--gleich' in sys.argv: F = [n for v in json.load(open(mp, encoding='utf-8'))['modelle'].values() for n, h in v['dateien'].items() if sha(os.path.join(HIER, n)) != h['sha256']]; print('bytegleich' if not F else F); sys.exit(bool(F))
    with cf.ProcessPoolExecutor(5) as ex: E = dict(ex.map(eins, A))
    for k, r in E.items(): print('ok    ' if not r['fehler'] else 'FEHLER', k, r['dreiecke'], r['radius_hoehe_fuss'][0], 'erlaubt', GRENZE[k], *r['fehler'], *r['z_fighting'], *r['schwebend'], sep=' | ')
    M = {k: dict(beschreibung=A[k].__doc__.strip(), ersetzt=f'assets/models/terrain/{k}.glb' if k in FORM else f'assets/nature/reactions/{k}.glb', grenzen_radius_hoehe_fuss=GRENZE[k], **r, dateien={n: dict(sha256=sha(os.path.join(HIER, n)), bytes=os.path.getsize(os.path.join(HIER, n))) for n in dateien(k)}) for k, r in E.items()}
    json.dump(dict(eigentum='Eigene prozedurale Geometrie und eigene Texturen aus diesem Repository, ohne Fremdmodelle.', einheiten='Meter, +Y oben, -Z vorn', modelle=M), open(mp, 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False); print('Fehler gesamt:', sum(bool(r['fehler']) for r in E.values()))
