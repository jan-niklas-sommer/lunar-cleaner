"""Bildbelege aus den exportierten GLBs: Vorher/Nachher (gleiche Kamera, gleiches Licht), LOD-Reihe, Bewegungen. python -B belege.py [filter]"""
import math, sys, concurrent.futures as cf
from modellpruefung import *
from bogen import viele
G = 'claude-cozy/infrastructure/'; REV = os.path.join(HERE, 'review'); R3 = (0, 1, 2)
neu = lambda k, l=0: G+MODELLE[k][0].format(('' if l == 0 else f'_lod{l}') if 'hangar' in k else l); alt = lambda k, l=0: 'infrastructure/'+MODELLE[k][1].format(('' if l == 0 else f'_lod{l}') if 'hangar' in k else l)
def kamera(k, d, f=1., hoehe=0):
    a = grenzen([x for x in welt(load(datei(k, 0))) if not x[1].startswith('collider')]); b = grenzen([x for x in welt(load(datei(k, 0, True))) if not x[1].startswith('collider')]); lo, hi = np.minimum(a[0], b[0]), np.maximum(a[1], b[1]); c = (lo+hi)/2; r = np.linalg.norm(hi-lo)/2; d = np.array(d, float); d /= np.linalg.norm(d); return [*(c+d*r*3.15*f), *c], dict(k=float(r*1.25), boden=float(b[0][1]), mitte=c.tolist())
def euler(q):
    x, y, z, w = q; M = trs((0, 0, 0), q, (1, 1, 1)); s = max(-1, min(1, M[0, 2])); return [math.atan2(-M[1, 2], M[2, 2]), math.asin(s), math.atan2(-M[0, 1], M[0, 0])]
def dazu(k, l, dreh):
    """Zusatzdrehung auf die Bindehaltung; Gelenknamen sind je Seite doppelt, deshalb je Pfad"""
    o = {}
    for n in load(datei(k, l))[0]['nodes']:
        for m, (a, w) in dreh.items():
            if n['name'] == m or (m.endswith('*') and n['name'].startswith(m[:-1])):
                if m == 'Joint_Finger*': w = w*(.76 if 'Tip' in n['name'] else 1)
                b = n.get('rotation', (0, 0, 0, 1.)); r = [math.sin(w/2)*x for x in a]+[math.cos(w/2)]; x1, y1, z1, w1 = b; x2, y2, z2, w2 = r; o[n['name']] = euler((w1*x2+x1*w2+y1*z2-z1*y2, w1*y2-x1*z2+y1*w2+z1*x2, w1*z2+x1*y2-y1*x2+z1*w2, w1*w2-x1*x2-y1*y2-z1*z2))
    return o
