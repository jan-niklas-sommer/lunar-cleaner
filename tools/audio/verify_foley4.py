"""Independent offline QA for the WAV inventory, two lossless banks and native cuts.

Run in the checkout used to build the gallery. Requires NumPy and soundfile.
The report concerns file integrity, never personal preferences or multiplayer.
"""
import base64
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import sys

import numpy as np
import soundfile as sf

from foley_gallery import BASE, ROOT, OUT, archive, catalog, read


def digest(b):
    return hashlib.sha256(b).hexdigest()


def measure(x):
    v=x.astype(np.float64)/32768.
    assert 0<np.max(abs(v))<.96
    y=v.mean(axis=1)
    n=4096
    m=np.lib.stride_tricks.sliding_window_view(np.pad(y,(n//2,n//2)),n)[::n//2]
    p=(abs(np.fft.rfft(m*np.hanning(n)))**2).mean(axis=0)
    return (round(20*np.log10(np.sqrt(np.mean(v*v))),2),
            round(20*np.log10(np.max(abs(v))),2),
            round(np.average(np.fft.rfftfreq(n,1/48000),weights=p)))


def decoded(ref):
    data=base64.b64decode(ref,validate=True)
    assert data.startswith(b"fLaC") and sf.info(io.BytesIO(data)).subtype=="PCM_16"
    return sf.read(io.BytesIO(data),dtype="int16",always_2d=True)


def audit(target):
    bank={}
    for file in sorted((OUT/"media").glob("*.js")):
        for line in file.read_text(encoding="ascii").splitlines():
            key,raw=re.fullmatch(r'bank\["([\w-]+)"\]=(\[.+\]);',line).groups()
            assert key not in bank
            bank[key]=json.loads(raw)
    old=archive(BASE)
    rows=catalog()
    files={f.relative_to(ROOT/"assets").with_suffix("").as_posix():f
           for f in (ROOT/"assets").rglob("*.wav")}
    assert set(files)==set(old)=={r["key"] for r in rows}
    metadata=json.JSONDecoder().raw_decode((OUT/"index.html").read_text(
        encoding="utf-8").split("const data=",1)[1])[0]
    assert metadata["base"]==BASE and len(metadata["rows"])==210
    seen=set()
    results=[]
    for r,shown in zip(rows,metadata["rows"]):
        assert all(shown[k]==v for k,v in r.items()),r["id"]
        key=r["key"]
        raw=old[key],files[key].read_bytes()
        assert raw[0]!=raw[1] and [digest(a) for a in raw]==shown["digests"]
        pair=bank.pop(r["id"])
        a,b=(read(f) for f in raw)
        assert a.shape==b.shape and not np.array_equal(a,b)
        assert b.shape[1]==(2 if "/probes/" in key else 1)
        assert digest(b.tobytes()) not in seen
        seen.add(digest(b.tobytes()))
        for i,x in enumerate((a,b)):
            restored,rate=decoded(pair[i])
            assert rate==48000 and np.array_equal(restored,x),key
            if r["id"]=="03":
                combined=x.astype(np.int32)
                strike=decoded(bank["48"][i])[0]
                combined[:len(strike)]+=strike
                assert np.array_equal(combined,decoded(bank["lighter"][i])[0])
        results.append((r["id"],key,len(b),b.shape[1],*measure(a),*measure(b)))
    bank.pop("lighter")
    docs=json.loads((OUT/"spiel.json").read_text(encoding="utf-8"))
    assert docs["scenes"]==metadata["scenes"] and len(docs["scenes"])==24
    for case,scene in docs["scenes"].items():
        clips=bank.pop("scene-"+case)
        assert len(clips)==2
        for record,c in zip(scene["files"],clips):
            x,rate=decoded(c)
            assert rate==44100 and x.shape==(record["frames"],2)
            assert 0<np.max(abs(x.astype(np.int32)))<32767
    assert not bank
    if target:
        with Path(target).open("w",encoding="utf-8",newline="") as f:
            w=csv.writer(f,lineterminator="\n")
            w.writerow(["ID","Pfad","Frames","Kanaele","A_RMS_dBFS","A_Peak_dBFS",
                        "A_Schwerpunkt_Hz","B_RMS_dBFS","B_Peak_dBFS","B_Schwerpunkt_Hz"])
            w.writerows(results)
    print("210 unique PCM replacements with unchanged frame/channel counts. "
          "420 original/updated FLACs exact. Both lighter sums verified. "
          "48 stereo process clips decoded.")
    print("Loudest new sample in dBFS",max(r[8] for r in results))
    print("Largest absolute A/B RMS difference in dB",round(max(abs(r[7]-r[4]) for r in results),2))


if __name__=="__main__":
    audit(sys.argv[1] if len(sys.argv)>1 else None)
