"""Baukasten fuer die weiche Figur: alles in der stehenden Grundhaltung modelliert (Meter, +Y oben, -Z vorn) und mit weichen Gewichten an das vorhandene Skelett gehaengt.
Gruppen (m.use) bestimmen nur die Gewichtung. Haende bleiben als Knoten des Vertrags starr am Handgelenk, Fingergelenke und Handflaeche unveraendert."""
import os, sys, tempfile
HIER = os.path.dirname(os.path.abspath(__file__)); CO = os.path.dirname(HIER); sys.path[:0] = [os.path.join(CO, k) for k in ('nature', 'discoveries', 'texturen', 'infrastructure')]
from naturkit import *
from naturkit import haut as _haut
import cozykit
HIER = os.path.dirname(os.path.abspath(__file__))
from cozykit import export, load
from geo import np, matrizen, acc
ALT = os.path.join(os.path.dirname(CO), 'infrastructure', 'player', 'models')
JOINTS = ['Wurzel', 'Joint_Head', 'Joint_Shoulder_L', 'Joint_Elbow_L', 'Joint_Hand_L', 'Joint_Hip_L', 'Joint_Knee_L', 'Joint_Shoulder_R', 'Joint_Elbow_R', 'Joint_Hand_R', 'Joint_Hip_R', 'Joint_Knee_R']
J = {n: i for i, n in enumerate(JOINTS)}
_D, _B = load(os.path.join(ALT, 'host_lod0.glb')); _W = matrizen(_D); RUHE = {n['name']: _W[i] for i, n in enumerate(_D['nodes']) if n['name'].startswith('Joint_') and 'inger' not in n['name']}
ORT = {k: tuple(v[:3, 3]) for k, v in RUHE.items()}
st = lambda a, b, x: (lambda t: t*t*(3-2*t))(np.clip((x-a)/(b-a), 0, 1))                          # weiche Stufe
def hand_welt(s, p): return tuple((RUHE['Joint_Hand_'+('R' if s > 0 else 'L')] @ np.array([*p, 1.]))[:3])
def fest(j): return lambda P: _w(len(P), {j: np.ones(len(P))})
def _w(n, d):
    W = np.zeros((n, len(JOINTS)))
    for k, v in d.items(): W[:, J[k]] += v
    return W
def g_hals(P): t = st(1.44, 1.56, P[:, 1]); return _w(len(P), {'Wurzel': 1-t, 'Joint_Head': t})
def g_schal(P): t = st(1.45, 1.62, P[:, 1])*.62; return _w(len(P), {'Wurzel': 1-t, 'Joint_Head': t})
def g_rumpf_sitz(P): t = st(.95, .80, P[:, 1])*.96; r = st(-.09, .09, P[:, 0]); return _w(len(P), {'Wurzel': 1-t, 'Joint_Hip_L': t*(1-r), 'Joint_Hip_R': t*r})
def g_rumpf(P):
    t = st(.95, .70, P[:, 1])*.80; r = st(-.09, .09, P[:, 0]); return _w(len(P), {'Wurzel': 1-t, 'Joint_Hip_L': t*(1-r), 'Joint_Hip_R': t*r})
def g_arm(s):
    q = 'R' if s > 0 else 'L'; S, E, H = (np.array(ORT[f'Joint_{k}_{q}']) for k in ('Shoulder', 'Elbow', 'Hand')); G = np.array(hand_welt(s, (s*.070, -.047, .105)))
    a = (E-S)/np.linalg.norm(E-S); b = (G-E)/np.linalg.norm(G-E); L = np.linalg.norm(G-E)
    def f(P):
        d = (P-S)@a; quer = (P[:, 0]-S[0])*s; k = st(-.13, .05, np.maximum(d*.9, quer*.9)); e = st(-.075, .075, (P-E)@norm_(a+b)); h = st(L-.085, L-.012, (P-E)@b)
        return _w(len(P), {'Wurzel': 1-k, 'Joint_Shoulder_'+q: k*(1-e), 'Joint_Elbow_'+q: k*e*(1-h), 'Joint_Hand_'+q: k*e*h})
    return f
norm_ = lambda v: v/np.linalg.norm(v)
def g_bein(s):
    q = 'R' if s > 0 else 'L'; h = 'Joint_Hip_'+q; k = 'Joint_Knee_'+q
    def f(P): t = st(.545, .375, P[:, 1]); o = st(.96, .84, P[:, 1]); return _w(len(P), {'Wurzel': 1-o, h: o*(1-t), k: o*t})
    return f
