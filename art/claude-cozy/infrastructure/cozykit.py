"""E240: gemeinsamer Baukasten. Neue sichtbare Form aus meshkit, Vertragsdaten (Anker, Gelenke, Skins,
Collider, Laufzeitteile) byte-genau aus dem jeweiligen Dot-Kandidaten in art/infrastructure/."""
import json, math, os, struct, sys
HERE = os.path.dirname(os.path.abspath(__file__)); ART = os.path.dirname(os.path.dirname(HERE)); ALT = os.path.join(ART, 'infrastructure')
sys.path.insert(0, ART)
import meshkit
from meshkit import *
_fillet, _circle = meshkit.fillet, meshkit.circle
Q = [1.0]            # Segmentfaktor der aktuellen LOD-Stufe
FAK = (.72, .42, .24)
def _n(n, lo): return max(min(lo, n), min(n, round(n*Q[0])))
def fillet(poly, r=0, seg=5): return _fillet(poly, r, _n(seg, 1))
def rect(u0, v0, u1, v1, r=0, seg=5): return fillet([(u0, v0), (u1, v0), (u1, v1), (u0, v1)], r, seg)
def circle(u, v, r, n=24): return _circle(u, v, r, n if n <= 8 else _n(n, 8))
meshkit.fillet, meshkit.rect, meshkit.circle = fillet, rect, circle
_tri2 = meshkit._tri2
def tri2(poly, holes):
    """Symmetrische Grobumrisse mit konzentrischen Loechern: bei Gleichstand minimal versetzt zerlegen, Originalpunkte einsetzen."""
    try: return _tri2(poly, holes)
    except (ValueError, IndexError):
        import random
        for k in range(1, 40):
            z = random.Random(k); d = max(math.dist(p, poly[0]) for p in poly)*2e-5*k; M = {}
            def j(c):
                o = []
                for p in c: q = (p[0]+z.uniform(-d, d), p[1]+z.uniform(-d, d)); M[q] = p; o.append(q)
                return o
            try: return [tuple(M[q] for q in t) for t in _tri2(j(poly), [j(h) for h in holes])]
            except (ValueError, IndexError): pass
        raise
meshkit._tri2 = tri2

