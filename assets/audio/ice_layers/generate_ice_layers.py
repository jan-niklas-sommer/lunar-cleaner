#!/usr/bin/env python3
"""Original, non-musical E110 ice-contact and forest SFX (CC0-1.0).
Deterministic pure-stdlib Fourier-shaped noise and short modal transients;
no sampled sound, recordings, voices, music or third-party assets. 48k mono.
"""
import argparse
import cmath
import hashlib
import json
import math
import random
import struct
import wave
from pathlib import Path

RATE=48000
TAU=math.tau
ROOT=Path(__file__).resolve().parents[2]/"assets"/"audio"/"ice_layers"

def rng(name):return random.Random(int.from_bytes(hashlib.sha256(name.encode()).digest()[:8],"little"))
def rms(a):return math.sqrt(sum(x*x for x in a)/len(a))
def db(a):return 20*math.log10(max(a,1e-12))

def ifft(a):
    """Power-of-two inverse DFT. Hermitian input yields real PCM."""
    n=len(a);j=0
    for i in range(1,n):
        bit=n>>1
        while j&bit:j^=bit;bit>>=1
        j^=bit
        if i<j:a[i],a[j]=a[j],a[i]
    size=2
    while size<=n:
        half=size//2;root=cmath.exp(TAU*1j/size)
        for start in range(0,n,size):
            f=1+0j
            for k in range(start,start+half):
                x=a[k];y=a[k+half]*f
                a[k]=x+y;a[k+half]=x-y;f*=root
        size*=2
    return [v.real/n for v in a]

