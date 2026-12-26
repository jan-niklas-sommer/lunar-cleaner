"""Original non-musical movement SFX: periodic air/tread texture and warning contacts."""
from pathlib import Path
import math, random, struct, wave, json
ROOT=Path(__file__).resolve().parent
SR=48000

def save(name, y, loop, peak):
    if loop:
        cross=round(.085*SR); n=len(y)
        for i in range(cross):
            t=i/cross
            y[i]=y[n-cross+i]*(1-t)+y[i]*t
        y=y[:-cross]
        # Preserve normal texture but match exact cyclic endpoints.
        edge=(y[0]+y[-1])*.5
        smooth=48
        for i in range(smooth):
            w=.5+.5*math.cos(math.pi*i/(smooth-1))
            y[i]+=(edge-y[i])*w
            y[-1-i]+=(edge-y[-1-i])*w
    else:
        f=round(.008*SR)
        for i in range(f):
            y[-1-i]*=.5-.5*math.cos(math.pi*i/(f-1))
        y[0]=y[-1]=0.
    gain=peak/max(map(abs,y))
    pcm=[round(x*gain*32767) for x in y]
    path=ROOT/f"{name}.wav"
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,SR,0,"NONE","not compressed"))
        w.writeframes(struct.pack(f"<{len(pcm)}h",*pcm))
    data=[x/32768 for x in pcm]
    assert max(map(abs,data))<.8
    seam=abs(data[0]-data[-1])
    assert seam<=max(abs(a-b) for a,b in zip(data,data[1:]))
    print(json.dumps(dict(name=name,length_s=len(data)/SR,peak=max(map(abs,data)),
        rms=math.sqrt(sum(x*x for x in data)/len(data)),seam=seam)))

def roll(name,seed):
    rng=random.Random(seed)
    n=round(SR*2.7);y=[];slow=mid=fast=grain=0.
    for i in range(n):
        t=i/SR
        noise=rng.uniform(-1,1)
        slow+=.012*(noise-slow);mid+=.075*(noise-mid);fast+=.38*(noise-fast)
        if name=="motion_wind":
            # Broad turbulent airflow instead of a static pure hiss.
            gust=.70+.21*math.sin(math.tau*1.6*t+.5)+.09*math.sin(math.tau*.71*t)
            value=gust*(.58*slow+.38*mid+.25*(fast-mid))
        elif name=="motion_tire_ice":
            # Slick tread: rapid pressure contact and sparse crisp ice grit.
            tread=.66+.24*math.sin(math.tau*10.4*t)+.10*math.sin(math.tau*21.1*t+.8)
            grain=grain*.83+(rng.random()<.008)*rng.uniform(-1,1)
            value=tread*(.48*(fast-mid)+.48*mid+.12*grain)
        else:
            # Exposed rough rock: lower rumble and irregular short granules.
            grain=grain*.95+(rng.random()<.0035)*rng.uniform(-1,1)
            tread=.80+.20*math.sin(math.tau*8.15*t)
            value=tread*(.74*slow+.40*mid+.15*(fast-mid))+.23*grain
        y.append(value)
    save(name,y,True,.61 if name=="motion_tire_rock" else .56)

def alert(name,seed,impulses):
    rng=random.Random(seed)
    length=.29 if len(impulses)>2 else .20
    y=[0.]*round(length*SR)
    for when,gain in impulses:
        start=round(when*SR);lp=0.
        for i in range(start,len(y)):
            t=(i-start)/SR
            lp+=.31*(rng.uniform(-1,1)-lp)
            a=min(1.,t/.001)
            y[i]+=gain*a*(.24*lp*math.exp(-t/.009)
                + .42*math.sin(math.tau*931*t)*math.exp(-t/.013)
                + .21*math.sin(math.tau*1697*t)*math.exp(-t/.009)
                + .12*math.sin(math.tau*293*t)*math.exp(-t/.021))
    save(name,y,False,.76)

if __name__=="__main__":
    for seed,name in enumerate(("motion_wind","motion_tire_ice","motion_tire_rock"),8701):
        roll(name,seed)
    alert("motion_reserve",8711,[(.002,1.),(.078,.52)])
    alert("motion_empty",8712,[(.002,1.),(.062,.76),(.127,.62)])