# Farbfamilie der freigegebenen Fahrzeuge
MATS = {
 'Paint': ('C8553A', .0, .42), 'Mustard': ('DDA032', .0, .42), 'Cream': ('F1E4CB', .0, .5), 'Shade': ('DCCBAC', .0, .6), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85),
 'Rubber': ('2A2C33', .0, .93), 'Steel': ('8D97A1', .55, .42), 'Accent': ('C8553A', .0, .5), 'Tank': ('4F9A97', .0, .45), 'TankDeep': ('2F6F70', .0, .5), 'Wood': ('B87B4B', .0, .72), 'WoodDark': ('8A5636', .0, .78),
 'Copper': ('C27A4E', .6, .38), 'Brass': ('D9A94E', .6, .36), 'Himmel': ('3E6CB5', .0, .38), 'HimmelTief': ('2F5291', .0, .42), 'Moss': ('6C9A5B', .0, .5), 'Plum': ('82506F', .0, .5), 'Violet': ('7E64B0', .0, .5), 'Orange': ('E0752E', .0, .5),
 'Fabric': ('E9D9BB', .0, .9), 'FabricShade': ('CDB792', .0, .92), 'FabricTeal': ('3F7F7E', .0, .88), 'Fleece': ('FBF3E2', .0, .97), 'Leather': ('8A4F33', .0, .8), 'Sole': ('3A3F49', .0, .92),
 'Stone': ('8E8A93', .0, .9), 'StoneDark': ('65626E', .0, .92), 'Basalt': ('4B4A55', .0, .82), 'Snow': ('F6FBFF', .0, .85), 'Ice': ('A9DCEB', .0, .25), 'IceDeep': ('6FB8D6', .0, .3), 'Meadow': ('7DB35B', .0, .8), 'Crystal': ('6FE0CF', .0, .25, dict(glow=.35)),
  'Fels': ('78868A', .0, .9), 'FelsBlau': ('5E7180', .0, .9), 'FelsWarm': ('A79E86', .0, .9), 'Moos': ('7F9862', .0, .92),
 'DachRot': ('A9432E', .0, .55), 'DachTeal': ('3F8380', .0, .55), 'DachSenf': ('C48A24', .0, .55), 'Holz2': ('A66C40', .0, .75), 'Putz': ('F3E7D0', .0, .85),
 'Lamp': ('FFF1CC', .0, .25, dict(glow=.85)), 'Amber': ('FF9A2E', .0, .3, dict(glow=.35)), 'Glow': ('FF9A2E', .0, .3, dict(glow=.8)), 'Lava': ('FF6A1C', .0, .4, dict(glow=.85)), 'LavaHell': ('FFC24A', .0, .35, dict(glow=.95)),
 'Suppe': ('E2912F', .0, .32), 'SuppeHell': ('F2B457', .0, .30), 'Screen': ('1F3B47', .0, .3), 'Mint': ('7FD6D0', .0, .4, dict(glow=.4)), 'Visor': ('23576B', .15, .16), 'VisorHell': ('5FA9BE', .1, .18), 'PV': ('2E5C9E', .1, .24), 'PV2': ('3A6FB4', .1, .24), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
 'collider_hidden': ('FFFFFF', .0, 1, dict(alpha=0)),
 'E151_OpticalRing_Warm': ('E9A24A', .2, .4), 'E154_SootExterior_tech': ('E0752E', .0, .5), 'E154_HeatFinish': ('C27A4E', .6, .38), 'E151_Enamel': ('F1E4CB', .0, .5), 'E151_ExteriorPanel': ('4F9A97', .0, .45),
}
def quat(axis, a): s = math.sin(a/2); x = norm(axis); return (x[0]*s, x[1]*s, x[2]*s, math.cos(a/2))
def qrot(q, v): t = mul(cross(q[:3], v), 2); return add(v, add(mul(t, q[3]), cross(q[:3], t)))
def qmul(a, b): return add(add(mul(a[:3], b[3]), mul(b[:3], a[3])), cross(a[:3], b[:3]))+(a[3]*b[3]-dot(a[:3], b[:3]),)

