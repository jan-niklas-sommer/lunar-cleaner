"""Draw E96 actual CPU column cross-sections, no external package or GPU.
Usage: python tools/strata_section_image.py e96-strata-review output.png
Each vertical band is the quantized thickness the depth store uses. Tiny layers
that are subpixel are *not* exaggerated in the plot; the occupancy strip below
each panel marks their presence separately.
"""
import csv
import math
import struct
import sys
import zlib
from pathlib import Path

src, dst = map(Path, sys.argv[1:3])
files = sorted(src.glob("seed-*-section.tsv"))
if not files:
    raise SystemExit("No actual E96 section files")
keys = ["snow_mm","ice_mm","glacier_mm","blue_mm","black_mm","crystal_mm","ancient_mm","alien_mm"]
colors = [(233,246,255),(145,208,225),(91,159,195),(58,101,197),(36,43,69),(64,242,242),(183,106,210),(121,240,126)]
names = ["SNOW","ICE","GLACIER","BLUE","BLACK","CRYSTAL","ANCIENT","ALIEN"]
sections=[]
for f in files:
    with f.open() as stream:
        samples=list(csv.DictReader(stream,delimiter="\t"))
    samples=[(float(v["distance_m"]),int(v["hex"]),float(v["ground_m"]),[int(v[k]) for k in keys]) for v in samples]
    sections.append((str(f.stem).split("-")[1],samples))
low=math.floor(min(0,min(s[2] for _, ss in sections for s in ss))/5)*5
high=math.ceil(max(0,max(s[2]+sum(s[3])/1000 for _,ss in sections for s in ss))/5)*5
if len(sys.argv)==5:
    low, high = map(int,sys.argv[3:5])
    assert low<=min(s[2] for _,ss in sections for s in ss) and high>=max(s[2]+sum(s[3])/1000 for _,ss in sections for s in ss)
if high==low: high+=5
W=908; panel=212; H=35+panel*len(sections)+24
buf=bytearray(bytes((12,21,33))*W*H)
def px(x,y,c):
    if 0<=x<W and 0<=y<H:
        j=(int(y)*W+int(x))*3
        buf[j:j+3]=bytes(c)
def line(x,y,a,b,c):
    x,y,a,b=map(round,(x,y,a,b)); d,e=abs(a-x),-abs(b-y)
    sx,sy=(1 if x<a else -1),(1 if y<b else -1)
    err=d+e
    while True:
        px(x,y,c)
        if x==a and y==b:break
        q=2*err
        if q>=e:err+=e;x+=sx
        if q<=d:err+=d;y+=sy
glyph=dict(zip("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-./:",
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
                if row&(1<<(4-i)):
                    for dy in range(size):
                        for dx in range(size):px(x+i*size+dx,y+j*size+dy,c)
        x+=6*size
for i,(c,name) in enumerate(zip(colors,names)):
    x=8+i*111
    for xx in range(9):
        for yy in range(8):px(x+xx,10+yy,c)
    text(x+13,11,name,size=1)
text(8,24,"HEIGHT M - COMMON SCALE / EXACT LAYERS AND PRESENCE",size=1)
for k,(seed,ss) in enumerate(sections):
    x0=40; y0=35+k*panel+16; pw=W-x0-12; ph=140
    length=ss[-1][0]
    def y(h):return round(y0+(high-h)/(high-low)*ph)
    def x(d):return round(x0+d/length*(pw-1))
    for tick in range(low,high+1,5):
        yy=y(tick);line(x0,yy,x0+pw-1,yy,(48,66,85))
        text(4,yy-2,str(tick),size=1)
    text(x0,y0-13,"SEED "+seed,size=1);text(x0+pw-85,y0-13,"DISTANCE M",size=1)
    # colour the row indicating the 40m starter cap and its transition range
    line(x0,y0+ph+2,x(40),y0+ph+2,(209,240,255))
    line(x(40),y0+ph+2,x(100),y0+ph+2,(225,171,87))
    present_edges=[]
    last_hex=ss[0][1]
    for d,hid,ground,layers in ss:
        if hid!=last_hex:
            present_edges.append((d,hid));last_hex=hid
    for d,hid in present_edges:
        xx=x(d)
        for yy in range(y0,y0+ph+1,4):px(xx,yy,(111,137,156))
        line(xx,y0-3,xx,y0,(174,196,210))
    # nearest measured column, no interpolation between deposition steps
    for xx in range(x0,x0+pw):
        i=round((xx-x0)/(pw-1)*(len(ss)-1))
        d,hid,ground,layers=ss[i]
        bottom=y(ground)
        for yy in range(bottom,y0+ph+1):px(xx,yy,(32,43,52))
        z=ground
        for j in reversed(range(8)):
            z2=z+layers[j]/1000
            for yy in range(y(z2),y(z)):px(xx,yy,colors[j])
            z=z2
        px(xx,y(ground),(78,92,98));px(xx,y(z),(228,236,237))
        # eight separate one-pixel presence ribbons with actual binary support
        for j,mm in enumerate(layers):
            if mm:
                for yy in range(3):px(xx,y0+ph+8+4*j+yy,colors[j])
    for d,hid in present_edges:
        xx=x(d)
        line(xx,y0+ph+6,xx,y0+ph+40,(141,159,175))
    for d in range(0,int(length)+1,100):
        xx=x(d);line(xx,y0+ph+42,xx,y0+ph+44,(196,210,220))
        text(xx-5,y0+ph+46,str(d),size=1)
    text(4,y0+ph+13,"P",size=1)
text(8,H-11,"CAP 0-40 M / TRANSITION 40-100 M / DASHED HEX CHANGES / PRESENCE STRIPS",size=1)
def chunk(t,b):return struct.pack(">I",len(b))+t+b+struct.pack(">I",zlib.crc32(t+b)&0xffffffff)
scan=b"".join(b"\0"+buf[y*W*3:(y+1)*W*3] for y in range(H))
dst.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">2I5B",W,H,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(scan,9))+chunk(b"IEND",b""))
