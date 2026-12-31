#!/usr/bin/env python3
"""CPU Chrome trace attribution. No GPU execution time or display FPS inferred."""
import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass
import heapq
import json
import math
from pathlib import Path
import re

from analyze import digest, native_frames, native_snow, percentile


@dataclass(frozen=True)
class Span:
    pid: object
    tid: object
    name: str
    cat: str
    start: float
    end: float
    args: dict


def number(x):
    return isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(x)


def ident(x):
    return (isinstance(x, int) and not isinstance(x, bool)) or isinstance(x, str) and bool(x)


def parse_trace(data):
    """Strict complete JSON only. Pair synchronous B/E by process/thread and stack.

    File order breaks equal timestamp ties. Async/flow/instant/counter phases are
    not CPU spans. Malformed spans are counted; never invent their end time.
    """
    events = data.get('traceEvents') if isinstance(data, dict) else data
    if not isinstance(events, list):
        raise ValueError('expected complete Chrome trace JSON array or traceEvents object')
    lanes, names, count, tainted = defaultdict(list), {}, Counter(), set()
    count['events'] = len(events)
    for seq, e in enumerate(events):
        if not isinstance(e, dict) or not isinstance(e.get('ph'), str):
            count['malformed'] += 1
            continue
        ph, pid, tid = e['ph'], e.get('pid'), e.get('tid')
        if ph == 'M':
            args = e.get('args', {})
            if ident(pid) and ident(tid) and e.get('name') == 'thread_name' and isinstance(args, dict) and isinstance(args.get('name'), str):
                names[pid, tid] = args['name']
            count['metadata'] += 1
            continue
        if ph not in ('X', 'B', 'E'):
            count['ignored_async_flow_or_other'] += 1
            continue
        ts = e.get('ts')
        if not ident(pid) or not ident(tid) or not number(ts) or ts < 0:
            count['malformed'] += 1
            if ph in ('B','E') and ident(pid) and ident(tid):
                tainted.add((pid,tid))
            continue
        lanes[pid, tid].append((float(ts), seq, e))
    spans = []
    for (pid, tid), lane in lanes.items():
        stack = []
        for ts, _, e in sorted(lane, key=lambda row: row[:2]):
            ph, name, cat = e['ph'], e.get('name'), e.get('cat', '')
            args = e.get('args', {})
            if not isinstance(args, dict):
                args = {}
            if ph in ('B','E') and (pid,tid) in tainted:
                count['tainted_lane_pair_events'] += 1
                continue
            if ph == 'E':
                if not stack:
                    count['unmatched_end'] += 1
                    continue
                a, bname, bcat, bargs = stack.pop()
                if name not in (None,'') and name != bname:
                    count['mismatched_end'] += 1
                    count['unmatched_begin'] += len(stack) + 1
                    stack.clear()  # do not guess a recovery hierarchy
                    continue
                spans.append(Span(pid, tid, bname, bcat, a, ts, {**args, **bargs}))
                continue
            if not isinstance(name, str) or not name or not isinstance(cat, str):
                count['malformed'] += 1
                if ph == 'B':  # would otherwise pair a later E with its parent
                    count['unmatched_begin'] += len(stack)
                    stack.clear()
                continue
            if ph == 'B':
                stack.append((ts, name, cat, args))
                continue
            dur = e.get('dur')
            if not number(dur) or dur < 0 or not math.isfinite(ts + dur):
                count['malformed'] += 1
                continue
            spans.append(Span(pid, tid, name, cat, ts, ts + dur, args))
        count['unmatched_begin'] += len(stack)
    count['complete_spans'] = len(spans)
    return spans, names, dict(count)


def distribution(values):
    if not values:
        return None
    ms = [v / 1000 for v in values]
    return {'count': len(ms), 'total_ms': sum(ms), 'p50_ms': percentile(ms, .5),
            'p95_ms': percentile(ms, .95), 'p99_ms': percentile(ms, .99), 'max_ms': max(ms)}


