"""Original Waldplanet brush masters. Run with Python, Pillow and numpy.
3 m square, 512 texels, raw linear RGBA8: value / warmth / height / roughness.
No alpha blending. Each motif is stamped on a torus, then box integrated.
Use --preview <path.png> to inspect illustrative swatches, not in-game lighting.
"""
import argparse
from math import cos, sin, tau, pi
from pathlib import Path
from random import Random

import numpy as np
from PIL import Image, ImageDraw

SIDE, AA = 512, 3
ROOT = Path(__file__).resolve().parents[3]
# Order is the GPU array contract. RGB here is only for the contact sheet.
PAINT = [
    ("grass", 218, (134, 166, 71)), ("litter", 213, (141, 116, 72)),
    ("moss", 232, (102, 144, 68)), ("soil", 223, (191, 138, 82)),
    ("clay", 203, (181, 111, 77)), ("gravel", 200, (160, 148, 127)),
    ("rock", 193, (142, 144, 131)), ("sand", 221, (205, 176, 128)),
    ("mud", 180, (127, 100, 75)), ("drift", 207, (123, 108, 73)),
]

# Local brush coordinates. Midrib, folded blade, pointed birch leaf, ragged
# gouache stroke, crescent, shale vein and split reed are independent shapes.
BLADE = [(0,0), (.22,-.65), (.52,-.72), (.81,-.15), (1,.84),
         (.68,.21), (.43,.18), (.18,.63)]
LEAF = [(0,0), (.08,-.55), (.28,-.94), (.47,-.82), (.48,-1.02),
        (.76,-.55), (1,-.38), (.84,-.06), (.68,.55), (.48,.60),
        (.47,.76), (.23,.70), (.10,.49)]
RIB = [(-.19,.02), (.14,-.12), (.54,-.22), (.86,-.33), (.43,-.06), (0,.12)]
SWIPE = [(-1,-.16), (-.67,-.79), (-.24,-.96), (.51,-.71),
         (.43,-.52), (1,.09), (.32,.48), (.56,.58), (-.19,.86), (-.84,.49)]
CURVE = [(-1,.35), (-.68,-.46), (-.31,-.85), (.21,-.79),
         (.74,-.32), (1,.09), (.28,-.40), (-.28,-.36), (-.67,-.10)]
VEIN = [(-1,.65), (-.53,-.42), (-.21,-.27), (.31,-.92), (.44,-.46),
        (1,-.09), (.43,.14), (.28,-.39), (-.16,.41), (-.49,.07)]
REED = [(-1,-.6), (-.79,-.23), (-.93,-1), (.99,-.48),
        (.83,.06), (1,.62), (-.74,.94)]


