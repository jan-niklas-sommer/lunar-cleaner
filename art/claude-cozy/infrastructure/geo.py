"""GLB als numpy: welt(pfad, pose=None, clip=None) -> Liste (pfad, material, Dreiecke[n,3,3]). Haut-Netze werden gewichtet verformt."""
import json, os, struct, sys
if os.environ.get('E240_DEPS'): sys.path.insert(0, os.environ['E240_DEPS'])        # Ordner mit numpy, falls nicht installiert
import numpy as np
from cozykit import load, paths
TY = {5126: '<f4', 5125: '<u4', 5123: '<u2', 5121: 'u1'}; DI = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}
def acc(d, b, i):
    a = d['accessors'][i]; v = d['bufferViews'][a['bufferView']]; t = np.dtype(TY[a['componentType']]); n = DI[a['type']]; o = v.get('byteOffset', 0)+a.get('byteOffset', 0); st = v.get('byteStride', t.itemsize*n)
    r = np.ndarray((a['count'], n), t, bytes(b[o:o+st*(a['count']-1)+t.itemsize*n]), strides=(st, t.itemsize)); return r[:, 0] if n == 1 else r
def trs(t, q, s):
    x, y, z, w = q; M = np.eye(4); M[:3, :3] = np.array([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])*np.array(s); M[:3, 3] = t; return M
def clip_pose(d, b, name, t):
    o = {}
    for a in d.get('animations', []):
        if a['name'] != name: continue
        for c in a['channels']:
            s = a['samplers'][c['sampler']]; ti = acc(d, b, s['input']); v = acc(d, b, s['output']); k = max(0, min(len(ti)-2, int(np.searchsorted(ti, t, 'right'))-1)); f = 0 if len(ti) < 2 else float(np.clip((t-ti[k])/(ti[k+1]-ti[k]), 0, 1))
            x = v[k]*(1-f)+v[min(k+1, len(v)-1)]*f; x = x/np.linalg.norm(x) if c['target']['path'] == 'rotation' else x; o.setdefault(c['target']['node'], {})[c['target']['path']] = x
    return o
def matrizen(d, pose=None, lok=None):
    P = paths(d); W = {}
    def go(i, M):
        n = d['nodes'][i]; l = dict((lok or {}).get(i, {})); q = l.get('rotation', n.get('rotation', (0, 0, 0, 1)))
        for k, v in (pose or {}).items():
            if n.get('name') == k or P[i] == k: q = v
        W[i] = M @ trs(l.get('translation', n.get('translation', (0, 0, 0))), q, l.get('scale', n.get('scale', (1, 1, 1))))
        for c in n.get('children', []): go(c, W[i])
    for i in d['scenes'][0]['nodes']: go(i, np.eye(4))
    return W
def welt(p, pose=None, clip=None, haut=True):
    d, b = load(p) if isinstance(p, str) else p; P = paths(d); W = matrizen(d, pose, clip_pose(d, b, *clip) if clip else None); out = []
    for i, n in enumerate(d['nodes']):
        if 'mesh' not in n or i not in P: continue
        for pr in d['meshes'][n['mesh']]['primitives']:
            v = acc(d, b, pr['attributes']['POSITION']).astype(float); h = np.c_[v, np.ones(len(v))]
            if 'skin' in n:
                if not haut: continue
                s = d['skins'][n['skin']]; I = acc(d, b, s['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1); J = acc(d, b, pr['attributes']['JOINTS_0']); G = acc(d, b, pr['attributes']['WEIGHTS_0']).astype(float)
                K = np.stack([W[j] @ I[k] for k, j in enumerate(s['joints'])]); v = np.einsum('vk,vkij,vj->vi', G, K[J], h)[:, :3]
            else: v = (h @ W[i].T)[:, :3]
            ix = acc(d, b, pr['indices']).astype(int) if 'indices' in pr else np.arange(len(v)); out.append((P[i], d['materials'][pr['material']]['name'], v[ix].reshape(-1, 3, 3)))
    return out
def grenzen(L): a = np.concatenate([t.reshape(-1, 3) for _, _, t in L]); return a.min(0), a.max(0)