class Cozy(Model):
    """meshkit mit LOD-Stufen. Knotennamen, die es im Vertrag gibt, sind Anknuepfpunkte; alle anderen sind neue Knoten."""
    def __init__(self, lod): super().__init__(); self.lod = lod; Q[0] = FAK[lod]; self.rot = {}; self.scl = {}; self.anim = []
    def bis(self, l): return self.lod <= l          # Detail nur bis zu dieser Stufe bauen
    def node(self, name, parent=None, at=(0, 0, 0), rot=None):
        super().node(name, parent, at)
        if rot: self.rot[name] = rot
    def use(self, name):
        if name not in self.nodes: super().node(name)      # Vertragsknoten: Lage kommt aus dem Kandidaten
        self.cur = name
    def extr(self, mat, poly, d0, d1, O=(0, 0, 0), U=X, V=Y, W=Z, holes=(), bevel=.015, seg=3, crease=35):
        s = max(1, round(seg*.7)) if self.lod == 0 else max(1, seg//2) if self.lod == 1 else 1
        if self.lod and len(poly) <= 12: crease = max(crease, 50)
        super().extr(mat, poly, d0, d1, O, U, V, W, holes, bevel, s, crease)
    def box(self, mat, c, s, bevel=.02, r=None, U=X, V=Y, W=Z, seg=2, cs=3):
        if self.lod == 0: return super().box(mat, c, s, bevel, r, U, V, W, seg, cs)
        if self.lod == 1: return super().box(mat, c, s, bevel, r, U, V, W, 1, 1)
        self.parts.append((self.cur, mat, []))             # LOD2: glatter Quader
        for A, B, D, a, b, d in ((U, V, W, *s), (V, W, U, s[1], s[2], s[0]), (W, U, V, s[2], s[0], s[1])):
            for k in (1, -1):
                n = mul(D, k); o = add(c, mul(n, d/2)); p = [add(o, add(mul(A, x*a/2), mul(B, y*b/2))) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]; p = p if dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), n) > 0 else p[::-1]; self.quad(mat, tuple(p), (n,)*4)
    def lathe(self, mat, prof, O=(0, 0, 0), A=X, n=40, crease=35):
        if min(prof[0][0], prof[-1][0]) > 1e-6 and tuple(prof[0]) != tuple(prof[-1]): prof = list(prof)+[prof[0]]       # Rohrwand schliessen
        elif prof[0][0] < 1e-6 and prof[-1][0] > 1e-6: prof = list(prof)+[(0, prof[-1][1])]
        elif prof[-1][0] < 1e-6 and prof[0][0] > 1e-6: prof = [(0, prof[0][1])]+list(prof)
        super().lathe(mat, prof, O, A, _n(n, 8), crease if self.lod == 0 else max(crease, 50))
    def disc(self, mat, O, A, r, h, b=.01, n=28):
        if self.lod == 0: return super().disc(mat, O, A, r, h, b, n)
        self.lathe(mat, [(0, 0), (r, 0), (r, h-b), (r-b, h), (0, h)], O, A, n, 60)
    def tube(self, mat, path, r, n=10, bend=0, closed=False): super().tube(mat, path, r, max(6, round(n*.85)) if self.lod == 0 else max(5, round(n*FAK[self.lod]*1.2)), bend, closed)
    def ball(self, mat, c, r, n=28, rings=14, zone=None, crease=70):
        """Ellipsoid; r = Radius oder (x,y,z). zone(breite, laenge)->Material teilt dieselbe Haut."""
        r = (r, r, r) if isinstance(r, (int, float)) else r; n, k = _n(n, 8), _n(rings, 5); self.parts.append((self.cur, mat, []))
        P = lambda i, j: (math.cos(-math.pi/2+math.pi*i/k)*math.sin(2*math.pi*j/n), math.sin(-math.pi/2+math.pi*i/k), -math.cos(-math.pi/2+math.pi*i/k)*math.cos(2*math.pi*j/n))
        f = lambda p: add(c, (p[0]*r[0], p[1]*r[1], p[2]*r[2])); g = lambda p: norm((p[0]/r[0], p[1]/r[1], p[2]/r[2]))
        for i in range(k):
            for j in range(n):
                q = (P(i, j), P(i, j+1), P(i+1, j+1), P(i+1, j)); m = zone(-math.pi/2+math.pi*(i+.5)/k, (2*math.pi*(j+.5)/n+math.pi) % (2*math.pi)-math.pi) if zone else mat
                self.quad(m or mat, tuple(map(f, q)), tuple(map(g, q)))
    def swing(self, name, node, path, times, values): self.anim.append((name, node, path, times, values))

def load(p):
    b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; return json.loads(b[20:20+n]), b[28+n:]
def paths(d):
    """Eindeutige Pfade je Knoten; gleiche Namen unter demselben Elternknoten bekommen #2, #3 ..."""
    out = {}
    def go(i, pre, seen):
        nm = d['nodes'][i].get('name', '?'); seen[nm] = seen.get(nm, 0)+1; out[i] = pre+nm+('' if seen[nm] == 1 else f'#{seen[nm]}'); s = {}
        for c in d['nodes'][i].get('children', []): go(c, out[i]+'/', s)
    s = {}
    for i in d['scenes'][0]['nodes']: go(i, '', s)
    return out
SZ = {5126: 4, 5125: 4, 5123: 2, 5121: 1}; DIM = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}

