"""Haende der Ich-Ansicht: Dreifinger-Handschuh samt Aermelende der Winterfigur, Wurzel = Griffknoten wie bisher. python -B ego.py [ziel]
Texturen sind eingebettet, damit jedes Paket mit den vier Dateien vollstaendig ist. hand_*.glb = Host, hand_*_gast.glb = Gast."""
from build import *
from build import _innen
from handschuh import Z as _z
import base64
def ego(ziel, s, lod=0):
    q = 'R' if s > 0 else 'L'; W = 'Grip_'+q; m = Cozy(lod); m.__class__ = EgoHand; m.use(W); handschuh(m, s, W); m.use(W)
    K = [(s*.070, -.047, .098), (s*.074, -.053, .135), (s*.082, -.066, .200), (s*.094, -.086, .280), (s*.108, -.110, .370)]; rk = [(.066,), (.074,), (.082,), (.088,), (.092,)]
    rel = lambda t, w, y=0: 1+.050*gl(t-.18, .12)*math.sin(t*62+2*math.sin(w))+.035*gl(t-.55, .25)*math.sin(t*44+2*w); A = Ast(K, lambda t: weich(rk, t)[0], rel); k, n = m.stufe(26, 14, 8), m.stufe(30, 18, 11)
    R = [[A.ort(i/k, TAU*j/n) for j in range(n)] for i in range(k+1)]; fl(m, 'Jacke', R); G = K[0]; _innen(m, 'Futter', [R[0], [mix(p, G, .16) for p in R[0]], [mix(add(p, (0, 0, .035)), A.mitte(.10), .20) for p in R[0]]])
    pelz(m, bahn_ring([A.ort(.012, TAU*i/30) for i in range(30)], achse=norm(sub(K[0], K[1]))), [(-.7, 0, 0, .85), (-.15, .002, 1, 1.), (.45, .002, 2, 1.), (1.0, 0, 1, .9)], 30, .026, .0105, 71+s)
    tmp = os.path.join(tempfile.gettempdir(), f'ego_{os.getpid()}.glb'); alt = os.path.join(ALT, f'hand_{q.lower()}_lod0.glb'); alt = alt if os.path.exists(alt) else os.path.join(HIER, 'vertrag', f'hand_{q.lower()}.glb')
    export(m, tmp, alt, weg=lambda p, n: 'mesh' in n, farbe=farbe, gen='art/claude-cozy/figur/ego.py'); D, B = load(tmp); B = bytearray(B[:D['buffers'][0]['byteLength']]); gelenke(D); [n.__setitem__('rotation', [0, 0, 0, 1]) for n in D['nodes'] if n['name'] == 'Joint_Thumb']; glb(tmp, D, B)          # Daumen in Greiflage
    from auflegen import auflegen
    auflegen(tmp, tmp, lambda n: None if n == 'Brass' else STOFF.get(n), 'x', .55, samen='figur'); D, B = load(tmp); os.remove(tmp); buf = bytearray(B[:D['buffers'][0]['byteLength']])
    def put(a, typ, comp, target=None, mm=False):
        while len(buf) % 4: buf.append(0)
        v = dict(buffer=0, byteOffset=len(buf), byteLength=a.nbytes); buf.extend(a.tobytes())
        if target: v['target'] = target
        D['bufferViews'].append(v); D['accessors'].append(dict(bufferView=len(D['bufferViews'])-1, componentType=comp, count=len(a), type=typ)); return len(D['accessors'])-1
    handhaut(D, bytes(buf), put); D, buf = verdichten(D, bytes(buf))
    for i in D.get('images', []):
        b = open(os.path.join(CO, 'texturen', os.path.basename(i.pop('uri'))), 'rb').read()
        while len(buf) % 4: buf.append(0)
        D['bufferViews'].append(dict(buffer=0, byteOffset=len(buf), byteLength=len(b))); buf.extend(b); i.update(bufferView=len(D['bufferViews'])-1, mimeType='image/png')
    print(os.path.basename(ziel), sum(D['accessors'][p['indices']]['count']//3 for n in D['nodes'] if 'mesh' in n for p in D['meshes'][n['mesh']]['primitives']), 'Dreiecke', glb(ziel, D, buf)//1024, 'KB', flush=True)
class EgoHand(Cozy):
    roh = Natur.roh
    def stufe(self, a, b, c): return (a, b, c)[self.lod]
if __name__ == '__main__':
    Zi = sys.argv[1] if len(sys.argv) > 1 else HIER; alt = dict(MATS)
    for g, e in ((0, ''), (1, '_gast')):
        if g: [MATS.__setitem__(k, (v,)+tuple(MATS[k][1:])) for k, v in GAST.items()]
        for s in (1, -1): ego(os.path.join(Zi, f"hand_{'r' if s > 0 else 'l'}{e}.glb"), s)
