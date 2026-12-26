"""E149 native screenshots from a revision-specific game EXE.
python proof_heater.py --exe ... --cwd ... --out ... --case menu --name ...
All generated settings and saves are isolated. DPI is 150% on the test PC.
"""
from pathlib import Path
import argparse, os, subprocess, time, struct, json, tempfile, tomllib
p=argparse.ArgumentParser(__doc__)
p.add_argument("--exe",required=True,type=Path)
p.add_argument("--cwd",required=True,type=Path)
p.add_argument("--out",required=True,type=Path)
p.add_argument("--profiles",required=True,type=Path)
p.add_argument("--name",required=True)
p.add_argument("--case",default="menu")
p.add_argument("--frames",type=int,default=300)
p.add_argument("--width",type=int,default=1280)
p.add_argument("--height",type=int,default=720)
p.add_argument("--dpi",type=float,default=1.5)
p.add_argument("--scale",type=float,default=1)
p.add_argument("--solo",action="store_true")
p.add_argument("--off",action="store_true")
p.add_argument("--reduced",action="store_true")
p.add_argument("--sequence",type=Path)
args=p.parse_args()
out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
args.profiles.mkdir(parents=True,exist_ok=True)
image=out/(args.name+".png")
if image.exists():raise SystemExit(f"Refusing overwrite: {image}")
with tempfile.TemporaryDirectory(prefix="heater-profile-",dir=args.profiles) as tmp:
    profile=Path(tmp)/"Eisplanet";profile.mkdir()
    (profile/"einstellungen.toml").write_text(f"heater_companion = {str(not args.off).lower()}\nreduced_motion = {str(args.reduced).lower()}\nui_scale = {args.scale}\n",encoding="utf-8")
    env={k:v for k,v in os.environ.items() if not k.startswith("EISPLANET_REVIEW_") and k!="EISPLANET_START"}
    env.update(LOCALAPPDATA=tmp,XDG_DATA_HOME=tmp,RUST_LOG="info",
        EISPLANET_REVIEW_PNG=str(image), EISPLANET_REVIEW_CASE=args.case,
        EISPLANET_REVIEW_FRAMES=str(args.frames), EISPLANET_REVIEW_SIZE=f"{round(args.width/args.dpi)}x{round(args.height/args.dpi)}")
    if args.sequence:
        args.sequence.mkdir(parents=True,exist_ok=True)
        env["EISPLANET_REVIEW_SEQUENCE"]=str(args.sequence.resolve())
    t=time.monotonic()
    proc=subprocess.run([str(args.exe.resolve())]+(["--solo"] if args.solo else []),
        cwd=args.cwd.resolve(),env=env,capture_output=True,timeout=140)
    lines=(proc.stdout+b"\n"+proc.stderr).decode("utf-8","replace").splitlines()
    relevant=[line for line in lines if "E149_" in line or "REVIEW: case=" in line]
    errors=[line for line in lines if "panicked at" in line or "AssetLoaderError" in line or "Path not found" in line]
    if proc.returncode or not image.exists() or errors:
        print("\n".join(lines[-40:]))
        raise RuntimeError(f"Native review failed {args.name}: {proc.returncode} {errors}")
    dims=struct.unpack(">II",image.read_bytes()[16:24])
    assert abs(dims[0]-args.width)<=1 and abs(dims[1]-args.height)<=1, (dims,args.width,args.height)
    saved=tomllib.loads((profile/"einstellungen.toml").read_text(encoding="utf-8-sig"))
    if args.case=="heater:settings-off":
        assert saved.get("heater_companion") is False, "Native settings action did not persist the off switch"
    value=dict(id=args.name,case=args.case,size=dims,off=args.off,reduced_motion=args.reduced,ui_scale=args.scale,heater_saved=saved.get("heater_companion"),elapsed_s=round(time.monotonic()-t,3),log=relevant)
    (out/(args.name+".json")).write_text(json.dumps(value,indent=2),encoding="utf-8")
    print(json.dumps(value,indent=2))