def export(m, out, vertrag=None, behalte=lambda pfad, knoten: False, farbe=lambda mat, pfad: mat, weg=lambda pfad, knoten: False, leer=lambda pfad, knoten: False, gen='art/claude-cozy'):
    """m sichtbare Teile + Vertragsknoten. behalte() waehlt Netzknoten, die byte-genau uebernommen werden; farbe() benennt nur deren Material um."""
    buf, views, acc, meshes, nodes, skins, mats, anims = bytearray(), [], [], [], [], [], [], []
    def raw(data, target=None):
        while len(buf) % 4: buf.append(0)
        v = dict(buffer=0, byteOffset=len(buf), byteLength=len(data)); buf.extend(data)
        if target: v['target'] = target
        views.append(v); return len(views)-1
    def mat(name):
        for i, k in enumerate(mats):
            if k['name'] == name: return i
        c, metal, rough, *x = MATS[name if name in MATS else name.rsplit('_', 1)[0]]; x = x[0] if x else {}
        rgb = [((v/255+.055)/1.055)**2.4 if v > 10 else v/255/12.92 for v in bytes.fromhex(c)]
        d = dict(name=name, pbrMetallicRoughness=dict(baseColorFactor=rgb+[x.get('alpha', 1)], metallicFactor=metal, roughnessFactor=rough))
        if 'alpha' in x: d.update(alphaMode='BLEND')
        if x.get('alpha', 0) > 0: d['doubleSided'] = True
        if 'glow' in x: d['emissiveFactor'] = [v*x['glow'] for v in rgb]
        mats.append(d); return len(mats)-1
    ident, byname = {}, {}
    if vertrag:
        D, B = load(vertrag); pf = paths(D); ch = {i: list(n.get('children', [])) for i, n in enumerate(D['nodes'])}
        keep = {i for i, n in enumerate(D['nodes']) if ('mesh' not in n or 'skin' in n or behalte(pf[i], n) or leer(pf[i], n)) and not weg(pf[i], n)}
        def acopy(i, target=None):
            a = dict(D['accessors'][i]); v = D['bufferViews'][a['bufferView']]; w = SZ[a['componentType']]*DIM[a['type']]; st = v.get('byteStride', w); o = v.get('byteOffset', 0)+a.pop('byteOffset', 0)
            a['bufferView'] = raw(b''.join(B[o+k*st:o+k*st+w] for k in range(a['count'])), target); acc.append(a); return len(acc)-1
        order = [i for i in pf if i in keep]; ident = {i: k for k, i in enumerate(order)}
        for i in order:
            n = D['nodes'][i]; e = {k: n[k] for k in ('name', 'translation', 'rotation', 'scale', 'extras') if k in n}
            c = [ident[x] for x in ch[i] if x in ident]
            assert all(x in ident or not any(y in ident for y in ch[x]) for x in ch[i]), ('Kind verloren', pf[i])
            if c: e['children'] = c
            if 'mesh' in n and not leer(pf[i], n):
                pr = []
                for p in D['meshes'][n['mesh']]['primitives']:
                    skip = ('TEXCOORD_0', 'TANGENT')
                    q = dict(attributes={k: acopy(v, 34962) for k, v in p['attributes'].items() if k not in skip}, material=mat(farbe(D['materials'][p['material']]['name'], pf[i])))
                    if 'indices' in p: q['indices'] = acopy(p['indices'], 34963)
                    pr.append(q)
                meshes.append(dict(name=D['meshes'][n['mesh']].get('name', n['name']), primitives=pr)); e['mesh'] = len(meshes)-1
            if 'skin' in n:
                s = D['skins'][n['skin']]; t = dict(joints=[ident[x] for x in s['joints']], inverseBindMatrices=acopy(s['inverseBindMatrices']))
                if 'skeleton' in s: t['skeleton'] = ident[s['skeleton']]
                if 'name' in s: t['name'] = s['name']
                skins.append(t); e['skin'] = len(skins)-1
            nodes.append(e); byname.setdefault(n['name'], ident[i]); byname[pf[i]] = ident[i]
        for a in D.get('animations', []):
            cs, ss = [], []
            for c in a['channels']:
                if c['target']['node'] not in ident: continue
                s = a['samplers'][c['sampler']]; ss.append(dict(input=acopy(s['input']), output=acopy(s['output']), interpolation=s.get('interpolation', 'LINEAR')))
                cs.append(dict(sampler=len(ss)-1, target=dict(node=ident[c['target']['node']], path=c['target']['path'])))
            if cs: anims.append(dict(name=a.get('name', 'Clip'), channels=cs, samplers=ss))
    roots = [ident[i] for i in D['scenes'][0]['nodes'] if i in ident] if vertrag else []
    def put(vals, fmt, typ, comp, target=None, mm=False):
        a = dict(bufferView=raw(b''.join(struct.pack('<'+fmt, *v) for v in vals), target), componentType=comp, count=len(vals), type=typ)
        if mm: a['min'] = [min(v[k] for v in vals) for k in range(len(vals[0]))]; a['max'] = [max(v[k] for v in vals) for k in range(len(vals[0]))]
        acc.append(a); return len(acc)-1
    f32 = lambda v: struct.unpack('<%df' % len(v), struct.pack('<%df' % len(v), *v))
    for name in m.order:                       # erst alle neuen Knoten, damit Eltern bekannt sind
        n = m.nodes[name]
        if name in byname: continue
        e = dict(name=name, translation=list(n['at']))
        if name in m.rot: e['rotation'] = list(m.rot[name])
        if name in m.scl: e['scale'] = [m.scl[name]]*3
        nodes.append(e); byname[name] = len(nodes)-1
        if n['parent'] is None: roots.append(byname[name])
        else: nodes[byname[n['parent']]].setdefault('children', []).append(byname[name])
    for name in m.order:
        n = m.nodes[name]; pr = []
        for mt, vs in n['prims'].items():
            seen, idx, ps, ns = {}, [], [], []
            for t in range(0, len(vs), 3):
                tri = []
                for p, q in vs[t:t+3]:
                    p = f32(p); k = tuple(round(v, 6) for v in p)+tuple(round(v, 3) for v in q)
                    if k not in seen: seen[k] = len(ps); ps.append(p); ns.append(norm(q))
                    tri.append(seen[k])
                a, b, c = (ps[x] for x in tri); g = cross(sub(b, a), sub(c, a))
                if dot(g, g) > 1e-17: idx += tri    # keine entarteten Dreiecke
            if not idx: continue
            pr.append(dict(attributes=dict(POSITION=put(ps, '3f', 'VEC3', 5126, 34962, True), NORMAL=put(ns, '3f', 'VEC3', 5126, 34962)), indices=put([(i,) for i in idx], 'I', 'SCALAR', 5125, 34963), material=mat(mt)))
        if not pr: continue
        i = byname[name]; short = name.split('/')[-1]
        meshes.append(dict(name='Art / '+short, primitives=pr)); nodes.append(dict(name='Art / '+short, mesh=len(meshes)-1)); nodes[i].setdefault('children', []).append(len(nodes)-1)
    clips = {}
    for clip, node, path, times, vals in m.anim: clips.setdefault(clip, []).append((node, path, times, vals))
    for clip, L in clips.items():
        cs, ss = [], []
        for node, path, times, vals in L:
            ss.append(dict(input=put([(t,) for t in times], 'f', 'SCALAR', 5126, None, True), output=put(vals, '%df' % len(vals[0]), 'VEC4' if len(vals[0]) == 4 else 'VEC3', 5126), interpolation='LINEAR'))
            cs.append(dict(sampler=len(ss)-1, target=dict(node=byname[node], path=path)))
        anims.append(dict(name=clip, channels=cs, samplers=ss))
    while len(buf) % 4: buf.append(0)
    doc = dict(asset=dict(version='2.0', generator='lunar-cleaner '+gen, copyright='Eigenes Originalmodell fuer lunar-cleaner'), scene=0, scenes=[dict(nodes=roots)], nodes=nodes, meshes=meshes, materials=mats, accessors=acc, bufferViews=views, buffers=[dict(byteLength=len(buf))])
    if skins: doc['skins'] = skins
    if anims: doc['animations'] = anims
    j = json.dumps(doc, separators=(',', ':')).encode(); j += b' '*(-len(j) % 4)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(buf))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(buf), b'BIN\0')+buf)
    t = sum(acc[p['indices']]['count']//3 if 'indices' in p else acc[p['attributes']['POSITION']]['count']//3 for q in meshes for p in q['primitives'])
    print(os.path.basename(out), t, 'Dreiecke', len(buf)//1024, 'KB', flush=True); return t
def lods(bau, gruppe, name, alt, **k):
    """bau(lod)->Cozy fuer alle verlangten Stufen; alt(lod) = Vertrags-GLB. --lod N baut nur eine Stufe."""
    w = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else (0, 1, 2)
    for l in w: export(bau(l), os.path.join(HERE, gruppe, f'{name}_lod{l}.glb'), os.path.join(ALT, alt(l)), **k)
from handkit import flake, sweep
def schraube(m, O, A, r=.012, h=.008, mat='Steel'):
    """Sechskantschraube, nur auf LOD0"""
    if m.lod: return
    U = norm(cross(A, Y if abs(A[1]) < .9 else X)); m.extr(mat, circle(0, 0, r, 6), -h, h, O, U, cross(A, U), A, bevel=r*.25, seg=1)
def ring(m, mat, O, A, ri, ra, h, n=32, b=None):
    b = min(ra-ri, h)*.3 if b is None else b
    m.lathe(mat, [(ri, 0), (ra-b, 0), (ra, b), (ra, h-b), (ra-b, h), (ri+b, h), (ri, h-b), (ri, 0)], O, A, n, 50)

def oval(y, rx, rz, n, cx=0, cz=0, e=2.0):
    P = lambda v: math.copysign(abs(v)**(2/e), v); return [(cx+rx*P(math.sin(2*math.pi*i/n)), y, cz-rz*P(math.cos(2*math.pi*i/n))) for i in range(n)]
def haut(m, mat, K, wulst=0, tiefe=.012, n=32, e=2.2, stufen=5, crease=70):
    """Weiche Huelle entlang Y ueber Schluesselringe (y, cx, cz, rx, rz); wulst = Zahl gesteppter Daunenkammern. mat = Name oder f(t)."""
    n = _n(n, 10); s = max(2, round(stufen*(.8, .6, .4)[m.lod])); L = (wulst or len(K)-1)*s; R = []
    def at(t):
        x = t*(len(K)-1); i = min(int(x), len(K)-2); f = x-i; a, b, c, d = K[max(0, i-1)], K[i], K[i+1], K[min(len(K)-1, i+2)]
        return [.5*(2*q+(r-p)*f+(2*p-5*q+4*r-z)*f*f+(3*q-p-3*r+z)*f**3) for p, q, r, z in zip(a, b, c, d)]
    for k in range(L+1):
        t = k/L; y, cx, cz, rx, rz = at(t); g = tiefe*(abs(math.sin(math.pi*wulst*t))**.55-1)*(1 if m.lod < 2 else .5) if wulst else 0; R.append(oval(y, rx+g, rz+g, n, cx, cz, e))
    m.loft((lambda k, i: mat((k+.5)/L)) if callable(mat) else mat, R, crease)
def reif(m, mat, y, rx, rz, r, cx=0, cz=0, n=32, q=10): m.tube(mat, oval(y, rx, rz, max(10, round(n*FAK[m.lod])), cx, cz), r, q, closed=True)
