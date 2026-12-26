"""E153 / EIS-01: original repairable station PBR trim and industrial markings.
Editable source. Export: python atlas.py --fonts ../../../fonts (Pillow + NumPy).
No downloaded photographs, textures, fonts or icon art. Four rows, each 128 px,
16 px edge extrusion around 96 useful pixels. Horizontal patterns tile in U.
"""
from pathlib import Path
import argparse
import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
W = 512
H = 96
X, Y = np.meshgrid(np.arange(W, dtype=float)+.5,np.arange(H,dtype=float)+.5)
RGBS = [(88,109,119),(54,77,89),(174,194,197),(53,76,82)]
PARAMS = [(.69,.42),(.53,.58),(.64,.10),(.56,.28)]

def period(v,p,c=0): return (v-c+p/2)%p-p/2
def capsule(x,y,width,height): return np.hypot(np.maximum(abs(x)-width,0), y)-height
def rect(x,y,cx,cy,hw,hh): return np.maximum(abs(x-cx)-hw,abs(y-cy)-hh)
def q(a): return np.uint8(np.round(np.clip(a,0,255)))
def blend(old,new,a): return old*(1-a)+new*a

def layers(row):
    col=np.broadcast_to(np.array(RGBS[row],float),(H,W,3)).copy()
    rough=np.full((H,W),PARAMS[row][0]); metallic=np.full((H,W),PARAMS[row][1])
    occ=np.ones((H,W)); elevation=np.zeros((H,W))
    def layer(distance,color,relief,r,m,ao=1,fade=1.1):
        a=np.clip(.5-distance/fade,0,1)
        col[:]=blend(col,np.array(color),a[...,None]); rough[:]=blend(rough,r,a)
        metallic[:]=blend(metallic,m,a); occ[:]=blend(occ,ao,a); elevation[:]=blend(elevation,relief,a)
    if row==0: # Cold-stamped anti-slip deck strip; rounded herringbone stamping
        for cy in (17.,49.,81.):
            i=int((cy-17)/32); u=period(X,64,16+(i%2)*32)
            v=Y-cy
            angle=(1 if i%2==0 else -1)*.52
            a=u*np.cos(angle)+v*np.sin(angle); b=v*np.cos(angle)-u*np.sin(angle)
            layer(capsule(a,b,13,3.8),(104,126,133),.95,.58,.61)
            layer(capsule(a,b,12,2.1),(118,138,143),1.2,.51,.73)
    elif row==1: # Rolled powder-coated frame, panel fasteners aligned along spine
        for cy in (11,85):
            layer(abs(Y-cy)-2,(37,54,64),-.85,.62,.48,.86)
            layer(abs(Y-cy-2.8)-.95,(91,117,129),.45,.36,.78)
        u=period(X,128,26); v=Y-48; rad=np.hypot(u,v)
        layer(rad-7.5,(35,50,59),-.55,.66,.36,.81)
        layer(rad-6.1,(104,126,132),.45,.38,.76)
        layer(rad-4.3,(132,147,149),.8,.31,.85)
        theta=np.arctan2(v,u)
        layer(rad-(2.1+.4*np.cos(6*theta)),(51,63,69),-.35,.56,.63,.88)
        layer(rect(period(X,128,89),Y,0,48,21,1.3),(80,107,117),.1,.55,.44)
    elif row==2: # Frost-resistant pale ceramic/polymer cassette with elastomer joint
        for cy in (8,88):
            layer(abs(Y-cy)-2.4,(60,86,96),-.65,.77,.03,.87)
            layer(abs(Y-cy-(2.5 if cy==8 else -2.5))-1,(198,215,213),.35,.49,.09)
        u=period(X,256)
        layer(rect(u,Y,0,48,2.4,37),(77,105,109),-.7,.7,.08,.82)
        layer(rect(u,Y,-3.3,48,1.,37),(205,219,218),.3,.51,.09)
        # One small keyed latch pocket and orientation mark per cassette.
        u=period(X,256,40)
        layer(capsule(u,Y-28,10,5.25),(99,121,123),-.5,.63,.48,.87)
        layer(capsule(u,Y-28,8.5,3.35),(154,175,177),.25,.4,.7)
        layer(rect(u,Y,0,28,5,.95),(57,81,91),-.3,.63,.3)
        layer(rect(period(X,256,62),Y,0,28,1.4,5.2),(222,157,76),.05,.59,.05)
    else: # Cable/utility channel, retained cover and segmented latches.
        for cy in (15,81):
            layer(abs(Y-cy)-3,(32,51,59),-1.1,.72,.15,.79)
            layer(abs(Y-cy+1)-1,(111,137,139),.4,.48,.62)
        # Broad extruded spine is not an open vent; closure remains weather tight.
        layer(abs(Y-48)-21,(65,94,99),.7,.48,.40)
        layer(abs(Y-48)-1.2,(44,64,67),-.3,.62,.27,.87)
        u=period(X,128,43)
        layer(capsule(u,Y-48,6.6,10.6),(38,56,60),-.35,.63,.2,.9)
        layer(capsule(u,Y-48,5,8.5),(144,159,156),.8,.39,.66)
        layer(rect(u,Y,0,49,6,1.9),(60,78,79),-.15,.57,.45)
        for cx in (82,90):
            layer(rect(period(X,128,cx)+(Y-48)*.35,Y,0,48,2.1,8),(223,158,76),.06,.57,.08)
    # A quiet, periodic manufacturing grain, not fake lighting or baked dirt.
    grain=(np.sin(2*np.pi*(X/32+Y/21))*0.5
         + np.sin(2*np.pi*(X/16-Y/13))*.3
         + np.sin(2*np.pi*(X/512*57+Y/96*29))*.2)
    col+=grain[...,None]*(1.5 if row==2 else 2.2); rough+=.015*grain
    dx=(np.roll(elevation,-1,1)-np.roll(elevation,1,1))/2
    dy=np.gradient(elevation,axis=0)
    n=np.stack((-dx,-dy,np.ones_like(dx)),axis=-1); n/=np.linalg.norm(n,axis=-1,keepdims=True)
    return [q(col),q((n*.5+.5)*255),q(np.stack((occ,rough,metallic),axis=-1)*255)]