def attribution(spans, start, end):
    """Partition instrumented thread wall-time, never count parent+child twice.

    A unique innermost active interval must be contained in ALL overlapping
    spans. Crossing/coincident intervals without unique owner go to ambiguity
    instead of arbitrary attribution. Exclusive time includes waiting/sleep
    inside a span (not CPU cycles). Clip totals to explicit window bounds.
    """
    lanes = defaultdict(list)
    for ix, s in enumerate(spans):
        if s.start < end and s.end > start or s.start == s.end and start <= s.start < end:
            lanes[s.pid, s.tid].append((ix, s))
    exclusive = defaultdict(float)
    per_lane = {}
    clipped = {}
    for lane, rows in lanes.items():
        changes = defaultdict(list)
        for ix, s in rows:
            a, b = max(start, s.start), min(end, s.end)
            clipped[ix] = max(0., b - a)
            if a < b:
                changes[a].append((True, ix, s))
                changes[b].append((False, ix, s))
        active, duplicate = set(), Counter()
        latest, earliest_end = [], []
        prev, covered, ambiguous = None, 0., 0.
        for t, edges in sorted(changes.items()):
            if prev is not None and active:
                length = t - prev
                covered += length
                while latest and latest[0][2] not in active:
                    heapq.heappop(latest)
                while earliest_end and earliest_end[0][1] not in active:
                    heapq.heappop(earliest_end)
                neg_a, b, ix = latest[0]
                # Use original boundaries for nesting (clipping can make
                # different ancestors appear identical at window edges).
                if b <= earliest_end[0][0] and duplicate[-neg_a, b] == 1:
                    exclusive[ix] += length
                else:
                    ambiguous += length
            # End before begin at shared boundary; zero-width spans ignored.
            for entering, ix, s in sorted(edges, key=lambda x: x[0]):
                key = (s.start, s.end)
                if entering:
                    active.add(ix)
                    duplicate[key] += 1
                    heapq.heappush(latest, (-s.start, s.end, ix))
                    heapq.heappush(earliest_end, (s.end, ix))
                else:
                    active.remove(ix)
                    duplicate[key] -= 1
            prev = t
        per_lane[lane] = {'instrumented_union_ms': covered / 1000,
                          'ambiguous_overlap_ms': ambiguous / 1000,
                          'attributed_exclusive_ms': (covered - ambiguous) / 1000}
    return clipped, exclusive, per_lane


def analyze_window(spans, names, start, end):
    if not number(start) or not number(end) or not 0 <= start < end:
        raise ValueError('window must have finite increasing nonnegative microsecond endpoints')
    clipped, exclusive, lanes = attribution(spans, start, end)
    groups = defaultdict(lambda: [[], [], 0])
    for ix, inclusive in clipped.items():
        s = spans[ix]
        key = s.pid, s.tid, s.cat, s.name
        a = groups[key]
        a[0].append(inclusive)
        a[1].append(exclusive[ix])
        a[2] += int(s.start < start or s.end > end)
    rows = [{'pid': p, 'tid': t, 'thread_name': names.get((p,t)), 'category': c,
             'name': n, 'inclusive_in_window': distribution(inc),
             'exclusive_attributed_in_window': distribution(exc), 'clipped_spans': cut}
            for (p,t,c,n), (inc,exc,cut) in groups.items()]
    rows.sort(key=lambda r: (-r['exclusive_attributed_in_window']['total_ms'], str(r['pid']), str(r['tid']), r['name']))
    return {'start_us': start, 'end_us': end, 'window_ms': (end-start)/1000,
            'threads': [{'pid': p, 'tid': t, 'thread_name': names.get((p,t)), **v} for (p,t), v in lanes.items()], 'spans': rows}


def frame_windows(spans, names, pattern, pid, tid, report_start, report_end, limit):
    """Exact caller-chosen regex on one thread only. No assumed Bevy frame names."""
    rx = re.compile(pattern)
    selected = [s for s in spans if str(s.pid) == pid and str(s.tid) == tid and rx.fullmatch(s.name)
                and report_start <= s.start < s.end <= report_end]
    selected.sort(key=lambda s:s.start)
    if not selected:
        return {'status': 'no_matching_complete_frames'}
    if any(a.end > b.start for a,b in zip(selected,selected[1:])):
        raise ValueError('selected frame markers overlap/nest; use one exact nonoverlapping schedule on one thread')
    # Attribution only for slowest frames; scanning every span per frame is
    # unnecessary, and the short diagnostic cap keeps worst-case memory bounded.
    slow = sorted(selected,key=lambda s:s.end-s.start,reverse=True)[:limit]
    return {'status': 'explicit_trace_span_windows_not_display_frames',
            'frame_span_wall_time': distribution([s.end-s.start for s in selected]),
            'slowest_windows':[analyze_window(spans, names, s.start, s.end) for s in slow]}


ASYNC_SNOW = re.compile(r'E247_SNOW_ASYNC_RESULT id=(.*?) staged=(true|false) frontier=(\d+) current=(true|false) '
                        r'outcome=(ready|deferred|error) snapshot_us=(\d+) worker_us=(\d+) wall_us=(\d+) '
                        r'cache_bytes=(\d+) vertices=(\d+) indices=(\d+) refined=(\d+)')


