"""Compile a full-framing contact sheet and small QA results; never color-correct evidence."""
import sys,json
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw,ImageFont
root=Path(__file__).parent
proof=root/(sys.argv[1] if len(sys.argv)>1 else 'proof-r3')
def face(px,bold=False):
    for p in (Path('C:/Windows/Fonts')/('segoeuib.ttf' if bold else 'segoeui.ttf'),
              Path('/usr/share/fonts/truetype/dejavu')/('DejaVuSans-Bold.ttf' if bold else 'DejaVuSans.ttf')):
        if p.exists(): return ImageFont.truetype(str(p),px)
    return ImageFont.load_default(size=px)
pairs=[
 ('00-game-starfield','01 / BASIS','Aktueller Spielhimmel','#aac2de'),
 ('01-studio-e169','02 / BASIS','Bisheriger Studio-Himmel (E169)','#aac2de'),
 ('02-packed-ice-day','03 / ENTWURF','Klarer Eistag','#89cde9'),
 ('03-apricot-hour','04 / ENTWURF','Aprikosenabend','#ffb982'),
 ('04-snow-bearing','05 / ENTWURF','Schneefront','#adc7d0'),
 ('05-polar-veil','06 / ENTWURF','Polarnacht','#83ddc1')]
w,h=740,416; margin,gutter=26,20; top=98; footer=68; row=h+footer+18
im=Image.new('RGB',(2*w+gutter+margin*2,top+3*row+8),'#101e2b');d=ImageDraw.Draw(im)
d.text((margin,13),'EISPLANET  /  HIMMELSSTUDIE',font=face(33,True),fill='#f2f7fa')
d.text((margin,58),'Gleiche Kamera und Umgebung  ·  6 native Bevy-Aufnahmen  ·  1280 × 720 pro Motiv',font=face(19),fill='#becbd4')
for a,(file,code,title,color) in enumerate(pairs):
    x=margin+(a%2)*(w+gutter);y=top+(a//2)*row
    orig=Image.open(proof/(file+'.png')).convert('RGB')
    assert orig.size==(1280,720)
    im.paste(orig.resize((w,h),Image.Resampling.LANCZOS),(x,y))
    d.rectangle((x,y+h,x+w-1,y+h+footer),fill='#172b38')
    d.rectangle((x,y+h,x+5,y+h+footer),fill=color)
    d.text((x+15,y+h+5),code,font=face(14,True),fill=color)
    d.text((x+15,y+h+23),title,font=face(26,True),fill='#edf3f7')
im.save(root/'Himmelsvergleich.jpg',quality=92,optimize=True,subsampling=0)
def delta(aa,bb):
    imgs=[np.asarray(Image.open(proof/(n+'.png')).convert('RGB')).astype(np.int16) for n in (aa,bb)]
    df=np.abs(imgs[0]-imgs[1]);sky=df[:300]
    return dict(mean_rgb_difference_0_to_255=round(float(df.mean()),6),
                sky_mean_rgb_difference_0_to_255=round(float(sky.mean()),6),
                max_channel_difference=int(df.max()), fraction_pixels_changed=round(float((df.max(2)>0).mean()),6))
pairs=[('06-wrap-minus','07-wrap-plus'),('08-cycle-zero','09-cycle-one'),
       ('10-pan-minus','11-pan-cross'),('11-pan-cross','12-pan-plus'),('13-drift-a','14-drift-b')]
r={a+' vs '+b:delta(a,b) for a,b in pairs}
(proof/'continuity.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf-8')
print(json.dumps(r))
