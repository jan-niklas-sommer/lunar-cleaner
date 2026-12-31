"""E348 original painted enamel HUD masters. Offline authoring only (Pillow).
No raster generation in the game. Logical pixels below match cozy_hud/mod.rs.
"""
from PIL import Image, ImageDraw, ImageFilter, ImageChops, ImageFont
from pathlib import Path
import math, random

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[3]
S=4
INK='#18383F'; SURFACE='#194852'; CARD='#285C65'; EDGE='#12323B'; CREAM='#FFF1D6'; MUTED='#BCD9D8'; ICE='#99D5E7'; WARM='#F8B85A'; COPPER='#CC6539'
MASTER={'pouch':(232,54),'price':(232,44),'radio':(190,48),'instrument':(252,78),'scan':(244,76),'notice':(400,62),'reticle':(23,23),'track':(166,7)}

def rgba(c):
    if isinstance(c,str): return tuple(int(c[i:i+2],16) for i in (1,3,5))+(255,)
    return (*c,255) if len(c)==3 else c

def box(a): return tuple(round(v*S) for v in a)
def points(a): return [tuple(round(x*S) for x in p) for p in a]
def line(d,xy,c,w=1): d.line(points(xy), fill=rgba(c),width=max(1,round(w*S)),joint='curve')
def rr(d,xy,r,c,o=None,w=1): d.rounded_rectangle(box(xy),radius=round(r*S),fill=rgba(c) if c else None,outline=rgba(o) if o else None,width=max(1,round(w*S)))
def ellipse(d,xy,c,o=None,w=1): d.ellipse(box(xy),fill=rgba(c) if c else None,outline=rgba(o) if o else None,width=max(1,round(w*S)))
def poly(d,xy,c,o=None,w=1):
    d.polygon(points(xy),fill=rgba(c))
    if o: line(d,[*xy,xy[0]],o,w)
def arc(d,xy,start,end,c,w): d.arc(box(xy),start,end,fill=rgba(c),width=max(1,round(w*S)))
def mix(a,b,t): return tuple(round(x+(y-x)*t) for x,y in zip(rgba(a)[:3],rgba(b)[:3]))

