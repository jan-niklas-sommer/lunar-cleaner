"""Werkzeugkasten der Dorfbewohner: Formfelder, Surface Nets, Netzaufbereitung in Blender, Atlasbacken, PNG und GLB.
+Y oben, -Z vorn, +X rechts, Meter. Braucht numpy; netz_blender braucht bpy."""
import json, math, os, struct, zlib
os.environ.setdefault("OPENBLAS_NUM_THREADS", "2")
import numpy as np
A = np.array; TAU = 2*math.pi; HIER = os.path.dirname(os.path.abspath(__file__))
laenge = lambda v: np.linalg.norm(v, axis=-1)
def norm(v): v = np.asarray(v, float); return v/np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)
def st(x, a, b): t = np.clip((x-a)/(b-a), 0, 1); return t*t*(3-2*t)
hx = lambda s: A([int(s[i:i+2], 16)/255 for i in (0, 2, 4)])
lin = lambda c: np.where(c > .04045, ((np.maximum(c, 0)+.055)/1.055)**2.4, c/12.92)
def drehung(ax, a):
    x, y, z = norm(ax); c, s = math.cos(a), math.sin(a); K = A([[0, -z, y], [z, 0, -x], [-y, x, 0]]); return np.eye(3)+s*K+(1-c)*K@K
# ---------------------------------------------------------------- Formfelder
def ei(p, c, r, R=None):
    q = p-A(c, float); q = q@R if R is not None else q; r = A(r, float); q = q/r; l = laenge(q); return l*(l-1)/np.maximum(laenge(q/r), 1e-6)
def kapsel(p, a, b, ra, rb=None):
    a, b = A(a, float), A(b, float); rb = ra if rb is None else rb; d = b-a; t = np.clip(((p-a)@d)/(d@d), 0, 1); return laenge(p-a-t[:, None]*d)-(ra+(rb-ra)*t)
def kasten(p, c, h, r, R=None):
    q = p-A(c, float); q = q@R if R is not None else q; q = np.abs(q)-(A(h, float)-r); return laenge(np.maximum(q, 0))+np.minimum(q.max(1), 0)-r
def ringform(p, c, n, R, r):
    q = p-A(c, float); n = norm(n); h = q@n; return np.hypot(laenge(q-h[:, None]*n)-R, h)-r
def ellring(p, c, rx, rz, r, hoch=1.):
    """liegender Wulst um eine Ellipse"""
    q = p-A(c, float); l = np.hypot(q[:, 0]/rx, q[:, 2]/rz); g = np.hypot(q[:, 0]/rx**2, q[:, 2]/rz**2); return np.hypot(l*(l-1)/np.maximum(g, 1e-6), q[:, 1]/hoch)-r
def vmin(a, b, k): h = np.maximum(k-np.abs(a-b), 0)/k; return np.minimum(a, b)-h*h*k*.25
def vmax(a, b, k): return -vmin(-a, -b, k)
def ver(k, *D):
    d = D[0]
    for e in D[1:]: d = vmin(d, e, k)
    return d
def rauschen(p, f, seed=0):
    """glattes Wertrauschen -1..1"""
    q = np.asarray(p)*f+seed*17.31; i = np.floor(q).astype(np.int64); t = q-i; t = t*t*(3-2*t); r = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                n = (i[:, 0]+a)*374761393+(i[:, 1]+b)*668265263+(i[:, 2]+c)*2147483647+seed*1274126177; n = (n ^ (n >> 13))*1274126177 & 0x7fffffff; v = ((n ^ (n >> 16)) & 0xffff)/32767.5-1
                r = r+v*np.where(a, t[:, 0], 1-t[:, 0])*np.where(b, t[:, 1], 1-t[:, 1])*np.where(c, t[:, 2], 1-t[:, 2])
    return r
