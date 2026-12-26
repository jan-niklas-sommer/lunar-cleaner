"""E154 original reusable linear wear masks (not color/opacity).
R scratches, G paint chips, B soot/grime field, A frost islands and beads.
Periodic in both dimensions, physically interpretable controls. No external
assets. Runtime can consume the prebuilt RGBA8 full mip chain without PNG
gamma or premultiplied-alpha ambiguity. Author with NumPy + Pillow.
"""
from pathlib import Path
from argparse import ArgumentParser
import hashlib,json
from io import BytesIO
import numpy as np
from PIL import Image,ImageDraw,ImageFont

SIZE=512
SEED=154197
x,y=np.meshgrid(np.arange(SIZE,dtype=float)+.5,np.arange(SIZE,dtype=float)+.5)
def norm(a):
    return (a-a.mean())/(a.std()+1e-8)
def ease(a):
    a=np.clip(a,0,1)
    return a*a*(3-2*a)
def smooth(a,b,v):return ease((v-a)/(b-a))
def mm(v):return (v+SIZE/2)%SIZE-SIZE/2
def encode(a):return np.uint8(np.rint(np.clip(a,0,1)*255))
def data_png(a):
    b=BytesIO();Image.fromarray(a).save(b,format="PNG",compress_level=9);return b.getvalue()
def periodic(rng,cutx,cuty):
    fx=np.fft.rfftfreq(SIZE)*SIZE
    fy=np.fft.fftfreq(SIZE)*SIZE
    kx,ky=np.meshgrid(fx,fy)
    filter_=np.exp(-.5*((kx/cutx)**2+(ky/cuty)**2))
    arr=np.fft.irfft2(np.fft.rfft2(rng.standard_normal((SIZE,SIZE)))*filter_,s=(SIZE,SIZE))
    return norm(arr)
def scratch_segment(cx,cy,angle,halfwidth,length,width,curvature=0):
    dx=mm(x-cx);dy=mm(y-cy)
    c=np.cos(angle);s=np.sin(angle)
    u=dx*c+dy*s;v=-dx*s+dy*c
    band=np.abs(v-curvature*(u/length)**2)
    tapered=width*np.clip(1-(np.abs(u)/max(length/2,1))**2,0,1)**.55
    return smooth(-1.,1.,tapered-band)*smooth(0,halfwidth,length/2-np.abs(u))
def make():
    rng=np.random.default_rng(SEED)
    slow=periodic(rng,2.4,2.7); medium=periodic(rng,8,7.5); detail=periodic(rng,32,31)
    rough_grain=periodic(rng,75,70)
    scratch=np.zeros_like(x); chip=np.zeros_like(x)
    # Clusters rather than evenly distributed confetti. Most panels stay intact.
    for _ in range(13):
        cx,cy=rng.uniform(0,SIZE,2)
        angle=rng.choice([-.44,.12,.58,1.02,1.79,2.42])+rng.uniform(-.18,.18)
        for i in range(rng.integers(2,5)):
            px,py=np.array([cx,cy])+rng.normal(0,15,2)
            line=scratch_segment(px,py,angle+rng.uniform(-.18,.18),rng.uniform(1.6,4.0),
                rng.uniform(19,80),rng.uniform(.45,1.2),rng.uniform(-4,4))
            scratch=np.maximum(scratch,line*rng.uniform(.39,.92))
            # Occasional adjacent short abrasion, subordinate to dominant mark.
            if i==0:
                scratch=np.maximum(scratch,scratch_segment(px-2,py+3,angle+.04,2,16,.47,0)*.24)
    for _ in range(11):
        cx,cy=rng.uniform(0,SIZE,2)
        for j in range(rng.integers(2,5)):
            px,py=np.array([cx,cy])+rng.normal(0,11,2)
            dx=mm(x-px);dy=mm(y-py)
            a=rng.uniform(-np.pi,np.pi)
            u=dx*np.cos(a)+dy*np.sin(a);v=-dx*np.sin(a)+dy*np.cos(a)
            radius=rng.uniform(2.5,8.5)
            theta=np.arctan2(v,u)
            jag=radius*(.86+.15*np.sin(theta*5+rng.uniform(0,6))+.12*np.sin(theta*8+rng.uniform(0,6))+.08*detail)
            dist=np.sqrt((u*.72)**2+(v*1.25)**2)
            m=smooth(-.8,1.2,jag-dist)
            chip=np.maximum(chip,m*rng.uniform(.58,1))
    scratch*=smooth(-1.6,-.2,slow*.24+medium*.14+1.)
    # Soot is a soft deposition with directional streaks; retain dark clear spots.
    stream=periodic(rng,3.8,17)
    plume=(slow*.54+medium*.34+stream*.26+detail*.10)
    soot=.11 + .66*smooth(-.65,.85,plume)
    soot*=.90+.10*smooth(-.7,.8,rough_grain)
    soot=np.clip(soot,0,.92)
    # Frost islands: broad spatial envelope, crystalline margins, irregular fine texture.
    island=slow*.46+medium*.52+periodic(rng,15,14)*.20
    patch=smooth(-.50,.65,island+detail*.19)
    frost=.08+.64*patch
    frost+=.11*patch*(smooth(-.7,.8,detail)-.42)
    # Sparse crisp crystalline veins arise only within frost patches.
    dendrite=np.zeros_like(x)
    for _ in range(50):
        cx,cy=rng.uniform(0,SIZE,2)
        r=rng.uniform(4.5,11)
        angle=rng.uniform(0,np.pi/3)
        for k in range(3):
            ang=angle+k*np.pi/3
            dendrite=np.maximum(dendrite,scratch_segment(cx,cy,ang,1.1,r*2,.52,0)*rng.uniform(.13,.25))
    frost+=dendrite*patch
    # Condensation beads in the high alpha tail: larger tear-like droplets
    # interspersed with irregular crystalline peaks. No alpha premultiplication.
    droplets=np.zeros_like(x)
    for _ in range(113):
        cx,cy=rng.uniform(0,SIZE,2)
        dx=mm(x-cx);dy=mm(y-cy)
        r=rng.uniform(1.6,4.5)
        ell=np.sqrt((dx*1.15)**2+(dy*.76)**2)
        bead=smooth(r+.35,r-.65,ell)
        # Beads are soft tapered peaks, not hard white photographic speckles.
        droplets=np.maximum(droplets,bead*rng.uniform(.84,1))
    frost=np.maximum(np.clip(frost,0,.95),droplets)
    return np.stack((encode(scratch),encode(chip),encode(soot),encode(frost)),axis=2)

