"""Feldwerk / Winterwerkstatt. Editable pigment and relief plates for the original
E150/E151 UV charts. All drawing coordinates are in the 512 x 96 safe register.
Run with system Python, Pillow + NumPy. No third-party art or generative model.
"""
from pathlib import Path
import math
import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / 'assets/studio/cozy/trims'
DOC = ROOT / 'docs/studio/cozy/trims-tech'
X,Y=np.meshgrid(np.arange(512)+.5,np.arange(96)+.5)
TAU=math.tau
# Each paint: hex pigment, perceptual roughness, metallic, baked occlusion.
P={
 'teal':('548E91',.61,.045,1),'patina':('80AAA7',.66,.025,1),
 'petrol':('315A62',.62,.08,.99),'ink':('243F45',.7,.06,.94),
 'darksteel':('4D6470',.55,.65,.95),'pewter':('91A3A1',.43,.78,.99),
 'nickel':('B7C4B9',.40,.80,1),'copper':('BA8462',.46,.63,.97),
 'brass':('DBAA69',.48,.65,.99),'sun':('F0B16F',.59,.04,1),
 'rust':('A15B42',.68,.04,.99),'paper':('F1DCB0',.66,.025,1),
 'porcelain':('E2D6AF',.59,.015,1),'ochre':('C49C67',.69,.035,.97),
 'rubber':('2A4148',.8,.00,.79),'glass':('5DA7AA',.33,.00,.98),
 'glow':('B6D8C0',.26,.00,.99),'amberglass':('CA8D66',.35,.00,.98)
}
def rgb(name):return np.array([int(P[name][0][a:a+2],16) for a in (0,2,4)], dtype=float)
def wrap(u,period,mid=0): return (u-mid+.5*period)%period-.5*period
def mask(d,feather=1):return np.clip(.5-d/feather,0,1)
def cap(u,v,length,r):return np.hypot(np.maximum(abs(u)-length,0),v)-r
def box(u,v,w,h,r=0):
    a=abs(u)-w+r;b=abs(v)-h+r
    return np.hypot(np.maximum(a,0),np.maximum(b,0))+np.minimum(np.maximum(a,b),0)-r
def dist_line(u,v,a,b):
    x,y=u-a[0],v-a[1];dx,dy=b[0]-a[0],b[1]-a[1]
    t=np.clip((x*dx+y*dy)/(dx*dx+dy*dy),0,1)
    return np.hypot(x-dx*t,y-dy*t)
def path(u,v,pts,r=1):
    return np.minimum.reduce([dist_line(u,v,a,b) for a,b in zip(pts,pts[1:])])-r
