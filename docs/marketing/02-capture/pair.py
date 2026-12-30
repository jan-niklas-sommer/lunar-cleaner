"""Coordinate two local native processes. No invitation data in the take folders."""
from pathlib import Path
import subprocess, sys, time
from launch import name

pair=name(sys.argv[1])
common=sys.argv[2:]
root=Path.cwd()
invite=Path.home()/".eisplanet-film"/"private"/("crew-"+pair)/"invite.forest-join"
assert not invite.exists()
started={}
def launch(role):
    take=pair+"-"+role
    args=[sys.executable,"-B",str(Path(__file__).with_name("launch.py")),take,
          "--mode",role,"--pair",pair,*common]
    if "--recipe" in args:
        at=args.index("--recipe")+1
        role_path=Path(args[at])/role
        if role_path.is_dir(): args[at]=str(role_path)
    started[role]=subprocess.Popen(args,creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
def latest(role):
    file=root/"logs"/(pair+"-"+role+".log")
    if not file.exists(): return ""
    with file.open("rb") as f:
        f.seek(max(0,file.stat().st_size-16384))
        return f.read().decode("utf-8",errors="replace")
def finish():
    for role,process in started.items():
        dest=root/"captures"/(pair+"-"+role)
        if dest.exists() and process.poll() is None: (dest/"stop").touch()
    for process in started.values(): process.wait()
launch("host")
ok=False
blocked=False
try:
    start=time.monotonic()
    ended=set()
    while time.monotonic()-start<2100:
        if any(p.poll() is not None for p in started.values()): break
        if "guest" not in started and invite.is_file() and invite.stat().st_size>0:
            time.sleep(.15)
            launch("guest")
        for role in started:
            lines=latest(role)
            if "DUO BLOCK " in lines or "panicked at" in lines:
                blocked=True
                break
            if "DUO END role="+role in lines: ended.add(role)
        if blocked: break
        if len(ended)==2:
            ok=True
            break
        time.sleep(.4)
finally:
    finish()
ok=ok and all(p.returncode==0 for p in started.values())
print(pair,"TWO PERSPECTIVES TO REVIEW" if ok else "INCOMPLETE",flush=True)
raise SystemExit(0 if ok else 1)
