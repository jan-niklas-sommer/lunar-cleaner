"""Arrange actual renders without retouching. Requires Pillow; raw image folders stay outside Git.
Modes: python tools/review_trim_proof.py <studio-dir> <image.jpg>
       python tools/review_trim_proof.py <gameplay/native-dir> <image.jpg> gameplay|native
"""
from pathlib import Path
import sys
from PIL import Image, ImageDraw, ImageFont

src,out=map(Path,sys.argv[1:3])
mode=sys.argv[3] if len(sys.argv)>3 else 'studio'
def board(w,h): return Image.new("RGB",(w,h),(24,38,43))
def label(im,xy,s): ImageDraw.Draw(im).text(xy,s,fill=(225,232,223),font=ImageFont.load_default(size=15))
def render(path): return Image.open(src/path).convert("RGB")
def place(im,source,x,y,w,h):
    im.paste(source.resize((w,h),Image.Resampling.LANCZOS),(x,y))
if mode=='studio':
    sw,sh=480,320
    page=board(sw*3,2*(sh+29)+20)
    for r,state in enumerate(("before","after")):
        for c,view in enumerate(("overview","grazing","far")):
            im=render(f"{state}-{view}.png");x,y=c*sw,r*(sh+29)
            label(page,(x+10,y+6),f"{state.upper()}  /  {view.upper()}")
            place(page,im,x,y+29,sw,sh)
    label(page,(10,2*(sh+29)+1),"Same camera and lights. Blender studio inspection; gameplay shown separately.")
elif mode=='gameplay':
    sw,sh,dw,dh=640,360,640,280
    page=board(sw*2,2*(sh+dh+54))
    for role,role_name,box in [(0,'ego',(.55,.58,.9,.99)),(1,'partner',(.39,.25,.60,.77))]:
        for c,state in enumerate(('before','after')):
            im=render(f"{state}-settled-{role_name}-game.png");w,h=im.size
            top=role*(sh+dh+54);x=sw*c
            label(page,(x+10,top+6),f"{state.upper()} / {role_name.upper()} / frame 480")
            place(page,im,x,top+26,sw,sh)
            label(page,(x+10,top+sh+30),"Detail from the same frame (no retouching)")
            crop=im.crop(tuple(round(a*(w if i%2==0 else h)) for i,a in enumerate(box)))
            crop.thumbnail((dw,dh),Image.Resampling.LANCZOS)
            page.paste(crop,(x+(dw-crop.width)//2,top+sh+54))
elif mode=='native':
    sw,sh=500,362
    page=board(sw*2,4*(sh+27))
    for r,(angle,dist) in enumerate([('front','grazing'),('front','far'),('rear','grazing'),('rear','far')]):
        for c,state in enumerate(('before','after')):
            im=render(f'{state}-{angle}-{dist}.png');x,y=c*sw,r*(sh+27)
            label(page,(x+8,y+5),f'{state.upper()} / {angle.upper()} / {dist.upper()}')
            place(page,im,x,y+27,sw,sh)
else:
    raise SystemExit("Expected studio, gameplay, or native")
page.save(out,quality=91,subsampling=0)
