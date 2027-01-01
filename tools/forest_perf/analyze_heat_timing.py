#!/usr/bin/env python3
"""Offline analysis of bounded native all-tool stress timing. App cadence, not display FPS."""
import argparse
import csv
import json
import math
import re
from pathlib import Path

from analyze import digest, frame_stats, percentile
from analyze_road_walk import need, uint, number, boolean, NUM

FIELDS = 'native_frame elapsed_ns app_gap_ns phase tool input_held input_offered input_consumed pending source area_m2 body_step_m look_step_rad screenshot focused camera layer visible queued_dt_s staged foot_dirty control'.split()
TOOLS = frozenset('atem feuerstock feuerzeug sturmfeuerzeug bunsenbrenner unkrautbrenner doppel_unkrautbrenner flammenwerfer grosser_flammenwerfer lava_gun lavawerfer plasmapistole plasmagewehr plasmawerfer'.split())
BOOL = 'input_held input_offered pending screenshot focused camera layer visible foot_dirty control'.split()
CAP = 12 * 1024**2


def small_file(path):
    need(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= CAP,
         f'missing/empty/oversized evidence: {path.name}')


def read_rows(path):
    small_file(path)
    rows = []
    with path.open(newline='', encoding='utf-8-sig') as file:
        reader = csv.DictReader(file, delimiter='\t')
        need(reader.fieldnames == FIELDS, 'unexpected heat timing schema')
        for raw in reader:
            need(set(raw) == set(FIELDS) and all(v is not None for v in raw.values()), 'malformed timing row')
            r = {k: boolean(raw[k]) for k in BOOL}
            r.update({k: uint(raw[k]) for k in 'native_frame elapsed_ns app_gap_ns input_consumed source staged'.split()})
            r.update({k: number(raw[k]) for k in 'area_m2 body_step_m look_step_rad'.split()})
            dt = raw['queued_dt_s']
            r['queued_dt_s'] = None if dt in ('', 'None') else number(dt)
            r.update(phase=raw['phase'], tool=raw['tool'])
            need(r['native_frame'] > 0 and r['tool'] in TOOLS and r['phase'] in ('Burst', 'Drain'), 'invalid native frame/tool/phase')
            need(all(r[k] >= 0 for k in ('area_m2', 'body_step_m', 'look_step_rad')) and
                 (r['queued_dt_s'] is None or r['queued_dt_s'] >= 0), 'negative observation')
            need(not r['input_offered'] or r['input_held'], 'offered heat without held trigger')
            need(not r['control'] or not (r['input_held'] or r['input_offered'] or r['input_consumed']), 'heat in no-heat comparator')
            if rows:
                p = rows[-1]
                need(r['native_frame'] == p['native_frame']+1, 'noncontiguous native IDs')
                need(r['app_gap_ns'] > 0 and r['elapsed_ns'] == p['elapsed_ns']+r['app_gap_ns'], 'noncontiguous wall time')
                need(r['tool'] == p['tool'] and r['control'] == p['control'], 'mixed tool/control run')
                need(p['phase'] != 'Drain' or r['phase'] == 'Drain', 'returned to Burst after Drain')
                need(r['source'] >= p['source'] and r['area_m2'] >= p['area_m2'], 'canonical progress regressed')
                if r['control']:
                    need(r['source'] == p['source'] and r['area_m2'] == p['area_m2'], 'comparator changed canonical progress')
                elif r['input_consumed']:
                    need(r['source'] > p['source'] and r['area_m2'] > p['area_m2'], 'receipt without positive canonical progress')
                elif r['source'] != p['source'] or r['area_m2'] != p['area_m2']:
                    raise ValueError('canonical progress without observed receipt')
            else:
                need(r['app_gap_ns'] == 0 and r['elapsed_ns'] == 0 and r['phase'] == 'Burst', 'missing initial Burst anchor')
            rows.append(r)
    need(len(rows) >= 2, 'missing bounded timing intervals')
    return rows