def stueck(f, P, n=200000): return np.concatenate([f(q) for q in np.array_split(P, max(1, len(P)//n))])
def grad(f, P, e=.0010):
    g = np.stack([stueck(f, P+e*d)-stueck(f, P-e*d) for d in np.eye(3)], 1); return norm(g)
def normalen_ordnen(P, N, T):
    """nach dem Vereinfachen darf keine Ecknormale gegen ihre Flaeche zeigen"""
    N = N.copy(); X = norm(np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]))
    for _ in range(20):
        q = (N[T]*X[:, None]).sum(-1).max(1) < .02
        if not q.any(): break
        Z = np.zeros_like(N); np.add.at(Z, T[q].ravel(), np.repeat(X[q], 3, 0)); i = laenge(Z) > 0; N[i] = norm(N[i]+.6*Z[i])
    return N
def flaechennetz(f, lo, hi, h):
    lo, hi = A(lo, float), A(hi, float); n = np.ceil((hi-lo)/h).astype(int)+1; g = 4; m = (n+g-1)//g+1
    C = np.stack(np.meshgrid(*[lo[i]+h*g*np.arange(m[i]) for i in range(3)], indexing='ij'), -1); D = stueck(f, C.reshape(-1, 3)).reshape(m); I = np.stack(np.meshgrid(*[np.arange(k) for k in n], indexing='ij'), -1).reshape(-1, 3); J = (I+g//2)//g
    V = D[tuple(J.T)].copy(); nah = np.abs(V) < 6.5*h; V[nah] = stueck(f, lo+h*I[nah]); V = V.reshape(n)
    ecken = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]; C = np.stack([V[i:n[0]-1+i, j:n[1]-1+j, k:n[2]-1+k] for i, j, k in ecken], -1); innen = C < 0; akt = innen.any(-1) & ~innen.all(-1); C = C[akt]; innen = innen[akt]; S = np.zeros((len(C), 3)); Z = np.zeros(len(C))
    for a in range(8):
        for b in range(a+1, 8):
            e = A(ecken[b])-A(ecken[a])
            if abs(e).sum() != 1: continue
            w = innen[:, a] != innen[:, b]; t = np.where(w, C[:, a]/np.where(w, C[:, a]-C[:, b], 1), 0)[:, None]; S += np.where(w[:, None], A(ecken[a])+t*e, 0); Z += w
    idx = -np.ones(akt.shape, int); idx[akt] = np.arange(akt.sum()); P = lo+h*(np.argwhere(akt)+S/Z[:, None]); T = []
    for ax in range(3):
        u, v = [(1, 2), (2, 0), (0, 1)][ax]; b = np.roll(V, -1, ax); q = np.argwhere((V < 0) != (b < 0)); q = q[(q[:, ax] < n[ax]-1) & (q[:, u] > 0) & (q[:, v] > 0) & (q[:, u] < n[u]-1) & (q[:, v] < n[v]-1)]; E = np.eye(3, dtype=int)
        I = [idx[tuple((q-du*E[u]-dv*E[v]).T)] for du, dv in ((1, 1), (0, 1), (0, 0), (1, 0))]; vor = V[tuple(q.T)] < 0
        for x, y, z in ((0, 1, 2), (0, 2, 3)): t = np.stack([I[x], I[y], I[z]], 1); T.append(np.where(vor[:, None], t, t[:, ::-1]))
    T = np.concatenate(T)
    for _ in range(4): d = np.clip(stueck(f, P), -.35*h, .35*h); P = P-grad(f, P)*d[:, None]
    return P, T
# ---------------------------------------------------------------- feste Netze
def kugel(c, r, n=16, k=9, R=None):
    P = A([[math.cos(-math.pi/2+math.pi*i/k)*math.sin(TAU*j/n), math.sin(-math.pi/2+math.pi*i/k), math.cos(-math.pi/2+math.pi*i/k)*math.cos(TAU*j/n)] for i in range(1, k) for j in range(n)]+[[0, -1, 0], [0, 1, 0]]); s, o = len(P)-2, len(P)-1
    T = [t for i in range(k-2) for j in range(n) for a, b, d, e in ((i*n+j, i*n+(j+1) % n, (i+1)*n+(j+1) % n, (i+1)*n+j),) for t in ((a, b, d), (a, d, e))]+[(s, (j+1) % n, j) for j in range(n)]+[(o, (k-2)*n+j, (k-2)*n+(j+1) % n) for j in range(n)]
    r = A(r, float)*np.ones(3); N = norm(P/r); P = P*r
    if R is not None: P, N = P@R.T, N@R.T
    return P+A(c, float), N, A(T)
def band(pts, nor, breite, dicke, zu=False, rund=.35, n=3):
    """flaches Band entlang einer Punktreihe, Unterseite auf den Punkten; nor = Aussenrichtung"""
    pts, nor = A(pts, float), norm(nor); m = len(pts); b2 = np.broadcast_to(breite, (m,))/2; r = min(dicke*.49, dicke*rund+1e-4); Q = []
    for cx, cy, a0 in ((1, 0, -90), (1, 1, 0), (-1, 1, 90), (-1, 0, 180)):
        for i in range(n): w = math.radians(a0+90*i/(n-1)); Q.append((cx, r if cy == 0 else dicke-r, math.cos(w), math.sin(w)))
    P, N = [], []
    for i in range(m):
        d = norm((pts[(i+1) % m]-pts[i-1]) if zu else pts[min(i+1, m-1)]-pts[max(i-1, 0)]); u = norm(np.cross(nor[i], d)); w = np.cross(d, u)
        for cx, cy, a, b in Q: P.append(pts[i]+u*(cx*(b2[i]-r)+a*r)+w*(cy+b*r)); N.append(a*u+b*w)
    q = len(Q); T = [t for i in range(m if zu else m-1) for j in range(q) for a, b, c, d in ((i*q+j, i*q+(j+1) % q, ((i+1) % m)*q+(j+1) % q, ((i+1) % m)*q+j),) for t in ((a, b, c), (a, c, d))]
    if not zu: T += [(0, j, j+1) for j in range(1, q-1)]+[((m-1)*q, (m-1)*q+j+1, (m-1)*q+j) for j in range(1, q-1)]
    return richten(A(P), A(N), A(T))
def strang(pts, r, n=8, zu=False):
    pts = A(pts, float); m = len(pts); r = np.broadcast_to(r, (m,)); P, N = [], []; u = None
    for i in range(m):
        d = norm((pts[(i+1) % m]-pts[i-1]) if zu else pts[min(i+1, m-1)]-pts[max(i-1, 0)]); u = norm(np.cross(d, (0, 1, 0) if abs(d[1]) < .9 else (1, 0, 0))) if u is None else norm(u-d*(u@d)); v = np.cross(d, u)
        for j in range(n): q = math.cos(TAU*j/n)*u+math.sin(TAU*j/n)*v; P.append(pts[i]+r[i]*q); N.append(q)
    T = [t for i in range(m if zu else m-1) for j in range(n) for a, b, c, d in ((i*n+j, i*n+(j+1) % n, ((i+1) % m)*n+(j+1) % n, ((i+1) % m)*n+j),) for t in ((a, b, c), (a, c, d))]
    if not zu:
        for k, s in ((0, -1), (m-1, 1)): d = norm(pts[1]-pts[0] if k == 0 else pts[-1]-pts[-2]); P.append(pts[k]+s*d*r[k]*.6); N.append(s*d); T += [(k*n+j, k*n+(j+1) % n, len(P)-1) for j in range(n)]
    return richten(A(P), A(N), A(T))
def dreh(profil, c, achse=(0, 1, 0), n=24):
    """Drehkoerper, Profil [(r, h)] mit r=0 am Anfang und Ende"""
    a = norm(achse); u = norm(np.cross(a, (0, 0, 1) if abs(a[2]) < .9 else (1, 0, 0))); v = np.cross(a, u); P = [A(c)+a*profil[0][1]]; T = []; R = profil[1:-1]
    for r, h in R: P += [A(c)+a*h+r*(math.cos(TAU*j/n)*u+math.sin(TAU*j/n)*v) for j in range(n)]
    P.append(A(c)+a*profil[-1][1]); e = len(P)-1
    for j in range(n): k = (j+1) % n; T += [(0, 1+k, 1+j), (e, 1+(len(R)-1)*n+j, 1+(len(R)-1)*n+k)]+[t for i in range(len(R)-1) for a_, b, c_, d in ((1+i*n+j, 1+i*n+k, 1+(i+1)*n+k, 1+(i+1)*n+j),) for t in ((a_, b, c_), (a_, c_, d))]
    P, T = A(P), A(T); return P, eckennormalen(P, T), T
def eckennormalen(P, T): g = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); N = np.zeros_like(P); [np.add.at(N, T[:, k], g) for k in range(3)]; return norm(N)
def richten(P, N, T): g = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); f = (g*N[T].sum(1)).sum(1) < 0; T = T.copy(); T[f] = T[f][:, ::-1]; return P, N, T
def zusammen(L):
    k = 0; O = []
    for p, n, t in L: O.append((p, n, t+k)); k += len(p)
    return tuple(np.concatenate(x) for x in zip(*O))
