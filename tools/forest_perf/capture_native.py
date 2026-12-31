#!/usr/bin/env python3
"""E353 standalone native capture; no builds, no existing save, no forced exit."""
import argparse
from collections import defaultdict
import csv
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile
import time

from analyze import digest, frame_stats
from trace_analyze import parse_trace, shared_native_frame_rows, pulse_chain

SHA = re.compile(r"[0-9a-f]{64}")
COMMIT = re.compile(r"[0-9a-f]{40}")
BASE = Path(__file__).resolve().parent
SLOT = "e353.forest-globe-compact-checkpoint"
MANIFEST = Path("forest/asset-manifest.json")
PROFILE_FILTERS = {
    # Dynamic span-field matching was tested against actual tracing-subscriber:
    # both matching and nonmatching generic system spans still reach the layer.
    # This static-target profile keeps coarse schedules and actual game markers.
    "coarse-native": "warn,forest_planet_global_play=info,bevy_app=info,"
        "bevy_ecs::schedule::schedule=info,bevy_render::pipelined_rendering=info,"
        "bevy_ecs::system::function_system=warn,bevy_ecs::query::state=warn,"
        "bevy_ecs::schedule::executor=warn,bevy_render::renderer::render_context=warn",
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify_stage(root, expected, source):
    manifest = root / MANIFEST
    require(SHA.fullmatch(expected) and digest(manifest) == expected, "asset manifest SHA mismatch")
    data = json.loads(manifest.read_text(encoding="utf-8-sig"))
    require(COMMIT.fullmatch(source) and data.get("source_commit") == source, "asset stage source mismatch")
    files = data.get("files")
    require(isinstance(files, dict) and files, "empty asset stage manifest")
    seen = {}
    for meta in files.values():
        relative = PurePosixPath(meta["path"])
        require(not relative.is_absolute() and ".." not in relative.parts and
                all(":" not in p and "\\" not in p for p in relative.parts), "invalid asset path")
        file = root.joinpath(*relative.parts)
        resolved = file.resolve(strict=True)
        require(resolved.is_relative_to(root) and file.is_file(), "asset not in verified stage")
        signature = (meta["bytes"], meta["sha256"])
        key = str(resolved).casefold() if os.name == "nt" else str(resolved)
        if key in seen:
            require(seen[key] == signature, "conflicting stage aliases")
            continue
        require(isinstance(signature[0], int) and SHA.fullmatch(signature[1]) and
                file.stat().st_size == signature[0] and digest(file) == signature[1],
                f"staged asset differs: {relative}")
        seen[key] = signature
    return manifest, len(seen)


def child_env(prior, assets, run, private, diagnostic, scripted=False, overflow=False, bounded_seconds=None, profile_filter=None, road_async=None):
    env = {k:v for k,v in prior.items() if not k.upper().startswith(("FOREST_", "RESTSCANNER_", "WGPU_"))
           and k.upper() not in ("TRACE_CHROME", "RUST_LOG")}
    env.update(FOREST_ASSET_ROOT=str(assets), FOREST_FIELDBOOK="1",
               FOREST_FIELDBOOK_COMPACT_SOLO="1", FOREST_BOOK_COMPACT_SOLO_SLOT=str(private / SLOT),
               FOREST_SNOW_ASYNC="1", FOREST_SNOW_PROFILE="1",
               FOREST_PERF_FRAMES=str(run / "frames.csv"))
    if scripted:
        env.update(FOREST_LIFE_PROOF=str(run / "life-proof"),FOREST_LIFE_PROOF_HOME="1")
    if overflow:
        env.update(FOREST_SNOW_PAGES="overflow-probe")
    if bounded_seconds is not None:
        require(diagnostic and scripted and 8<=bounded_seconds<=12,"bounded capture requires scripted diagnostic and 8..12 seconds")
        env.update(FOREST_PERF_BOUNDED_SECONDS=str(bounded_seconds))
    if profile_filter is not None:
        require(diagnostic and profile_filter in PROFILE_FILTERS,"profile filter requires a reviewed diagnostic preset")
        env.update(RUST_LOG=PROFILE_FILTERS[profile_filter])
    if road_async is not None:
        require(type(road_async) is int and road_async in (0,1) and diagnostic and scripted and bounded_seconds is not None and not overflow,
                "road A/B mode requires bounded scripted diagnostic without snow overflow probe")
        env.update(FOREST_ROAD_ASYNC=str(road_async))
    if diagnostic:
        env.update(TRACE_CHROME=str(run / "chrome-cpu.json"), FOREST_PERF_TRACE_MARKERS="1")
    return env


def raw_frames(path):
    """Retain every valid raw interval, including phase transitions and deferred loading.
    'loading_after_play' is observational, not proof it was resident refinement."""
    groups = defaultdict(list)
    runs = []
    late = []
    prior = None
    appeared = False
    with path.open(newline="", encoding="utf-8-sig") as f:
        for r in csv.DictReader(f):
            i, elapsed, gap = (int(r[k]) for k in ("frame","elapsed_ns","app_gap_ns"))
            w,h = int(r["width"]),int(r["height"])
            phase, focus, present = r["phase"],r["focused"],r["present_mode"]
            require(i > 0 and 0 < gap <= elapsed and w >= 0 and h >= 0 and phase in
                    ("menu","loading","play","fatal") and focus in ("true","false") and bool(present),
                    "malformed native timing row")
            if prior:
                require(i > prior[0] and elapsed > prior[1], "nonmonotonic raw frame")
                if i == prior[0]+1:
                    require(elapsed == prior[1]+gap, "raw contiguous elapsed mismatch")
            label = ("loading_after_play" if appeared else "initial_loading") if phase == "loading" else phase
            appeared |= phase == "play"
            sig=(label,w,h,focus,present)
            ms=gap/1e6
            groups[sig].append(ms)
            if not runs or runs[-1]["signature"] != sig or not prior or i != prior[0]+1:
                runs.append(dict(signature=sig,first_frame=i,last_frame=i,values=[]))
            runs[-1]["last_frame"]=i
            runs[-1]["values"].append(ms)
            late.append(dict(frame=i,phase=phase,label=label,elapsed_ns=elapsed,gap_ms=ms,
                             width=w,height=h,focused=focus,present_mode=present))
            prior=(i,elapsed)
    require(bool(late), "empty native frame CSV")
    return dict(scope="raw app Last-to-Last intervals including transitions and zero-extent windows; loading_after_play is not proven snow refinement; no display FPS",
                rows=len(late), observed_play=appeared,
                groups=[dict(signature=k,metrics=frame_stats(v)) for k,v in groups.items()],
                runs=[{**{k:v for k,v in r.items() if k!="values"},"metrics":frame_stats(r["values"])} for r in runs],
                slowest_rows=sorted(late,key=lambda r:r["gap_ms"],reverse=True)[:30])


def validate_trace(trace, frames, max_mib, require_manual_chain=True, allow_open_tail=False):
    require(trace.stat().st_size <= max_mib*1024*1024, "trace exceeds cap; use shorter recording")
    def invalid(_):
        raise ValueError("nonfinite trace JSON")
    data=json.loads(trace.read_text(encoding="utf-8-sig"),parse_constant=invalid)
    spans,_,counts=parse_trace(data)
    require(spans and not any(counts.get(k,0) for k in
            ("malformed","unmatched_end","mismatched_end")), "invalid/incomplete synchronous trace")
    unmatched=counts.get("unmatched_begin",0)
    require(not unmatched or allow_open_tail,"unmatched begin in trace")
    # AppExit can finish Chrome JSON while an outer App/Render scope remains open.
    # Never infer the omitted durations; this is a partial diagnostic only.
    rows, anchors=shared_native_frame_rows(frames,spans)
    pulse=pulse_chain(spans,rows,anchors["pid"])
    pairs=pulse["observed_unique_stage_pairs_even_if_chain_incomplete"]
    require(not pulse["malformed"], "malformed E353 pulse marker")
    observed=all(pairs[k] is not None for k in ("input_to_enqueue","enqueue_to_worker_begin",
                    "worker_begin_to_worker_end","worker_end_to_publish"))
    if require_manual_chain:
        require(observed,"missing actual E353 input/enqueue/worker/current-publication marker witness")
    return dict(anchors=anchors,pulses=pulse,manual_stage_pairs_observed=observed,
                manual_stage_pairs_required=require_manual_chain,unmatched_open_tail=unmatched,
                integrity="complete_json_open_spans_omitted" if unmatched else "complete_synchronous_pairs")


def bounded_exit_witness(log):
    pattern=re.compile(r"FOREST_PERF_BOUNDED_CUTOFF reason=(play_budget|overall_60s|trace_high_water|trace_stat_unavailable|frame_csv_failed) play_frames=(\d+) elapsed_ms=(\d+) trace_bytes=(\d+)")
    found=[]
    with log.open(encoding="utf-8-sig",errors="replace") as f:
        for line in f:
            m=pattern.fullmatch(line.strip())
            if m:
                found.append(dict(reason=m[1],play_frames=int(m[2]),elapsed_ms=int(m[3]),trace_bytes=int(m[4])))
    require(len(found)<=1,"multiple bounded cutoff witnesses")
    return found[0] if found else None


def scripted_exit_witness(log, exit_code):
    """Distinguish a known terminal proof report from an arbitrary crash.
    Explicit proof failure is preserved for trace diagnostics, never success."""
    with log.open(encoding="utf-8-sig",errors="replace") as f:
        terminal=[line.strip() for line in f if line.startswith(("E339_PROOF timeout",
            "E339_PROOF FAIL ", "E330_REAL FAIL ", "E339_PROOF done",
            "E339_PROOF partial without lake"))]
    last=terminal[-1] if terminal else None
    if exit_code==0:
        return "proof_reports_done" if last=="E339_PROOF done" else "clean_exit_without_proof_done"
    require(last is not None and last!="E339_PROOF done","unknown nonzero game exit, not a confirmed proof error")
    return "explicit_proof_error_not_acceptance"


def profiler_log_selection(stdout,stderr):
    """Bevy INFO instrumentation normally writes stderr; historical runs
    sometimes put it in stdout. Inspect both streams separately, never combine
    or infer ordering. Prefer actual stderr profiler markers if present."""
    def counts(path):
        result={"E343_SNOW_STAGE":0,"E247_SNOW_ASYNC_RESULT":0}
        with path.open(encoding="utf-8-sig",errors="replace") as f:
            for line in f:
                for key in result:
                    if key in line:result[key]+=1
        return result
    out,err=counts(stdout),counts(stderr)
    if any(err.values()):
        selected=stderr
        reason="actual_stderr_profiler_markers"
    elif any(out.values()):
        selected=stdout
        reason="stdout_only_profiler_fallback"
    else:
        selected=stderr
        reason="no_profiler_markers_observed_in_either_stream"
    return selected,dict(selected=selected.name,reason=reason,stdout_marker_lines=out,
                         stderr_marker_lines=err,both_streams_have_markers=bool(any(out.values()) and any(err.values())),
                         scope="one actual profiler log selected, streams never merged; no timestamp/frame correlation")


def write_json(path, obj):
    with path.open("x", encoding="utf-8") as f:
        json.dump(obj,f,indent=2,allow_nan=False)
        f.write("\n")


def exe_has_marker(path, needle):
    # Verify a reviewed flag is present in the pinned EXE without loading it all.
    carry=b""
    with path.open("rb") as f:
        while chunk:=f.read(1024*1024):
            if needle in carry+chunk:
                return True
            carry=chunk[-len(needle):]
    return False


def main():
    if len(sys.argv)>1 and sys.argv[1]=="raw":
        p=argparse.ArgumentParser(description="Raw existing CSV diagnostic only; not artifact-verified capture")
        p.add_argument("--frames",type=Path,required=True)
        p.add_argument("--output",type=Path,required=True)
        a=p.parse_args(sys.argv[2:])
        write_json(a.output,raw_frames(a.frames))
        return 0
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--mode",choices=("normal","diagnostic"),required=True)
    p.add_argument("--exe",type=Path,required=True)
    p.add_argument("--exe-sha256",required=True)
    p.add_argument("--commit",required=True,help="full exact build source SHA")
    p.add_argument("--assets",type=Path,required=True)
    p.add_argument("--asset-sha256",required=True)
    p.add_argument("--asset-source",required=True,help="exact stage source SHA, independently recorded")
    p.add_argument("--run-dir",type=Path,required=True)
    p.add_argument("--scenario",required=True)
    p.add_argument("--settings",required=True,help="requested same scene/resolution/present/graphics, checked with output")
    p.add_argument("--max-mib",type=int,default=128)
    p.add_argument("--telemetry",action="store_true",help="optional adapter/process sampling, matching setting in both runs")
    p.add_argument("--scripted-cold-home",action="store_true",help="existing E339 cold-home proof; no manual input or forced exit")
    p.add_argument("--overflow-probe",action="store_true",help="explicit FOREST_SNOW_PAGES=overflow-probe; only on reviewed compatible build")
    p.add_argument("--bounded-seconds",type=int,choices=range(8,13),help="reviewed bounded native cutoff build; scripted diagnostic only")
    p.add_argument("--profile-filter",choices=tuple(PROFILE_FILTERS),help="reviewed static-target RUST_LOG preset; diagnostic only")
    p.add_argument("--road-async",type=int,choices=(0,1),help="explicit matched sync/async road comparison, bounded scripted diagnostic only")
    p.add_argument("--preflight",action="store_true",help="do not launch or create run; still verify hashes")
    a=p.parse_args()
    require(os.name=="nt","Windows capture only")
    require(a.profile_filter is None or a.mode=="diagnostic","profile filter requires diagnostic mode")
    require(a.bounded_seconds is None or a.scripted_cold_home and a.mode=="diagnostic",
            "bounded seconds require scripted diagnostic")
    require(a.road_async is None or a.mode=="diagnostic" and a.scripted_cold_home and a.bounded_seconds is not None and not a.overflow_probe,
            "road A/B mode requires bounded scripted diagnostic without snow overflow probe")
    if a.bounded_seconds is not None:
        # Explicit reviewed native executable, not an old build that silently
        # ignores the environment flag. Verify marker literal in pinned bytes
        # without reading the whole executable into RAM.
        require(exe_has_marker(a.exe,b"FOREST_PERF_BOUNDED_SECONDS"),"pinned EXE lacks bounded capture implementation marker")
    if a.road_async is not None:
        require(exe_has_marker(a.exe,b"FOREST_ROAD_ASYNC"),"pinned EXE lacks road mode implementation marker")
    require(COMMIT.fullmatch(a.commit) and 1<=a.max_mib<=512,"invalid build commit or trace size cap")
    exe=a.exe.resolve(strict=True)
    assets=a.assets.resolve(strict=True)
    require(exe.is_file() and SHA.fullmatch(a.exe_sha256) and digest(exe)==a.exe_sha256,"EXE SHA mismatch")
    manifest, file_count=verify_stage(assets,a.asset_sha256,a.asset_source)
    run=a.run_dir.parent.resolve(strict=True)/a.run_dir.name
    require(a.run_dir.is_absolute() and not os.path.lexists(run) and not run.is_relative_to(assets)
            and not assets.is_relative_to(run),"fresh output directory outside stage required")
    meta=dict(mode=a.mode,commit=a.commit,exe=str(exe),exe_sha256=a.exe_sha256,
              asset_manifest_sha256=a.asset_sha256,asset_source=a.asset_source,verified_asset_paths=file_count,
              scenario=a.scenario,settings=a.settings,profile="dev-eisplanet-opt2"+("+perf-chrome-trace" if a.mode=="diagnostic" else ""),
              telemetry=a.telemetry,scripted_cold_home=a.scripted_cold_home,overflow_probe=a.overflow_probe,
              bounded_seconds=a.bounded_seconds,profile_filter=a.profile_filter,rust_log_filter=PROFILE_FILTERS.get(a.profile_filter),
              max_mib=a.max_mib,road_async=a.road_async,
              scope=("fresh legacy direct Compact Solo; existing scripted cold-home proof; AppExit" if a.scripted_cold_home
                     else "fresh legacy direct Compact Solo; manual real input; app close normally"))
    if a.preflight:
        print(json.dumps(meta,indent=2)); return 0
    run.mkdir(exist_ok=False)
    require(run.resolve(strict=True)==run,"output redirected")
    private=Path(tempfile.mkdtemp(prefix=".e353-native-",dir=Path.home().resolve(strict=True)))
    require(private.parent==Path.home().resolve(strict=True),"private slot not under owner home")
    env=child_env(os.environ,assets,run,private,a.mode=="diagnostic",a.scripted_cold_home,a.overflow_probe,a.bounded_seconds,a.profile_filter,a.road_async)
    write_json(run/"capture.json",meta)
    print("New private test only. Start Solo, compare chosen settings, real heat input for 5–10 seconds, close using normal game/window exit.",flush=True)
    with (run/"game-out.log").open("xb") as out,(run/"game-err.log").open("xb") as err:
        proc=subprocess.Popen([str(exe)],cwd=run,env=env,stdout=out,stderr=err,
                              creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
        collector=None
        if a.telemetry:
            collector=subprocess.Popen(["powershell","-NoProfile","-File",str(BASE/"capture_windows.ps1"),
                "-GamePid",str(proc.pid),"-ExpectedExe",str(exe),"-Out",str(run/"telemetry.csv"),"-Seconds","300"])
        try:
            while proc.poll() is None:
                if a.mode=="diagnostic":
                    trace=run/"chrome-cpu.json"
                    if trace.exists() and trace.stat().st_size>a.max_mib*1024*1024:
                        print("Trace cap exceeded. Close the game normally NOW; oversized capture will be rejected.",flush=True)
                        proc.wait(); break
                time.sleep(1)
        except KeyboardInterrupt:
            print("Wrapper interrupted; game not killed. Close the game normally; capture is not accepted.",flush=True)
            return 2
        if collector is not None:
            collector.wait()
            require(collector.returncode==0,"telemetry collector failed")
        if not a.scripted_cold_home:
            require(proc.returncode==0,"game did not exit cleanly")
    exit_witness=scripted_exit_witness(run/"game-out.log",proc.returncode) if a.scripted_cold_home else "manual_clean_exit"
    cutoff=bounded_exit_witness(run/"game-out.log") if a.bounded_seconds is not None else None
    if a.bounded_seconds is not None and cutoff is None:
        require(exit_witness in ("proof_reports_done","explicit_proof_error_not_acceptance"),
                "bounded capture ended without actual native cutoff or explicit proof terminal witness")
    if cutoff is not None:
        require(proc.returncode==0,"bounded native cutoff did not exit cleanly")
        exit_witness="bounded_diagnostic_cutoff_not_acceptance"
    # Hash consistency and real observations; explicit script failure remains failure.
    require(digest(exe)==a.exe_sha256 and digest(manifest)==a.asset_sha256,"artifact changed during capture")
    raw=raw_frames(run/"frames.csv")
    write_json(run/"raw-frames.json",raw)
    require(raw["observed_play"],"no actual play phase; no baseline")
    profiler_log,profiler_selection=profiler_log_selection(run/"game-out.log",run/"game-err.log")
    write_json(run/"profiler-log-selection.json",profiler_selection)
    normal_cmd=[str(BASE/"analyze.py"),"--frames",str(run/"frames.csv"),"--native-log",str(profiler_log),
                "--exe",str(exe),"--asset-manifest",str(manifest),"--commit",a.commit,"--profile",meta["profile"],
                "--scenario",a.scenario,"--settings",a.settings,"--output",str(run/"metrics.json")]
    if a.telemetry: normal_cmd += ["--telemetry",str(run/"telemetry.csv")]
    # The existing strict play analyzer may reject too-short observations; raw report remains.
    normal_exit=subprocess.run([sys.executable,"-B",*normal_cmd]).returncode
    trace_witness=None
    if a.mode=="diagnostic":
        trace_witness=validate_trace(run/"chrome-cpu.json",run/"frames.csv",a.max_mib,
                                     require_manual_chain=not a.scripted_cold_home,allow_open_tail=cutoff is not None)
        write_json(run/"trace-witness.json",trace_witness)
        trace_exit=subprocess.run([sys.executable,"-B",str(BASE/"trace_analyze.py"),"--trace",str(run/"chrome-cpu.json"),
                        "--frames",str(run/"frames.csv"),"--shared-frame-ids","--native-log",str(profiler_log),
                        "--exe",str(exe),"--asset-manifest",str(manifest),"--commit",a.commit,"--profile",meta["profile"],
                        "--scenario",a.scenario,"--max-mib",str(a.max_mib),"--output",str(run/"trace-analysis.json")]).returncode
        require(trace_exit==(2 if trace_witness["unmatched_open_tail"] else 0)
                and (run/"trace-analysis.json").is_file(),"strict trace analyzer failed")
    partial_trace=trace_witness is not None and trace_witness["unmatched_open_tail"]>0
    bounded_failed=cutoff is not None and cutoff["reason"] in ("trace_stat_unavailable","frame_csv_failed")
    status=("captured_bounded_diagnostic_safety_failure_not_acceptance" if bounded_failed else
            "captured_bounded_partial_trace_not_acceptance" if partial_trace else
            "captured_bounded_diagnostic_cutoff_not_acceptance" if cutoff is not None else
            "captured_diagnostic_not_acceptance" if proc.returncode==0 else "captured_explicit_proof_failure_not_acceptance")
    write_json(run/"capture-result.json",dict(status=status,game_exit=proc.returncode,exit_witness=exit_witness,
                native_metrics_exit=normal_exit,raw_rows=raw["rows"],bounded_cutoff=cutoff,road_async=a.road_async,
                profiler_log=profiler_selection["selected"],profiler_log_reason=profiler_selection["reason"],
                manual_stage_pairs_observed=trace_witness["manual_stage_pairs_observed"] if trace_witness else None,
                full_e339_acceptance=False,manual_causality_acceptance=False))
    return 0 if proc.returncode==0 and not bounded_failed and not partial_trace else 2


if __name__=="__main__":
    try:
        raise SystemExit(main())
    except (OSError,ValueError,TypeError,KeyError,subprocess.CalledProcessError) as e:
        raise SystemExit(f"Capture refused: {e}")
