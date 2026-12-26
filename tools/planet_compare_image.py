"""Create an E91 technical seam/route PNG from planet_compare's actual TSVs.
No library installs, no GPU; fixed height scale and identical projection both maps.
Usage: python tools/planet_compare_image.py <probe dir> <output.png>
"""
import csv
import math
import struct
import sys
import zlib
from pathlib import Path

src, dst = map(Path, sys.argv[1:3])
with (src / "near-surface.tsv").open() as f:
    data = list(csv.DictReader(f, delimiter="\t"))
with (src / "route.tsv").open() as f:
    route = list(csv.DictReader(f, delimiter="\t"))
n = int(math.sqrt(len(data)))
assert n*n == len(data)
cols = ("engine_m", "fnl_m")
maps = [[float(v[col]) for v in data] for col in cols]
ids = [int(v["hex"]) for v in data]
W, H = n*4+32, n*2+238
buf = bytearray(bytes((12, 21, 33))*W*H)

def px(x,y,c):
    if 0 <= x < W and 0 <= y < H:
        i = (int(y)*W+int(x))*3
        buf[i:i+3] = bytes(c)

def line(x,y,a,b,c):
    x,y,a,b = map(round,(x,y,a,b))
    d,e = abs(a-x),-abs(b-y)
    sx,sy = (1 if x<a else -1),(1 if y<b else -1)
    err=d+e
    while True:
        px(x,y,c)
        if x==a and y==b: break
        t=err*2
        if t>=e: err+=e; x+=sx
        if t<=d: err+=d; y+=sy

# Tiny fixed headings/ticks make the PNG self-contained, no OS fonts required.
glyph = dict(zip("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-./:",
    ["0e111f1111","1e111e111e","0f1010100f","1e1111111e","1f101e101f","1f101e1010",
    "0f1013110f","11111f1111","1f0404041f","070202120c","11121c1211","101010101f",
    "111b151111","1119151311","0e1111110e","1e111e1010","0e1111150b","1e111e1211",
    "0f100e011e","1f04040404","111111110e","1111110a04","1111151b11","110a040a11",
    "110a040404","1f0204081f","0e1315110e","040c04040e","0e11020c1f","1e0106011e",
    "12121f0202","1f101e011e","0e101e110e","1f02040808","0e110e110e","0e110f010e",
    "00001f0000","0000000004","0102040810","0004000400"]))
def text(x,y,s,c=(228,238,246),size=2):
    for ch in s:
        for j in range(5):
            row=int(glyph.get(ch,"0000000000")[j*2:j*2+2],16)
            for i in range(5):
                if row & (1<<(4-i)):
                    for dy in range(size):
                        for dx in range(size): px(x+i*size+dx,y+j*size+dy,c)
        x+=6*size

def lerp(a,b,t): return tuple(round(x+(y-x)*t) for x,y in zip(a,b))
def color(h,shade):
    # Shared absolute height [-60,+60] m across both maps.
    z=min(1.,max(0.,(h+60)/120))
    c=lerp((32,66,103),(106,161,159),2*z) if z<.5 else lerp((106,161,159),(243,224,171),2*z-1)
    return tuple(min(255,max(0,round(v*shade))) for v in c)

for m,col in enumerate(cols):
    ox=8+m*(2*n+16); oy=28
    a=maps[m]
    text(ox,9,"PLANETENGINE" if m==0 else "FASTNOISE LITE")
    for y in range(n):
        for x in range(n):
            i=y*n+x
            gx=a[y*n+min(x+1,n-1)]-a[y*n+max(x-1,0)]
            gy=a[min(y+1,n-1)*n+x]-a[max(y-1,0)*n+x]
            c=color(a[i],max(.55,min(1.35,1+(gx+gy)*.06)))
            seam=(x>0 and ids[i]!=ids[i-1]) or (y>0 and ids[i]!=ids[i-n])
            for yy in range(2):
                for xx in range(2):
                    px(ox+x*2+xx,oy+y*2+yy,(36,42,49) if seam and (xx==0 or yy==0) else c)
    # horizontal middle camera trace through common edge, shared scale
    line(ox,oy+n,ox+2*n-1,oy+n,(234,244,251))
    text(ox,oy+2*n+7,"180 M / 180 M",size=1)
    for x in range(2*n):
        c=color(-60+120*x/(2*n-1),1)
        for y in range(12): px(ox+x,oy+2*n+19+y,c)
    text(ox,oy+2*n+34,"-60",size=1); text(ox+n-5,oy+2*n+34,"0",size=1)
    text(ox+2*n-23,oy+2*n+34,"60 M",size=1)

ox,oy=44, n*2+92
pw,ph=W-65,H-oy-25
length=float(route[-1]["distance_m"])
def coord(d,h): return ox+float(d)/length*pw,oy+(60-float(h))/120*ph
for h in (-60,-30,0,30,60):
    _,y=coord(0,h); line(ox,y,ox+pw,y,(46,65,84))
    text(8,round(y)-2,str(h),size=1)
switch=next(float(r["distance_m"]) for r in route if r["hex"]!=route[0]["hex"])
x,_=coord(switch,0)
line(x,oy,x,oy+ph,(195,206,214))
text(ox,oy-18,"HEX "+route[0]["hex"],size=1); text(round(x)+4,oy-18,"HEX "+route[-1]["hex"],size=1)
for col,c in zip(cols,((107,211,243),(244,178,89))):
    last=None
    for r in route:
        p=coord(r["distance_m"],r[col])
        if last: line(*last,*p,c)
        last=p
text(ox+10,H-14,"ENGINE",(107,211,243),size=1)
text(ox+75,H-14,"FASTNOISE",(244,178,89),size=1)
text(ox+pw-65,H-14,f"{length:.1f} M",size=1)
def chunk(t,b): return struct.pack(">I",len(b))+t+b+struct.pack(">I",zlib.crc32(t+b)&0xffffffff)
scan=b"".join(b"\0"+buf[y*W*3:(y+1)*W*3] for y in range(H))
dst.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">2I5B",W,H,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(scan,9))+chunk(b"IEND",b""))