def saeubern(P, T):
    """entfernt entartete und doppelte Dreiecke sowie freie Punkte"""
    g = laenge(np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]])); r = np.unique(np.round(P, 6), axis=0, return_inverse=True)[1].ravel()[T]; T = T[(g > 2e-9) & (r[:, 0] != r[:, 1]) & (r[:, 1] != r[:, 2]) & (r[:, 0] != r[:, 2])]; _, i = np.unique(np.sort(T, 1), axis=0, return_index=True); T = T[np.sort(i)]; u, inv = np.unique(T, return_inverse=True); return P[u], inv.reshape(-1, 3), u
def glaetten(W, T, runden, a=.6):
    if not runden: return W
    E = np.unique(np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); n = np.maximum(np.bincount(E.ravel(), minlength=len(W)), 1)[:, None]
    for _ in range(runden): X = np.zeros_like(W); np.add.at(X, E[:, 0], W[E[:, 1]]); np.add.at(X, E[:, 1], W[E[:, 0]]); W = (1-a)*W+a*X/n
    return W
# ---------------------------------------------------------------- Blender: Verringern und Auffalten
def _mesh(P, T):
    import bpy
    me = bpy.data.meshes.new('t'); me.from_pydata([tuple(map(float, p)) for p in P], [], [tuple(map(int, t)) for t in T]); me.update(); ob = bpy.data.objects.new('t', me); bpy.context.scene.collection.objects.link(ob); return ob