def f8(a):return np.rint(np.clip(a,0,255)).astype(np.uint8)
class Plate:
    def __init__(self,k):
        self.rgb=np.broadcast_to(rgb(k),(*X.shape,3)).copy()
        self.ao=np.full(X.shape,P[k][3],float)
        self.r=np.full(X.shape,P[k][1],float)
        self.m=np.full(X.shape,P[k][2],float)
        self.h=np.zeros_like(X);self.e=np.zeros_like(X)
    def lay(self,d,k,h=0,emit=0,op=1,feather=1):
        a=mask(d,feather)*op
        self.rgb+=(rgb(k)-self.rgb)*a[...,None]
        for dst,val in [(self.ao,P[k][3]),(self.r,P[k][1]),(self.m,P[k][2]),(self.h,h),(self.e,emit)]:
            dst+=(val-dst)*a
    def mark(self,d,k,op=1):
        a=mask(d)*op;self.rgb+=(rgb(k)-self.rgb)*a[...,None]
        self.r+=(P[k][1]-self.r)*a;self.m+=(P[k][2]-self.m)*a
    def edge(self,at,k,half,wig=.45,phase=0,height=.12):
        wave=wig*(np.sin(TAU*X/128+phase)+.36*np.sin(TAU*X/32+phase))
        self.lay(abs(Y-at-wave)-half,k,height)
    def finish(self,fam,idx):
        # Not film grain: a few broad hand-laid strokes, irregular brush loading
        # and a few fine bristle skips. Seamless across the longitudinal U wrap.
        period=256 if (fam,idx)==('common',3) else 512
        phase=X*TAU/period
        br=.8*np.sin(Y*.24+.9*np.sin(phase*2+idx))+.45*np.sin(Y*.72+np.sin(phase*5))
        br+=.33*np.sin(Y*1.1+.36*np.cos(phase*3+idx))
        wash=2.0*np.sin(phase*2+.23*Y/96+idx)+1.4*np.sin(Y*.08+np.sin(phase*3+idx))
        self.rgb+=br[...,None]*np.array([1.5,1.4,1.1])+wash[...,None]*np.array([1.1,.9,.6])
        self.r+=.008*br+.003*wash
        dx=(np.roll(self.h,-1,1)-np.roll(self.h,1,1))*.5
        dy=np.gradient(self.h,axis=0)
        # Match E150/E151's existing tangent-space convention.
        n=np.stack((-dx,-dy,np.ones_like(dx)),axis=-1);n/=np.linalg.norm(n,axis=-1,keepdims=True)
        maps={'base_color':f8(self.rgb),'normal':f8((.5+.5*n)*255),
              'orm':f8(np.stack((self.ao,self.r,self.m),-1)*255)}
        if fam=='tech':
            # Packed optical mask is part of the existing gameplay-state contract.
            # Only the paint changes. Emission uses the original 1.1px seal width.
            self.e.fill(0)
            spans={1: (128,60,[(52,7.2,4,.76),(50,3.8,2.8,1)]),
                   3: (64,32,[(20,11.4,3.2,.5),(17.9,6.6,2.6,.88),(16,2.2,1.4,1)])}
            if idx in spans:
                period,center,strokes=spans[idx]
                for w,h,r,energy in strokes:
                    a=mask(box(wrap(X,period,center),Y-48,w,h,r),1.1)
                    self.e=self.e*(1-a)+energy*a
            em=np.where(self.e<=.0031308,12.92*self.e,1.055*np.maximum(self.e,1e-8)**(1/2.4)-.055)
            maps['emissive']=f8(np.repeat(em[...,None],3,axis=-1)*255)
        return maps

def fells(p,u,v,size=1,light='paper'):
    """Hand-lettered survey station mark: three summits, ice shoulder, rising sun."""
    u=u/size;v=v/size
    p.mark(path(u,v,[(-15,7),(-8,-4),(-4,1),(1,-9),(6,-2),(8,-4),(15,7)],1),'ink')
    p.mark(path(u,v,[(-2,-4),(1,-8),(3,-5),(4,-5)],.8),light)
    p.mark(np.hypot(u+11,v+8)-2.5,'sun')
    p.mark(path(u,v,[(-13,10),(0,10.6),(14,10)],.65),'ink',.7)

def washed_lining(p,row):
    p.edge(9,'ink',.85,.5,row);p.edge(12,'paper',.66,.6,row)
    p.edge(85,'ink',1.25,.4,row,-.4)