GEW = {'Rumpf': g_rumpf, 'Oben': fest('Wurzel'), 'Hals': g_hals, 'Schal': g_schal, 'Kopf': fest('Joint_Head'), **{f'{n}_{q}': f(s) for q, s in (('L', -1), ('R', 1)) for n, f in (('Arm', g_arm), ('Bein', g_bein), ('Stiefel', lambda s, q=q: fest('Joint_Knee_'+q)))}}

class Figur(Cozy):
    def __init__(self, lod):
        super().__init__(lod); self.node('Ground')
        for g in GEW: self.node(g)
        self.parts.append(('Rumpf', '', []))
    roh = Natur.roh
    def stufe(self, a, b, c): return (a, b, c)[self.lod]
def fl(m, mat, R, zu=True, aus=None, kappen=(False, False), vn=None, w=0.):
    """Haut mit automatischem Umlauf: geschlossene Ringe nach aussen, offene Felder in Richtung aus"""
    R = [list(r) for r in R]; A = np.array(R, float); d1 = np.roll(A, -1, 1)-A; v = 0.
    Q = np.cross(d1[:-1, :-1 if not zu else None], (A[1:]-A[:-1])[:, :-1 if not zu else None])
    if aus is not None: v = (Q@np.array(aus, float)).sum()
    else: c = A.mean(1, keepdims=True); v = (Q*(A[:-1]-(c[:-1]+c[1:])/2)[:, :Q.shape[1]]).sum()
    if v < 0:
        M = mat; n = len(R[0]); R = [r[::-1] for r in R]; mat = (lambda i, j: M(i, (n-2-j) % n)) if callable(M) else M
    _haut(m, mat, R, zu, vn, w, kappen)
def rund(y, rx, rz, n, cx=0., cz=0., e=2., f=None):
    """Ring um die Hochachse, Winkel 0 = vorn, +90 Grad = rechts (+X). f(a) = Zuschlag in Metern"""
    P = lambda v: math.copysign(abs(v)**(2/e), v); o = []
    for i in range(n): a = TAU*i/n; d = f(a) if f else 0.; o.append((cx+(rx+d)*P(math.sin(a)), y, cz-(rz+d)*P(math.cos(a))))
    return o
class Huelle:
    """Rumpfform aus Schluesselringen (y, rx, rz, cz) mit Faltenwurf. ort(y, a, h) = Punkt h Meter vor dem Stoff"""
    def __init__(self, K, falten=None, e=2.15): self.K, self.falten, self.e = K, falten or (lambda y, a: 0.), e
    def mass(self, y):
        K = self.K; i = max(0, min(len(K)-2, next((k-1 for k in range(1, len(K)) if y <= K[k][0]), len(K)-2))); f = min(max((y-K[i][0])/(K[i+1][0]-K[i][0]), 0), 1); a, b, c, d = K[max(0, i-1)], K[i], K[i+1], K[min(len(K)-1, i+2)]
        return [.5*(2*q+(r-p)*f+(2*p-5*q+4*r-z)*f*f+(3*q-p-3*r+z)*f**3) for p, q, r, z in zip(a[1:], b[1:], c[1:], d[1:])]
    def ort(self, y, a, h=0.):
        rx, rz, cz = self.mass(y); d = self.falten(y, a)+h; P = lambda v: math.copysign(abs(v)**(2/self.e), v); return (rx+d)*P(math.sin(a)), y, cz-(rz+d)*P(math.cos(a))
    def ring(self, y, n, h=0.): return [self.ort(y, TAU*i/n, h) for i in range(n)]
    def x(self, y, x, h=0., hinten=False):
        """Punkt an Breite x auf der Vorder- oder Rueckseite"""
        rx, rz, cz = self.mass(y); q = min(.98, abs(x)/(rx+h)); a = math.asin(q**(self.e/2)); a = math.copysign(a, x); return self.ort(y, math.pi-a if hinten else a, h)