def paint_plate(w,h,seed,warm=False):
    # Enamel on shaped dark metal: shaded cut edge, soft contact shadow and
    # low-frequency brush movement. No random unbounded speckles under text.
    im=Image.new('RGBA',(w*S,h*S)); shadow=Image.new('L',im.size)
    ImageDraw.Draw(shadow).rounded_rectangle(box((3,4,w-2,h-2)),radius=round(min(13,h/3)*S),fill=140)
    shadow=shadow.filter(ImageFilter.GaussianBlur(2*S)); layer=Image.new('RGBA',im.size,(8,20,22,0));layer.putalpha(shadow);im.alpha_composite(layer)
    d=ImageDraw.Draw(im);r=min(13,h/3)
    rr(d,(1,1,w-3,h-4),r,EDGE)
    rr(d,(2.5,2,w-4.5,h-5.5),r-1.3, '#4C7E83' if not warm else '#AB714B')
    rr(d,(4.1,3.8,w-5.6,h-6.9),r-2.4, INK)
    inset=(5.4,5.1,w-6.8,h-8.3); mask=Image.new('L',im.size);ImageDraw.Draw(mask).rounded_rectangle(box(inset),radius=round((r-3.1)*S),fill=255)
    field=Image.new('RGBA',im.size);fd=ImageDraw.Draw(field)
    for y in range(h*S):
        t=y/max(1,h*S-1); rgb=mix('#2A5D66' if not warm else '#325C60','#194852',t)
        fd.line((0,y,w*S,y),fill=(*rgb,255))
    rng=random.Random(seed); grain=Image.new('L',(max(4,w//3),max(4,h//3)));grain.putdata([rng.randint(90,166) for _ in range(grain.width*grain.height)])
    grain=grain.resize(im.size,Image.Resampling.BICUBIC)
    pale=Image.new('RGBA',im.size,(182,216,207,0));pale.putalpha(grain.point(lambda x:max(0,int((x-127)*.24))));field.alpha_composite(pale)
    dark=Image.new('RGBA',im.size,(11,30,34,0));dark.putalpha(grain.point(lambda x:max(0,int((127-x)*.30))));field.alpha_composite(dark)
    field.putalpha(mask); im.alpha_composite(field);d=ImageDraw.Draw(im)
    # Offset embossed rim catches cold skylight above, earth-warm light below.
    line(d,[(r+2,3.1),(w*.42,2.4),(w-r-5,3.1)],'#87B9BF',.85)
    line(d,[(r+3,h-5.1),(w*.48,h-4.4),(w-r-6,h-5.1)],'#0E2930',1.25)
    # Distinct hand-worked cold/warm rim, like the logo's ice and amber extrusion.
    if warm:
        line(d,[(r,h-4.7),(r+8,h-4.0),(w*.21,h-4.2),(w*.37,h-5.1),(w*.59,h-4.4),(w-r-4,h-4.8)],'#744A34',1.75)
        line(d,[(r+5,h-5.7),(w*.19,h-5.2),(w*.30,h-5.8),(w*.45,h-5.4)],COPPER,1.1)
        line(d,[(r+8,h-5.7),(w*.15,h-5.25),(w*.21,h-5.5)],WARM,.75)
    else:
        line(d,[(w-r-24,h-5.5),(w-r-7,h-5.5)],COPPER,1.05)
    # Small irregular packed snow highlight in the top bevel, not over content.
    if w>120:
        poly(d,[(r+2,3.8),(r+6,2.1),(r+11,2.2),(r+16,3.5),(r+20,2.6),(r+23,4.0),(r+17,4.9),(r+11,4.5),(r+6,5.1)],'#9ECBD4')
        line(d,[(r+4,3.2),(r+8,2.8),(r+12,3.15),(r+16,4.0)],CREAM,.7)
    # Hand-brushed scuff glints restricted to rim, not text well.
    for a,b,y in [(11,16,6.6),(w-24,w-18,8),(w-15,w-10,9.3)]:
        line(d,[(a,y),(b,y-.4)],'#6C9699',.45)
    # Micro rivets at the two right rim ends. Tiny specular point, never a UI LED.
    for y in (r+1,h-r-5):
        if abs(y-h*.5)>3:
            ellipse(d,(w-10,y-1.6,w-6.8,y+1.6), '#733F2F','#B4774D',.5)
            line(d,[(w-9.2,y-.55),(w-8.2,y-.9)],WARM,.5)
    return im

def crystal(d,x,y,s=1):
    # Faceted icy bevel corner, small enough not to compete with labels.
    P=lambda a:[(x+u*s,y+v*s) for u,v in a]
    poly(d,P([(-7,1),(-3,-8),(1,-3),(3,-12),(6,-3),(10,-1),(6,3),(-2,4)]),'#4D899A','#1D515D',.6)
    poly(d,P([(-7,1),(-3,-8),(-1,1)]),'#A8D9DF')
    poly(d,P([(1,-3),(3,-12),(6,-3),(4,1)]),'#BDE9EF')
    line(d,P([(-5,0),(-3,-5),(-1,-1)]),CREAM,.8)
    line(d,P([(2,-3),(3,-9),(5,-3)]),'#E3F7F1',.7)

def snow(d,x,y,r,c,width):
    for k in range(6):
        a=(k+.5)*math.pi/3;v=(math.cos(a),math.sin(a));b=(x+v[0]*r,y+v[1]*r)
        line(d,[(x,y),b],c,width)
        for side in (-1,1):
            at=a+side*2.35
            line(d,[(x+v[0]*r*.73,y+v[1]*r*.73),(x+v[0]*r*.73+math.cos(at)*r*.28,y+v[1]*r*.73+math.sin(at)*r*.28)],c,width*.72)

def coin(d,x,y):
    # Overlapping pressed tokens, material lights and stamped snowflake.
    for dx,dy in ((-3,6),(2,3),(0,0)):
        ellipse(d,(x-13+dx,y-13+dy,x+13+dx,y+13+dy),'#6C392D','#112B34',1.5)
        ellipse(d,(x-12+dx,y-15+dy,x+12+dx,y+10+dy), '#CB7943','#F5BD76',.8)
    ellipse(d,(x-10,y-13,x+10,y+8),'#F3B256','#A65B37',.9)
    ellipse(d,(x-7.5,y-10.5,x+7.5,y+5.5),'#D98D43','#FBD890',.7)
    snow(d,x,y-2.5,6.8,'#925636',1.0);snow(d,x-.25,y-3,6.5,'#FFE2A4',.9)
    arc(d,(x-12,y-15,x+12,y+10),201,277,'#FFF1C8',1.2)

def droplet(d,x,y):
    poly(d,[(x,y-8),(x+6,y),(x+5,y+4),(x,y+6),(x-5,y+4),(x-6,y)],COPPER,EDGE,.7)
    poly(d,[(x,y-8),(x+3,y),(x+2,y+3),(x-3,y+1)],WARM)
    line(d,[(x-3,y),(x-2,y+2),(x,y+3)],CREAM,.8)

def cabin(d,x,y):
    rr(d,(x-9,y-1,x+9,y+10),2,'#EBD3A5',EDGE,1)
    poly(d,[(x-12,y),(x,y-10),(x+12,y)],COPPER,EDGE,1)
    line(d,[(x-10,y-1),(x,y-8),(x+10,y-1)],WARM,1)
    rr(d,(x-3,y+2,x+3,y+10),1,'#87573C')
    rr(d,(x+4,y+2,x+7,y+6),.5,ICE,EDGE,.6)
    line(d,[(x-12,y-1),(x-7,y-4)],CREAM,.8)
    arc(d,(x+7,y-15,x+19,y-3),275,358,MUTED,1)
    arc(d,(x+5,y-13,x+13,y-5),275,358,ICE,.8)

def well(d,x,y,w,h):
    rr(d,(x-2,y-2,x+w+2,y+h+2),9,EDGE)
    rr(d,(x,y,x+w,y+h),7,'#8AB4BC','#4B7D86',1.3)
    rr(d,(x+1.5,y+1.5,x+w-1.5,y+h-1.5),6,'#E8E3CD','#A9C6C8',.8)
    line(d,[(x+8,y+2),(x+w-7,y+2)],CREAM,.8)

def mark_notice(d,x,y):
    # Small enamel 'message' token, neutral on both status and warning states.
    rr(d,(x-9,y-11,x+10,y+8),6,'#CB793F',EDGE,1.3)
    rr(d,(x-7.5,y-10,x+8.5,y+6.5),5,WARM,'#FFE6A5',.8)
    poly(d,[(x-2,y+6),(x-5,y+11),(x+3,y+6)],WARM)
    for dx in (-4,0,4): ellipse(d,(x+dx-1,y-2,x+dx+1,y),INK)


def masters():
    for name,(w,h) in MASTER.items():
        if name=='track':
            im=Image.new('RGBA',(w*S,h*S));d=ImageDraw.Draw(im)
            rr(d,(0,0,w,h),3.2,COPPER)
            rr(d,(.5,.4,w-.55,h-1.2),2.6,WARM)
            line(d,[(3,1.15),(w-3,1.15)],'#FFF0C3',1.1)
            line(d,[(4,5.45),(w-4,5.45)],'#B56232',.75)
        elif name=='reticle':
            im=Image.new('RGBA',(w*S,h*S));d=ImageDraw.Draw(im);c=w*.5
            for a in range(0,360,90):
                k=math.radians(a);u=(math.cos(k),math.sin(k))
                a1=(c+u[0]*5.1,c+u[1]*5.1);a2=(c+u[0]*9,c+u[1]*9)
                line(d,[a1,a2],EDGE,2.8);line(d,[a1,a2],CREAM,1.15)
            ellipse(d,(c-2.4,c-2.4,c+2.4,c+2.4),EDGE)
            ellipse(d,(c-1.2,c-1.2,c+1.2,c+1.2),CREAM)
        else:
            im=paint_plate(w,h,len(name)*193,name in ('pouch','price','notice'));d=ImageDraw.Draw(im)
            if name=='pouch':
                # Raised sculpted copper pocket with an asymmetrical frosted shoulder.
                rr(d,(6.5,6.6,46,46),10,'#173D46','#0D3036',1.0)
                rr(d,(7.8,7.2,44,43.8),9,'#694631','#A36A46',1.0)
                coin(d,27,24)
                crystal(d,13,13,.63)
                line(d,[(48,12),(48,h-13)],'#54868B',.9)
                # Small ice chip grounds the warm coin in the ALW identity.
                crystal(d,w-20,12,.54)
            elif name=='price':
                # Warm droplet emerging from a compact cold crystal, not a generic status dot.
                ellipse(d,(6.5,10,28,31),EDGE,'#5D98A4',.8)
                crystal(d,13,23,.62)
                droplet(d,18.5,20)
                line(d,[(29,8),(29,h-13)],'#50828A',.7)
            elif name=='radio':
                cabin(d,24,22);line(d,[(43,11),(43,h-12)],'#54868B',.8)
            elif name=='instrument':
                well(d,14,13,47,47)
                rr(d,(71.5,58.4,241,68.2),4,EDGE,'#487780',.5)
                crystal(d,w-17,9,.72)
            elif name=='scan':
                well(d,14,23,39,39)
                # Stationary background emboss only, actual current material icon sits above it.
                crystal(d,33,45,1.15)
                crystal(d,w-15,9,.66)
            elif name=='notice':
                mark_notice(d,21,30);line(d,[(37,11),(37,h-14)],'#57878B',.7)
        im.resize((w*2,h*2),Image.Resampling.LANCZOS).save(HERE/f'{name}.png',optimize=True)


def font(name,size): return ImageFont.truetype(str(REPO/'assets/fonts'/name),size)
def make_proof():
    # Same actual historical native-scene image sampled away from its old text overlays.
    # This is a material/layout compositing witness, NOT a new engine screenshot.
    source=Image.open(REPO/'docs/abnahme/natur-einbau/nahsicht.jpg').convert('RGB')
    # Original montage: first snowy 960x540 tile, crop just inside old HUD area.
    bg=source.crop((0,79,960,480)).resize((1280,720),Image.Resampling.LANCZOS).convert('RGBA')
    f=lambda pt,b=True: font('FiraSans-Bold.ttf' if b else 'FiraSans-Regular.ttf',pt)
    icon_paths=[REPO/'assets/studio/cozy/icons/equipment/raster/feuerzeug-48.png',REPO/'assets/studio/cozy/icons/status/raster/ice-snow-48.png']
    icon_tool,icon_ice=[Image.open(p).convert('RGBA') for p in icon_paths]
    def panel(img,folder,key,x,y,w,h): img.alpha_composite(Image.open(folder/f'{key}.png').convert('RGBA').resize((w,h),Image.Resampling.LANCZOS),(x,y))
    old=bg.copy();d=ImageDraw.Draw(old);old_dir=REPO/'assets/studio/cozy/hud'
    for key,x,y,w,h in [('pouch',14,14,231,71),('price',20,82,218,32),('radio',1075,14,191,63),('instrument',14,625,258,81),('scan',1021,607,245,99),('notice',505,14,269,51),('reticle',629,349,23,23)]:panel(old,old_dir,key,x,y,w,h)
    d.text((88,28),'TEAMKASSE',font=f(12),fill='#425A51');d.text((87,41),'127,40',font=f(22),fill='#173D42');d.text((47,90),'28,45 m2 - 0/24 villages',font=f(13),fill='#7E4129');d.text((1134,27),'STATIONSFUNK',font=f(11),fill='#D5E8D9');d.text((1134,41),'Base - 18 m',font=f(16),fill='#FFF1CF');d.text((538,28),'Blizzard! Seek shelter',font=f(16),fill='#173D42');old.alpha_composite(icon_tool.resize((37,36)),(39,647));old.alpha_composite(icon_ice.resize((35,34)),(1038,638));d.text((95,636),'Tool',font=f(11),fill='#D5E8D9');d.text((94,648),'Lighter',font=f(18),fill='#FFF1CF');d.text((95,669),'Ground - 24 %',font=f(11),fill='#D5E8D9');d.rounded_rectangle((94,680,94+35,687),3,fill='#D8A85F');d.text((1041,624),'Ground beneath you',font=f(12),fill='#425A51');d.text((1078,643),'Melting snow',font=f(19),fill='#173D42');d.text((1043,673),'24% thawed',font=f(14,False),fill='#425A51')
    new=bg.copy();d=ImageDraw.Draw(new)
    for key,x,y,w,h in [('pouch',14,14,232,54),('price',14,72,232,44),('radio',1076,14,190,48),('instrument',14,628,252,78),('scan',1022,630,244,76),('notice',440,14,400,62),('reticle',629,349,23,23)]:panel(new,HERE,key,x,y,w,h)
    d.text((68,26),'127,40',font=font('FiraMono-Medium.ttf',23),fill=CREAM);d.text((47,80),'28,45 m2 - 0/24 villages',font=f(13),fill=CREAM);d.text((1122,27),'Base - 18 m',font=f(16),fill=CREAM);d.text((483,31),'Blizzard! Seek shelter',font=f(15),fill=CREAM);new.alpha_composite((Image.open(REPO/'assets/ui/alw/icons/raster/feuerzeug-64.png').convert('RGBA') if (REPO/'assets/ui/alw/icons/raster/feuerzeug-64.png').is_file() else icon_tool).resize((43,43),Image.Resampling.LANCZOS),(30,644));new.alpha_composite((Image.open(REPO/'assets/ui/alw/icons/raster/ice-snow-64.png').convert('RGBA') if (REPO/'assets/ui/alw/icons/raster/ice-snow-64.png').is_file() else icon_ice).resize((35,35),Image.Resampling.LANCZOS),(1038,655));d.text((87,636),'Tool',font=f(12),fill=MUTED);d.text((87,650),'Lighter',font=f(18),fill=CREAM);d.text((87,673),'Ground - 24 %',font=f(12),fill=MUTED);new.alpha_composite(Image.open(HERE/'track.png').resize((166,7)).crop((0,0,40,7)).convert('RGBA'),(87,688));d.text((1084,640),'Ground beneath you',font=f(12),fill=MUTED);d.text((1084,653),'Melting snow',font=f(18),fill=CREAM);d.text((1084,678),'24% thawed',font=f(13,False),fill=MUTED)
    for name,img in [('before',old),('after',new)]:
        banner=Image.new('RGB',(1280,40),rgba(EDGE)[:3]);ImageDraw.Draw(banner).text((22,10),f'E348 / {name.upper()} / static layout composition, not native runtime',font=f(16),fill=CREAM)
        proof=Image.new('RGB',(1280,760));proof.paste(banner);proof.paste(img.convert('RGB'),(0,40));proof.save(HERE/f'proof-{name}.jpg',quality=91,optimize=True)

if __name__=='__main__':
    masters();make_proof()