def render(kind, rough):
    rng = Random("e257/" + kind)
    u = rng.uniform
    image = Image.new("RGBA", (SIDE*AA,)*2, (128, 128, 128, rough))
    brush = ImageDraw.Draw(image)

    def sites(count):
        for _ in range(count):
            yield u(0, SIDE), u(0, SIDE)

    def dab(shape, x, y, a, w, h, light, tint=0, relief=0, sheen=0):
        c, s = cos(a), sin(a)
        pts = [(round(AA*(x+c*w*i-s*h*j)), round(AA*(y+s*w*i+c*h*j)))
               for i, j in shape]
        colour = (round(128+light), round(128+tint), round(128+relief), round(rough+sheen))
        size = SIDE*AA
        xx, yy = zip(*pts)
        for dx in range(-(max(xx)//size), -(min(xx)//size)+1):
            for dy in range(-(max(yy)//size), -(min(yy)//size)+1):
                brush.polygon([(i+size*dx, j+size*dy) for i, j in pts], fill=colour)

    def pebble(x, y, radius, contrast, smooth=False):
        a = u(-pi, pi)
        h = radius*u(.5, .95)
        angles = [tau*(i+u(-.22,.22))/8 for i in range(8)]
        hull = [(cos(t)*u(.81,1.08),sin(t)*u(.83,1.07)) for t in angles]
        v, t = u(-12,23)*contrast, u(-28,19)
        dab(hull,x,y,a,radius*1.14,h*1.19,-34*contrast,-7,-13,7)
        dab(hull,x,y,a,radius,h,v-11*contrast,t,8,-4)
        dab(hull,x,y,a,radius*.84,h*.77,v+4*contrast,t,26,-11)
        if not smooth:
            dab(hull[2:6]+[(0,-.06)],x,y,a,radius*.80,h*.73,v+17*contrast,t+4,25,-9)
        else:
            dab(CURVE,x,y,a,radius*.67,h*.84,v+16*contrast,t+8,26,-15)

    # Short scumbled marks over a broader, broken midtone wash.
    for count, size, lum in [(410, 31, 10), (1330, 10, 14), (2600, 3, 18)]:
        for x,y in sites(count):
            flow = .52*sin(tau*y/SIDE)+.37*cos(tau*x/SIDE)
            a = flow+u(-.35,.35) if kind in ("mud","sand","clay") else u(0,pi)
            w = size*u(.32,1.45)
            dab(SWIPE,x,y,a,w,w*u(.18,.71),u(-lum,lum),u(-10,10),u(-6,6),u(-6,6))

    if kind == "grass":
        for x,y in sites(650):
            a = u(-pi,pi)
            v = u(-25,13)
            for i in range(rng.randint(3,8)):
                b = a+u(-1,1)
                w = u(6,19)
                xx, yy = x+u(-7,7),y+u(-7,7)
                dab(BLADE,xx,yy,b,w,w*.27,v-9,-8,-7,4)
                dab(BLADE,xx,yy,b+.06,w,w*.21,v+u(6,27),u(-12,25),14,-8)
    if kind in ("litter","drift"):
        for x,y in sites(350 if kind=="litter" else 590):
            a = u(-pi,pi)
            w = u(3,16)
            dab(REED,x,y,a,w,w*.12,u(-37,28),16,10)
            dab(REED,x,y,a,w,w*.045,u(-14,38),22,17)
        for x,y in sites(410 if kind=="litter" else 108):
            a, w, t, v = u(0,tau), u(9,24), u(-22,53), u(-26,22)
            h = w*u(.2,.4)
            dab(LEAF,x,y,a,w,h*1.23,-37,-11,-10)
            dab(LEAF,x,y,a,w,h,v,t,12,-6)
            dab(LEAF[:7],x,y,a,w,h,v+17,t+6,16,-11)
            dab(RIB,x,y,a,w,h,v+29,t-6,21,-4)
    if kind == "moss":
        for x,y in sites(640):
            r = u(4,17)
            dab(SWIPE,x,y,u(0,tau),r,r,-24,-13,-5)
            for i in range(12):
                a, w, v = u(0,tau),u(2,6),u(-20,11)
                xx, yy = x+u(-r,r)*.65,y+u(-r,r)*.65
                dab(SWIPE,xx,yy,a,w,w,v,3,9)
                dab(CURVE,xx,yy,a,w,w,v+26,16,19)
    if kind in ("clay","rock"):
        for x,y in sites(290 if kind=="rock" else 114):
            a = u(-.45,.42) if kind=="rock" else u(0,tau)
            w = u(6,34)
            dab(VEIN,x,y,a,w,w*.22,-24,-8,-23)
            dab(VEIN,x,y+1.6,a,w*.94,w*.17,18,4,9,-3)
    if kind in ("sand","mud"):
        for x,y in sites(370 if kind=="sand" else 176):
            a = .52*sin(tau*y/SIDE)+.37*cos(tau*x/SIDE)
            w = u(4,18)
            dab(CURVE,x,y,a,w,w*.35,-15,-4,-7)
            dab(CURVE,x,y+1.6,a,w,w*.28,17,5,8,-7)
    if kind == "rock":
        # Broken planes and mineral inclusions instead of outlined cobbles.
        for x,y in sites(550):
            w = u(2,13)
            dab(SWIPE,x,y,u(-.4,.4),w,w*.46,u(-24,28),u(-18,10),u(-12,12))
    scatter = {"soil":(230,7), "clay":(89,5), "gravel":(1900,13),
               "sand":(122,3), "mud":(142,6), "drift":(102,6)}
    if kind in scatter:
        count, largest = scatter[kind]
        for x,y in sites(count):
            pebble(x,y,1.4+(largest-1.4)*rng.random()**1.8,1,kind in ("mud","gravel"))
    # Downsample each channel independently. A is data, never opacity.
    hi = np.asarray(image).reshape(SIDE,AA,SIDE,AA,4)
    return np.rint(hi.mean(axis=(1,3))).astype(np.uint8)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preview", type=Path)
    args = parser.parse_args()
    out = ROOT/"assets/studio/ground/detail.bin"
    out.parent.mkdir(parents=True, exist_ok=True)
    data = np.stack([render(kind, rough) for kind, rough, _ in PAINT])
    assert data.shape == (10,SIDE,SIDE,4)
    out.write_bytes(data.tobytes())
    if args.preview:
        sheet = Image.new("RGB",(5*256,2*256))
        for i, (_, _, rgb) in enumerate(PAINT):
            v, t, _, _ = data[i].astype(float).transpose(2,0,1)
            light = v[...,None]/128 + (t[...,None]-128)/128*[.55,.03,-.52]
            swatch = np.clip(np.sqrt(np.maximum(light,0))*rgb,0,255).astype(np.uint8)
            sheet.paste(Image.fromarray(swatch[:256,:256]), (256*(i%5),256*(i//5)))
        sheet.save(args.preview)


if __name__ == "__main__":
    main()