def snow_async(path):
    rows, malformed = [], 0
    with path.open(encoding='utf-8-sig',errors='replace') as f:
        for line in f:
            if 'E247_SNOW_ASYNC_RESULT' not in line:
                continue
            m = ASYNC_SNOW.search(line)
            if not m:
                malformed += 1
                continue
            chunk, staged, frontier, current, outcome, snapshot, worker, wall, cache, vertices, indices, refined = m.groups()
            rows.append({'chunk':chunk, 'staged':staged=='true', 'frontier':int(frontier),'current':current=='true','outcome':outcome,
                         'snapshot_us':int(snapshot),'worker_us':int(worker),'wall_us':int(wall),'cache_bytes':int(cache),
                         'vertices':int(vertices),'indices':int(indices),'refined':int(refined)})
    groups = defaultdict(list)
    for r in rows:
        groups[r['staged'],r['current'],r['outcome']].append(r)
    return {'scope':'asynchronous CPU job observations, wall=submitted-to-report; no shared frame/pulse ID or clock anchor; current ready is not GPU visibility',
            'malformed_lines':malformed, 'groups':[{'staged':s,'current':c,'outcome':o,'count':len(rs),
             **{field:distribution([r[field] for r in rs]) for field in ('snapshot_us','worker_us','wall_us')},
             'max_cache_bytes':max(r['cache_bytes'] for r in rs),'max_vertices':max(r['vertices'] for r in rs),'max_indices':max(r['indices'] for r in rs)}
             for (s,c,o),rs in sorted(groups.items())]}


# Proposed future trace span contract, never inferred from old job ids/ticks.
# Numeric fields in `args` OR Bevy 0.20.1 formatted span name, exact syntax.
PULSE_RE = re.compile(r'forest_perf_pulse: pulse_id=(\d+) frame_id=(\d+) stage="?(input|enqueue|worker_begin|worker_end|publish|hud|tool_visible)"?(?: job_id=(\d+) frontier=(\d+) frontier_known=(true|false))?')
FRAME_RE = re.compile(r'forest_perf_frame: frame_id=(\d+) elapsed_ns=(\d+) app_gap_ns=(\d+) phase="?(menu|loading|play|fatal)"?')
STAGES = ('input','enqueue','worker_begin','worker_end','publish','hud','tool_visible')


