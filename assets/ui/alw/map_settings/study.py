"""Static before/after composition of real ALW UI assets.
The coordinates below are non-game synthetic diagram fixtures for legibility.
No gameplay capture, save data, GPU render or hardware readback is claimed.
"""
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import math
P=Path(__file__).resolve().parent
A=P.parents[2]
F=A/'ui/alw/foundation'
OLD=A/'studio/cozy/menus'
C=Image.new('RGBA',(1592,1160),(20,50,59,255))
d=ImageDraw.Draw(C)
INK=(24,56,63);CREAM=(255,241,214);MUTED=(188,217,216);WARM=(248,184,90)
def txt(x,y,t,n=18,b=False,col=CREAM):
    f=ImageFont.truetype(str(A/'fonts'/('FiraSans-Bold.ttf' if b else 'FiraSans-Regular.ttf')),n)
    d.text((x,y),t,font=f,fill=col,anchor='lt')
def paste(im,xy,sz=None):
    if sz:im=im.resize(sz,Image.Resampling.LANCZOS)
    C.alpha_composite(im.convert('RGBA'),xy)
def art(path):return Image.open(path).convert("RGBA")
def nine(path,size,source=24,dest=12):
    """Same fixed-border geometry contract as brand.Material.image."""
    im=art(path);w,h=im.size;a,b=size
    sx=(0,source,w-source,w);sy=(0,source,h-source,h)
    dx=(0,dest,a-dest,a);dy=(0,dest,b-dest,b)
    out=Image.new("RGBA",size)
    for iy in range(3):
        for ix in range(3):
            piece=im.crop((sx[ix],sy[iy],sx[ix+1],sy[iy+1]))
            piece=piece.resize((dx[ix+1]-dx[ix],dy[iy+1]-dy[iy]),Image.Resampling.LANCZOS)
            out.alpha_composite(piece,(dx[ix],dy[iy]))
    return out
# Existing shared paper and old actual icon contrasted with E345 card/button.
txt(40,25,'A LITTLE WARMER    /    E350',31,True)
txt(42,65,'STATIC SOURCE-ASSET STUDY   •   IDENTICAL LABELS AND DIAGRAM POINTS   •   NOT AN IN-GAME SCREENSHOT',17,False,MUTED)
for x,title in [(40,'BEFORE  /  category identity'),(812,'AFTER  /  enamel + explicit category')]:
    txt(x,106,title,21,True,WARM)
    paper=art(OLD/'fieldbook.png').resize((428,498))
    paste(paper,(x+140,139))
    # Stable original category rows, no made-up actual settings readback.
    txt(x+195,210,'EINSTELLUNGEN',24,True,INK)
    txt(x+196,245,'Anzeige, Grafik, Audio, Steuerung',14,False,INK)
    for i,(label,kind) in enumerate([('Anzeige','display'),('Grafik','graphics'),('Audio','audio'),('Steuerung','controls'),('Sprache & Komfort','comfort')]):
        yy=282+i*53
        if x==40:
            paste(art(OLD/'button-rest.png'),(x+192,yy),(314,44))
            paste(art(OLD/'icon-settings.png'),(x+203,yy+5),(32,32))
            txt(x+248,yy+12,label,19,True,INK)
        else:
            paste(nine(F/'button-secondary-normal.png',(314,44)),(x+192,yy))
            paste(art(P/f'setting-{kind}.png'),(x+202,yy+3),(36,36))
            txt(x+248,yy+11,label,19,True,CREAM)
    if x==40:paste(art(OLD/'button-rest.png'),(x+192,552),(314,42));col=INK
    else:paste(nine(F/'button-secondary-normal.png',(314,42)),(x+192,552));col=CREAM
    txt(x+214,562,'←  Zurück',18,True,col)

# Equal neutral chart geometry, illustrative points only (not simulated world).
points=[(152,132),(248,92),(306,212),(102,265),(201,244),(535,78),(654,125),(558,263),(474,190),(681,222)]
links=[[0,1,2],[0,3,4,2],[5,6,9,7,8,5]]
def sample(new):
    if new:im=art(P/'atlas-chart.png')
    else:
        im=Image.new('RGBA',(768,384),(255,241,207,255));o=ImageDraw.Draw(im)
        for cx in (192,576):o.ellipse((cx-172,20,cx+172,364),fill=(213,232,217),outline=(23,61,66),width=2)
    q=ImageDraw.Draw(im)
    rust=(204,101,57) if new else(126,65,41)
    gold=(248,184,90) if new else(249,194,115)
    mint=(181,229,177) if new else(168,229,199)
    paper=CREAM if new else(255,241,207)
    ink=INK if new else(23,61,66)
    for k,path in enumerate(links):q.line([points[i] for i in path],fill=rust if k%2==0 else((153,213,231) if new else(66,90,81)),width=2)
    for i,(x,y) in enumerate(points):
        if i==4:q.ellipse((x-11,y-11,x+11,y+11),outline=gold,width=2)
        q.ellipse((x-7,y-7,x+7,y+7),fill=mint if i in (0,5,8) else paper,outline=rust,width=2)
        if i==3:q.rectangle((x-2,y-2,x+2,y+2),fill=ink)
        elif new and i in (0,5,8):q.line([(x-3,y),(x-1,y+2),(x+3,y-3)],fill=ink,width=2)
        elif new:q.ellipse((x-2,y-2,x+2,y+2),fill=ink)
    x,y=192,192
    q.ellipse((x-5,y-5,x+5,y+5),fill=paper if new else ink,outline=ink,width=1)
    q.line([(x-6,y-5),(x,y-12),(x+6,y-5)],fill=paper if new else ink,width=3)
    q.line([(x,y),(x,y-12)],fill=paper if new else ink,width=3)
    # Identical individual frost dots, exactly no interpolated region.
    for i in range(110):
        t=i*0.52; xx=192+int(0.65*i*math.sin(t));yy=192+int(0.45*i*math.cos(t))
        q.ellipse((xx-1,yy-1,xx+1,yy+1),fill=mint if i%2 else gold)
    return im

for x,new in [(40,False),(812,True)]:
    txt(x,654,'NEUTRALER KARTEN-ATLAS  /  identische Testkoordinaten',20,True,WARM)
    sz=(740,448)
    if new:paste(nine(F/'card-normal.png',sz),(x,684));cc=CREAM
    else:d.rounded_rectangle((x,684,x+740,1132),radius=15,fill=(255,241,207),outline=(23,61,66),width=2);cc=INK
    txt(x+25,700,'A LITTLE WARMER / KARTE' if new else 'WALDPLANET / KARTE',22,True,cc)
    txt(x+25,734,'Layoutprobe mit Symbolen  ·  keine Spieldaten',15,False,cc)
    paste(sample(new),(x+30,764),(680,340))
    # Footer intentionally states that the dots are samples.
    txt(x+25,1110,'Einzelfrostpunkte  /  Keine echte Flächenabdeckung.',14,False,cc)
C.convert('RGB').save(P/'study-layout.png',optimize=True)
