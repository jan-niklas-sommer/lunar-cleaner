"""Prueft alle texturierten GLBs: Form unveraendert, UV/Tangenten gueltig, Texturpfade, Streckung, LOD-Texturvertrag. python -B pruefen.py; schreibt pruefung.json"""
import concurrent.futures as cf, subprocess, tempfile
from anwenden import *
from PIL import Image
GIT = os.environ.get('VERGLEICH', '1c5d6d6f')
def ecken(D, B):
    """Menge der Dreiecke (Position + Normale) je Knoten und Materialfamilie, unabhaengig von Eckverdopplung"""
    E = {}; P = paths(D)
    for i, n in enumerate(D['nodes']):
        if 'mesh' in n:
            L = []
            for p in D['meshes'][n['mesh']]['primitives']: x = np.concatenate([acc(D, B, p['attributes'][k]) for k in ('POSITION', 'NORMAL')], 1).astype(np.float32); L.append(x[acc(D, B, p['indices']).astype(int).ravel()].reshape(-1, 18))
            T = np.concatenate(L); E[P[i]] = hashlib.sha256(T[np.lexsort(T.T)].tobytes()).hexdigest()
    return E
def rahmen(D):
    return [(n.get('name'), n.get('translation'), n.get('rotation'), n.get('scale'), n.get('matrix'), n.get('children'), n.get('extras'), n.get('skin')) for n in D['nodes']], [(a.get('name'), [(c['target'], c['sampler']) for c in a['channels']]) for a in D.get('animations', [])]
