"""Frostline vehicle trim 01 – original procedural deterministic PBR.
Build: python atlas.py [--root DIRECTORY] [--check]
Dependency: NumPy, Pillow (authoring only). Matches E150 4 x 128 px layout.
No external assets and no baked illumination. Editable bands: seal, woven composite, grille, rolled panel edge.
"""
from pathlib import Path
from argparse import ArgumentParser
import numpy as np
from PIL import Image
from io import BytesIO
import json
from math import pi

W=512
H=96
PAD=16
STEP=128
NAMES=("EPDM / DICHTLIPPE", "GEWEBE / COMPOSITE", "KUEHLGITTER", "BLECHFALZ")
x,y=np.meshgrid(np.arange(W,dtype=float)+.5,np.arange(H,dtype=float)+.5)
def mask(d,width=1.15): return np.clip(.5-d/width,0,1)
def blend(a,b,t): return a*(1-t)+b*t
def delta(q,period,center=0): return (q-center+period/2)%period-period/2
def capsule(x,y,r,half): return np.hypot(np.maximum(abs(x)-half,0),y)-r
def color(v): return np.broadcast_to(np.array(v,dtype=float),(H,W,3)).copy()
def encode(a):return np.rint(np.clip(a,0,255)).astype(np.uint8)
def smooth(q):q=np.clip(q,0,1);return q*q*(3-2*q)

def assemble(row):
    rgb=color(((34,48,55),(36,48,54),(53,65,69),(148,166,171))[row])
    rough=np.full((H,W),(.84,.59,.56,.61)[row]);metal=np.full_like(rough,(.01,.04,.68,.76)[row])
    height=np.zeros_like(rough);ao=np.ones_like(rough)
    def layer(d,pigment,h,r,m,a=1.,w=1.2):
        nonlocal rgb,rough,metal,height,ao
        t=mask(d,w)
        rgb=blend(rgb,np.array(pigment),t[...,None]);height=blend(height,h,t)
        rough=blend(rough,r,t);metal=blend(metal,m,t);ao=blend(ao,a,t)
    if row==0:  # compression rubber, twin-lip seal, softer crown over dense flange
        grain=.6*np.sin(x*2*np.pi*43/W+y*.37)+.33*np.cos(y*.68-x*2*np.pi*71/W)
        rgb+=grain[...,None]*.95;rough+=grain*.016;height+=grain*.012
        layer(abs(y-12)-8,(24,37,44),-.48,.84,0,.91)
        layer(abs(y-23)-2.4,(39,55,61),.38,.83,.01)
        crown=np.clip(1-((y-39)/14)**2,0,1)
        height+=1.75*crown;rgb+=crown[...,None]*np.array([5,6,6])
        layer(abs(y-56)-1.5,(20,31,37),-.62,.89,0,.84)
        layer(abs(y-62)-3.4,(46,60,66),.48,.76,.01)
        layer(abs(y-70)-1.4,(22,35,42),-.42,.84,.01,.9)
        flange=np.clip(1-((y-80)/8.5)**2,0,1)
        height+=.85*flange;rgb+=flange[...,None]*4
    elif row==1:  # broad 2x2 twill, low-contrast, dimensionally stable over mip chain
        tx=(x/16)%1;ty=(y/16)%1
        ix=np.floor(x/16).astype(int);iy=np.floor(y/16).astype(int)
        is_warp=((ix - iy)%4<2)
        u=np.where(is_warp,tx,ty);v=np.where(is_warp,ty,tx)
        ribbon=np.sin(np.pi*u)**2
        weave=smooth(np.clip((ribbon-.15)/.80,0,1))
        line=(.65*np.cos(2*np.pi*v*3)+.35*np.cos(2*np.pi*v*5))
        rgb+=((weave-.5)*5.5+line*.85)[...,None]*np.array([.92,1,1.08])
        rough+=.048*(weave-.5)+.011*line
        height=.31*ribbon+.026*line
        ao-=.055*(1-weave)
    elif row==2:  # deep rounded slots with low-frequency bevel/land
        for j,cy in enumerate((16,48,80)):
            dx=delta(x,64,16+((j%2)*32))
            dy=y-cy
            sd=capsule(dx,dy,8.5,17)
            layer(sd-2.0,(91,108,113),.82,.38,.77,.94)
            layer(sd,(29,43,48),-.50,.65,.36,.83)
            inset=capsule(dx,dy,5.25,17)
            layer(inset,(20,32,36),-1.6,.72,.28,.67)
            recess=smooth(np.clip((-sd)/5.5,0,1))
            height-=.22*recess
        brush=.8*np.sin(2*pi*(y*19/H+x/W))+.16*np.sin(2*pi*(y*33/H-x*2/W))
        rgb+=brush[...,None]*1.3;rough+=brush*.013
    else: # restrained bare nickel-painted edge, panel seam and bead-rolled flange
        grain=.7*np.sin(y*np.pi*.42+x*2*pi*2/W)+.3*np.sin(y*np.pi*.91-x*2*pi*3/W)
        rgb+=grain[...,None]*1.65;rough+=grain*.015
        lip=np.clip(1-((y-23)/13)**2,0,1)
        height+=1.45*lip;rgb+=lip[...,None]*np.array([10,11,11]);rough-=lip*.10
        layer(abs(y-37)-1.9,(55,77,85),-.75,.66,.54,.79)
        layer(abs(y-41)-1.4,(172,190,192),.42,.34,.82)
        layer(abs(y-65)-1.8,(84,104,111),-.50,.51,.73,.85)
        roll=np.clip(1-((y-77)/9)**2,0,1)
        height+=1.3*roll;rgb+=roll[...,None]*np.array([9,11,11]);rough-=roll*.08
        layer(abs(y-91)-1,(64,81,91),-.58,.54,.71,.88)
    # Bevy 0.20.1 currently does not implement normal_texture.scale in
    # the glTF importer. Bake the desired restrained incidence into each
    # row once, so native and authoring shaders match (avoid a glittery
    # line on thin window reveals and overembossed carbon).
    intensity=(.50,.38,.62,.24)[row]
    dx=(np.roll(height,-1,1)-np.roll(height,1,1))*.5*intensity
    dy=np.gradient(height,axis=0)*intensity
    normal=np.stack((-dx,-dy,np.ones_like(height)),axis=2)
    normal/=np.linalg.norm(normal,axis=2,keepdims=True)
    return (encode(rgb),encode((normal*.5+.5)*255),encode(np.stack((ao,rough,metal),axis=2)*255))