def pulse_chain(spans, frame_rows=None, frame_pid=None):
    rows = defaultdict(lambda: defaultdict(list))
    bad = 0
    for s in spans:
        m=PULSE_RE.fullmatch(s.name)
        if m:
            pulse, frame, stage=int(m[1]), int(m[2]), m[3]
            job = (int(m[4]),int(m[5]),m[6]=='true') if m[4] is not None else None
        elif s.name=='forest_perf_pulse':
            pulse, frame, stage=(s.args.get(k) for k in ('pulse_id','frame_id','stage'))
            if not (isinstance(pulse,int) and not isinstance(pulse,bool) and pulse>0 and isinstance(frame,int) and not isinstance(frame,bool) and frame>0 and stage in STAGES):
                bad+=1
                continue
            job = tuple(s.args.get(k) for k in ('job_id','frontier','frontier_known')) if 'job_id' in s.args else None
        else:
            if s.name.startswith('forest_perf_pulse:'):
                bad+=1
            continue
        if pulse<=0 or frame<=0 or job is not None and not (all(isinstance(v,int) and not isinstance(v,bool) and v>=0 for v in job[:2]) and isinstance(job[2],bool) and (job[0]>0)==job[2] and (job[2] or job[1]==0)):
            bad+=1
            continue
        rows[s.pid,pulse][stage].append((s.start,frame,s.tid,job))
    complete, incomplete, duplicate, nonmonotonic, mismatched_job=[],0,0,0,0
    pairs=[('input','enqueue'),('enqueue','worker_begin'),('worker_begin','worker_end'),('worker_end','publish'),('input','hud'),('input','tool_visible')]
    partial_pairs=defaultdict(list)
    for (pid,pulse), stages in rows.items():
        if any(len(v)!=1 for v in stages.values()):
            duplicate+=1
            continue
        d={stage:entries[0] for stage,entries in stages.items()}
        # Even without HUD/tool marks, a genuine unique observed stage pair
        # is diagnostically useful. Do not grant whole-chain completeness.
        for a,b in pairs:
            if a not in d or b not in d or d[b][0]<d[a][0]:continue
            j1,j2=d[a][3],d[b][3]
            if a!='input' and (j1 is not None or j2 is not None) and (j1!=j2 or not (j1 and j1[2])):continue
            if a=='input' and (j1 is not None or j2 is not None) and (j1!=(0,0,False) or j2 is None or b=='enqueue' and not j2[2]):continue
            partial_pairs[a,b].append(d[b][0]-d[a][0])
        if any(stage not in stages for stage in STAGES):
            incomplete+=1
            continue
        # HUD/Tool may respond to confirmed gameplay before visual snow
        # publication, so only require both to follow their actual input.
        # Do not impose visual latency on genuine independent branches.
        core=['input','enqueue','worker_begin','worker_end','publish']
        jobs=[row[3] for row in d.values()]
        if any(job is not None for job in jobs):
            # Native producer's exact job/frontier linkage, not merely a pulse
            # ID reused by a different concurrent snow job.
            linked=d['enqueue'][3]
            if linked is None or not linked[2] or d['input'][3]!=(0,0,False) or any(d[x][3]!=linked for x in core[1:]) or any(d[x][3] not in (linked,(0,0,False)) for x in ('hud','tool_visible')):
                mismatched_job+=1
                continue
        if any(d[a][0]>d[b][0] for a,b in zip(core,core[1:])) or any(d['input'][0]>d[x][0] for x in ('hud','tool_visible')):
            nonmonotonic+=1
            continue
        complete.append((pid,d))
    # Optional same-probe-frame ID join. A timestamp offset is never inferred.
    # Only caller-asserted single-run shared IDs allow this; stage rows are
    # deduplicated and absent native rows are reported, not interpolated.
    frame_witnesses=[]
    if frame_rows is not None:
        for pid,d in complete:
            if frame_pid is not None and pid!=frame_pid:continue
            stages={}
            for stage,(ts,frame,tid,job) in d.items():
                row=frame_rows.get(frame)
                stages[stage]={'frame_id':frame,'tid':tid,'trace_us':ts,'job_frontier':job,
                               'native_app_gap_ms':row[0] if row is not None else None,
                               'native_phase':row[1] if row is not None else None}
            frame_witnesses.append(stages)
    return {'status':'observed_proposed_markers' if rows else 'unavailable_no_explicit_pulse_markers',
            'complete_unambiguous_pulses':len(complete),'incomplete':incomplete,'duplicate_or_multijob':duplicate,'nonmonotonic':nonmonotonic,'mismatched_job_or_frontier':mismatched_job,'malformed':bad,
            'durations':{f'{a}_to_{b}':distribution([d[b][0]-d[a][0] for _,d in complete]) for a,b in pairs},
            'observed_unique_stage_pairs_even_if_chain_incomplete':{f'{a}_to_{b}':distribution(partial_pairs[a,b]) for a,b in pairs},
            'frame_witnesses':frame_witnesses, 'frame_id_alignment': 'explicit_verified_native_frame_markers' if frame_rows is not None else 'unavailable_no_explicit_frame_alignment',
            'scope':'explicit same-process shared IDs only; CPU markers, no actual presentation or GPU timestamps'}


def shared_native_frame_rows(path, spans):
    """Verify same-probe frame clocks by exact marker fields, not just numbers.

    Capture may omit initial/windowless/terminated rows; missing markers/rows
    are excluded, mismatches and process/duplicate ambiguity refuse alignment.
    """
    rows={}
    with path.open(newline="",encoding="utf-8-sig") as f:
        for row in csv.DictReader(f):
            frame,elapsed,delta=int(row['frame']),int(row['elapsed_ns']),int(row['app_gap_ns'])
            if frame<=0 or elapsed<=0 or delta<=0 or delta>elapsed or frame in rows:
                raise ValueError('invalid or duplicate native frame ID/time')
            rows[frame]=(elapsed,delta,row['phase'])
    marks={};pids=set();malformed=0
    for s in spans:
        m=FRAME_RE.fullmatch(s.name)
        if m:
            frame,elapsed,delta,phase=int(m[1]),int(m[2]),int(m[3]),m[4]
        elif s.name=='forest_perf_frame':
            frame,elapsed,delta,phase=(s.args.get(k) for k in ('frame_id','elapsed_ns','app_gap_ns','phase'))
        else:
            if s.name.startswith('forest_perf_frame:'):malformed+=1
            continue
        if not (all(isinstance(x,int) and not isinstance(x,bool) and x>0 for x in (frame,elapsed,delta)) and delta<=elapsed and phase in ('menu','loading','play','fatal')):
            malformed+=1
            continue
        if frame in marks:raise ValueError('duplicate actual frame marker')
        marks[frame]=(elapsed,delta,phase);pids.add(s.pid)
    if malformed or len(pids)!=1 or not marks:
        raise ValueError('shared frame alignment requires one actual marker process and complete valid frame marker fields')
    common=set(rows)&set(marks)
    if not common or any(rows[i]!=marks[i] for i in common):
        raise ValueError('actual frame marker/CSV clock mismatch or no matching frames')
    return ({i:(rows[i][1]/1_000_000,rows[i][2]) for i in common},
            {'exact_anchor_rows':len(common),'marker_only_rows':len(marks)-len(common),'csv_only_rows':len(rows)-len(common),'pid':next(iter(pids))})


