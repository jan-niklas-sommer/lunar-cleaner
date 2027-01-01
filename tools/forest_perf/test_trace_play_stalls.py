import csv
import json
from pathlib import Path
import tempfile
import unittest
from trace_play_stalls import report


class PlayStallTest(unittest.TestCase):
    def fixture(self, root, mismatch=False, unfocus=False):
        rows=[(1,10000000,10000000,'menu'),(2,20000000,10000000,'play'),
              (3,220000000,200000000,'play'),(4,230000000,10000000,'loading'),
              (5,240000000,10000000,'play'),(6,250000000,10000000,'play')]
        fields=['frame','elapsed_ns','app_gap_ns','phase','width','height','focused','present_mode']
        frames=root/'frames.csv'; trace=root/'trace.json'
        with frames.open('w',newline='') as f:
            w=csv.writer(f); w.writerow(fields)
            for i,t,g,p in rows: w.writerow((i,t,g,p,1280,720,'false' if unfocus and i==4 else 'true','AutoNoVsync'))
        ev=[{'ph':'M','pid':1,'tid':0,'name':'thread_name','args':{'name':'main'}}]
        for i,t,g,p in rows:
            name=f'forest_perf_frame: frame_id={i} elapsed_ns={t} app_gap_ns={g+int(mismatch and i==3)} phase="{p}"'
            ev.append(dict(ph='X',pid=1,tid=2,cat='frame',name=name,ts=t/1000,dur=1))
        ev.extend([dict(ph='X',pid=1,tid=0,cat='bevy',name='schedule: name=Update',ts=21000,dur=198000),
                   dict(ph='X',pid=1,tid=0,cat='game',name='game_road_patch: ',ts=22000,dur=195000),
                   dict(ph='X',pid=1,tid=3,cat='game',name='game_snow_worker_compute: ',ts=23000,dur=190000)])
        trace.write_text(json.dumps(ev)); return trace,frames

    def test_exact_early_stall_and_late_loading(self):
        with tempfile.TemporaryDirectory() as d:
            r=report(*self.fixture(Path(d)))
            self.assertEqual(r['all_post_first_play_including_late_loading']['frames'],4)
            self.assertEqual(r['contiguous_play_no_warmup']['frames'],2)
            self.assertEqual(r['slowest'][0]['frame'],3)
            spans=r['slowest'][0]['inclusive_span_overlaps']
            self.assertEqual([(x['name'],x['overlap_ms']) for x in spans],
                [('schedule: name=Update',198),('game_road_patch',195),('game_snow_worker_compute',190)])
            self.assertEqual(r['anchors']['exact_anchor_rows'],6)

    def test_mismatched_or_unfocused_history_refused(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(ValueError): report(*self.fixture(Path(d),mismatch=True))
            with self.assertRaises(ValueError): report(*self.fixture(Path(d),unfocus=True))

    def test_opt_in_exact_frost_subphase_overlaps(self):
        with tempfile.TemporaryDirectory() as d:
            trace,frames=self.fixture(Path(d))
            ev=json.loads(trace.read_text())
            ev.extend([
                dict(ph='X',pid=1,tid=0,cat='frost',name='forest_building_frost_sync: ',ts=20000,dur=70000),
                dict(ph='X',pid=1,tid=0,cat='frost',name='forest_building_frost_coatings: ',ts=21000,dur=68000),
                dict(ph='X',pid=1,tid=0,cat='frost',name='forest_vegetation_cap_derive: ',ts=215000,dur=10000),
                dict(ph='X',pid=2,tid=0,cat='frost',name='forest_frost_scene_caps: ',ts=21000,dur=199000),
                dict(ph='X',pid=1,tid=0,cat='frost',name='forest_unrelated: ',ts=21000,dur=199000)])
            trace.write_text(json.dumps(ev))
            ordinary=report(trace,frames)
            detailed=report(trace,frames,include_frost_subphases=True)
            self.assertEqual(ordinary['anchors'],detailed['anchors'])
            self.assertEqual(ordinary['all_post_first_play_including_late_loading'],detailed['all_post_first_play_including_late_loading'])
            base=ordinary['slowest'][0]['inclusive_span_overlaps']
            extra=detailed['slowest'][0]['inclusive_span_overlaps']
            self.assertFalse(any(x['name'].startswith('forest_') for x in base))
            self.assertEqual([(x['name'],x['overlap_ms']) for x in extra if x['name'].startswith('forest_')],
                [('forest_building_frost_sync',70),('forest_building_frost_coatings',68),('forest_vegetation_cap_derive',5)])
