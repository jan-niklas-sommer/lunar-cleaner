"""Original deterministic frost dendrites + soft condensation alpha (Pillow + NumPy).
Source art; no third-party images; transparent outside the crystal/steam shapes.
"""
from pathlib import Path
import math,random
import numpy as np
from PIL import Image,ImageDraw,ImageFilter
OUT=Path(__file__).resolve().parents[3]/"assets/studio/e177"
OUT.mkdir(parents=True,exist_ok=True)
def noise(rng,w,h,coarse):
 a=(rng.random((max(2,h//coarse),max(2,w//coarse)))*255).astype("uint8")
 return np.array(Image.fromarray(a,"L").resize((w,h),Image.Resampling.BICUBIC)).astype("float32")/255
def frost(name,w,h,corner,seed):
 rng=np.random.default_rng(seed);r=random.Random(seed)
 y,x=np.mgrid[0:h,0:w].astype("float32")
 xr=(w-1-x)
 if corner:
  # Strong right/top rim, falloff with corner distance. Exactly transparent inner edges.
  radial=np.sqrt((xr/w)**2+(y/h)**2)
  env=np.clip(1.-radial/.88,0,1)**1.65
  edge=np.exp(-np.minimum(xr,y)/(w*.075))
  mask=env*(.40+.60*edge)
 else:
  mask=np.clip(1.-xr/(w*.91),0,1)**2.4*np.clip(np.sin(np.pi*y/(h-1)),0,1)**.45
  mask=np.nan_to_num(mask)
 fine=noise(rng,w,h,5);mid=noise(rng,w,h,19);large=noise(rng,w,h,65)
 a=(mask*(24+80*large+42*fine)*(.45+.55*mid)).astype("uint8")
 a=np.clip(a,0,150)
 base=np.zeros((h,w,4),dtype="uint8");base[:,:,:3]=[76,139,184];base[:,:,3]=a
 img=Image.fromarray(base,"RGBA")
 cs=Image.new("RGBA",(w,h));d=ImageDraw.Draw(cs)
 def twig(px,py,angle,length,level,thick):
  ex=px+math.cos(angle)*length;ey=py+math.sin(angle)*length
  col=(203+r.randrange(44),233+r.randrange(20),250,135+r.randrange(95))
  d.line((px,py,ex,ey),fill=col,width=thick)
  if level>0:
   for j in (0.32,0.55,0.78):
    bx=px+(ex-px)*j;by=py+(ey-py)*j
    for side in (-1,1):
     twig(bx,by,angle+side*math.radians(r.uniform(43,67)),length*r.uniform(.22,.37)*(1-j*.45),level-1,max(1,thick-1))
 for j in range(41 if corner else 25):
  if corner:
   if j%2==0:cx=w-r.uniform(0,w*.5);cy=r.uniform(-6,h*.17)
   else:cx=w-r.uniform(-7,w*.16);cy=r.uniform(0,h*.53)
   L=r.uniform(w*.035,w*.17)
  else:cx=w-r.uniform(0,w*.30);cy=r.uniform(15,h-15);L=r.uniform(w*.08,w*.49)
  for arm in range(6):
   angle=r.uniform(-.05,.05)+math.tau*arm/6+.19*j
   twig(cx,cy,angle,L*r.uniform(.72,1.12),2 if j%3==0 else 1,2 if j%5==0 else 1)
  d.ellipse((cx-1.6,cy-1.6,cx+1.6,cy+1.6),fill=(234,247,255,190))
 frozen=np.array(cs,dtype="uint8");frozen[:,:,3]=(frozen[:,:,3]*np.clip(mask*1.35,0,1)).astype("uint8")
 cs=Image.fromarray(frozen,"RGBA")
 shadow=np.array(cs.filter(ImageFilter.GaussianBlur(2.1)));shadow[:,:,:3]=[42,103,145]
 shadow[:,:,3]=(shadow[:,:,3].astype('float32')*.78).astype('uint8')
 img=Image.alpha_composite(img,Image.fromarray(shadow,'RGBA'))
 img=Image.alpha_composite(img,cs)
 # Non-overlapping inner boundaries stay exactly transparent.
 final=np.array(img); final[:,:,3]=np.where(mask>0,final[:,:,3],0)
 Image.fromarray(final).save(OUT/name,optimize=True)
def steam():
 rng=np.random.default_rng(17703);n=256
 yy,xx=np.mgrid[-1:1:complex(n),-1:1:complex(n)]
 field=np.zeros((n,n),dtype="float64")
 for cx,cy,sx,sy,g in [(-.31,-.12,.33,.29,.80),(.24,-.22,.33,.28,.84),(-.08,.24,.46,.24,.73),(.32,.23,.24,.27,.68),(-.44,.27,.22,.21,.56),(.08,-.42,.24,.18,.42)]:
  field+=g*np.exp(-((xx-cx)/sx)**2-((yy-cy)/sy)**2)
 shape=np.clip(1.-(xx**2+yy**2),0,1)**2
 detail=.61+.34*noise(rng,n,n,17)+.20*noise(rng,n,n,7)
 a=np.clip(field*shape*detail*.82,0,.92)
 img=np.zeros((n,n,4),dtype="uint8");img[:,:,:3]=[230,246,255];img[:,:,3]=np.round(a*255).astype("uint8")
 Image.fromarray(img).save(OUT/"steam.png",optimize=True)
frost("frost_corner_ne.png",512,512,True,17701)
frost("frost_edge.png",128,512,False,17702)
steam()


def burner_flame():
 # Visual-only Bunsen reference sprite. Direction/width are not a physical tool simulation.
 rng=np.random.default_rng(17704);w,h=512,160
 q=np.linspace(0,1,w);v=np.linspace(-1,1,h);x,y=np.meshgrid(q,v)
 shape=(.09+.70*np.sin(np.pi*x)**.72)*(1.-.48*x)
 d=np.abs(y-(noise(rng,w,h,34)-.5)*.11)/np.maximum(.04,shape)
 envelope=np.clip(1.-d,0,1)**1.4
 life=(np.clip(x/.07,0,1)*np.clip((1.-x)/.16,0,1))**.75
 alpha=np.clip((envelope*(.72+.25*noise(rng,w,h,12))+.17*np.exp(-d*d*13))*life,0,.94)
 core=np.clip((1.-d*2.7),0,1)*(1.-x*.65)
 rgb=np.empty((h,w,4),dtype='uint8')
 rgb[:,:,0]=(35+180*core).astype('uint8');rgb[:,:,1]=(125+125*core).astype('uint8');rgb[:,:,2]=255;rgb[:,:,3]=np.round(alpha*255).astype('uint8')
 Image.fromarray(rgb).save(OUT/'burner_reference.png',optimize=True)
burner_flame()
