"""Legt UV0, Tangenten und PBR-Texturen auf fertige GLBs. Positionen, Normalen, Dreiecke, Knoten, Anker, Skins, Collider und Clips bleiben gleich;
Eckpunkte werden nur an UV-Naehten verdoppelt. auflegen(quelle, ziel, regel, texturordner_relativ). Wiederholtes Auflegen ergibt dieselbe Datei."""
import json, math, os, struct, sys, hashlib
HIER = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(os.path.dirname(HIER), 'infrastructure'))
from geo import np, load, acc, paths, matrizen
from cozykit import SZ, DIM, MATS
INFO = json.load(open(os.path.join(HIER, 'texturen.json'), encoding='utf-8'))
# Textur: (Projektion, Kachel u [m], Kachel v [m])
ART = dict(holz=('faser', .9, 1.8), lackholz=('faser', .9, 1.8), email=('kasten', 1.2, 1.2), stein=('kasten', 1.5, 1.5), schindel=('hang', .95, 1.25), schindelfeld=('feld', 3.4, .95), putz=('kasten', 2., 2.), metall=('faser', .7, .7), stoff=('kasten', .55, .55), leder=('kasten', .34, .34), gewebe=('kasten', .19, .19), hirnholz=('einmal', 0, 0), schnee=('kasten', 2., 2.), eis=('kasten', .9, .9), lava=('kasten', .8, .8), moos=('kasten', .5, .5), fenster=('einmal', 0, 0), solar=('kasten', .5, .5),
 rinde_kiefer=('rund', .62, .9), rinde_eiche=('rund', .7, 1.1), rinde_birke=('rund', .55, .7), nadelzweig=('zweig', .55, .55), birkenlaub=('zweig', .42, .42), eichenlaub=('zweig', .75, .75), weidenlaub=('zweig', .34, .34))
eins = lambda v: v/(np.linalg.norm(v, axis=-1, keepdims=True)+1e-30)
def teile(P, I):
    """Dreiecke, die eine Kante teilen, gehoeren zusammen"""
    _, w = np.unique(np.round(P*2e4).astype(np.int64), axis=0, return_inverse=True); w = w.ravel()[I]; E = np.sort(np.concatenate([w[:, [0, 1]], w[:, [1, 2]], w[:, [2, 0]]]), 1); ok = E[:, 0] != E[:, 1]; t = np.tile(np.arange(len(I)), 3)[ok]; E = E[ok]
    _, e = np.unique(E[:, 0]*(w.max()+1)+E[:, 1], return_inverse=True); par = np.arange(len(I))
    while True:
        m = np.full(e.max()+1, len(I)); np.minimum.at(m, e, par[t]); n = par.copy(); np.minimum.at(n, t, m[e]); n = n[n]
        if (n == par).all(): return np.unique(par, return_inverse=True)[1]
        par = n
def achsen(N, A):
    """Laengsachse = Richtung mit der geringsten Flaechenausrichtung"""
    C = np.einsum('i,ij,ik->jk', A, N, N)/A.sum(); w, V = np.linalg.eigh(C)
    if (w[2]-w[0]) < .16*w[2]: return np.eye(3)[[1, 0, 2]], False
    a = V[:, 0]; a = a*(1 if a[np.abs(a).argmax()] > 0 else -1); s = np.abs(N@a) < .5
    if not s.any(): return np.eye(3)[[1, 0, 2]], False
    q = eins(N[s]-(N[s]@a)[:, None]*a); g = A[s]; k = np.abs(q@q[g.argsort()[-60:]].T); b = q[g.argsort()[-60:]][(g[:, None]*(k > .985)).sum(0).argmax()]; c = np.cross(a, b); voll = (g*((np.abs(q@b) > .985) | (np.abs(q@c) > .985))).sum()/g.sum(); return np.array([a, b, c]), voll < .55
def lage(T, n0):
    """Rahmen einer Platte: Normale, waagerecht, bergauf"""
    v = np.array([0, 1., 0])-n0[1]*n0
    if np.linalg.norm(v) < .25: v = np.array([0, 0, 1.])-n0[2]*n0
    v = eins(v); return np.cross(v, n0), v
