"""python -B pruefen.py <modell.glb> [toleranz_m]
1. ueberlappende, fast koplanare Flaechen verschiedener Materialien (Z-Fighting)
2. Fahrgestellteile im Reifenraum, vorn ueber den ganzen Lenkeinschlag (+-0,42 rad)"""
import json, math, struct, sys, os
from collections import defaultdict
TOL = float(sys.argv[2]) if len(sys.argv) > 2 else .006
b = open(sys.argv[1], 'rb').read()
n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20+n]); B = b[28+n:]
def acc(i, f, k):
    a = j['accessors'][i]; o = j['bufferViews'][a['bufferView']]['byteOffset']; v = struct.unpack_from(f'<{a["count"]*k}{f}', B, o)
    return [v[q:q+k] for q in range(0, len(v), k)] if k > 1 else v
T = []
def walk(i, at):
    x = j['nodes'][i]; at = tuple(p+q for p, q in zip(at, x['translation']))
    if 'mesh' in x:
        for p in j['meshes'][x['mesh']]['primitives']:
            P = [tuple(c+d for c, d in zip(q, at)) for q in acc(p['attributes']['POSITION'], 'f', 3)]; I = acc(p['indices'], 'I', 1); m = j['materials'][p['material']]['name']
            for k in range(0, len(I), 3):
                t = [P[I[k+s]] for s in range(3)]; u = [t[1][s]-t[0][s] for s in range(3)]; v = [t[2][s]-t[0][s] for s in range(3)]
                N = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0]); l = math.sqrt(sum(c*c for c in N))
                if l < 2e-5: continue
                N = tuple(c/l for c in N); T.append((t, N, sum(N[s]*t[0][s] for s in range(3)), m, x['name']))
    for c in x.get('children', []): walk(c, at)
walk(0, (0, 0, 0))
G = defaultdict(list)
for i, (t, N, d, m, nd) in enumerate(T): G[tuple(round(c*20) for c in N)].append(i)
def clip(P, Q):
    for i in range(3):
        a, c = Q[i], Q[(i+1) % 3]; f = lambda p: (c[0]-a[0])*(p[1]-a[1])-(c[1]-a[1])*(p[0]-a[0]); R = []
        for k in range(len(P)):
            p, q = P[k-1], P[k]; x, y = f(p), f(q)
            if (x >= 0) != (y >= 0): s = x/(x-y); R.append((p[0]+(q[0]-p[0])*s, p[1]+(q[1]-p[1])*s))
            if y >= 0: R.append(q)
        P = R
        if len(P) < 3: return []
    return P
ar = lambda P: sum(P[i-1][0]*P[i][1]-P[i][0]*P[i-1][1] for i in range(len(P)))/2
rep = defaultdict(lambda: [0, 9, [], 0])
for key, L in G.items():
    L.sort(key=lambda i: T[i][2]); ax = max(range(3), key=lambda s: abs(key[s])); uv = [s for s in range(3) if s != ax]
    pr = {}
    for i in L:
        p = [(q[uv[0]], q[uv[1]]) for q in T[i][0]]; p = p if ar(p) > 0 else p[::-1]
        pr[i] = (p, min(q[0] for q in p), max(q[0] for q in p), min(q[1] for q in p), max(q[1] for q in p))
    for a, i in enumerate(L):
        A = pr[i]
        for k in range(a+1, len(L)):
            h = L[k]
            if T[h][2]-T[i][2] > TOL+.05*3*.0+.004: break
            if T[h][3] == T[i][3]: continue
            C = pr[h]
            if A[1] >= C[2] or C[1] >= A[2] or A[3] >= C[4] or C[3] >= A[4]: continue
            if sum(x*y for x, y in zip(T[i][1], T[h][1])) < .9995: continue
            o = clip(A[0], C[0])
            if not o or ar(o) < 1e-5: continue
            c = [sum(q[s] for q in o)/len(o) for s in (0, 1)]; w = []
            for t in (i, h): N, d = T[t][1], T[t][2]; w.append((d-N[uv[0]]*c[0]-N[uv[1]]*c[1])/N[ax])
            g = abs(w[0]-w[1])*abs(T[i][1][ax])
            if g < TOL:
                pt = [0]*3; pt[uv[0]], pt[uv[1]], pt[ax] = c[0], c[1], w[0]
                R = rep[(T[i][4] if T[i][4] == T[h][4] else T[i][4]+'/'+T[h][4],)+tuple(sorted((T[i][3], T[h][3])))+(tuple(round(v, 1)+0. for v in T[i][1]), round(pt[ax], 2))]
                R[0] += ar(o)*1e4; R[1] = min(R[1], g*1000); R[3] += 1
                if len(R[2]) < 2: R[2].append(tuple(round(v, 2) for v in pt))
for k, v in sorted(rep.items(), key=lambda q: -q[1][0]): print(f'{v[0]:8.1f} cm2  Abstand {v[1]:.2f} mm ', *k, v[2])
print(len(rep), 'Stellen unter', TOL*1000, 'mm')

# Reifenfreigang
W = {}
def pos(i, at):
    x = j['nodes'][i]; at = tuple(p+q for p, q in zip(at, x['translation']))
    if x['name'].startswith('Joint_Wheel'): W[x['name']] = at
    for c in x.get('children', []): pos(c, at)
pos(0, (0, 0, 0)); hit = defaultdict(lambda: [0, None])
for name, C in W.items():
    V = [p for t in T if t[4] == name for p in t[0]]; r = max(math.hypot(p[1]-C[1], p[2]-C[2]) for p in V)+.01; w = max(abs(p[0]-C[0]) for t in T if t[4] == name and t[3] == 'Rubber' for p in t[0])+.01
    A = [k*.07 for k in range(-6, 7)] if '_F' in name or name.endswith('_N') else [0]
    for t, N, d, m, nd in T:
        if nd.startswith('Joint_Wheel'): continue
        if any(min(p[s] for p in t) > C[s]+r+w or max(p[s] for p in t) < C[s]-r-w for s in range(3)): continue
        k = max(1, min(40, int(max(math.dist(t[0], t[1]), math.dist(t[1], t[2]), math.dist(t[2], t[0]))/.03)))
        for a in range(k+1):
            for c in range(k+1-a):
                p = [(t[0][s]*a+t[1][s]*c+t[2][s]*(k-a-c))/k-C[s] for s in range(3)]
                for g in ([0] if nd.startswith('Joint_Steer') else A):
                    x, z = p[0]*math.cos(g)-p[2]*math.sin(g), p[0]*math.sin(g)+p[2]*math.cos(g)
                    if abs(x) < w and .45*r < math.hypot(p[1], z) < r: h = hit[name, nd, m]; h[0] += 1; h[1] = tuple(round(v+q, 2) for v, q in zip(p, C)); break
for k, v in hit.items(): print('Reifen beruehrt', *k, v)
print(len(hit), 'Reifenkollisionen;', f'Reifenradius {r-.01:.3f}' if W else 'keine Reifen')
