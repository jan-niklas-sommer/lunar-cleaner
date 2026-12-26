"""Deterministic original Lunex jetpack SFX. No recordings, samples or music."""
import math, random, struct, wave
from pathlib import Path
ROOT = Path(__file__).parent / "world"
RATE = 48000
TWO_PI=math.tau

def emit(name, duration, seed, synth, loop=False):
    rng=random.Random(seed)
    n=round(duration*RATE)
    white=[rng.uniform(-1,1) for _ in range(n)]
    a=b=0
    data=[]
    for _ in range(2 if loop else 1):
        data=[]
        for i,w in enumerate(white):
            a += .075*(w-a)
            b += .008*(w-b)
            t=i/RATE
            v=synth(t,w,a,b)
            if not loop:
                v *= min(1.,t/.006)*min(1.,(duration-t)/.025)
            data.append(v)
    if loop:
        for i in range(960):
            k=.5*(1+math.cos(math.pi*i/960))
            mid=(data[i]+data[-1-i])*.5
            data[i] += (mid-data[i])*k
            data[-1-i] += (mid-data[-1-i])*k
    mean=sum(data)/len(data)
    data=[v-mean for v in data]
    if not loop: data[0]=data[-1]=0
    peak=max(abs(v) for v in data)
    with wave.open(str(ROOT/(name+".wav")),"wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(struct.pack("<"+"h"*n,*(round(32767*.72*v/peak) for v in data)))
emit("jetpack_ignite",.28,141,
     lambda t,w,a,b:(1-math.exp(-t*95))*math.exp(-t*10)*
        (.36*(w-a)+.9*a+1.25*b+.13*math.sin(TWO_PI*(95*t+135*t*t))))
emit("jetpack_thrust",1.4,147,
     lambda t,w,a,b:(.87+.09*math.cos(TWO_PI*5*t/1.4)+.04*math.sin(TWO_PI*17*t/1.4))*
        (.18*(w-a)+.95*a+1.4*b+.12*math.sin(TWO_PI*126*t/1.4)),
     loop=True)
emit("jetpack_cool",.38,149,
     lambda t,w,a,b:math.exp(-t*10)*(.48*(w-a)+.65*a+
        .11*math.sin(TWO_PI*(142*t-110*t*t))))
