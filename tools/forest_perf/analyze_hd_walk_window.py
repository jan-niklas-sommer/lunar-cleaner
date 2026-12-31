#!/usr/bin/env python3
"""Strict offline bounded screenshot-free V2 HD scripted-walk app timing."""
import argparse
import csv
import json
from pathlib import Path
import re
from collections import Counter

from analyze import digest, frame_stats
from analyze_road_walk import need, uint, number, boolean, NUM

FIELDS='frame elapsed_ns app_gap_ns phase width height focused present_mode'.split()
ARM=re.compile(r'FOREST_PERF_HD_WALK_START app_frame=(\d+)')
CUTOFF=re.compile(r'FOREST_PERF_HD_WALK_CUTOFF reason=(\w+) app_frame=(\d+) walk_frames=(\d+) elapsed_ms=(\d+) trace_bytes=(\d+)')
ROUTE=re.compile(r'ROAD_WALK actual_route road=(RoadId\(\d+\)) access_points=(\d+) route_points=(\d+) road_length_m=('+NUM+r')')
ROUTE_START=re.compile(r'ROAD_WALK_TRACE route_start native_frame=Some\((\d+)\) elapsed_ms=(\d+)')
FIRST_OFFER=re.compile(r'ROAD_WALK_TRACE first_admitted_forward native_frame=Some\((\d+)\) elapsed_ms=(\d+)')
RESULT=re.compile(r'ROAD_WALK_TRACE RESULT reason=("(?:[^"\\]|\\.)*") observed=(true|false) armed=(true|false) route_complete=(true|false) frames=(\d+) distance_m=('+NUM+r') net_m=('+NUM+r') offers=(\d+) blocked=(\d+) gate_changes=(\d+) inactive_world_frames=(\d+) road_key_changes=(\d+) manual=(true|false) elapsed_ms=(\d+) valid_route=(true|false) visual_proof=(true|false)')


def lines(path, cap=32*1024**2):
    need(path.is_file() and 0<path.stat().st_size<=cap,f'missing/empty/oversized evidence: {path.name}')
    with path.open(encoding='utf-8-sig',errors='strict') as f:return f.read().splitlines()


def exactly_one(log,pattern,prefix):
    hits=[(i,pattern.fullmatch(s)) for i,s in enumerate(log) if s.startswith(prefix)]
    need(len(hits)==1 and hits[0][1] is not None,f'missing/duplicate/malformed witness: {prefix}')
    return hits[0]


def exit_witness(batch,run):
    """Use actual separately captured child-process exit, not native success text."""
    log=lines(batch)
    begin=[];active=None;ends=[]
    for i,line in enumerate(log):
        if m:=re.fullmatch(r'BEGIN mode=(\S+) dir=(.+)',line):
            active=None
            if Path(m[2]).resolve()==run:
                begin.append((i,m[1]));active=m[1]
        elif m:=re.fullmatch(r'BEGIN explicitly bounded diagnostic dir=(.+)',line):
            active=None
            if Path(m[1]).resolve()==run:
                begin.append((i,'explicit_diagnostic'));active='explicit_diagnostic'
        if m:=re.fullmatch(r'END mode=(\S+) actual_exit=(-?\d+)',line):
            if active==m[1]:ends.append((i,int(m[2]),None));active=None
        elif m:=re.fullmatch(r'END actual_exit=(-?\d+) external_killed=(True|False) trace_bytes=(\d+) csv_bytes=(\d+)',line):
            if active=='explicit_diagnostic':ends.append((i,int(m[1]),dict(external_killed=m[2]=='True',trace_bytes=uint(m[3]),csv_bytes=uint(m[4]))));active=None
    need(len(begin)==len(ends)==1 and begin[0][0]<ends[0][0],'missing/duplicate actual child process exit for exact run')
    need(ends[0][1]==0,'native child process exited nonzero')
    out={'batch_sha256':digest(batch),'mode':begin[0][1],'native_exit':ends[0][1]}
    if ends[0][2] is not None:
        out.update(ends[0][2]);need(not out['external_killed'],'external diagnostic guard killed process')
        need(out['trace_bytes']==(run/'chrome-cpu.json').stat().st_size and out['csv_bytes']==(run/'frames.csv').stat().st_size,'closed archive sizes differ from actual process wrapper')
    return out


