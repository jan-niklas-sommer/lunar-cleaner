"""Wertet die fertigen GLBs aus: Knotenbewegung und Haut zu beliebigen Zeiten, unabhaengig vom Erzeuger."""
from kern import *
def qv(q, v): t = 2*np.cross(q[..., :3], v); return v+q[..., 3:]*t+np.cross(q[..., :3], t)
def qq(a, b): x, y = a[..., :3], b[..., :3]; return np.concatenate([a[..., 3:]*y+b[..., 3:]*x+np.cross(x, y), a[..., 3:]*b[..., 3:]-(x*y).sum(-1, keepdims=True)], -1)
class Modell:
    def __init__(s, pfad):
        s.d, s.acc = lies(pfad); N = s.d['nodes']; s.namen = [n.get('name', '') for n in N]; s.ix = {n: i for i, n in enumerate(s.namen)}; s.eltern = [-1]*len(N)
        for i, n in enumerate(N):
            for c in n.get('children', []): s.eltern[c] = i
        s.folge = []; offen = [i for i, e in enumerate(s.eltern) if e < 0]
        while offen: i = offen.pop(0); s.folge.append(i); offen += N[i].get('children', [])
        p = s.d['meshes'][0]['primitives'][0]; a = p['attributes']; s.P = s.acc(a['POSITION']).astype(float); s.N = s.acc(a['NORMAL']).astype(float); s.UV = s.acc(a['TEXCOORD_0']); s.Tg = s.acc(a['TANGENT']); s.T = s.acc(p['indices']).reshape(-1, 3).astype(int)
        if 'skins' in s.d: k = s.d['skins'][0]; s.gel = k['joints']; s.ibm = s.acc(k['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); s.J = s.acc(a['JOINTS_0']).astype(int); s.G = s.acc(a['WEIGHTS_0']).astype(float)
        s.clips = {}
        for c in s.d.get('animations', []): s.clips[c['name']] = [(k['target']['node'], k['target']['path'], s.acc(c['samplers'][k['sampler']]['input'])[:, 0].astype(float), s.acc(c['samplers'][k['sampler']]['output']).astype(float)) for k in c['channels']]
    def dauer(s, c): return max(t[-1] for _, _, t, _ in s.clips[c])
    def zeiten(s, c): return max((t for _, _, t, _ in s.clips[c]), key=len)
    def knoten(s, c, Z):
        """Weltdrehung (q) und Weltlage je Knoten zu den Zeiten Z: (n, Knoten, 4|3)"""
        Z = np.atleast_1d(np.asarray(Z, float)); n = len(Z); K = s.d['nodes']; q = np.tile(A([k.get('rotation', [0, 0, 0, 1.]) for k in K], float), (n, 1, 1)); p = np.tile(A([k.get('translation', [0, 0, 0.]) for k in K], float), (n, 1, 1))
        for i, pf, t, w in s.clips.get(c, []):
            j = np.clip(np.searchsorted(t, Z, 'right')-1, 0, len(t)-2); u = np.clip((Z-t[j])/(t[j+1]-t[j]), 0, 1)[:, None]; a, b = w[j], w[j+1]
            if pf == 'rotation':
                d = (a*b).sum(1, keepdims=True); b = np.where(d < 0, -b, b); o = np.arccos(np.clip(np.abs(d), 0, 1)); si = np.sin(o); m = si < 1e-4; x = np.where(m, 1-u, np.sin((1-u)*o)/np.where(m, 1, si)); y = np.where(m, u, np.sin(u*o)/np.where(m, 1, si)); v = a*x+b*y; q[:, i] = v/np.linalg.norm(v, axis=1, keepdims=True)
            else: p[:, i] = a*(1-u)+b*u
        for i in s.folge:
            e = s.eltern[i]
            if e >= 0: p[:, i] = p[:, e]+qv(q[:, e], p[:, i]); q[:, i] = qq(q[:, e], q[:, i])
        return q, p
    def matrizen(s, q, p):
        """Gelenkmatrizen (n, Gelenke, 3, 4) fuer Punkte der Ruhelage"""
        g = s.gel; Q, X = q[:, g], p[:, g]; x, y, z, w = np.moveaxis(Q, -1, 0); R = np.stack([np.stack([1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], -1), np.stack([2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], -1), np.stack([2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)], -1)], -2); t = X+np.einsum('njab,jb->nja', R, s.ibm[:, :3, 3]); return R@s.ibm[None, :, :3, :3], t
    def haut(s, q, p, wahl=slice(None)):
        R, t = s.matrizen(q, p); P = s.P[wahl]; J = s.J[wahl]; G = s.G[wahl]; O = np.zeros((len(q), len(P), 3))
        for k in range(4):
            m = G[:, k] > 0; O[:, m] += G[m, k][None, :, None]*(np.einsum('nvab,vb->nva', R[:, J[m, k]], P[m])+t[:, J[m, k]])
        return O
