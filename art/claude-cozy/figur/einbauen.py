"""Figur, Sitzfigur und Ich-Haende ins Spiel legen. Die Koerper teilen sich die Texturen in assets/models/player/texturen, die Haende tragen ihre eingebettet."""
import os, shutil
from figurkit import *
from figurkit import HIER, CO
Z = os.path.normpath(os.path.join(HIER, '..', '..', '..', 'assets', 'models', 'player')); os.makedirs(os.path.join(Z, 'texturen'), exist_ok=True); T = set()
for a in ('host', 'guest', 'host_seated', 'guest_seated'):
    for l in range(3):
        D, B = load(os.path.join(HIER, f'{a}_lod{l}.glb'))
        for i in D['images']: n = os.path.basename(i['uri']); T.add(n); i['uri'] = 'texturen/'+n
        glb(os.path.join(Z, a+(f'_lod{l}' if l else '')+'.glb'), D, bytearray(B[:D['buffers'][0]['byteLength']]))
for n in T: shutil.copyfile(os.path.join(CO, 'texturen', n), os.path.join(Z, 'texturen', n))
for h in ('hand_r', 'hand_l', 'hand_r_gast', 'hand_l_gast'): shutil.copyfile(os.path.join(HIER, h+'.glb'), os.path.join(Z, h+'.glb'))
print(len(T), 'Texturen')
