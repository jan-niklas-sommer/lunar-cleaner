"""Schreibt manifest.json: Texturen, Modelle, Effektatlanten mit SHA-256. Nach pruefen.py aufrufen."""
from anwenden import *
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
P = json.load(open(os.path.join(HIER, 'pruefung.json'), encoding='utf-8'))['modelle']; W = 'art/claude-cozy/'; T, M = {}, {}
for n, q in INFO.items():
    T[n] = dict(groesse_px=q['groesse'], mittel_linear=q['mittel_linear'], kachel_m=ART[n][1:] if ART[n][1] else 'einmal je Flaeche', dateien={k: dict(pfad=f'{W}texturen/{n}_{k}.png', farbraum='sRGB' if k in ('basecolor', 'emissive') else 'linear', sha256=sha(os.path.join(HIER, f'{n}_{k}.png'))) for k in ['basecolor', 'normal', 'orm']+q['extra']})
for a, r in liste():
    p = os.path.join(INF if a == 'bau' else VEG, r); D = load(p)[0]; v = P[a+'/'+r]; k = ('infrastructure/' if a == 'bau' else 'vegetation/')+r; M[W+k] = dict(sha256=sha(p), bytes=v['bytes'], dreiecke=v['dreiecke'], primitive=v['primitive'], texturen=sorted(i['uri'] for i in D.get('images', [])), geprueft=not v['fehler'], **({} if a == 'bau' else dict(vorlage=dict(pfad='art/vegetation/'+r, sha256=sha(os.path.join(ART_, 'vegetation', r))))))
E = json.load(open(os.path.join(CO, 'effekte', 'atlas.json'), encoding='utf-8'))['blaetter']; K = 'infrastructure/kollision.json'
json.dump(dict(eigentum='Alle Texturen und Atlanten sind eigene prozedurale Malerei aus diesem Repository, ohne Fremdmaterial.', orm='R Okklusion, G Rauheit, B Metall', texturen=T, modelle=M, effekte={k: dict(pfad=W+'effekte/'+v['datei'], sha256=v['sha256']) for k, v in E.items()}, kollision=dict(pfad=W+K, sha256=sha(os.path.join(CO, K)))), open(os.path.join(HIER, 'manifest.json'), 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False); print(len(T), 'Texturen', len(M), 'Modelle', len(E), 'Atlanten')