def auflage(m, mat, f, ru, rv, h, e=4., n=None, k=None, rand=None, tief=.004, kissen=.5):
    """Aufgesetztes weiches Teil (Tasche, Flicken, Glas) auf einer Flaeche f(u, v, hoehe); Umriss = Superellipse. rand = zweites Material fuer den Saum"""
    n = m.stufe(n or 40, 20, 12); S = [(0., 1.), (.45, 1.), (.78, 1-.12*kissen), (.90, 1-.32*kissen), (.965, 1-.62*kissen), (1., .0), (1.0, None)] if m.lod < 2 else [(0., 1.), (.85, .85), (1., 0.), (1., None)]
    P = lambda v: math.copysign(abs(v)**(2/e), v); R = []
    for r, q in S: R.append([f(ru*r*P(math.cos(TAU*i/n)), rv*r*P(math.sin(TAU*i/n)), -tief if q is None else h*q) for i in range(n)])
    _auf(m, mat, rand, R, np.array(f(0, 0, h+.05))-np.array(R[0][0]))
def _auf(m, mat, rand, R, aus):
    A = np.array(R[1]); c = np.array(R[0][0]); t = np.cross(A-c, np.roll(A, -1, 0)-c).sum(0)
    if t@aus > 0: R = [r[::-1] for r in R]
    g = 3 if m.lod < 2 else 1; _haut(m, (lambda i, j: rand if i >= g else mat) if rand else mat, R)
def zotte(m, mat, o, d, S, l, b, bieg=.35, dick=.55, vn=None, w=.55, seit=0., fein=False):
    """pralles Fellbueschel: o Fuss, d Richtung, S Breitenrichtung; bieg kippt die Spitze zur Oberseite hin nach unten"""
    d = norm(d); N = norm(cross(S, d)); S = cross(d, N); n = m.stufe(5, 4, 3); K = ((0., .72), (.34, 1.), (.72, .80), (.93, .40), (1., 0.)) if m.lod == 0 and fein else ((0., .72), (.40, 1.), (.82, .62), (1., 0.)) if m.lod == 0 else ((0., .7), (.42, 1.), (1., 0.)); R = []
    for t, r in K: c = add(o, add(mul(d, l*t), add(mul(N, -bieg*l*t*t), mul(S, seit*l*t*t)))); R.append([add(c, add(mul(S, b*r*math.cos(TAU*j/n+.3)), mul(N, b*dick*r*math.sin(TAU*j/n+.3)))) for j in range(n)])
    fl(m, mat, R, vn=vn, w=w if vn else 0)
def pelz(m, bahn, reihen, anz, l, b, seed, farben=('PelzTief', 'Pelz', 'PelzHell'), ohne=lambda t: False, fein=False):
    """Pelzbesatz entlang einer geschlossenen Bahn. bahn(t) -> (Ort, laengs, aussen, vorn). reihen = [(Winkel von aussen nach vorn, Radius, Farbe, Laengenfaktor)]"""
    z = random.Random(seed); anz = max(8, round(anz*m.stufe(1, .62, .40))); g = m.stufe(1, 1.32, 1.75)
    for i, (w, r, f, k) in enumerate(reihen):
        if m.lod == 2 and i % 2: continue
        for j in range(anz):
            t = ((j+(i % 2)*.5+z.uniform(-.22, .22))/anz) % 1; o, T, A, V = bahn(t); weg = ohne(t); u = w+z.uniform(-.20, .20); D = add(mul(A, math.cos(u)), mul(V, math.sin(u))); d = add(D, mul(T, z.uniform(-.32, .32))); q = z.random(); la, sb, bi, se = z.uniform(.82, 1.18), z.uniform(.9, 1.15), z.uniform(-.2, .4), z.uniform(-.35, .35)
            if weg: continue
            zotte(m, farben[max(0, min(2, f+(1 if q > .90 else -1 if q < .08 else 0)))], add(o, mul(D, r)), d, T, l*k*la, b*g*sb, bi, .75, D, .80, se, fein)
def bahn_ring(P, mitte=None, achse=Y):
    """geschlossene Bahn durch die Punktliste P; aussen = weg von der Mitte, vorn = achse"""
    n = len(P); mitte = mitte or schwer(P)
    def f(t):
        x = (t % 1)*n; i = int(x) % n; q = x-int(x); a, b = P[i], P[(i+1) % n]; o = mix(a, b, q); T = norm(sub(P[(i+2) % n], P[i-1])); V = norm(sub(achse, mul(T, dot(achse, T)))); A = cross(T, V); A = A if dot(A, sub(o, mitte)) > 0 else mul(A, -1); return o, T, A, V
    return f