def common(i):
    if i==0: # Enamel body: principal face is in first ~half, back return stays blank.
        p=Plate('paper')
        # Underpaint swoop derived from the fieldbook textile piping, not a shine.
        yline=63+4*np.sin(X*TAU/256+.35)+1.1*np.sin(X*TAU/64)
        p.mark(yline-Y,'patina',.96);p.mark(yline+11-Y,'teal')
        p.mark(abs(Y-yline+2)-.7,'ochre',.9)
        p.edge(84,'ink',2.4,.4,0,-.8);p.edge(88,'brass',1,.4)
        u=wrap(X,512,57)
        p.lay(cap(u,Y-24,8.4,8),'petrol',.2)
        p.lay(cap(u,Y-24,8.1,6.8),'porcelain',.32)
        fells(p,u,Y-24,.53,'paper')
        # Assembly ticks only on the broad face, not on the chart used by thin lips.
        for j in range(3):
            p.mark(np.maximum(abs(X-166-8*j+.36*(Y-45))-1.5,abs(Y-45)-(4+j)), 'rust' if j==2 else 'ochre')
        p.mark(np.maximum(abs(X-182)-15,abs(Y-57)-.7),'ochre')
        # Change only the face treatment on the return (no interrupted emblem).
        for a,b,yy in ((114,134,85),(151,157,86),(211,216,84),(369,381,87)):
            p.mark(path(X,Y,[(a,yy),(a+2,yy-.5),(b,yy-.9)],.65),'pewter',.78)
    elif i==1:
        p=Plate('petrol');p.edge(18,'ink',1.5,.4,1,-.8);p.edge(20.5,'patina',.95,.36)
        p.edge(76.5,'pewter',1.6,.38);p.edge(79,'ink',1,.4)
        u=wrap(X,64,26);v=Y-48;angle=np.arctan2(v,u);R=np.hypot(u,v)+np.where(X<254,0,165)
        for radius,k,z in [(10,'rubber',-1.0),(8.85,'brass',.3),(7.2,'ink',-.35),(6.25,'nickel',.8)]:
            p.lay(R-radius,k,z)
        p.lay(R-2.7-.64*np.cos(angle*6),'darksteel',-.5)
        for k in (0,1,2,3):
            # small witness dab offset from each screw, as on maintained workshop fittings
            q=wrap(X,512,26+64*k);p.mark(path(q,v,[(5.7,-8),(8,-10),(10,-10.7)],1),'sun')
    elif i==2:
        p=Plate('teal');u=wrap(X,128,65);v=Y-48
        fore=(X<256)
        for d,k,z in [(box(u,v,56,35,8),'ink',-.4),(box(u,v,54.4,33.4,6.8),'patina',.2),
                      (box(u,v,52.6,31.7,6),'petrol',.15)]:
            p.lay(np.where(fore,d,40),k,z)
        for j in range(-3,4):
            q=u-j*13+v*.20
            d=box(q,v,3.8,20.8-abs(j)*.9,2.4)
            p.lay(np.where(fore,d,40),'rubber',-1.4)
            p.lay(np.where(fore,box(q-2,v+.7,1.0,18-abs(j)*.9,.8),40),'pewter',.52)
        p.edge(88,'brass',1,.45);p.edge(91,'ink',.6,.35)
    else:
        p=Plate('darksteel')
        p.edge(11,'ink',1,.3);p.edge(13,'pewter',1.1,.24);p.edge(83,'nickel',1,.23)
        v=Y-(48+1.6*np.sin(TAU*X/128));p.lay(abs(v)-7,'copper',-.15,feather=3)
        p.lay(abs(v)-5.2,'pewter',.33)
        u=wrap(X+(v/4)**2*.9,8,2)
        p.lay(np.maximum(abs(v)-4.5,abs(u)-1.0),'nickel',.58,op=.74)
        p.h+=.45*np.maximum(0,1-(v/4.7)**2)*(.6+.25*np.cos(TAU*u/8))
    return p.finish('common',i)

