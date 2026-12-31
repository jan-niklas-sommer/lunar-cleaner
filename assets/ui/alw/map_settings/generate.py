"""Original 2D assets for the ALW navigation atlas and settings categories.
All geometry and grain live here; no external artwork, runtime synthesis or map data.
Run with Python, Pillow and numpy from this directory.
"""
from pathlib import Path
import math
import numpy as np
from PIL import Image,ImageDraw,ImageFilter,ImageFont
OUT=Path(__file__).resolve().parent
S=4
C={
 'ink':(24,56,63),'surface':(25,72,82),'card':(40,92,101),'edge':(18,50,59),
 'cream':(255,241,214),'muted':(188,217,216),'ice':(153,213,231),
 'warm':(248,184,90),'copper':(204,101,57),'success':(181,229,177),'error':(255,181,161),
}
def blend(a,b,f):return tuple(int(x+(y-x)*f) for x,y in zip(a,b))
def texture(im,seed=27,amp=2.6):
    """Layered low-frequency paper/paint grain, alpha-preserving, deterministic."""
    rng=np.random.default_rng(seed)
    ar=np.array(im).astype(float);h,w,_=ar.shape
    f=rng.normal(0,amp,(h,w))
    for scale,strength in [(8,0.9),(32,1.3),(80,1.7)]:
        n=np.clip(127+rng.normal(0,26,(max(2,h//scale),max(2,w//scale))),0,255).astype('uint8')
        n=Image.fromarray(n).resize((w,h),Image.Resampling.BICUBIC)
        f+=(np.asarray(n,dtype=float)-127)*strength/17
    ar[:,:,:3]=np.clip(ar[:,:,:3]+f[:,:,None],0,255)
    ar[ar[:,:,3]==0,:3]=0
    return Image.fromarray(ar.astype('uint8'),'RGBA')
def atlas():
    w,h=768,384
    y,x=np.mgrid[:h,:w]
    ar=np.zeros((h,w,4),dtype='float32')
    # No terrain, land, sea, biome, temperature or weather is encoded here.
    # These are neutral heading charts, like dark etched instrument dials.
    base=np.array(C['edge']);surface=np.array(C['surface']);card=np.array(C['card'])
    glow=np.exp(-(((x-384)/410)**2+((y-150)/310)**2))*0.37
    ar[:,:,:3]=base+glow[:,:,None]*(surface-base)
    ar[:,:,3]=255
    for cx in (192.,576.):
        dx=x-cx;dy=y-192.;r=np.sqrt(dx*dx+dy*dy)
        alpha=np.clip(172.5-r,0,1)
        inside=np.clip(1.-(r/172.)**2,0,1)
        sky=surface+(inside[:,:,None]*0.22+np.clip((192-y)/300,-.12,.12)[:,:,None])*(card-surface)
        ar[:,:,:3]=ar[:,:,:3]*(1-alpha[:,:,None])+sky*alpha[:,:,None]
        # Engraved distance rings, not contours of fictitious terrain.
        for rr in (43.,86.,129.):
            a=np.clip(1.0-np.abs(r-rr),0,1)*0.20
            a*=np.where(((np.arctan2(dy,dx)+math.pi)*rr).astype(int)%11<7,1.,.33)
            ar[:,:,:3]=ar[:,:,:3]*(1-a[:,:,None])+np.array(C['ice'])*a[:,:,None]
        a=np.clip(1.-np.minimum(abs(dx),abs(dy))*1.2,0,1)*0.10*alpha
        ar[:,:,:3]=ar[:,:,:3]*(1-a[:,:,None])+np.array(C['muted'])*a[:,:,None]
        # Carved rim. Only decorative instrument edges, wholly outside data.
        for rr,col,gain in [(171.0,C['edge'],.85),(173.,C['muted'],.64),(175.,C['ice'],.32),(177.,C['edge'],.75)]:
            a=np.clip(1.25-np.abs(r-rr),0,1)*gain
            ar[:,:,:3]=ar[:,:,:3]*(1-a[:,:,None])+np.asarray(col)*a[:,:,None]
    im=Image.fromarray(ar.clip(0,255).astype('uint8'),'RGBA')
    d=ImageDraw.Draw(im)
    # Index ticks around discs: no fake headings or compass north.
    for cx in (192,576):
        for i in range(24):
            ang=i*math.tau/24
            ra=178;rb=184 if i%6==0 else 181
            xy=[(cx+math.sin(ang)*r,192-math.cos(ang)*r) for r in (ra,rb)]
            d.line(xy,fill=C['warm'] if i%6==0 else blend(C['edge'],C['ice'],.46),width=2 if i%6==0 else 1)
    # Fold line in the gutter, not a clickable path.
    d.line([(384,16),(384,368)],fill=blend(C['edge'],C['ice'],.12),width=1)
    im=texture(im,41,1.15);im.save(OUT/'atlas-chart.png',optimize=True)

class Badge:
    def __init__(self):
        self.im=Image.new('RGBA',(96*S,96*S));self.d=ImageDraw.Draw(self.im)
    def xy(self,b):return tuple(round(v*S) for v in b)
    def poly(self,pts,col,stroke=None,w=1):
        pts=[self.xy(p) for p in pts]
        self.d.polygon(pts,fill=col)
        if stroke:self.d.line(pts+[pts[0]],fill=stroke,width=round(w*S),joint='curve')
    def line(self,pts,col,w=2):
        pts=[self.xy(p) for p in pts]
        self.d.line(pts,fill=col,width=round(w*S),joint='curve')
        r=w*S/2
        for x,y in (pts[0],pts[-1]):self.d.ellipse((x-r,y-r,x+r,y+r),fill=col)
    def rect(self,b,r,col,stroke=None,w=1):
        self.d.rounded_rectangle(self.xy(b),radius=round(r*S),fill=col,outline=stroke,width=round(w*S))
    def ell(self,b,col,stroke=None,w=1):
        self.d.ellipse(self.xy(b),fill=col,outline=stroke,width=round(w*S))
    def arc(self,b,a,z,col,w=2):
        self.d.arc(self.xy(b),a,z,fill=col,width=round(w*S))
    def base(self):
        # Dark enamel backing gives the icon recognizable silhouettes on
        # cream paper or dark teal buttons, without a repeated square plate.
        self.ell((13,17,83,87),(9,37,44,80))
        self.ell((11,10,85,84),C['edge'])
        self.ell((14,12,82,80),C['card'],C['ice'],1.2)
        self.arc((18,17,78,77),194,275,C['muted'],1)
        self.arc((16,16,80,80),5,75,C['surface'],2)
    def save(self,name,seed=27):
        im=self.im.resize((96,96),Image.Resampling.LANCZOS)
        texture(im,seed,1.65).save(OUT/(name+'.png'),optimize=True)
def monitor(b):
    b.rect((22,25,76,61),5,C['ink'],C['edge'],2)
    b.rect((19,20,73,55),5,C['cream'],C['ink'],3)
    b.rect((24,25,68,49),2,C['card'],C['ice'],1)
    b.poly([(28,44),(40,32),(48,42),(54,35),(65,47),(65,49),(28,49)],C['muted'])
    b.poly([(36,37),(40,32),(44,37)],C['cream'])
    b.ell((57,28,63,34),C['warm'])
    b.poly([(41,55),(52,55),(55,68),(65,71),(65,75),(28,75),(28,71),(38,68)],C['ice'],C['ink'],2)
    b.line([(31,71),(60,71)],C['cream'],1)
def graphics(b):
    b.ell((63,23,77,37),C['warm'],C['copper'],1.5)
    b.poly([(17,65),(36,34),(48,49),(61,28),(81,66)],C['ink'],C['edge'],3)
    b.poly([(36,35),(20,63),(52,63)],C['ice'])
    b.poly([(61,29),(43,63),(78,63)],C['muted'])
    b.poly([(61,29),(57,37),(62,36),(66,41),(69,43)],C['cream'])
    b.poly([(36,35),(31,44),(37,42),(41,47),(43,45)],C['cream'])
    b.poly([(20,65),(45,64),(48,69),(75,64),(76,73),(22,74)],C['copper'],C['ink'],2)
    b.line([(26,70),(37,69)],C['warm'],1.5)
def audio(b):
    b.rect((21,35,39,62),4,C['warm'],C['edge'],3)
    b.poly([(36,35),(53,22),(57,23),(59,72),(54,74),(37,62)],C['copper'],C['edge'],3)
    b.poly([(53,29),(52,66),(56,67),(56,28)],C['warm'])
    b.arc((39,25,75,72),-58,58,C['ice'],4)
    b.arc((41,18,84,79),-60,60,C['cream'],3)
    b.line([(26,42),(26,54)],C['cream'],2)
def control(b):
    b.poly([(34,29),(60,29),(74,34),(83,58),(81,66),(74,68),(61,55),(36,55),(23,68),(16,64),(16,55),(23,34)],C['ink'],C['edge'],3)
    b.poly([(28,31),(67,31),(75,38),(80,58),(75,62),(61,52),(35,52),(23,62),(19,58),(24,38)],C['cream'],C['ice'],1)
    b.rect((27,40,44,46),2,C['card'])
    b.rect((32,35,39,52),2,C['card'])
    b.ell((58,35,66,43),C['ice'],C['ink'],1)
    b.ell((65,43,73,51),C['warm'],C['ink'],1)
    b.ell((48,44,52,48),C['copper'])
def comfort(b):
    # Warm scarf wrapped around a small cozy snowflake; comfort, not a fake setting.
    b.ell((26,18,70,62),C['ice'],C['edge'],2)
    for a in range(0,360,60):
        q=math.radians(a)
        b.line([(48,40),(48+math.cos(q)*14,40+math.sin(q)*14)],C['cream'],3)
    b.rect((23,45,73,56),5,C['warm'],C['ink'],2)
    b.rect((59,51,70,76),2,C['copper'],C['ink'],2)
    b.line([(62,59),(62,72)],C['warm'],1)
    b.line([(24,52),(52,52)],C['cream'],1)
    b.line([(62,75),(62,78)],C['warm'],1)
    b.line([(66,75),(66,79)],C['warm'],1)
def mouse(b):
    b.line([(48,20),(48,14),(58,12),(64,16)],C['cream'],2)
    b.rect((26,20,71,77),22,C['ink'],C['edge'],3)
    b.rect((29,21,68,73),19,C['cream'],C['ink'],1)
    b.line([(31,46),(67,46)],C['card'],2)
    b.line([(48,23),(48,45)],C['ink'],1.4)
    b.rect((43,27,53,40),4,C['copper'],C['ink'],1)
    b.line([(47,29),(47,35)],C['warm'],1)
    b.arc((33,27,62,69),95,165,C['ice'],2)
def pad(b):control(b);b.line([(49,30),(49,24),(55,19)],C['warm'],2)
def keyboard(b):
    b.poly([(16,32),(77,32),(83,65),(13,65)],C['ink'],C['edge'],3)
    b.poly([(18,28),(75,28),(80,60),(15,60)],C['cream'],C['ink'],2)
    for j in range(3):
        for i in range(6):
            if j==2 and 1<=i<=4:continue
            x=22+8.8*i;y=32+8*j
            col=C['warm'] if (j,i)==(0,0) else C['ice']
            b.rect((x,y,x+6.6,y+5.8),1,col,C['ink'],.7)
    b.rect((31,49,65,56),1,C['muted'],C['ink'],.7)
    b.line([(20,63),(75,63)],C['copper'],1.8)
def bindings(b):
    b.rect((19,25,48,54),5,C['cream'],C['edge'],2.3)
    b.rect((48,46,76,75),5,C['ice'],C['edge'],2.3)
    b.ell((28,32,39,43),C['warm'],C['ink'],1)
    b.poly([(63,51),(72,61),(63,70),(54,61)],C['card'],C['ink'],1)
    b.line([(34,61),(20,61),(16,52)],C['warm'],3)
    b.poly([(14,49),(20,52),(15,57)],C['warm'])
    b.line([(61,36),(77,36),(80,44)],C['warm'],3)
    b.poly([(81,48),(75,44),(81,41)],C['warm'])
def restore(b):
    b.arc((23,23,72,73),-55,245,C['edge'],11)
    b.arc((23,23,72,73),-55,245,C['cream'],7)
    b.poly([(43,17),(25,16),(31,35)],C['warm'],C['ink'],2)
    b.rect((36,39,60,59),4,C['ice'],C['ink'],2)
    b.line([(41,49),(55,49)],C['ink'],2)
    b.line([(49,41),(49,56)],C['ink'],2)
icons={'setting-display':monitor,'setting-graphics':graphics,'setting-audio':audio,
       'setting-controls':control,'setting-comfort':comfort,'setting-mouse':mouse,
       'setting-pad':pad,'setting-keyboard':keyboard,'setting-bindings':bindings,'setting-restore':restore}
if __name__=='__main__':
    atlas()
    for i,(name,paint) in enumerate(icons.items()):
        b=Badge();b.base();paint(b);b.save(name,100+i)
