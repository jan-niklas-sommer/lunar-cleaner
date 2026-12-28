"""Kopiert texturierte GLBs und Texturen in einen Zielordner und setzt die Texturpfade neu. python -B umpfaden.py ZIEL [--praefix ../texturen]
Ergebnis: ZIEL/modelle/<name>.glb, ZIEL/texturen/*.png. Quelldateien bleiben unveraendert."""
import argparse, json, os, shutil, struct
from anwenden import HIER, INF, VEG, liste
def neu(q, z, pr):
    b = open(q, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; D = json.loads(b[20:20+n]); rest = b[20+n:]
    for i in D.get('images', []): i['uri'] = pr+'/'+i['uri'].rsplit('/', 1)[1]
    j = json.dumps(D, separators=(',', ':'), ensure_ascii=False).encode(); j += b' '*(-len(j) % 4); open(z, 'wb').write(struct.pack('<4sII', b'glTF', 2, 20+len(j)+len(rest))+struct.pack('<I4s', len(j), b'JSON')+j+rest)
if __name__ == '__main__':
    p = argparse.ArgumentParser(); p.add_argument('ziel'); p.add_argument('--praefix', default='../texturen'); a = p.parse_args(); [os.makedirs(os.path.join(a.ziel, d), exist_ok=True) for d in ('modelle', 'texturen')]; L = liste()
    for g, r in L: neu(os.path.join(INF if g == 'bau' else VEG, r), os.path.join(a.ziel, 'modelle', os.path.basename(r)), a.praefix)
    T = [f for f in os.listdir(HIER) if f.endswith('.png')]; [shutil.copyfile(os.path.join(HIER, f), os.path.join(a.ziel, 'texturen', f)) for f in T]; print(len(L), 'Modelle,', len(T), 'Texturen')
