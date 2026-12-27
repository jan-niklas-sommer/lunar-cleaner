"""Assemble three genuine side-by-side CPU renders (not screen mockups)."""
from pathlib import Path
import sys
import numpy as np
from PIL import Image,ImageDraw,ImageFont
from paint import ROOT, DOC
src=Path(sys.argv[1])
font=lambda n,b=False:ImageFont.truetype(str(ROOT/'assets/fonts'/('FiraSans-Bold.ttf' if b else 'FiraSans-Regular.ttf')),n)
w,h=558,372
im=Image.new('RGB',(1164,1368),'#F3E2C7');d=ImageDraw.Draw(im)
d.text((20,16),'Feldwerk   /   Materialprobe',font=font(34,True),fill='#264950')
d.text((21,67),'Originalgeometrie  ·  identische Kamera, UV und Beleuchtung  ·  Cycles CPU',font=font(18),fill='#40585B')
for j,label in enumerate(('VORHER  /  E150 · E151','NACHHER  /  FELDBUCH')):
    d.rounded_rectangle((20+j*566,102,20+j*566+w,138),8,fill=('#7D857E','#375D61')[j])
    d.text((34+j*566,110),label,font=font(16,True),fill='#FFF3D7')
for i,name in enumerate(('01  Taschenbrenner  /  Glasierte Schale, flacher Stanzdeckel und runder Nickelbund',
                         '02  Werkstatthelfer  /  Lackblech, keramische Abdeckung und abgesetzte Wartungsfläche',
                         '03  Energiespeicher  /  Steinzeugrippen, Dichtungsränder und Statusfenster')):
    y=152+400*i
    for j,key in enumerate(('before','after')):
        shot=Image.open(src/f'{i}-{key}.png').convert('RGB');assert shot.size==(660,440)
        im.paste(shot.resize((w,h),Image.Resampling.LANCZOS),(20+566*j,y))
    before=np.asarray(Image.open(src/f'{i}-before.png').convert('RGB'),float)
    after=np.asarray(Image.open(src/f'{i}-after.png').convert('RGB'),float)
    different=(abs(before-after).max(axis=-1)>8).mean()
    assert different>.035, f'Visually identical proof pair? {i}: {different}'
    d.text((25,y+377),name,font=font(16),fill='#304C50')
im.save(DOC/'modelle-vergleich.jpg',quality=92,subsampling=0)