def metrics(rows):
    vals = [r['app_gap_ns']/1e6 for r in rows if r['app_gap_ns'] > 0]
    if not vals:
        return None
    m = frame_stats(vals)
    m['over_25ms'] = sum(v > 25 for v in vals)
    return m


def wall(rows):
    return sum(r['app_gap_ns'] for r in rows)/1e9


def gaps(times):
    intervals = [(b-a)/1e6 for a, b in zip(times, times[1:])]
    return None if not intervals else {
        'intervals': len(intervals), 'ms_p50': percentile(intervals, .50),
        'ms_p95': percentile(intervals, .95), 'ms_p99': percentile(intervals, .99), 'ms_max': max(intervals),
    }


def describe(rows):
    # Right endpoint labels describe the observation after its frame. Do not
    # infer exact continuous input duration or native receipt timestamps within a frame.
    burst = [r for r in rows if r['phase'] == 'Burst']
    receipt = [r for r in rows if r['input_consumed']]
    offered = [r for r in burst if r['input_offered']]
    held = [r for r in burst if r['input_held']]
    pending = [r for r in burst if r['pending']]
    focus_bad = [r for r in burst if not r['focused']]
    optical_bad = [r for r in burst if not (r['camera'] and r['layer'] and r['visible'])]
    return {
        'scope': 'native post-frame monotonic app observation gap, NOT GPU execution or displayed frames; rates are app cadence',
        'interval_labels': 'right endpoint observation; held/offer wall sums are observed intervals, not exact OS input duration',
        'tool': rows[0]['tool'], 'control': rows[0]['control'],
        'frame_range': [rows[0]['native_frame'], rows[-1]['native_frame']],
        'source_range': [rows[0]['source'], rows[-1]['source']],
        'canonical_area_delta_m2': rows[-1]['area_m2']-rows[0]['area_m2'],
        'all': metrics(rows), 'burst': metrics(burst), 'drain': metrics([r for r in rows if r['phase']=='Drain']),
        'burst_pending': metrics(pending), 'burst_exact': metrics([r for r in burst if not r['pending']]),
        'burst_held': metrics(held), 'burst_held_not_offered': metrics([r for r in held if not r['input_offered']]),
        'burst_screenshot_requested': metrics([r for r in burst if r['screenshot']]),
        'burst_no_screenshot_requested': metrics([r for r in burst if not r['screenshot']]),
        'screenshot_caveat': 'request flag does not exclude async readback/write overhead in subsequent frames',
        'burst_unfocused_rows': len(focus_bad), 'burst_optical_failure_rows': len(optical_bad),
        'burst_held_rows': len(held), 'burst_offered_rows': len(offered),
        'burst_pending_rows': len(pending), 'burst_pending_observed_s': wall(pending),
        'burst_held_observed_s': wall(held), 'burst_offered_observed_s': wall(offered),
        'burst_queued_dt_s': sum(r['queued_dt_s'] or 0 for r in offered),
        'receipt_count': sum(r['input_consumed'] for r in receipt), 'receipt_frames': len(receipt),
        'receipt_observation_gaps': gaps([r['elapsed_ns'] for r in receipt]),
        'offer_observation_gaps': gaps([r['elapsed_ns'] for r in offered]),
        'held_body_step_m': sum(r['body_step_m'] for r in held),
        'held_look_step_rad': sum(r['look_step_rad'] for r in held),
        'burst_body_step_m': sum(r['body_step_m'] for r in burst),
        'burst_look_step_rad': sum(r['look_step_rad'] for r in burst),
        'burst_pending_body_step_m': sum(r['body_step_m'] for r in pending),
        'burst_pending_look_step_rad': sum(r['look_step_rad'] for r in pending),
        'burst_staged_frames': sum(r['staged'] > 0 for r in burst), 'burst_staged_rows_peak': max(r['staged'] for r in burst),
        'burst_foot_dirty_rows': sum(r['foot_dirty'] for r in burst),
        'worst_rows': [{k:r[k] for k in ('native_frame','app_gap_ns','phase','pending','input_held','input_offered','input_consumed','screenshot','staged','foot_dirty')} for r in sorted(burst,key=lambda r:r['app_gap_ns'], reverse=True)[:10]],
    }