def main(argv=None):
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--trace',type=Path,required=True);p.add_argument('--output',type=Path,required=True)
    p.add_argument('--commit',required=True);p.add_argument('--exe',type=Path,required=True);p.add_argument('--asset-manifest',type=Path,required=True)
    p.add_argument('--scenario',required=True);p.add_argument('--profile',required=True)
    p.add_argument('--start-us',type=float);p.add_argument('--end-us',type=float)
    p.add_argument('--frame-name',help='full-match regex for actual trace frame span');p.add_argument('--pid');p.add_argument('--tid')
    p.add_argument('--slowest-frame-count',type=int,default=5)
    p.add_argument('--frames',type=Path);p.add_argument('--native-log',type=Path)
    p.add_argument('--shared-frame-ids',action='store_true',help='only when producer explicitly shares the exact native CSV probe frame counter in the same run')
    p.add_argument('--max-mib',type=int,default=128,help='refuse large unbounded JSON parsing by default')
    a=p.parse_args(argv)
    try:
        if a.shared_frame_ids and a.frames is None:
            raise ValueError('--shared-frame-ids requires --frames')
        if a.max_mib<=0 or not 0<=a.slowest_frame_count<=10:
            raise ValueError('invalid bounded parsing/slow windows cap')
        if a.trace.stat().st_size> a.max_mib*1024*1024:
            raise ValueError('trace exceeds parsing cap; capture a shorter trace')
        with a.trace.open(encoding='utf-8-sig') as f:
            data=json.load(f,parse_constant=lambda x: (_ for _ in ()).throw(ValueError('nonfinite JSON value')))
        spans,names,counts=parse_trace(data)
        if not spans:
            raise ValueError('no complete synchronous spans')
        start=a.start_us if a.start_us is not None else min(s.start for s in spans)
        end=a.end_us if a.end_us is not None else max(s.end for s in spans)
        aligned_rows,anchor_report=shared_native_frame_rows(a.frames,spans) if a.shared_frame_ids else (None,None)
        result={'metadata':{'commit':a.commit,'profile':a.profile,'scenario':a.scenario,'trace_sha256':digest(a.trace),
                            'exe_sha256':digest(a.exe),'asset_manifest_sha256':digest(a.asset_manifest)},
                'scope':'Chrome CPU instrumented wall-time (inclusive vs uniquely attributed exclusive); no GPU timestamps or displayed FPS',
                'counts':counts,'integrity':'partial_spans_counted_no_recovery' if any(counts.get(k,0) for k in ('malformed','unmatched_begin','unmatched_end','mismatched_end')) else 'complete_synchronous_pairs',
                'window':analyze_window(spans,names,start,end),'pulses':pulse_chain([s for s in spans if start<=s.start<end],aligned_rows,anchor_report['pid'] if anchor_report else None),
                'gpu_timestamps':'unavailable_from_this_cpu_trace'}
        if anchor_report is not None: result['frame_marker_alignment']=anchor_report
        if a.frame_name:
            if a.pid is None or a.tid is None: raise ValueError('--frame-name requires --pid and --tid')
            result['trace_frame_windows']=frame_windows(spans,names,a.frame_name,a.pid,a.tid,start,end,a.slowest_frame_count)
        if a.frames:
            result['native_frames_separate_clock']=native_frames(a.frames)
        if a.native_log:
            result['native_snow_separate_clock']=native_snow(a.native_log)
            result['snow_async_separate_clock']=snow_async(a.native_log)
        result['clock_alignment']='no timestamp offset inferred between CSV install-time/ns, trace origin/us and snow ticks; exact native frame marker fields required for explicit shared ID join'
        payload=json.dumps(result,indent=2,allow_nan=False)+'\n'
        with a.output.open('x',encoding='utf-8') as f:
            f.write(payload)
        print(result['integrity'], counts, 'threads', len(result['window']['threads']))
        return 2 if result['integrity']!='complete_synchronous_pairs' else 0
    except (OSError,ValueError,TypeError,OverflowError) as e:
        p.exit(2,f'trace analysis refused: {e}\n')


if __name__=='__main__':
    raise SystemExit(main())