def band(name,n,center,width):
    """Periodic log-Gaussian spectral band, normalized RMS."""
    r=rng(name);a=[0j]*n
    for i in range(1,n//2):
        f=i*RATE/n
        shape=math.exp(-.5*(math.log2(f/center)/width)**2)/(1+(f/10000)**6)
        phase=r.uniform(0,TAU)
        c=shape*complex(math.cos(phase),math.sin(phase))
        a[i]=c;a[-i]=c.conjugate()
    x=ifft(a);amp=rms(x)
    return [v/amp for v in x]

def finish(x,target_db,loop):
    mean=sum(x)/len(x)
    x=[v-mean for v in x]
    if not loop:
        for i in range(min(round(.004*RATE),len(x)//2)):
            g=.5-.5*math.cos(math.pi*i/max(1,round(.004*RATE)-1))
            x[i]*=g;x[-i-1]*=g
    target=10**(target_db/20)
    gain=min(target/max(rms(x),1e-9),.80/max(abs(v) for v in x))
    return [v*gain for v in x]

def wav(path,x,target=-22,loop=False):
    x=finish(x,target,loop)
    raw=struct.pack("<"+"h"*len(x),*(round(max(-1,min(1,v))*32767) for v in x))
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,RATE,len(x),"NONE","not compressed"));w.writeframes(raw)
    q=[v[0]/32768. for v in struct.iter_unpack("<h",raw)]
    diffrms=rms([a-b for a,b in zip(q[1:],q[:-1])])
    row=dict(file=path.name,seconds=len(q)/RATE,rms_db=round(db(rms(q)),2),peak_db=round(db(max(abs(v) for v in q)),2),
      sha256=hashlib.sha256(path.read_bytes()).hexdigest(),loop=loop)
    if loop: row["seam_delta_over_typical_delta"]=round(abs(q[0]-q[-1])/max(diffrms,1e-9),3)
    return row

# Low/high spectral centers and noise mix, crack duration, inharmonic body
# resonances, decay, gain of brittle transient relative to diffuse fracture.
# Snow's dull impulse, glacier's woody low fracture, crystal's bright glass
# are intended to be distinguishable at matched peak/RMS, not just volumes.
MATS={
 "schnee":(240,1100,.22,.21,[135,384,683],.034,.23),
 "eis":(660,3100,.52,.27,[391,965,2387],.047,.36),
 "gletschereis":(175,2850,.52,.45,[80,184,353,871,2153,3727],.105,.64),
 "blaueis":(500,3500,.54,.32,[522,1305,3170],.073,.45),
 "schwarzeis":(104,620,.23,.41,[58,143,290,682],.115,.55),
 "kristalleis":(980,5400,.70,.47,[1127,2863,4211,6593],.105,.72),
 "uralt_eis":(156,1120,.35,.40,[91,328,721,1767],.079,.54),
 "alien_eis":(620,4870,.65,.41,[434,1373,2929,5197],.085,.47),
}

def contact_loop(key,spec):
    low,high,bright,*_=spec;n=65536
    a=band(key+"/lo",n,low,.86);b=band(key+"/hi",n,high,.74)
    c=band(key+"/moving",n,43,1.3)
    r=rng(key+"/mod")
    phases=[r.uniform(0,TAU) for _ in range(3)]
    result=[]
    for i,(l,h,m) in enumerate(zip(a,b,c)):
        phase=i/n
        slow=.92+.085*math.sin(TAU*phase+phases[0])+.055*math.sin(3*TAU*phase+phases[1])
        gust=max(.5,min(1.4,1+.11*m))
        result.append((l*(1-bright)+h*bright)*slow*gust)
    return result

def transient(key,spec,variant,step=False):
    low,high,bright,duration,modes,decay,res=spec
    r=rng(f"{key}/{'step' if step else 'break'}/{variant}")
    duration=.19+duration*.18 if step else duration
    n=2**math.ceil(math.log2(max(1024,math.ceil(duration*RATE))))
    a=band(f"{key}/{variant}/crack-low/{step}",n,low,.95)
    b=band(f"{key}/{variant}/crack-high/{step}",n,high,.7)
    pulses=3 if key=="gletschereis" else 2 if key in ("schwarzeis","uralt_eis") else 1
    onsets=[0]+sorted(r.uniform(.012,.065) for _ in range(pulses-1))
    phases=[r.uniform(0,TAU) for _ in modes]
    hz=[f*r.uniform(.94,1.055) for f in modes]
    strengths=[(.9/(1+i*.7))*r.uniform(.82,1.14) for i in range(len(hz))]
    mod=[r.uniform(.75,1.25) for _ in onsets]
    data=[]
    for i in range(round(duration*RATE)):
        t=i/RATE;body=0
        for onset,m in zip(onsets,mod):
            if t<onset:continue
            u=t-onset
            attack=(1-math.exp(-u/(.0036 if key=="schnee" else .0007)))
            # Dull snow crunch/ground compress vs short brittle cracks.
            broad_decay=(.044 if key=="schnee" else .027)*(1.55 if step else 1)
            noise=attack*math.exp(-u/broad_decay)*(a[i]*(1-bright)+b[i]*bright)
            resonant=0
            for j,(f,p,g) in enumerate(zip(hz,phases,strengths)):
                damp=decay*(.75+j*.09)*(0.47 if step else 1)
                # Independent irregular modal decays, not musical notes.
                resonant+=g*math.sin(TAU*f*u+p)*math.exp(-u/damp)
            body+=m*(noise+attack*res*resonant*(.45 if step else .9))
        # Fade exact last 35ms to avoid truncated ringing/clicks.
        tail=min(1.,(duration-t)/.035)
        data.append(body*max(0.,tail))
    return data

def forest_wind():
    n=131072
    a=band("forest/sway",n,260,.92);b=band("forest/leaves",n,1700,1.08);c=band("forest/fine",n,4500,.72)
    mod=band("forest/eddies",n,9.0,1.0)
    return [(.73*l+.27*h+.09*f)*(0.73+.16*math.sin(TAU*i/n)+.12*math.sin(TAU*3*i/n+1.6)+.08*max(-2,min(2,m)))
            for i,(l,h,f,m) in enumerate(zip(a,b,c,mod))]
def nature_call(which):
    # Short irregular air/insect-like chirplets, no melody or rhythmic loop.
    r=rng(f"forest/call/{which}");d=.42+r.uniform(0,.15)
    n=32768;a=band(f"forest/rustle/{which}",n,3600,.85)
    starts=[.025,.11+r.uniform(0,.035),.27+r.uniform(-.02,.045)]
    params=[(r.uniform(1550,2850),r.uniform(2200,4300),r.uniform(.021,.048)) for _ in starts]
    data=[]
    for i in range(round(d*RATE)):
        t=i/RATE;x=0.
        for start,(f0,f1,width) in zip(starts,params):
            u=t-start
            if u<0 or u>width*4:continue
            env=(1-math.exp(-u/.004))*math.exp(-u/width)
            phase=TAU*(f1*u+(f0-f1)*.025*(1-math.exp(-u/.025)))
            x+=env*(.54*math.sin(phase)+.15*math.sin(phase*1.77)+.25*a[i])
        data.append(x*min(1,(d-t)/.035))
    return data

def make(out):
    out.mkdir(parents=True,exist_ok=True);rows=[]
    for key,spec in MATS.items():
        rows.append(wav(out/f"contact_{key}.wav",contact_loop(key,spec),-24,True))
        for variant in range(3):
            rows.append(wav(out/f"break_{key}_{variant}.wav",transient(key,spec,variant),-21,False))
        rows.append(wav(out/f"step_{key}.wav",transient(key,spec,0,True),-24,False))
        print(key,"contact, 3 break variants, step",flush=True)
    rows.append(wav(out/"forest_wind.wav",forest_wind(),-27,True))
    for k in range(3):rows.append(wav(out/f"forest_call_{k}.wav",nature_call(k),-28,False))
    # Canonical text bytes survive Git autocrlf on Windows. The WAV hashes
    # remain exact binary hashes, with no normalization.
    source=Path(__file__).read_bytes().replace(b"\r\n", b"\n")
    meta={"license":"CC0-1.0","creator":"Eisplanet original procedural sound design","source":"assets/audio/ice_layers/generate_ice_layers.py","generator_sha256":hashlib.sha256(source).hexdigest(),"generator_hash_encoding":"UTF-8 LF",
      "sample_rate_hz":RATE,"channels":1,"bits":16,"assets":rows}
    (out/"manifest.json").write_text(json.dumps(meta,indent=2)+"\n",encoding="utf-8",newline="\n")
    print(f"{len(rows)} WAVs; RMS {min(r['rms_db'] for r in rows):.2f}..{max(r['rms_db'] for r in rows):.2f}dBFS; peak max {max(r['peak_db'] for r in rows):.2f}dBFS")

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--out",type=Path,default=Path(__file__).resolve().parent);args=p.parse_args()
    make(args.out)
