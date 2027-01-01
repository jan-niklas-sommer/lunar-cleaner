#!/usr/bin/env python3
"""Bounded offline all-post-Play tails and exact anchored CPU span overlaps."""
import argparse
import csv
import json
from pathlib import Path

from analyze import digest, frame_stats
from trace_analyze import FRAME_RE, parse_trace, shared_native_frame_rows


FROST_SUBPHASE_PREFIXES = ('forest_frost_scene_', 'forest_building_frost_',
                           'forest_vegetation_cap_', 'forest_vegetation_icicle_',
                           'forest_decor_')


def report(trace: Path, frames: Path, limit=6, include_frost_subphases=False):
    if not 1 <= limit <= 20 or trace.stat().st_size > 128 * 1024**2 or frames.stat().st_size > 8 * 1024**2:
        raise ValueError('bounded trace/CSV or slow frame count exceeded')
    with trace.open(encoding='utf-8-sig') as f:
        spans,names,counts = parse_trace(json.load(f,parse_constant=lambda x: (_ for _ in ()).throw(ValueError('nonfinite JSON'))))
    if any(counts.get(k,0) for k in ('malformed','unmatched_end','mismatched_end','tainted_lane_pair_events')):
        raise ValueError('trace has malformed or mismatched synchronous spans')
    _,witness = shared_native_frame_rows(frames,spans)
    if witness['marker_only_rows'] or witness['csv_only_rows']:
        raise ValueError('need all exact CSV/trace anchors for post-Play intervals')
    anchors={}
    for span in spans:
        m=FRAME_RE.fullmatch(span.name)
        if m:
            anchors[int(m[1])]=span.start
        elif span.name=='forest_perf_frame':
            anchors[span.args['frame_id']]=span.start
    with frames.open(newline='',encoding='utf-8-sig') as f:
        rows=list(csv.DictReader(f))
    first=next((i for i,row in enumerate(rows) if row['phase']=='play'),None)
    if first is None or first==len(rows)-1:
        raise ValueError('need actual post-first-Play intervals')
    dims=tuple(rows[first][x] for x in ('width','height','present_mode'))
    if rows[first]['focused']!='true':
        raise ValueError('first Play is unfocused')
    post=[]; steady=[]; transitions=[]
    for i in range(first+1,len(rows)):
        prev,row=rows[i-1:i+1]; a,b=int(prev['frame']),int(row['frame'])
        if b!=a+1 or anchors[b]<=anchors[a] or int(row['elapsed_ns'])-int(prev['elapsed_ns'])!=int(row['app_gap_ns']):
            raise ValueError('post-first-Play frame gap or clock discontinuity')
        if row['focused']!='true' or tuple(row[x] for x in ('width','height','present_mode'))!=dims:
            raise ValueError('post-first-Play actual focus/dimensions/present mode changed')
        item=(b,int(row['app_gap_ns'])/1e6,row['phase']); post.append(item)
        if prev['phase']=='play' and row['phase']=='play': steady.append(item)
        if prev['phase']!=row['phase']: transitions.append(item)
    interesting=('schedule: name=Update','schedule: name=PostUpdate','schedule: name=PreUpdate','schedule: name=Render','schedule: name=Last')
    slow=[]
    for frame,gap,phase in sorted(post,key=lambda x:(-x[1],x[0]))[:limit]:
        start,end=anchors[frame-1],anchors[frame]
        pieces=[]
        for s in spans:
            frost_subphase = include_frost_subphases and s.name.startswith(FROST_SUBPHASE_PREFIXES)
            if s.pid!=witness['pid'] or not (s.name.startswith('game_') or s.name in interesting or frost_subphase): continue
            overlap=max(0,min(s.end,end)-max(s.start,start))
            if overlap<100: continue
            pieces.append({'name':s.name.rstrip(': '),'pid':s.pid,'tid':s.tid,'thread':names.get((s.pid,s.tid)),
                           'overlap_ms':overlap/1000,'start_from_anchor_ms':(s.start-start)/1000,'end_from_anchor_ms':(s.end-start)/1000})
        slow.append({'frame':frame,'phase':phase,'app_gap_ms':gap,'anchor_gap_ms':(end-start)/1000,
                     'inclusive_span_overlaps':sorted(pieces,key=lambda p:-p['overlap_ms'])})
    road_witness={name:sum(s.pid==witness['pid'] and s.name.rstrip(': ')==name and s.end>s.start for s in spans)
                  for name in ('game_road_mesh_cpu','game_road_mesh_worker')}
    return {'road_mode_complete_spans':road_witness,
            'scope':'CPU instrumented inclusive wall-time spans clipped to exact same-run Last marker windows; do not sum nested or parallel spans, not GPU or displayed FPS',
            'trace_sha256':digest(trace),'frames_sha256':digest(frames),'anchors':witness,'counts':counts,
            'window':{'first_play_frame':int(rows[first]['frame']),'last_frame':post[-1][0], 'dimensions_present_mode':dims,'transitions':transitions},
            'all_post_first_play_including_late_loading':frame_stats([x[1] for x in post]),
            'contiguous_play_no_warmup':frame_stats([x[1] for x in steady]),'slowest':slow}


def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('--trace',type=Path,required=True); p.add_argument('--frames',type=Path,required=True); p.add_argument('--limit',type=int,default=6)
    p.add_argument('--include-frost-subphases', action='store_true',
                   help='include exact forest frost/decor subphase overlaps (opt-in trace build required)')
    a=p.parse_args(); print(json.dumps(report(a.trace,a.frames,a.limit,a.include_frost_subphases),indent=2))


if __name__=='__main__': main()
