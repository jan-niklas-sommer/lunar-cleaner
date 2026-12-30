"""Run one private take in the external film workspace, never on a player profile."""
from pathlib import Path
import argparse, hashlib, json, os, re, shutil, subprocess, time

VALID = re.compile(r"[a-z0-9][a-z0-9_-]{0,50}")
def name(v):
    if not VALID.fullmatch(v):
        raise argparse.ArgumentTypeError("Use simple take or profile names")
    return v

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("take",type=name)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument("--mode",type=name,default="tour")
    parser.add_argument("--exe",type=name,default="check")
    parser.add_argument("--industry",action="store_true",help="Independent, paid pre-E288 Fieldbook with an industry menu")
    parser.add_argument("--compact",action="store_true",help="Original compact on-foot Fieldbook. No HD station.")
    parser.add_argument("--recipe",type=Path)
    parser.add_argument("--mood",choices=("clear-ice-day","polar-night","apricot-evening","snow-front"))
    parser.add_argument("--cat-time",type=float,default=2.0)
    parser.add_argument("--assets",type=name)
    parser.add_argument("--slot-copy",type=name)
    parser.add_argument("--size",default="small",choices=("small","medium","large","legacy"))
    parser.add_argument("--frames",nargs=3,type=int,metavar=("FIRST","LAST","EVERY"),default=(60,480,60))
    parser.add_argument("--max",type=int)
    parser.add_argument("--fps",type=int,default=30)
    parser.add_argument("--resolution",nargs=2,type=int,default=(1280,720))
    parser.add_argument("--clean",action="store_true")
    parser.add_argument("--network",choices=("v17","v19"),default="v17")
    parser.add_argument("--pair",type=name)
    parser.add_argument("--setting",nargs=2,action="append",default=[],metavar=("KEY","VALUE"))
    parser.add_argument("--save-hold",action="store_true",help="Ask Fieldbook to save and finish after an EARN HOLD")
    parser.add_argument("--save-frame",type=int,default=0,help="Keep a confirmed HOLD on screen until this recorded PNG exists")
    parser.add_argument("--timeout",type=float,default=1800)
    args = parser.parse_args()
    base = args.root.resolve(strict=True)
    exe = (base/"probes"/(args.exe+".exe")).resolve(strict=True)
    dual = args.mode in ("host","guest")
    if dual != bool(args.pair):
        parser.error("Host and guest each require the same --pair name")
    cat = args.mode.startswith("cat")
    if cat and (args.compact or args.slot_copy or not args.clean): parser.error("Use --clean for the separate home study")
    assets = (base/(args.assets or ("bots" if args.industry else "home" if cat else "wald" if args.compact else args.network if dual else "v19"))).resolve(strict=True)
    private = Path.home()/".eisplanet-film"/"private"
    case = private/args.take
    case.mkdir(parents=True,exist_ok=False)
    slot_name = "world.forest-globe-compact-checkpoint" if args.compact else "world.forest-globe-compact-extended-checkpoint"
    slot = case/slot_name
    source = None
    if args.slot_copy:
        if dual: parser.error("Solo saves only")
        source = private/args.slot_copy/slot_name
        if not source.is_file() or source.is_symlink() or source.resolve().parent!=private/args.slot_copy:
            parser.error("Missing film checkpoint")
        shutil.copyfile(source,slot)
        assert sha(slot)==sha(source)
    dest = base/"captures"/args.take
    dest.mkdir(parents=True,exist_ok=False)
    logs = base/"logs"
    logs.mkdir(exist_ok=True)
    env = {k:v for k,v in os.environ.items() if not k.upper().startswith(("FOREST_","FILM_")) and k.upper() not in ("BEVY_ASSET_ROOT","CARGO_MANIFEST_DIR")}
    first,last,every=args.frames
    if args.save_frame and (not args.save_hold or not first<=args.save_frame<=last or args.save_frame%every):
        parser.error("--save-frame requires --save-hold and an actual recorded frame")
    keys = dict(MODE=args.mode, WIDTH=args.resolution[0], HEIGHT=args.resolution[1],
        FPS=args.fps,FIRST=first,LAST=last,EVERY=every,MAX=args.max or last+40,
        CONTINUE=int(source is not None),HUD="off" if args.clean else "on")
    for k,v in args.setting:
        if not re.fullmatch("[A-Z_]{1,30}",k) or k in (*keys,"DIR","SYNC"): parser.error("invalid key")
        keys[k]=v
    env.update({"FILM_"+k:str(v) for k,v in keys.items()})
    env["FILM_DIR"]=str(dest)
    if args.recipe:
        for f in ("rail.tsv","controls.tsv"):
            if (args.recipe/f).is_file(): shutil.copyfile(args.recipe/f,dest/f)
        env["FILM_RECIPE"]=str(dest)
    flags = dict(ASSET_ROOT=assets,OWNER_TREE_BANK=1,WEATHER=1,VISUAL_PROFILE="high",
                 FIELDBOOK=1,SESSION_NETWORK_SCOPE="local",BOOK_LANGUAGE_FILE=case/"language.forest-language",
                 BOOK_AUDIO_FILE=case/"audio.forest-audio")
    if args.size!="legacy": flags["PLANET_SIZE"]=args.size
    features = ["EXTENDED","NORMAL_WORLD","CONFIGURED_HEAT","INDUSTRY","ROBOT_POWER"]
    if dual:
        sync = private/("crew-"+args.pair)
        invite = sync/"invite.forest-join"
        features.extend(["COMPACT_EXTENDED_NETWORK","HD_COMBINED_V17","HOST_FLEET",
                         "GUEST_CONFIGURED_V10","HOST_BREATH_V11","HOST_TOOLS_V13"])
        if args.network=="v19": features.append("HD_COMBINED_GENERATOR")
        if args.mode=="host":
            sync.mkdir(exist_ok=False)
            key="BOOK_COMPACT_ROBOT_POWER_"+args.network.upper()+"_HOST_SLOT"
            ext = "generator-v19" if args.network=="v19" else "v17"
            flags[key]=case/("host.forest-globe-compact-extended-host-hd-combined-"+ext+"-checkpoint")
            flags["BOOK_TICKET_OUT"]=invite
        else:
            if not invite.is_file():
                parser.error("Start guest only when host invitation exists")
            flags.update(PLANET_SIZE_RESTART=1, PLANET_JOIN_FILE=invite)
        env["FILM_SYNC"]=str(sync)
    else:
        features.extend(["NORMAL_STATION","NORMAL_STATION_COMPACT","NORMAL_STATION_INDUSTRY",
                         "STORAGE_POWER","JETPACK","ROBOT_TRACKS","GAS_GENERATOR"])
        flags["BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT"]=slot
    flags.update({"FIELDBOOK_"+flag:1 for flag in features})
    extra = []
    if args.industry:
        if cat or dual or args.compact: parser.error("Industry is a separate solo profile")
        flags = {k:v for k,v in flags.items() if k in ("ASSET_ROOT","WEATHER","VISUAL_PROFILE","FIELDBOOK","SESSION_NETWORK_SCOPE","BOOK_LANGUAGE_FILE","BOOK_AUDIO_FILE","FIELDBOOK_EXTENDED","FIELDBOOK_INDUSTRY","FIELDBOOK_CONFIGURED_HEAT")}
        flags["FIELDBOOK_COMPACT_EXTENDED_NETWORK"]=1
        flags["BOOK_COMPACT_EXTENDED_SOLO_SLOT"]=slot
    if args.compact:
        flags = {k:v for k,v in flags.items() if k in ("ASSET_ROOT","WEATHER","VISUAL_PROFILE","FIELDBOOK","SESSION_NETWORK_SCOPE","BOOK_LANGUAGE_FILE","BOOK_AUDIO_FILE","BOOK_TICKET_OUT","PLANET_JOIN_FILE")}
        if dual:
            flags["FIELDBOOK_COMPACT_NETWORK"]=1
            if args.mode=="guest": env["FILM_JOIN"]=str(flags.pop("PLANET_JOIN_FILE"))
            if args.mode=="host": flags["BOOK_COMPACT_HOST_SLOT"]=case/"host.forest-globe-compact-checkpoint"
        else:
            flags["FIELDBOOK_COMPACT_SOLO"]=1
            flags["BOOK_COMPACT_SOLO_SLOT"]=slot
    if cat:
        extra=["--gesamtprobe"]
        flags=dict(ASSET_ROOT=assets,VISUAL_PROFILE="high",VISUAL_MOOD="apricot-evening",CAT_SECONDS=args.cat_time)
    if args.mood: flags["VISUAL_MOOD"]=args.mood
    env.update({"FOREST_"+k:str(v) for k,v in flags.items()})
    metadata = dict(take=args.take,internal=True,extra=extra,executable_sha256=sha(exe),director=keys,
        build=json.loads(exe.with_suffix(".json").read_text(encoding="utf-8")),
        manifest_sha256=sha(assets/"forest/asset-manifest.json"),
        assets=assets.name, profile={k:v for k,v in flags.items() if not isinstance(v,Path)},
        resumed=args.slot_copy,source_sha256=sha(source) if source else None)
    metadata.update(request=dict(size=args.size,recipe=args.recipe.name if args.recipe else None,
                                 wait_for_png=args.save_frame,save_hold=args.save_hold))
    def write():
        (dest/"take.json").write_text(json.dumps(metadata,indent=2,ensure_ascii=False)+"\n", encoding="utf-8")
    write()
    with (logs/(args.take+".log")).open("xb") as log:
        begin=time.monotonic()
        child=subprocess.Popen([str(exe),*extra],cwd=dest,env=env,stdout=log,stderr=subprocess.STDOUT,
                               stdin=subprocess.DEVNULL,creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
        print("PRIVATE",args.take,child.pid,flush=True)
        try:
            if args.save_hold:
                deadline=begin+args.timeout
                asked=0.
                holding=False
                carry=b""
                with (logs/(args.take+".log")).open('rb') as monitor:
                    while child.poll() is None and time.monotonic()<deadline:
                        lines=carry+monitor.read()
                        carry=lines[-18:]
                        holding=holding or b'EARN HOLD ' in lines
                        if not asked and holding and (not args.save_frame or (dest/('f-%07d.png'%args.save_frame)).exists()):
                            (dest/"save").touch()
                            asked=time.monotonic()
                        if b'EARN BLOCK ' in lines or (asked and ((slot.exists() and time.monotonic()-asked>3 and
                           (not source or sha(source)!=sha(slot))) or time.monotonic()-asked>100)):
                            (dest/"stop").touch()
                            break
                        time.sleep(.25)
            code = child.wait(timeout=max(5,args.timeout-(time.monotonic()-begin)))
        except (KeyboardInterrupt,subprocess.TimeoutExpired):
            (dest/"stop").touch()
            try: code=child.wait(timeout=45)
            except subprocess.TimeoutExpired:
                child.terminate()
                code=child.wait()
        metadata.update(returncode=code,wall_s=round(time.monotonic()-begin,3),frames=len(list(dest.glob("f-*.png"))))
        if slot.exists(): metadata["checkpoint_sha256"]=sha(slot)
        write()
        print("END",args.take,code,metadata["frames"],metadata["wall_s"],flush=True)
        raise SystemExit(code)

if __name__=="__main__": main()