def _weg(ob): import bpy; me = ob.data; bpy.data.objects.remove(ob); bpy.data.meshes.remove(me)
def verringern(P, T, ziel):
    import bpy
    if len(T) <= ziel: return P, T
    ob = _mesh(P, T); m = ob.modifiers.new('d', 'DECIMATE'); m.ratio = ziel/len(T); m.use_collapse_triangulate = True; e = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()); me = e.to_mesh(); me.calc_loop_triangles()
    Q = np.zeros(len(me.vertices)*3); me.vertices.foreach_get('co', Q); I = np.zeros(len(me.loop_triangles)*3, int); me.loop_triangles.foreach_get('vertices', I); e.to_mesh_clear(); _weg(ob); return Q.reshape(-1, 3), I.reshape(-1, 3)
def zusammenhang(T, L_):
    """Nummern zusammenhaengender Dreiecke gleicher Marke"""
    K = np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1); d = np.tile(np.arange(len(T)), 3); r = np.lexsort((K[:, 1], K[:, 0])); K, d = K[r], d[r]; e = (K[1:] == K[:-1]).all(1); a, b = d[:-1][e], d[1:][e]; g = L_[a] == L_[b]; a, b = a[g], b[g]; c = np.arange(len(T))
    while True:
        alt = c.copy(); k = np.minimum(c[a], c[b]); np.minimum.at(c, a, k); np.minimum.at(c, b, k); c = c[c]
        if (c == alt).all(): return c
def karten(P, T, teil):
    c = np.zeros(len(T), int)
    for t in np.unique(teil): i = np.flatnonzero(teil == t); c[i] = i[_karten(P, T[i], np.zeros(len(i), int), int(np.clip(math.sqrt(len(i))/6, 1, 14)))]
    m = P[T].mean(1); _, k = np.unique(c, return_inverse=True); n = k.max()+1; z = np.zeros(len(T), int)           # lange Streifen teilen, sonst bleibt der Atlas leer
    for j in np.bincount(k, minlength=n).nonzero()[0]:
        i = np.flatnonzero(k == j)
        if len(i) < 24: continue
        q = m[i]-m[i].mean(0); w, V = np.linalg.eigh(q.T@q); u = q@V[:, 2]; v = q@V[:, 1]; L_, B = np.ptp(u), max(np.ptp(v), 1e-4)
        if L_ > 5*B and L_ > .06: z[i] = np.minimum((u-u.min())/L_*math.ceil(L_/(3.2*B)), math.ceil(L_/(3.2*B))-1e-6)
    return zusammenhang(T, c*4096+z)
def _karten(P, T, teil, runden):
    """Kartennummer je Dreieck: geglaettete Hauptrichtung, kleine Inseln an den groessten Nachbarn"""
    g = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); fl = laenge(g)*.5; K = np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1); d = np.tile(np.arange(len(T)), 3); r = np.lexsort((K[:, 1], K[:, 0])); K, d = K[r], d[r]; e = (K[1:] == K[:-1]).all(1); a, b = d[:-1][e], d[1:][e]; m = norm(g)*fl[:, None]
    for _ in range(runden): q = m.copy(); np.add.at(q, a, m[b]); np.add.at(q, b, m[a]); m = q/laenge(q).mean()
    n = norm(m); L_ = np.argmax(np.concatenate([n*A([1, .85, 1.12]), -n*A([1, .85, 1.12])], 1), 1)
    for _ in range(6): V = np.zeros((len(T), 6)); V[np.arange(len(T)), L_] += 1.1; np.add.at(V, a, np.eye(6)[L_[b]]); np.add.at(V, b, np.eye(6)[L_[a]]); L_ = np.argmax(V, 1)
    def zush(L_):
        c = np.arange(len(T)); g_ = L_[a] == L_[b]; x, y = a[g_], b[g_]
        while True:
            alt = c.copy(); k = np.minimum(c[x], c[y]); np.minimum.at(c, x, k); np.minimum.at(c, y, k); c = c[c]
            if (c == alt).all(): return c
    c = zush(L_); gt = np.bincount(teil, fl)
    for _ in range(12):
        f = np.bincount(c, fl, len(T)); klein = f[c] < np.maximum(.012*gt[teil], 4e-5); m1 = klein[a] & (c[a] != c[b]); m2 = klein[b] & (c[a] != c[b]); von = np.concatenate([c[a][m1], c[b][m2]]); nach = np.concatenate([c[b][m1], c[a][m2]])
        if not len(von): break
        w = f[nach]; ok = w > f[von]; von, nach, w = von[ok], nach[ok], w[ok]
        if not len(von): break
        r = np.lexsort((w, von)); von, nach = von[r], nach[r]; l = np.r_[von[1:] != von[:-1], True]; z = np.arange(len(T)); z[von[l]] = nach[l]; c = zush(z[c])
    return c