def jobs():
    J = []; vorn = lambda k: 1 if k.split('/')[0] in ('workshop', 'hangar') else -1
    for k in MODELLE:
        g, n = k.split('/'); v = vorn(k); F = .72 if g in ('workshop', 'hangar', 'base') else 1.16 if g == 'player' or n in ('helper', 'gasanschluss') else .84; s = -1 if 'left' in n or g == 'base' else 1; A, o = kamera(k, (.75*s, .42, v), F); B, _ = kamera(k, (-.8*s, .34, -v), F)
        J.append((f'{REV}/{g}/{n}_vergleich.jpg', [dict(g=alt(k), titel='vorher (Kandidat)'), dict(g=neu(k), titel='nachher (E240)')], [A, B], dict(w=620, h=440, **o)))
        J.append((f'{REV}/{g}/{n}_lod.jpg', [dict(g=neu(k, l), titel=f'LOD{l} · {D[k]["dateien"][f"lod{l}"]["dreiecke"]} Dreiecke') for l in R3], [A], dict(w=440, h=360, **o)))
    X = (1, 0, 0); Y = (0, 1, 0)
    for r, y in (('kleiner_roboter', 'Klein'), ('grosser_roboter', 'Gross')):
        k = f'robots/{r}'; A, o = kamera(k, (.95, .25, -.8), .72); N = [n['name'] for n in load(datei(k, 0))[0]['nodes']]
        J.append((f'{REV}/robots/{r}_bewegung.jpg', [dict(g=neu(k), titel=f'Düse {w:+.3f} rad · Räder {a:.2f} rad', pose={n: [w, 0, 0] if 'Nozzle' in n else [a, 0, 0] for n in N if n.startswith(('NozzlePivot', 'WheelSpin'))}) for w, a in ((-.105, 0), (0, .5), (.105, 1.1))], [A], dict(w=460, h=360, **o)))
    k = 'robots/helper'; A, o = kamera(k, (.8, .25, -1), 1.1); J.append((f'{REV}/robots/helper_gewichtung.jpg', [dict(g=neu(k, l), titel=f'LOD{l} · Arme, Knie, Kopf gebeugt', pose=dazu(k, l, {'Joint_Elbow_L': (X, .5), 'Joint_Elbow_R': (X, .5), 'Joint_Shoulder_L': (X, .35), 'Joint_Knee_R': (X, -.4), 'Joint_Head': (Y, .45)})) for l in R3], [A], dict(w=440, h=420, **o)))
    k = 'player/host'; A, o = kamera(k, (.8, .2, -1), 1.1); J.append((f'{REV}/player/host_bewegung.jpg', [dict(g=neu(k), titel=t, pose=dazu(k, 0, p)) for t, p in (('Grundhaltung', {}), ('Schritt', {'Joint_Hip_L': (X, .5), 'Joint_Knee_L': (X, -.5), 'Joint_Hip_R': (X, -.35), 'Joint_Shoulder_R': (X, .4), 'Joint_Shoulder_L': (X, -.3), 'Joint_Head': (Y, .3)}), ('Arm vor', {'Joint_Shoulder_R': (X, .8), 'Joint_Elbow_R': (X, .6), 'Joint_Head': (Y, -.4)}))], [A], dict(w=400, h=480, **o)))
    for s, z in (('l', 1), ('r', -1)): k = f'equipment/hand_{s}'; A, o = kamera(k, (.3*z, .5, 1), .72); B, _ = kamera(k, (.9*z, .3, -.8), .72); J.append((f'{REV}/equipment/hand_{s}_bewegung.jpg', [dict(g=neu(k), titel=f'Beugung {w:.2f} rad', pose=dazu(k, 0, {'Joint_Finger*': (Y, z*w)})) for w in (0, .36, .72)], [A, B], dict(w=440, h=320, **{**o, 'boden': None})))
    k = 'equipment/jetpack'; A, o = kamera(k, (1, .15, .55), .72); J.append((f'{REV}/equipment/jetpack_bewegung.jpg', [dict(g=neu(k), titel=f'Schwenkdüsen {w:+.2f} rad', pose={'Joint_Nozzle_L': [w, 0, 0], 'Joint_Nozzle_R': [w, 0, 0]}) for w in (0, -.12, -.24)], [A], dict(w=420, h=380, **{**o, 'boden': None})))
    o = dict(k=26, boden=-.45, mitte=[-16, 2, 3])
    for s, x in (('left', 1), ('right', -1)):
        k = f'workshop/workshop_{s}'; o_ = dict(o, mitte=[-16*x, 2, 3])
        J.append((f'{REV}/workshop/workshop_{s}_tor.jpg', [dict(g=neu(k), titel=f'Schwingtor t={t:.1f} s', clip='Door_service_cycle', t=t) for t in (0, 1, 2, 3)], [[-29*x, 8, 25, -17*x, 5.2, 4]], dict(w=420, h=340, **o_)))
        J.append((f'{REV}/workshop/workshop_{s}_lift.jpg', [dict(g=neu(k), titel=f'Hebebühne t={t:.1f} s', clip='Lift_service_cycle', t=t) for t in (0, 2.2, 3)], [[-17*x, 6, 3.5, -10.4*x, 3.2, -4.2]], dict(w=460, h=360, **o_)))
    J.append((f'{REV}/workshop/leben.jpg', [dict(g=neu('workshop/workshop_left'), titel=f'Clip „Leben“ t={t:.1f} s', clip='Leben', t=t) for t in (0, 1.1, 2.3)], [[-31, 14.5, 12, -23.6, 11.4, 3], [-11, 13, 17, -11.5, 11.2, 6]], dict(w=460, h=360, **o)))
    for s, x, z in (('left', 1, 0), ('right', -1, 0), ('rear_left', 1, 1), ('rear_right', -1, 1)): J.append((f'{REV}/hangar/hangar_{s}_tore.jpg', [dict(g=neu(f'hangar/hangar_{s}'), titel=f'Sektionaltore t={t:.2f} s', clip='Authoring_Door_Sweep_Open_Close_Open', t=t) for t in (0, .5, 1, 1.5)], [[(-20+6*z)*x, 6, 27+14*z, (-21+6*z)*x, 3.2, 3+14*z, 40]], dict(w=440, h=300, k=26, boden=-.45, mitte=[(-21+6*z)*x, 2, 3+14*z])))
    J.append((f'{REV}/hangar/leben.jpg', [dict(g=neu('hangar/hangar_left'), titel=f'Clip „Leben“ t={t:.1f} s', clip='Leben', t=t) for t in (.2, 1.4, 2.8)], [[-13.6, 6.6, 16, -13.6, 5.2, 4], [-23.9, 2.4, 4, -25, 1.5, -6]], dict(w=440, h=330, k=26, boden=-.45, mitte=[-21, 2, 0])))
    b = dict(k=18, boden=-.05, mitte=[0, 3, 0]); k = 'base/homebase'
    J.append((f'{REV}/base/fortschritt.jpg', [dict(g=neu(k), titel=f'{t:.0f} % aufgetaut', clip='Fortschritt', t=t) for t in (0, 25, 50, 75, 99.99)], [[-2.9, 5.2, .95, 0, 4.72, -1.25, 58]], dict(w=380, h=400, **b)))
    J.append((f'{REV}/base/leben.jpg', [dict(g=neu(k), titel=f'Clip „Leben“ t={t:.1f} s', clip='Leben', t=t) for t in (.3, 1.4, 2.6)], [[-15, 9, -25, 0, 5.6, -1], [2.7, 4.7, -8.3, 4.5, 3.6, -6.1, 45], [-1.0, 4.3, 1.4, .1, 3.7, 4.2, 48]], dict(w=460, h=360, **b)))
    J.append((f'{REV}/base/innen.jpg', [dict(g=neu(k), titel=f'Räume, {t} % aufgetaut', clip='Fortschritt', t=t) for t in (40,)], [[0, 4.75, -10.5, 0, 4.4, 0, 40], [-2.9, 4.9, 2.2, -4.3, 3.8, 6, 62], [1.75, 4.9, 3.1, 4.0, 3.5, 6.2, 62], [-3.3, 5.0, -1.4, 5, 3.9, 1.6, 58]], dict(w=560, h=420, **dict(b, k=60))))
    J.append((f'{REV}/base/grundriss.jpg', [dict(g=neu(k), titel='ohne Dach', clip='Fortschritt', t=40, weg='Dach'), dict(g=neu(k), titel='mit Dach', clip='Fortschritt', t=40)], [[-9, 17, -13, 0, 3, -.5, 40], [-16, 10, 19, 0, 5, 0, 40]], dict(w=640, h=480, **b)))
    f = [dict(g='gelaendewagen/gelaendewagen.glb', pos=[-8.5, 0, -11.5], rot=[0, .5, 0]), dict(g=neu('robots/grosser_roboter'), pos=[5.2, 0, -12.5], rot=[0, -.4, 0]), dict(g=neu('robots/kleiner_roboter'), pos=[8.0, 0, -13], rot=[0, -.2, 0]), dict(g=neu('player/host'), pos=[-4.4, 0, -14.2], rot=[0, .2, 0]), dict(g=neu('player/guest'), pos=[-3.2, 0, -14.4], rot=[0, -.2, 0]), dict(g=neu('supply/speicher'), pos=[10.5, 0, -9]), dict(g=neu('supply/gasanschluss'), pos=[8, 0, -9])]
    J.append((f'{REV}/gemeinsam.jpg', [dict(g=neu(k), clip='Fortschritt', t=40, dazu=f)], [[-9, 6.5, -29, 1, 4.3, -5, 40]], dict(w=1500, h=820, **b)))
    return J
if __name__ == '__main__':
    D = json.load(open(os.path.join(REV, 'pruefung.json'), encoding='utf-8')); J = [j for j in jobs() if len(sys.argv) < 2 or any(a in j[0] for a in sys.argv[1:])]; J.sort(key=lambda j: -len(j[1])*('hangar' in j[0] or 'workshop' in j[0] or 'base' in j[0])); n = min(5, len(J))
    with cf.ThreadPoolExecutor(n) as ex: list(ex.map(viele, [J[i::n] for i in range(n)]))
    print(len(J), 'Bilder')
