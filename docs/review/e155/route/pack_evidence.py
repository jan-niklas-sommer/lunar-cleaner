"""Produce compact review media from real, unaltered native E155 screenshots.

Usage: python -B pack_evidence.py RAW_RUN EXISTING_EMPTY_DEST_OR_ROUTE_DOCS
Requires Pillow. All downsampling and lossy coding are disclosed in README.md.
No source, user data or savegames are copied.
"""
import datetime
import hashlib
import json
from pathlib import Path
import re
import sys
from PIL import Image

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def rescale(image, width):
    return image.resize((width, round(image.height * width / image.width)), Image.Resampling.LANCZOS)

def pack(raw, dest):
    dest.mkdir(exist_ok=True, parents=True)
    metadata = {}
    manifest = json.loads((raw / "summary.json").read_text(encoding="utf-8"))
    timestamps = re.compile(r"^(\d{4}-\d\d-\d\dT[0-9:.]+Z).*Screenshot saved to .*?[\\/]sequence[\\/](frame-\d+\.png)$")
    for record in manifest:
        w, h = record["pixels"]
        prefix = { (1280,720):"720p", (2520,1080):"ultrawide" }[(w,h)]
        group = raw / f"{w}x{h}"
        log = (group / "native.log").read_text(encoding="utf-8", errors="replace")
        source = {"native_log_sha256":sha(group/"native.log"),"stills":{}, "drive":[]}
        for name, tag in [("01-menu","menu"),("02-tool-purchase","shop"),
                          ("03-car-entered","enter"),("capture","drive")]:
            p = group / (name+".png")
            out = dest / (prefix + "-" + tag + ".webp")
            with Image.open(p) as im:
                if im.size != (w,h):raise ValueError(f"{p}: wrong size")
                im.convert("RGB").save(out,quality=88,method=4)
            source["stills"][tag] = {"raw":p.name,"raw_sha256":sha(p),"preview":out.name,"preview_sha256":sha(out)}
        times = {}
        for line in log.splitlines():
            match = timestamps.match(line)
            if match:
                t = datetime.datetime.fromisoformat(match[1].replace("Z","+00:00")).timestamp()
                times[match[2]] = round(t*1000)
        files = sorted((group/"sequence").glob("frame-*.png"))
        frames = []
        for p in files:
            with Image.open(p) as im:
                frames.append(rescale(im.convert("RGB"),w//2))
            source["drive"].append({"frame":p.name,"raw_sha256":sha(p),"saved_ms_rel":times[p.name]-times[files[0].name]})
        intervals = [times[n.name]-times[p.name] for p,n in zip(files,files[1:])]
        if any(ms <= 0 for ms in intervals):raise ValueError("Nonmonotonic source frame stamps")
        durations = intervals + [round(sum(intervals)/len(intervals))]
        motion = dest / (prefix+"-motion.webp")
        frames[0].save(motion,save_all=True,append_images=frames[1:],format="WEBP",
                       duration=durations,loop=0,quality=76,method=4)
        with Image.open(motion) as check:
            if check.n_frames != len(frames):raise ValueError("Motion preview lost frames")
        source["motion_preview"] = dict(file=motion.name,sha256=sha(motion),frames=len(frames),
                                        size=list(frames[0].size),duration_ms=sum(durations))
        source["exe_sha256"] = record["exe_sha256"]
        source["checkout_revision"] = record["checkout_revision"]
        source["wall_s"] = record["wall_s"]
        for im in frames:im.close()
        lines = [line for line in log.splitlines() if any(token in line for token in (
            "AdapterInfo", "normal fresh round via native Solo action","native route reached actual open ice",
            "normal first upgrade affordable","first tool purchase confirmed","gate approach reached via actual walking",
            "genuine first tool receipt","authoritative car purchase","actual vehicle entry confirmed",
            "phase=Drive", "gate drive confirmed","REVIEW E155 route:","normal sequence affordable="))]
        (dest / (prefix+"-native.txt")).write_text("\n".join(lines)+"\n",encoding="utf-8")
        metadata[prefix] = source
    (dest/"provenance.json").write_text(json.dumps(metadata,indent=2)+"\n",encoding="utf-8")

if __name__=="__main__":
    pack(Path(sys.argv[1]),Path(sys.argv[2]))