def launch_pin(run):
    path=run/'walk-launch.json';m=json.loads('\n'.join(lines(path,1024**2)))
    need(m.get('proof')=='trace' and m.get('mode') in ('0','1') and re.fullmatch(r'[0-9a-f]{40}',m.get('rev',''))
         and all(re.fullmatch(r'[0-9a-f]{64}',m.get(k,'')) for k in ('exe_sha256','stage_sha')),'invalid exact trace launch pins')
    env=m.get('selected_forests');need(isinstance(env,dict),'missing selected environment')
    required=dict(FOREST_ROAD_WALK_PROOF='trace',FOREST_ROAD_ASYNC=m['mode'],FOREST_PLANET_GENERATION_V2='1',FOREST_OWNER_TREE_BANK='1',
        FOREST_FIELDBOOK='1',FOREST_FIELDBOOK_EXTENDED='1',FOREST_FIELDBOOK_NORMAL_WORLD='1',FOREST_FIELDBOOK_NORMAL_STATION='1',
        FOREST_FIELDBOOK_PAGED_GROUND='1',FOREST_STATION_NATIVE_QA='1',FOREST_SESSION_NETWORK_SCOPE='local')
    need(all(env.get(k)==v for k,v in required.items()) and env.get('FOREST_PLANET_SIZE') in ('small','medium','large'),'not exact selected V2 HD local Solo trace')
    forbidden=['FOREST_SESSION_ROLE','FOREST_STATION_NATIVE_AUTOPROOF','FOREST_STATION_NATIVE_SAVE_CREATE','FOREST_STATION_NATIVE_SAVE_RESTORE',
        'FOREST_LIFE_PROOF','FOREST_LIFE_PROOF_HOME','FOREST_LIFE_PROOF_WARM','FOREST_GLOBAL_PROOF','FOREST_BOOK_PAGED_HOST_SLOT',
        'FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT','FOREST_BOOK_COMPACT_SOLO_SLOT','FOREST_FIELDBOOK_COMPACT_SOLO','FOREST_PERF_RENDER','FOREST_PERF_OCCLUSION','FOREST_SNOW_PAGES']
    need(not any(k in env for k in forbidden),'conflicting proof, role or rendering experiment')
    slot=Path(env.get('FOREST_BOOK_PAGED_V2_SOLO_SLOT',''));frames=Path(env.get('FOREST_PERF_FRAMES',''));root=Path(env.get('FOREST_ASSET_ROOT',''))
    need(slot.is_absolute() and slot.parent.resolve()==run and slot.name=='fleet-v2.forest-globe-paged-extended-solo-checkpoint' and not slot.exists() and not slot.is_symlink(),'invalid/reused exact private slot')
    need(frames.is_absolute() and frames.parent.resolve()==run and frames.name=='frames.csv','invalid exact frames output')
    need(root.is_absolute() and '500k' in root.name,'missing recorded private 500k asset stage')
    goal=uint(env.get('FOREST_PERF_BOUNDED_SECONDS',''));need(8<=goal<=12,'invalid requested bounded seconds')
    mode='chrome' if env.get('FOREST_PERF_TRACE_MARKERS') in ('1','true') else 'normal'
    trace=run/'chrome-cpu.json'
    if mode=='normal':need('FOREST_PERF_TRACE_MARKERS' not in env and not trace.exists() and not trace.is_symlink(),'normal capture must not contain Chrome markers/output')
    else:
        recorded=Path(m.get('trace_chrome',''))
        need(recorded.is_absolute() and recorded.parent.resolve()==run and recorded.name=='chrome-cpu.json','missing exact recorded Chrome diagnostic output')
        need(m.get('native_soft_limit')==96*1024**2 and isinstance(m.get('external_hard_limit'),int) and m['external_hard_limit']>=m['native_soft_limit'],'missing explicit native/external trace guards')
        need(trace.is_file() and not trace.is_symlink() and 0<trace.stat().st_size<=min(128*1024**2,m['external_hard_limit']),'missing/oversized Chrome diagnostic artifact')
    return m,goal,mode,trace


