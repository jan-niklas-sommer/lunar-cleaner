#!/usr/bin/env python3
"""E180 original, non-musical acoustic beds; deterministic circular DSP.
No recordings, sample libraries, synthesis of music or external downloads.
Two already licensed project wind textures are reused without modifying them.
"""
import argparse, hashlib, json, math, wave
from pathlib import Path
import numpy as np

RATE=48000
ROOT=Path(__file__).resolve().parents[3]
OUT=ROOT/"assets/studio/ambience"
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def db(x): return round(20*math.log10(max(float(x),1e-12)),3)
def rms(x): return float(np.sqrt(np.mean(np.asarray(x,dtype=np.float64)**2)))
def normal(x): return (x-x.mean())/max(rms(x),1e-12)
def load(rel):
    p=ROOT/"assets"/rel
    with wave.open(str(p),"rb") as w:
        assert (w.getframerate(),w.getnchannels(),w.getsampwidth())==(RATE,1,2),rel
        return np.frombuffer(w.readframes(w.getnframes()),dtype="<i2").astype(np.float64)/32768
def spectral(seed,n,lo,hi,tilt=0):
    """Circular filtered Gaussian noise: no hard sample cuts, no repeated short buffer."""
    rng=np.random.default_rng(seed)
    f=np.fft.rfftfreq(n,1/RATE)
    # Butterworth-style magnitude with zero DC; independent random phase.
    s=(f/np.maximum(f,lo))**2 / np.sqrt(1+(f/hi)**6)
    if tilt: s*=np.maximum(f/180,1e-2)**tilt
    s[0]=0
    return normal(np.fft.irfft(np.fft.rfft(rng.standard_normal(n))*s,n))
def slow(seed,n,hi,amt=.36):
    x=spectral(seed,n,.075,hi,-.25)
    return 1+amt*np.tanh(x*.76)
def project_texture(rel,n,lo,hi):
    x=load(rel)
    assert n%len(x)==0,rel
    f=np.fft.rfftfreq(len(x),1/RATE)
    # Periodic filtering mitigates source's short wrap, retains its texture.
    h=(f/np.maximum(f,lo))**2/np.sqrt(1+(f/hi)**8)
    return np.tile(normal(np.fft.irfft(np.fft.rfft(x)*h,len(x))),n//len(x))
def cyclic_impulses(seed,n,count,lo,hi):
    r=np.random.default_rng(seed); y=np.zeros(n)
    for k in range(count):
        dur=r.uniform(.09,.54); m=round(dur*RATE)
        t=np.arange(m)/RATE
        z=spectral(seed+101+k,m,lo,hi)
        env=np.sin(np.pi*t/dur)**2*np.exp(-t/(dur*.65))
        ix=(r.integers(0,n)+np.arange(m))%n
        y[ix]+=z*env*r.uniform(.035,.22)
    return y
def ice():
    n=RATE*18
    base=.61*spectral(120,n,62,440,-.22)+.27*spectral(121,n,215,2300,-.24)
    breath=.14*spectral(122,n,1450,5800,-.25)*slow(126,n,.43,.70)
    existing=.18*project_texture("audio/world/wind.wav",n,125,1550)*slow(124,n,.28,.60)
    return (base+breath+existing)*slow(123,n,.41,.42)+cyclic_impulses(128,n,8,450,1900)
def hangar():
    n=RATE*16
    air=.66*spectral(513,n,28,185,-.19)+.23*spectral(514,n,100,430,-.18)
    # Diffuse duct flow and a distant irregular broadband resonance, not a tone.
    duct=.18*spectral(515,n,76,290,-.03)*slow(516,n,.7,.25)
    roof=.08*spectral(517,n,310,900,-.2)*slow(518,n,.34,.57)
    return (air+duct+roof)*slow(519,n,.38,.20)+cyclic_impulses(520,n,4,125,420)
def forest():
    n=7*len(load("audio/ice_layers/forest_wind.wav"))
    canopy=.42*spectral(817,n,86,530,-.24)
    leaves=.45*spectral(818,n,480,3100,-.16)*slow(819,n,.63,.40)
    twigs=.10*spectral(820,n,1780,6300,-.10)*slow(821,n,1.30,.65)
    original=.17*project_texture("audio/ice_layers/forest_wind.wav",n,185,4200)*slow(822,n,.34,.64)
    return (canopy+leaves+twigs+original)*slow(823,n,.41,.35)+cyclic_impulses(824,n,15,640,4200)
def storm():
    n=RATE*22
    pressure=.52*spectral(910,n,36,350,-.25)*slow(911,n,.53,.42)
    shear=.32*spectral(912,n,180,1850,-.19)*slow(913,n,.88,.62)
    grains=.25*spectral(914,n,980,6500,-.05)*slow(915,n,2.1,.64)
    return (pressure+shear+grains)*slow(916,n,.48,.54)+cyclic_impulses(917,n,36,970,6100)
def save(p,x,rms_db):
    x=normal(x)*10**(rms_db/20)
    # Natural bounded crest; conservative soft saturation, no limiter pumping.
    x=.78*np.tanh(x/.78)
    # Pick a low-derivative start in first 0.1s, not a faded or silent seam.
    d=np.abs(np.diff(x,prepend=x[-1]))
    candidates=np.arange(128, min(len(x)-128,4800))
    score=d[candidates]+.35*(d[candidates-1]+d[candidates+1])
    i=int(candidates[np.argmin(score)]);x=np.roll(x,-i)
    q=np.round(x*32767).astype("<i2")
    with wave.open(str(p),"wb") as w:
        w.setparams((1,2,RATE,len(q),"NONE","not compressed"));w.writeframes(q.tobytes())
    z=q.astype(np.float64)/32768
    deltas=np.abs(np.diff(z))
    return dict(file=p.name,frames=len(q),seconds=len(q)/RATE,loop_start_frame=0,loop_end_frame=len(q),
                rms_dbFS=db(rms(z)),peak_dbFS=db(np.max(np.abs(z))),
                seam_absolute_delta=float(abs(z[0]-z[-1])),
                seam_delta_percentile=float(100*np.mean(deltas<=abs(z[0]-z[-1]))),
                nonzero_samples=int(np.count_nonzero(q)),sha256=sha(p))
def main():
    a=argparse.ArgumentParser(description=__doc__);a.add_argument("--out",type=Path,default=OUT);args=a.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    specs=[("ice_wind.wav",ice,-18.0),("hangar_air.wav",hangar,-20.4),
           ("released_forest.wav",forest,-17.2),("ice_storm.wav",storm,-14.5)]
    rows=[save(args.out/k,f(),l) for k,f,l in specs]
    sources=["audio/world/wind.wav","audio/ice_layers/forest_wind.wav"]+[f"audio/ice_layers/forest_call_{i}.wav" for i in range(3)]
    result={"schema":1,"license":"CC0-1.0, insofar as own project-generated rights exist",
            "source":"tools/studio/ambience/generate.py","generator_sha256":sha(Path(__file__)),
            "sample_rate_hz":RATE,"channels":1,"bits":16,"numpy":np.__version__,
            "project_sources":[{"asset":k,"sha256":sha(ROOT/"assets"/k)} for k in sources],
            "layers":rows}
    (args.out/"manifest.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print(json.dumps(result,indent=2))
if __name__=="__main__":main()
