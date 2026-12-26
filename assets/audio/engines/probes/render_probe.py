"""Offline-Mischhorprobe aus den ORIGINAL-Firing-Order-WAVs.
Kein Mitschnitt des laufenden Spiels, keine Menschliche Hörabnahme.
python assets/audio/engines/probes/render_probe.py [--source /pfad/engines]
Die gleichen Last-/Schub-/Kabinenebenen und ein definierter Laufweg;
lineare Interpolation und Pegelbudget wie im Spiel. Standardbibliothek only.
"""
import argparse, array, math, sys, time, wave
from pathlib import Path
ROOT=Path(__file__).parent
parser=argparse.ArgumentParser()
parser.add_argument("--source",type=Path,default=ROOT.parent)
arg=parser.parse_args()
RATE=48000
T=7.0
PROFILES=[
    ("road","g_klasse",720,2600,1900,5200),
    ("road","unimog",650,1550,1150,2700),
    ("air","cessna",730,2250,1750,2700),
    ("air","hovercraft",1450,3800,2400,4600),
    ("plasma","raumschiff",850,3550,1250,4000),
]
def read(f):
    with wave.open(str(f),"rb") as w:
        if w.getsampwidth()!=2 or w.getnchannels()!=1 or w.getframerate()!=RATE:
            raise ValueError(f"{f}: erwartete Mono PCM16 / 48kHz")
        x=array.array("h");x.frombytes(w.readframes(w.getnframes()))
    if sys.byteorder!="little":x.byteswap()
    return [v/32768 for v in x]
cache={}
def sample(path,phase):
    clip=cache.get(path)
    if clip is None:clip=cache[path]=read(path)
    i=int(phase)%len(clip);frac=phase-math.floor(phase)
    return clip[i]*(1-frac)+clip[(i+1)%len(clip)]*frac
def profile_paths(prof):
    family,key,*_=prof
    layers=["hover","flight"] if key=="raumschiff" else ["idle","load","coast"]
    return {(layer,p):arg.source/family/f"{key}_{layer}_{p}.wav" for layer in layers for p in ["outside","cabin"]}
def clamp(x,a,b):return max(a,min(b,x))
def mix_scene(name,profiles,full=False):
    tracks=[(p,profile_paths(p),{},0.,0.,p[2],.18,0.) for p in profiles]
    left=[];right=[];start=time.perf_counter()
    for i in range(round(T*RATE)):
        t=i/RATE;voices=[]
        for j,(p,paths,phase,flight,cabin,rpm,load,gear) in enumerate(tracks):
            _,key,idle,load_ref,coast_ref,redline=p
            throttle=(0.45 if t<1.6 else 0.88 if t<3.6 else 0.12 if t<5.2 else 0.53)
            velocity=clamp(.24+(.17 if t>=1.6 else 0.)-(.10 if t>=3.6 else 0.)+j*.025,0,1)
            if key in ["g_klasse","unimog"]:
                limits=[.24,.43,.63,.84,1.08];gear=int(gear)
                if gear<4 and velocity>limits[gear]*.91:gear+=1
                if gear>0 and velocity<limits[gear-1]*.68:gear-=1
                frac=max(velocity/limits[gear],throttle*.32)
            elif key=="raumschiff":frac=.14+throttle*.55+velocity*.3
            else:frac=throttle*.82+velocity*.42
            target=idle+(redline-idle)*min(1,frac)
            rpm+=(target-rpm)*(5.5/RATE);load+=(throttle-load)*(5/RATE)
            # Einsteigen in die Kabine, und räumliche Vorbeifahrt des Partners.
            cabin+=((1. if j==0 and 4.2<t<6.2 else 0.)-cabin)*(7/RATE)
            flight+=((1. if key=="raumschiff" and 2.4<t<5.2 else 0.)-flight)*(2.5/RATE)
            dist=math.sqrt((t*14-45+j*14)**2+(8+2*j)**2);radial=((t*14-45+j*14)*14/dist)
            doppler=clamp(343/(343+radial),.85,1.18)
            pan=clamp((t*14-45+j*14)/dist,-1,1)
            # Distanzkurve des Stereo-Sinks, hier als gleichleistungsähnliche Pan.
            atten=min(1.,1/(max(.03,dist*.045)**2))
            if key=="raumschiff":
                layers=[("hover",1-flight,clamp(rpm/1250,.68,1.8)),("flight",flight,clamp(rpm/load_ref,.68,1.8))]
            else:
                idle_w=clamp(1-(rpm-idle)/(redline-idle)*3.5,0,1)*(1-load*.7)
                layers=[("idle",idle_w,clamp(rpm/idle,.65,1.9)),("load",(1-idle_w)*load,clamp(rpm/load_ref,.45,2.4)),
                        ("coast",(1-idle_w)*(1-load),clamp(rpm/coast_ref,.45,2.4))]
            for layer,w,rate in layers:
                for perspective,mix in [("outside",1-cabin),("cabin",cabin)]:
                    if mix*w<0.0001:continue
                    k=(layer,perspective);q=phase.get(k,0.)
                    x=sample(paths[k],q)
                    phase[k]=q+rate*(doppler if perspective=="outside" else 1.)
                    gain=w*mix
                    if perspective=="outside":
                        voices.append((x,gain*atten*math.sqrt((1-pan)*.5),gain*atten*math.sqrt((1+pan)*.5)))
                    else:voices.append((x,gain*.707,gain*.707))
            tracks[j]=(p,paths,phase,flight,cabin,rpm,load,gear)
        total=max(1.,sum(max(gl,gr) for _,gl,gr in voices))
        # Einblenden/Ausblenden und unabhängiges Maschinenbudget.
        gate=min(1.,t/.10,(T-t)/.17)
        left.append(sum(x*gl for x,gl,_ in voices)/total*.80*gate)
        right.append(sum(x*gr for x,_,gr in voices)/total*.80*gate)
    rms=math.sqrt(sum(x*x+y*y for x,y in zip(left,right))/(len(left)*2))
    peak=max(max(map(abs,left)),max(map(abs,right)))
    # Hörvergleich bei gleicher Ziel-RMS, unter sicherer Peakgrenze.
    factor=min(.10/max(rms,1e-8),.88/max(peak,1e-8))
    out=array.array("h",(int(clamp(x*factor,-.99,.99)*32767) for xy in zip(left,right) for x in xy))
    if sys.byteorder!="little":out.byteswap()
    with wave.open(str(ROOT/f"{name}.wav"),"wb") as w:
        w.setnchannels(2);w.setframerate(RATE);w.setsampwidth(2);w.writeframes(out.tobytes())
    return f"{name}: {len(left)/RATE:.2f} s, RMS={rms*factor:.4f}, Peak={peak*factor:.4f}, Python-Render {time.perf_counter()-start:.2f} s"
if __name__=="__main__":
    lines=[mix_scene(p[1],[p]) for p in PROFILES]
    lines.append(mix_scene("volle_szene",PROFILES,True))
    text="Offline-Hörproben (nicht Spielmitschnitt, synthetische Fahrkurven)\n"+"\n".join(lines)+"\n"
    (ROOT/"MESSWERTE.txt").write_text(text,encoding="utf-8")
    print(text)
