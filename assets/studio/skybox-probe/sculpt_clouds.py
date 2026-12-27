"""Source for Eisplanet's small original cloud sculpture atlas. Offline only.
Python + Pillow + numpy; no external source image. R silhouette, GB hemisphere
normal, A ambient occlusion. Longitude wraps, latitude clamped. No RGB albedo.
Six distinct wind-eroded profiles; dimensions in degrees (not world meters).
"""
import numpy as np
from PIL import Image
from pathlib import Path
W,H = 4096,768
LAT0,LAT1 = -8.0,68.0
# A cloud mass is a group of ellipsoids (center X,Y; radius X,Y; forward depth).
SCULPTS = [
 [(-.68,.06,.33,.23,.47),(-.39,.26,.45,.48,.65),(-.14,.45,.44,.73,.60),(.22,.37,.45,.59,.79),(.51,.21,.33,.41,.69),(.76,.11,.29,.26,.45),(.19,.035,.76,.26,.89)],
 [(-.69,.06,.34,.19,.54),(-.41,.2,.39,.39,.77),(-.1,.37,.37,.63,.74),(.22,.74,.36,.78,.62),(.53,.35,.32,.6,.77),(.72,.12,.32,.26,.5),(.13,.01,.77,.24,.89)],
 [(-.73,.02,.32,.17,.52),(-.54,.20,.27,.39,.65),(-.28,.37,.36,.60,.71),(.02,.35,.35,.54,.79),(.36,.17,.4,.32,.74),(.76,.07,.29,.19,.48),(-.02,.01,.81,.21,.87)],
 [(-.73,.04,.30,.23,.57),(-.52,.23,.31,.4,.72),(-.26,.48,.28,.66,.72),(.04,.77,.31,.91,.61),(.22,.55,.31,.64,.78),(.48,.33,.4,.51,.73),(.73,.15,.29,.29,.63),(-.02,.04,.80,.24,.86)],
 [(-.68,.03,.35,.21,.43),(-.42,.15,.36,.32,.64),(-.18,.23,.37,.48,.65),(.08,.27,.38,.48,.75),(.39,.17,.37,.33,.66),(.69,.06,.32,.23,.49),(.06,-.01,.71,.18,.89)],
 [(-.72,.05,.3,.2,.48),(-.52,.15,.24,.32,.68),(-.34,.31,.28,.49,.73),(-.1,.52,.33,.65,.66),(.10,.32,.32,.54,.83),(.37,.45,.28,.52,.73),(.69,.07,.30,.23,.51),(.04,.01,.79,.2,.89)]
]
# Near/far groupings, high cloud + smaller companions, generous negative space.
PLACEMENTS = [
 (-168,9,13,3,2),(-145,22,18,7,0),(-151,37,5,2,4),(-118,7,17,3.8,5),
 (-97,30,18,8.5,3),(-78,14,7,3,2),(-61,5,12,2,4),
 (-53,18,8,4.1,0),(-22,22,11,7.9,1),(-7,22.4,1.8,1.0,4),
 (13,9,4.9,2.1,2),(37,14.4,11.8,7.9,5),(54,33,8,3.2,4),
 (72,5.5,12,2,4),(96,26,18,7.4,3),(121,12,12,3,1),
 (143,37,10,5.5,2),(161,6,16,2.8,5),(181,21,7,3,0),
]
def smoothstep(t):
    t=np.clip(t,0,1); return t*t*(3-2*t)
def bake():
    atlas = np.zeros((H,W,4),np.uint8)
    atlas[:,:,1:3]=128
    # Finite support per group. Spans real texel centers, wraps at ±180 degrees.
    for n,(az,el,half_w,height,kind) in enumerate(PLACEMENTS):
        x0=int((az-half_w*1.35+180)*W/360);x1=int((az+half_w*1.35+180)*W/360)+1
        y0=max(0,int((LAT1-el-2.*height)*H/(LAT1-LAT0)))
        y1=min(H,int((LAT1-el+.65*height)*H/(LAT1-LAT0))+1)
        ix=np.arange(x0,x1); iy=np.arange(y0,y1)
        xx,yy=np.meshgrid(((ix+.5)*360/W-180-az)/half_w,(LAT1-(iy+.5)*(LAT1-LAT0)/H-el)/height)
        # Gentle organic shaping, broad dry brush sweeps rather than noisy edges.
        x=xx+.036*np.sin(yy*4.8+n)*np.cos(xx*3.1)
        y=yy+.034*np.sin(xx*8+n*.8)+.018*np.sin(xx*20+yy*4+n*2)
        depth=np.zeros_like(x); mass=np.full_like(x,-8.)
        for k,(cx,cy,rx,ry,z) in enumerate(SCULPTS[kind][:-1]):
            u=(x-cx)/rx; v=(y-cy)/ry; sphere=1-u*u-v*v
            mass=np.maximum(mass,sphere)
            dz=np.sqrt(np.clip(sphere,0,1))*z
            # Smooth maximum only on touching internal lobes; no repeated cumulus stamps.
            h=np.maximum(.11-np.abs(dz-depth),0)/.11
            depth=np.maximum(dz,depth)+h*h*.0275*(dz>0)
        cover=smoothstep((mass+.036)/.072)
        gy,gx=np.gradient(depth)
        nx=-gx/(360/W/half_w)*.21
        ny= gy/((LAT1-LAT0)/H/height)*.63
        nz=np.ones_like(nx)
        den=np.sqrt(nx*nx+ny*ny+nz*nz)
        nx/=den;ny/=den
        oc=smoothstep((y+.18)/1.0)*.68+smoothstep(depth)*.32
        layer=np.stack((cover,nx*.5+.5,ny*.5+.5,oc),axis=2)
        region=atlas[np.ix_(iy,ix%W)]
        region=np.where((cover>0)[:,:,None],np.uint8(np.clip(layer*255+.5,0,255)),region)
        atlas[np.ix_(iy,ix%W)] = region
    Image.fromarray(atlas).save(Path(__file__).with_name("cloud-relief.png"),optimize=True)
if __name__=="__main__": bake()