def auffalten(P, T, dichte, rand, teil):
    """UV je Ecke (3 je Dreieck). dichte = Texelgewicht je Dreieck"""
    import bpy
    c = karten(P, T, teil); ob = _mesh(P, T); bpy.context.view_layer.objects.active = ob; ob.select_set(True); me = ob.data; nk = len(P); E = np.zeros(len(me.edges)*2, int); me.edges.foreach_get('vertices', E); E = np.sort(E.reshape(-1, 2), 1); k = E[:, 0]*nk+E[:, 1]; o = np.argsort(k); K = np.sort(np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1); ki = o[np.searchsorted(k[o], K[:, 0]*nk+K[:, 1])]; cc = np.tile(c, 3); hi, lo = np.full(len(k), -1), np.full(len(k), 1 << 60); np.maximum.at(hi, ki, cc); np.minimum.at(lo, ki, cc); me.edges.foreach_set('use_seam', hi != lo)
    me.uv_layers.new(); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.unwrap(method='CONFORMAL', fill_holes=True, margin=0); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.average_islands_scale(); bpy.ops.object.mode_set(mode='OBJECT')
    U = np.zeros(len(me.loops)*2); me.uv_layers.active.data.foreach_get('uv', U); U = U.reshape(-1, 3, 2); g3 = np.cross(P[T[:, 1]]-P[T[:, 0]], P[T[:, 2]]-P[T[:, 0]]); _, c = np.unique(c, return_inverse=True); m = c.max()+1; fl = np.bincount(c, laenge(g3)*.5, m); M = np.zeros((m, 3)); np.add.at(M, c, g3); M = norm(M)
    sg = ((U[:, 1]-U[:, 0])[:, 0]*(U[:, 2]-U[:, 0])[:, 1]-(U[:, 1]-U[:, 0])[:, 1]*(U[:, 2]-U[:, 0])[:, 0])*.5; f2 = np.bincount(c, np.abs(sg), m); f1 = np.abs(np.bincount(c, sg, m)); lo = np.full((m, 2), 1e9); hi = -lo; np.minimum.at(lo, c, U.min(1)); np.maximum.at(hi, c, U.max(1)); q = np.abs(sg)/np.maximum(f2[c], 1e-15)*fl[c]/np.maximum(laenge(g3)*.5, 1e-15); eng = np.bincount(c, (laenge(g3)*.5)*((q < .22) | (q > 5)), m)/fl; schlecht = (f1 < .97*f2) | (f2 < 1e-9) | ((hi-lo).prod(1) > 9*f2) | (eng > .05)
    ns = norm(g3); ax = np.argmax(np.concatenate([ns, -ns], 1), 1); z = zusammenhang(T, np.where(schlecht[c], c*6+ax, c*6)); _, c2 = np.unique(z, return_inverse=True); M = np.zeros((c2.max()+1, 3)); np.add.at(M, c2, g3); M = norm(M); k = np.sqrt(fl/np.maximum(f2, 1e-15)); U = U*np.where(schlecht, 1, k)[c][:, None, None]; e1 = norm(np.cross(np.where(np.abs(M[:, 1:2]) > .9, A([[0., 0, 1]]), A([[0., 1, 0]])), M)); e2 = np.cross(M, e1); eb = np.stack([np.einsum('ikj,ij->ik', P[T], e1[c2]), np.einsum('ikj,ij->ik', P[T], e2[c2])], -1); U = np.where(schlecht[c][:, None, None], eb, U)*np.asarray(dichte)[:, None, None]; _weg(ob); print('Karten', m, 'eben projiziert', int(schlecht.sum())); return packen(U, zusammenhang(T, c2), rand)
