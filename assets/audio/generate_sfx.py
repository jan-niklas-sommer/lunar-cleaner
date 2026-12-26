"""Deterministische, selbst synthetisierte, nichtmusikalische Lunex-SFX.
Nur Python-Standardbibliothek; kein Sampling, keine Musik oder Fremdaufnahmen.
Ausgabe: Mono PCM16 bei 48000 Hz. Erneut: python assets/audio/generate_sfx.py
"""
from pathlib import Path
import math, random, struct, wave, hashlib
ROOT = Path(__file__).parent
RATE = 48000
TAU = math.tau
def rng(name):
    return random.Random(int.from_bytes(hashlib.sha256(name.encode()).digest()[:8], "little"))
def noise(n, r, a=.2):
    # Filter zuerst einmal über die ganze Periode laufen lassen.
    source = [r.uniform(-1, 1) for _ in range(n)]
    v=0
    for _ in range(2):
        result=[]
        for x in source:
            v += (x-v)*a
            result.append(v)
    return source, result
def lp(x, alpha):
    s=0
    for val in x: s += alpha*(val-s)
    out=[]
    for val in x:
        s += alpha*(val-s);out.append(s)
    return out
def render(path, duration, fun, loop=False, peak=.75):
    r=rng(path); n=round(duration*RATE)
    white, low=noise(n,r,.12); _, slower=noise(n,r,.007)
    a=[fun(i/RATE,white[i],low[i],slower[i],r) for i in range(n)]
    # Loop-Fuge mit kurzer zyklischer Kreuzblende. Die Randwerte verschmelzen
    # über 12 ms; keine Stille in einer periodischen Maschine.
    if loop:
        m=min(n//5,576)
        for i in range(m):
            k=.5*(1+math.cos(math.pi*i/m))
            mid=(a[i]+a[-1-i])*.5
            a[i] += (mid-a[i])*k
            a[-1-i] += (mid-a[-1-i])*k
    else:
        for i in range(n):
            t=i/RATE
            a[i] *= min(1.,t/.003)*min(1.,(duration-t)/.018)
    dc=sum(a)/len(a); a=[x-dc for x in a]
    # Bei Impulsen DC nicht durch Klicken am Rand kompensieren.
    if not loop:
        a[0]=0.; a[-1]=0.
    mx=max(abs(x) for x in a) or 1
    a=[int(32767*peak*x/mx) for x in a]
    f=ROOT/path; f.parent.mkdir(parents=True,exist_ok=True)
    with wave.open(str(f),"wb") as w:
        w.setnchannels(1);w.setsampwidth(2);w.setframerate(RATE)
        w.writeframes(struct.pack("<"+"h"*len(a),*a))
def click(hz, decay, brittle=.5, scratch=0):
    return lambda t,w,l,s,r: math.exp(-t*decay)*(brittle*(w-l)+.42*math.sin(TAU*hz*t)*math.exp(-t*20)+.13*math.sin(TAU*hz*1.713*t)+scratch*s)
def burst(dur, freq, weight=.5):
    return lambda t,w,l,s,r: (1-math.exp(-t*120))*math.exp(-t/(dur*.31))*(weight*(w-l)+.52*l+.25*s*math.sin(TAU*(freq*t+70*t*t)))
def engine_noise(dur, cycles, hiss=.5, throb=.5, grit=.2, base=0):
    # Frequencies whole cycles per loop; broadband wind noise is periodic.
    return lambda t,w,l,s,r: (.7+.22*math.sin(TAU*cycles*t/dur)+.08*math.sin(TAU*(cycles+3)*t/dur))*(hiss*(w-l)+.32*l+throb*s)+grit*l*math.sin(TAU*(cycles*3)*t/dur)+(base*math.sin(TAU*(cycles*2)*t/dur)+base*.35*math.sin(TAU*(cycles*7)*t/dur))
# UI: concrete tactile transients, no tune.
render("menu/focus.wav",.052,click(1830,67,.66),peak=.54)
render("menu/activate.wav",.082,click(870,41,.75),peak=.70)
render("menu/back.wav",.112,click(410,31,.38),peak=.57)
render("menu/reject.wav",.16,lambda t,w,l,s,r: math.exp(-t*13)*(.53*l+.2*w+.42*math.sin(TAU*128*t)),peak=.64)
render("menu/purchase.wav",.25,lambda t,w,l,s,r: math.exp(-t*13)*(.4*(w-l)+.28*math.sin(TAU*1471*t)+.18*math.sin(TAU*2089*t)*math.exp(-t*13)),peak=.68)
render("menu/connection_error.wav",.26,lambda t,w,l,s,r: math.exp(-t*11)*(.6*s+.2*l+.38*math.sin(TAU*(190*t-160*t*t))*(.8+.2*math.cos(TAU*10*t))),peak=.72)
# First pair: breath and steel-on-flint.
render("tools/atem.wav",.52,lambda t,w,l,s,r: min(1.,t/.09)*math.exp(-t*4)*(.38*(w-l)+.55*l+.37*s)*(1+.12*math.sin(TAU*17*t)),peak=.70)
render("tools/feuerstock.wav",.19,lambda t,w,l,s,r: math.exp(-t*14)*(.65*(w-l)+.26*math.sin(TAU*1700*t)*math.exp(-t*30)+.11*math.sin(TAU*2300*t)),peak=.77)
for key,cycle,hiss,throb,grit,base in [
    ("feuerzeug",17,.57,.11,.08,.008),("sturmfeuerzeug",25,.7,.2,.1,.015),
    ("bunsenbrenner",29,.76,.26,.12,.02),("unkrautbrenner",10,.66,.35,.21,.03),
    ("doppel_unkrautbrenner",12,.70,.42,.23,.04),("flammenwerfer",7,.52,.73,.28,.05),
    ("grosser_flammenwerfer",5,.43,.85,.39,.07),("lava_gun",4,.36,.91,.41,.09),
]:
    render(f"tools/{key}.wav",1.3,engine_noise(1.3,cycle,hiss,throb,grit,base),True,peak=.70)
# Fictional hot-material/plasma launch and landing sound effects.
for key,dur,freq in [("lavawerfer",.35,85),("plasmapistole",.20,420),("plasmagewehr",.17,580),("plasmawerfer",.54,190)]:
    render(f"tools/{key}.wav",dur,lambda t,w,l,s,r,dur=dur,freq=freq: burst(dur,freq,.48)(t,w,l,s,r) + .27*math.exp(-t*8)*math.sin(TAU*(freq*t+250*t*t)),peak=.73)
for key,dur,freq in [("lava",.44,45),("plasma",.26,210),("plasmaball",.6,100)]:
    render(f"tools/impact_{key}.wav",dur,burst(dur,freq,.58),peak=.78)
render("tools/ice_hiss.wav",.85,engine_noise(.85,9,.78,.28,.1),True,peak=.47)
# World: contact, airflow and energy, independent of engine source.
render("world/step_ice.wav",.18,lambda t,w,l,s,r: math.exp(-t*22)*(.65*(w-l)+.6*l+.21*math.sin(TAU*1560*t)*math.exp(-t*24)),peak=.64)
render("world/step_ground.wav",.20,lambda t,w,l,s,r: math.exp(-t*17)*(.41*(w-l)+.54*l+.51*s+.26*math.sin(TAU*102*t)),peak=.61)
render("world/jump.wav",.18,burst(.18,145,.29),peak=.52)
render("world/land.wav",.27,lambda t,w,l,s,r: math.exp(-t*14)*(.37*(w-l)+.65*l+.35*math.sin(TAU*85*t)),peak=.70)
render("world/wind.wav",3,engine_noise(3,3,.12,.8,.03),True,peak=.46)
render("world/robot_small.wav",1,engine_noise(1,11,.16,.3,.28,.16),True,peak=.57)
render("world/robot_large.wav",1.4,engine_noise(1.4,8,.12,.56,.25,.19),True,peak=.64)
render("world/gas.wav",1.2,engine_noise(1.2,19,.68,.2,.08),True,peak=.57)
render("world/charge.wav",1.5,engine_noise(1.5,13,.13,.2,.21,.28),True,peak=.45)
render("world/burner.wav",1.6,engine_noise(1.6,9,.59,.65,.25,.01),True,peak=.65)
render("world/plasmabeam.wav",1.6,engine_noise(1.6,42,.27,.39,.26,.2),True,peak=.58)
# A single crystalline, nonmelodic release per confirmed reward.
render("rewards/field.wav",.52,lambda t,w,l,s,r: math.exp(-t*8)*(.45*(w-l)*math.exp(-t*11)+.30*math.sin(TAU*1417*t)+.22*math.sin(TAU*2309*t)+.13*math.sin(TAU*3221*t)*math.exp(-t*5)),peak=.6)
render("rewards/multiple.wav",.58,lambda t,w,l,s,r: math.exp(-t*7)*(.48*(w-l)*math.exp(-t*7)+.30*math.sin(TAU*1013*t)+.20*math.sin(TAU*1637*t)+.18*math.sin(TAU*2693*t)),peak=.66)
render("rewards/victory.wav",.92,lambda t,w,l,s,r: math.exp(-t*4.8)*(.42*(w-l)*math.exp(-t*8)+.20*math.sin(TAU*351*t)+.18*math.sin(TAU*887*t)+.18*math.sin(TAU*1499*t)+.15*math.sin(TAU*2101*t)),peak=.70)


# Reiner Luft-/Blattimpuls (kein Motor), zwei Blätter bei 2250/min = 75 Hz.
render("world/cessna_prop.wav",1.20,lambda t,w,l,s,r:
       (.30+.70*(.5+.5*math.sin(TAU*75*t))**3)*(.46*(w-l)+.8*l+.3*s)
       +.18*math.sin(TAU*75*t),True,peak=.58)
print("Erzeugte eigene SFX-Pakete:", sum(len(list((ROOT/d).glob("*.wav"))) for d in ("menu","tools","world","rewards")))