def wulst(m, mat, P, r, n=10, muster=None):
    """dicke geschlossene Rolle entlang P; r = Zahl oder (aussen, hoch); muster(t, w) = Faktor (Strick)"""
    B = bahn_ring(P); s = len(P); R = []; ru, rv = r if isinstance(r, tuple) else (r, r)
    for i in range(s+1):
        o, T, A, V = B((i % s)/s); R.append([add(o, add(mul(A, ru*q*math.cos(w)), mul(V, rv*q*math.sin(w)))) for w, q in ((TAU*j/n, muster((i % s)/s, TAU*j/n) if muster else 1.) for j in range(n))])
    A = np.array(R); fl(m, mat, R)
# ---------------------------------------------------------------- Ausgabe
STOFF = dict(Brass='metall', **{k: 'stoff' for k in ('Schal', 'SchalHell', 'Muetze', 'MuetzeTief', 'Haube')})
def verdichten(D, B):
    """nur benutzte Daten behalten"""
    buf = bytearray(); views, accs, neu = [], [], {}
    def k(i):
        if i not in neu:
            a = dict(D['accessors'][i]); v = D['bufferViews'][a['bufferView']]; w = cozykit.SZ[a['componentType']]*cozykit.DIM[a['type']]; o = v.get('byteOffset', 0)+a.pop('byteOffset', 0); assert v.get('byteStride', w) == w
            while len(buf) % 4: buf.append(0)
            views.append(dict({x: y for x, y in v.items() if x in ('target',)}, buffer=0, byteOffset=len(buf), byteLength=w*a['count'])); buf.extend(B[o:o+w*a['count']]); a['bufferView'] = len(views)-1; accs.append(a); neu[i] = len(accs)-1
        return neu[i]
    benutzt = sorted({n['mesh'] for n in D['nodes'] if 'mesh' in n}); M = {a: i for i, a in enumerate(benutzt)}; D['meshes'] = [D['meshes'][i] for i in benutzt]
    for n in D['nodes']:
        if 'mesh' in n: n['mesh'] = M[n['mesh']]
    for m in D['meshes']:
        for p in m['primitives']: p['attributes'] = {x: k(y) for x, y in p['attributes'].items()}; p['indices'] = k(p['indices'])
    for s in D.get('skins', []): s['inverseBindMatrices'] = k(s['inverseBindMatrices'])
    D.update(accessors=accs, bufferViews=views); return D, buf