def packen(U, c, rand):
    """legt UV-Inseln nach Umriss in das Einheitsquadrat; rand = Abstand als Anteil der Kante"""
    _, c = np.unique(c, return_inverse=True); m = c.max()+1; o = np.argsort(c, kind='stable'); gr = np.split(o, np.cumsum(np.bincount(c, minlength=m))[:-1]); W = np.radians(np.arange(0, 90, 6)); U = U.copy()
    for g in gr:
        Q = U[g].reshape(-1, 2); f = [np.prod(np.ptp(Q@A([[math.cos(w), -math.sin(w)], [math.sin(w), math.cos(w)]]), 0)) for w in W]; w = W[int(np.argmin(f))]; Q = Q@A([[math.cos(w), -math.sin(w)], [math.sin(w), math.cos(w)]]); Q = Q-Q.min(0); Q = Q[:, ::-1]*A([1, -1])+A([0, np.ptp(Q[:, 0])]) if np.ptp(Q[:, 0]) > np.ptp(Q[:, 1]) else Q; U[g] = Q.reshape(-1, 3, 2)
    hoehe = A([U[g][..., 1].max() for g in gr]); reihe = np.argsort(-hoehe, kind='stable'); ges = sum(np.ptp(U[g].reshape(-1, 2), 0).prod() for g in gr); N = 384; r = rand*N*.5+.05
    def versuch(k, nur=True):
        sky = np.zeros(N); aus = {}
        for j in reihe:
            V = U[gr[j]]*k; b = None
            for d in (0, 1):
                X = V if d == 0 else np.stack([V[..., 1], V[..., 0].max()-V[..., 0]], -1); lo, hi = X.min(1)-r, X.max(1)+r; x0 = lo[:, 0].min(); y0 = lo[:, 1].min(); a_, b_ = np.floor(lo[:, 0]-x0).astype(int), np.floor(hi[:, 0]-x0).astype(int); w = b_.max()+1
                if w > N: continue
                un, ob_ = np.full(w, 1e9), np.full(w, -1e9); L_ = b_-a_+1; t = np.repeat(np.arange(len(L_)), L_); s_ = np.arange(len(t))-np.repeat(np.cumsum(L_)-L_, L_)+a_[t]; np.minimum.at(un, s_, lo[t, 1]-y0); np.maximum.at(ob_, s_, hi[t, 1]-y0); y = np.lib.stride_tricks.sliding_window_view(sky, w)-un; y = y.max(1); i = int(np.argmin(y)); ko = y[i]+ob_.max()
                if b is None or ko < b[0]: b = (ko, d, i, y[i], x0, y0, ob_, w)
            if b is None or b[0] > N: return None
            _, d, i, y, x0, y0, ob_, w = b; sky[i:i+w] = np.maximum(sky[i:i+w], y+ob_); aus[j] = (d, i-x0, y-y0)
        return aus
    lo = N/math.sqrt(ges)*.35; hi = N/math.sqrt(ges)*1.25; best = None
    while versuch(lo) is None: lo *= .7
    for _ in range(8):
        k = (lo+hi)/2; v = versuch(k)
        if v is None: hi = k
        else: lo, best, kb = k, v, k
    if best is None: best, kb = versuch(lo), lo
    for j, (d, dx, dy) in best.items(): V = U[gr[j]]*kb; X = V if d == 0 else np.stack([V[..., 1], V[..., 0].max()-V[..., 0]], -1); U[gr[j]] = (X+A([dx, dy]))/N
    return np.clip(U, 0, 1)
# ---------------------------------------------------------------- Atlas
def rastern(U, n):
    """liefert je Texel (y, x, Dreieck, baryzentrisch)"""
    Q = U*n-.5; Q[..., 1] = n-1-Q[..., 1]; lo = np.maximum(np.floor(Q.min(1)).astype(int), 0); hi = np.minimum(np.ceil(Q.max(1)).astype(int), n-1); w = np.maximum(hi-lo+1, 0); k = w[:, 0]*w[:, 1]; t = np.repeat(np.arange(len(U)), k); o = np.arange(len(t))-np.repeat(np.cumsum(k)-k, k); x = lo[t, 0]+o % w[t, 0]; y = lo[t, 1]+o//w[t, 0]
    a, b, c = Q[:, 0], Q[:, 1], Q[:, 2]; d = (b[:, 0]-a[:, 0])*(c[:, 1]-a[:, 1])-(b[:, 1]-a[:, 1])*(c[:, 0]-a[:, 0]); d = np.where(np.abs(d) < 1e-9, 1e-9, d); px, py = x-a[t, 0], y-a[t, 1]
    v = (px*(c-a)[t, 1]-py*(c-a)[t, 0])/d[t]; w_ = ((b-a)[t, 0]*py-(b-a)[t, 1]*px)/d[t]; B = np.stack([1-v-w_, v, w_], 1); guete = B.min(1); ok = guete > -.75/np.maximum(np.sqrt(np.abs(d[t])), .8)
    x, y, t, B, guete = x[ok], y[ok], t[ok], B[ok], guete[ok]; r = np.lexsort((-guete, y*n+x)); s = (y*n+x)[r]; e = r[np.r_[True, s[1:] != s[:-1]]]; B = np.clip(B[e], 0, 1); return y[e], x[e], t[e], B/B.sum(1, keepdims=True)