def tech(i):
    if i==0:
        p=Plate('teal');washed_lining(p,0)
        u=wrap(X,128,20);v=Y-48;R=np.hypot(u,v)
        for a,k,h in [(6.9,'ink',-.65),(5.6,'brass',.2),(4.5,'nickel',.6)]:
            p.lay(R-a,k,h)
        p.lay(R-1.8-.45*np.cos(6*np.arctan2(v,u)),'darksteel',-.35)
        # Wide lettering-free data cartouche; simple summit silhouette survives a small chart.
        u=wrap(X,128,83);v=Y-48
        for hx,hy,k,z in [(28,18,'ink',-.3),(26,16.3,'ochre',.15),(24.8,15.2,'paper',.18)]:
            p.lay(box(u,v,hx,hy,6),k,z)
        fells(p,np.where((X<128)|((X>=256)&(X<384)),u+2,1000),v-1,.88)
        q=np.where(((X>=128)&(X<256))|(X>=384),u+2,1000)
        p.mark(path(q,v,[(-15,7),(-8,7.6),(-2,-7),(3,-7),(7,3),(10,3),(14,-2)],1.2),'petrol')
        p.mark(np.hypot(q+11,v+6)-2.4,'sun')
        p.mark(box(u-18,v,1.1,6,.6),'rust')
        for d in (-1.9,1.9):
            p.mark(box(wrap(X,128,43),v+d,3.4,.6,.4),'patina')
    elif i==1:
        p=Plate('petrol');v=Y-48;u=wrap(X,128,60)
        for h,k,z in [(22,'ink',-1.2),(19.8,'brass',.3),(16.3,'rubber',-1.1)]:
            p.lay(abs(v)-h,k,z)
        p.lay(box(u,v,54,10,5),'petrol',-.75)
        p.lay(box(u,v,52,7.2,4),'glass',-.82,.76)
        p.lay(box(u,v,50,3.8,2.8),'glow',-.8,1)
        for yy in (19.8,76):
            p.edge(yy,'patina',.8,.48)
        # Enamel strip ends carry a hand-painted indexing dot (outside lit glass).
        p.mark(np.hypot(wrap(X,128,122),Y-48)-2.1,'sun')
    elif i==2:
        p=Plate('porcelain')
        for yy in (18,37,59,78):
            q=Y-yy+.42*np.sin(X*TAU/128+yy)
            p.lay(abs(q)-5.0,'ochre',-.56);p.lay(abs(q+1)-3.4,'paper',.95)
        for yy in (6.0,89.0):p.edge(yy,'teal',2,.4)
        u=wrap(X,256,28)
        p.mark(box(u,Y-48,2.8,7.7,.8),'rust');p.mark(box(u-8,Y-48,1.3,5.5,.5),'sun')
    else:
        p=Plate('darksteel');u=wrap(X,64,32);v=Y-48
        p.edge(12,'brass',1.3,.32);p.edge(84,'pewter',1.2,.36)
        p.lay(abs(v)-24.5,'petrol',-.5)
        p.lay(box(u,v,27.5,18.3,5),'ink',-.5)
        p.lay(box(u,v,25.9,16.9,4.4),'copper',.34)
        p.lay(box(u,v,23,14.2,4),'rubber',-.85)
        p.lay(box(u,v,20,11.4,3.2),'amberglass',-.65,.5)
        p.lay(box(u,v,17.9,6.6,2.6),'sun',-.62,.88)
        p.lay(box(u,v,16,2.2,1.4),'paper',-.6,1)
    return p.finish('tech',i)
def build():
    for fam,fn in [('common',common),('tech',tech)]:
        rows=[fn(i) for i in range(4)]
        dest=OUT/fam;dest.mkdir(parents=True,exist_ok=True)
        for k in rows[0]:
            padded=[np.pad(row[k],((16,16),(0,0),(0,0)),mode='edge') for row in rows]
            Image.fromarray(np.concatenate(padded)).save(dest/(k+'.png'),compress_level=9)
def sheet():
    DOC.mkdir(parents=True,exist_ok=True)
    im=Image.new('RGB',(1168,725),'#F3E2C7');d=ImageDraw.Draw(im);fonts=ROOT/'assets/fonts'
    def font(n,b=False):return ImageFont.truetype(str(fonts/('FiraSans-Bold.ttf' if b else 'FiraSans-Regular.ttf')),n)
    d.text((40,27),'Feldwerk',font=font(38,True),fill='#264950')
    d.text((40,78),'WERKSTATTBUCH   /   Aufgetragene Emaille, gebürsteter Stahl und Formkeramik',font=font(19),fill='#52696A')
    labels=[['01   Gebrannter Lack','02   Flansch & Schraubensicherung','03   Gefasste Lüftung','04   Nickelnaht'],
            ['01   Revisionsmarke','02   Lichtfassung','03   Steinzeugrippen','04   Bernsteinoptik']]
    for col,fam in enumerate(('common','tech')):
        a=Image.open(OUT/fam/'base_color.png')
        x=40+col*558
        d.text((x,119),('FROSTLINE  /  E150','SPACE-TECH  /  E151')[col],font=font(19,True),fill='#25484D')
        for i in range(4):
            y=158+137*i;im.paste(a.crop((0,i*128+16,512,i*128+112)),(x,y))
            d.text((x,y+100),labels[col][i],font=font(16),fill='#41585A')
    im.save(DOC/'register.jpg',quality=92,subsampling=0)
if __name__=='__main__':build();sheet()
