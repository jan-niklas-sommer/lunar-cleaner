"""Schiebt sich der Aermel vor sein eigenes Ende (durch den Pelzbund)? Prueft alle Werkzeughaltungen des Spiels: python -B armpruefung.py host_lod0.glb [...]
Rueckgabe je Datei: Anteil der Haltungen mit Durchstoss ueber 4 mm, groesste Tiefe in mm und die schlimmste Haltung"""
import sys
from posen import *
from figurkit import load, acc, matrizen, JOINTS
Q = {'R': 1, 'L': -1}
LINKS = dict(feuerstock=(-.18, .022, -.043), doppel_unkrautbrenner=(-.16, .04, -.25), flammenwerfer=(-.11, .02, -.18), grosser_flammenwerfer=(-.17, .04, -.31), lava_gun=(-.14, .03, -.23), plasmagewehr=(-.13, .03, -.24), feuerzeug=None)
SENKE = (-.46, .35, 0., 1.08)
def haltungen():
    """dieselbe Rechnung wie grip::partner_origin und grip::hand_grip"""
    for t, L in LINKS.items():
        st = t == 'feuerstock'; pr = (.057, .006, -.026) if st else (.047, -.020, -.012) if L is None else (.039, -.062, .010); G = {1: np.array(pr)}
        if L: G[-1] = np.array(L)+((-.066, -.016, -.026) if st else (-.039, -.056, -.008))
        for grad in range(-85, 86, 10):
            fr = np.clip(grad, -10 if L and L[2] < -.28 else -45, 45); hoch = np.radians(fr+(grad-fr)*.3)+.057; R = rx(hoch); o = np.array(((.11 if st else .06 if L and L[2] < -.28 else .18)+SENKE[2], SENKE[3]-SENKE[1]*max(0, -np.sin(hoch)), SENKE[0]))
            for _ in range(24):
                for s, g in G.items():
                    c = np.array((s*.28, 1.37, 0))-R@(g+W0*(s, 1, 1)); d = o-c; l = np.linalg.norm(d); o = c+d*(.485/l) if l > .485 else o
                o[2] = min(o[2], -.22)
            for s, g in G.items(): yield s, tuple(o+R@g), hoch, f'{t} {grad}'
def pruefe(datei):
    D, B = load(datei); N = D['nodes']; k = next(n for n in N if n['name'] == 'Kleidung'); P, W = [], []
    for p in D['meshes'][k['mesh']]['primitives']:
        if D['materials'][p['material']]['name'].startswith('Jacke'): a = p['attributes']; P.append(acc(D, B, a['POSITION'])); W.append((acc(D, B, a['JOINTS_0']), acc(D, B, a['WEIGHTS_0'])))
    P = np.concatenate(P).astype(float); j = np.concatenate([w[0] for w in W]).astype(int); g = np.concatenate([w[1] for w in W]).astype(float); G = np.zeros((len(P), len(JOINTS))); np.add.at(G, (np.arange(len(P))[:, None], j), g)
    IB = acc(D, B, D['skins'][k['skin']]['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); Ph = np.c_[P, np.ones(len(P))]; anz = 0; mies = []; name = {n['name']: i for i, n in enumerate(N)}
    for s, z, n, titel in haltungen():
        q = 'R' if s > 0 else 'L'; J = [JOINTS.index(f'Joint_{x}_{q}') for x in ('Shoulder', 'Elbow', 'Hand')]; m = ((P-np.array(ORT[f'Joint_Elbow_{q}']))@np.array((0, -1., 0)) > .03) & (G[:, J].sum(1) > .5); pose = arm(s, z, rx(n)); M = np.eye(4); A = {}
        M[:3, 3] = (s*.28, 1.37, 0)
        for x, o in zip(('Shoulder', 'Elbow', 'Hand'), (None, (0, -.31, 0), pose[f'ort:Joint_Hand_{q}'])):
            T = np.eye(4); T[:3, 3] = 0 if o is None else o; T = M if o is None else M@T; R = np.eye(4); R[:3, :3] = pose[f'Joint_{x}_{q}']; M = T@R; A[x] = M
        H = np.linalg.inv(A['Hand']); X = np.zeros((m.sum(), 4))
        for i, x in zip(J, ('Shoulder', 'Elbow', 'Hand')): X += G[m][:, [i]]*(Ph[m]@(A[x]@IB[i]).T)
        w = G[m][:, J].sum(1); w0 = w > .99; Y = (X@H.T)[w0]; r = np.hypot(Y[:, 0]-s*.070, Y[:, 1]+.047); t = np.where(r < .125, .098-.012-Y[:, 2], -1).max(); anz += 1; mies.append((round(float(t*1000), 1), 'rechts' if s > 0 else 'links', titel))
    b = [x for x in mies if x[0] > 4]; return round(100*len(b)/anz, 1), sorted(mies)[::-1][:int(3)], sorted(x[0] for x in mies)[len(mies)//2]
if __name__ == '__main__':
    for d in sys.argv[1:]: print(d, *pruefe(d))
