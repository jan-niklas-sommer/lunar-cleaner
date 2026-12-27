"""Kleiner Modellbaukasten (nur Standardbibliothek): gefaste Extrusionen, Drehkoerper, Rohre, GLB-Export."""
import json, math, struct

def add(a, b): return (a[0]+b[0], a[1]+b[1], a[2]+b[2])
def sub(a, b): return (a[0]-b[0], a[1]-b[1], a[2]-b[2])
def mul(a, k): return (a[0]*k, a[1]*k, a[2]*k)
def dot(a, b): return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]
def cross(a, b): return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
def norm(a):
    l = math.sqrt(dot(a, a)) or 1
    return mul(a, 1/l)

X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)

def fillet(poly, r=0, seg=5):
    """Ecken runden. Punkte (u,v) oder (u,v,radius)."""
    out, n = [], len(poly)
    for i, p in enumerate(poly):
        rad = p[2] if len(p) > 2 else r
        a, c = poly[i-1], poly[(i+1) % n]
        da, dc = (a[0]-p[0], a[1]-p[1]), (c[0]-p[0], c[1]-p[1])
        la, lc = math.hypot(*da), math.hypot(*dc)
        da, dc = (da[0]/la, da[1]/la), (dc[0]/lc, dc[1]/lc)
        ang = math.acos(max(-1, min(1, da[0]*dc[0]+da[1]*dc[1])))
        if rad <= 0 or ang > math.pi-.02:
            out.append((p[0], p[1])); continue
        t = min(rad/math.tan(ang/2), la*.49, lc*.49); rad = t*math.tan(ang/2)
        bis = (da[0]+dc[0], da[1]+dc[1]); bl = math.hypot(*bis)
        k = rad/math.sin(ang/2)
        cx, cy = p[0]+bis[0]/bl*k, p[1]+bis[1]/bl*k
        a0 = math.atan2(p[1]+da[1]*t-cy, p[0]+da[0]*t-cx)
        a1 = math.atan2(p[1]+dc[1]*t-cy, p[0]+dc[0]*t-cx)
        d = (a1-a0+math.pi) % (2*math.pi)-math.pi
        for s in range(seg+1):
            q = a0+d*s/seg
            out.append((cx+rad*math.cos(q), cy+rad*math.sin(q)))
    return out

def rect(u0, v0, u1, v1, r=0, seg=5): return fillet([(u0, v0), (u1, v0), (u1, v1), (u0, v1)], r, seg)
def circle(u, v, r, n=24): return [(u+r*math.cos(2*math.pi*i/n), v+r*math.sin(2*math.pi*i/n)) for i in range(n)]
def area(p): return sum(p[i-1][0]*p[i][1]-p[i][0]*p[i-1][1] for i in range(len(p)))/2

def _tri2(poly, holes):
    """Ohrenschneiden mit Lochbruecken."""
    def dd(c): return [p for i, p in enumerate(c) if math.dist(p, c[i-1]) > 1e-6]
    P, holes = dd(poly), [dd(h) for h in holes]
    for h in sorted(holes, key=lambda h: -max(q[0] for q in h)):
        k = max(range(len(h)), key=lambda i: h[i][0]); m = h[k]
        def clear(q):
            E = [(P[i-1], P[i]) for i in range(len(P))]+[(g[i-1], g[i]) for g in holes for i in range(len(g))]
            def o(a, b, c): return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
            return not any(q not in e and m not in e and o(m, q, e[0])*o(m, q, e[1]) < 0 and o(e[0], e[1], m)*o(e[0], e[1], q) < 0 for e in E)
        j = min((i for i in range(len(P)) if P[i][0] >= m[0]-1e-9 and clear(P[i])), key=lambda i: math.dist(P[i], m))
        P = P[:j+1]+h[k:]+h[:k+1]+P[j:]
    idx, tris = list(range(len(P))), []
    def cr(a, b, c): return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    guard = 0
    while len(idx) > 3 and guard < 20000:
        best = None
        for i in range(len(idx)):
            a, b, c = P[idx[i-1]], P[idx[i]], P[idx[(i+1) % len(idx)]]
            w = cr(a, b, c)
            if w <= 1e-12:
                if abs(w) <= 1e-12 and best is None: best = (-1, i, False)
                continue
            if any(q not in (a, b, c) and cr(a, b, q) >= -1e-12 and cr(b, c, q) >= -1e-12 and cr(c, a, q) >= -1e-12 for q in (P[k] for k in idx)): continue
            sc = w/(math.dist(a, c)**2+1e-9)
            if best is None or sc > best[0]: best = (sc, i, True)
        if best is None: raise ValueError('Triangulation')
        _, i, keep = best
        if keep: tris.append((P[idx[i-1]], P[idx[i]], P[idx[(i+1) % len(idx)]]))
        idx.pop(i); guard += 1
    tris.append(tuple(P[i] for i in idx))
    return tris

