"""Frostline / workshop #01. Model-independent editable PBR artwork.
python assets/materials/trims/common/atlas.py     (NumPy + Pillow)
Distance fields give the paint, grooves and raised surfaces a common register.
No external textures, fonts or RNG. X is periodic. All design coordinates in texels.
"""
from pathlib import Path
import numpy as np
from PIL import Image

OUT = Path(__file__).resolve().parent
W = 512
x,y = np.meshgrid(np.arange(W)+.5,np.arange(96)+.5)
def mask(d, width=1.1): return np.clip(.5-d/width,0,1)
def mix(a,b,t): return a*(1-t)+b*t
def delta(x, period, centre=0): return (x-centre+period/2)%period-period/2
def capsule(x,y,r,half): return np.hypot(np.maximum(abs(x)-half,0),y)-r
def color(v): return np.broadcast_to(np.array(v,dtype=float), (96,W,3)).copy()
def encode(a): return np.uint8(np.rint(np.clip(a,0,255)))
def assembly(row):
    # Ceramic enamel, rolled blue steel, stamped vent panel, bead-welded nickel.
    rgb=color([(195,212,211),(57,87,98),(69,93,100),(108,128,134)][row])
    rough=np.full((96,W),[.47,.37,.52,.44][row]); metal=np.full_like(rough,[.08,.72,.36,.83][row])
    h=np.zeros_like(rough); ao=np.ones_like(rough)
    def lay(d, pigment, relief, r, m, occ=1, edge=1.15):
        nonlocal rgb,rough,metal,h,ao
        a=mask(d,edge)
        rgb=mix(rgb,np.array(pigment),a[...,None]); rough=mix(rough,r,a);metal=mix(metal,m,a)
        h=mix(h,relief,a);ao=mix(ao,occ,a)
    if row==0:  # rolled hem, service tab + two enamel heat bars, intermittent thin markings
        lay(abs(y-84)-3,(38,65,68),-1.6,.59,.22,.79)
        lay(abs(y-87)-1.4,(143,162,165),.45,.31,.81)
        px=delta(x,256,57)
        lay(capsule(px,y-22,7,10),(119,140,141),-.5,.48,.25,.94)
        lay(capsule(px,y-22,5.25,10),(210,224,220),.38,.40,.12)
        for k in (-4,3):
            lay(np.maximum(abs(px-k+(y-22)*.35)-1.5,abs(y-22)-3.4),(216,111,52),.47,.55,.06)
        lay(np.maximum(abs(delta(x,128,89))-17,abs(y-73)-.7),(109,141,148),.05,.51,.10)
        # Unadorned enamel register for top/bottom faces and chamfers.
        back=np.minimum(np.clip((x-234)/12,0,1),np.clip((495-x)/12,0,1))
        rgb=mix(rgb,np.array([195.,212.,211.]),back[...,None])
        rough=mix(rough,.47,back);metal=mix(metal,.08,back)
        h=mix(h,0.,back);ao=mix(ao,1.,back)
    elif row==1: # recessed bolts in a retained flange; six-lobed drive, washer, seat
        lay(abs(y-20)-1.4,(34,52,61),-1.2,.56,.63,.83)
        lay(abs(y-76)-1.1,(131,148,150),.42,.34,.81)
        px=delta(x,64,26); py=y-48
        rad=np.hypot(px,py) + np.where(x < 256,0,128)  # second half: plain rolled return, no sliced screws
        angle=np.arctan2(py,px)
        lay(rad-10.0,(31,48,57),-.8,.58,.77,.77)
        lay(rad-8.5,(139,154,156),.35,.35,.85)
        lay(rad-6.7,(187,197,192),1.25,.25,.87)
        lay(rad-(2.6+.58*np.cos(6*angle)),(51,66,73),-.8,.55,.78,.85)
    elif row==2: # seven stamped fins per register, with a folded lip downwind
        px=delta(x,128,65)
        slotx=delta(px+(y-48)*.24,14)
        d=np.maximum(np.maximum(abs(slotx)-3.3,abs(y-47)-22),np.abs(px)-47)
        lay(d,(29,49,57),-1.7,.58,.42,.71)
        lip=np.maximum(np.maximum(abs(slotx-2.0)-1.25,abs(y-45)-20),abs(px)-45)
        lay(lip,(136,167,174),.85,.29,.74)
        lay(np.maximum(abs(delta(x,128,7))-3,abs(y-17)-1.1),(239,156,67),.03,.51,.08)
        lay(abs(y-84)-1.6,(46,67,74),-.65,.53,.44,.86)
        # Reserve a plain return for the narrow vertical lip of the vent cassette:
        # a stamped aperture belongs in its face, never cut halfway through its rim.
        back=np.minimum(np.clip((x-277)/10,0,1),np.clip((499-x)/10,0,1))
        rgb=mix(rgb,np.array([69.,93.,100.]),back[...,None])
        rough=mix(rough,.52,back);metal=mix(metal,.36,back)
        h=mix(h,0.,back);ao=mix(ao,1.,back)
    else: # tight overlapping deposition crescents, anisotropic heat tint, guard edges
        cy=48+1.6*np.sin(x*2*np.pi/128)
        d=abs(y-cy)
        wash=np.exp(-(d/12)**2)*.58
        rgb=mix(rgb,np.array([144.,111.,96.]),wash[...,None])
        lay(d-4.8,(121,139,143),.30,.48,.80)
        a=2*np.pi*(x/8-.16*((y-cy)/4)**2)
        bead=np.clip(1-((y-cy)/4.5)**2,0,1)
        h+=bead*(.58+.25*np.cos(a)); rough=mix(rough,.47+.045*np.sin(a),bead)
        lay(abs(y-12)-1,(85,106,113),-.65,.43,.80,.91)
        lay(abs(y-83)-1,(180,192,190),.42,.32,.80)
    # A quiet, periodic brushing pattern. Neither light nor AO is baked into the colour.
    brush_x=x*2 if row==3 else x  # weld is exactly periodic over a half-width collar
    grain=(.45*np.sin(2*np.pi*(y*19/96+brush_x/512))+
           .35*np.sin(2*np.pi*(y*41/96-brush_x*3/512))+
           .16*np.sin(2*np.pi*(brush_x*47/512+y*13/96)))
    rgb+=grain[...,None]*(1.1 if row==0 else 2.8)
    rough+=grain*(.008 if row==0 else .024)
    dhx=(np.roll(h,-1,1)-np.roll(h,1,1))*.5
    dhy=np.gradient(h,axis=0)
    n=np.stack((-dhx,-dhy,np.ones_like(h)),axis=2); n/=np.linalg.norm(n,axis=2,keepdims=True)
    return [encode(rgb),encode((n*.5+.5)*255),encode(np.stack((ao,rough,metal),axis=2)*255)]
def main():
    rows=[assembly(i) for i in range(4)]
    for j,key in enumerate(('base_color','normal','orm')):
        # Independently extrude each edge, not the neighbouring row. Keep U periodic.
        a=np.concatenate([np.pad(row[j],((16,16),(0,0),(0,0)),mode='edge') for row in rows])
        Image.fromarray(a).save(OUT/(key+'.png'),compress_level=9)
if __name__=='__main__': main()