def ausdehnen(I, M, r):
    I, M = I.copy(), M.copy()
    for _ in range(r):
        S = np.zeros_like(I); n = np.zeros(M.shape)
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)): m = np.roll(M, (dy, dx), (0, 1)); S += np.roll(I, (dy, dx), (0, 1))*m[..., None]; n += m
        neu = ~M & (n > 0); I[neu] = S[neu]/n[neu][:, None]; M |= neu
    return I
def png(B):
    B = np.ascontiguousarray(B, np.uint8); h, w, k = B.shape; R = B.astype(np.int16).reshape(h, w*k); L_ = np.zeros_like(R); L_[:, k:] = R[:, :-k]; O = np.zeros_like(R); O[1:] = R[:-1]; Lo = np.zeros_like(R); Lo[1:, k:] = R[:-1, :-k]; p = L_+O-Lo; a, b, c = abs(p-L_), abs(p-O), abs(p-Lo); V = np.where((a <= b) & (a <= c), L_, np.where(b <= c, O, Lo)); D = ((R-V) & 255).astype(np.uint8); F = np.concatenate([np.full((h, 1), 4, np.uint8), D], 1)
    s = lambda t, d: struct.pack('>I', len(d))+t+d+struct.pack('>I', zlib.crc32(t+d)); return b'\x89PNG\r\n\x1a\n'+s(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, {1: 0, 3: 2, 4: 6}[k], 0, 0, 0))+s(b'IDAT', zlib.compress(F.tobytes(), 9))+s(b'IEND', b'')
def backen(P, N, T, U, teil, AO, farben, n, masse):
    """farben[t](P, N) -> (rgb, hoehe, rauh). masse = Texelkante in m je Dreieck. Liefert drei PNG."""
    y, x, t, B = rastern(U, n); I = T[t]; p = (P[I]*B[..., None]).sum(1); q = norm((N[I]*B[..., None]).sum(1)); ao = (AO[I]*B).sum(1); C = np.zeros((len(t), 3)); H = np.zeros(len(t)); R = np.zeros(len(t))
    for k in np.unique(teil[t]): m = teil[t] == k; c, h, r = farben[k](p[m], q[m]); C[m] = c; H[m] = h; R[m] = r
    M = np.zeros((n, n), bool); M[y, x] = True; hoehe = np.zeros((n, n, 1)); hoehe[y, x, 0] = H; hoehe = ausdehnen(hoehe, M, 2)[..., 0]; tx = np.zeros((n, n)); tx[y, x] = masse[t]; s = np.maximum(tx[y, x], 1e-5)
    dx = (np.roll(hoehe, -1, 1)-np.roll(hoehe, 1, 1))[y, x]/(2*s); dy = (np.roll(hoehe, 1, 0)-np.roll(hoehe, -1, 0))[y, x]/(2*s); nt = norm(np.stack([-np.clip(dx, -1.2, 1.2), -np.clip(dy, -1.2, 1.2), np.ones_like(dx)], 1))
    farb = np.clip(C*(.52+.48*ao[:, None]**A([.75, 1., 1.12])), 0, 1); by = np.zeros((n, n, 3)); by[y, x] = farb; nm = np.zeros((n, n, 3)); nm[y, x] = nt*.5+.5; om = np.zeros((n, n, 3)); om[y, x] = np.stack([ao, np.clip(R, .04, 1), np.zeros_like(R)], 1); r = max(6, n//64); aus = []
    for Z, f in ((by, (.5, .4, .3)), (nm, (.5, .5, 1)), (om, (1, .8, 0))): Z = ausdehnen(Z, M, r); m = Z.sum(-1) == 0; Z[m] = f; aus.append(png(np.round(Z*255)))
    return aus, len(y)/n/n
# ---------------------------------------------------------------- GLB
class Glb:
    def __init__(s, zweck): s.b = bytearray(); s.d = dict(asset=dict(version='2.0', generator='lunar-cleaner art/claude-cozy/village_life/residents', copyright='Eigenes Originalmodell fuer lunar-cleaner', extras=dict(zweck=zweck)), scene=0, scenes=[dict(nodes=[0])], nodes=[], meshes=[], materials=[], accessors=[], bufferViews=[])
    def roh(s, b): s.b += b'\0'*(-len(s.b) % 4); s.d['bufferViews'].append(dict(buffer=0, byteOffset=len(s.b), byteLength=len(b))); s.b += b; return len(s.d['bufferViews'])-1
    def acc(s, v, typ, comp='f', ziel=None):
        v = np.ascontiguousarray(v, dict(f='<f4', I='<u4', H='<u2', B='u1')[comp]); i = s.roh(v.tobytes()); f = v.reshape(len(v), -1); a = dict(bufferView=i, componentType=dict(f=5126, I=5125, H=5123, B=5121)[comp], count=len(v), type=typ)
        if ziel: s.d['bufferViews'][i]['target'] = ziel
        if typ in ('VEC3', 'SCALAR') and comp == 'f': a.update(min=[float(x) for x in f.min(0)], max=[float(x) for x in f.max(0)])
        s.d['accessors'].append(a); return len(s.d['accessors'])-1
    def material(s, name, bilder):
        s.d['images'] = [dict(name=f'{name}_{k}', mimeType='image/png', bufferView=s.roh(b)) for k, b in zip(('basecolor', 'normal', 'orm'), bilder)]; s.d['samplers'] = [dict(magFilter=9729, minFilter=9987, wrapS=33071, wrapT=33071)]; s.d['textures'] = [dict(source=i, sampler=0) for i in range(3)]
        s.d['materials'].append(dict(name=name, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2), metallicFactor=0, roughnessFactor=1), normalTexture=dict(index=1), occlusionTexture=dict(index=2)))
    def netz(s, name, P, N, UV, Tg, T, mehr=None):
        at = dict(POSITION=s.acc(P, 'VEC3', ziel=34962), NORMAL=s.acc(N, 'VEC3', ziel=34962), TANGENT=s.acc(Tg, 'VEC4', ziel=34962), TEXCOORD_0=s.acc(np.stack([UV[:, 0], 1-UV[:, 1]], 1), 'VEC2', ziel=34962)); at.update(mehr or {}); s.d['meshes'].append(dict(name=name, primitives=[dict(attributes=at, indices=s.acc(T.reshape(-1), 'SCALAR', 'H' if len(P) < 65535 else 'I', 34963), material=0)])); return len(s.d['meshes'])-1
    def ab(s, pfad):
        s.b += b'\0'*(-len(s.b) % 4); s.d['buffers'] = [dict(byteLength=len(s.b))]; j = json.dumps(s.d, separators=(',', ':')).encode(); j += b' '*(-len(j) % 4); open(pfad, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28+len(j)+len(s.b))+struct.pack('<I4s', len(j), b'JSON')+j+struct.pack('<I4s', len(s.b), b'BIN\0')+s.b)
