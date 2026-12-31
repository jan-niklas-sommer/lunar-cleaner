import csv
import json
from pathlib import Path
import tempfile
import unittest
from capture_native import child_env,exe_has_marker,PROFILE_FILTERS
from compare_road_runs import compare,matched_capture_metadata
from trace_play_stalls import report


def metadata(mode):
    return dict(mode='diagnostic',commit='a'*40,exe='same.exe',exe_sha256='1'*64,
        asset_manifest_sha256='2'*64,asset_source='b'*40,verified_asset_paths=42,scenario='same',settings='same settings',
        profile='dev-eisplanet-opt2+perf-chrome-trace',telemetry=False,scripted_cold_home=True,overflow_probe=False,
        bounded_seconds=10,profile_filter='coarse-native',rust_log_filter=PROFILE_FILTERS['coarse-native'],max_mib=128,
        scope='fresh private',road_async=mode)


class RoadComparison(unittest.TestCase):
    def test_explicit_mode_env_isolated_and_requires_bounded_script(self):
        old={'forest_ROAD_ASYNC':'0','FOREST_ROAD_ASYNC':'1','FOREST_LIFE_PROOF_WARM':'1','KEEP':'x'}
        assets,run,private=map(Path,('assets','run','private'))
        default=child_env(old,assets,run,private,True,True,False,10)
        self.assertNotIn('FOREST_ROAD_ASYNC',default);self.assertNotIn('forest_ROAD_ASYNC',default)
        for mode in (0,1):
            env=child_env(old,assets,run,private,True,True,False,10,road_async=mode)
            self.assertEqual(env,{**default,'FOREST_ROAD_ASYNC':str(mode)})
        for diagnostic,scripted,overflow,bounded,mode in [(False,True,False,None,0),(True,False,False,None,1),
                (True,True,False,None,0),(True,True,True,10,1),(True,True,False,10,True),(True,True,False,10,2)]:
            with self.assertRaises(ValueError):child_env(old,assets,run,private,diagnostic,scripted,overflow,bounded,road_async=mode)

    def test_pinned_marker_can_cross_chunk_boundary(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'binary'; marker=b'FOREST_ROAD_ASYNC'
            p.write_bytes(b'x'*(1024*1024-7)+marker)
            self.assertTrue(exe_has_marker(p,marker));self.assertFalse(exe_has_marker(p,b'absent'))

    def test_strict_non_road_metadata_match(self):
        a,b=metadata(0),metadata(1);self.assertEqual(matched_capture_metadata(a,b)['commit'],'a'*40)
        for key,new in [('scenario','other'),('settings','other'),('commit','c'*40),('exe_sha256','3'*64),
                        ('asset_manifest_sha256','4'*64),('asset_source','c'*40),('telemetry',True),('bounded_seconds',9),
                        ('rust_log_filter','other'),('max_mib',64),('road_async',0)]:
            with self.assertRaises(ValueError):matched_capture_metadata(a,{**b,key:new})
        with self.assertRaises(ValueError):matched_capture_metadata(a,{**b,'unknown_new_setting':True})
        with self.assertRaises(ValueError):matched_capture_metadata(a,{k:v for k,v in b.items() if k!='road_async'})

    def fixture(self,root,mode,actual_mode=None,width=1280):
        root.mkdir(); meta=metadata(mode)
        def save(name,value): (root/name).write_text(json.dumps(value))
        save('capture.json',meta)
        frames=root/'frames.csv'; trace=root/'chrome-cpu.json'
        rows=[(1,10000000,10000000,'loading'),(2,20000000,10000000,'play'),(3,220000000,200000000,'play')]
        fields=['frame','elapsed_ns','app_gap_ns','phase','width','height','focused','present_mode']
        with frames.open('w',newline='') as f:
            w=csv.writer(f);w.writerow(fields)
            for i,t,g,p in rows:w.writerow((i,t,g,p,width,720,'true','AutoNoVsync'))
        events=[]
        for i,t,g,p in rows:
            events.append(dict(ph='X',pid=1,tid=2,cat='frame',name=f'forest_perf_frame: frame_id={i} elapsed_ns={t} app_gap_ns={g} phase="{p}"',ts=t/1000,dur=1))
        actual_mode=mode if actual_mode is None else actual_mode
        events.append(dict(ph='X',pid=1,tid=3 if actual_mode else 0,cat='game',name='game_road_mesh_worker: ' if actual_mode else 'game_road_mesh_cpu: ',ts=21000,dur=190000))
        trace.write_text(json.dumps(events));observed=report(trace,frames)
        m={k:meta[k] for k in ('commit','profile','scenario','exe_sha256','asset_manifest_sha256','settings')}
        save('metrics.json',dict(metadata=m))
        save('trace-analysis.json',dict(metadata={**m,'trace_sha256':observed['trace_sha256']},frame_marker_alignment=observed['anchors']))
        save('trace-witness.json',dict(anchors=observed['anchors']))
        save('capture-result.json',dict(road_async=mode,game_exit=0,native_metrics_exit=0,exit_witness='bounded_diagnostic_cutoff_not_acceptance',raw_rows=3,bounded_cutoff={'reason':'play_budget'}))

    def test_actual_span_and_window_verification(self):
        with tempfile.TemporaryDirectory() as d:
            r=Path(d); self.fixture(r/'a',0); self.fixture(r/'b',1)
            got=compare(r/'a',r/'b');self.assertEqual(got['async']['observed']['road_mode_complete_spans']['game_road_mesh_worker'],1)
            self.fixture(r/'wrong',1,actual_mode=0)
            with self.assertRaises(ValueError):compare(r/'a',r/'wrong')
            self.fixture(r/'window',1,width=960)
            with self.assertRaises(ValueError):compare(r/'a',r/'window')
            path=r/'b'/'trace-analysis.json';m=json.loads(path.read_text());m['metadata']['trace_sha256']='a'*64;path.write_text(json.dumps(m))
            with self.assertRaises(ValueError):compare(r/'a',r/'b')
