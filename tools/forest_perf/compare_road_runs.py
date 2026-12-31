#!/usr/bin/env python3
"""Compare only two independently artifact-pinned bounded road diagnostic captures."""
import argparse
import json
from pathlib import Path

from capture_native import COMMIT, SHA, require
from trace_play_stalls import report


MATCH_FIELDS = frozenset(('mode','commit','exe','exe_sha256','asset_manifest_sha256','asset_source',
    'verified_asset_paths','scenario','settings','profile','telemetry','scripted_cold_home','overflow_probe',
    'bounded_seconds','profile_filter','rust_log_filter','max_mib','scope','road_async'))


def matched_capture_metadata(a,b):
    for value, requested in ((a,0),(b,1)):
        require(isinstance(value,dict) and MATCH_FIELDS.issubset(value), 'missing current explicit capture metadata')
        require(type(value['road_async']) is int and value['road_async']==requested, 'expected explicit road async=0 then async=1')
        require(value['mode']=='diagnostic' and value['scripted_cold_home'] is True and value['overflow_probe'] is False
                and type(value['bounded_seconds']) is int and 8<=value['bounded_seconds']<=12,
                'need bounded scripted diagnostic without unrelated overflow flag')
        require(COMMIT.fullmatch(value['commit']) and COMMIT.fullmatch(value['asset_source'])
                and SHA.fullmatch(value['exe_sha256']) and SHA.fullmatch(value['asset_manifest_sha256']), 'invalid artifact pin metadata')
    da={k:v for k,v in a.items() if k!='road_async'}
    db={k:v for k,v in b.items() if k!='road_async'}
    require(da==db,'non-road capture settings differ: '+', '.join(k for k in sorted(da.keys()|db.keys()) if da.get(k)!=db.get(k) or (k in da)!=(k in db)))
    return da


def read_json(path):
    require(path.stat().st_size<=32*1024**2,'oversized capture report')
    return json.loads(path.read_text(encoding='utf-8-sig'))


def read_run(run, meta, mode):
    result=read_json(run/'capture-result.json'); trace_report=read_json(run/'trace-analysis.json')
    witness=read_json(run/'trace-witness.json'); native=read_json(run/'metrics.json')
    require(result.get('road_async')==mode and result.get('game_exit')==0 and result.get('native_metrics_exit')==0
            and result.get('exit_witness')=='bounded_diagnostic_cutoff_not_acceptance'
            and result.get('bounded_cutoff',{}).get('reason')=='play_budget', 'need real clean bounded Play-budget diagnostic')
    for key in ('commit','profile','scenario','exe_sha256','asset_manifest_sha256'):
        require(trace_report['metadata'].get(key)==meta[key] and native['metadata'].get(key)==meta[key],f'capture report pin differs: {key}')
    require(native['metadata'].get('settings')==meta['settings'],'capture report settings differ')
    observed=report(run/'chrome-cpu.json',run/'frames.csv')
    require(trace_report['metadata'].get('trace_sha256')==observed['trace_sha256'] and
            observed['anchors']==witness.get('anchors') and observed['anchors']==trace_report.get('frame_marker_alignment') and
            observed['anchors']['exact_anchor_rows']==result.get('raw_rows'),'actual trace/hash/anchor mismatch')
    names=observed['road_mode_complete_spans']
    expected='game_road_mesh_worker' if mode else 'game_road_mesh_cpu'
    unexpected='game_road_mesh_cpu' if mode else 'game_road_mesh_worker'
    require(names[expected]>0 and names[unexpected]==0,'requested road mode not proven by actual complete CPU spans')
    return dict(observed=observed,cutoff=result['bounded_cutoff'])


def compare(sync_dir,async_dir):
    sync_dir=sync_dir.resolve(strict=True);async_dir=async_dir.resolve(strict=True)
    require(sync_dir!=async_dir,'need two independently captured runs')
    a=read_json(sync_dir/'capture.json');b=read_json(async_dir/'capture.json')
    metadata=matched_capture_metadata(a,b)
    sync=read_run(sync_dir,a,0); asynchronous=read_run(async_dir,b,1)
    x,y=sync['observed'],asynchronous['observed']
    require(x['window']['dimensions_present_mode']==y['window']['dimensions_present_mode'],'actual window/present mode differs')
    return {'scope':'matched artifact-pinned road-mode requested settings and observed road execution spans; bounded diagnostic only, no GPU/display FPS or full release acceptance',
            'matched_capture':metadata,'sync':sync,'async':asynchronous}


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--sync',type=Path,required=True);p.add_argument('--async',dest='asynchronous',type=Path,required=True)
    a=p.parse_args();print(json.dumps(compare(a.sync,a.asynchronous),indent=2,allow_nan=False))


if __name__=='__main__':
    try: main()
    except (OSError,ValueError,TypeError,KeyError) as e: raise SystemExit(f'Road comparison refused: {e}')
