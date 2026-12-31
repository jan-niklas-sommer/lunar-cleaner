import json
import tempfile
import unittest
from pathlib import Path
from trace_analyze import parse_trace, analyze_window, frame_windows, pulse_chain, snow_async, shared_native_frame_rows, main


def span(name, ts, dur, tid=1, pid=1, args=None):
    return {'ph':'X','name':name,'ts':ts,'dur':dur,'tid':tid,'pid':pid,'args':args or {}}


class TraceSynthetic(unittest.TestCase):
    def analyze(self, data, start=0, end=20):
        spans,names,counts=parse_trace(data)
        return analyze_window(spans,names,start,end),counts,spans,names

    def test_nested_and_separate_threads_not_summed_as_frame(self):
        r,c,_,_=self.analyze([span('parent',0,20),span('child',5,10),span('child2',7,2),span('worker',1,12,tid=2)])
        by={x['name']:x['exclusive_attributed_in_window']['total_ms'] for x in r['spans']}
        self.assertEqual(by,{'parent':.01,'child':.008,'child2':.002,'worker':.012})
        self.assertEqual(sum(x['instrumented_union_ms'] for x in r['threads']),.032)
        self.assertEqual(c['complete_spans'],4)

    def test_crossing_and_coincident_overlap_unattributed(self):
        r,_,_,_=self.analyze([span('a',0,10),span('b',5,10),span('c',15,5),span('d',15,5)])
        t=r['threads'][0]
        self.assertAlmostEqual(t['instrumented_union_ms'],.02)
        self.assertAlmostEqual(t['ambiguous_overlap_ms'],.01)
        self.assertAlmostEqual(sum(x['exclusive_attributed_in_window']['total_ms'] for x in r['spans']),.01)

    def test_clip_uses_original_containment(self):
        r,_,_,_=self.analyze([span('a',0,20),span('b',5,10)],7,12)
        by={x['name']:x for x in r['spans']}
        self.assertEqual(by['a']['exclusive_attributed_in_window']['total_ms'],0)
        self.assertEqual(by['b']['exclusive_attributed_in_window']['total_ms'],.005)
        self.assertEqual(by['a']['clipped_spans'],1)

    def test_BE_pairs_multiple_threads_unmatched_and_async(self):
        data={'traceEvents':[{'ph':'B','name':'a','pid':1,'tid':1,'ts':0},
             {'ph':'B','name':'b','pid':1,'tid':1,'ts':1},
             {'ph':'B','name':'other','pid':1,'tid':2,'ts':2},
             {'ph':'E','pid':1,'tid':1,'ts':5},
             {'ph':'E','name':'a','pid':1,'tid':1,'ts':8},
             {'ph':'E','pid':1,'tid':1,'ts':9},
             {'ph':'b','name':'async','pid':1,'tid':1,'ts':0,'id':3}]}
        r,c,spans,_=self.analyze(data)
        self.assertEqual(len(spans),2); self.assertEqual(c['unmatched_begin'],1);self.assertEqual(c['unmatched_end'],1)
        self.assertEqual(c['ignored_async_flow_or_other'],1)
        self.assertAlmostEqual(r['threads'][0]['instrumented_union_ms'],.008)

    def test_mismatch_and_bad_timestamp_no_false_pairs(self):
        events=[{'ph':'B','name':'a','pid':1,'tid':1,'ts':0}, {'ph':'E','name':'wrong','pid':1,'tid':1,'ts':1},
                {'ph':'B','name':'c','pid':1,'tid':2,'ts':1}, {'ph':'B','name':'bad','pid':1,'tid':2,'ts':'x'},
                {'ph':'E','pid':1,'tid':2,'ts':7}, span('ok',3,4,tid=2)]
        _,c,spans,_=self.analyze(events)
        self.assertEqual([x.name for x in spans],['ok']);self.assertEqual(c['mismatched_end'],1);self.assertEqual(c['malformed'],1)

    def test_explicit_frame_windows_percentiles_and_overlap_refusal(self):
        _,_,spans,names=self.analyze([span('frame',0,4),span('work',1,2),span('frame',5,8),span('frame',13,5)])
        frames=frame_windows(spans,names,'frame','1','1',0,20,1)
        self.assertEqual(frames['frame_span_wall_time']['count'],3)
        self.assertEqual(frames['frame_span_wall_time']['p99_ms'],.008)
        self.assertEqual(frames['slowest_windows'][0]['start_us'],5)
        _,_,spans,names=self.analyze([span('frame',0,10),span('frame',8,7)])
        with self.assertRaises(ValueError):frame_windows(spans,names,'frame','1','1',0,20,1)

    def test_future_pulse_exact_id_and_separate_branches(self):
        stages=['input','enqueue','worker_begin','worker_end','publish','tool_visible','hud']
        spans,_,_=parse_trace([span('forest_perf_pulse',n,0,args={'pulse_id':12,'frame_id':3+n,'stage':s}) for n,s in enumerate(stages)])
        out=pulse_chain(spans);self.assertEqual(out['complete_unambiguous_pulses'],1);self.assertEqual(out['durations']['input_to_hud']['p95_ms'],.006)
        correlated=pulse_chain(spans,{3:(12.0,'play')})
        self.assertEqual(correlated['frame_witnesses'][0]['input']['native_app_gap_ms'],12.0)
        self.assertIsNone(correlated['frame_witnesses'][0]['hud']['native_app_gap_ms'])
        extra,_,_=parse_trace([span('forest_perf_pulse: pulse_id=12 frame_id=99 stage="enqueue"',10,0)])
        out=pulse_chain(spans+extra);self.assertEqual(out['duplicate_or_multijob'],1);self.assertEqual(out['complete_unambiguous_pulses'],0)
        self.assertEqual(pulse_chain([])['status'],'unavailable_no_explicit_pulse_markers')

    def test_actual_frame_anchor_checks_clock_and_process(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/'frames.csv'
            path.write_text('frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode\n2,2000,1000,play,960,540,true,AutoVsync\n3,3000,1000,play,960,540,true,AutoVsync\n',encoding='utf8')
            good=span('forest_perf_frame: frame_id=2 elapsed_ns=2000 app_gap_ns=1000 phase="play"',2,0)
            spans,_,_=parse_trace([good])
            rows,proof=shared_native_frame_rows(path,spans)
            self.assertEqual(proof['exact_anchor_rows'],1);self.assertEqual(rows[2],(.001,'play'));self.assertNotIn(3,rows)
            for broken in [span('forest_perf_frame: frame_id=2 elapsed_ns=2001 app_gap_ns=1000 phase="play"',2,0),good,span('forest_perf_frame: frame_id=3 elapsed_ns=3000 app_gap_ns=1000 phase="play"',3,0,pid=2)]:
                spans,_,_=parse_trace([good,broken])
                with self.assertRaises(ValueError):shared_native_frame_rows(path,spans)

    def test_actual_pulse_job_frontier_mismatch_refused(self):
        stages=['input','enqueue','worker_begin','worker_end','publish','tool_visible','hud']
        def make(mismatch=False):
            events=[]
            for i,stage in enumerate(stages):
                job=0 if stage=='input' else 7
                frontier=0 if job==0 else (10 if mismatch and stage=='publish' else 9)
                name=f'forest_perf_pulse: pulse_id=12 frame_id={i+2} stage="{stage}" job_id={job} frontier={frontier} frontier_known={str(job!=0).lower()}'
                events.append(span(name,i,0))
            return parse_trace(events)[0]
        good=make();self.assertEqual(pulse_chain(good)['complete_unambiguous_pulses'],1)
        independent=[span(s.name,1 if 'stage=\"hud\"' in s.name or 'stage=\"tool_visible\"' in s.name else s.start,0) for s in good]
        self.assertEqual(pulse_chain(parse_trace(independent)[0])['complete_unambiguous_pulses'],1)
        self.assertEqual(pulse_chain(make(True))['mismatched_job_or_frontier'],1)
        incomplete=pulse_chain(good[:-2]);self.assertEqual(incomplete['complete_unambiguous_pulses'],0)
        self.assertEqual(incomplete['observed_unique_stage_pairs_even_if_chain_incomplete']['worker_begin_to_worker_end']['count'],1)
        self.assertFalse(pulse_chain(good,{2:(1.,'play')},frame_pid=99)['frame_witnesses'])

    def test_async_snow_separate_clock(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/'log';path.write_text('E247_SNOW_ASYNC_RESULT id=ChunkId(353) staged=false frontier=8 current=true outcome=ready snapshot_us=150 worker_us=2000 wall_us=3000 cache_bytes=9 vertices=8 indices=6 refined=1\n',encoding='utf8')
            v=snow_async(path);self.assertEqual(v['groups'][0]['worker_us']['p95_ms'],2);self.assertIn('no shared',v['scope'])

    def test_cli_json_only_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/'trace.json';exe=Path(td)/'exe';manifest=Path(td)/'manifest';out=Path(td)/'out.json'
            exe.write_bytes(b'fake');manifest.write_bytes(b'fake')
            args=['--trace',str(path),'--output',str(out),'--commit','synthetic','--exe',str(exe),'--asset-manifest',str(manifest),'--scenario','synthetic fixture','--profile','fake']
            path.write_text('[{"ph":"B"}',encoding='utf8')
            with self.assertRaises(SystemExit):main(args)
            self.assertFalse(out.exists())
            path.write_text(json.dumps([span('ok',0,20)]),encoding='utf8')
            self.assertEqual(main(args),0);self.assertEqual(json.loads(out.read_text())['gpu_timestamps'],'unavailable_from_this_cpu_trace')
            with self.assertRaises(SystemExit):main(args)

if __name__=='__main__':unittest.main()
