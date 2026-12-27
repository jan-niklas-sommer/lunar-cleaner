"""Eisplanet E167: isolated background Blender -> game GLB + manifest v1."""
import argparse
import json
from pathlib import Path
import os
import shutil
import subprocess
import sys

from glb_manifest import dependencies, digest, inspect

ROOT=Path(__file__).resolve().parent


def blender_path(value):
    resolved=shutil.which(value)
    if resolved:
        return str(Path(resolved).resolve(strict=True))
    raise ValueError(f"Blender not found: {value}; pass --blender absolute executable")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True,help="New isolated output directory")
    p.add_argument("--blender",default=os.getenv("BLENDER","blender"))
    p.add_argument("--scene")
    p.add_argument("--collection")
    p.add_argument("--object",action="append",default=[])
    p.add_argument("--anchor",action="append",default=[],help="Required exact anchor name")
    p.add_argument("--animation",choices=("all","none"),default="all")
    p.add_argument("--snapshot-blend",action="store_true",help="Optional new packed authoring snapshot")
    p.add_argument("--timeout",type=float,default=300)
    a=p.parse_args()
    source=a.source.resolve()
    out=a.out.resolve()
    try:
        if source.suffix.lower() not in {".glb",".blend"} or not source.is_file():
            raise ValueError("Expected existing .blend or .glb source")
        if not 0<a.timeout<=3600 or out.exists():
            raise ValueError("Positive timeout up to 3600s and new output directory required")
        exe=blender_path(a.blender)
        initial=digest(source)
        source_deps=dependencies(source)
    except Exception as e:
        print(f"E167 export: source={source} exit=2 {e}",file=sys.stderr)
        return 2
    out.mkdir(parents=True,exist_ok=False)
    rc=1
    try:
        command=[exe,"--background","--factory-startup","--disable-autoexec","--python-exit-code","17",
                 "--python",str(ROOT/"blender_worker.py"),"--","--source",str(source),"--out",str(out),"--animation",a.animation]
        for name,value in (("--scene",a.scene),("--collection",a.collection)):
            if value:command.extend([name,value])
        for name in a.object:command.extend(["--object",name])
        if a.snapshot_blend:command.append("--snapshot-blend")
        with (out/"blender.log").open("wb") as log:
            result=subprocess.run(command,stdout=log,stderr=subprocess.STDOUT,timeout=a.timeout)
        rc=result.returncode
        if rc:
            raise RuntimeError("Blender failed; inspect blender.log for file/object/traceback")
        rc=3
        if "E167_BLENDER_EXPORT_OK" not in (out/"blender.log").read_text(encoding="utf-8",errors="replace"):
            raise RuntimeError("Blender success marker missing")
        artifact=out/"asset.glb"
        actual=inspect(artifact)
        missing=set(a.anchor)-actual["anchors"].keys()
        if missing:
            raise ValueError(f"Required anchors missing: {sorted(missing)}")
        if digest(source)!=initial or dependencies(source)!=source_deps:
            raise RuntimeError("Source changed during export; result not accepted")
        authored=json.loads((out/"authoring.json").read_text(encoding="utf-8"))
        record={"schema":"eisplanet.studio.export","schema_version":1,
                "source":{"name":source.name,"format":source.suffix.lower()[1:],"sha256":initial,"external_images":source_deps},
                "artifact":{"file":"asset.glb","sha256":digest(artifact),"bytes":artifact.stat().st_size},
                "request":{"collection":a.collection,"objects":a.object,"required_anchors":a.anchor,"scene":a.scene},
                "authoring":authored,"glb":actual}
        (out/"manifest.json").write_text(json.dumps(record,indent=2,allow_nan=False)+"\n",encoding="utf-8")
        print(f"E167 export success: {source} -> {artifact}")
        return 0
    except subprocess.TimeoutExpired:
        rc=124
        error="Blender timed out"
    except Exception as e:
        error=str(e)
    unchanged=digest(source)==initial
    (out/"failure.json").write_text(json.dumps({"source":source.name,"exit":rc,"error":error,"source_unchanged":unchanged},indent=2)+"\n",encoding="utf-8")
    print(f"E167 export: source={source} exit={rc} {error}",file=sys.stderr)
    return rc if 0<rc<256 else 1


if __name__=="__main__":
    raise SystemExit(main())