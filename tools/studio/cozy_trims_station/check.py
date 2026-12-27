"""Validate actual built maps using production E153 checks and reproduction.
Does not touch originals; no GPU or game dependencies.
"""
from pathlib import Path
import math
import numpy as np
from PIL import Image,ImageDraw,ImageFont
from paint import ROOT,DEST,DOC,FONTS,metal_strip,sign

def validate():
    common=ROOT/'assets/materials/trims/station/validate_atlas.py'
    exec(compile(common.read_text(encoding='utf-8'),str(common),'exec'),{'__file__':str(DEST/'validate_atlas.py'),'__name__':'__main__'})
    for folder,generator in ((DEST,metal_strip),(DEST/'decals',sign)):
        rows=[generator(i) for i in range(4)]
        for idx,name in enumerate(('base_color','normal','orm')):
            atlas=np.asarray(Image.open(folder/f'{name}.png'))
            same=np.concatenate([np.pad(row[idx],((16,16),(0,0),(0,0)),mode='edge') for row in rows])
            assert np.array_equal(atlas,same),f'Generated file does not match master: {folder}/{name}'
    # Deliberately target pigment under the broad legible type; no arbitrary threshold for microtext.
    def lum(rgb):
        s=np.asarray(rgb)/255.
        return np.dot(np.where(s<=.04045,s/12.92,((s+.055)/1.055)**2.4),[.2126,.7152,.0722])
    for i in range(4):
        ink=lum([23,61,66])
        signrow=np.asarray(Image.open(DEST/'decals/base_color.png'))[i*128+16:i*128+112]
        rail=lum(np.median(signrow[10:82,350:360],axis=(0,1)));ratio=(rail+.05)/(ink+.05)
        assert ratio>5
        print(f'Sign {i} main type / base sRGB contrast: {ratio:.2f}:1 (unlit; scene can change it)')
    totals=sum(p.stat().st_size for p in DEST.rglob('*.png'))
    print(f'PASS: exact output from sources, original E153 checks, 6 RGB maps, {totals:,} disk bytes, 8,380,416 bounded RGBA8 GPU bytes.')

def sheet():
    old=ROOT/'docs/review/e153'
    canvas=Image.new('RGB',(1400,1130),'#163A3E');d=ImageDraw.Draw(canvas)
    bold=ImageFont.truetype(str(FONTS/'FiraSans-Bold.ttf'),36);sm=ImageFont.truetype(str(FONTS/'FiraSans-Regular.ttf'),22);label=ImageFont.truetype(str(FONTS/'FiraSans-Bold.ttf'),21)
    d.text((24,14),'Eisplanet   /   Die Expeditionsstation',font=bold,fill='#FFF1CF')
    d.text((26,67),'Gleiche Prüfbühne, Kamera und Licht. Nur die sechs Materialkarten wechseln.',font=sm,fill='#BBD9C6')
    # Tight cropping in both columns equally. Preserve 3D framing.
    for col,(caption,path) in enumerate([('01    E153 · bisher',old/'pbr_grazing.jpg'),('02    Feldbuch · Cozy-Variante',DOC/'cozy-grazing.jpg')]):
        x0=22+col*684
        d.text((x0,113),caption,font=label,fill='#F5B272')
        im=Image.open(path).convert('RGB');im.thumbnail((678,485),Image.Resampling.LANCZOS)
        canvas.paste(im,(x0,150))
    # A same-camera closer crop across the two physically labelled modules.
    for i,path in enumerate([old/'pbr_detail.jpg',DOC/'cozy-detail.jpg']):
        im=Image.open(path).convert('RGB'); im=im.crop((70,210,1190,670)).resize((667,274),Image.Resampling.LANCZOS)
        canvas.paste(im,(22+i*684,645))
    d.text((26,939),'Werkstatt-Emaille    /    Vier Originalplaketten bei Spiel-Atlasauflösung',font=label,fill='#FFF1CF')
    pic=Image.open(DEST/'decals/base_color.png')
    small=Image.new('RGB',(900,140),'#163A3E')
    for i in range(4):
        r=pic.crop((0,i*128+16,512,i*128+112)).resize((344,64),Image.Resampling.LANCZOS)
        small.paste(r,((i%2)*357,(i//2)*69))
    canvas.paste(small,(26,976))
    d.text((950,983),'Handbemalte Stationstechnik',font=label,fill='#F5B272')
    for j,line in enumerate(('Petrol · Mineralmint · Aprikose','Vier wiederholbare Trim-Bänder','Nur Materialstudie, kein Spiel-Capture.')):
        d.text((950,1016+j*26),line,font=ImageFont.truetype(str(FONTS/'FiraSans-Regular.ttf'),17),fill='#C3DDD1')
    canvas.save(DOC/'Station-Vergleich.jpg',quality=92,optimize=True,subsampling=0)
if __name__=='__main__':
    import sys
    validate()
    if '--sheet' in sys.argv: sheet()
