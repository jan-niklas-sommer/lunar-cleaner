#!/usr/bin/env python3
"""Compact native mixer excerpt for a playback/listening tool.

Copies the real captured 44.1-kHz stereo PCM frames unchanged, from the
first confirmed material contact in the measured action. No music, source
asset substitution, resampling, normalization, or synthetic accompaniment.
Original full capture and native receipt log stay alongside it.
"""
import argparse
from datetime import datetime
import math
from pathlib import Path
import re
import wave

def stamp(s):
    return datetime.fromisoformat(s.replace("Z","+00:00"))

def capture_time(log, marker):
    line=next((x for x in log.splitlines() if marker in x),None)
    if not line:
        raise ValueError(f"No actual {marker} in native log")
    found=re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)",line)
    if not found:raise ValueError(f"No UTC timestamp for {marker}")
    return stamp(found.group())

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case",type=Path,help="actual review_e110.ps1 run directory with WAV/logs")
    parser.add_argument("output",type=Path)
    parser.add_argument("--seconds",type=float,default=1.6)
    args=parser.parse_args()
    if args.output.exists():raise FileExistsError("new excerpt only")
    if not math.isfinite(args.seconds) or not .8<=args.seconds<=4:
        raise ValueError("use .8–4 seconds")
    cap=(args.case/"capture.out.log").read_text(encoding="utf-8-sig",errors="replace")
    game=(args.case/"game.analysis.log").read_text(encoding="utf-8-sig",errors="replace")
    stream=re.search(r"GAME_CAPTURE START pid=\d+ utc=(\S+)",cap)
    if not stream or "GAME_CAPTURE END " not in cap:raise ValueError("no complete exact-process capture")
    start=stamp(stream.group(1))
    first=capture_time(game,"ICE_REVIEW_ACTUAL_CONTACT" if "ICE_REVIEW_ACTUAL_CONTACT" in game else "ICE_MIX_RECEIPT")
    begin=capture_time(game,"ICE_REVIEW_ACTUAL_BEGIN")
    end=capture_time(game,"ICE_REVIEW_ACTUAL_END")
    good=re.search(r"ICE_REVIEW_RESULT material=(schnee|gletschereis|kristalleis) contacts=[1-9]\d* .*break_sink=true contact_sink=true",game)
    if not good or "ICE_REVIEW_FAILED" in game or "ICE_MIX_FAILED" in game:
        raise ValueError("no actual confirmed material and sink proof")
    with wave.open(str(args.case/"game-live.wav"),"rb") as wav:
        if (wav.getnchannels(),wav.getsampwidth(),wav.getframerate(),wav.getcomptype())!=(2,2,44100,"NONE"):
            raise ValueError("expected exact game native stereo PCM")
        rate=wav.getframerate();n=wav.getnframes()
        pos=round(((first-start).total_seconds()-.09)*rate)
        count=round(args.seconds*rate)
        low=round((begin-start).total_seconds()*rate)
        high=round((end-start).total_seconds()*rate)
        pos=max(0,low,pos)
        if pos+count>min(high,n):
            pos=min(high,n)-count
        if pos<max(0,low) or pos+count>n:
            raise ValueError("the real capture does not contain requested active excerpt")
        wav.setpos(pos);raw=wav.readframes(count)
    if not any(raw):raise ValueError("captured excerpt is silent")
    with args.output.open("xb") as file:
        with wave.open(file,"wb") as w:
            w.setparams((2,2,44100,count,"NONE","not compressed"))
            w.writeframes(raw)
    print(f"Copied unchanged {good.group(1)} native stereo PCM, {count/rate:.3f}s @ source frame {pos}, {len(raw)} bytes; no subjective claim.")

if __name__=="__main__":main()

