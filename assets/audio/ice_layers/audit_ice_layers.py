#!/usr/bin/env python3
"""Verify E110 generated PCM and prepare an unlabeled, RMS-matched material
comparison for ears. Objective spectra are not a subjective hearing result."""
import argparse
import cmath
import hashlib
import json
import math
import random
import struct
import wave
import zlib
from pathlib import Path

ROOT=Path(__file__).resolve().parent
def read(p):
    with wave.open(str(p),"rb") as w:
        assert (w.getnchannels(),w.getsampwidth(),w.getframerate())==(1,2,48000)
        return [v[0]/32768. for v in struct.iter_unpack("<h",w.readframes(w.getnframes()))]
def rms(a):return math.sqrt(sum(x*x for x in a)/len(a))
def db(a):return 20*math.log10(max(a,1e-12))
def fft(x):
    a=[complex(v) for v in x];n=len(a);j=0
    for i in range(1,n):
        bit=n>>1
        while j&bit:j^=bit;bit>>=1
        j^=bit
        if i<j:a[i],a[j]=a[j],a[i]
    size=2
    while size<=n:
        half=size//2;root=cmath.exp(-2j*math.pi/size)
        for start in range(0,n,size):
            f=1+0j
            for k in range(start,start+half):
                u=a[k];v=a[k+half]*f;a[k]=u+v;a[k+half]=u-v;f*=root
        size*=2
    return a[:n//2]
def spectrum(x):
    n=2**math.ceil(math.log2(len(x)))
    a=fft(x+[0.]*(n-len(x)));power=[abs(v)**2 for v in a];total=sum(power)
    centroid=sum(i*48000/n*v for i,v in enumerate(power))/total
    low=sum(v for i,v in enumerate(power) if i*48000/n<500)/total
    high=sum(v for i,v in enumerate(power) if i*48000/n>2500)/total
    return centroid,low,high


def audit_foley(manifest):
    index = (ROOT / "foley/index.json").read_bytes().replace(b"\r\n", b"\n")
    data = (ROOT / "foley/field.pcm.zlib").read_bytes()
    assert hashlib.sha256(index).hexdigest() == manifest["foley"]["index_sha256"]
    assert hashlib.sha256(data).hexdigest() == manifest["foley"]["archive_sha256"]
    info = json.loads(index)
    assert info["license"] == manifest["license"] == "CC0-1.0"
    assert (info["sample_rate_hz"], info["channels"], info["format"]) == (48000, 1, "s16le")
    raw = zlib.decompress(data)
    assert hashlib.sha256(raw).hexdigest() == info["pcm_sha256"]
    names, spans = set(), []
    for source in info["sources"]:
        assert source["title"] and source["author"] and source["segments"]
        assert source["url"] == f'https://freesound.org/people/{source["author"]}/sounds/{source["id"]}/'
        for name, region in source["segments"].items():
            assert name not in names and region["start_ms"] >= 0 and region["duration_ms"] > 0
            names.add(name)
            spans.append((region["archive_frame"], region["duration_ms"] * 48))
    pos = 0
    for start, n in sorted(spans):
        assert start == pos
        pos += n
    assert 2 * pos == len(raw)
    print(f'{len(info["sources"])} field recordings, {len(names)} excerpts, input hashes verified.')


def audit():
    m=json.loads((ROOT/"manifest.json").read_text())
    assert len(m["assets"])==44 and m["license"]=="CC0-1.0"
    audit_foley(m)
    assert len({r["sha256"] for r in m["assets"]}) == 44
    assert {r["file"] for r in m["assets"]} == {p.name for p in ROOT.glob("*.wav")}
    assert m["generator_hash_encoding"]=="UTF-8 LF"
    source=(ROOT/"generate_ice_layers.py").read_bytes().replace(b"\r\n", b"\n")
    assert hashlib.sha256(source).hexdigest()==m["generator_sha256"]
    for row in m["assets"]:
        f=ROOT/row["file"]
        assert hashlib.sha256(f.read_bytes()).hexdigest()==row["sha256"]
        x=read(f)
        assert abs(len(x)/48000-row["seconds"])<1e-8
        level=db(rms(x));peak=db(max(abs(v) for v in x))
        assert -30<=level<=-19 and peak<=-1.8
        assert abs(level-row["rms_db"])<.015 and abs(peak-row["peak_db"])<.015
        if row["loop"]:
            diff=rms([a-b for a,b in zip(x[1:],x[:-1])])
            seam=abs(x[0]-x[-1])/max(diff,1e-9)
            assert seam<4
            print(f"{f.name}: loop seam adjacent delta / typical adjacent RMS {seam:.3f}")
        else:
            assert x[0]==x[-1]==0
    for variant in range(3):
        kinds = ("schnee", "gletschereis", "kristalleis")
        spectra = [spectrum(read(ROOT / f"break_{k}_{variant}.wav")) for k in kinds]
        for k, (centroid, low, high) in zip(kinds, spectra):
            print(f"{k}_{variant}: centroid {centroid:.0f} Hz, <500 Hz {low:.1%}, >2500 Hz {high:.1%}")
        assert spectra[0][0] < spectra[1][0] < spectra[2][0]
        assert spectra[0][2] < .05 and .10 < spectra[1][2] < .40 and spectra[2][2] > .40
    print("PASS: 44 source/output hashes and PCM, peak/RMS, periodic seam, zero endpoints, objectively distinct fracture spectra.")

def blind(path):
    if path.exists():raise FileExistsError(path)
    keys=["schnee","gletschereis","kristalleis"];random.Random(11061226).shuffle(keys)
    mix=[]
    for k in keys:
        loop=read(ROOT/f"contact_{k}.wav");shot=read(ROOT/f"break_{k}_0.wav")
        n=int(.82*48000);x=[]
        for i in range(n):
            l=loop[i%len(loop)]*.65*min(1,i/(.06*48000),(n-i)/(.08*48000))
            j=i-int(.22*48000)
            x.append(l+(shot[j] if 0<=j<len(shot) else 0))
        gain=10**(-22/20)/rms(x)
        mix.extend(max(-.9,min(.9,v*gain)) for v in x)
        mix.extend([0.]*int(.22*48000))
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,48000,len(mix),"NONE","not compressed"))
        w.writeframes(struct.pack("<"+"h"*len(mix),*(round(v*32767) for v in mix)))
    path.with_suffix(".order.txt").write_text("\n".join(keys)+"\n",encoding="utf-8",newline="\n")
    print("Wrote unlabelled matched PCM; order key in separate file, not embedded audio.")

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--blind",type=Path);args=p.parse_args()
    audit()
    if args.blind:blind(args.blind)
