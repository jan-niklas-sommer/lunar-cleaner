"""Pack explicitly inspected E174 native review evidence without copying raw asset trees."""
import argparse,hashlib,json,re,shutil
from pathlib import Path
from PIL import Image,ImageDraw,ImageChops

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def log(path):
    s=path.read_text(encoding="utf-8-sig",errors="replace")
    if "\x00" in s:s=path.read_text(encoding="utf-16",errors="replace")
    return s
def image(path):
    im=Image.open(path).convert("RGB")
    if im.size!=(900,620):raise ValueError("Wrong actual native resolution")
    if ImageChops.difference(im,Image.new("RGB",im.size,im.getpixel((0,0)))).getbbox() is None:raise ValueError("Flat native image")
    return im

def main():
    q=argparse.ArgumentParser(description=__doc__);q.add_argument("--data",type=Path,required=True)
    q.add_argument("--native",type=Path,required=True);q.add_argument("--previous",type=Path,required=True);q.add_argument("--dest",type=Path,required=True);a=q.parse_args()
    a.dest.mkdir(parents=True,exist_ok=True)
    proof={}
    logs=[]
    for kind in ("vehicle","tree","machine"):
        k=a.data/kind;n=a.native/kind;l=a.native/(kind+".log");text=log(l)
        summary=json.loads((k/"lod.json").read_text())
        previous=json.loads((a.previous/kind/"lod.json").read_text())
        assert [x["sha256"] for x in summary["stages"]]==[x["sha256"] for x in previous["stages"]]
        passes=[x for x in text.splitlines() if "E174_NATIVE_PASS" in x];changes=[x for x in text.splitlines() if "E174_SWITCH" in x];ready=[x for x in text.splitlines() if "E174 native scenes ready=" in x]
        if len(passes)!=1 or len(changes)!=2*(len(summary["stages"])-1) or len(ready)!=1:
            raise ValueError(f"{kind}: actual native sequence unconfirmed")
        if any(s in text for s in ("Failed to load asset","AssetLoaderError","panicked at","E174 seat proof failed")):
            raise ValueError(f"{kind}: native error")
        logs += [kind+" raw log "+sha(l),*ready,*changes,*passes,""]
        shutil.copyfile(k/"lod.json",a.dest/(kind+"-lod.json"))
        shutil.copyfile(k/"viewer.toml",a.dest/(kind+"-viewer.toml"))
        for stage in summary["stages"]:
            p=k/stage["name"]/"manifest.json"
            shutil.copyfile(p,a.dest/f"{kind}-{stage['name']}-manifest.json")
        # Same-camera high-res native comparisons and all native sweep samples.
        compares=sorted(n.glob("compare-*.png"));sweeps=sorted(n.glob("sweep-*.png"))
        assert len(compares)==len(summary["stages"])
        raw={p.name:sha(p) for p in compares+sweeps}
        canvas=Image.new("RGB",(900*len(compares),658),(20,34,48));draw=ImageDraw.Draw(canvas)
        for i,p in enumerate(compares):
            im=image(p);canvas.paste(im,(i*900,38));s=summary["stages"][i]
            draw.text((i*900+12,12),f"{kind.upper()} | {s['name'].upper()} | {s['triangles']} TRIS",fill="white")
        contact=a.dest/f"{kind}-comparison.webp";canvas.save(contact,quality=88)
        steps=[int(p.name.split("-")[1]) for p in sweeps]
        assert steps[0]==0 and steps[-1]==88
        if not all(x<y for x,y in zip(steps,steps[1:])):raise ValueError("Invalid native step sequence")
        durations=[50*(y-x) for x,y in zip(steps,steps[1:])]+[120]
        thumbw,thumbh=300,207;columns=6;rows=(len(sweeps)+columns-1)//columns
        sheet=Image.new("RGB",(thumbw*columns,(thumbh+22)*rows),(20,34,48));draw=ImageDraw.Draw(sheet)
        frames=[]
        for i,p in enumerate(sweeps):
            im=image(p)
            x=i%columns*thumbw;y=i//columns*(thumbh+22)
            sheet.paste(im.resize((thumbw,thumbh),Image.Resampling.LANCZOS),(x,y+22))
            draw.text((x+7,y+5),p.stem[6:],fill="white")
            frames.append(im.resize((720,496),Image.Resampling.LANCZOS))
        sfile=a.dest/f"{kind}-sweep-strip.webp";sheet.save(sfile,quality=85)
        clip=a.dest/f"{kind}-motion.webp";frames[0].save(clip,save_all=True,append_images=frames[1:],format="WEBP",duration=durations,loop=0,quality=76,method=4)
        with Image.open(clip) as check:assert check.n_frames==len(frames)
        proof[kind]={"raw_png_sha256":raw,"raw_log_sha256":sha(l),"stages":[(x["name"],x["sha256"]) for x in summary["stages"]],
          "motion_samples":len(sweeps),"motion_duration_ms":sum(durations),"outputs_sha256":{p.name:sha(p) for p in (contact,sfile,clip)}}
    shutil.copyfile(a.data/"source-integrity.json",a.dest/"source-integrity.json")
    for f in ("manifest.json","REJECTED.json"):
        shutil.copyfile(a.previous/"vehicle"/"bad-parent-r2"/f,a.dest/("bad-parent-"+f))
    proof["exe_sha256"]="ed912fca84a003e8d4466561aedfa9739a2169849c7fdfdc254a7bbe35bbac14"
    proof["driver_sha256"]=sha(a.previous/"vehicle"/"qa"/"host_seated.glb")
    (a.dest/"native-log.txt").write_text("\n".join(logs),encoding="utf-8")
    (a.dest/"native-proof.json").write_text(json.dumps(proof,indent=2)+"\n",encoding="utf-8")
if __name__=="__main__":main()