class Model:
    def __init__(self): self.nodes, self.order = {}, []; self.cur = None; self.parts = []
    def node(self, name, parent=None, at=(0, 0, 0)):
        self.nodes[name] = dict(parent=parent, at=at, prims={}); self.order.append(name); self.cur = name
    def use(self, name): self.cur = name
    def tri(self, mat, ps, ns):
        g = cross(sub(ps[1], ps[0]), sub(ps[2], ps[0]))
        if dot(g, g) < 1e-16: return
        if dot(g, add(add(ns[0], ns[1]), ns[2])) < 0: ps, ns = (ps[0], ps[2], ps[1]), (ns[0], ns[2], ns[1])
        self.nodes[self.cur]['prims'].setdefault(mat, []).extend(zip(ps, ns)); self.parts[-1][2].append(ps)
    def quad(self, mat, p, n):
        self.tri(mat, (p[0], p[1], p[2]), (n[0], n[1], n[2])); self.tri(mat, (p[0], p[2], p[3]), (n[0], n[2], n[3]))

    def extr(self, mat, poly, d0, d1, O=(0, 0, 0), U=X, V=Y, W=Z, holes=(), bevel=.015, seg=3, crease=35):
        """Profil (U,V) entlang W von d0 bis d1, Kanten rund gefast."""
        self.parts.append((self.cur, mat, []))
        poly = [p[:2] for p in poly]
        if area(poly) < 0: poly = poly[::-1]
        holes = [h[::-1] if area(h) > 0 else list(h) for h in holes]
        if d1 < d0: d0, d1 = d1, d0
        s = 1 if dot(cross(U, V), W) > 0 else -1
        cu, cv, cw = mul(cross(V, W), s), mul(cross(W, U), s), mul(cross(U, V), s)
        P = lambda u, v, d: add(add(O, mul(U, u)), add(mul(V, v), mul(W, d)))
        N = lambda u, v, d: norm(add(add(mul(cu, u), mul(cv, v)), mul(cw, d)))
        b = min(bevel, (d1-d0)*.49)
        def ok(b):   # Fase darf keine Kante der Kontur umkehren
            for C in [poly]+holes:
                n = len(C); e = [((C[(i+1) % n][0]-C[i][0]), (C[(i+1) % n][1]-C[i][1])) for i in range(n)]
                q = [(v/(math.hypot(u, v) or 1), -u/(math.hypot(u, v) or 1)) for u, v in e]; o = []
                for i in range(n):
                    k = q[i-1][0]*q[i][0]+q[i-1][1]*q[i][1]; f = b/max(.25, 1+k)
                    o.append((C[i][0]-(q[i-1][0]+q[i][0])*f, C[i][1]-(q[i-1][1]+q[i][1])*f))
                if any((o[(i+1) % n][0]-o[i][0])*e[i][0]+(o[(i+1) % n][1]-o[i][1])*e[i][1] <= 1e-9 for i in range(n)): return False
            return True
        while b > 1e-4 and not ok(b): b *= .93
        th = [math.pi/2*i/seg for i in range(seg+1)] if b > 0 else [math.pi/2]
        R = [(b*(1-math.sin(t)), d0+b*(1-math.cos(t)), math.sin(t), -math.cos(t)) for t in th]
        R += [(o, d0+d1-d, e, -w) for o, d, e, w in reversed(R)]
        cc = math.cos(math.radians(crease)); inner = []
        for C in [poly]+holes:
            n = len(C); en = []
            for i in range(n):
                a, c = C[i], C[(i+1) % n]; l = math.dist(a, c) or 1
                en.append(((c[1]-a[1])/l, -(c[0]-a[0])/l))
            mit, vn = [], []
            for i in range(n):
                p, q = en[i-1], en[i]; k = p[0]*q[0]+p[1]*q[1]
                f = 1/max(.25, 1+k); mit.append(((p[0]+q[0])*f, (p[1]+q[1])*f))
                if k > cc:
                    l = math.hypot(p[0]+q[0], p[1]+q[1]); m = ((p[0]+q[0])/l, (p[1]+q[1])/l); vn.append((m, m))
                else: vn.append((p, q))
            ring = lambda o: [(C[i][0]-mit[i][0]*o, C[i][1]-mit[i][1]*o) for i in range(n)]
            rs = [ring(r[0]) for r in R]; inner.append(rs[0])
            for k in range(len(R)-1):
                for i in range(n):
                    j = (i+1) % n; A, B = vn[i][1], vn[j][0]; r, q = R[k], R[k+1]
                    self.quad(mat, (P(*rs[k][i], r[1]), P(*rs[k][j], r[1]), P(*rs[k+1][j], q[1]), P(*rs[k+1][i], q[1])),
                              (N(A[0]*r[2], A[1]*r[2], r[3]), N(B[0]*r[2], B[1]*r[2], r[3]), N(B[0]*q[2], B[1]*q[2], q[3]), N(A[0]*q[2], A[1]*q[2], q[3])))
        for t in _tri2(inner[0], inner[1:]):
            for d, w in ((d0, -1), (d1, 1)):
                m = N(0, 0, w); self.tri(mat, tuple(P(*q, d) for q in t), (m, m, m))

    def box(self, mat, c, s, bevel=.02, r=None, U=X, V=Y, W=Z, seg=2, cs=3):
        r = bevel*1.15 if r is None else r
        self.extr(mat, rect(-s[0]/2, -s[1]/2, s[0]/2, s[1]/2, r, cs), -s[2]/2, s[2]/2, c, U, V, W, bevel=bevel, seg=seg)

    def lathe(self, mat, prof, O=(0, 0, 0), A=X, n=40, crease=35):
        """Profil [(radius, hoehe)] um Achse A."""
        self.parts.append((self.cur, mat, []))
        if area(prof) < 0: prof = prof[::-1]   # Aussenseite unabhaengig von der Punktreihenfolge
        U = norm(cross(A, Y if abs(A[1]) < .9 else X)); V = cross(A, U); en = []
        for i in range(len(prof)-1):
            dr, dh = prof[i+1][0]-prof[i][0], prof[i+1][1]-prof[i][1]; l = math.hypot(dr, dh) or 1; en.append((dh/l, -dr/l))
        cc = math.cos(math.radians(crease))
        def vn(i, e):
            o = i-1 if e == i else i
            if 0 <= o < len(en) and en[o][0]*en[e][0]+en[o][1]*en[e][1] > cc: return (en[o][0]+en[e][0], en[o][1]+en[e][1])
            return en[e]
        for k in range(n):
            q = [2*math.pi*k/n, 2*math.pi*(k+1)/n]; D = [add(mul(U, math.cos(t)), mul(V, math.sin(t))) for t in q]
            for i in range(len(en)):
                f = lambda j, d: add(O, add(mul(D[d], prof[j][0]), mul(A, prof[j][1])))
                g = lambda j, d: norm(add(mul(D[d], vn(j, i)[0]), mul(A, vn(j, i)[1])))
                self.quad(mat, (f(i, 0), f(i, 1), f(i+1, 1), f(i+1, 0)), (g(i, 0), g(i, 1), g(i+1, 1), g(i+1, 0)))

    def loft(self, mat, rings, crease=40, caps=True):
        """Haut ueber gleich lange Punktringe; mat ist ein Name oder f(ring, segment)."""
        self.parts.append((self.cur, mat if isinstance(mat, str) else 'Haut', []))
        n, L = len(rings[0]), len(rings); M = mat if callable(mat) else lambda k, i: mat; cc = math.cos(math.radians(crease))
        cen = [mul((sum(p[0] for p in r), sum(p[1] for p in r), sum(p[2] for p in r)), 1/n) for r in rings]; F = {}; sg = 0
        for k in range(L-1):
            for i in range(n):
                a, b, c, d = rings[k][i], rings[k][(i+1) % n], rings[k+1][(i+1) % n], rings[k+1][i]
                f = cross(sub(c, a), sub(d, b)); F[k, i] = f; sg += dot(f, sub(mul(add(add(a, b), add(c, d)), .25), mul(add(cen[k], cen[k+1]), .5)))
        sg = 1 if sg > 0 else -1; F = {q: mul(f, sg) for q, f in F.items()}; Nn = {q: norm(f) for q, f in F.items()}
        def vn(k, i, q):
            t = (0, 0, 0)
            for g in ((k-1, (i-1) % n), (k-1, i % n), (k, (i-1) % n), (k, i % n)):
                if g in F and dot(Nn[g], Nn[q]) > cc: t = add(t, F[g])
            return norm(t) if dot(t, t) else Nn[q]
        for (k, i), f in F.items():
            if dot(f, f) < 1e-18: continue
            j = (i+1) % n
            self.quad(M(k, i), (rings[k][i], rings[k][j], rings[k+1][j], rings[k+1][i]), (vn(k, i, (k, i)), vn(k, i+1, (k, i)), vn(k+1, i+1, (k, i)), vn(k+1, i, (k, i))))
        if caps:
            for k, o in ((0, 1), (L-1, L-2)):
                w = (0, 0, 0)
                for i in range(n): w = add(w, cross(sub(rings[k][i], cen[k]), sub(rings[k][(i+1) % n], cen[k])))
                w = norm(w); w = w if dot(w, sub(cen[k], cen[o])) > 0 else mul(w, -1)
                for i in range(n): self.tri(M(min(k, L-2), i), (cen[k], rings[k][i], rings[k][(i+1) % n]), (w, w, w))

    def disc(self, mat, O, A, r, h, b=.01, n=28):
        self.lathe(mat, [(0, 0), (r-.001, 0), (r, 0), (r, h-b), (r-b*.3, h-b*.3), (r-b, h), (0, h)], O, A, n, 60)

    def tube(self, mat, path, r, n=10, bend=0, closed=False):
        """Rohr entlang eines Polygonzugs, Bogenradius bend."""
        self.parts.append((self.cur, mat, []))
        pts = [path[0]] if not closed else []
        rng = range(1, len(path)-1) if not closed else range(len(path))
        for i in rng:
            p, a, c = path[i], path[i-1], path[(i+1) % len(path)]; da, dc = sub(a, p), sub(c, p)
            t = min(bend, math.sqrt(dot(da, da))*.48, math.sqrt(dot(dc, dc))*.48)
            if t <= 0: pts.append(p); continue
            a, c = add(p, mul(norm(da), t)), add(p, mul(norm(dc), t))
            for s in range(7):
                k = s/6; pts.append(add(add(mul(a, (1-k)**2), mul(p, 2*k*(1-k))), mul(c, k*k)))
        if not closed: pts.append(path[-1])
        m = len(pts); T = []
        for i in range(m):
            a, c = pts[i-1] if i or closed else pts[0], pts[(i+1) % m] if i < m-1 or closed else pts[-1]
            T.append(norm(add(norm(sub(pts[i], a)) if a != pts[i] else (0, 0, 0), norm(sub(c, pts[i])) if c != pts[i] else (0, 0, 0))))
        u = norm(cross(T[0], Y if abs(T[0][1]) < .9 else X)); rings = []
        for i in range(m):
            u = norm(sub(u, mul(T[i], dot(u, T[i])))); v = cross(T[i], u)
            rings.append([add(mul(u, math.cos(2*math.pi*k/n)), mul(v, math.sin(2*math.pi*k/n))) for k in range(n)])
        for i in range(m if closed else m-1):
            j = (i+1) % m
            for k in range(n):
                l = (k+1) % n; a, b, c, d = rings[i][k], rings[i][l], rings[j][l], rings[j][k]
                self.quad(mat, (add(pts[i], mul(a, r)), add(pts[i], mul(b, r)), add(pts[j], mul(c, r)), add(pts[j], mul(d, r))), (a, b, c, d))
        if not closed:
            for i, s in ((0, -1), (m-1, 1)):
                w = mul(T[i], s)
                for k in range(n): self.tri(mat, (pts[i], add(pts[i], mul(rings[i][k], r)), add(pts[i], mul(rings[i][(k+1) % n], r))), (w, w, w))

    def schwebend(self, start, nah=.008):
        """Bauteile, die nicht ueber Beruehrungen (Abstand < ~nah) mit dem Bauteil am Punkt start verbunden sind."""
        def at(n):
            o = (0, 0, 0)
            while n: o = add(o, self.nodes[n]['at']); n = self.nodes[n]['parent']
            return o
        vox, up = {}, list(range(len(self.parts)))
        def root(i):
            while up[i] != i: up[i] = up[up[i]]; i = up[i]
            return i
        box = []
        for i, (n, mat, T) in enumerate(self.parts):
            o = at(n); seen = set(); lo, hi = [9]*3, [-9]*3
            for t in T:
                a, b, c = (add(q, o) for q in t)
                for q in (a, b, c):
                    for k in range(3): lo[k] = min(lo[k], q[k]); hi[k] = max(hi[k], q[k])
                a, b, c = max(((a, b, c), (b, c, a), (c, a, b)), key=lambda e: math.dist(e[0], e[1]))   # a-b laengste Kante
                g = math.dist(a, b); n_ = cross(sub(b, a), sub(c, a)); kv = max(1, math.ceil(math.sqrt(dot(n_, n_))/(g or 1)/nah))
                for v in range(kv+1):
                    y = v/kv; ku = max(1, math.ceil(g*(1-y)/nah)); p = [a[k]+(c[k]-a[k])*y for k in range(3)]; e = [(b[k]-a[k])*(1-y)/ku for k in range(3)]
                    for u in range(ku+1): seen.add((math.floor((p[0]+e[0]*u)/nah), math.floor((p[1]+e[1]*u)/nah), math.floor((p[2]+e[2]*u)/nah)))
            box.append((lo, hi))
            for q in seen:
                j = vox.setdefault(q, i)
                if j != i: up[root(i)] = root(j)
        for (x, y, z), i in vox.items():
            for d in ((1, 0, 0), (0, 1, 0), (0, 0, 1)):
                j = vox.get((x+d[0], y+d[1], z+d[2]))
                if j is not None and j != i: up[root(i)] = root(j)
        main = root(min(range(len(box)), key=lambda i: sum(max(l-q, 0, q-h) for l, h, q in zip(*box[i], start))))
        G = {}
        for i in range(len(up)):
            if root(i) != main: G.setdefault(root(i), []).append(i)
        for g in G.values():
            lo = [round(min(box[i][0][k] for i in g), 2) for k in range(3)]; hi = [round(max(box[i][1][k] for i in g), 2) for k in range(3)]
            print('schwebt:', self.parts[g[0]][0], sorted({self.parts[i][1] for i in g}), len(g), 'Teile', lo, hi)
        print(len(G), 'schwebende Baugruppen')

    def tris(self): return sum(len(v)//3 for n in self.nodes.values() for v in n['prims'].values())
    def save(self, path, mats):
        buf, views, acc, meshes, nodes = bytearray(), [], [], [], []
        used = [m for m in mats if any(m in n['prims'] for n in self.nodes.values())]
        def put(data, target, **a):
            while len(buf) % 4: buf.append(0)
            views.append(dict(buffer=0, byteOffset=len(buf), byteLength=len(data), target=target)); buf.extend(data)
            acc.append(dict(bufferView=len(views)-1, **a)); return len(acc)-1
        for name in self.order:
            n = self.nodes[name]; e = dict(name=name, translation=list(n['at'])); ch = [i for i, k in enumerate(self.order) if self.nodes[k]['parent'] == name]
            if ch: e['children'] = ch
            pr = []
            for mat, vs in n['prims'].items():
                seen, idx, ps, ns = {}, [], [], []
                for p, q in vs:
                    k = tuple(round(t, 5) for t in p)+tuple(round(t, 3) for t in q)
                    if k not in seen: seen[k] = len(ps); ps.append(p); ns.append(q)
                    idx.append(seen[k])
                a = put(b''.join(struct.pack('<3f', *p) for p in ps), 34962, componentType=5126, count=len(ps), type='VEC3', min=[min(p[i] for p in ps) for i in range(3)], max=[max(p[i] for p in ps) for i in range(3)])
                b = put(b''.join(struct.pack('<3f', *p) for p in ns), 34962, componentType=5126, count=len(ns), type='VEC3')
                c = put(struct.pack(f'<{len(idx)}I', *idx), 34963, componentType=5125, count=len(idx), type='SCALAR')
                pr.append(dict(attributes=dict(POSITION=a, NORMAL=b), indices=c, material=used.index(mat)))
            if pr: meshes.append(dict(name=name, primitives=pr)); e['mesh'] = len(meshes)-1
            nodes.append(e)
        M = []
        for m in used:
            c, metal, rough, *x = mats[m]; x = x[0] if x else {}
            rgb = [((v/255+.055)/1.055)**2.4 if v > 10 else v/255/12.92 for v in bytes.fromhex(c)]
            d = dict(name=m, pbrMetallicRoughness=dict(baseColorFactor=rgb+[x.get('alpha', 1)], metallicFactor=metal, roughnessFactor=rough))
            if 'alpha' in x: d.update(alphaMode='BLEND', doubleSided=True)
            if 'glow' in x: d['emissiveFactor'] = [v*x['glow'] for v in rgb]
            M.append(d)
        while len(buf) % 4: buf.append(0)
        j = json.dumps(dict(asset=dict(version='2.0', generator='lunar-cleaner meshkit'), scene=0, scenes=[dict(nodes=[i for i, k in enumerate(self.order) if self.nodes[k]['parent'] is None])],
            nodes=nodes, meshes=meshes, materials=M, accessors=acc, bufferViews=views, buffers=[dict(byteLength=len(buf))]), separators=(',', ':')).encode()
        j += b' '*(-len(j) % 4)
        open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(buf))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(buf), b'BIN\0')+buf)
