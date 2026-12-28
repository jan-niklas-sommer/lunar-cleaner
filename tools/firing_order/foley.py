"""Firing Order → acoustic body, field detail, microphone. No live DSP.

Input is the unsweetened temporary bench, never the processed asset folder.
Both microphones share ignition timing and field-grain phases. Only the bench
sets engine speed. Recording pitches are stripped from the running texture
when they would introduce a second, incompatible firing order.
"""
import argparse
from functools import lru_cache
import hashlib
import json
from pathlib import Path
import shutil
import sys
import wave

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
AUDIO = ROOT / "assets/audio"
DEST = AUDIO / "engines"
sys.path.insert(0, str(AUDIO))
from field_dsp import (RATE, TAU, Library, eq, fade, finish, rate, rms,
                       save, unit, wrap)

LIB = Library(DEST / "foley")


@lru_cache(maxsize=32)
def envelope(name):
    """Geometric STFT mean of a specific air path. Remove the donor's narrow
    firing lines with cepstral low-pass liftering (quefrency in seconds).
    """
    size = 4096
    frames = np.lib.stride_tricks.sliding_window_view(LIB[name], size)[::size//4]
    spectra = np.fft.rfft(frames*np.hanning(size))
    logmean = np.mean(np.log(1e-7 + np.abs(spectra)), axis=0)
    cep = np.fft.irfft(logmean)
    delay = np.fft.fftfreq(size)*size/RATE
    broad = np.exp(-.5*(delay/.0018)**2)
    return np.exp(np.fft.rfft(cep*broad).real)


def diffuse(name, rng, n, ratio, lo, hi):
    """Periodic turbulent component shaped by a measured spectral envelope."""
    freq = np.fft.rfftfreq(n, 1/RATE)
    shape = np.interp(freq/ratio, np.fft.rfftfreq(4096,1/RATE),envelope(name))
    z = np.fft.rfft(rng.standard_normal(n))
    return unit(eq(np.fft.irfft(shape*z, n), lo, hi))


def channel(x, cabin, key):
    """Short pressure returns off the chassis and the driver's enclosure."""
    if cabin:
        # Panel transmission attenuates valves and free-field air hiss.
        body = {"g_klasse":111, "unimog":88, "cessna":146,
                "hovercraft":128, "raumschiff":96}[key]
        y = eq(x,33,2050 if key=="unimog" else 1680,
               [(body,.28,1.64 if key=="unimog" else 3.1), (271,.55,-2.5), (894,.47,-1.7)])
        return y+.18*np.roll(y,158)-.155*np.roll(y,373)+.093*np.roll(y,628)
    # A weak, early ground return. Keep both channels mono for Bevy panning.
    return eq(x+.145*np.roll(x,84)+.061*np.roll(x,409),29,10600)


def cylinder_grains(rng, n, rpm, diesel):
    """Time-register fragments of a real exhaust or injector to the bench
    cadence. Vary mic position between banks without shifting ignition time.
    """
    pattern = (1.,.88,.96,1.04,.91,.94) if diesel else (1.,.61,.80,.98,.63,.94,.61,.90)
    interval = RATE*120/(rpm*len(pattern))
    src = eq(LIB["tick" if diesel else "v8"], 520 if diesel else 132, 4800 if diesel else 1750)
    length = round(min(RATE*(.017 if diesel else .029), 1.65*interval))
    env = np.sin(np.linspace(0,np.pi,length))**2*np.exp(-np.linspace(0,2.4,length))
    result = np.zeros(n)
    # Choose the closest whole number of events for the granular layer only.
    # This keeps the take periodic while the bench retains its exact RPM.
    count = round(n/interval)
    for i, t in enumerate(np.linspace(0,n,count,endpoint=False)):
        start = rng.integers(len(src)-length)
        grain = src[start:start+length]*env
        at = np.arange(length)+round(t)
        gain = pattern[i%len(pattern)]*rng.uniform(.91,1.09)
        result[at%n] += grain*gain/max(.0025, rms(grain))
    return unit(result)


def rolling(x, m, rng):
    n = len(x)
    key, state = m["vehicle"], m["state"].removeprefix("band_")
    rpm = m["target_rpm"]
    accel = state in ("load","flight")
    cabin = m["perspective"] == "cabin"
    # The common clock is the four-stroke cycle of the actual bench. Keep
    # the loop boundary periodic by stitching the last 60 ms into the head.
    pad = round(.06*RATE)
    phi = np.arange(n+pad)*TAU*rpm/120/RATE
    variation = np.fft.rfft(rng.standard_normal(n))
    variation[9:] = 0.
    sway = np.tanh(unit(np.fft.irfft(variation,n)))
    phi += .023*np.r_[sway,sway[:pad]]

    def pattern(p):
        a = np.linspace(0,1,pad)
        return np.r_[a*p[:pad]+(1-a)*p[n:],p[pad:n]]

    def throb(order, width=3, skew=0):
        return pattern(np.exp(width*(np.cos(order*phi+skew)-1)))

    def air(name, speed, lo, hi):
        return diffuse(name,rng,n,speed,lo,hi)

    def exterior(name, speed, lo, hi):
        # Use the actual microphone waveform where no intact low motor tone
        # can conflict with telemetry, e.g. fan wash / air escaping the skirt.
        take = wrap(LIB[name], n, speed, .12, .17)
        return unit(eq(take,lo,hi))

    if key=="g_klasse":
        # Uneven banks, deep exhaust collector, separate induction rasp.
        speed = rpm/5800
        edges = np.clip(.20+.82*(.53*throb(8,3.8)+.39*throb(4,2,.75)
                                +.37*throb(2,1.8,-1.7)),0,1)
        core = eq(x,32,4300,[(88,.54,3.4),(201,.43,2.4),(504,.47,-1.85)])
        core = unit(np.tanh(.94*unit(core)))
        exhaust = air("v8",.73+speed*.45,52,770+speed*660)
        valves = air("tick",.69+speed*.53,680,6450)
        inlet = air("rev",.75+speed*.43,215,3200)
        breath = unit((exhaust+.42*inlet)*edges)
        grains = cylinder_grains(rng,n,rpm,False)
        return (1.07*core + (.24+.16*accel)*breath*(1+.093*sway)
                + (.125+.041*(not accel))*unit(valves*(.12+edges))
                + (.22+.064*accel)*grains+.14*unit(eq(core**2,128,1830)))
    if key=="unimog":
        # A lower, long-stroke inline six. Injector transients follow each
        # combustion, the induction whistle grows with load and speed.
        speed = rpm/2600
        block = unit(eq(x,28,3800,[(490,.48,-3.3),(91,.45,2.35),(182,.44,3.8)]))
        pulses = .105+throb(6,7.3)+.19*throb(6,16,-1.17)
        clatter = air("tick",.68+.21*speed,350,3800)
        chuff = air("diesel",.86+.25*speed,43,580)
        whine = air("rev",1.14,1370,5000)
        whine = unit(eq(whine,1100,5700,[(1400+speed*1280,.12,10.)]))
        knock = cylinder_grains(rng,n,rpm,True)
        return (.99*block + (.32+.14*accel)*unit(chuff*(.15+throb(6,2.5)))
                + (.29-.108*speed)*unit(clatter*pulses)*(1+.12*sway)
                + (.27-.07*speed)*knock + (.033+.112*accel*speed)*whine)
    if key=="cessna":
        # Two blade passages per revolution, plus a dry opposing-piston body.
        speed = rpm/2700
        pulses = .19+throb(4,2.5)+.22*throb(2,1.52,.62)
        wake = air("prop",.76+speed*.33,68,1760)
        windows = air("fuselage",1.,63,427)
        breeze = exterior("prop", .69+.44*speed, 1320,6400)
        body = unit(eq(x,33,3250,[(173,.45,3.4),(435,.46,-2.4)]))
        return (.98*body+(.37+.26*speed)*unit(wake*pulses)+.112*breeze+
                (.34 if cabin else .12)*unit(windows*(1+.37*throb(4,1.9))))
    if key=="hovercraft":
        # Impeller at 0.57 shaft speed and five blades; independent skirt hiss.
        speed = rpm/4600
        raised = state=="lift"
        pulses = .45+throb(5.7,1.7)
        wash = exterior("cushion",.74+.39*speed,318,6640)
        leak = air("fan",.78+.38*speed,120,1430)
        hub = unit(eq(x,43,3900,[(600,.53,-6.3),(149,.5,2.)]))
        return (.87*hub+(.44+.24*raised)*unit(wash*(.45+pulses))*(1+.085*sway)
                +(.54+.14*accel)*unit(leak*pulses))
    if key=="raumschiff":
        # The low pulse is still fired by the bench. Flow and a shifting
        # plasma edge replace the exposed automotive upper harmonics.
        in_flight = state=="flight"
        levitate = state=="hover"
        speed = .81 if in_flight else .62 if accel else .43
        core = unit(eq(x,32,335,[(106,.32,4.4)]))
        rush = exterior("turbine",speed,552 if in_flight else 286,4760)
        lift = air("cushion",.52,88,940)
        resonator = air("relay",speed,375,2900)
        energy = (.65+.37*throb(4,2.4))*(1+.08*sway)
        # Drive-dependent whine from the turbine, bowed above the rotating core.
        edge = 2.8*rpm/15+310
        flux = unit(eq(rush,210,2100,[(edge,.053,20.),(edge*1.44,.072,12.)]))
        return (.84*core + (.18+.18*in_flight+.071*levitate)*unit(rush*energy)
                + (.33+.17*levitate)*lift + (.132+.089*accel)*resonator*energy
                + (.202+.14*in_flight)*flux*(1+.30*sway))
    raise ValueError(key)


def transient(x,m,rng):
    key, state = m["vehicle"], m["state"]
    n=len(x)
    t=np.arange(n)/RATE

    def layer(name, speed, lo, hi, offset=0., delay=0., length=4.):
        a = round(delay*RATE)
        b = min(a+round(length*RATE),n)
        take = rate(LIB[name],b-a,speed,offset)
        y = np.zeros(n)
        y[a:b] = fade(take,.002,min(.040,(b-a)/RATE/6))
        return unit(eq(y,lo,hi))

    if state=="shift":
        if key=="g_klasse":
            detent = layer("lever",1.13,133,6300,.096)
            pawl = layer("shift",1.2,491,4600,.073,.039)
        else:
            detent = layer("shift",.814,78,5810,.069)
            pawl = layer("lever",.72,95,2500,.428,.035)
        return .48*unit(x)+.97*detent+.38*pawl

    start = state=="start"
    # An ignition edge and a longer wind-down are both driven by the actual
    # simulated pressure envelope. Gentle release keeps the decay continuous.
    p = np.sqrt(np.maximum(0,eq(x*x,0,20)+np.mean(x*x)))
    amp = p/max(p.max(),1e-8)
    base = unit(eq(x,29,3810))
    def air(name,lo,hi):
        return diffuse(name,rng,n,.84,lo,hi)
    ramp = lambda at,sec: np.clip((t-at)/sec,0,1)
    if key in ("g_klasse","unimog","cessna"):
        heavy = key=="unimog"
        prop = key=="cessna"
        airpath = "prop" if prop else "diesel" if heavy else "v8"
        exhaust = air(airpath,68,1370)
        if start:
            caught = 1.91 if prop else 1.025 if heavy else .835
            run = ramp(caught-.075,.157)
            if prop:
                turn = layer("start",.73,114,4950,.205,.048,caught+.19)
                turn += .36*layer("fan",.54,57,1950,.02,.027,caught+.13)
                # Air catches the individual blades before sustained ignition.
                blades = np.sin(TAU*(1.9*t+2.55*t*t))**6
                turn += .65*unit(layer("prop",.76,62,1710,.18)*(.21+blades)
                                 *ramp(.102,1.14)*(1-ramp(caught,.35)))
            elif heavy:
                turn = layer("crank",.90,91,5910,.010,.025,caught+.19)
            else:
                turn = layer("start",.74,74,6810,.018,.02,1.03)
            intake = air("tick",445,4760)
            burst = np.exp(-np.maximum(t-caught,0)/.34)*run
            return (.49*turn + (.48+.61*run)*base + .32*unit(exhaust*amp*run)
                    + .18*unit(intake*amp*run)+.24*unit(exhaust*burst))
        # Starter motor disengaged, last cylinder, delayed gearbox contact.
        stop_time = 1.184 if prop else 1.114 if heavy else .585
        if prop:
            latch = layer("start",.67,310,2100,.373,stop_time-.23,.16)
            remnant = layer("prop",.56,99,1450,.31,stop_time-.18,1.49)
        elif heavy:
            latch = layer("shift",.57,64,2700,.086,stop_time-.24,.148)
            remnant = layer("tick",.626,211,2350,.116,stop_time-.218,.327)
        else:
            latch = layer("lever",.73,96,1860,.417,stop_time-.11,.14)
            remnant = layer("rev",.78,115,1570,.21,stop_time-.306,.625)
        coast = np.exp(-t/(.48 if prop else .279))
        return (unit(eq(base,33,870))+.61*unit(exhaust*(.46*coast+amp))
                +(.077 if prop else .123 if heavy else .069)*latch+(.186 if prop else .065)*remnant)
    space = key=="raumschiff"
    fan = air("turbine" if space else "cushion",290,7200)
    breath = air("fan",126,1490)
    power = ramp(.038,1.53) if start else (1-ramp(.067,2.87))**1.4
    rpm = .114+.85*power
    # An actual fan spin recorded through a changing playback head.
    head = np.cumsum(rpm)
    spinning = unit(eq(np.interp(head,np.arange(len(LIB["fan"])),LIB["fan"]),79,970))
    switch = (layer("relay",1.56,460,4720,.094,.017 if start else .115,.21) if space else
              layer("shift",.91,167,4780,.073,.002 if start else .084,.101))
    volume = (.33*power+.52*amp)
    core = unit(eq(base,30,277 if space else 670))
    hiss = (.48 if space else .38)*fan+.67*breath
    return (.84*core+.123*switch+.56*unit(hiss*volume)
            +(.37 if space else .62)*unit(spinning*volume))


def render(raw, out):
    with wave.open(str(raw),"rb") as w:
        if w.getparams()[:3] != (1,2,RATE):
            raise ValueError(raw)
        x = np.frombuffer(w.readframes(w.getnframes()),"<i2")/32768.
    data = raw.with_suffix(".wav.json")
    m = json.loads(data.read_text(encoding="utf-8"))
    seed = hashlib.sha256(raw.stem.rsplit("_",1)[0].encode("ascii")).digest()[:8]
    rng = np.random.default_rng(int.from_bytes(seed,"little"))
    if m["loop"]:
        body = rolling(x,m,rng)
    else:
        body = fade(transient(x,m,rng),.006,.052)
    body = channel(body,m["perspective"]=="cabin",m["vehicle"])
    if not m["loop"]:
        body = fade(body,.002,.058 if m["state"]!="shift" else .013)
    # Match the unsweetened bench power. Keep exact length and loop phase.
    result = finish(body,rms(x),.90,m["loop"])
    out.parent.mkdir(parents=True,exist_ok=True)
    save(out, result)
    target=out.with_suffix(".wav.json")
    # Keep measured historical wall time if the actual calibration is unchanged.
    prior=json.loads(target.read_text(encoding="utf-8")) if target.exists() else {}
    if m["state"]=="shift":
        m["engine"]="Firing Order selector body + CC0 column shifter"
    if {k:v for k,v in m.items() if k!="render_wall_seconds"} != {
            k:v for k,v in prior.items() if k!="render_wall_seconds"}:
        if m["state"]=="shift":
            target.write_text(json.dumps(m,indent=2)+"\n", encoding="utf-8")
        else:
            shutil.copyfile(data,target)


def bake(src, dest=DEST, pattern="*"):
    if src.resolve()==dest.resolve():
        raise ValueError("Use a fresh bench directory distinct from the final WAV bank")
    count=0
    for family in ("road","air","plasma"):
        for path in sorted((src/family).glob(pattern+".wav")):
            render(path,dest/family/path.name)
            count+=1
    return count


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bench",type=Path)
    parser.add_argument("--out",type=Path,default=DEST)
    parser.add_argument("--only",default="*")
    args=parser.parse_args()
    count=bake(args.bench,args.out,args.only)
    if not count:
        raise FileNotFoundError(args.bench)
    print(f"{count} Firing Order bench files rendered with CC0 field texture")
