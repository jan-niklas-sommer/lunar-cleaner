"""Import isolated native WASAPI process recordings. No desktop or mic input.

One directory per captured process under the supplied work area. Each contains
the complete game log and audio with the original capture end timestamp.
Directory layout and launch options are described in the R4 listening report.
"""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import re

import numpy as np
import soundfile as sf

from foley_gallery import BASE, OUT, catalog, line, make_pair

RULES = {
    # Event marker, seconds before the marker, total length, displayed context
    "tool": (r"REVIEW: tool frame=\d+ .*?active=true", .38, 2.54, "Werkzeug und Kontakt mit dem Eis"),
    "vehicle": (r"REVIEW: frame=90 ", .55, 4.0, "Einsteigen und Beschleunigen"),
    "jetpack": (r"REVIEW: jetpack frame=\d+ .*?seq=1", .54, 3.7, "Jetpack eines simulierten Mitspielers"),
    "machines": (r"menu-audio cue=purchase", .47, 3.0, "Drei Käufe und eine abgelehnte Zuordnung"),
    "ice": (r"ICE_REVIEW_ACTUAL_CONTACT seq=", .48, 4.25, "Auftauen in der älteren Material-Testwelt"),
}


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def read_case(area,side,case):
    kind=case.split("-")[0]
    rule,pre,seconds,title=RULES[kind]
    if kind=="ice":
        folder=area/("r4-ice-"+side)/("solo-"+case[4:])
        if kind=="ice" and side=="final" and case=="ice-crystal" and (area/"r4-crystal-final/solo-crystal").is_dir():
            folder=area/"r4-crystal-final/solo-crystal"
        path=folder/"game-live.wav"
        logfile=folder/"game.stderr.log"
    else:
        folder=max(area.glob("r4-test-"+side+"-"+case+"-*"), key=lambda p:p.stat().st_mtime)
        path=folder/"game.wav"
        logfile=folder/"game.err"
    log=logfile.read_text(encoding="utf-8-sig")
    match=re.search(r"^([0-9T:.-]+Z) .*?"+rule,log,re.MULTILINE)
    if not match:
        raise ValueError(f"{case}: no event in native log")
    # Capture stops immediately after the final block. Use the unmodified
    # local recording's UTC close time to align the action, not the waveform.
    x,rate=sf.read(path,dtype="int16",always_2d=True)
    assert rate==44100 and x.shape[1]==2
    when=datetime.fromisoformat(match[1]).timestamp()
    a=round(len(x) - (path.stat().st_mtime-when+pre)*rate)
    b=a+round(seconds*rate)
    if a<0 or b>len(x):
        raise ValueError(f"{case}: action outside process capture")
    part=x[a:b]
    if not 0<abs(part.astype(float)).max()<32767:
        raise ValueError(f"{case}: silent or clipped")
    if kind=="tool":
        assert "tool result active=true confirmed_hit=true" in log
    if kind=="jetpack":
        assert "jetpack result ignition=true coast=true landing=true" in log
    if kind=="machines":
        assert "menu-audio cue=reject" in log
    if kind=="vehicle":
        assert any(float(v)>0 for v in re.findall(r"speed_m_s=([0-9.]+)",log))
    if kind=="ice":
        assert "break_sink=true contact_sink=true" in log
    errors=[s for s in log.splitlines() if " ERROR " in s]
    if any("audio/" in e or "audio::" in e for e in errors):
        raise ValueError(f"{case}: audio errors, see native log")
    details=dict(wav_sha256=sha(path),log_sha256=sha(logfile),first_frame=a,
                 frames=len(part),event_utc=match[1],native_error_count=len(errors),
                 missing_models=sorted(set(re.findall(r"models[/\\]([-\w/\\]+\.glb)","\n".join(errors)))),
                 archive_warning=any("E125" in e for e in errors))
    return part,details


def build(area):
    rows=catalog()
    dest=OUT/"media"
    dest.mkdir(parents=True,exist_ok=True)
    scenes={}
    layers=[]
    before=area/"r4-origin"
    after=area/"r4-final"
    assert sha(before/"eisplanet.exe")==sha(after/"eisplanet.exe")
    assert sha(before/"assets/balancing.toml")==sha(after/"assets/balancing.toml")
    keys=[row["key"]+".wav" for row in rows]
    if not all(sha(before/"assets"/k)!=sha(after/"assets"/k) for k in keys
               if not k.startswith("audio/engines/probes/")):
        raise ValueError("The capture directories must use different source banks")
    for case in sorted(set(r["scene"] for r in rows)-{""}):
        recordings, details=zip(*(read_case(area,side,case) for side in ("origin","final")))
        info,blobs=make_pair(*recordings,44100)
        kind=case.split("-")[0]
        scenes[case]=dict(label=RULES[kind][-1],audio=info,files=details)
        layers.append(line("scene-"+case,blobs))
    data=dest/"spiel.js"
    data.write_text("".join(layers),encoding="ascii",newline="\n")
    # Probe files are simulated listening references. They are never loaded
    # by the game. Check the actual game bank independently of those probes.
    bank="".join(sha(after/"assets"/k) for k in keys if "/probes/" not in k)
    record=dict(base=BASE,exe_sha256=sha(after/"eisplanet.exe"),
                balancing_sha256=sha(after/"assets/balancing.toml"),
                audio_sha256=hashlib.sha256(bank.encode()).hexdigest(),
                bank_sha256=sha(data),
                method="WASAPI process only, PCM16 44100 Hz stereo. Sample-accurate lossless cuts, approximate event alignment.",
                scenes=scenes)
    (OUT/"spiel.json").write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n",
                                  encoding="utf-8",newline="\n")
    print(f"{len(scenes)} pairs of local native captures, {data.stat().st_size/2**20:.1f} MiB")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work_area",type=Path)
    build(parser.parse_args().work_area)
