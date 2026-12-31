import json
from pathlib import Path
import tempfile
import unittest

from analyze import digest
from capture_native import child_env, verify_stage, raw_frames, validate_trace, scripted_exit_witness, bounded_exit_witness, profiler_log_selection, PROFILE_FILTERS, SLOT

HEADER="frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode\n"


class NativeCapture(unittest.TestCase):
    def test_isolated_normal_and_trace_environment(self):
        old={"forest_BOOK_HOST_SLOT":"secret","FOREST_PRODUCT":"1","TRACE_CHROME":"old",
             "rust_log":"trace","RESTSCANNER_PROOF":"old","KEEP":"x"}
        assets,run,private=map(Path,("assets","run","private"))
        normal=child_env(old,assets,run,private,False)
        self.assertEqual(normal["FOREST_BOOK_COMPACT_SOLO_SLOT"],str(private/SLOT))
        self.assertEqual(normal["KEEP"],"x")
        self.assertNotIn("TRACE_CHROME",normal)
        self.assertNotIn("FOREST_PERF_TRACE_MARKERS",normal)
        self.assertNotIn("forest_BOOK_HOST_SLOT",normal)
        diagnostic=child_env(old,assets,run,private,True)
        self.assertEqual(diagnostic["TRACE_CHROME"],str(run/"chrome-cpu.json"))
        self.assertEqual(diagnostic["FOREST_PERF_TRACE_MARKERS"],"1")
        self.assertNotIn("rust_log",diagnostic)
        self.assertEqual(set(diagnostic)-set(normal),{"TRACE_CHROME","FOREST_PERF_TRACE_MARKERS"})
        scripted=child_env({"FOREST_LIFE_PROOF_WARM":"1","FOREST_SNOW_PAGES":"bad"},assets,run,private,True,True)
        self.assertEqual(scripted["FOREST_LIFE_PROOF_HOME"],"1")
        self.assertEqual(scripted["FOREST_LIFE_PROOF"],str(run/"life-proof"))
        self.assertNotIn("FOREST_LIFE_PROOF_WARM",scripted)
        self.assertNotIn("FOREST_SNOW_PAGES",scripted)
        self.assertEqual(child_env({},assets,run,private,False,True,True)["FOREST_SNOW_PAGES"],"overflow-probe")
        self.assertNotIn("FOREST_LIFE_PROOF",normal)
        self.assertEqual(child_env({},assets,run,private,True,True,False,10)["FOREST_PERF_BOUNDED_SECONDS"],"10")
        self.assertNotIn("FOREST_PERF_BOUNDED_SECONDS",child_env({"FOREST_PERF_BOUNDED_SECONDS":"10"},assets,run,private,True))
        filtered=child_env({"RUST_LOG":"trace"},assets,run,private,True,profile_filter="coarse-native")
        self.assertEqual(filtered["RUST_LOG"],PROFILE_FILTERS["coarse-native"])
        self.assertNotIn("RUST_LOG",child_env({"RUST_LOG":"trace"},assets,run,private,True))
        for mode, preset in [(False,"coarse-native"),(True,"arbitrary-trace")]:
            with self.assertRaises(ValueError):child_env({},assets,run,private,mode,profile_filter=preset)
        for config in [(False,True,10),(True,False,10),(True,True,13)]:
            with self.assertRaises(ValueError):child_env({},assets,run,private,config[0],config[1],False,config[2])

    def test_real_file_manifest_pin_and_modified_asset(self):
        with tempfile.TemporaryDirectory() as td:
            root=Path(td).resolve()
            (root/"forest").mkdir()
            file=root/"file";file.write_bytes(b"a")
            manifest=root/"forest/asset-manifest.json"
            meta={"source_commit":"a"*40,"files":{"asset":{"path":"file","bytes":1,"sha256":digest(file)}}}
            manifest.write_text(json.dumps(meta))
            hash=digest(manifest)
            self.assertEqual(verify_stage(root,hash,"a"*40),(manifest,1))
            with self.assertRaises(ValueError): verify_stage(root,hash,"b"*40)
            file.write_bytes(b"b")
            with self.assertRaises(ValueError): verify_stage(root,hash,"a"*40)
            meta["files"]["asset"]["path"]="../escape"
            manifest.write_text(json.dumps(meta))
            with self.assertRaises(ValueError): verify_stage(root,digest(manifest),"a"*40)

    def test_raw_retains_phase_transitions_and_late_loading(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/"frames.csv"
            path.write_text(HEADER+"2,10000000,10000000,loading,1280,720,true,AutoNoVsync\n"
                "3,20000000,10000000,play,1280,720,true,AutoNoVsync\n"
                "4,520000000,500000000,loading,1280,720,true,AutoNoVsync\n"
                "5,540000000,20000000,play,1280,720,true,AutoNoVsync\n")
            raw=raw_frames(path)
            self.assertEqual(raw["rows"],4)
            self.assertEqual(raw["slowest_rows"][0]["frame"],4)
            by={x["signature"][0]:x["metrics"] for x in raw["groups"]}
            self.assertEqual(by["loading_after_play"]["frame_ms_max"],500)
            self.assertEqual(by["initial_loading"]["frames"],1)
            self.assertEqual(by["play"]["frames"],2)
            path.write_text(HEADER+"2,100,100,play,1,1,true,AutoVsync\n"
                "3,200,99,play,1,1,true,AutoVsync\n")
            with self.assertRaises(ValueError):raw_frames(path)

    def test_zero_extent_minimized_is_real_app_interval_not_play_fps(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/"frames.csv"
            path.write_text(HEADER+"2,100,100,play,1280,720,true,AutoVsync\n"
                "3,200,100,loading,0,0,false,AutoVsync\n")
            raw=raw_frames(path)
            self.assertEqual(raw["rows"],2)
            zero=raw["groups"][1]
            self.assertEqual(zero["signature"],("loading_after_play",0,0,"false","AutoVsync"))
            self.assertEqual(zero["metrics"]["frames"],1)

    def test_scripted_exit_is_diagnostic_not_acceptance(self):
        with tempfile.TemporaryDirectory() as td:
            log=Path(td)/"game-out.log"
            log.write_text("E339_PROOF timeout\n")
            self.assertEqual(scripted_exit_witness(log,1),"explicit_proof_error_not_acceptance")
            log.write_text("E339_PROOF done\n")
            self.assertEqual(scripted_exit_witness(log,0),"proof_reports_done")
            with self.assertRaises(ValueError): scripted_exit_witness(log,1)
            log.write_text("ordinary line\n")
            self.assertEqual(scripted_exit_witness(log,0),"clean_exit_without_proof_done")
            with self.assertRaises(ValueError): scripted_exit_witness(log,1)

    def test_actual_bounded_cutoff_witness_not_script_done(self):
        with tempfile.TemporaryDirectory() as td:
            log=Path(td)/"game-out.log"
            log.write_text("E339_PROOF done\n")
            self.assertIsNone(bounded_exit_witness(log))
            line="FOREST_PERF_BOUNDED_CUTOFF reason=play_budget play_frames=300 elapsed_ms=12000 trace_bytes=98765"
            log.write_text(line+"\n")
            self.assertEqual(bounded_exit_witness(log),dict(reason="play_budget",play_frames=300,elapsed_ms=12000,trace_bytes=98765))
            log.write_text(line+"\n"+line+"\n")
            with self.assertRaises(ValueError):bounded_exit_witness(log)

    def test_profiler_stderr_and_stdout_only_fallback(self):
        from analyze import native_snow
        from trace_analyze import snow_async
        with tempfile.TemporaryDirectory() as td:
            out=Path(td)/"game-out.log";err=Path(td)/"game-err.log"
            stage="2026-12-31T20:46:41.845036Z  INFO forest_planet_global_play::forest_snow_work_plan: E343_SNOW_STAGE lane=paired_prepare tick=70 attempts=1 whole_us=204 selection_us=184 build_us=9 publication_cpu_us=0 permit_us=9"
            job="2026-12-31T20:46:41.861598Z  INFO forest_planet_global_play::forest_snow_async: E247_SNOW_ASYNC_RESULT id=ChunkId(353) staged=true frontier=1 current=true outcome=ready snapshot_us=0 worker_us=2092 wall_us=16577 cache_bytes=0 vertices=1089 indices=6144 refined=0"
            out.write_text("E339_PROOF assumed_thaw=false\n")
            err.write_text(stage+"\n"+job+"\n")
            picked,info=profiler_log_selection(out,err)
            self.assertEqual(picked,err)
            self.assertEqual(info["stderr_marker_lines"],{"E343_SNOW_STAGE":1,"E247_SNOW_ASYNC_RESULT":1})
            self.assertEqual(native_snow(picked)["lanes"]["paired_prepare"]["whole_ms_max"],.204)
            self.assertEqual(snow_async(picked)["groups"][0]["worker_us"]["max_ms"],2.092)
            out.write_text(job+"\n")
            picked,info=profiler_log_selection(out,err)
            self.assertEqual(picked,err);self.assertTrue(info["both_streams_have_markers"])
            err.write_text("other stderr\n")
            picked,info=profiler_log_selection(out,err)
            self.assertEqual(picked,out);self.assertEqual(info["reason"],"stdout_only_profiler_fallback")
            out.write_text("")
            picked,info=profiler_log_selection(out,err)
            self.assertEqual(picked,err);self.assertEqual(info["reason"],"no_profiler_markers_observed_in_either_stream")

    def test_trace_requires_real_marker_schema_and_complete_json(self):
        with tempfile.TemporaryDirectory() as td:
            root=Path(td);trace=root/"trace.json";frames=root/"frames.csv"
            frames.write_text(HEADER+"2,2000,1000,play,960,540,true,AutoVsync\n")
            def span(name,ts):
                return {"ph":"X","name":name,"pid":1,"tid":1,"ts":ts,"dur":0}
            anchor=span('forest_perf_frame: frame_id=2 elapsed_ns=2000 app_gap_ns=1000 phase="play"',1)
            trace.write_text(json.dumps([anchor]))
            with self.assertRaises(ValueError):validate_trace(trace,frames,1)
            actual=validate_trace(trace,frames,1,require_manual_chain=False)
            self.assertFalse(actual["manual_stage_pairs_observed"])
            self.assertEqual(actual["anchors"]["exact_anchor_rows"],1)
            pulse=[]
            for n,stage in enumerate(("input","enqueue","worker_begin","worker_end","publish")):
                job='job_id=0 frontier=0 frontier_known=false' if n==0 else 'job_id=3 frontier=77 frontier_known=true'
                pulse.append(span(f'forest_perf_pulse: pulse_id=1 frame_id=2 stage="{stage}" {job}',2+n))
            trace.write_text(json.dumps([anchor]+pulse))
            self.assertEqual(validate_trace(trace,frames,1)["anchors"]["exact_anchor_rows"],1)
            open_span={"ph":"B","name":"runner","pid":1,"tid":3,"ts":12}
            trace.write_text(json.dumps([anchor]+pulse+[open_span]))
            with self.assertRaises(ValueError):validate_trace(trace,frames,1)
            partial=validate_trace(trace,frames,1,allow_open_tail=True)
            self.assertEqual(partial["integrity"],"complete_json_open_spans_omitted")
            self.assertEqual(partial["unmatched_open_tail"],1)
            trace.write_text("[")
            with self.assertRaises(ValueError):validate_trace(trace,frames,1)


if __name__=="__main__":
    unittest.main()
