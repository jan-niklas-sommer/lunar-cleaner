"""E154 native proof runner: actual gameplay, mesh states, timestamps and captures.
No game launch without explicit --execute. Not an acceptance report.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import struct
import subprocess
import sys
import time

sys.dont_write_bytecode=True


@dataclass(frozen=True)
class Case:
    name:str
    case:str
    phases:tuple[str,...]
    env:dict


CASES=(
    Case("tool-ego","tool:bunsenbrenner",("cold","sustained","release","cooled","reheated","switch","switched_cold","reselected_cold"),
         dict(EISPLANET_REVIEW_TOOL_PHASE="wear")),
    Case("tool-partner","tool-partner:bunsenbrenner",("cold","sustained","release","cooled","reheated","switch","switched_cold","reselected_cold"),
         dict(EISPLANET_REVIEW_TOOL_PHASE="wear")),
    Case("vehicle-exterior","vehicle:unimog",("cold","driving","warm_end"),dict(EISPLANET_REVIEW_WORK="0")),
    Case("vehicle-cabin","vehicle:unimog",("cabin_cold","cabin_driving","cabin_warm_end"),
         dict(EISPLANET_REVIEW_WORK="0",EISPLANET_REVIEW_COCKPIT="1")),
    Case("pipe","machines:network",("dry","flow","flow_end","dry_again"),dict(EISPLANET_MACHINE_VIEW="pipes")),
    Case("network","machines:network",("dry","flow","flow_end","dry_again"),dict(EISPLANET_MACHINE_VIEW="network")),
    Case("station-roof","station:wear-roof",("station_cold",),{}),
    Case("station-bench","station:wear-bench",("station_cold",),{}),
)
GPU_CASE=Case("gpu","machines:network",(),dict(EISPLANET_MACHINE_VIEW="network",EISPLANET_WEAR_PERF="1"))


def sha(path):
    with Path(path).open("rb") as f:
        h=hashlib.sha256()
        for block in iter(lambda:f.read(1024*1024),b""):h.update(block)
    return h.hexdigest()


def json_lines(lines,marker):
    result=[]
    for line in lines:
        if marker not in line:continue
        raw=line.split(marker,1)[1].strip()
        try:value=json.loads(raw)
        except ValueError as exc:raise ValueError(f"{marker}: invalid marker {raw}") from exc
        if not isinstance(value,dict):raise ValueError(f"{marker}: object expected")
        result.append(value)
    return result


def finite_number(record,key):
    v=record.get(key)
    if type(v) not in (int,float) or not math.isfinite(v):
        raise ValueError(f"{record.get('phase')}: missing real numeric observation {key}")
    return v


def expect(record,key,want):
    if record.get(key)!=want:
        raise ValueError(f"{record.get('phase')}: {key} {record.get(key)!r} != {want!r}")


def png_size(file):
    with file.open("rb") as f:data=f.read(24)
    if data[:8]!=b"\x89PNG\r\n\x1a\n" or len(data)!=24:
        raise ValueError(f"{file}: invalid PNG")
    return struct.unpack(">II",data[16:24])


def validate_size(file,width,height):
    w,h=png_size(file)
    if abs(w-width)>1 or h!=height:
        raise ValueError(f"{file}: actual physical {w}x{h}, expected {width}x{height}")


def phase_states(case,lines,wear):
    # Every phase marker is emitted only after actual state confirmation.
    # No assumption "inactive" merely from sending an input event.
    phases=json_lines(lines,"E154_PHASE ")
    obs=json_lines(lines,"E154_OBSERVE ")
    if not phases or not obs:raise ValueError("actual E154 phase/observation markers missing")
    result={}
    for phase in case.phases:
        match=[p for p in phases if p.get("phase")==phase]
        if len(match)!=1:raise ValueError(f"{case.name}: phase {phase} found {len(match)} times")
        marker=match[0]
        expect(marker,"ready",True)
        frame=finite_number(marker,"frame"); t=finite_number(marker,"t_s")
        samples=[o for o in obs if o.get("phase")==phase and o.get("case")==case.case
                 and finite_number(o,"frame")>=frame]
        if not samples:raise ValueError(f"{case.name}/{phase}: no measured state")
        record=min(samples,key=lambda o:o["frame"])
        if record["frame"]>frame+8:raise ValueError(f"{case.name}/{phase}: state too far from marker")
        result[phase]=dict(marker=marker,observed=record)
    if list(case.phases)!=sorted(case.phases,key=lambda p:result[p]["marker"]["frame"]):
        raise ValueError("phase order invalid")
    def ob(k):return result[k]["observed"]
    if case.name.startswith("tool"):
        for p in ("cold","release","cooled","switched_cold","reselected_cold"):
            expect(ob(p),"active",False)
        for p in ("sustained","reheated"):
            expect(ob(p),"active",True);expect(ob(p),"confirmed_use",True)
        expect(ob("switched_cold"),"key","atem");expect(ob("reselected_cold"),"key","bunsenbrenner")
        if wear:
            for p in ("cold","cooled","switched_cold","reselected_cold"):
                if finite_number(ob(p),"heat_max")>1:raise ValueError(f"{p}: visible residual heat")
            if finite_number(ob("sustained"),"heat_max")<32 or finite_number(ob("reheated"),"heat_max")<32:
                raise ValueError("sustained real use never produced heat")
            expect(ob("switched_cold"),"stale_hot_mounts",0)
    elif case.name.startswith("vehicle"):
        a,b,c=case.phases
        expect(ob(a),"active",False);expect(ob(b),"active",True)
        if wear:
            if finite_number(ob(a),"frost_max")-finite_number(ob(c),"frost_max")<32:
                raise ValueError("vehicle frost did not visibly reduce during real movement")
            for p in case.phases:
                expect(ob(p),"snow_in_cabin",False)
                if finite_number(ob(p),"frost_excluded_max")>0:
                    raise ValueError("forbidden cabin frost tag")
        if "cabin" in case.name:
            for p in case.phases:expect(ob(p),"cockpit",True)
    elif case.name.startswith("station"):
        if wear and finite_number(ob("station_cold"),"frost_max")<32:
            raise ValueError("actual station roof lacks its cold frost tag")
    else:
        for p in ("dry","flow_end","dry_again"):
            if finite_number(ob(p),"transfer_amount")!=0 or ob(p).get("gas_flow")!=[]:
                raise ValueError(f"{p}: not a verified zero-transfer interval")
        if finite_number(ob("flow"),"transfer_amount")<=0 or not ob("flow").get("gas_flow"):
            raise ValueError("no actual gas transfer at the imaged pipe")
        if wear:
            if finite_number(ob("flow"),"wet_max")<32:
                raise ValueError("real flowing line did not show wet state")
            if max(finite_number(ob("dry"),"wet_max"),finite_number(ob("dry_again"),"wet_max"))>2:
                raise ValueError("idle pipe remained visibly wet")
    # Shared assets/local eligibility. Missing/exclusions are failures, never
    # interpreted as zero. Actual counts come from instance/mesh queries.
    if wear:
        for phase in case.phases:
            rec=ob(phase)
            if finite_number(rec,"eligible_meshes")<1 and rec.get("key")!="atem":
                raise ValueError(f"{phase}: no eligible imported region")
            for key in ("heat_excluded_max","frost_excluded_max","wet_excluded_max"):
                if finite_number(rec,key)!=0:raise ValueError(f"{phase}: {key} not zero")
            if finite_number(rec,"wear_sheet_handles")!=1:
                raise ValueError("wear atlas is not a single shared texture")
            if finite_number(rec,"extended_handles")>finite_number(rec,"material_mask_classes"):
                raise ValueError("unexpected material duplication beyond unique source/mask pairs")
            if finite_number(rec,"particle_material_copies")!=0:
                raise ValueError("material duplicated for particle")
    return result,obs


def nearest_frames(folder,lines,phases,phys_width,phys_height,stride):
    requests=json_lines(lines,"E154_CAPTURE ")
    captures=[]
    for r in requests:
        frame=int(finite_number(r,"frame")); t=finite_number(r,"t_s")
        # Always derive path from explicit trusted format; never accept arbitrary
        # path text from a game log.
        png=folder/"sequence"/f"frame-{frame:05d}.png"
        if not png.is_file():raise ValueError(f"{png}: requested capture missing")
        validate_size(png,phys_width,phys_height)
        captures.append((frame,t,png))
    captures.sort()
    if len(captures)<10 or any(b[1]<=a[1] for a,b in zip(captures,captures[1:])):
        raise ValueError("insufficient or non-monotone real native captures")
    selected={}
    for phase,record in phases.items():
        frame=record["observed"]["frame"]
        possible=[v for v in captures if frame<=v[0]<=frame+stride+3]
        if not possible:raise ValueError(f"{phase}: no native capture at/after observed state")
        source=possible[0][2]
        final=folder/f"phase-{phase}.png"
        shutil.copyfile(source,final)
        selected[phase]=dict(source=source.name,frame=possible[0][0],sha256=sha(final))
    return captures,selected


def clip_from_captures(ffmpeg,folder,captures):
    # Concatenate in actual timestamp order. No invented optical flow or 30Hz
    # claim. Last image held by last observed sample interval (capped).
    def quote(path):return "'"+path.resolve().as_posix().replace("'","'\\''")+"'"
    concat=[]
    durations=[]
    for a,b in zip(captures,captures[1:]):
        dt=b[1]-a[1]
        if dt<=0 or dt>2.0:raise ValueError(f"capture gap {dt:.3f}s: not acceptable as motion proof")
        durations.append(dt)
        concat+=["file "+quote(a[2]),f"duration {dt:.9f}"]
    concat+=["file "+quote(captures[-1][2]),f"duration {min(.5,durations[-1]):.9f}",
             "file "+quote(captures[-1][2])]
    manifest=folder/"native-sequence.ffconcat"
    manifest.write_text("ffconcat version 1.0\n"+"\n".join(concat)+"\n",encoding="utf-8",newline="\n")
    output=folder/"native-motion.mp4"
    proc=subprocess.run([ffmpeg,"-hide_banner","-loglevel","error","-nostdin","-n","-f","concat",
                         "-safe","0","-i",str(manifest),"-fps_mode","vfr","-an","-c:v","libx264",
                         "-pix_fmt","yuv420p","-movflags","+faststart",str(output)],
                         capture_output=True,text=True,timeout=240)
    if proc.returncode or not output.is_file():raise ValueError(f"native clip failed: {proc.stderr}")
    return dict(file=output.name,source_frames=len(captures),wall_span_s=captures[-1][1]-captures[0][1],sha256=sha(output))


def gpu_report(lines):
    caps=[s for s in lines if "E154_GPU_CAPS " in s]
    if len(caps)!=1 or "timestamp_query=true" not in caps[0] or "inside_encoders=true" not in caps[0]:
        raise ValueError("full-scene timestamp queries are not enabled")
    if not any(k in caps[0] for k in ("Vulkan","Dx12","DX12")):raise ValueError("backend does not support verified timestamp query")
    fixture=json_lines(lines,"E154_PERF_READY ")
    if len(fixture)!=1:raise ValueError("actual full scene ready marker missing")
    required=("building_count","vehicle_count","robot_count","ready_model_count","camera","layout_hash","sim_step_s")
    if any(k not in fixture[0] for k in required):raise ValueError("unverified scene composition")
    records=[]
    for s in lines:
        m=re.search(r"E154_GPU_SAMPLE sample=(\d+) read_frame=(\d+) elapsed_gpu_ms=([\d.]+)",s)
        if m:records.append((int(m[1]),int(m[2]),float(m[3])))
    if len(records)<180 or len({r[0] for r in records})!=len(records) or any(r[2]<=0.0 for r in records):
        raise ValueError(f"actual GPU samples insufficient/invalid n={len(records)}; no CPU fallback")
    values=sorted(r[2] for r in records)
    return dict(n=len(values),p50_ms=statistics.median(values),p95_ms=values[math.ceil(.95*len(values))-1],
                scope="native whole RenderGraph; GPU timestamps; excludes present and screenshot",
                caps=caps[0].split("E154_GPU_CAPS ",1)[1],scene={k:fixture[0][k] for k in required},
                samples=records)


def write_json(path,value):
    path.write_text(json.dumps(value,ensure_ascii=False,indent=2,allow_nan=False)+"\n",encoding="utf-8",newline="\n")


def run(exe,cwd,out,case,wear,width,height,dpi,frames,stride,ffmpeg,backend,perf=False):
    out.mkdir(parents=True,exist_ok=False)
    (out/"userdata").mkdir()
    if not perf:(out/"sequence").mkdir()
    env={k:v for k,v in os.environ.items() if not k.startswith(("EISPLANET_REVIEW_","EISPLANET_WEAR","EISPLANET_MACHINE_","EISPLANET_DEMO","EISPLANET_PERF"))}
    env.update(LOCALAPPDATA=str(out/"userdata"),XDG_DATA_HOME=str(out/"userdata"),
               EISPLANET_REVIEW_CASE=case.case,EISPLANET_REVIEW_WEAR="1",
               EISPLANET_REVIEW_PNG=str(out/"final.png"),
               EISPLANET_REVIEW_SIZE=f"{round(width/dpi)}x{round(height/dpi)}",
               EISPLANET_REVIEW_FRAMES=str(frames),EISPLANET_WEAR="1" if wear else "0",
               RUST_LOG="info",WGPU_BACKEND=backend,**case.env)
    if not perf:
        env["EISPLANET_REVIEW_SEQUENCE"]=str(out/"sequence")
        env["EISPLANET_REVIEW_WEAR_STRIDE"]=str(stride)
    report=dict(case=case.case,name=case.name,wear=wear,perf=perf,physical_target=[width,height],
                logical=env["EISPLANET_REVIEW_SIZE"],dpi=dpi,binary_sha256=sha(exe),cwd=str(cwd),
                review_settings={k:v for k,v in env.items() if k.startswith(("EISPLANET_","WGPU_"))})
    write_json(out/"launch.json",report)
    start=time.monotonic()
    with (out/"stdout.log").open("wb") as stdout,(out/"stderr.log").open("wb") as stderr:
        proc=subprocess.run([str(exe),"--solo"],cwd=cwd,env=env,stdout=stdout,stderr=stderr,timeout=180)
    report["wall_s"]=time.monotonic()-start
    raw=((out/"stdout.log").read_bytes()+b"\n"+(out/"stderr.log").read_bytes()).decode("utf-8","replace")
    lines=re.sub(r"\x1b\[[0-9;]*m","",raw).splitlines()
    problems=[s for s in lines if re.search(r"panicked at|AssetLoaderError|Path not found|shader compilation failed|pipeline compilation error|REVIEW machines refused",s,re.I)]
    if proc.returncode or problems or not (out/"final.png").is_file():
        raise ValueError(f"{case.name}: actual process/asset failure, see logs; exit={proc.returncode} errors={problems[:5]}")
    validate_size(out/"final.png",width,height)
    if perf:
        report["gpu"]=gpu_report(lines)
    else:
        phase_records,observations=phase_states(case,lines,wear)
        captures,selected=nearest_frames(out,lines,phase_records,width,height,stride)
        report.update(phases=phase_records,selected_native_frames=selected,observations=observations,
                      motion=clip_from_captures(ffmpeg,out,captures))
    write_json(out/"report.json",report)
    return report


def copy_baseline_assets(cwd,out,ref):
    # Work in an independent evidence tree. Never overwrite the active assets.
    commit=subprocess.check_output(["git","-C",str(cwd),"rev-parse","--verify",ref+"^{commit}"],text=True).strip()
    out.mkdir(parents=True,exist_ok=False)
    shutil.copytree(cwd/"assets",out/"assets")
    paths=[]
    for folder,names in (("transport",("cessna","g_klasse")),("work",("hovercraft","raumschiff","unimog"))):
        for name in names:
            for suffix in ("","_lod"):
                path=f"assets/models/{folder}/{name}{suffix}.glb"
                old=subprocess.check_output(["git","-C",str(cwd),"show",f"{commit}:{path}"])
                p=out/path
                new_hash=sha(p)
                p.write_bytes(old)
                paths.append(dict(path=path,old_sha256=sha(p),current_sha256=new_hash))
    write_json(out/"baseline-provenance.json",dict(ref=commit,files=paths,
        note="Same integrated binary, wear disabled; exact prior vehicle GLBs only. Station/runtime geometry remains same binary."))
    return out


def main():
    parser=argparse.ArgumentParser(__doc__)
    parser.add_argument("--exe",type=Path,required=True,help="same integrated binary, visual toggle 0/1")
    parser.add_argument("--cwd",type=Path,required=True,help="same matching assets/profile checkout")
    parser.add_argument("--out",type=Path,required=True,help="new evidence folder outside repository")
    parser.add_argument("--phase",choices=("visual","perf"),default="visual")
    parser.add_argument("--only",choices=[c.name for c in CASES])
    parser.add_argument("--dpi",type=float,default=1.5)
    parser.add_argument("--width",type=int,default=1920)
    parser.add_argument("--height",type=int,default=1080)
    parser.add_argument("--stride",type=int,default=3)
    parser.add_argument("--frames",type=int,default=1800)
    parser.add_argument("--ffmpeg",default=shutil.which("ffmpeg"))
    parser.add_argument("--backend",choices=("vulkan","dx12"),default="vulkan")
    parser.add_argument("--wear",choices=("off","on","both"),default="both",help="visual reruns only; perf always paired")
    parser.add_argument("--baseline-ref",help="optional exact pre-E154 vehicle GLBs in copied asset tree; perf only")
    parser.add_argument("--execute",action="store_true",help="requires explicitly coordinated GPU lease")
    args=parser.parse_args()
    stages=[(c,enabled) for c in CASES if args.only in (None,c.name) for enabled in ((False,True) if args.wear=="both" else (args.wear=="on",))] if args.phase=="visual" else [(GPU_CASE,enabled) for enabled in (False,True,True,False,False,True)]
    plan=[dict(case=c.case,name=c.name,wear=enabled,expected=list(c.phases)) for c,enabled in stages]
    if not args.execute:
        print(json.dumps(dict(dry_run=True,no_game_launched=True,plan=plan,baseline_ref=args.baseline_ref),indent=2))
        return
    if args.baseline_ref and args.phase!="perf":parser.error("--baseline-ref is only valid for perf")
    if args.phase=="visual" and not args.ffmpeg:parser.error("FFmpeg required for motion proof; no silent substitution")
    if args.dpi<=0 or args.width<=0 or args.height<=0 or args.stride<1:parser.error("invalid size/stride")
    exe,cwd=args.exe.resolve(strict=True),args.cwd.resolve(strict=True)
    out=args.out.resolve()
    out.mkdir(parents=True,exist_ok=False)  # No overwrite of earlier evidence.
    if args.baseline_ref:
        baseline_cwd=copy_baseline_assets(cwd,out/"baseline-assets",args.baseline_ref)
        labeled=[(GPU_CASE,k=="on",k) for order in (("old","off","on"),("on","off","old"),("off","old","on")) for k in order]
    else:
        baseline_cwd=cwd
        labeled=[(case,enabled,"on" if enabled else "off") for case,enabled in stages]
    records=[]
    for index,(case,enabled,label) in enumerate(labeled):
        name=f"{index+1:02d}-{case.name}-{label}"
        print(f"Native {name}...",flush=True)
        rec=run(exe,baseline_cwd if label=="old" else cwd,out/name,case,enabled,args.width,args.height,args.dpi,args.frames,args.stride,args.ffmpeg,args.backend,args.phase=="perf")
        rec["condition"]=label;records.append(rec)
    if args.phase=="perf":
        first=records[0]["gpu"]["scene"]
        if any(r["gpu"]["scene"]!=first or r["gpu"]["caps"]!=records[0]["gpu"]["caps"] for r in records):
            raise ValueError("A/B full-scene composition/adapter differs; invalid comparison")
        pairs=[]
        group=3 if args.baseline_ref else 2
        for i in range(0,len(records),group):
            by={r["condition"]:r["gpu"] for r in records[i:i+group]}
            x,y=by["off"],by["on"]
            pairs.append(dict(off_p50=x["p50_ms"],on_p50=y["p50_ms"],delta_p50_pct=100*(y["p50_ms"]-x["p50_ms"])/x["p50_ms"],
                              off_p95=x["p95_ms"],on_p95=y["p95_ms"],delta_p95_pct=100*(y["p95_ms"]-x["p95_ms"])/x["p95_ms"]))
            if args.baseline_ref:
                old=by["old"]
                pairs[-1].update(old_p50=old["p50_ms"],old_p95=old["p95_ms"],
                    old_to_on_p50_pct=100*(y["p50_ms"]-old["p50_ms"])/old["p50_ms"],
                    old_to_on_p95_pct=100*(y["p95_ms"]-old["p95_ms"])/old["p95_ms"])
        write_json(out/"comparison.json",dict(pairs=pairs,median_delta_p50_pct=statistics.median(p["delta_p50_pct"] for p in pairs),
                                              median_delta_p95_pct=statistics.median(p["delta_p95_pct"] for p in pairs),
                                              scope="Measured full render-graph GPU interval; old condition isolates pre-E154 vehicle GLBs, not old executable/station mesh"))
    write_json(out/"runs.json",records)
    print("Technical gates complete; actual visual A/B still requires human review. Ticket is not auto-closed.")


if __name__=="__main__":
    main()
