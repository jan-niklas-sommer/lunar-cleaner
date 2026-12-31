#!/usr/bin/env python3
"""Offline exact V2 HD walk evidence. Gates are post-frame observations, not causal timing."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
from collections import Counter
from analyze import digest, percentile

FIELDS='frame elapsed_ms frame_real_dt_s queued_dt_s confirmed_body confirmed_heading confirmed_camera_forward distance_m net_m input_enabled input_paused input_offered queue_present physical_pre_script raw_wasd_mouse_heat manual_interaction scripted_this world_camera world_layer center ground snow_usable object_current owner_foot_current road_ack_current snow_exact snow_dirty stream_tick stream_active stream_desired road_worker_busy bridge_key bridge_applied road_applied other_active_cameras road_error'.split()
LEGACY='frame elapsed_ms confirmed_body distance_m net_m input_enabled input_paused input_offered world_camera world_layer center ground snow_usable object_current owner_foot_current road_ack_current snow_exact snow_dirty stream_tick stream_active stream_desired road_worker_busy bridge_key bridge_applied road_applied other_active_cameras road_error'.split()
BOOLS='input_enabled input_paused input_offered queue_present manual_interaction scripted_this world_camera world_layer center ground snow_usable object_current owner_foot_current road_ack_current snow_exact road_worker_busy'.split()
INTS='frame elapsed_ms snow_dirty stream_tick stream_active stream_desired'.split()
NUM=r'[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?'
PHYSICAL=re.compile(r'Some\(PhysicalOffer \{ forward: ('+NUM+r'), right: ('+NUM+r'), yaw: ('+NUM+r'), pitch: ('+NUM+r'), sprint: (true|false), crouch: (true|false), jump: (true|false), heat: (true|false) \}\)')
RAW=re.compile(r'\((true|false), Vec2\(('+NUM+r'), ('+NUM+r')\), (true|false)\)')
BODY=re.compile(r'Some\(DVec3\(('+NUM+r'), ('+NUM+r'), ('+NUM+r')\)\)')
VEC=re.compile(r'Some\(\[('+NUM+r'), ('+NUM+r'), ('+NUM+r')\]\)')
RESULT=re.compile(r'ROAD_WALK RESULT sufficient=(true|false) reason=("(?:[^"\\]|\\.)*") frames=(\d+) distance_m=('+NUM+r') net_m=('+NUM+r') input_offered=(\d+) blocked=(\d+) gate_changes=(\d+) inactive_world_frames=(\d+) road_key_changes=(\d+) screenshot_completed=(\d+)(?: manual_frames=(\d+) manual_interaction=(true|false))? \(visual inspection pending\)')
EXIT=re.compile(r'ROAD_WALK EXIT complete=(\d+) missing=(\d+)(?: requested=(\d+) final_saved=(true|false))?')
ROUTE=re.compile(r'ROAD_WALK actual_route road=(.+) access_points=(\d+) route_points=(\d+) road_length_m=('+NUM+r')')
SHOT=re.compile(r'ROAD_WALK screenshot_complete frame=\d+ width=(\d+) height=(\d+) path=.+')


def need(ok,msg):
    if not ok: raise ValueError(msg)


def boolean(s):
    need(s in ('true','false'),'invalid boolean');return s=='true'


def number(s):
    need(re.fullmatch(NUM,s) is not None,'invalid number');v=float(s);need(math.isfinite(v),'nonfinite number');return v


def uint(s):
    need(re.fullmatch(r'\d+',s) is not None,'invalid unsigned integer');return int(s)


def optional_scalar(s):
    if s=='None':return None
    need(s.startswith('Some(') and s.endswith(')'),'invalid scalar option');v=number(s[5:-1]);need(v>=0,'negative frame dt');return v


def vector(s,body=False):
    if s=='None':return None
    m=(BODY if body else VEC).fullmatch(s);need(m is not None,'invalid confirmed vector');return tuple(number(x) for x in m.groups())


def physical(s):
    if s=='None':return None
    m=PHYSICAL.fullmatch(s);need(m is not None,'invalid pre-script physical offer');v=m.groups()
    return dict(zip(('forward','right','yaw','pitch','sprint','crouch','jump','heat'),[number(x) for x in v[:4]]+[boolean(x) for x in v[4:]]))


def raw(s):
    m=RAW.fullmatch(s);need(m is not None,'invalid raw input tuple');return dict(wasd=boolean(m[1]),mouse=(number(m[2]),number(m[3])),heat=boolean(m[4]))


def option_key(s):
    need(s=='None' or (s.startswith('Some(DecorPresentationKey { ') and s.endswith(' })')),'invalid road key option');return None if s=='None' else s


def stats(values):
    if not values:return None
    return dict(count=len(values),sum=sum(values),mean=sum(values)/len(values),p50=percentile(values,.5),p95=percentile(values,.95),p99=percentile(values,.99),maximum=max(values))


def angle(a,b):
    if a is None or b is None:return None
    ma=math.hypot(*a);mb=math.hypot(*b);need(ma>0 and mb>0,'zero confirmed orientation');u=tuple(x/ma for x in a);v=tuple(x/mb for x in b)
    return math.degrees(2*math.asin(min(1.,math.dist(u,v)*.5)))


def read_rows(path):
    if not path.is_file() or path.stat().st_size==0:return [],'missing_or_empty_tsv'
    need(path.stat().st_size<=128*1024**2,'walk TSV cap exceeded')
    rows=[];prev=None;last_body=None;origin=None;walk=0.
    with path.open(encoding='utf-8-sig',newline='') as f:
        lines=iter(f);header=next(lines).rstrip('\r\n').split('\t')
        if header==LEGACY:
            return [],'legacy_schema_no_exact_input_clock_witness'
        need(header==FIELDS,'unknown walk TSV schema')
        for line in lines:
            need(line.endswith('\n'),'incomplete walk TSV row');cols=line.rstrip('\r\n').split('\t');need(len(cols)==len(FIELDS),'malformed walk TSV row width')
            r=dict(zip(FIELDS,cols));
            for k in BOOLS:r[k]=boolean(r[k])
            for k in INTS:r[k]=uint(r[k])
            for k in ('distance_m','net_m'):r[k]=number(r[k]);need(r[k]>=0,'negative walking distance')
            for k in ('frame_real_dt_s','queued_dt_s'):r[k]=optional_scalar(r[k])
            r['confirmed_body']=vector(r['confirmed_body'],True)
            for k in ('confirmed_heading','confirmed_camera_forward'):r[k]=vector(r[k])
            r['physical_pre_script']=physical(r['physical_pre_script']);r['raw_wasd_mouse_heat']=raw(r['raw_wasd_mouse_heat'])
            for k in ('bridge_key','bridge_applied','road_applied'):r[k]=option_key(r[k])
            need(r['other_active_cameras'].startswith('[') and r['other_active_cameras'].endswith(']'),'invalid camera debug list')
            need(r['road_error']=='None' or r['road_error'].startswith('Some("') and r['road_error'].endswith('")'),'invalid road error option')
            r['road_error']=r['road_error']!='None'
            need(r['frame']==len(rows)+1 and (prev is None or r['elapsed_ms']>=prev['elapsed_ms']),'noncontiguous frame or clock rollback')
            need(r['queue_present']==(r['queued_dt_s'] is not None)==(r['physical_pre_script'] is not None),'inconsistent queued input witness')
            need(not r['scripted_this'] or r['queue_present'] and r['input_enabled'] and not r['input_paused'] and not r['manual_interaction'],'invalid scripted offer')
            need(not r['input_offered'] or r['queue_present'] and r['input_enabled'] and not r['input_paused'],'invalid walking offer')
            need(not r['world_layer'] or r['world_camera'],'world layer without active camera')
            need(r['road_ack_current']==(r['bridge_key'] is not None and r['bridge_key']==r['bridge_applied']==r['road_applied']),'road ack/key mismatch')
            need(prev is None or not prev['manual_interaction'] or r['manual_interaction'],'manual latch reverted')
            body=r['confirmed_body'];step=None
            if body is not None:
                if last_body is not None:step=math.dist(body,last_body);need(step<=2.000001,'nonordinary confirmed body step');walk+=step
                if origin is None:origin=body
                last_body=body
            expected_net=math.dist(last_body,origin) if last_body is not None else 0.
            need(abs(walk-r['distance_m'])<=.00006 and abs(expected_net-r['net_m'])<=.00006,'confirmed body/distance witness mismatch')
            r['confirmed_step_m']=step;r['confirmed_heading_change_deg']=angle(prev['confirmed_heading'],r['confirmed_heading']) if prev else None;r['confirmed_look_change_deg']=angle(prev['confirmed_camera_forward'],r['confirmed_camera_forward']) if prev else None
            rows.append(r);prev=r
    return rows,('exact_rows' if rows else 'header_only_no_observed_frames')


def episodes(rows,pred):
    active=[];current=[]
    for r in rows:
        if pred(r):current.append(r)
        elif current:active.append(current);current=[]
    if current:active.append(current)
    def episode(a):return dict(first_frame=a[0]['frame'],last_frame=a[-1]['frame'],frames=len(a),observed_real_dt_ms=sum(r['frame_real_dt_s']*1000 for r in a if r['frame_real_dt_s'] is not None),real_dt_count=sum(r['frame_real_dt_s'] is not None for r in a))
    return dict(rows=sum(map(len,active)),episodes=len(active),longest_by_frames=episode(max(active,key=len)) if active else None,longest_by_observed_real_dt=episode(max(active,key=lambda a:sum(r['frame_real_dt_s'] or 0 for r in a))) if active else None)


def summarize(rows):
    def pending(r):return r['road_worker_busy'] or not r['road_ack_current']
    def blank(r):return not r['world_camera'] or not r['world_layer']
    def blocked(r):return not r['queue_present'] or not r['input_enabled'] or r['input_paused']
    def motion(r):return any(r['raw_wasd_mouse_heat']['mouse'])
    def physical_walk(r):return bool(r['physical_pre_script'] and (r['physical_pre_script']['forward'] or r['physical_pre_script']['right']))
    preds={'world_camera_inactive':lambda r:not r['world_camera'],'world_layer_absent':lambda r:not r['world_layer'],'world_camera_or_layer_missing':blank,
        'road_worker_busy':lambda r:r['road_worker_busy'],'road_ack_missing':lambda r:not r['road_ack_current'],'road_pending':pending,
        'center_missing':lambda r:not r['center'],'owner_foot_missing':lambda r:not r['owner_foot_current'],'snow_unusable':lambda r:not r['snow_usable'],'snow_inexact':lambda r:not r['snow_exact'],'objects_not_current':lambda r:not r['object_current'],'ground_missing':lambda r:not r['ground'],
        'queue_or_controls_blocked':blocked,'road_pending_and_blocked':lambda r:pending(r) and blocked(r),'road_pending_and_camera_or_layer_missing':lambda r:pending(r) and blank(r),'camera_or_layer_missing_without_road_pending':lambda r:blank(r) and not pending(r),
        'raw_walk_key_blocked':lambda r:r['raw_wasd_mouse_heat']['wasd'] and blocked(r),'physical_walk_pre_script':physical_walk,'walk_offered':lambda r:r['input_offered'],'offered_without_confirmed_motion':lambda r:r['input_offered'] and r['confirmed_step_m'] is not None and r['confirmed_step_m']<=1e-8,
        'raw_mouse_present':motion,'raw_mouse_without_queued_physical_look':lambda r:motion(r) and (r['physical_pre_script'] is None or not any(r['physical_pre_script'][k] for k in ('yaw','pitch'))),
        'manual_or_mixed_latched':lambda r:r['manual_interaction'],'scripted_offer':lambda r:r['scripted_this']}
    potential=[r['physical_pre_script'] for r in rows if r['queue_present'] and r['input_enabled'] and not r['input_paused'] and not r['scripted_this'] and r['physical_pre_script'] is not None]
    return {'scope':'post-update camera/gates and pre-dispatch queue observations share frame ID but not exact operation timestamp; overlap is association, not proof of cause or displayed picture',
        'frames':len(rows),'first_pose':{k:rows[0][k] for k in ('confirmed_body','confirmed_heading','confirmed_camera_forward')},'distance_m':rows[-1]['distance_m'],'net_m':rows[-1]['net_m'],'observation_elapsed_ms':rows[-1]['elapsed_ms'],
        'episode_counts':{k:episodes(rows,v) for k,v in preds.items()},'timing_ms':{'real_frame':stats([r['frame_real_dt_s']*1000 for r in rows if r['frame_real_dt_s'] is not None]),'queued_delta':stats([r['queued_dt_s']*1000 for r in rows if r['queued_dt_s'] is not None]),'same_row_real_minus_queued':stats([(r['frame_real_dt_s']-r['queued_dt_s'])*1000 for r in rows if r['frame_real_dt_s'] is not None and r['queued_dt_s'] is not None])},
        'pre_script_physical_unpaused_queue_abs':{k:stats([abs(p[k]) for p in potential]) for k in ('forward','right','yaw','pitch')},'script_forward_contract':{'offered_frames':sum(r['scripted_this'] and r['input_offered'] for r in rows),'known_scripted_forward_when_offered':.65,'exact_post_script_yaw':'not recorded in schema; no inference'},
        'confirmed_body_step_m':stats([r['confirmed_step_m'] for r in rows if r['confirmed_step_m'] is not None]),'confirmed_heading_change_deg':stats([r['confirmed_heading_change_deg'] for r in rows if r['confirmed_heading_change_deg'] is not None]),'confirmed_camera_forward_change_deg':stats([r['confirmed_look_change_deg'] for r in rows if r['confirmed_look_change_deg'] is not None])}

def native_witness(path):
    if not path.is_file():return {'status':'missing_native_log'}
    need(path.stat().st_size<=32*1024**2,'native log cap exceeded')
    terminal=[];exits=[];route=[];shots=[];start=passive=script=0;new_capture_schema=False
    with path.open(encoding='utf-8-sig',errors='strict') as f:
        for line in f:
            line=line.rstrip('\r\n')
            if line=='ROAD_WALK actual_start_solo_intent=true':start+=1
            if line=='ROAD_WALK passive_frame_observation_begin':passive+=1
            if line=='ROAD_WALK verified_route_auto_offer_begin':script+=1
            if m:=RESULT.fullmatch(line):
                terminal.append(dict(sufficient=boolean(m[1]),reason=json.loads(m[2]),frames=uint(m[3]),distance_m=number(m[4]),net_m=number(m[5]),input_offered=uint(m[6]),blocked=uint(m[7]),gate_changes=uint(m[8]),inactive_world_frames=uint(m[9]),road_key_changes=uint(m[10]),screenshot_completed=uint(m[11]),manual_frames=uint(m[12]) if m[12] is not None else None,manual_interaction=boolean(m[13]) if m[13] is not None else None))
            elif line.startswith('ROAD_WALK RESULT '):raise ValueError('unknown native walk result schema')
            if m:=EXIT.fullmatch(line):
                x=dict(complete=uint(m[1]),missing=uint(m[2]))
                if m[3] is not None:x.update(requested=uint(m[3]),final_saved=boolean(m[4]))
                exits.append(x)
            elif line.startswith('ROAD_WALK EXIT '):raise ValueError('unknown/truncated native walk exit schema')
            if line.startswith(('ROAD_WALK screenshot_requested ','ROAD_WALK screenshot_complete ')) and re.search(r' native_frame=\d+$',line):new_capture_schema=True
            if m:=ROUTE.fullmatch(line):route.append(dict(road=m[1],access_points=uint(m[2]),route_points=uint(m[3]),road_length_m=number(m[4])))
            if m:=SHOT.fullmatch(line):shots.append((uint(m[1]),uint(m[2])))
    need(len(terminal)<=1 and len(exits)<=1 and len(route)<=1 and max(start,passive,script)<=1,'duplicate native proof witness')
    if new_capture_schema and exits:need('requested' in exits[0],'new native screenshot schema lacks requested/final_saved exit fields')
    return {'status':'terminal' if terminal else 'missing_terminal_result','result':terminal[0] if terminal else None,'exit':exits[0] if exits else None,'actual_start_intent':start==1,'passive_begin':passive==1,'auto_route_begin':script==1,'route':route[0] if route else None,'observed_screenshot_extents':sorted(set(shots))}


def run_report(path):
    path=path.resolve(strict=True);tsv=path/'walk-frames.tsv';rows,status=read_rows(tsv);native=native_witness(path/'native.log')
    out=dict(dataset_status=status,tsv_sha256=digest(tsv) if tsv.is_file() else None,native=native,automatic_comparison_eligible=False)
    if not rows:return out
    summary=summarize(rows);out['analysis']=summary
    t=native.get('result')
    if not t:return out
    need(t['frames']==len(rows) and abs(t['distance_m']-summary['distance_m'])<=.0006 and abs(t['net_m']-summary['net_m'])<=.0006,'terminal result and actual TSV body witness differ')
    keychanges=sum(a['bridge_key'] is not None and a['bridge_key']!=b['bridge_key'] for a,b in zip(rows,rows[1:]))
    need(t['input_offered']==summary['episode_counts']['walk_offered']['rows'] and t['inactive_world_frames']==summary['episode_counts']['world_camera_or_layer_missing']['rows'] and t['road_key_changes']==keychanges,'terminal counters differ from actual TSV')
    out['automatic_comparison_eligible']=bool(t['sufficient'] and t['reason']=='actual scripted walk and multiple road keys observed' and t['manual_interaction'] is False and t['manual_frames']==0 and not rows[-1]['manual_interaction'] and native['actual_start_intent'] and native['passive_begin'] and native['auto_route_begin'] and native['route'] and native['exit'] and native['exit']['complete']>0 and native['exit']['missing']==0 and ('requested' not in native['exit'] or native['exit']['requested']==native['exit']['complete'] and native['exit']['final_saved'] is True) and len(native['observed_screenshot_extents'])==1 and t['distance_m']>=20 and t['net_m']>=20 and t['input_offered']>=20 and keychanges>=2 and summary['episode_counts']['scripted_offer']['rows']>0 and summary['first_pose']['confirmed_body'] is not None)
    return out


def launch_pin(path,mode):
    p=path/'walk-launch.json';need(p.stat().st_size<=1024**2,'oversized walk launch metadata');m=json.loads(p.read_text(encoding='utf-8-sig'))
    need(m.get('mode')==str(mode) and re.fullmatch(r'[0-9a-f]{40}',m.get('rev','')) and all(re.fullmatch(r'[0-9a-f]{64}',m.get(k,'')) for k in ('exe_sha256','stage_sha')),'invalid build/stage/mode pin metadata')
    env=m.get('selected_forests');need(isinstance(env,dict),'missing selected environment')
    required={'FOREST_ROAD_WALK_PROOF':'1','FOREST_ROAD_ASYNC':str(mode),'FOREST_PLANET_GENERATION_V2':'1','FOREST_OWNER_TREE_BANK':'1','FOREST_FIELDBOOK_NORMAL_WORLD':'1','FOREST_FIELDBOOK_NORMAL_STATION':'1','FOREST_FIELDBOOK_PAGED_GROUND':'1'}
    need(all(env.get(k)==v for k,v in required.items()),'not the exact selected V2 HD Solo walk setup')
    slot=Path(env.get('FOREST_BOOK_PAGED_V2_SOLO_SLOT',''));need(slot.is_absolute() and slot.parent.resolve()==path.resolve() and slot.name=='fleet-v2.forest-globe-paged-extended-solo-checkpoint','missing exact private test slot')
    need(not slot.exists(),'private walk save was unexpectedly created')
    matched={k:v for k,v in m.items() if k not in ('mode','selected_forests')};matched['selected_forests']={k:v for k,v in env.items() if k not in ('FOREST_ROAD_ASYNC','FOREST_BOOK_PAGED_V2_SOLO_SLOT')}
    return matched


def compare(sync,asynchronous):
    sync=sync.resolve(strict=True);asynchronous=asynchronous.resolve(strict=True);need(sync!=asynchronous,'need distinct walk runs')
    a,b=run_report(sync),run_report(asynchronous)
    need(a['automatic_comparison_eligible'] and b['automatic_comparison_eligible'],'insufficient, mixed/manual or unobserved evidence: no automatic comparison')
    pa,pb=launch_pin(sync,0),launch_pin(asynchronous,1);need(pa==pb,'non-road build/asset/start/environment pin differs')
    need(a['native']['route']==b['native']['route'] and a['native']['observed_screenshot_extents']==b['native']['observed_screenshot_extents'],'actual route or observed screen extent differs')
    for key in ('confirmed_body','confirmed_heading','confirmed_camera_forward'):
        x,y=a['analysis']['first_pose'][key],b['analysis']['first_pose'][key];need(x is not None and y is not None and math.dist(x,y)<=1e-4,'actual initial confirmed body/look differs')
    return {'status':'matched_sufficient_auto_walk_diagnostic_only','scope':'launch pins are recorded capture metadata; actual auto route/pose/TSV/terminal witness verified, no GPU/display/visual acceptance or timing causal claim','matched_launch':pa,'sync':a,'async':b}


def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='command',required=True)
    a=sub.add_parser('run');a.add_argument('--run',type=Path,required=True)
    b=sub.add_parser('compare');b.add_argument('--sync',type=Path,required=True);b.add_argument('--async',dest='asynchronous',type=Path,required=True)
    args=p.parse_args();result=run_report(args.run) if args.command=='run' else compare(args.sync,args.asynchronous);print(json.dumps(result,indent=2,allow_nan=False))
    return 0 if args.command=='compare' or result['automatic_comparison_eligible'] else 2


if __name__=='__main__':
    try:raise SystemExit(main())
    except (OSError,ValueError,TypeError,KeyError) as e:raise SystemExit(f'Walk analysis refused: {e}')