def terminal(run, rows):
    path = run/'native.log'
    small_file(path)
    lines = path.read_text(encoding='utf-8-sig').splitlines()
    result = [line for line in lines if line.startswith('ALL_TOOL_PROOF RESULT ')]
    exits = [line for line in lines if line.startswith('HEAT_PROOF EXIT ')]
    times = [line for line in lines if line.startswith('ALL_TOOL_TIMING terminal ')]
    mode = 'Control' if rows[0]['control'] else 'Stress'
    vec = rf'DVec3\(({NUM}), ({NUM}), ({NUM})\)'
    initial = re.compile(rf'ALL_TOOL_TIMING start mode={mode} native_frame=(\d+) window=Some\(\(true, (\d+), (\d+), (\w+)\)\) actual_foot=ChunkId\((\d+)\) source=(\d+) area=({NUM}) body={vec} look={vec}')
    starts = [line for line in lines if line.startswith('ALL_TOOL_TIMING start ')]
    need(len(starts)==1 and (m:=initial.fullmatch(starts[0])) is not None, 'missing/malformed initial window and canonical timing witness')
    frame,w,h,present,foot,source,area,*pose=m.groups()
    need(uint(frame)==rows[0]['native_frame'] and uint(source)==rows[0]['source'] and number(area)==rows[0]['area_m2'] and uint(w)>0 and uint(h)>0,'initial timing metadata differs from first row')
    body=tuple(map(number,pose[:3]));look=tuple(map(number,pose[3:]))
    need(abs(math.hypot(*look)-1)<1e-3,'invalid initial look direction')
    end = re.compile(rf'ALL_TOOL_TIMING terminal mode={mode} rows={len(rows)} minimum_wall_s=10 path=(.+) error=None')
    need(len(times)==1 and (closed:=end.fullmatch(times[0])) is not None,'missing/mismatched terminal timing ledger')
    timing_path=Path(json.loads(closed[1]))
    need(timing_path.is_file() and timing_path.samefile(run/'heat-timing.tsv'),'terminal names a different timing file')
    need(len(result)==len(exits)==1, 'missing/duplicate closed native proof diagnostics')
    fields = dict(re.findall(r'(\w+)=([^\s]+)', result[0].split(' reason=', 1)[0]))
    need(fields.get('tool')==rows[0]['tool'] and fields.get('pass')=='true', 'native tool proof did not pass')
    need(fields.get('blank_frames')=='0', 'native proof reported optical failure')
    count=sum(r['input_consumed'] for r in rows)
    need(uint(fields.get('accepted_receipts',''))==count, 'timing and native accepted receipt counts differ')
    if rows[0]['control']:
        need(count==0,'no-heat control has receipts')
    else:
        need(count>=2,'timing has insufficient actual receipt observations')
    need(re.fullmatch(r'HEAT_PROOF EXIT complete=(\d+) missing=0 requested=\1 final_saved=true', exits[0]) is not None,
         'native proof did not finish its capture ledger')
    return {'native_log_sha256':digest(path), 'native_result':result[0],
            'initial_window': [uint(w),uint(h),present], 'initial_foot_chunk':uint(foot),
            'initial_body':body, 'initial_look':look}


def launch_pin(run, rows):
    p=run/'walk-launch.json'
    small_file(p)
    m=json.loads(p.read_text(encoding='utf-8-sig'))
    need(re.fullmatch(r'[0-9a-f]{40}',m.get('rev','')) is not None and
        all(re.fullmatch(r'[0-9a-f]{64}',m.get(k,'')) for k in ('exe_sha256','stage_sha')), 'missing exact launch pins')
    env=m.get('selected_forests')
    need(isinstance(env,dict), 'missing recorded launch environment')
    proof='heat:'+rows[0]['tool']+(':control' if rows[0]['control'] else ':stress')
    need(m.get('proof')==proof and env.get('FOREST_ROAD_WALK_PROOF')==proof,'launch and timing proof mismatch')
    need(env.get('FOREST_PLANET_SIZE')=='medium' and env.get('FOREST_SESSION_NETWORK_SCOPE')=='local' and
        env.get('FOREST_PLANET_GENERATION_V2')=='1', 'not recorded medium V2 local proof')
    for flag in ('TRACE_CHROME','FOREST_PERF_RENDER','FOREST_PERF_OCCLUSION','FOREST_PERF_TRACE_MARKERS'):
        need(flag not in env, f'incompatible timing experiment: {flag}')
    return m