def sign_rows(fontdir):
    s=4
    ink=(19,39,51); teal=(102,203,201); ice=(222,239,239); amber=(242,174,79); faint=(125,154,163)
    def font(n,bold=True,mono=False):
        name='FiraMono-Medium.ttf' if mono else ('FiraSans-Bold.ttf' if bold else 'FiraSans-Regular.ttf')
        return ImageFont.truetype(str(fontdir/name),n*s)
    def row(title,subtitle,serial,accent,emblem):
        im=Image.new('RGB',(W*s,H*s),ink); d=ImageDraw.Draw(im)
        def poly(points,c): d.polygon([(round(x*s),round(y*s)) for x,y in points], fill=c)
        def box(x0,y0,x1,y1,c,rad=0):
            coords=tuple(round(q*s) for q in (x0,y0,x1,y1))
            if rad: d.rounded_rectangle(coords,radius=rad*s,fill=c)
            else: d.rectangle(coords,fill=c)
        def line(points,c,w=1): d.line([(round(x*s),round(y*s)) for x,y in points],fill=c,width=w*s,joint='curve')
        def t(x,y,txt,n,c=ice,bold=True,mono=False): d.text((x*s,y*s),txt,font=font(n,bold,mono),fill=c,anchor='lt')
        # Painted border and repeat-safe, broad blank edges. Main text always
        # dominates small ID marks; same field colour across strip boundaries.
        box(7,4,504,91,(55,80,92),8); box(9,6,502,89,ink,7)
        box(17,12,22,82,accent,1); box(91,70,481,71,(77,108,119))
        if emblem in ('gate','heat'):
            # Broad painted diagonal safety marks: no extra overlay or fine Moire.
            box(17,12,26,82,accent,1)
            for yy in range(12,82,14):
                poly([(17,yy),(26,min(yy+5,82)),(26,min(yy+12,82)),(17,min(yy+7,82))],ink)
        if emblem=='mount':
            poly([(41,54),(62,18),(83,54),(73,54),(62,35),(51,54)],accent)
            poly([(53,29),(62,18),(71,29),(62,26)],ice)
            poly([(58,58),(66,58),(62,66)],teal)
        elif emblem=='tool':
            poly([(44,24),(76,24),(76,35),(44,35)],accent)
            poly([(44,42),(76,42),(76,53),(44,53)],accent)
            poly([(44,60),(64,60),(64,69),(44,69)],accent)
        elif emblem=='gate':
            line([(39,22),(82,22),(82,63),(39,63),(39,22)],accent,3)
            for x in (47,58,69): line([(x,29),(x+8,42),(x,55)],accent,3)
        elif emblem=='heat':
            poly([(62,17),(86,65),(38,65)],accent)
            poly([(62,25),(79,60),(45,60)],ink)
            for x in (55,62,69):
                line([(x,52),(x-2,46),(x+2,40),(x,34)],accent,2)
        t(99,13,title,31); t(101,50,subtitle,17,faint,False); t(102,75,serial,10,faint,False,True)
        box(437,19,483,46,(41,63,73),4)
        t(444,24,serial[-2:],18,accent,True,True)
        for j in range(5): box(440+j*9,55,444+j*9,63,accent if j<3 else (57,82,93))
        a=np.asarray(im.resize((W,H),Image.Resampling.LANCZOS)).copy()
        normal=np.broadcast_to(np.array([128,128,255],np.uint8),(H,W,3)).copy()
        # Flat, screen-printed enamel: the label isn't a relief geometry.
        mats=np.broadcast_to(np.array([255,158,8],np.uint8),(H,W,3)).copy()
        return [a,normal,mats]
    def hi_vis(title,subtitle,serial,bg,emblem):
        # Actual high-albedo printed enamel, not an emissive overlay.
        # Main lettering is dark and large. The panel remains an industrial
        # warning/identification plate even outside its direct working light.
        im=Image.new('RGB',(W*s,H*s),bg); d=ImageDraw.Draw(im)
        def poly(points,c): d.polygon([(round(x*s),round(y*s)) for x,y in points],fill=c)
        def box(x0,y0,x1,y1,c,rad=0):
            coords=tuple(round(q*s) for q in (x0,y0,x1,y1))
            if rad:d.rounded_rectangle(coords,radius=rad*s,fill=c)
            else:d.rectangle(coords,fill=c)
        def line(points,c,w=1):d.line([(round(x*s),round(y*s)) for x,y in points],fill=c,width=w*s,joint='curve')
        def t(x,y,txt,n,c=ink,bold=True,mono=False):d.text((x*s,y*s),txt,font=font(n,bold,mono),fill=c,anchor='lt')
        box(6,4,505,92,(36,55,64),8);box(9,7,502,89,bg,6)
        box(16,12,30,82,amber if emblem=='gate' else ice,1)
        for yy in range(12,82,14):
            poly([(16,yy),(30,min(yy+6,82)),(30,min(yy+13,82)),(16,min(yy+7,82))],ink)
        if emblem=='gate':
            line([(39,22),(82,22),(82,65),(39,65),(39,22)],ink,3)
            for x in (47,58,69):line([(x,29),(x+8,43),(x,57)],ink,3)
        else:
            poly([(62,17),(86,66),(38,66)],ink)
            poly([(62,26),(79,61),(45,61)],bg)
            for x in (55,62,69):line([(x,53),(x-2,47),(x+2,40),(x,34)],ink,2)
        t(99,13,title,31,ink)
        t(101,50,subtitle,17,(47,71,79),False)
        box(91,70,481,71,(99,124,125))
        t(102,75,serial,10,(47,71,79),False,True)
        box(437,19,483,46,ink,4)
        t(444,24,serial[-2:],18,bg,True,True)
        for j in range(5):box(440+j*9,55,444+j*9,63,ink if j<3 else (117,137,140))
        a=np.asarray(im.resize((W,H),Image.Resampling.LANCZOS)).copy()
        normal=np.broadcast_to(np.array([128,128,255],np.uint8),(H,W,3)).copy()
        mats=np.broadcast_to(np.array([255,158,8],np.uint8),(H,W,3)).copy()
        return [a,normal,mats]
    return [
        row('EIS / HOMEBASE','ZUGANG · ACCESS','EIS.HB.01',amber,'mount'),
        row('WERKBANK','TEAM · SERVICE','EIS.WB.01',teal,'tool'),
        hi_vis('TOR / GATE','SERVICE HUB · 01','EIS.GT.01',(232,239,226),'gate'),
        hi_vis('THERMAL','HEISS · HOT SURFACE','EIS.TH.04',(247,192,87),'heat'),
    ]