def uv_teil(T, N, art, ku, kv, seed, holzpunkte, faktor, stumpf=False):
    """T [n,3,3] -> UV [n,3,2]"""
    r = np.random.default_rng(seed); A = np.linalg.norm(np.cross(T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]), axis=1)/2+1e-12; c0 = T.reshape(-1, 3).mean(0); ku, kv = ku*faktor, kv*faktor; o = r.uniform(0, 1, 2)
    if art in ('einmal', 'feld', 'hang'):
        i = np.argmax((np.abs(N@N.T) > .97)@A) if len(N) < 3000 else A.argmax(); n0 = N[i]; u, v = lage(T, n0); a, b = (T-c0)@u, (T-c0)@v
        w = (T-c0)@n0; tief = (w-w.min())/(np.ptp(w)+1e-9)*(np.ptp(w) > 1e-5); seite = np.abs(N@n0) < .6
        if art == 'einmal':                                                                                                             # Schmalseiten laufen nach innen statt zu einem Strich zu werden
            q = np.where(seite[:, None], 1-.22*(1-tief), 1.); a, b = a.copy(), b.copy(); ma, mb = (a.min()+a.max())/2, (b.min()+b.max())/2; sa, sb = np.ptp(a)+1e-9, np.ptp(b)+1e-9; return np.stack([.5+.98*(a-ma)*q/sa, .5-.98*(b-mb)*q/sb], -1)
        if art == 'hang': f = np.abs(N@n0) > .5; g = np.abs(N@u) > np.abs(N@v); return np.where(f[:, None, None], np.stack([a/ku+o[0], -b/kv+o[1]], -1), np.where(g[:, None, None], np.stack([w/ku+o[0], -b/kv+o[1]], -1), np.stack([a/ku+o[0], -w/kv+o[1]], -1)))
        h = np.ptp(b); z = max(1, round(h/1.22/kv)); q = h/1.22/z if h/kv > 1.05 else h; k = int(r.integers(4)); vv = 1-(b-b.min())/(q*4)-k/4; laengs = np.abs(N@u) > np.abs(N@v); return np.where((seite & laengs)[:, None, None], np.stack([w/ku+k*.5/4, vv], -1), np.where((seite & ~laengs)[:, None, None], np.stack([a/ku+k*.5/4, vv.mean()+w/(q*4)], -1), np.stack([a/ku+k*.5/4, vv], -1)))
    if art == 'zweig':
        p = T.reshape(-1, 3); w, V = np.linalg.eigh(np.cov((p-c0).T)); n0, q, l = V[:, 0], V[:, 1], V[:, 2]; t = (T-c0)@l; lo, hi = t.min(), t.max(); L = hi-lo
        def ab(m): x = p[m]; return np.linalg.norm(x[:, None]-holzpunkte[None], axis=2).min() if len(holzpunkte) else -x[:, 1].mean()
        tt = t.ravel(); s = 1 if ab(tt < lo+.12*L) <= ab(tt > hi-.12*L) else -1                                                          # Spitzen zeigen vom Holz weg
        a, w = (T-c0)@q, (T-c0)@n0; g = np.argmax(np.abs(np.stack([N@n0, N@q, (N@l)*.8], 1)), 1)[:, None]; return np.stack([np.where(g == 1, w, a)/ku+o[0], -s*np.where(g == 2, w, t)/kv+o[1]], -1)
    F, rund = achsen(N, A); a, b, c = F; X, Yb, Zc = [(T-c0)@e for e in F]
    if art == 'kasten' or stumpf: rund = False
    if stumpf: F = np.eye(3)[[1, 0, 2]]; a, b, c = F; X, Yb, Zc = [(T-c0)@e for e in F]
    if art == 'rund' and not stumpf: rund = True
    d = np.abs(N@F.T); d[:, 0] *= .72 if rund else 1.; g = d.argmax(1); U = np.where((g == 1)[:, None], Zc, Yb); V = np.where((g == 0)[:, None], Zc, X); uv = np.stack([U/ku+o[0]+g[:, None]*.37, V/kv+o[1]], -1)
    if rund:
        m = g != 0; ct = T.mean(1); t = (ct-c0)@a; L = np.ptp(t)+1e-9; R0 = np.sqrt(np.average(((ct-c0)@b)[m]**2+((ct-c0)@c)[m]**2, weights=A[m])) if m.any() else 1; mitte = lambda x: np.zeros((*np.shape(x), 2)); Q = np.stack([(ct-c0)@b, (ct-c0)@c], 1)
        if L > 3*np.sqrt(A.sum()/max(L, 1e-6)/6.3*1.0+1e-9) or art == 'rund':
            K = np.linspace(t.min(), t.max(), 26); s = max(L/14, 1e-4); G = np.exp(-.5*((K[:, None]-t[None])/s)**2)*A; M = (G@Q)/(G.sum(1)[:, None]+1e-30); mitte = lambda x: np.stack([np.interp(x, K, M[:, 0]), np.interp(x, K, M[:, 1])], -1)
        e = np.stack([Yb, Zc], -1)-mitte(X); wi = np.arctan2(e[..., 1], e[..., 0]); cm = np.arctan2(*(eins(e.mean(1)).T[::-1])); wi = cm[:, None]+(wi-cm[:, None]+np.pi) % (2*np.pi)-np.pi; R = np.median(np.linalg.norm(e[m], axis=-1)) if m.any() else R0; k = max(1, round(2*math.pi*R/ku)); q = max(.30, min(1.6, 2*math.pi*R/k/ku)); uv = np.where(m[:, None, None], np.stack([wi/(2*np.pi)*k+o[0], X/(kv*q)+o[1]], -1), uv)      # duenne Aeste: Muster verkleinert statt gestaucht
    return uv
