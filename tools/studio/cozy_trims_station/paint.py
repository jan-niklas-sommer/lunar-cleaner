"""Expeditionsstation / E153-compatible authored trim strips. No external imagery.
Run from any directory: python tools/studio/cozy_trims_station/paint.py
Albedo and material height are deliberately independent: ink and stamps are not bevels.
"""
from pathlib import Path
import math
import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[3]
DEST = ROOT/'assets/studio/cozy/trims/station'
FONTS = ROOT/'assets/fonts'
DOC = ROOT/'docs/studio/cozy/trims-station'
W, H = 512, 96
y,x = np.mgrid[0:H,0:W] + .5
tau = math.tau
def wrap(t,p=512.,center=0.): return (t-center+p/2)%p-p/2
def rgb(s): return np.array(tuple(bytes.fromhex(s.lstrip('#'))),dtype=float)
def ramp(d): return np.clip(.5-d,0.,1.)
def pill(u,v,a,b): return np.hypot(np.maximum(abs(u)-a,0),v)-b
def box(u,v,w,h,r=0):
    q=np.stack((abs(u)-w+r,abs(v)-h+r))
    return np.sqrt(np.maximum(q,0).__pow__(2).sum(0))+np.minimum(np.max(q,axis=0),0)-r
def nudge(n,phase=0): return .63*np.sin(tau*x/128+phase)+.29*np.sin(tau*x/64+phase)+.19*np.sin(tau*x/32+n)
def q(a):return np.clip(a+.5,0,255).astype('uint8')
def metal_strip(band):
    # Shared sample-space period 512; band-local height. Physical trim, not a tiled postcard.
    bases=['629790','3F7979','EBDDB6','45817B']
    color=np.zeros((H,W,3))+rgb(bases[band])
    h=np.zeros((H,W)); ao=np.ones((H,W))
    rough=np.full((H,W),[.71,.56,.63,.61][band]); met=np.full((H,W),.04)
    def fill(d,c,hgt=None,r=None,m=None,a=None):
        al=ramp(d)
        color[:]=color*(1-al[...,None])+rgb(c)*al[...,None]
        for buff,value in ((h,hgt),(rough,r),(met,m),(ao,a)):
            if value is not None: buff[:]=buff*(1-al)+value*al
    if band==0: # rounded chevron grip; old cast tooling left ink in the recessed border.
        for j,cy in enumerate((16,48,80)):
            u=wrap(x,64,16+32*(j%2)); v=y-cy
            angle=(-.47 if j!=1 else .47)
            xp=u*np.cos(angle)+v*np.sin(angle); yp=v*np.cos(angle)-u*np.sin(angle)
            fill(pill(xp,yp,12.3,4.7),'446F6E',-.24,.77,.08,.91)
            fill(pill(xp+.3,yp+.38,12.1,3.8),'80AAA1',.53,.61,.09,.96)
            fill(pill(xp+.4,yp+.66,11.4,2.1),'92B3A4',.86,.55,.13,.98)
        # Recessed die line, only near one cassette edge.
        fill(abs(y-4.1-.20*nudge(1))-.65,'527D7A',-.12,.70,.05,.97)
    if band==1: # petrol stoved enamel / reveal at rolled hems / actual metal screw heads.
        for cy in (8,87):
            fill(abs(y-cy-nudge(2)*.24)-1.9,'284D52',-.50,.76,.14,.88)
            fill(abs(y-cy+(1 if cy==8 else -1)*2.1-nudge(2)*.20)-.8,'8BB1A4',.32,.56,.14,.99)
        for cx in (27,155,283,411):
            u,v=wrap(x,512,cx), y-50
            rr=np.hypot(u,v)
            fill(rr-7.5,'274A4F',-.55,.74,.24,.81)
            fill(rr-5.8,'B1BBA7',.47,.38,.72,.98)
            fill(rr-4.0,'C4CBB7',.64,.35,.74,.98)
            fill(box(u*.88+v*.47,-u*.47+v*.88,3.0,.95,.6),'486468',-.34,.54,.56,.9)
        # Small alignment brackets with hand-printed ends, not fully extruded decoration.
        u=wrap(x,256,89)
        fill(np.maximum(abs(u)-7,abs(y-49.)-1),'85A79A')
        fill(np.maximum(abs(u+7)-1,abs(y-47)-2.5),'85A79A')
    if band==2: # warm glazed cassette. Field technician's pinstriped twin mountain mark.
        for cy in (6.2,89.3):
            fill(abs(y-cy-nudge(3)*.33)-2.25,'4A7373',-.62,.78,.015,.85)
            fill(abs(y-cy+(3 if cy==6.2 else -3)-nudge(3)*.32)-1.,'9EB5A3',-.09,.66,.025,.97)
        u=wrap(x,256,3)
        fill(box(u,y-48,2.1,36,1.3),'557E76',-.49,.75,.03,.87)
        fill(box(u+3.1,y-48,.95,35,.6),'F3E9CB',.25,.56,.06,.98)
        u,v=wrap(x,256,34), y-29
        fill(pill(u,v,8.2,5.1),'598079',-.47,.74,.09,.84)
        fill(pill(u,v,7.6,3.3),'A3BAA2',.21,.43,.55,.96)
        fill(pill(u,v,4.7,.8),'557478',-.15,.67,.24,.90)
        fill(box(wrap(x,256,55),y-29,2.2,5.1,1.),'DF9965')
        # Field-survey maker's emblem on lower corner. One compact, ink-only per panel.
        u=wrap(x,256,218); v=y-66
        for cx,hh,ww in [(-6,8,7.7),(1,11,10.5),(10,5.2,5.3)]:
            dx=abs(u-cx); chart=hh*dx/ww-hh
            fill(np.maximum(abs(v-chart)-.85,dx-ww),'8EA699')
        fill(box(u-2,v-2.8,16,.6,.4),'9DB1A0')
    if band==3: # enamel cable cover + saddle clasps + twin apricot inspection strokes.
        for cy in (12,84):
            fill(abs(y-cy-.25*nudge(0)) -2.35,'254B50',-.65,.80,.08,.84)
            fill(abs(y-cy+(2.2 if cy==12 else -2.2)-.18*nudge(0))-.75,'9DB6A3',.28,.48,.19,.99)
        fill(abs(y-48)-21.5,'315D5C',-.24,.67,.09,.91)
        fill(abs(y-48)-19.2,'86AAA0',.85,.54,.07,.99)
        fill(abs(y-45.5-.22*nudge(1))-1.0,'6A9287',.50,.65,.08,.95)
        u=wrap(x,128,40)
        fill(box(u,y-48,8.3,14,4),'31545A',.18,.66,.14,.89)
        fill(box(u,y-47.4,6.6,12.5,3.3),'D8B384',1.21,.50,.29,.97)
        fill(box(u,y-48,5,1.6,.6),'745F49',.01,.60,.44,.93)
        for cx in (76,87):
            u=wrap(x,128,cx)+(y-48)*.35
            fill(box(u,y-48,2.5,8,1),'D99A64')
    # Low-frequency gouache lap marks; non-directional and subtle. U is strictly periodic.
    rng=np.random.default_rng(4110+band)
    pigment=np.sin(tau*x/512+y*.052)*1.5+np.sin(tau*x/256-y*.12)*.7
    for _ in range(72):
        cx,cy=rng.uniform(0,W),rng.uniform(0,H)
        u=wrap(x,512,cx); half=rng.uniform(3,25); t=np.clip(u/half,-1,1)
        yy=cy + t*rng.uniform(-2,2)+(1-t*t)*rng.uniform(-1.5,1.5)
        radius=rng.uniform(.25,1.25)*np.maximum(0,(1-t*t))**.45
        pigment+=ramp(abs(y-yy)-radius)*np.clip(1-abs(u)/half,0,1)*rng.uniform(-6.,7.)
    color+=pigment[...,None]*np.array([1.0,.88,.66])
    rough+=np.clip(pigment,-5,5)*.002
    # Match the production E153 (+Y) normal convention including caps.
    dx=(np.roll(h,-1,1)-np.roll(h,1,1))/2;dy=np.gradient(h,axis=0)
    n=np.stack((-dx,-dy,np.ones_like(h)),axis=-1);n/=np.linalg.norm(n,axis=-1,keepdims=True)
    return [q(color),q((n*.5+.5)*255),q(np.stack((ao,rough,met),axis=-1)*255)]