def schreiben(m, ziel, vertrag, farbe, versatz=0., gen='art/claude-cozy/figur'):
    """Haende ueber den Vertrag, alles andere als eine gemeinsame gewichtete Haut. versatz = Hoehe der Wurzel ueber dem Boden der Grundhaltung"""
    from auflegen import auflegen
    tmp = os.path.join(tempfile.gettempdir(), f'figur_{os.getpid()}.glb'); export(m, tmp, vertrag, behalte=lambda p, n: n['name'] == 'Palm', weg=lambda p, n: n['name'] == 'Flexible elbow sleeve', farbe=farbe, gen=gen)
    D, B = load(tmp)                                                                                        # Handflaeche: gleiche Punkte, weichere Schattierung
    B = bytearray(B[:D['buffers'][0]['byteLength']])
    for n in D['nodes']:
        if n['name'] != 'Palm': continue
        for p in D['meshes'][n['mesh']]['primitives']:
            P = acc(D, bytes(B), p['attributes']['POSITION']).astype(float); I = acc(D, bytes(B), p['indices']).astype(int).reshape(-1, 3); _, k = np.unique(np.round(P*1e5).astype(int), axis=0, return_inverse=True); k = k.ravel(); G = np.zeros((k.max()+1, 3)); c = np.cross(P[I[:, 1]]-P[I[:, 0]], P[I[:, 2]]-P[I[:, 0]]); [np.add.at(G, k[I[:, i]], c) for i in range(3)]
            a = D['accessors'][p['attributes']['NORMAL']]; N = (G/(np.linalg.norm(G, axis=1, keepdims=True)+1e-30))[k].astype('<f4'); o = D['bufferViews'][a['bufferView']]['byteOffset']+a.get('byteOffset', 0); B[o:o+N.nbytes] = N.tobytes()
    glb(tmp, D, B); auflegen(tmp, tmp, STOFF.get, '../texturen', .55, samen='figur'); D, B = load(tmp); os.remove(tmp); buf = bytearray(B[:D['buffers'][0]['byteLength']]); B = bytes(buf)
    name = {n['name']: i for i, n in enumerate(D['nodes'])}; wi = next(i for i in D['scenes'][0]['nodes'] if D['nodes'][i]['name'] not in GEW); prim = {}; leer = set()
    for g in GEW:
        kn = D['nodes'][name[g]]; leer.add(name[g])
        for c in kn.get('children', []):
            leer.add(c)
            for p in D['meshes'][D['nodes'][c]['mesh']]['primitives']: gew = g_rumpf_sitz if versatz and g == 'Rumpf' else GEW[g]; A = {k: acc(D, B, v).astype(float) for k, v in p['attributes'].items()}; prim.setdefault(p['material'], []).append((A, gew(A['POSITION']), acc(D, B, p['indices']).astype(np.int64)))
    def put(a, typ, comp, target=None, mm=False):
        while len(buf) % 4: buf.append(0)
        v = dict(buffer=0, byteOffset=len(buf), byteLength=a.nbytes); buf.extend(a.tobytes())
        if target: v['target'] = target
        D['bufferViews'].append(v); q = dict(bufferView=len(D['bufferViews'])-1, componentType=comp, count=len(a), type=typ)
        if mm: q.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        D['accessors'].append(q); return len(D['accessors'])-1
    pr = []; ges = 0
    for mt, L in prim.items():
        A = {k: np.concatenate([l[0][k] for l in L]) for k in L[0][0]}; W = np.concatenate([l[1] for l in L]); of = np.cumsum([0]+[len(l[1]) for l in L]); F = np.concatenate([l[2]+o for l, o in zip(L, of)]); ges += len(F)//3
        o = np.argsort(-W, 1)[:, :4]; G = np.take_along_axis(W, o, 1); G[G < .004] = 0; G /= G.sum(1, keepdims=True); o = np.where(G > 0, o, 0)
        at = {k: put(v.astype('<f4'), f'VEC{v.shape[1]}', 5126, 34962, k == 'POSITION') for k, v in A.items()}; at.update(JOINTS_0=put(o.astype('u1'), 'VEC4', 5121, 34962), WEIGHTS_0=put(G.astype('<f4'), 'VEC4', 5126, 34962)); pr.append(dict(attributes=at, indices=put(F.astype('<u4').reshape(-1, 1), 'SCALAR', 5125, 34963), material=mt))
    W0 = np.eye(4); W0[1, 3] = versatz; IB = np.stack([np.linalg.inv(RUHE.get(j, W0)) for j in JOINTS]).transpose(0, 2, 1).reshape(-1, 16)
    D.setdefault('skins', []).append(dict(name='Kleidung', joints=[wi if j == 'Wurzel' else name[j] for j in JOINTS], inverseBindMatrices=put(IB.astype('<f4'), 'MAT4', 5126)))
    D['meshes'].append(dict(name='Kleidung', primitives=pr)); D['nodes'].append(dict(name='Kleidung', mesh=len(D['meshes'])-1, skin=len(D['skins'])-1)); D['nodes'][wi].setdefault('children', []).append(len(D['nodes'])-1)
    bleibt = [i for i in range(len(D['nodes'])) if i not in leer]; neu = {a: i for i, a in enumerate(bleibt)}; D['nodes'] = [D['nodes'][i] for i in bleibt]
    for n in D['nodes']:
        if 'children' in n: n['children'] = [neu[c] for c in n['children']]
    for s in D['skins']:
        s['joints'] = [neu[j] for j in s['joints']]
        if 'skeleton' in s: s['skeleton'] = neu[s['skeleton']]
    D['scenes'][0]['nodes'] = [neu[i] for i in D['scenes'][0]['nodes'] if i in neu]; D, buf = verdichten(D, bytes(buf)); print(os.path.basename(ziel), ges, 'Dreiecke Kleidung', glb(ziel, D, buf)//1024, 'KB', flush=True)
def glb(ziel, D, buf):
    while len(buf) % 4: buf.append(0)
    D['buffers'] = [dict(byteLength=len(buf))]; j = json.dumps(D, separators=(',', ':')).encode(); j += b' '*(-len(j) % 4)
    open(ziel, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(buf))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(buf), b'BIN\0')+buf); return 28+len(j)+len(buf)
