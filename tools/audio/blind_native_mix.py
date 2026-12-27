#!/usr/bin/env python3
"""Blind, equal-length comparison of THREE actual game-only PCM recordings.

Input folders are produced by review_e110.ps1; require real contact, live
sink and elapsed tool evidence plus real capture timing. No source-WAV
substitution, synthetic motor, normalization by individual frequency band,
or claim that this script can listen subjectively. Keep the unmodified raw
recordings alongside the blind file; order key is separate.
"""
import argparse
from datetime import datetime
import math
from pathlib import Path
import random
import re
import struct
import wave

def stamp(s):
    return datetime.fromisoformat(s.replace("Z","+00:00"))

def get_case(directory):
    capture=(directory/"capture.out.log").read_text(encoding="utf-8-sig",errors="replace")
    game=(directory/"game.analysis.log").read_text(encoding="utf-8-sig",errors="replace")
    marker=re.search(r"GAME_CAPTURE START pid=\d+ utc=(\S+)",capture)
    if not marker or "GAME_CAPTURE END " not in capture:
        raise ValueError(f"{directory.name}: not a complete exact-process capture")
    start=stamp(marker.group(1))
    def event(tag):
        line=next((x for x in game.splitlines() if tag in x),None)
        if not line:raise ValueError(f"missing {tag}")
        time=re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)",line)
        if not time:raise ValueError(f"{tag}: no timestamp")
        return stamp(time.group())
    begin=event("ICE_REVIEW_ACTUAL_BEGIN")
    end=event("ICE_REVIEW_ACTUAL_END")
    good=re.search(r"ICE_REVIEW_RESULT material=(schnee|gletschereis|kristalleis) contacts=[1-9]\d* .*break_sink=true contact_sink=true",game)
    if not good or "ICE_REVIEW_FAILED" in game or "ICE_MIX_FAILED" in game:
        raise ValueError(f"{directory.name}: native material/mixer proof absent")
    material=good.group(1)
    with wave.open(str(directory/"game-live.wav"),"rb") as wav:
        if (wav.getnchannels(),wav.getsampwidth(),wav.getframerate(),wav.getcomptype())!=(2,2,44100,"NONE"):
            raise ValueError("use unconverted native 44.1 kHz stereo PCM")
        rate=wav.getframerate()
        count=wav.getnframes()
        data=wav.readframes(count)
    i=round((begin-start).total_seconds()*rate)
    j=round((end-start).total_seconds()*rate)
    # First four seconds of the same actual action window for each material.
    length=4*rate
    if i<0 or j>count or j-i<length:
        raise ValueError(f"{directory.name}: actual full action window not recorded")
    section=[[l/32768.,r/32768.] for l,r in struct.iter_unpack("<hh",data[i*4:(i+length)*4])]
    fade=round(.018*rate)
    for k,s in enumerate(section):
        window=min(1.,k/max(1,fade),(length-1-k)/max(1,fade))
        s[0]*=window;s[1]*=window
    rms=math.sqrt(sum(l*l+r*r for l,r in section)/(length*2));peak=max(max(abs(l),abs(r)) for l,r in section)
    if not rms or peak>=32767/32768:
        raise ValueError(f"{directory.name}: silent or clipped native mix")
    return material,section,rms,peak

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    parser.add_argument("cases",nargs=3,type=Path,help="three native review folders, one per material")
    args=parser.parse_args()
    key=args.out.with_suffix(".order.txt")
    if args.out.exists() or key.exists():raise FileExistsError("new blind output required")
    rows=[get_case(d) for d in args.cases]
    if set(m for m,*_ in rows)!={"schnee","gletschereis","kristalleis"}:raise ValueError("need each real material exactly once")
    target=min(10**(-23/20),*(0.89*rms/peak for _,_,rms,peak in rows))
    random.Random(11061226).shuffle(rows)
    with args.out.open("xb") as file:
        with wave.open(file,"wb") as w:
            w.setparams((2,2,44100,0,"NONE","not compressed"))
            for _,section,rms,peak in rows:
                gain=target/rms
                assert gain*peak<=0.89001
                samples=[round(32767*x*gain) for sample in section for x in sample]
                w.writeframes(struct.pack("<"+"h"*len(samples),*samples))
                w.writeframes(bytes(int(.35*44100)*4))
    with key.open("x",encoding="utf-8") as file:
        file.write("\n".join(f"{i+1}: {m}" for i,(m,_,_,_) in enumerate(rows))+"\n")
    print(f"Actual native process PCM blind comparison, equal 4.000s sections, {20*math.log10(target):.2f}dBFS RMS, no frequency alteration.")
    print("Order key separate. Subjective listening not performed by this script.")

if __name__=="__main__":main()

