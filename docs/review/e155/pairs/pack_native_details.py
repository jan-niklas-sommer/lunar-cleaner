"""Native 1:1 detail crops for the documented E155 A/B review, without resampling."""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw

p=argparse.ArgumentParser()
p.add_argument('before',type=Path)
p.add_argument('after',type=Path)
p.add_argument('out',type=Path)
a=p.parse_args()
specs={'station-paired':(590,625,1500,930),'shop':(430,270,1415,770)}
for case,box in specs.items():
    ims=[Image.open(src/f'{side}-{case}-2520x1080'/'capture.png').convert('RGB').crop(box)
         for side,src in (('before',a.before),('after',a.after))]
    w,h=ims[0].size
    b=Image.new('RGB',(w,2*h+76),(16,28,40))
    d=ImageDraw.Draw(b)
    for i,im in enumerate(ims):
        y=i*(h+38)
        d.text((10,y+12),('Vorher','Nachher')[i]+f' - 1:1 Pixel-Crop, 2520x1080, {box}',fill='white')
        b.paste(im,(0,y+38))
    b.save(a.out/(case+'-2520x1080-detail.jpg'),quality=91,subsampling=0)
