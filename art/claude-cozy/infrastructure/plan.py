"""Grundriss-Proben: Punkte auf der Oberflaeche eines Modells in Koerperhoehe"""
from geo import np, load, acc, matrizen, paths
def proben(pfad, y0, y1, ohne=lambda p: False, dichte=700, pose=None):
    D, B = load(pfad); W = matrizen(D) if pose is None else pose(D); P = paths(D); r = np.random.default_rng(1); O = []
    for i, n in enumerate(D['nodes']):
        if 'mesh' not in n or ohne(P[i]) or n['name'].startswith('COL_'): continue
        for p in D['meshes'][n['mesh']]['primitives']:
            X = acc(D, B, p['attributes']['POSITION']).astype(float); X = (np.c_[X, np.ones(len(X))]@W[i].T)[:, :3]; T = X[acc(D, B, p['indices']).astype(int).reshape(-1, 3)]; T = T[(T[..., 1].max(1) > y0) & (T[..., 1].min(1) < y1)]
            if not len(T): continue
            A = np.linalg.norm(np.cross(T[:, 1]-T[:, 0], T[:, 2]-T[:, 0]), axis=1)/2; k = np.minimum((A*dichte).astype(int)+1, 60000); J = np.repeat(np.arange(len(T)), k); u = r.random((len(J), 2)); u = np.where((u.sum(1) > 1)[:, None], 1-u, u); Q = T[J, 0]+(T[J, 1]-T[J, 0])*u[:, :1]+(T[J, 2]-T[J, 0])*u[:, 1:]; O.append(Q[(Q[:, 1] > y0) & (Q[:, 1] < y1)])
    return np.concatenate(O)