def analyze_run(run):
    run=run.resolve(strict=True)
    file=run/'heat-timing.tsv'
    rows=read_rows(file)
    report=describe(rows)
    m=launch_pin(run,rows)
    report.update(terminal(run,rows))
    report.update(timing_sha256=digest(file), launch_sha256=digest(run/'walk-launch.json'),
                  launch_rev=m['rev'], exe_sha256=m['exe_sha256'], stage_sha=m['stage_sha'])
    need(rows[-1]['elapsed_ns']>=10_000_000_000,'bounded capture shorter than ten seconds')
    need(report['burst_unfocused_rows']==report['burst_optical_failure_rows']==0,'unfocused or optical-failure timing window')
    need(report['burst_body_step_m']>0.015 and report['burst_look_step_rad']>0.001,'no actual motion/look in timing window')
    # Native result+capture close is not an independent child-process exit proof.
    report['acceptance_scope']='native self-reported closed timing only; independently recorded process exit and visual/GPU evidence not verified'
    return report,m


def compare(heat, control):
    h,hm=heat
    c,cm=control
    need(not h['control'] and c['control'] and h['tool']==c['tool'],'not matching heat and no-heat modes')
    need(all(hm[k]==cm[k] for k in ('rev','exe_sha256','stage_sha')),'different build/assets')
    # Only the proof selector and unique private save may change. Refuse all
    # silent differences, including renderer/mode/world settings.
    ignore={'FOREST_ROAD_WALK_PROOF','FOREST_BOOK_PAGED_V2_SOLO_SLOT'}
    def comparable(m):
        return {k:v for k,v in m['selected_forests'].items() if k not in ignore}
    need(comparable(hm)==comparable(cm) and hm.get('rust_log')==cm.get('rust_log'),'different runtime configuration')
    need(h['initial_window']==c['initial_window'] and h['initial_foot_chunk']==c['initial_foot_chunk'],'different initial window/foot chunk')
    need(math.dist(h['initial_body'],c['initial_body'])<=0.25 and math.dist(h['initial_look'],c['initial_look'])<=0.02,'initial body/look geometry differs')
    # Same workload duration must not be inferred simply from total launch time.
    hs=h['burst']['observed_seconds']; cs=c['burst']['observed_seconds']
    need(min(hs,cs)>0 and max(hs,cs)/min(hs,cs)<=1.10,'burst wall duration mismatch')
    return {
        'scope':'same recorded build/assets/config/tool and comparable burst duration, window and initial pose/chunk; no exact trajectory or on-screen presentation equivalence established; not controlled causal A/B',
        'heat_minus_control_ms':{key:h['burst'][key]-c['burst'][key] for key in ('frame_ms_p50','frame_ms_p95','frame_ms_p99','frame_ms_max')},
        'heat_motion_m':h['burst_body_step_m'],'control_motion_m':c['burst_body_step_m'],
        'heat_look_rad':h['burst_look_step_rad'],'control_look_rad':c['burst_look_step_rad'],
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run',type=Path,required=True)
    parser.add_argument('--control',type=Path)
    args=parser.parse_args()
    try:
        heat=analyze_run(args.run)
        out={'heat':heat[0]}
        if args.control:
            control=analyze_run(args.control)
            out.update(control=control[0],comparison=compare(heat,control))
        print(json.dumps(out,indent=2,allow_nan=False))
    except (ValueError,OSError,KeyError,TypeError) as err:
        parser.exit(2,f'heat timing evidence rejected: {err}\n')


if __name__=='__main__':
    main()


