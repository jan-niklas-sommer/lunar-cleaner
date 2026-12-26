"""E151 original Space-Tech art. Editable, reproducible PNG export.
No external textures. Decorative, non-functional fantasy-game housing finish.
Four bands, 128 rows (16+96+16), periodic U. 512² maps.
"""
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import argparse
ROOT=Path(__file__).resolve().parent
W=512; H=96
X,Y=np.meshgrid(np.arange(W)+.5,np.arange(H)+.5)
def rep(x,p,c=0): return (x-c+p/2)%p-p/2
def rounded(x,y,hx,hy,r):
    a=abs(x)-hx+r; b=abs(y)-hy+r
    return np.hypot(np.maximum(a,0),np.maximum(b,0))+np.minimum(np.maximum(a,b),0)-r
def rect(x,y,hx,hy): return np.maximum(abs(x)-hx,abs(y)-hy)
def cap(x,y,half,r): return np.hypot(np.maximum(abs(x)-half,0),y)-r
def q(x): return np.uint8(np.round(np.clip(x,0,255)))
def make(row):
    col=np.broadcast_to(np.array([(52,77,91),(40,62,76),(186,199,202),(70,86,109)][row],dtype=float),(H,W,3)).copy()
    rough=np.full((H,W),[.48,.46,.61,.41][row]);metal=np.full((H,W),[.55,.59,.05,.67][row]);occ=np.ones((H,W));height=np.zeros((H,W));emit=np.zeros((H,W))
    def mark(d,rgb,z,r,m,a=1,e=0,soft=1.1):
        alpha=np.clip(.5-d/soft,0,1)
        col[:]=(1-alpha[...,None])*col+alpha[...,None]*np.array(rgb)
        for dest,v in ((rough,r),(metal,m),(occ,a),(height,z),(emit,e)): dest[:]=dest*(1-alpha)+v*alpha
    if row==0: # Coated inspection plate / outer housing
        for yy in (12,84):
            mark(abs(Y-yy)-1.75,(29,46,57),-.8,.58,.54,.79)
            mark(abs(Y-yy+2.35)-.85,(112,137,145),.45,.31,.73)
        u=rep(X,128,20);v=Y-48;rad=np.hypot(u,v)
        mark(rad-6.7,(26,46,53),-.7,.58,.56,.81)
        mark(rad-5.0,(129,145,149),.65,.32,.82)
        mark(rad-(1.9+.38*np.cos(6*np.arctan2(v,u))),(53,74,79),-.43,.55,.72,.90)
        u=rep(X,128,83)
        mark(rounded(u,Y-48,27,17,5),(65,92,104),-.28,.57,.45,.91)
        mark(rounded(u,Y-48,24.5,14.5,4),(77,103,112),.18,.52,.36)
        for c in (-14,-2,10):
            mark(rect(u-c+(Y-48)*.35,Y-48,1.5,9.5),(124,159,165),.22,.55,.36)
        mark(rect(rep(X,128,103),Y-48,2.0,9.5),(223,159,76),.22,.61,.08)
    elif row==1: # Recessed, weather-sealed light strip with gasket lip
        mark(abs(Y-48)-21,(24,37,44),-1.6,.68,.21,.72)
        mark(abs(Y-48)-18,(111,141,148),.55,.32,.78)
        mark(abs(Y-48)-14,(36,54,60),-1.7,.76,.08,.75)
        u=rep(X,128,60)
        mark(rounded(u,Y-48,54,10,5),(57,96,110),-1.22,.43,.01,.88)
        mark(rounded(u,Y-48,52,7.2,4),(77,143,154),-1.14,.36,.0,.94,e=.76)
        mark(rounded(u,Y-48,50,3.8,2.8),(122,184,190),-1.08,.27,.0,.96,e=1)
        for yy in (21,75):
            mark(rounded(rep(X,128,60),Y-yy,47,1.3,1),(102,128,135),.18,.42,.6)
    elif row==2: # Ivory ribbed insulating casing
        mark(abs(Y-48)-38,(148,172,175),-.2,.56,.08)
        for yy in (18,37,59,78):
            mark(abs(Y-yy)-5,(92,118,123),-.68,.71,.08,.85)
            mark(abs(Y-yy+1.4)-3.4,(211,221,222),1.2,.53,.03)
        for yy in (7,89):
            mark(abs(Y-yy)-3,(92,120,125),.0,.62,.18)
        # Sparse aligned alignment-key; no false seam across physical ribs.
        u=rep(X,256,28)
        mark(rect(u,Y-48,3.25,8),(224,159,77),.08,.6,.05)
        mark(rect(u-11,Y-48,1.4,8),(123,146,153),.08,.56,.12)
    else: # Optical marker-ring trim, isolated translucent inserts and guard lips
        for yy in (12,84):
            mark(abs(Y-yy)-3,(38,51,73),-.8,.52,.65,.79)
            mark(abs(Y-yy+2)-1.5,(139,157,173),.5,.29,.80)
        mark(abs(Y-48)-25,(40,50,64),-.7,.61,.42,.86)
        u=rep(X,64,32);v=Y-48
        mark(rounded(u,v,27,18,4),(124,143,164),.45,.35,.72)
        mark(rounded(u,v,23,14.2,4),(32,44,60),-1.0,.52,.34,.82)
        mark(rounded(u,v,20,11.4,3.2),(87,75,132),-0.8,.4,.06,.91,e=.5)
        mark(rounded(u,v,17.9,6.6,2.6),(130,107,185),-.75,.31,.02,.97,e=.88)
        mark(rounded(u,v,16.0,2.2,1.4),(177,160,222),-.7,.25,.0,.98,e=1)
    grain=.52*np.sin(2*np.pi*(X/32+Y/14))+.3*np.sin(2*np.pi*(X/64-Y/31))+.18*np.sin(2*np.pi*(X/512*39+Y/96*27))
    col+=grain[...,None]*(1.6 if row==2 else 1.8);rough+=.014*grain
    dx=(np.roll(height,-1,1)-np.roll(height,1,1))/2;dy=np.gradient(height,axis=0)
    n=np.stack((-dx,-dy,np.ones_like(dx)),axis=-1);n/=np.linalg.norm(n,axis=-1,keepdims=True)
    # Emission RGB encoded sRGB so mask energy (.0–1) remains linear in PBR.
    emiss=np.where(emit<=.0031308,12.92*emit,1.055*np.maximum(emit,1e-8)**(1/2.4)-.055)
    return [q(col),q((n*.5+.5)*255),q(np.stack((occ,rough,metal),axis=-1)*255),q(np.broadcast_to(emiss[...,None],(H,W,3))*255)]
