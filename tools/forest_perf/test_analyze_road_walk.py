import json
from pathlib import Path
import tempfile
import unittest
from analyze_road_walk import FIELDS,LEGACY,read_rows,run_report,compare

KEY=lambda n:f'Some(DecorPresentationKey {{ anchor: DVec3(1.0, 0.0, 0.0), half_width_m: 160.0, road_revision: {n}, habitat_revision: 0 }})'
PHYSICAL='Some(PhysicalOffer { forward: 0.0, right: 0.0, yaw: 0.0, pitch: 0.0, sprint: false, crouch: false, jump: false, heat: false })'

def row(i,x,key=1,**kwargs):
    z={k:'true' for k in ('input_enabled','input_offered','queue_present','scripted_this','world_camera','world_layer','center','ground','snow_usable','object_current','owner_foot_current','road_ack_current','snow_exact')}
    z.update({k:'false' for k in ('input_paused','manual_interaction','road_worker_busy')})
    z.update(frame=str(i),elapsed_ms=str(i*20),frame_real_dt_s='Some(0.02)',queued_dt_s='Some(0.02)',confirmed_body=f'Some(DVec3(2000.0, {x}, 0.0))',confirmed_heading='Some([0.0, 1.0, 0.0])',confirmed_camera_forward='Some([0.0, 1.0, 0.0])',distance_m=f'{x:.4f}',net_m=f'{x:.4f}',physical_pre_script=PHYSICAL,raw_wasd_mouse_heat='(false, Vec2(0.0, 0.0), false)',snow_dirty='0',stream_tick=str(i),stream_active='30',stream_desired='30',bridge_key=KEY(key),bridge_applied=KEY(key),road_applied=KEY(key),other_active_cameras='[]',road_error='None')
    z.update(kwargs);return z


def write(path,rows,header=FIELDS):
    path.write_text('\t'.join(header)+'\n'+''.join('\t'.join(r[k] for k in header)+'\n' for r in rows),encoding='utf-8')


class WalkAnalyzer(unittest.TestCase):
    def test_incomplete_and_legacy_no_pass(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d);self.assertEqual(run_report(p)['dataset_status'],'missing_or_empty_tsv')
            write(p/'walk-frames.tsv',[],LEGACY);self.assertFalse(run_report(p)['automatic_comparison_eligible'])
            write(p/'walk-frames.tsv',[]);self.assertEqual(run_report(p)['dataset_status'],'header_only_no_observed_frames')
            with self.assertRaises(ValueError):compare(p,p)

    def test_camera_and_road_are_distinct_and_exact_clock(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d);rows=[row(1,0),row(2,0,key=2,bridge_applied=KEY(1),road_applied=KEY(1),road_worker_busy='true',road_ack_current='false',center='false',owner_foot_current='false',world_camera='false',world_layer='false',input_enabled='false',input_paused='true',scripted_this='false',input_offered='false',raw_wasd_mouse_heat='(false, Vec2(2.0, -3.0), false)',queued_dt_s='Some(0.01)'),row(3,0,world_camera='true',world_layer='false'),row(4,1)]
            write(p/'walk-frames.tsv',rows);r=run_report(p)['analysis'];ep=r['episode_counts']
            self.assertEqual(ep['road_pending_and_blocked']['rows'],1);self.assertEqual(ep['camera_or_layer_missing_without_road_pending']['rows'],1);self.assertEqual(ep['world_camera_or_layer_missing']['longest_by_frames']['frames'],2)
            self.assertEqual(ep['raw_mouse_without_queued_physical_look']['rows'],1);self.assertEqual(r['timing_ms']['same_row_real_minus_queued']['maximum'],10.)
            self.assertEqual(r['confirmed_body_step_m']['sum'],1.);self.assertFalse(run_report(p)['automatic_comparison_eligible'])
            rows[1]['road_ack_current']='true';write(p/'walk-frames.tsv',rows)
            with self.assertRaises(ValueError):read_rows(p/'walk-frames.tsv')

    def fixture(self,p,mode,manual=False):
        p.mkdir();rows=[row(i,float(i-1),1 if i<8 else 2 if i<15 else 3) for i in range(1,22)]
        if manual:rows[-1].update(manual_interaction='true',scripted_this='false')
        write(p/'walk-frames.tsv',rows)
        (p/'native.log').write_text('ROAD_WALK actual_start_solo_intent=true\nROAD_WALK passive_frame_observation_begin\nROAD_WALK actual_route road=RoadId(7) access_points=5 route_points=25 road_length_m=40.00\nROAD_WALK verified_route_auto_offer_begin\nROAD_WALK screenshot_complete frame=21 width=1280 height=800 path="fixture"\nROAD_WALK RESULT sufficient=true reason="'+('actual manual/mixed walk; not scripted A/B' if manual else 'actual scripted walk and multiple road keys observed')+'" frames=21 distance_m=20.000 net_m=20.000 input_offered=21 blocked=0 gate_changes=0 inactive_world_frames=0 road_key_changes=2 screenshot_completed=1 manual_frames='+('1' if manual else '0')+' manual_interaction='+('true' if manual else 'false')+' (visual inspection pending)\nROAD_WALK EXIT complete=1 missing=0\n')
        env={'FOREST_ROAD_WALK_PROOF':'1','FOREST_ROAD_ASYNC':str(mode),'FOREST_PLANET_GENERATION_V2':'1','FOREST_OWNER_TREE_BANK':'1','FOREST_FIELDBOOK_NORMAL_WORLD':'1','FOREST_FIELDBOOK_NORMAL_STATION':'1','FOREST_FIELDBOOK_PAGED_GROUND':'1','FOREST_PLANET_SIZE':'medium','FOREST_BOOK_PAGED_V2_SOLO_SLOT':str(p/'fleet-v2.forest-globe-paged-extended-solo-checkpoint')}
        (p/'walk-launch.json').write_text(json.dumps(dict(mode=str(mode),rev='a'*40,exe_sha256='1'*64,stage_sha='2'*64,selected_forests=env)))

    def test_match_exact_auto_and_distinct_pins(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d);a,b,c=p/'a',p/'b',p/'c';self.fixture(a,0);self.fixture(b,1);self.fixture(c,1,True)
            self.assertTrue(run_report(a)['automatic_comparison_eligible']);self.assertEqual(compare(a,b)['status'],'matched_sufficient_auto_walk_diagnostic_only')
            with self.assertRaises(ValueError):compare(a,c)
            meta=json.loads((b/'walk-launch.json').read_text());meta['stage_sha']='3'*64;(b/'walk-launch.json').write_text(json.dumps(meta))
            with self.assertRaises(ValueError):compare(a,b)

    def test_explicit_new_exit_contract(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'run';self.fixture(p,0);log=p/'native.log';base=log.read_text().replace('path="fixture"','path="fixture" native_frame=44')
            for tail,eligible in [(' requested=1 final_saved=true',True),(' requested=1 final_saved=false',False),(' requested=2 final_saved=true',False)]:
                log.write_text(base.replace('complete=1 missing=0','complete=1 missing=0'+tail))
                self.assertEqual(run_report(p)['automatic_comparison_eligible'],eligible)
            for tail in ('',' requested=1',' final_saved=true',' requested=1 final_saved='):
                log.write_text(base.replace('complete=1 missing=0','complete=1 missing=0'+tail))
                with self.assertRaises(ValueError):run_report(p)