def levels(a):
    current=a
    while True:
        yield current
        if current.shape[0]==1:break
        n=current.astype(np.uint16)
        current=((n[0::2,0::2]+n[1::2,0::2]+n[0::2,1::2]+n[1::2,1::2]+2)//4).astype(np.uint8)

def metrics(a,lv):
    delta=[dict(axis=axis,wrap=np.abs(a.take(0,axis=axis).astype(float)-a.take(-1,axis=axis).astype(float)).mean(axis=0).round(3).tolist(),
                typical=np.abs(np.diff(a.astype(float),axis=axis)).mean(axis=(0,1)).round(3).tolist()) for axis in (0,1)]
    return dict(seed=SEED,layout=["scratch","chips","soot","frost/beads"],format="RGBA8Unorm linear independent channels; U/V Repeat",base=[SIZE,SIZE],bytes=sum(p.nbytes for p in lv),mips=[dict(size=im.shape[0],mean=im.mean(axis=(0,1)).round(3).tolist(),std=im.std(axis=(0,1)).round(3).tolist()) for im in lv],
                edge_wrap_comparison=delta,sha256=hashlib.sha256(b''.join(p.tobytes() for p in lv)).hexdigest())

def run():
    p=ArgumentParser(__doc__);p.add_argument("--root",type=Path,default=Path(__file__).parent);p.add_argument("--check",action="store_true");args=p.parse_args()
    out=args.root; a=make();lv=list(levels(a));data=b''.join(p.tobytes() for p in lv)
    assert len(data)==1398100 and len(lv)==10
    q=metrics(a,lv)
    # Native alpha is a data channel, so present each plane fully opaque.
    preview=Image.new("RGB",(4*270,315),"#142430")
    d=ImageDraw.Draw(preview)
    small=ImageFont.truetype("arial.ttf",19) if Path("C:/Windows/Fonts/arial.ttf").exists() else ImageFont.load_default(size=19)
    for i,name in enumerate(("R — scratches","G — chips","B — soot / grime","A — frost / beads")):
        tile=Image.fromarray(a[:,:,i],"L").convert("RGB").resize((252,252),Image.Resampling.LANCZOS)
        preview.paste(tile,(9+i*270,8));d.text((12+i*270,268),name,font=small,fill="#A8D9E7")
    b=BytesIO();preview.save(b,format="PNG",optimize=True)
    outputs={"wear-mask.png":data_png(a),"wear-mask-mips.rgba8":data,"wear-mask-channels.png":b.getvalue(),"wear-mask-metrics.json":(json.dumps(q,indent=2)+"\n").encode()}
    out.mkdir(parents=True,exist_ok=True)
    for name,value in outputs.items():
        dest=out/name
        if args.check:
            assert dest.read_bytes()==value,f"stale {dest}"
        else:dest.write_bytes(value)
    print(json.dumps(q,indent=2))
if __name__=="__main__":run()
