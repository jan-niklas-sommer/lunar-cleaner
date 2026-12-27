#!/usr/bin/env python3
"""Read only real per-process PCM captures and timestamped native review logs.
Measure levels and spectral distribution of actual mix window. Not a classifier
of material or a subjective listening test. No invented playback, no writes."""
import argparse
from datetime import datetime
import math
from pathlib import Path
import re
import struct
import wave
import cmath

def timestamp(value):
    return datetime.fromisoformat(value.replace("Z","+00:00"))

def db(value):
    return 20*math.log10(max(value,1e-12))

def fft(x):
    a=[complex(v) for v in x]
    n=len(a)
    j=0
    for i in range(1,n):
        bit=n>>1
        while j&bit:
            j^=bit; bit>>=1
        j^=bit
        if i<j:a[i],a[j]=a[j],a[i]
    size=2
    while size<=n:
        half=size//2;root=cmath.exp(-2j*math.pi/size)
        for start in range(0,n,size):
            f=1+0j
            for k in range(start,start+half):
                u=a[k];v=a[k+half]*f
                a[k]=u+v;a[k+half]=u-v;f*=root
        size*=2
    return a[:n//2]

def inspect_segment(left,right,rate,label):
    size=len(left)
    assert size==len(right) and size>0
    squared=sum(x*x+y*y for x,y in zip(left,right))/(size*2)
    peak=max(max(map(abs,left)),max(map(abs,right)))
    nonzero=sum(x!=0 for x in left)+sum(y!=0 for y in right)
    clipped=sum(abs(x)>=32767/32768 for x in left)+sum(abs(x)>=32767/32768 for x in right)
    side=math.sqrt(sum((x-y)**2 for x,y in zip(left,right))/(size*4))
    N=2048
    win=[.5-.5*math.cos(2*math.pi*i/N) for i in range(N)]
    power=[0.]*(N//2)
    for i in range(0,size-N+1,N):
        for channel in (left,right):
            for j,v in enumerate(fft([x*w for x,w in zip(channel[i:i+N],win)])):
                power[j]+=abs(v)**2
    total=sum(power)
    centroid=sum(i*rate/N*v for i,v in enumerate(power))/max(total,1e-20)
    low=sum(v for i,v in enumerate(power) if i*rate/N<500)/max(total,1e-20)
    high=sum(v for i,v in enumerate(power) if i*rate/N>2500)/max(total,1e-20)
    print(f"{label}: {size/rate:.3f}s nonzero={nonzero/(size*2):.2%} RMS={db(math.sqrt(squared)):.2f}dBFS "
          f"peak={db(peak):.2f}dBFS clipped={clipped} stereo-side={db(side):.2f}dBFS "
          f"centroid={centroid:.0f}Hz <500Hz={low:.1%} >2500Hz={high:.1%}")
    return nonzero>0 and clipped==0

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wav",type=Path)
    parser.add_argument("capture_log",type=Path)
    parser.add_argument("game_log",type=Path)
    args=parser.parse_args()
    cap=args.capture_log.read_text(encoding="utf-8-sig",errors="replace")
    game=args.game_log.read_text(encoding="utf-8-sig",errors="replace")
    start=re.search(r"GAME_CAPTURE START pid=\d+ utc=(\S+)",cap)
    end=re.search(r"GAME_CAPTURE END .*? discontinuities=(\d+)",cap)
    if not start or not end:raise ValueError("Incomplete process-only capture metadata")
    def event(tag):
        line=next((x for x in game.splitlines() if tag in x),None)
        if line is None:raise ValueError(f"No {tag} in native game log")
        stamp=re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)",line)
        if stamp is None:raise ValueError("No timestamp for "+tag)
        print(line)
        return timestamp(stamp.group())
    begin=event("ICE_REVIEW_ACTUAL_BEGIN")
    finish=event("ICE_REVIEW_ACTUAL_END")
    if "ICE_REVIEW_ACTUAL_CONTACT" in game:
        event("ICE_REVIEW_ACTUAL_CONTACT")
    else:
        event("ICE_MIX_RECEIPT")
    event("ICE_REVIEW_RESULT")
    if "ICE_REVIEW_FAILED" in game or "ICE_MIX_FAILED" in game:raise ValueError("Native fixture failed")
    start_time=timestamp(start.group(1))
    with wave.open(str(args.wav),"rb") as wav:
        if (wav.getnchannels(),wav.getsampwidth(),wav.getcomptype())!=(2,2,"NONE"):
            raise ValueError("Expected stereo 16-bit native PCM, no conversion")
        rate=wav.getframerate()
        frames=wav.getnframes()
        data=list(struct.iter_unpack("<hh",wav.readframes(frames)))
    left=[x/32768 for x,_ in data];right=[y/32768 for _,y in data]
    i=round((begin-start_time).total_seconds()*rate)
    j=round((finish-start_time).total_seconds()*rate)
    if i<0 or j>frames or j<=i:
        raise ValueError(f"Capture does not contain complete actual action window ({i}..{j} of {frames})")
    print(f"WASAPI native 44.1k/16bit stereo; discontinuities={end.group(1)} "
          "UTC-to-packet alignment approximate: compare action window, not subframe onset.")
    whole=inspect_segment(left,right,rate,"full process mix")
    actual=inspect_segment(left[i:j],right[i:j],rate,"real tool action")
    if i>=rate//2:inspect_segment(left[i-rate//2:i],right[i-rate//2:i],rate,"0.5s before action")
    if frames-j>=rate//2:inspect_segment(left[j:j+rate//2],right[j:j+rate//2],rate,"0.5s after release")
    if not whole or not actual:raise SystemExit("FAIL: no actual nonzero unclipped process mix.")
    print("Objective captured actual action / mix levels verified. No claim of listening quality.")

if __name__=="__main__":main()

