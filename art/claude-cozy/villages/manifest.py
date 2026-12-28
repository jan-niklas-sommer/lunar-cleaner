"""Schreibt manifest.json aus Bau- und Pruefdaten. Nach bauen.py und pruefen.py aufrufen.   --gleich: baut nichts, vergleicht die GLBs mit den Hashes im Manifest."""
import hashlib, json, os, struct, sys
HIER = os.path.dirname(os.path.abspath(__file__)); W = 'art/claude-cozy/villages/'; DAT = os.path.join(HIER, 'daten')
lade = lambda p: json.load(open(p, encoding='utf-8')); sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest()
def kopf(p):
    b = open(p, 'rb').read(); return json.loads(b[20:20+struct.unpack('<I', b[12:16])[0]])
def modell(k, P):
    d = lade(os.path.join(DAT, k+'.json')); o = d['ordner']; r = P[k]; out = dict(beschreibung=d['beschreibung'], geprueft=not r['fehler'], fehler=r['fehler'], huelle_m=r['huelle'], dateien={}); tex = set()
    for art, f, n in (('grund', '', 'dreiecke'), ('frost', '_frost', 'dreiecke_frost')):
        for l in range(3):
            p = f'{o}/{k}{f}_lod{l}.glb'; q = os.path.join(HIER, p); D = kopf(q); out['dateien'][f'{art}_lod{l}'] = dict(pfad=W+p, sha256=sha(q), bytes=os.path.getsize(q), dreiecke=r[n][l]); tex |= {os.path.basename(i['uri']) for i in D.get('images', [])}
            if art == 'grund' and l == 0: G = D
    A = {n['name']: n['extras'] for n in G['nodes'] if n.get('extras')}; frost = [n for n, e in A.items() if e.get('frost')]
    out.update(clips={a['name']: round(max(G['accessors'][s['input']]['max'][0] for s in a['samplers']), 3) for a in G.get('animations', [])}, frostanker=dict(schnee=sum(A[n]['frost'] != 'eiszapfen' for n in frost), eiszapfen=sum(A[n]['frost'] == 'eiszapfen' for n in frost)),
        lichtanker=[n for n, e in A.items() if e.get('licht')], weitere_anker={n: e['zweck'] for n, e in A.items() if e.get('zweck')}, tueren=d['tueren'], kollision=dict(datei=W+f'daten/{k}.json', kaesten=len(d['kaesten']), zylinder=len(d['zylinder'])), wege=r['wege'], texturen=sorted(tex)); return out
if __name__ == '__main__':
    z = os.path.join(HIER, 'manifest.json')
    if '--gleich' in sys.argv:
        F = [v['pfad'] for m in lade(z)['modelle'].values() for v in m['dateien'].values() if sha(os.path.join(HIER, v['pfad'][len(W):])) != v['sha256']]; print('bytegleich' if not F else F); sys.exit(bool(F))
    P = lade(os.path.join(DAT, 'pruefung.json')); M = {k: modell(k, P) for k in P}
    json.dump(dict(ticket='E246', eigentum='Eigene prozedurale Geometrie und eigene Texturen aus diesem Repository, ohne Fremdmodelle oder fremde Marken.', einheiten='Meter, +X rechts, +Y oben, -Z vorn. Root = Bodenmitte auf Gelaendehoehe', kollision='kaesten = [x0,x1,y0,y1,z0,z1], zylinder = [x,z,r,y0,y1], Tuerblatt = [a0,a1,h0,h1] ab Gelenk, Winkel in Grad um +Y', modelle=M), open(z, 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False)
    print(len(M), 'Modelle', sum(len(m['dateien']) for m in M.values()), 'GLBs', round(sum(v['bytes'] for m in M.values() for v in m['dateien'].values())/1e6, 1), 'MB, geprueft', sum(m['geprueft'] for m in M.values()))