def main(fonts):
    rows=[make(i) for i in range(4)]
    for j,key in enumerate(('base_color','normal','orm','emissive')):
        a=np.concatenate([np.pad(row[j],((16,16),(0,0),(0,0)),mode='edge') for row in rows]);Image.fromarray(a).save(ROOT/(key+'.png'),compress_level=9)
    f=ImageFont.truetype(str(fonts/'FiraSans-Bold.ttf'),36);sm=ImageFont.truetype(str(fonts/'FiraSans-Regular.ttf'),18)
    im=Image.new('RGB',(1160,780),(15,29,39));d=ImageDraw.Draw(im)
    d.text((43,25),'EIS-01 / SPACE-TECH',font=f,fill=(227,241,240))
    d.text((45,77),'Original decorative equipment finish · 4 bands · shared RGB/normal/ORM/emission',font=sm,fill=(142,181,190))
    names=['01  /  Inspection plate','02  /  Sealed optical strip','03  /  Insulating ceramic','04  /  Decorative light ring']
    for i,name in enumerate(names):
        y=119+i*151; d.text((45,y),name,font=sm,fill=(221,235,236))
        im.paste(Image.fromarray(rows[i][0]),(45,y+25));im.paste(Image.fromarray(rows[i][3]),(602,y+25))
        d.text((45,y+125),'BASE COLOR',font=sm,fill=(129,163,173));d.text((602,y+125),'EMISSION MASK',font=sm,fill=(129,163,173))
    im.save(ROOT/'preview_sheet.jpg',quality=95,subsampling=0)
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--fonts',type=Path,default=ROOT.parents[2]/'fonts')
    main(p.parse_args().fonts)