def auflegen(quelle, ziel, regel, rel, faktor=1., farbe=None, festlassen=lambda pfad: False, samen=''):
    """regel(material) -> Texturname oder None. farbe(material, linearer Faktor) -> neuer Faktor."""
    D, B = load(quelle); D = json.loads(json.dumps(D)); buf = bytearray(); views, accs, mats, mi, tex, img = [], [], [], {}, {}, []; W = matrizen(D); P = paths(D); stat = dict(uv_dreiecke=0, streckung=[])
    def roh(b, target=None):
        while len(buf) % 4: buf.append(0)
        v = dict(buffer=0, byteOffset=len(buf), byteLength=len(b)); buf.extend(b); views.append(v if not target else dict(v, target=target)); return len(views)-1
    def neu(a, typ, target=None, mm=False):
        a = np.ascontiguousarray(a); c = {'f': 5126, 'I': 5125, 'H': 5123, 'B': 5121}[a.dtype.char.replace('L', 'I')]; e = dict(bufferView=roh(a.tobytes(), target), componentType=c, count=len(a), type=typ)
        if mm: e['min'], e['max'] = [float(x) for x in a.min(0)], [float(x) for x in a.max(0)]
        accs.append(e); return len(accs)-1
    alt = {}
    def kopie(i, target=None):
        if (i, target) not in alt:
            a = dict(D['accessors'][i]); v = D['bufferViews'][a['bufferView']]; w = SZ[a['componentType']]*DIM[a['type']]; st = v.get('byteStride', w); o = v.get('byteOffset', 0)+a.pop('byteOffset', 0); a['bufferView'] = roh(b''.join(B[o+k*st:o+k*st+w] for k in range(a['count'])) if st != w else B[o:o+w*a['count']], target); accs.append(a); alt[i, target] = len(accs)-1
        return alt[i, target]
    def bild(name, clamp):
        if (name, clamp) not in tex: img.append(name) if name not in img else None; tex[name, clamp] = len(tex)
        return dict(index=tex[name, clamp])
    def material(i, glatt=False):
        m = json.loads(json.dumps(D['materials'][i])); n = m['name']; t = None if glatt else regel(n); k = (n, glatt)
        if k in mi: return mi[k]
        p = m.setdefault('pbrMetallicRoughness', {}); [p.pop(x, None) for x in ('baseColorTexture', 'metallicRoughnessTexture')]; [m.pop(x, None) for x in ('normalTexture', 'occlusionTexture', 'emissiveTexture')]; b = n if n in MATS else n.rsplit('_', 1)[0]; ex = m.pop('extras', {}); ex.pop('textur', None); ex.pop('farbe_linear', None)
        if b in MATS and 'assets' not in quelle and 'vegetation' not in quelle:                                             # Ausgangswerte der Palette, damit erneutes Auflegen nicht verrechnet
            c, me, ro, *x = MATS[b]; p['baseColorFactor'] = [((v/255+.055)/1.055)**2.4 if v > 10 else v/255/12.92 for v in bytes.fromhex(c)]+[p.get('baseColorFactor', [1]*4)[3]]; p['metallicFactor'], p['roughnessFactor'] = me, ro
        if t:
            f = p.get('baseColorFactor', [1, 1, 1, 1]); f = list(farbe(n, f)) if farbe else f; q = INFO[t]; cl = ART[t][0] == 'einmal'; ex.update(textur=t, farbe_linear=[round(v, 5) for v in f[:3]])
            p['baseColorFactor'] = [round(min(1., v/max(w, .05)), 5) for v, w in zip(f, q['mittel_linear'])]+[f[3]]
            if t in ('fenster', 'hirnholz'): p['baseColorFactor'] = [1., 1., 1., f[3]]
            p['roughnessFactor'] = round(min(1., p.get('roughnessFactor', 1)/q['rauheit']), 4); p['metallicFactor'] = round(min(1., p.get('metallicFactor', 1)/q['metall']), 4) if q['metall'] else 0.
            p['baseColorTexture'] = bild(t+'_basecolor', cl); p['metallicRoughnessTexture'] = bild(t+'_orm', cl); m['occlusionTexture'] = bild(t+'_orm', cl); m['normalTexture'] = bild(t+'_normal', cl)
            if 'emissiveFactor' in m: m['emissiveTexture'] = bild(t+('_emissive' if 'emissive' in q['extra'] else '_basecolor'), cl); m['emissiveFactor'] = [.80, .74, .62] if t == 'fenster' else m['emissiveFactor']
        if ex: m['extras'] = ex
        mats.append(m); mi[k] = len(mats)-1; return mi[k]
    meshes = []
    for ni, n in enumerate(D['nodes']):
        if 'mesh' not in n: continue
        M = D['meshes'][n['mesh']]; pr = M['primitives']; name = lambda p: D['materials'][p['material']]['name']; lass = 'skin' in n or n['name'].startswith('COL_') or festlassen(P.get(ni, '')); out = []
        X = [None if lass or not regel(name(p)) else (acc(D, B, p['attributes']['POSITION']), acc(D, B, p['attributes']['NORMAL']), acc(D, B, p['indices']).astype(np.int64).reshape(-1, 3)) for p in pr]
        G = [i for i, x in enumerate(X) if x]
        if G:
            R = W.get(ni, np.eye(4)); of = 0; Pa, Ia = [], []
            for i in G: Pa.append(X[i][0]); Ia.append(X[i][2]+of); of += len(X[i][0])
            Pw = np.concatenate(Pa).astype(float); I = np.concatenate(Ia); quer = np.concatenate([np.full(len(x), j) for j, x in enumerate(Ia)])
            Tr = Pw[I]; gn = np.cross(Tr[:, 1]-Tr[:, 0], Tr[:, 2]-Tr[:, 0]); gn = eins(gn); S = R[:3, :3]; Rr = eins(S.T).T if abs(np.linalg.det(S)) > 1e-12 else np.eye(3)
            Tw = Tr@Rr.T; Nw = gn@Rr.T; arten = [regel(name(pr[i])) for i in G]; g = teile(Pw, I); hp = np.concatenate([Tw[quer == j].reshape(-1, 3) for j, t in enumerate(arten) if t.startswith('rinde')] or [np.zeros((0, 3))]); hp = np.unique(np.round(hp, 3), axis=0); UV = np.zeros((len(I), 3, 2)); og = np.argsort(g, kind='stable'); kanten = np.r_[0, np.flatnonzero(np.diff(g[og]))+1, len(og)]
            for a, e in zip(kanten[:-1], kanten[1:]):
                idx = og[a:e]; fam = [arten[j] for j in quer[idx]]
                for t in sorted(set(fam)):
                    k = idx[[f == t for f in fam]]; ar, ku, kv = ART[t]; c = np.round(Tw[k].reshape(-1, 3).mean(0), 2); sd = int.from_bytes(hashlib.md5((samen+t+repr((c+0.).tolist())).encode()).digest()[:4], 'little'); UV[k] = uv_teil(Tw[k], Nw[k], ar, ku, kv, sd, hp, faktor, samen.endswith('root_stump'))
        z = 0
        for i, p in enumerate(pr):
            if X[i] is None:
                q = dict(p, attributes={k: kopie(v, 34962) for k, v in p['attributes'].items() if k not in ('TANGENT',) and not (k.startswith('TEXCOORD') and not lass)}, material=material(p['material'], True)); q['indices'] = kopie(p['indices'], 34963); out.append(q); continue
            pos, nor, ix = X[i]; uv = UV[z:z+len(ix)]; z += len(ix); uv = uv-np.floor(uv.min((0, 1))) if ART[regel(name(p))][0] != 'einmal' else uv; uv = uv.astype(np.float32); T = pos[ix].astype(float); e1, e2 = T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]; d1, d2 = (uv[:, 1]-uv[:, 0]).astype(float), (uv[:, 2]-uv[:, 0]).astype(float); det = d1[:, 0]*d2[:, 1]-d2[:, 0]*d1[:, 1]
            ent = np.abs(det) < 1e-12; dd = np.where(ent, 1, det)[:, None]; tu = (e1*d2[:, 1:]-e2*d1[:, 1:])/dd; tv = (e2*d1[:, :1]-e1*d2[:, :1])/dd; fl = np.linalg.norm(np.cross(e1, e2), axis=1)/2
            su, sv = np.linalg.norm(tu, axis=1), np.linalg.norm(tv, axis=1)*(ART[regel(name(p))][1] or 1)/(ART[regel(name(p))][2] or 1); stat['uv_dreiecke'] += len(ix); stat['streckung'].append(np.stack([np.maximum(su, sv)/np.maximum(np.minimum(su, sv), 1e-9)*np.where(ent, np.inf, 1), fl, np.full(len(ix), ART[regel(name(p))][0] in ('einmal', 'feld'))], 1))
            tu = np.where(ent[:, None], e1, tu); h = np.where(ent, 1., np.sign(np.einsum('ij,ij->i', np.cross(gn_ := eins(np.cross(e1, e2)), tu), -tv))); h = np.where(h == 0, 1., h)
            ecke = np.stack([np.repeat(np.round(uv.reshape(-1, 2)*4096).astype(np.int64), 1, 0)[:, 0], np.round(uv.reshape(-1, 2)*4096).astype(np.int64)[:, 1], ix.ravel(), np.repeat(h, 3).astype(np.int64)], 1); _, erst, inv = np.unique(ecke, axis=0, return_index=True, return_inverse=True); inv = inv.ravel()
            rang = np.argsort(np.argsort(erst)); inv = rang[inv]; erst = np.sort(erst); vi = ix.ravel()[erst]; ta = np.zeros((len(erst), 3)); np.add.at(ta, inv, np.repeat(eins(tu)*fl[:, None], 3, 0)); nn = eins(nor[vi].astype(float)); ta = ta-(ta*nn).sum(1)[:, None]*nn; schlecht = np.linalg.norm(ta, axis=1) < 1e-9; ers = np.cross(nn, np.where(np.abs(nn[:, :1]) < .8, [[1., 0, 0]], [[0, 1., 0]])); ta = eins(np.where(schlecht[:, None], ers, ta))
            at = dict(POSITION=neu(pos[vi].astype(np.float32), 'VEC3', 34962, True), NORMAL=neu(nor[vi].astype(np.float32), 'VEC3', 34962), TEXCOORD_0=neu(uv.reshape(-1, 2)[erst], 'VEC2', 34962), TANGENT=neu(np.c_[ta, np.repeat(h, 3)[erst]].astype(np.float32), 'VEC4', 34962)); m = len(erst) < 65535
            out.append(dict({k: v for k, v in p.items() if k not in ('attributes', 'indices', 'material')}, attributes=at, indices=neu(inv.astype(np.uint16 if m else np.uint32), 'SCALAR', 34963), material=material(p['material'])))
        meshes.append(dict(M, primitives=out)); n['mesh'] = len(meshes)-1
    for s in D.get('skins', []): s['inverseBindMatrices'] = kopie(s['inverseBindMatrices'])
    for a in D.get('animations', []):
        for s in a['samplers']: s['input'], s['output'] = kopie(s['input']), kopie(s['output'])
    D.update(meshes=meshes, accessors=accs, bufferViews=views, materials=mats)
    for k in ('images', 'textures', 'samplers'): D.pop(k, None)
    if img: D['samplers'] = [dict(magFilter=9729, minFilter=9987, wrapS=w, wrapT=w) for w in (10497, 33071)]; D['images'] = [dict(name=n, uri=f'{rel}/{n}.png', mimeType='image/png') for n in img]; [d.pop('mimeType') for d in D['images']]; D['textures'] = [dict(name=n, source=img.index(n), sampler=int(c)) for n, c in tex]
    while len(buf) % 4: buf.append(0)
    D['buffers'] = [dict(byteLength=len(buf))]; j = json.dumps(D, separators=(',', ':'), ensure_ascii=False).encode(); j += b' '*(-len(j) % 4); os.makedirs(os.path.dirname(os.path.abspath(ziel)), exist_ok=True); open(ziel, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(buf))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(buf), b'BIN\0')+bytes(buf))
    if stat['streckung']:
        s = np.concatenate(stat['streckung']); f = s[s[:, 2] == 0]; stat['streckung'] = dict(anteil_ueber_2=round(float(f[f[:, 0] > 2.05, 1].sum()/max(f[:, 1].sum(), 1e-9)), 4)) if len(f) else {}
    else: stat['streckung'] = {}
    return dict(stat, texturen=sorted({m['extras']['textur'] for m in mats if 'textur' in m.get('extras', {})}))
