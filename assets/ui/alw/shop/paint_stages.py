#!/usr/bin/env python3
'''Original transparent illustration pedestals for E349.
The outer material is the shared E345 nine-slice; these are small painted
scene cutouts beneath exact catalogue icons, not separate widget styles.
Generate with Pillow from this source, no external artwork or network.
'''
from pathlib import Path
from PIL import Image,ImageDraw,ImageFilter
import math,random
DEST=Path(__file__).parent
S=256
def rgba(*rgb):return (*rgb,255)
def shade(a,b,t):return tuple(round(x+(y-x)*t) for x,y in zip(a,b))
def paint_stage(industrial=False):
    rng=random.Random(9202+industrial)
    im=Image.new("RGBA",(S,S))
    # Compact elliptical warm workshop skylight, soft edges. No baked object.
    for y in range(30,231):
        for x in range(23,234):
            dx=(x-128)/100;dy=(y-138)/95;r=math.sqrt(dx*dx+dy*dy)
            if r>=1:continue
            highlight=max(0,1-math.hypot((x-102)/103,(y-96)/92))
            t=min(1,max(0,highlight*.9+.05+rng.uniform(-.022,.022)))
            col=shade((21,60,67),(86,143,147),t)
            alpha=round(246*min(1,(1-r)*9))
            im.putpixel((x,y),(*col,alpha))
    # Sketchy glaze strips following the material, not visual noise on text.
    brush=Image.new("RGBA",im.size);d=ImageDraw.Draw(brush)
    for _ in range(170):
        x=rng.randint(35,222);y=rng.randint(50,213)
        if ((x-128)/97)**2+((y-138)/89)**2>0.86:continue
        ln=rng.randrange(5,20);lift=rng.randint(-2,3)
        d.line([(x,y),(x+ln,y+lift)],fill=(175,216,204,rng.randint(4,17)),width=rng.choice([1,1,2]))
    im=Image.alpha_composite(im,brush)
    d=ImageDraw.Draw(im,"RGBA")
    # Hand-shaped frost rim and tiny faceted chips around the silhouette.
    d.arc((25,38,232,231),225,325,fill=(164,220,224,175),width=3)
    d.arc((30,36,228,228),185,252,fill=(180,227,233,200),width=2)
    d.arc((29,41,228,231),27,148,fill=(16,49,59,160),width=3)
    def shard(cx,cy,h,slope):
        pts=[(cx-5,cy+4),(cx+slope,cy-h),(cx+9,cy-5),(cx+4,cy+6)]
        d.polygon(pts,fill=(86,155,168,216),outline=(175,225,230,212))
        d.polygon([pts[1],pts[2],(cx+2,cy-1)],fill=(214,244,238,200))
        d.line([pts[1],(cx+2,cy-1),pts[3]],fill=(41,99,117,185),width=1)
    for vals in [(46,201,22,-9),(55,211,12,-2),(205,206,17,5),(194,213,10,2),(39,187,13,-5)]:
        shard(*vals)
    glow=Image.new("RGBA",im.size)
    g=ImageDraw.Draw(glow)
    g.ellipse((48,185,208,222),fill=(234,142,58,98))
    glow=glow.filter(ImageFilter.GaussianBlur(12))
    im=Image.alpha_composite(im,glow)
    d=ImageDraw.Draw(im,"RGBA")
    # Three-level rounded metal rest/wooden work stand with painted highlights.
    if industrial:
        points=[(46,205),(128,183),(211,204),(207,218),(128,239),(51,219)]
        d.polygon(points,fill=rgba(20,50,59),outline=rgba(132,202,210),width=2)
        d.polygon([(49,205),(128,184),(208,205),(128,226)],fill=rgba(50,103,114))
        d.line([(54,208),(128,227),(203,207)],fill=rgba(178,219,220),width=2)
        d.polygon([(114,229),(129,232),(142,228),(142,233),(129,237),(114,233)],fill=rgba(202,102,57))
        for x,y in [(63,209),(193,208),(128,222)]:
            d.ellipse((x-3,y-2,x+3,y+2),fill=rgba(242,179,93),outline=rgba(25,63,69))
    else:
        d.ellipse((45,195,211,233),fill=rgba(19,48,55))
        d.ellipse((47,191,209,224),fill=rgba(116,72,48),outline=rgba(59,55,43),width=2)
        d.ellipse((46,187,210,220),fill=rgba(183,125,72),outline=rgba(244,181,96),width=2)
        d.arc((49,190,206,217),185,352,fill=rgba(255,215,141),width=2)
        for i in range(6):
            y=199+i*2
            d.line([(67+i,y),(99,y+1),(128,y-1),(169+i,y)],fill=(94,61,44,110),width=1)
        d.arc((58,188,198,219),0,180,fill=(80,54,39,180),width=2)
    # Tiny warm flecks on dark backdrop; no faux stars or neon UI.
    for cx,cy,r in [(60,68,2),(198,78,2),(52,110,1),(190,53,1),(212,137,1)]:
        d.ellipse((cx-r,cy-r,cx+r,cy+r),fill=(246,187,105,145))
    return im

if __name__=="__main__":
    paint_stage(False).save(DEST/"equipment-stage.png",optimize=True)
    paint_stage(True).save(DEST/"industry-stage.png",optimize=True)
