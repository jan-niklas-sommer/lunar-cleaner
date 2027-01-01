import csv
import json
import tempfile
import unittest
from pathlib import Path

from analyze_heat_timing import FIELDS, read_rows, describe, analyze_run, compare


class HeatTimingTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.root=Path(self.temp.name)

    def tearDown(self):
        self.temp.cleanup()

    def sample(self, control=False):
        rows=[]
        # Deliberately keep long gaps in scope: diagnostics must not hide stalls.
        gaps=[0]+[100_000_000]*100+[120_000_000,20_000_000]
        elapsed=0; source=0; area=0.
        for i,gap in enumerate(gaps):
            elapsed+=gap
            drain=i==len(gaps)-1
            receipt=int(not control and i in (3,42,100))
            source+=receipt;area+=receipt*0.25
            rows.append(dict(native_frame=i+500,elapsed_ns=elapsed,app_gap_ns=gap,phase='Drain' if drain else 'Burst',
                tool='lava_gun',input_held=not control and not drain,input_offered=not control and not drain and i%2==0,
                input_consumed=receipt,pending=not control and i%2==1,source=source,area_m2=area,body_step_m=.001,
                look_step_rad=.001,screenshot=False,focused=True,camera=True,layer=True,visible=True,queued_dt_s=.02,
                staged=2 if i%2==1 else 0,foot_dirty=not control and i%2==1,control=control))
        return rows

    def write(self, name, rows):
        run=self.root/name; run.mkdir(exist_ok=True)
        path=run/'heat-timing.tsv'
        with path.open('w',newline='',encoding='utf-8') as f:
            writer=csv.DictWriter(f,FIELDS,delimiter='\t')
            writer.writeheader()
            writer.writerows({k:str(v).lower() if isinstance(v,bool) else v for k,v in r.items()} for r in rows)
        return path

    def fixture(self,name,control=False):
        rows=self.sample(control)
        path=self.write(name,rows)
        run=path.parent
        proof='heat:lava_gun:'+('control' if control else 'stress')
        m=dict(rev='a'*40,exe_sha256='b'*64,stage_sha='c'*64,proof=proof,selected_forests={
            'FOREST_ROAD_WALK_PROOF':proof,'FOREST_PLANET_SIZE':'medium','FOREST_SESSION_NETWORK_SCOPE':'local',
            'FOREST_PLANET_GENERATION_V2':'1','FOREST_BOOK_PAGED_V2_SOLO_SLOT':str(run/'private')})
        (run/'walk-launch.json').write_text(json.dumps(m))
        mode='Control' if control else 'Stress'; count=sum(r['input_consumed'] for r in rows)
        (run/'native.log').write_text(
            f'ALL_TOOL_TIMING start mode={mode} native_frame=500 window=Some((true, 1280, 800, AutoNoVsync)) actual_foot=ChunkId(18186) source=0 area=0 body=DVec3(810.0, 930.0, -1580.0) look=DVec3(1.0, 0.0, 0.0)\n'
            f'ALL_TOOL_TIMING terminal mode={mode} rows={len(rows)} minimum_wall_s=10 path={json.dumps(str(path))} error=None\n'
            f'ALL_TOOL_PROOF RESULT tool=lava_gun pass=true accepted_receipts={count} blank_frames=0 reason="ok"\n'
            'HEAT_PROOF EXIT complete=1 missing=0 requested=1 final_saved=true\n')
        return run

    def test_analysis_keeps_actual_wall_stalls(self):
        m,_=analyze_run(self.fixture('heat'))
        self.assertEqual(m['all']['frame_ms_max'],120)
        self.assertEqual(m['all']['over_100ms'],1)
        self.assertEqual(m['receipt_count'],3)
        self.assertEqual(m['receipt_observation_gaps']['ms_max'],5800)
        self.assertGreater(m['burst_held_observed_s'],m['burst_queued_dt_s'])
        self.assertGreater(m['burst_pending_observed_s'],0)
        self.assertEqual(m['burst_staged_rows_peak'],2)
        self.assertIn('NOT GPU',m['scope'])

    def test_comparator_same_recorded_config(self):
        h=analyze_run(self.fixture('heat'))
        c=analyze_run(self.fixture('control',True))
        self.assertEqual(compare(h,c)['heat_minus_control_ms']['frame_ms_max'],0)
        c[1]['stage_sha']='z'*64
        with self.assertRaisesRegex(ValueError,'different build'):
            compare(h,c)

    def test_reject_missing_duplicate_or_wrong_wall_row(self):
        for kind in ('skip','duplicate','wall'):
            rows=self.sample()
            if kind=='skip':del rows[3]
            elif kind=='duplicate':rows.insert(3,rows[2].copy())
            else:rows[4]['elapsed_ns']+=1
            with self.assertRaisesRegex(ValueError,'noncontiguous'):
                read_rows(self.write(kind,rows))

    def test_reject_zero_anchor_and_nonfinite(self):
        rows=self.sample();rows[0]['app_gap_ns']=1
        with self.assertRaisesRegex(ValueError,'anchor'):
            read_rows(self.write('anchor',rows))
        rows=self.sample();rows[2]['body_step_m']=float('nan')
        with self.assertRaisesRegex(ValueError,'invalid number'):
            read_rows(self.write('nan',rows))

    def test_reject_receipt_without_progress(self):
        rows=self.sample(); rows[3]['area_m2']=0
        with self.assertRaisesRegex(ValueError,'receipt without'):
            read_rows(self.write('false-receipt',rows))

    def test_control_rejects_heat_or_area_progress(self):
        rows=self.sample(True);rows[2]['input_consumed']=1
        with self.assertRaisesRegex(ValueError,'heat in no-heat'):
            read_rows(self.write('false-control',rows))
        rows=self.sample(True);rows[2]['area_m2']=.1
        with self.assertRaisesRegex(ValueError,'comparator changed'):
            read_rows(self.write('false-area',rows))

    def test_reject_truncated_or_failed_native_terminal(self):
        run=self.fixture('bad')
        log=run/'native.log'
        log.write_text(log.read_text().replace('pass=true','pass=false'))
        with self.assertRaisesRegex(ValueError,'did not pass'):
            analyze_run(run)
        run=self.fixture('truncated')
        log=run/'native.log'
        log.write_text(log.read_text().replace('rows=103','rows=102'))
        with self.assertRaisesRegex(ValueError,'terminal timing ledger'):
            analyze_run(run)

    def test_focus_or_optical_failure_rejected(self):
        run=self.fixture('focus')
        rows=self.sample();rows[10]['focused']=False
        self.write('focus',rows)
        with self.assertRaisesRegex(ValueError,'unfocused'):
            analyze_run(run)


if __name__=='__main__':
    unittest.main()