def window_report(run,batch,expected_road=None):
    run=run.resolve(strict=True);batch=batch.resolve(strict=True)
    need(run.is_dir() and run.name.startswith('road-walk-'),'invalid actual private walk directory')
    launch,goal,mode,chrome=launch_pin(run);process=exit_witness(batch,run)
    need((mode=='chrome')==(process['mode']=='explicit_diagnostic'),'explicit Chrome diagnostic requires its actual guarded child wrapper; normal run cannot use it')
    need(not any(p.name.startswith('walk-') and p.suffix.lower() in ('.png','.jpg','.jpeg','.tsv') for p in run.iterdir()),'screenshot or verbose walk TSV exists in timing-only run')
    log=lines(run/'native.log')
    need(not any(s.startswith(('ROAD_WALK screenshot_','ROAD_WALK RESULT ','ROAD_WALK EXIT ')) for s in log),'visual walk proof contaminated timing-only run')
    need(log.count('ROAD_WALK actual_start_solo_intent=true')==1 and log.count('ROAD_WALK passive_frame_observation_begin')==1,'missing actual native start/passive observation')
    r_idx,r=exactly_one(log,ROUTE,'ROAD_WALK actual_route ');rs_idx,rs=exactly_one(log,ROUTE_START,'ROAD_WALK_TRACE route_start ');of_idx,of=exactly_one(log,FIRST_OFFER,'ROAD_WALK_TRACE first_admitted_forward ')
    a_idx,a=exactly_one(log,ARM,'FOREST_PERF_HD_WALK_START ');c_idx,c=exactly_one(log,CUTOFF,'FOREST_PERF_HD_WALK_CUTOFF ');t_idx,t=exactly_one(log,RESULT,'ROAD_WALK_TRACE RESULT ')
    need(r_idx<rs_idx<of_idx<a_idx<c_idx<t_idx and uint(rs[1])<=uint(of[1]) and uint(rs[2])<=uint(of[2]),'invalid native route/arm/cutoff chronology')
    route=dict(road=r[1],access_points=uint(r[2]),route_points=uint(r[3]),road_length_m=number(r[4]))
    need(route['access_points']>0 and route['route_points']>0 and 0<route['road_length_m']<=40 and (expected_road is None or route['road']==expected_road),'native route differs or is invalid')
    n=uint(a[1]);m,count,elapsed,trace_bytes=map(uint,c.groups()[1:]);need(c[1]=='walk_budget' and n>0 and m>n and count==m-n+1 and count>=30,'invalid complete actual bounded cutoff')
    need(elapsed<=60_000 and (trace_bytes==0 if mode=='normal' else 0<trace_bytes<96*1024**2 and trace_bytes<=chrome.stat().st_size),'invalid cutoff trace/overall budget')
    terminal=dict(reason=json.loads(t[1]),observed=boolean(t[2]),armed=boolean(t[3]),route_complete=boolean(t[4]),frames=uint(t[5]),distance_m=number(t[6]),net_m=number(t[7]),offers=uint(t[8]),blocked=uint(t[9]),gate_changes=uint(t[10]),inactive_world_frames=uint(t[11]),road_key_changes=uint(t[12]),manual=boolean(t[13]),elapsed_ms=uint(t[14]),valid_route=boolean(t[15]),visual_proof=boolean(t[16]))
    need(terminal['reason']=='walk_budget' and terminal['observed'] and terminal['armed'] and terminal['valid_route'] and not terminal['visual_proof'] and not terminal['manual'] and terminal['frames']>=count and 0<terminal['offers']<=terminal['frames']
         and .1<terminal['distance_m'] and 0<terminal['net_m']<=terminal['distance_m']+.001 and all(terminal[k]<=terminal['frames'] for k in ('blocked','gate_changes','inactive_world_frames','road_key_changes')) and terminal['elapsed_ms']>=uint(of[2]),'invalid/off-route/manual native trace terminal')
    path=run/'frames.csv';need(path.is_file() and 0<path.stat().st_size<=32*1024**2,'missing/oversized actual frame CSV')
    prev=None;window=[];arm=None
    with path.open(encoding='utf-8-sig',newline='') as f:
        reader=csv.DictReader(f);need(reader.fieldnames==FIELDS,'unknown frame CSV schema')
        for row in reader:
            need(set(row)==set(FIELDS) and all(v is not None for v in row.values()),'truncated frame CSV row')
            idx,ns,dt,w,h=map(uint,(row['frame'],row['elapsed_ns'],row['app_gap_ns'],row['width'],row['height']))
            need(idx>0 and 0<dt<=ns and w>0 and h>0 and row['phase'] in ('play','loading','menu','fatal') and row['present_mode']!='','invalid frame CSV value')
            boolean(row['focused'])
            if prev is not None:need(idx==prev[0]+1 and ns-prev[1]==dt,'noncontiguous actual frame or interval/elapsed mismatch')
            prev=(idx,ns)
            if idx==n:arm=(idx,ns)
            if n<idx<=m:window.append((idx,ns,dt/1e6,row['phase'],w,h,row['focused'],row['present_mode']))
    need(arm is not None and prev is not None and prev[0]==m and len(window)==m-n,'incomplete exact arm+1..cutoff frame window')
    ms=[x[2] for x in window];seconds=sum(ms)/1000
    need(goal-.05<=seconds<=goal+ms[-1]/1000+.1 and abs(seconds-(window[-1][1]-arm[1])/1e9)<1e-8,'actual window duration differs from requested bounded goal')
    sigs=Counter((x[4],x[5],x[6],x[7]) for x in window)
    need(len(sigs)==1 and next(iter(sigs))[2]=='true','actual window focus/resolution/present mode changed')
    w,h,focus,present=next(iter(sigs))
    return {'status':'valid_bounded_route_prefix_app_timing_only','scope':'actual Last-to-Last app intervals; no displayed FPS, GPU time, visual acceptance or full route claim',
        'launch':launch,'process':process,'kind':mode,'native_route':route,'native_result':terminal,'frame_csv_sha256':digest(path),
        'arm_app_frame':n,'cutoff_app_frame':m,'first_sample_app_frame':n+1,'native_walk_frames_including_arm':count,'cutoff_trace_bytes':trace_bytes,
        'phase_counts':dict(Counter(x[3] for x in window)),'observed_window':dict(width=w,height=h,focused=boolean(focus),present_mode=present),
        'metrics':frame_stats(ms),'worst_intervals':[dict(frame=x[0],app_gap_ms=x[2]) for x in sorted(window,key=lambda x:-x[2])[:20]]}


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--run',type=Path,required=True);p.add_argument('--batch-log',type=Path,required=True);p.add_argument('--expected-road',help='optional exact RoadId(...) from reference actual run')
    a=p.parse_args();print(json.dumps(window_report(a.run,a.batch_log,a.expected_road),indent=2,allow_nan=False));return 0


if __name__=='__main__':
    try:raise SystemExit(main())
    except (OSError,ValueError,TypeError,KeyError) as e:raise SystemExit(f'HD walk timing refused: {e}')