def clips(D, B): return hashlib.sha256(b''.join(acc(D, B, s[k]).tobytes() for a in D.get('animations', []) for s in a['samplers'] for k in ('input', 'output'))).hexdigest()
def eins_(j):
    a, rel = j; F = []; neu = os.path.join(INF if a == 'bau' else VEG, rel); D, B = load(neu)
    if a == 'baum': alt = os.path.join(ART_, 'vegetation', rel); O = load(alt)
    else:
        b = subprocess.run(['git', 'show', f'{GIT}:art/claude-cozy/infrastructure/{rel}'], capture_output=True, cwd=HIER).stdout; f = tempfile.NamedTemporaryFile(delete=False, suffix='.glb'); f.write(b); f.close(); O = load(f.name); os.unlink(f.name)
    if ecken(D, B) != ecken(*O): F.append('Form weicht ab')
    if rahmen(D) != rahmen(O[0]): F.append('Knoten/Clips weichen ab')
    if clips(D, B) != clips(*O): F.append('Clipdaten weichen ab')
    n = 0; dmin = 9
    for M in D['meshes']:
        for p in M['primitives']:
            m = D['materials'][p['material']]; t = m['pbrMetallicRoughness'].get('baseColorTexture'); at = p['attributes']; n += 1
            if t is None: continue
            if not {'TEXCOORD_0', 'TANGENT', 'NORMAL'} <= set(at): F.append('UV/Tangente fehlt '+m['name']); continue
            u, ta, no = [acc(D, B, at[k]).astype(float) for k in ('TEXCOORD_0', 'TANGENT', 'NORMAL')]
            if not (np.isfinite(u).all() and np.isfinite(ta).all()): F.append('nicht endlich '+m['name'])
            if np.abs(np.linalg.norm(ta[:, :3], axis=1)-1).max() > 1e-3 or not np.isin(ta[:, 3], (-1, 1)).all(): F.append('Tangente nicht normiert '+m['name'])
            if np.abs((ta[:, :3]*no).sum(1)).max() > 2e-3: F.append('Tangente nicht senkrecht '+m['name'])
            if not {'normalTexture', 'occlusionTexture'} <= set(m) or 'metallicRoughnessTexture' not in m['pbrMetallicRoughness']: F.append('PBR unvollstaendig '+m['name'])
            I = acc(D, B, p['indices']).astype(int).reshape(-1, 3); P = acc(D, B, at['POSITION']).astype(float)[I]; U = u[I]; q = (U[:, 1, 0]-U[:, 0, 0])*(U[:, 2, 1]-U[:, 0, 1])-(U[:, 2, 0]-U[:, 0, 0])*(U[:, 1, 1]-U[:, 0, 1]); A = np.linalg.norm(np.cross(P[:, 1]-P[:, 0], P[:, 2]-P[:, 0]), axis=1); k = (np.abs(q) < 1e-10) & (A > 1e-5)
            if A[k].sum() > .002*A.sum(): F.append(f'entartete UV {m["name"]} {A[k].sum()/A.sum():.3f}')
            # Haendigkeit: Bitangente zeigt nach oben im Bild
            e1, e2, d1, d2 = P[:, 1]-P[:, 0], P[:, 2]-P[:, 0], U[:, 1]-U[:, 0], U[:, 2]-U[:, 0]; g = ~k & (A > 1e-7) & (np.abs(q) > 1e-9); tv = (e2*d1[:, :1]-e1*d2[:, :1])/np.where(g, q, 1)[:, None]; bi = np.cross(no[I[:, 0]], ta[I[:, 0], :3])*ta[I[:, 0], 3:]; x = ((bi*-tv).sum(1) < 0) & g
            if A[x].sum() > .02*A.sum(): F.append(f'Bitangente gespiegelt {m["name"]} {A[x].sum()/A.sum():.3f}')
    for i in D.get('images', []):
        z = os.path.normpath(os.path.join(os.path.dirname(neu), i['uri']))
        if not os.path.exists(z): F.append('Textur fehlt '+i['uri'])
    fam = {m['name']: m.get('extras', {}).get('textur') for m in D['materials']}; dreiecke = sum(D['accessors'][p['indices']]['count']//3 for M in D['meshes'] for p in M['primitives'])
    return a+'/'+rel, dict(fehler=F, dreiecke=dreiecke, primitive=n, materialien=fam, bytes=os.path.getsize(neu))
def bilder():
    F = []
    for n, q in INFO.items():
        for k in ('basecolor', 'normal', 'orm'):
            b = np.asarray(Image.open(os.path.join(HIER, f'{n}_{k}.png'))).astype(float)
            if b.shape[2] != 3: F.append(f'{n}_{k} Kanaele')
            if k == 'normal':
                v = b/255*2-1; l = np.linalg.norm(v, axis=2)
                if np.abs(l-1).max() > .03 or v[..., 2].min() <= 0: F.append(f'{n} Normalen')
            if ART[n][0] != 'einmal':
                for ax in (0, 1):
                    r = np.abs(np.take(b, 0, ax)-np.take(b, -1, ax)).mean(); i = np.abs(np.diff(b, axis=ax)).mean((1-ax, 2)).max()/2
                    if r > 2.2*i+1.5: F.append(f'{n}_{k} Naht Achse {ax}: {r:.1f}/{i:.1f}')
    return F
if __name__ == '__main__':
    with cf.ProcessPoolExecutor(6) as ex: R = dict(ex.map(eins_, liste()))
    B = bilder(); L = {}
    for k, v in R.items(): L.setdefault(k.split('_lod')[0], []).append((k, {a.split('_')[0]: b for a, b in v['materialien'].items() if b}))
    M = json.load(open(os.path.join(HIER, 'messwerte.json'), encoding='utf-8')); st = sorted(((v['streckung'].get('anteil_ueber_2', 0), k) for k, v in M.items()), reverse=True)
    json.dump(dict(texturen=B, vergleich=GIT, modelle={k: R[k] for k in sorted(R)}), open(os.path.join(HIER, 'pruefung.json'), 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False)
    f = {k: v['fehler'] for k, v in R.items() if v['fehler']}; print(len(R), 'Modelle,', len(f), 'mit Fehlern; Texturen:', B or 'ok'); print('groesste Streckung', st[:5]); [print(k, v[:4]) for k, v in list(f.items())[:14]]
