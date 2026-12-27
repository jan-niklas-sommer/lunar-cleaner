#!/usr/bin/env python3
"""Audit the actual isolated E110 forest process recording and native logs.

No fabricated data or source WAV playback: duration and gain/position proof
are actual game events, PCM is the exact process-only captured live output.
Background ambience need not be silent before thaw or after departure.
"""
import argparse
import math
from pathlib import Path
import re
import struct
import wave
from audit_game_capture import timestamp, inspect_segment


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("wav",type=Path); p.add_argument("capture_log",type=Path); p.add_argument("game_log",type=Path)
    a=p.parse_args()
    cap=a.capture_log.read_text(encoding="utf-8-sig",errors="replace")
    game=a.game_log.read_text(encoding="utf-8-sig",errors="replace")
    start=re.search(r"GAME_CAPTURE START pid=\d+ utc=(\S+)",cap)
    end=re.search(r"GAME_CAPTURE END .*? discontinuities=(\d+)",cap)
    if not start or not end or int(end.group(1))!=0:
        raise ValueError("actual process recording incomplete or discontinuous")
    if "ICE_FOREST_FAILED" in game or "ICE_FOREST_NATIVE_COMPLETE" not in game:
        raise ValueError("native forest proof failed")
    def event(pattern):
        line=next((x for x in game.splitlines() if re.search(pattern,x)),None)
        if line is None: raise ValueError("no actual native marker: "+pattern)
        t=re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)",line)
        if not t: raise ValueError("native event lacks UTC timestamp")
        print(line)
        return (timestamp(t.group())-timestamp(start.group(1))).total_seconds()
    before=event(r"ICE_FOREST_BEFORE grounded=true released_trees_below_threshold=true forest_sinks=0")
    clear=event(r"ICE_FOREST_CLEARED actual_mask_count=[3-9]\d? .*removed_delta_m3=[0-9.]+")
    eligible=event(r"ICE_FOREST_ELIGIBLE grounded=true unseated=true trees=(?:[3-9]|1[012])\b")
    wind=event(r"ICE_FOREST_LIVE_SINK .*forest_wind\.wav .*source_matches_actual_trees=true")
    call=event(r"ICE_FOREST_LIVE_SINK .*forest_call_\d\.wav .*source_matches_actual_trees=true")
    listen=event(r"ICE_FOREST_LISTEN_RESULT .*real_wind_advanced=true real_call_advanced=true call_count=1 .*grounded=true sources_match=true")
    left=event(r"ICE_FOREST_LEFT grounded_destination=true")
    result=event(r"ICE_FOREST_RESULT .*grounded_unseated=true actual_wind=true actual_call=true no_early_forest=true no_stale_forest=true no_extra_mass_or_income=true")
    if not (0.7<before<=clear<=eligible<=wind<call<=listen<=left<result and 3.75<=call-eligible<=7.25 and result-left>=1.9):
        raise ValueError("native event order/timing violates measured forest case")
    with wave.open(str(a.wav),"rb") as wav:
        if (wav.getframerate(),wav.getsampwidth(),wav.getnchannels(),wav.getcomptype())!=(44100,2,2,"NONE"):
            raise ValueError("not exact native 44.1k stereo PCM16")
        rate=wav.getframerate();n=wav.getnframes();data=list(struct.iter_unpack("<hh",wav.readframes(n)))
    if any(max(abs(l),abs(r))>=32767 for l,r in data):raise ValueError("captured mix clipped")
    def segment(t0,t1,label,required=False):
        i=round(rate*t0); j=round(rate*t1)
        if i<0 or j>n or j-i<0.25*rate:raise ValueError("actual recording lacks "+label)
        pcm=data[i:j]
        ok=inspect_segment([l/32768 for l,_ in pcm],[r/32768 for _,r in pcm],rate,label)
        if required and not ok:raise ValueError("actual active forest mix window is empty/clipped: "+label)
    print(f"Full process recording {n/rate:.3f}s: no clipping, no WASAPI discontinuities; UTC alignment approximate.")
    segment(before-0.7,before,"actual frozen forest baseline")
    segment(wind+0.15,min(wind+1.6,call-0.2),"actual active spatial wind mix",True)
    segment(call,max(call+0.6,min(call+1.2,left-0.05)),"actual first nature-call mix",True)
    segment(result-0.65,result,"actual after leaving forest gate")
    print("Actual spatial wind/call sink and PCM evidence; no claim of subjective listening or silent baseline.")

if __name__=="__main__":main()
