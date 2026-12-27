"""Validate native scene readbacks against the four approved R3 frames, not a drawn stand-in.
Usage: python docs/studio/e235/verify.py <raw capture dir> [--publish directory]
Optional --publish writes an annotated browse sheet + measurements, not game assets.
"""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont

BASE = Path(__file__).resolve().parents[1] / "skybox-probe" / "proof-r3"
PRESETS = dict(day="02-packed-ice-day", dusk="03-apricot-hour", snow="04-snow-bearing", night="05-polar-veil")
ORDER = [*PRESETS, "weather-mid", "ascent-25", "ascent-75", "orbit", "orbit-control", "reduced-a", "reduced-b"]

def pixels(f):
    with Image.open(f) as im:
        if im.size != (1280,720):
            raise ValueError(f"{f}: unexpected size {im.size}")
        return np.array(im.convert("RGB"),dtype=np.int16)

def metric(a,b):
    v=np.abs(a-b)
    return dict(mean=round(float(v.mean()),4),p99=int(np.percentile(v,99)),max=int(v.max()))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw",type=Path)
    parser.add_argument("--publish",type=Path)
    args=parser.parse_args()
    frames={k:pixels(args.raw/f"{k}.png") for k in ORDER}
    with (args.raw/"checks.csv").open(newline="",encoding="utf-8") as f:
        rows=list(csv.DictReader(f))
    assert [r["shot"] for r in rows]==ORDER
    assert all(r["ready_glbs"]=="17" and r["e169_passes"]=="1" and r["original_cubemap"]=="same" for r in rows)
    # This strip is sky in each reference and orbit sample; it never includes ground/canopy.
    top=np.s_[5:155,8:1272,:]
    stats={}; failures=[]
    def check(v,msg):
        if not v: failures.append(msg)
    for k,ref in PRESETS.items():
        a,b=frames[k],pixels(BASE/f"{ref}.png")
        stats[k]={"vs_r3_full":metric(a,b),"vs_r3_sky":metric(a[top],b[top])}
        skyerr=stats[k]["vs_r3_sky"]; fullerr=stats[k]["vs_r3_full"]
        check(skyerr["mean"]<=1 and skyerr["p99"]<=3,f"{k}: approved sky differs")
        check(fullerr["mean"]<=3 and fullerr["p99"]<=12,f"{k}: approved scene differs")
    day,space=frames["day"][top],frames["orbit"][top]
    progression={}
    for k in ["day","ascent-25","ascent-75","orbit"]:
        progression[k]={"to_ground":metric(frames[k][top],day)["mean"],"to_space":metric(frames[k][top],space)["mean"]}
    stats["ascent"]=progression
    # True frames of the same view at different altitudes. No assumption of linear sRGB alpha.
    for a,b in zip(progression,list(progression)[1:]):
        check(progression[b]["to_ground"] > progression[a]["to_ground"]+1,f"atmosphere stuck: {a} -> {b}")
        check(progression[b]["to_space"]+1 < progression[a]["to_space"],f"cubemap missing at {b}")
    for name,l,r in [("orbit_control","orbit","orbit-control"),("reduced_motion","reduced-a","reduced-b")]:
        stats[name]=metric(frames[l],frames[r])
        check(stats[name]["mean"]<0.03 and stats[name]["p99"]<=1, f"{name}: visible camera mismatch")
    stats["weather_mid_to_day"]=metric(frames["weather-mid"][top],day)
    stats["weather_mid_to_snow"]=metric(frames["weather-mid"][top],frames["snow"][top])
    check(min(stats[n]["mean"] for n in ["weather_mid_to_day","weather_mid_to_snow"])>2,"half-weather frame equals an endpoint")
    # Pixel content hash, independent of PNG compressor changes.
    stats["rgb8_sha256"]={k:hashlib.sha256(v.astype("uint8").tobytes()).hexdigest() for k,v in frames.items()}
    report={"scope":"R3 studio fixture only; no E226, host/gast, GPU timing or production acceptance.","width":1280,"height":720,
        "glb_instances":17,"registered_e169_passes":1,"sky_region_xyxy":[8,5,1272,155],"metrics":stats,"failures":failures}
    print(json.dumps(report,indent=2))
    if args.publish:
        args.publish.mkdir(parents=True,exist_ok=True)
        (args.publish/"measured.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
        (args.publish/"checks.csv").write_bytes((args.raw/"checks.csv").read_bytes())
        cards=[]
        for row in ["R3","E169"]:
            for name,motif in zip(PRESETS,["Eistag","Aprikosenabend","Schneefront","Polarnacht"]):
                v = pixels(BASE/(PRESETS[name]+".png")) if row=="R3" else frames[name]
                cards.append((v,f"{row}  |  {motif}"))
        for k,txt in [("weather-mid","Tag / Front: Zwischenstufe"),("ascent-25","Aufstieg: 25 %"),("ascent-75","Aufstieg: 75 %"),("orbit","Orbit: Original-Cubemap")]:
            cards.append((frames[k],txt))
        sheet=Image.new("RGB",(4*328,3*214),(16,25,40)); pen=ImageDraw.Draw(sheet)
        font=ImageFont.load_default(size=14)
        for j,(v,txt) in enumerate(cards):
            x=(j%4)*328+4;y=(j//4)*214+4
            view=Image.fromarray(v.astype("uint8")).resize((320,180),Image.Resampling.LANCZOS)
            sheet.paste(view,(x,y));pen.text((x+3,y+184),txt,font=font,fill=(227,238,245))
        sheet.save(args.publish/"studio-vergleich.jpg",quality=94,subsampling=0)
    if failures: raise SystemExit("; ".join(failures))
if __name__=="__main__":main()
