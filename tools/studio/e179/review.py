#!/usr/bin/env python3
"""Verify native E179 screenshots/state/ABBA timing and package compact proof."""
from pathlib import Path
import argparse, csv, hashlib, json, math, shutil, subprocess, struct
from PIL import Image
import numpy as np

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def percentile(x, fraction):
    x=sorted(float(v) for v in x)
    return x[max(0, math.ceil(len(x)*fraction)-1)]

def load(path):
    with path.open(newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))

def rgb(path):
    with Image.open(path) as im:
        assert im.size==(1280,720),path
        data=np.asarray(im.convert("RGB"),dtype=np.int16)
        assert np.ptp(data,axis=(0,1)).max()>40, "blank native image "+path.name
        return data

def fixture_contact():
    # Independent decoded original GLB check, not a crop-based visual guess.
    repo=Path(__file__).resolve().parents[3]
    path=repo/"assets/models/early/bunsenbrenner.glb"
    raw=path.read_bytes()
    size=struct.unpack_from("<I",raw,12)[0]
    gltf=json.loads(raw[20:20+size])
    binary=raw[20+size+8:]
    c,s=math.cos(-0.78),math.sin(-0.78)
    transform=lambda x,y,z:(x,1.105+y*c-z*s,0.10+y*s+z*c)
    grip=next(n for n in gltf["nodes"] if n.get("name")=="GripShell")
    points=[]
    for primitive in gltf["meshes"][grip["mesh"]]["primitives"]:
        accessor=gltf["accessors"][primitive["attributes"]["POSITION"]]
        view=gltf["bufferViews"][accessor["bufferView"]]
        offset=view.get("byteOffset",0)+accessor.get("byteOffset",0)
        step=view.get("byteStride",12)
        points.extend(transform(*struct.unpack_from("<3f",binary,offset+i*step)) for i in range(accessor["count"]))
    low=min(points,key=lambda x:x[1])
    pad_top=1.00895+0.0159/2
    seating=pad_top-low[1]
    assert 0.<=seating<0.0002,(low,seating)
    assert abs(low[0])<0.04 and abs(low[2]-0.1516385)<0.05, low
    nozzle=next(n for n in gltf["nodes"]if n.get("name")=="Nozzle")["translation"]
    at=transform(*nozzle)
    forward=(0.,s,-c)
    d=(0.885-at[1])/forward[1]
    hit=[at[i]+d*forward[i]for i in range(3)]
    assert d>0. and abs(hit[1]-0.885)<1e-8
    return {"glb_sha256":sha(path),"grip_min_world_m":low,"pad_top_m":pad_top,
        "elastic_seating_m":seating,"actual_nozzle_anchor_world_m":at,"contact_world_m":hit,
        "preview_plug_bore_radial_clearance_m":0.038-0.0374}

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--raw",type=Path,required=True)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--ffmpeg",type=Path,required=True)
    parser.add_argument("--before",type=Path,help="Real R1 native captures of equivalent camera/phase")
    args=parser.parse_args()
    raw=args.raw.resolve();dest=args.archive.resolve()
    assert raw!=dest and raw.is_dir() and not dest.exists()
    ready=json.loads((raw/"ready.json").read_text())
    rows=load(raw/"samples.csv"); states={x["name"]:x for x in rows}
    assert len(rows)==len(states)==ready["accepted"]
    assert ready["models_ready"]==ready["models_expected"]==21,ready
    assert ready["hot_bindings"]==32,ready
    motion=[f"motion-{i:03}" for i in range(72)]
    images={n:rgb(raw/(n+".png")) for n in states}
    make=lambda name: int(states[name]["particles"])
    heat=lambda name: float(states[name]["heat_max"])
    count=lambda name,k:int(states[name][k])
    tag=lambda name:(int(states[name]["hero_tag"])>>8)&255
    assert all(n in states for n in motion)
    assert max(make(n) for n in motion)>0 and max(count(n,"quads") for n in motion)>=3
    assert max(heat(n) for n in motion)>0.98 and heat(motion[-1])==0.
    assert make(motion[-1])==0 and count(motion[-1],"lights")==0
    assert tag(motion[3]) > round(float(states[motion[3]]["base_heat"])*255)
    assert count("foreign-pool","particles")==count("ice-contact","particles")==0
    for s in ["reduced","reduced-flash","switched-cold","off-final","cold-off","wide-off"]:
        assert make(s)==count(s,"quads")==count(s,"lights")==0,states[s]
    for s in ["reduced","reduced-flash"]: assert heat(s)<=0.55
    assert heat("switched-cold")==heat("off-final")==0.
    assert tag("switched-cold")==tag("cold-off")==tag("off-final")==0
    assert states["wide-on"]["hero_tag"]==states["wide-off"]["hero_tag"]
    assert count("wide-on","quads")>10 and count("wide-on","lights")==4
    diffs={}
    for second in ["cold-on","switched-cold","off-final"]:
        diff=np.abs(images["cold-off"]-images[second])
        diffs[f"cold-off__{second}"]={"max":int(diff.max()),"mae":float(diff.mean())}
        assert diff.max()==0,(second,diff.max(),diff.mean())
    diff=np.abs(images["wide-on"]-images["wide-off"])
    diffs["wide-on__wide-off"]={"max":int(diff.max()),"mae":float(diff.mean()),"changed_pixels":int(np.any(diff>0,axis=2).sum()),"changed_over_2":int(np.any(diff>2,axis=2).sum()),"changed_over_12":int(np.any(diff>12,axis=2).sum())}
    # Local effects are deliberately small in a wide view; evaluate actual localized
    # contrast and changed pixels, not demand a global full-frame brightness shift.
    assert diff.max()>12 and np.any(diff>2,axis=2).sum()>1000,diffs
    bench={}
    for i,mode in enumerate(["Off","Full","Full","Off"],1):
        key=f"perf-{i}-{mode}"
        timing=json.loads((raw/(key+".json")).read_text())
        data=load(raw/(key+".csv"))
        assert timing["gpu_n"]==len(data)==600
        for k,q in [("gpu_p50_ms",.5),("gpu_p95_ms",.95)]:
            assert abs(timing[k]-percentile([v["gpu_ms"] for v in data],q))<0.000002
        for k,col in [("particle_max","particles"),("visible_max","quads"),("lights_max","lights")]:
            assert timing[k]==max(int(x[col])for x in data)
        if mode=="Off": assert timing["particle_max"]==timing["visible_max"]==timing["lights_max"]==0
        else: assert 100<=timing["particle_max"]<=256 and 15<timing["visible_max"]<=256 and timing["lights_max"]==4
        bench[key]=timing
    contact=fixture_contact()
    print(json.dumps({"ready":ready,"diffs":diffs,"bench":bench,"fixture_contact":contact},indent=2))
    dest.mkdir()
    for path in raw.iterdir():
        if path.suffix in [".json",".csv"]: shutil.copy2(path,dest/path.name)
    selected=["cold-off","cold-on","motion-003","motion-009","motion-018","motion-030","motion-036","motion-045","motion-057","motion-071",
             "foreign-pool","ice-contact","reduced","reduced-flash","warm-before-switch","switched-cold","off-final","wide-on","wide-off"]
    # Preserve exact raw PNGs for strict identical-image A/B and actual native finals.
    for n in selected:
        path=raw/(n+".png")
        if n in ["cold-off","cold-on","switched-cold","off-final","wide-on","wide-off"]:
            shutil.copy2(path,dest/path.name)
        else:
            with Image.open(path) as im: im.convert("RGB").save(dest/(n+".jpg"),quality=93,subsampling=0,optimize=True)
    video=dest/"native-contact-motion.mp4"
    subprocess.run([str(args.ffmpeg),"-hide_banner","-loglevel","error","-n","-framerate","24","-i",str(raw/"motion-%03d.png"),"-frames:v","72","-c:v","libx264","-pix_fmt","yuv420p","-crf","19","-movflags","+faststart",str(video)],check=True)
    subprocess.run([str(args.ffmpeg),"-hide_banner","-loglevel","error","-i",str(video),"-f","null","NUL"],check=True)
    before={}
    if args.before:
        for n in ["cold-off","motion-009","motion-018"]:
            path=args.before/(n+".png");rgb(path)
            before[n]=sha(path)
            with Image.open(path) as im: im.convert("RGB").save(dest/("before-r1-"+n+".jpg"),quality=93,subsampling=0,optimize=True)
    qa={"fixture_contact":contact,"before_native_hashes":before,"ready":ready,"diffs":diffs,"bench":bench,"motion_frame_count":72,
        "max_motion_particles":max(make(n)for n in motion),
        "max_motion_visible":max(count(n,"quads")for n in motion),
        "peak_heat":max(heat(n)for n in motion),
        "motion_final_heat":heat(motion[-1]),
        "source_native_hashes":{n:sha(raw/(n+".png"))for n in states}}
    (dest/"qa.json").write_text(json.dumps(qa,indent=2),encoding="utf-8")
    print("ALL strict E179 state/image/GPU checks passed.")

if __name__=="__main__":
    main()