def lies(pfad):
    b = open(pfad, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; d = json.loads(b[20:20+n]); r = b[28+n:]; ko = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)
    def acc(i): a = d['accessors'][i]; v = d['bufferViews'][a['bufferView']]; t = {5126: '<f4', 5125: '<u4', 5123: '<u2', 5121: 'u1'}[a['componentType']]; return np.frombuffer(r, t, a['count']*ko[a['type']], v.get('byteOffset', 0)+a.get('byteOffset', 0)).reshape(a['count'], -1)
    return d, acc
def tangenten(P, N, UV, T):
    a, b, c = P[T[:, 0]], P[T[:, 1]], P[T[:, 2]]; u, v, w = UV[T[:, 0]], UV[T[:, 1]], UV[T[:, 2]]; d1, d2 = v-u, w-u; r = d1[:, 0]*d2[:, 1]-d2[:, 0]*d1[:, 1]; z = np.where(r < 0, -1., 1.); t = ((b-a)*d2[:, 1:]-(c-a)*d1[:, 1:])*z[:, None]; bi = ((c-a)*d1[:, :1]-(b-a)*d2[:, :1])*z[:, None]; X, Y = np.zeros_like(P), np.zeros_like(P)
    for k in range(3): np.add.at(X, T[:, k], t); np.add.at(Y, T[:, k], bi)
    X = X-N*(X*N).sum(1, keepdims=True); s = laenge(X) < 1e-12; X[s] = np.cross(N[s], A([.31, .87, .39])); X = norm(X); return np.concatenate([X, np.where((np.cross(N, X)*Y).sum(1) < 0, -1., 1.)[:, None]], 1)
def ecken_trennen(T, U):
    """Punkte an UV-Naehten verdoppeln; liefert (Ursprungspunkt, UV, T)"""
    k = np.concatenate([T.reshape(-1, 1), np.round(U.reshape(-1, 2)*16384).astype(int)], 1); u, i, inv = np.unique(k, axis=0, return_index=True, return_inverse=True); return u[:, 0], U.reshape(-1, 2)[i], inv.reshape(-1, 3)