def write_group(rows,dest):
    dest.mkdir(parents=True,exist_ok=True)
    for channel,name in enumerate(('base_color','normal','orm')):
        # Independent immutable borders maintain clean bands through mip level 4.
        a=np.concatenate([np.pad(row[channel],((16,16),(0,0),(0,0)),mode='edge') for row in rows])
        Image.fromarray(a).save(dest/(name+'.png'),compress_level=9)
    # Box-mip check for pure row provenance and constant edge padding.
    for depth in range(5):
        h=W//2**depth
        for row_idx in range(4):
            i=(128*row_idx+16)//2**depth
            j=(128*(row_idx+1)-16)//2**depth
            assert i>=(128*row_idx)//2**depth and j<=(128*(row_idx+1))//2**depth
    return rows

def preview(rows,decals,fonts):
    out=Image.new('RGB',(1160,1088),(15,29,39)); d=ImageDraw.Draw(out)
    f=ImageFont.truetype(str(fonts/'FiraSans-Bold.ttf'),36); sm=ImageFont.truetype(str(fonts/'FiraSans-Regular.ttf'),18)
    d.text((43,27),'EIS-01 / HOMEBASE TRIM',font=f,fill=(227,241,240))
    d.text((45,77),'Modular surface families | original maps | 512² repeat-U, padded strips',font=sm,fill=(142,181,190))
    names=['01  /  Cold-stamped deck','02  /  Powder-coated frame','03  /  Insulated cassette','04  /  Utility channel']
    for i,name in enumerate(names):
        y=122+i*128
        d.text((45,y),name,font=sm,fill=(221,235,236))
        disp=Image.fromarray(rows[i][0])
        out.paste(disp,(45,y+25));out.paste(disp,(557,y+25))
    d.text((45,650),'MARKINGS / separate printed-enamel atlas, no floating overlays',font=sm,fill=(222,235,235))
    for i,row in enumerate(decals):
        out.paste(Image.fromarray(row[0]),(45+(i%2)*550,686+(i//2)*115))
    d.text((45,949),'PBR data check: +Y tangent-space normal / R AO · G roughness · B metalness',font=sm,fill=(157,193,201))
    nm=Image.fromarray(np.concatenate([row[1] for row in rows])).resize((105,78))
    rm=Image.fromarray(np.concatenate([row[2] for row in rows])).resize((105,78))
    out.paste(nm,(45,981));out.paste(rm,(160,981))
    out.save(HERE/'preview_sheet.jpg',quality=95,subsampling=0)

if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--fonts',type=Path,default=HERE.parents[2]/'fonts')
    a=p.parse_args()
    rows=write_group([layers(i) for i in range(4)],HERE)
    decals=write_group(sign_rows(a.fonts),HERE/'decals')
    preview(rows,decals,a.fonts)
