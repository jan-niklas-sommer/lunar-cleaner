import json
from pathlib import Path
import tempfile
import unittest
from analyze_hd_walk_window import window_report


class HdWalkWindow(unittest.TestCase):
    def fixture(self,root,chrome=False):
        run=root/'road-walk-test';run.mkdir();batch=root/'batch.log';batch.write_text(f'BEGIN mode=trace dir={run}\nEND mode=trace actual_exit=0\n')
        env=dict(FOREST_ROAD_WALK_PROOF='trace',FOREST_ROAD_ASYNC='0',FOREST_PLANET_GENERATION_V2='1',FOREST_OWNER_TREE_BANK='1',FOREST_FIELDBOOK='1',FOREST_FIELDBOOK_EXTENDED='1',FOREST_FIELDBOOK_NORMAL_WORLD='1',FOREST_FIELDBOOK_NORMAL_STATION='1',FOREST_FIELDBOOK_PAGED_GROUND='1',FOREST_STATION_NATIVE_QA='1',FOREST_SESSION_NETWORK_SCOPE='local',FOREST_PLANET_SIZE='medium',FOREST_BOOK_PAGED_V2_SOLO_SLOT=str(run/'fleet-v2.forest-globe-paged-extended-solo-checkpoint'),FOREST_PERF_FRAMES=str(run/'frames.csv'),FOREST_ASSET_ROOT=str(root/'assets-500k'),FOREST_PERF_BOUNDED_SECONDS='8')
        if chrome:env['FOREST_PERF_TRACE_MARKERS']='1';(run/'chrome-cpu.json').write_text('[]')
        meta=dict(proof='trace',mode='0',rev='a'*40,exe_sha256='1'*64,stage_sha='2'*64,selected_forests=env)
        if chrome:meta.update(trace_chrome=str(run/'chrome-cpu.json'),native_soft_limit=96*1024**2,external_hard_limit=160*1024**2)
        (run/'walk-launch.json').write_text(json.dumps(meta))
        (run/'native.log').write_text('ROAD_WALK actual_start_solo_intent=true\nROAD_WALK passive_frame_observation_begin\nROAD_WALK actual_route road=RoadId(7) access_points=5 route_points=25 road_length_m=40.00\nROAD_WALK_TRACE route_start native_frame=Some(2) elapsed_ms=250\nROAD_WALK_TRACE first_admitted_forward native_frame=Some(3) elapsed_ms=750\nFOREST_PERF_HD_WALK_START app_frame=4\nFOREST_PERF_HD_WALK_CUTOFF reason=walk_budget app_frame=36 walk_frames=33 elapsed_ms=8750 trace_bytes='+('2' if chrome else '0')+'\nROAD_WALK_TRACE RESULT reason="walk_budget" observed=true armed=true route_complete=false frames=34 distance_m=15.000 net_m=13.000 offers=32 blocked=1 gate_changes=2 inactive_world_frames=1 road_key_changes=5 manual=false elapsed_ms=8751 valid_route=true visual_proof=false\n')
        (run/'frames.csv').write_text('frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode\n'+''.join(f'{i},{i*250_000_000},250000000,{"loading" if i==10 else "play"},1280,800,true,AutoNoVsync\n' for i in range(2,37)))
        if chrome:batch.write_text(f'BEGIN explicitly bounded diagnostic dir={run}\nEND actual_exit=0 external_killed=False trace_bytes={(run/"chrome-cpu.json").stat().st_size} csv_bytes={(run/"frames.csv").stat().st_size}\n')
        return run,batch

    def test_exact_complete_window_keeps_loading_and_no_visual_claim(self):
        for chrome in (False,True):
            with tempfile.TemporaryDirectory() as d:
                r,b=self.fixture(Path(d),chrome);j=window_report(r,b,'RoadId(7)')
                self.assertEqual(j['metrics']['frames'],32);self.assertEqual(j['metrics']['observed_seconds'],8);self.assertEqual(j['phase_counts'],{'play':31,'loading':1})
                self.assertEqual(j['metrics']['frame_ms_p95'],250);self.assertEqual(j['kind'],'chrome' if chrome else 'normal');self.assertFalse(j['native_result']['visual_proof'])
                with self.assertRaises(ValueError):window_report(r,b,'RoadId(8)')

    def test_reject_gap_and_off_clock_and_truncated_header(self):
        with tempfile.TemporaryDirectory() as d:
            r,b=self.fixture(Path(d));p=r/'frames.csv';base=p.read_text();rows=base.splitlines()
            for broken in ('\n'.join(rows[:10]+rows[11:])+'\n',base.replace('250000000,loading','249999999,loading'),base.replace(',focused,',',other,'),base.rsplit('\n',2)[0]+'\n'):
                p.write_text(broken)
                with self.assertRaises(ValueError):window_report(r,b)

    def test_reject_bad_native_or_screenshot_or_nonzero_process(self):
        with tempfile.TemporaryDirectory() as d:
            r,b=self.fixture(Path(d));p=r/'native.log';base=p.read_text()
            for broken in (base.replace('valid_route=true','valid_route=false'),base.replace('manual=false','manual=true'),base.replace('walk_frames=33','walk_frames=32'),base.replace('reason=walk_budget app_frame=36','reason=trace_high_water app_frame=36'),base.replace('FOREST_PERF_HD_WALK_START app_frame=4\n','')):
                p.write_text(broken)
                with self.assertRaises(ValueError):window_report(r,b)
            p.write_text(base);shot=r/'walk-000012-sample.png';shot.write_bytes(b'fake');
            with self.assertRaises(ValueError):window_report(r,b)
            shot.unlink();b.write_text(b.read_text().replace('actual_exit=0','actual_exit=1'))
            with self.assertRaises(ValueError):window_report(r,b)

    def test_explicit_diagnostic_actual_guard_and_archive(self):
        with tempfile.TemporaryDirectory() as d:
            r,b=self.fixture(Path(d),True);base=b.read_text();self.assertEqual(window_report(r,b)['process']['mode'],'explicit_diagnostic')
            for broken in (base.replace('external_killed=False','external_killed=True'),base.replace('trace_bytes=2','trace_bytes=1'),base.replace('actual_exit=0','actual_exit=1')):
                b.write_text(broken)
                with self.assertRaises(ValueError):window_report(r,b)
