"""E180 environment beds. Four CC0 field-recording collages and circular FFT.
Use the five project WAVs plus the cut-outs documented at the assets.
"""
import sys
import argparse, hashlib, json, math, wave
from pathlib import Path
import numpy as np

RATE=48000
ROOT=Path(__file__).resolve().parents[3]
OUT=ROOT/"assets/studio/ambience"
sys.path.insert(0,str(ROOT/"assets/audio"))
from field_dsp import Library, eq, wrap

library=Library(OUT/"foley")


def air_layer(name,n,cycles,speed,lo,hi,offset=0):
    """Layer independently moving parcels of air. Repeat at a whole number
    of turns per bed without rounding the seven forest cycles' frame count.
    Crossfades occur inside the recording, never through silence.
    """
    take=library[name]
    length=n//cycles
    segment=wrap(take,length,speed,offset,min(.63,.12*length/RATE))
    x=np.interp(np.arange(n)*(cycles*length/n),np.arange(length),segment,period=length)
    return unit_air(eq(x,lo,hi))


def unit_air(x):
    # Soften wind-buffeted microphone peaks before mixing the distant bed.
    return normal(np.tanh(.53*normal(x)))


def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def text_sha(p): return hashlib.sha256(p.read_text(encoding="utf-8").encode("utf-8")).hexdigest()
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
    gust=air_layer("gust",n,3,.871,54,1320,.21)*slow(126,n,.16,.47)
    drift=air_layer("wind",n,2,1.138,150,1770,.1)
    return (.63*base+.68*breath+existing+.44*gust+.27*drift)*slow(123,n,.31,.30)+cyclic_impulses(128,n,8,450,1900)
def hangar():
    n=RATE*16
    air=.66*spectral(513,n,28,185,-.19)+.23*spectral(514,n,100,430,-.18)
    # Diffuse duct flow and a distant irregular broadband resonance, not a tone.
    duct=.18*spectral(515,n,76,290,-.03)*slow(516,n,.7,.25)
    roof=.08*spectral(517,n,310,900,-.2)*slow(518,n,.34,.57)
    fan=air_layer("vent",n,2,.646,48,395,.18)
    # A short early reflection and a filtered shadow from across the ceiling.
    far=air_layer("vent",n,3,.893,174,795,.34)
    duct+=.46*fan+.16*np.roll(fan,1650)+.125*far
    return (.7*air+duct+roof)*slow(519,n,.25,.13)+cyclic_impulses(520,n,4,125,420)
def forest():
    n=7*len(load("audio/ice_layers/forest_wind.wav"))
    canopy=.42*spectral(817,n,86,530,-.24)
    leaves=.45*spectral(818,n,480,3100,-.16)*slow(819,n,.63,.40)
    twigs=.10*spectral(820,n,1780,6300,-.10)*slow(821,n,1.30,.65)
    original=.17*project_texture("audio/ice_layers/forest_wind.wav",n,185,4200)*slow(822,n,.34,.64)
    branches=air_layer("trees",n,2,.98,72,1770,.66)
    rustle=air_layer("leaves",n,3,.94,425,7210,.40)
    field=.53*branches*slow(825,n,.33,.31)+.33*rustle*slow(826,n,.54,.43)
    return (.45*canopy+.33*leaves+twigs+original+field)*slow(823,n,.41,.23)+cyclic_impulses(824,n,13,640,4200)
def storm():
    n=RATE*22
    pressure=.52*spectral(910,n,36,350,-.25)*slow(911,n,.53,.42)
    shear=.32*spectral(912,n,180,1850,-.19)*slow(913,n,.88,.62)
    grains=.25*spectral(914,n,980,6500,-.05)*slow(915,n,2.1,.64)
    front=air_layer("howl",n,3,.812,52,2160,.13)*slow(918,n,.27,.68)
    back=air_layer("wind",n,2,.778,44,1300,.9)
    blast=air_layer("gust",n,4,1.013,860,7200,.14)
    return (pressure+.64*shear+.8*grains+.52*front+.32*back+.24*blast)*slow(916,n,.35,.48)+cyclic_impulses(917,n,36,970,6100)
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
            "field_index_sha256":text_sha(OUT/"foley/sources.json"),
            "field_dsp_sha256":text_sha(ROOT/"assets/audio/field_dsp.py"),
            "project_sources":[{"asset":k,"sha256":sha(ROOT/"assets"/k)} for k in sources],
            "layers":rows}
    (args.out/"manifest.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print(json.dumps(result,indent=2))
if __name__=="__main__":main()
