"""Pack six native E167 render passes into compact, attributable comparison plates."""
import argparse
import hashlib
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageStat

def hashfile(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    q=argparse.ArgumentParser(description=__doc__)
    q.add_argument("raw",type=Path);q.add_argument("dest",type=Path);a=q.parse_args()
    a.dest.mkdir(parents=True,exist_ok=True)
    records={}
    root=a.raw/"bevy-r1"
    for model in ("tool","vehicle"):
        matches={}
        for view in ("front","rear","detail","far"):
            files=[root/f"{model}-{i}-{view}.png" for i in ("original","a","b")]
            imgs=[Image.open(p).convert("RGB") for p in files]
            if any(im.size!=(900,620) for im in imgs):
                raise ValueError(f"{model}/{view}: missing native 900x620 dimensions")
            if ImageChops.difference(imgs[1],imgs[2]).getbbox() is not None:
                raise ValueError(f"{model}/{view}: repeat differed")
            for im in imgs:
                if ImageChops.difference(im,Image.new("RGB",im.size,im.getpixel((0,0)))).getbbox() is None:raise ValueError("Blank capture")
            delta=ImageChops.difference(imgs[0],imgs[1]);mae=sum(ImageStat.Stat(delta).mean)/3
            # Keep full-resolution native model pixels in a single A/B comparison.
            canvas=Image.new("RGB",(2700,658),(23,33,45))
            draw=ImageDraw.Draw(canvas)
            for i,(tag,img) in enumerate(zip(("PROJECT ORIGINAL","BLENDER EXPORT A","BLENDER EXPORT B"),imgs)):
                canvas.paste(img,(i*900,38));draw.text((i*900+12,12),f"{model.upper()} / {view.upper()} - {tag}",fill="white")
            dest=a.dest/f"{model}-{view}.webp";canvas.save(dest,quality=88,method=4)
            matches[view]={"source_png_sha256":{tag:hashfile(p) for tag,p in zip(("original","a","b"),files)},
                           "identical_a_b":True,"mean_abs_rgb_0_255_original_a":mae,"preview_sha256":hashfile(dest)}
        records[model]=matches
        for passid in ("a","b"):
            src=a.raw/f"{model}-{passid}"/"manifest.json"
            (a.dest/f"{model}-{passid}-manifest.json").write_bytes(src.read_bytes())
        comp=a.raw/f"{model}-comparison"
        (a.dest/f"{model}-comparison.json").write_bytes((comp/"comparison.json").read_bytes())
        (a.dest/f"{model}-expected.toml").write_bytes((comp/"expected.toml").read_bytes())
    for name in ("tool-native-blend","anim-all","anim-none"):
        (a.dest/f"{name}-manifest.json").write_bytes((a.raw/name/"manifest.json").read_bytes())
    for name in ("bad-selection","bad-anchor"):
        (a.dest/f"{name}-failure.json").write_bytes((a.raw/name/"failure.json").read_bytes())
    lines=[]
    for f in sorted(root.glob("*.log")):
        log=f.read_text(encoding="utf-8-sig",errors="replace")
        # PowerShell can use UTF-16 for redirection, normalize before extraction.
        if "\x00" in log:log=f.read_text(encoding="utf-16",errors="replace")
        ready=[line for line in log.splitlines() if "E167_BEVY_READY" in line or "E167_NATIVE_PASS" in line]
        if len(ready)!=2 or "E167_NATIVE_PASS" not in ready[-1]:raise ValueError(f"No native PASS in {f}")
        lines.extend([f"{f.name} sha256={hashfile(f)}",*ready,""])
    (a.dest/"bevy-native.txt").write_text("\n".join(lines)+"\n",encoding="utf-8")
    (a.dest/"view-comparison.json").write_text(json.dumps(records,indent=2)+"\n",encoding="utf-8")
if __name__=="__main__":main()