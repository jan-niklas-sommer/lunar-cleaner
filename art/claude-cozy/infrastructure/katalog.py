"""Manifest (SHA-256, Zuordnung zum Ausgangskandidaten) und Freigabekatalog aus den Pruefberichten. python -B katalog.py"""
import hashlib, html, json, os
from cozykit import load, HERE, ALT
REV = os.path.join(HERE, 'review'); L = lambda n: json.load(open(os.path.join(REV, n), encoding='utf-8')); P, B, M = L('pruefung.json'), L('bewegung.json'), L('masse.json'); sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest(); out = {}
for k, v in P.items():
    d = {}
    for l, f in v['dateien'].items():
        p = os.path.join(os.path.dirname(HERE), f['pfad']); g, _ = load(p); assert sha(p) == f['sha256'], ('Pruefbericht veraltet', p)
        d[l] = {**f, 'pfad': 'art/claude-cozy/'+f['pfad'], 'knoten': len(g['nodes']), 'materialien': len(g['materials']), 'clips': [a['name'] for a in g.get('animations', [])]}
    fehler = v['fehler']+[x for t in B.get(k, {}).values() for x in t['fehler']]+[m['pruefung'] for m in M.get(k, []) if not m['bestanden']]
    out[k] = dict(status='geprueft' if not fehler else 'FEHLER', modell_sha256=hashlib.sha256(''.join(d[l]['sha256'] for l in ('lod0', 'lod1', 'lod2')).encode()).hexdigest(), generator=f'art/claude-cozy/infrastructure/{k.split("/")[0]}/build.py', fehler=fehler, bewegungen={t: x['posen'] for t, x in B.get(k, {}).items()}, dateien=d)
json.dump(dict(ticket='E240', modellhash='SHA-256 ueber die aneinandergehaengten Hex-Hashes LOD0+LOD1+LOD2', eigentum='Eigene prozedurale Geometrie und eigene Texturen (Gebaeude und Versorgung, siehe ../texturen/manifest.json), ohne Fremdmodelle oder fremde Marken. Vertragsdaten (Anker, Skins, Bindematrizen, COL-Netze, Service-Clips) aus art/infrastructure/ dieses Repositories.', modelle=out), open(os.path.join(HERE, 'manifest.json'), 'w', encoding='utf-8'), indent=1, ensure_ascii=False)
T = {'robots': 'Roboter', 'supply': 'Versorgung', 'player': 'Spieler', 'equipment': 'Ausrüstung', 'workshop': 'Werkstatt', 'hangar': 'Hangars', 'base': 'Homebase'}
H = ['<!DOCTYPE html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>E240 Freigabekatalog</title><style>body{font:16px/1.5 system-ui;margin:0 auto;max-width:1280px;padding:24px;background:#f4f8fa;color:#223}img{width:100%;border-radius:10px;display:block;margin:8px 0}h2{margin-top:56px;border-bottom:3px solid #e8a92c}article{background:#fff;border-radius:14px;padding:16px 20px;margin:20px 0}code{font-size:13px;overflow-wrap:anywhere}.m{color:#566}</style><h1>E240 · 25 Modelle im Cozy-Stil</h1><p>Alle Bilder zeigen die exportierten GLBs. Vorher und Nachher haben dieselbe Kamera und dasselbe Licht. Bilder aus einem Browser-Renderer, die native Sichtprüfung in Bevy steht aus.</p><img src="gemeinsam.jpg" alt="Homebase mit Geländewagen, Robotern, Spielern und Versorgung">']
for g, t in T.items():
    H.append(f'<h2>{t}</h2>'); X = set(f for f in os.listdir(os.path.join(REV, g)))
    for k, v in out.items():
        if k.split('/')[0] != g: continue
        n = k.split('/')[1]; F = [f'{n}_vergleich.jpg', f'{n}_lod.jpg']+sorted(f for f in X if f.startswith(n+'_') and not f.endswith(('_vergleich.jpg', '_lod.jpg')) and not any(o != k and o.split('/')[1].startswith(n) and f.startswith(o.split('/')[1]) for o in out)); X -= set(F); d = v['dateien']
        H.append(f'<article><h3>{n}</h3><p class="m">Dreiecke {" / ".join(str(d[l]["dreiecke"]) for l in d)} · vorher {d["lod0"]["original_dreiecke"]} · {v["status"].replace("ue", "ü")}<br><code>{v["modell_sha256"]}</code></p>'+''.join(f'<img loading="lazy" src="{g}/{f}" alt="{html.escape(n)}">' for f in F)+'</article>')
    H += [f'<article><h3>{f[:-4].capitalize()}</h3><img loading="lazy" src="{g}/{f}" alt="{f[:-4]}"></article>' for f in sorted(X) if f.endswith('.jpg')]
open(os.path.join(REV, 'katalog.html'), 'w', encoding='utf-8').write('\n'.join(H)); print(len(out), 'Modelle', sum(len(v['dateien']) for v in out.values()), 'GLBs', 'Fehler:', [k for k, v in out.items() if v['fehler']])
