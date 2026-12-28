"""E86: render true simulated drivetrain operating points, original game SFX.
Pinned upstream remains untouched. NumPy and MinGW g++ on PATH.
"""
from pathlib import Path
import math
import random
import struct
import subprocess
import tempfile
import wave
import json
from foley import bake

ROOT = Path(__file__).resolve().parents[2]
SRC = Path(__file__).resolve().parent
SR = 48000
# Nominal asset reference points, not a second driving/gear model.
BANDS = {"g_klasse": ([750,1200,1900,2800,4100,5800], .70),
         "unimog": ([650,900,1250,1700,2200,2600], .78)}


def shift_sample(key, cabin, dest):
    # One short, non-musical mechanical gear-selector impulse. Diesel linkage
    # is slightly heavier/slower; cabin has a muted transmitted body contact.
    heavy = key == "unimog"
    duration = .155 if heavy else .115
    rng = random.Random(8604 if heavy else 8601)
    n = round(duration*SR)
    out = []
    lp = body = lowpass = 0.
    for i in range(n):
        t = i/SR
        noise = rng.uniform(-1,1)
        lp += .22*(noise-lp)
        body += .035*(noise-body)
        a = min(1.,t/.001)
        transient = a*math.exp(-t/(.007 if heavy else .005))*(.36*(lp-body)+.24*body)
        f = 126 if heavy else 182
        ring = a*(.21*math.sin(math.tau*f*t)*math.exp(-t/(.023 if heavy else .015))
                  + .07*math.sin(math.tau*(f*3.71)*t)*math.exp(-t/.008))
        t2 = max(0.,t-(.039 if heavy else .026))
        rebound = (t > (.039 if heavy else .026))*min(1.,t2/.0008)*math.exp(-t2/.007)*(
            .11*(lp-body)+.15*math.sin(math.tau*f*.82*t2))
        value = transient+ring+rebound
        lowpass += .12*(value-lowpass)
        out.append(lowpass if cabin else value)
    fade = round(.008*SR)
    for i in range(fade):
        out[-1-i] *= .5-.5*math.cos(math.pi*i/(fade-1))
    peak=max(abs(s) for s in out)
    target=.44 if cabin else .52
    result=[round(s/peak*target*32767) for s in out]
    path=dest / f"{key}_shift_{'cabin' if cabin else 'outside'}.wav"
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,SR,0,"NONE","not compressed"))
        w.writeframes(struct.pack(f"<{n}h",*result))
    meta={"vehicle":key,"engine":"original mechanical selector impulse",
        "state":"shift", "perspective":"cabin" if cabin else "outside",
        "seconds":n/SR, "loop":False, "loop_start_frame":0, "loop_end_frame":n,
        "rms":math.sqrt(sum((a/32768)**2 for a in result)/n)}
    path.with_suffix(".wav.json").write_text(json.dumps(meta,indent=2)+"\n", encoding="utf-8")


def main():
    with tempfile.TemporaryDirectory(prefix="lunex-e86-bench-") as build:
        bench=Path(build)/"sim"
        dest=bench/"road"
        dest.mkdir(parents=True)
        exe=Path(build)/"lunex-render.exe"
        subprocess.run(["g++","-O3","-std=c++17","-static",str(SRC/"lunex_render.cpp"),
            "-o",str(exe),"-lwinmm","-luser32"],check=True)
        for key,(rpms,gas_high) in BANDS.items():
            for rpm in rpms:
                for kind,gas in (("coast",.025),("load",gas_high)):
                    for mic in ("outside","cabin"):
                        path=dest/f"{key}_rpm{rpm}_{kind}_{mic}.wav"
                        subprocess.run([str(exe),key,"band_"+kind,mic,str(path),str(rpm),str(gas)],check=True)
            for cabin in (False,True):
                shift_sample(key,cabin,dest)
        if bake(bench)!=52:
            raise ValueError("Incomplete road bank")
    print("E86: 48 Firing Order working-point loops plus four column shifter cues")


if __name__=="__main__":
    main()