def pack(rows,k):
    return np.concatenate([np.pad(row[k],((PAD,PAD),(0,0),(0,0)),mode="edge") for row in rows])
def imgbytes(a):
    b=BytesIO();Image.fromarray(a).save(b,format="PNG",compress_level=9);return b.getvalue()
def mip_review(base):
    levels=[]
    for scale in (1,2,4,8,16):
        mip=np.asarray(Image.fromarray(base).resize((W//scale,W//scale),Image.Resampling.BOX))
        row=mip[(2*STEP+PAD)//scale:(2*STEP+PAD+H)//scale]
        luminance=row.astype(float) @ np.array((.2126,.7152,.0722))
        levels.append(dict(size=list(mip.shape[:2]),grille_mean=round(luminance.mean(),3),grille_std=round(luminance.std(),3),range=[round(luminance.min(),3),round(luminance.max(),3)]))
    return levels
def run():
    p=ArgumentParser(__doc__);p.add_argument("--root",type=Path,default=Path(__file__).parent);p.add_argument("--check",action="store_true");args=p.parse_args()
    out=args.root
    rows=[assemble(i) for i in range(4)]
    maps=[pack(rows,k) for k in range(3)]
    data={out/(name+".png"):imgbytes(a) for name,a in zip(("base_color","normal","orm"),maps)}
    for a in maps:
        for i,row in enumerate(rows):
            assert np.array_equal(a[i*STEP:i*STEP+PAD],np.repeat(a[i*STEP+PAD:i*STEP+PAD+1],PAD,axis=0))
            assert np.array_equal(a[(i+1)*STEP-PAD:(i+1)*STEP],np.repeat(a[(i+1)*STEP-PAD-1:(i+1)*STEP-PAD],PAD,axis=0))
    n=maps[1].astype(float)/255*2-1
    norm=np.linalg.norm(n,axis=2)
    meta={"sheet":512,"bands":[dict(row=i,name=name,v_min=(i*STEP+PAD+.5)/512,v_max=(i*STEP+PAD+H-.5)/512) for i,name in enumerate(NAMES)],
          "u_repeat":True,"v_clamp":True,"safe_mips":"512..32 px, 16px gutter per band; use E150 guarded mip builder",
          "channels":{"base_color":"sRGB","normal":"linear +Y tangent-space RGB","orm":"linear R=AO/G=roughness/B=metallic"},
          "decoded_rgba8_bytes_no_mips":3*512*512*4,
          "unit_normal_mean_error":float(abs(norm-1).mean()),
          "min_normal_z":float(n[:,:,2].min()),
          "mip_test":mip_review(maps[0])}
    data[out/"metrics.json"]=(json.dumps(meta,indent=2)+"\n").encode()
    for path,b in data.items():
        if args.check:
            assert path.read_bytes()==b,f"stale {path}"
        else:
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(b)
    print(json.dumps(meta,indent=2))
if __name__=="__main__":run()
