"""Bildnachweise: jedes Gebaeude und jeder Baum aus vier Blickwinkeln, dazu LOD-Reihen. python -B vorschau.py [filter ...] -> review/*.jpg"""
import math
from anwenden import *
from bogen import viele
R = os.path.join(HIER, 'review'); os.makedirs(R, exist_ok=True)
def huelle(p):
    D, B = load(p); W = matrizen(D); lo, hi = np.full(3, 1e9), np.full(3, -1e9)
    for i, n in enumerate(D['nodes']):
        if 'mesh' in n and not n['name'].startswith('COL_') and np.abs(np.linalg.det(W[i][:3, :3])) > 1e-9:
            for q in D['meshes'][n['mesh']]['primitives']: a = D['accessors'][q['attributes']['POSITION']]; E = np.array([[x, y, z, 1] for x in (a['min'][0], a['max'][0]) for y in (a['min'][1], a['max'][1]) for z in (a['min'][2], a['max'][2])])@W[i].T; lo, hi = np.minimum(lo, E[:, :3].min(0)), np.maximum(hi, E[:, :3].max(0))
    return lo, hi
def job(rel, bau, stufen):
    b = os.path.join(INF if bau else VEG, rel); g = ('claude-cozy/infrastructure/' if bau else 'claude-cozy/vegetation/')+rel; lo, hi = huelle(b); c = (lo+hi)/2; r = float(np.linalg.norm(hi-lo))/2; dist = r/math.tan(math.radians(19))*1.02
    k = [[float(c[0]+dist*math.cos(h)*math.sin(a)), float(max(c[1]+dist*math.sin(h), lo[1]+.2)), float(c[2]-dist*math.cos(h)*math.cos(a)), *[float(x) for x in c], 38] for a, h in ((.6, .32), (2.5, .22), (-1.3, .12), (-.4, .95))]; n = rel.replace('/models/', '/').replace('/', '_').replace('_lod0', '')[:-4]
    L = [(os.path.join(R, n+'.jpg'), [dict(g=g)], k, dict(k=r*2.2, boden=float(lo[1]), mitte=[float(x) for x in c], w=560, h=460))]
    if stufen: L.append((os.path.join(R, n+'_lod.jpg'), [dict(g=x) for x in stufen], k[:1], dict(k=r*2.2, boden=float(lo[1]), mitte=[float(x) for x in c], w=620, h=500)))
    return L
if __name__ == '__main__':
    A = [j for j in liste() if '_lod1' not in j[1] and '_lod2' not in j[1] and (len(sys.argv) < 2 or any(a in j[1] for a in sys.argv[1:]))]; J = []
    for a, r in A:
        b = a == 'bau'; w = INF if b else VEG; p = 'claude-cozy/infrastructure/' if b else 'claude-cozy/vegetation/'; s = r[:-4].replace('_lod0', ''); S = [r]+[f'{s}_lod{l}.glb' for l in (1, 2)]; J += job(r, b, [p+x for x in S] if all(os.path.exists(os.path.join(w, x)) for x in S) else None)
    viele(J); print(len(J), 'Bilder')
