"""Schreibt Auftraege fuer schau.py und ruft Blender auf.  python boegen.py <tier> [ansicht|gesicht|clips|<Clipname>|lod ...] [--nach ordner]"""
import json, os, subprocess, sys, tempfile
HIER = os.path.dirname(os.path.abspath(__file__)); BL = os.environ.get('BLENDER', r'E:\Studio\tools\blender\blender.exe')
T = {'fuchs': dict(o='wildlife', m=[0, .27, .10], w=1.10, k=[0, .445, -.31], kw=.36, clips=['Stehen', 'Schnuppern', 'Aufmerken', 'Traben', 'Rennen']),
     'hase': dict(o='wildlife', m=[0, .25, .02], w=.86, k=[0, .33, -.20], kw=.36, clips=['Sitzen', 'Fressen', 'Aufmerken', 'Hoppeln', 'Rennen']),
     'reh': dict(o='wildlife', m=[0, .52, .05], w=1.75, k=[0, .95, -.45], kw=.55, clips=['Stehen', 'Fressen', 'Aufmerken', 'Gehen', 'Rennen']),
     'vogel': dict(o='birds', m=[0, .052, .008], w=.20, k=[0, .080, -.045], kw=.085, clips=['Sitzen', 'Singen', 'Putzen', 'Abflug', 'Fliegen', 'Gleiten', 'Landen']),
     'hund': dict(o='pets', m=[0, .32, .06], w=1.25, k=[0, .56, -.36], kw=.48, clips=['Stehen', 'Liegen', 'LiegenKopfHeben', 'Schlafen', 'Aufstehen', 'Hinlegen'])}
def bogen(n, was, nach):
    t = T[n]; g = lambda l: os.path.join(HIER, '..', t['o'], f'{n}_lod{l}.glb'); a = dict(aus=os.path.join(nach, f'{n}_{was}.jpg'), spalten=3, kachel=[520, 420], guete=86); s = lambda clip, ph, az, text, z=t['m'], w=t['w'], el=8, l=0: dict(glb=g(l), clip=clip, t=ph, az=az, el=el, ziel=z, weite=w, text=text); c0 = t['clips'][0]
    if was == 'ansicht': a['schuesse'] = [s(c0, 0, z, x) for z, x in ((90, 'Seite'), (45, 'Dreiviertel'), (0, 'vorn'), (135, 'hinten schraeg'), (180, 'hinten'))]+[s(c0, 0, 60, 'von oben', el=50)]
    elif was == 'gesicht': a['schuesse'] = [s(c0, 0, z, x, t['k'], t['kw'], el=e) for z, x, e in ((0, 'vorn', 4), (35, 'Dreiviertel', 6), (90, 'Profil', 4), (-150, 'hinten', 15))]+[s(c0, 0, 35, 'von oben', t['k'], t['kw'], el=40), s(c0, 0, 20, 'von unten', t['k'], t['kw'], el=-18)]
    elif was == 'clips': a.update(spalten=5, kachel=[384, 310], schuesse=[s(c, p, 75 if i % 2 == 0 else 40, f'{c} {p:.2f}') for i, c in enumerate(t['clips']) for p in ((0, .2, .4, .6, .8) if c not in ('Aufmerken', 'Aufstehen', 'Hinlegen', 'Abflug', 'Landen') else (0, .25, .5, .75, 1))])
    elif was == 'lod': a['schuesse'] = [s(c0, 0, 60, f'LOD{l}', l=l) for l in (0, 1, 2)]+[s(c0, 0, 35, f'LOD{l}', t['k'], t['kw'], l=l) for l in (0, 1, 2)]
    else: a.update(spalten=4, kachel=[420, 330], schuesse=[s(was, i/8, 90, f'{was} {i/8:.3f}', el=4) for i in range(8)]+[s(was, i/4, 25, f'{i/4:.2f}', el=10) for i in range(4)])
    p = os.path.join(tempfile.gettempdir(), f'bogen_{n}_{was}.json'); json.dump(a, open(p, 'w', encoding='utf-8')); r = subprocess.run([BL, '-b', '--factory-startup', '-t', '3', '-P', os.path.join(HIER, 'schau.py'), '--', p], capture_output=True, text=True, errors='replace', creationflags=0x4000); print(a['aus'] if 'OK ' in r.stdout else r.stdout[-1500:]+r.stderr[-1500:])
if __name__ == '__main__':
    a = sys.argv[1:]; nach = None
    if '--nach' in a: i = a.index('--nach'); nach = a[i+1]; del a[i:i+2]
    for w in a[1:] or ['ansicht', 'gesicht', 'clips', 'lod']: bogen(a[0], w, nach or os.path.join(HIER, '..', T[a[0]]['o'], 'review'))