def sign(i):
    # Four enamel signs: original emblem artwork at 3x, native project typefaces.
    s=3
    ink='#173D42'; petrol='#326761'; mint='#BBD9C6'; cream='#FFF1CF'; apr='#F5B272'
    bg=[cream,'#ADD0C3','#E8E2BF','#F5B272'][i]
    im=Image.new('RGB',(W*s,H*s),bg); d=ImageDraw.Draw(im)
    def P(p):return [(round(xx*s),round(yy*s)) for xx,yy in p]
    def line(p,c,w=1):d.line(P(p),fill=c,width=max(1,round(w*s)),joint='curve')
    def poly(p,c):d.polygon(P(p),fill=c)
    def ellipse(b,c):d.ellipse(tuple(round(t*s) for t in b), fill=c)
    def text(xx,yy,t,size,c,bold=False,mono=False):
        f=ImageFont.truetype(str(FONTS/('FiraMono-Medium.ttf' if mono else ('FiraSans-Bold.ttf' if bold else 'FiraSans-Regular.ttf'))),round(size*s))
        d.text((xx*s,yy*s),t,font=f,anchor='lt',fill=c)
    # Imperfect screen-printed enclosure and brass half-hidden corner fittings.
    outer=[(4,17),(5,10),(10,6),(72,5),(173,6),(264,4),(357,5),(434,5),(501,7),(506,11),(507,31),(507,74),(504,85),(500,89),(381,90),(247,89),(145,90),(52,89),(11,88),(6,84),(4,76),(4,17)]
    line(outer,ink,2.15)
    for cx,cy in [(15,16),(496,16),(15,79),(496,79)]:
        ellipse((cx-2.5,cy-2.5,cx+2.6,cy+2.4),'#957B5C')
        line([(cx-1.6,cy+.6),(cx+1.6,cy-.5)],'#E6CC9B',.9)
    # Sunlit expedition medallion. Different silhouette per station function.
    plate=[(29,57),(29,37),(34,21),(49,14),(65,16),(79,24),(85,40),(82,64),(70,75),(54,80),(40,75),(31,68)]
    poly(plate,ink); poly([(32+(a-29)*.88,19+(b-14)*.86) for a,b in plate],[mint,cream,'#BAD3BD','#F7D697'][i])
    if i==0:
        ellipse((50,25,66,41),apr)
        poly([(32,62),(46,42),(54,49),(64,33),(80,56),(77,63),(57,70),(41,68)],petrol)
        poly([(57,44),(64,33),(71,44),(65,41),(62,45),(60,42)],cream)
        line([(36,63),(50,61),(56,62),(63,60),(75,60)],cream,1.5)
        poly([(41,58),(51,48),(60,55),(59,64),(42,64)],ink)
        poly([(44,57),(51,51),(57,56),(56,63),(45,63)],'#D7A36F')
        poly([(49,63),(49,57),(53,56),(54,63)],ink)
    elif i==1:
        poly([(38,61),(53,44),(51,37),(54,30),(61,27),(67,27),(62,34),(64,39),(69,40),(76,34),(76,41),(72,47),(63,51),(48,68),(44,69),(39,66)],ink)
        line([(42,62),(56,47)],petrol,2.2);ellipse((42.2,61.2,46.6,65.6),cream)
        line([(38,39),(43,38),(46,34),(45,39),(49,42),(44,41),(40,45),(41,41),(38,39)],'#CA9159',1.6)
    elif i==2:
        poly([(37,63),(37,37),(44,31),(68,30),(73,35),(73,61),(67,63),(67,39),(44,40),(44,63)],ink)
        line([(42,66),(74,64)],petrol,2.3)
        poly([(46,48),(59,48),(59,42),(69,52),(59,62),(59,56),(46,56)],'#C17C49')
    else:
        poly([(35,65),(56,25),(79,63),(77,66)],ink);poly([(40,61),(56,32),(73,61)],'#F6BF77')
        for u in (-8,0,8):
            line([(54+u,56),(53+u,53),(56+u,48),(55+u,45)],ink,2.7)
    line([(94,23),(95,56),(94,76)],'#7D9D91',1.2)
    title=['HOMEBASE','WERKBANK','SERVICETOR','THERMAL'][i]
    sub=['Empfang & Rückkehr','Instandhaltung','Durchgang freihalten','Heiße Oberfläche'][i]
    code=['EIS.HB.01','EIS.WB.01','EIS.GT.01','EIS.TH.04'][i]
    text(105,16,title,35,ink,True);text(106,59,sub,15,petrol,True)
    # A small tailor's tag layout; actual E153 serials preserved verbatim.
    poly([(381,18),(478,17),(482,21),(480,48),(476,49),(381,50),(377,46),(377,23)],ink)
    text(386,26,code,12.6,cream,False,True)
    if i!=3:
        line([(378,69),(387,63),(394,66),(404,55),(414,65),(421,58),(434,68),(442,65),(447,67),(455,63),(465,69),(479,68)],petrol,1.6)
        line([(382,73),(421,72),(455,73),(475,72)],petrol,1)
    else:
        for xx in range(383,475,14):poly([(xx,64),(xx+4,58),(xx+10,58),(xx+6,64)],ink)
    al=np.asarray(im.resize((W,H),Image.Resampling.LANCZOS)).astype(float)
    # Subtly varied deposited enamel, not paper noise or fake lighting.
    al+=((np.sin(x*.038+y*.085)+np.cos(x*.023-y*.064))*.60)[...,None]
    normal=np.zeros((H,W,3),np.uint8)+np.array([128,128,255],np.uint8)
    orm=np.empty_like(normal);orm[:]=[255,164,9]
    return [q(al),normal,orm]

def save_rows(rows,dest):
    dest.mkdir(parents=True,exist_ok=True)
    for k,name in enumerate(('base_color','normal','orm')):
        baked=np.concatenate([np.pad(r[k],((16,16),(0,0),(0,0)),mode='edge') for r in rows])
        Image.fromarray(baked).save(dest/(name+'.png'),compress_level=9)
def build():
    save_rows([metal_strip(j) for j in range(4)],DEST)
    save_rows([sign(j) for j in range(4)],DEST/'decals')
if __name__=='__main__':build()
