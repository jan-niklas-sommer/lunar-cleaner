#!/usr/bin/env python3
"""Compare genuine isolated native runs; no runner, game edits, or fake PASS.

Usage: benchmark.py run.json [run2.json ...]
Manifest (paths relative to manifest):
  {"renderer":"old|heightfield", "mode":"control|sustained|configured",
   "revision":"<commit>", "binary":"<exe>", "binary_sha256":"<sha256>",
   "stage_sha256":"<sha256>", "fixture_sha256":"<sha256>",
   "scene":"medium-v2-hd-solo", "resolution":[1280,800], "present_mode":"...",
   "backend":"...", "native_log":"native.log", "app_tsv":"heat-timing.tsv",
   "present_csv":"present.csv", "process_id":1234,
   "window_qpc_ms":[<actual marker start>,<actual marker end>]}
Existing gameplay heat-timing.tsv is accepted for diagnostics. A representative
claim requires actual native `SNOW_HEIGHTFIELD_BENCH_WINDOW` with matching mode,
start/end QPC and zero survey_queries_in_window; without it the result is
explicitly diagnostic only, never benchmark acceptance. A standalone fixture
capture is visual evidence only and cannot supply actual gameplay receipts.
PresentMon CSV: use --process_id <PID> --qpc_time_ms --v2_metrics --timed 30;
keep dropped presents, GPU and display tracking enabled. Actual displayed
intervals, CPU submit and GPU time are distinct distributions. No subtraction
of trace overhead or query costs from frame p95/p99.
"""
from __future__ import annotations
import argparse, csv, hashlib, json, math, re, statistics
from pathlib import Path

def need(ok: bool, why: str) -> None:
    if not ok:
        raise ValueError(why)

def sha(path: Path) -> str:
    h=hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):
            h.update(chunk)
    return h.hexdigest()

def sha_text(s: object) -> bool:
    return isinstance(s,str) and re.fullmatch(r'[0-9a-f]{64}',s) is not None

def number(s: str|None) -> float|None:
    if s is None or s.strip().upper() in ('','NA','N/A','NAN'):
        return None
    n=float(s)
    need(math.isfinite(n) and n>=0, f'invalid measured nonnegative time {s}')
    return n

def perc(xs: list[float], p: float) -> float:
    a=sorted(xs); return a[max(0,math.ceil(p*len(a))-1)]

def distribution(xs: list[float]) -> dict|None:
    if not xs: return None
    return {'samples':len(xs),'median_ms':statistics.median(xs),'p95_ms':perc(xs,.95),
            'p99_ms':perc(xs,.99),'max_ms':max(xs),'gt_16_67':sum(x>1000/60 for x in xs),
            'gt_33_33':sum(x>1000/30 for x in xs),'gt_50':sum(x>50 for x in xs)}

def app_rows(path: Path) -> dict:
    with path.open(newline='',encoding='utf-8-sig') as f: rows=list(csv.DictReader(f,delimiter='\t'))
    need(bool(rows),'no actual app rows')
    # Native heat proof measures raw held Burst only. Drain remains available
    # in the source artifact but not part of active input pacing.
    a=[r for r in rows if r.get('phase','Burst')=='Burst']
    need(len(a)>=2,'no actual active window')
    t0=int(a[0]['elapsed_ns']);last_t=t0;last_frame=int(a[0].get('native_frame',a[0].get('frame','0')))
    gaps=[]; receipt_count=0; held=0; pending=0; sources=[]; areas=[]
    for i,r in enumerate(a):
        frame=int(r.get('native_frame',r.get('frame','0')));t=int(r['elapsed_ns']);dt=int(r['app_gap_ns'])
        if i:
            need(frame==last_frame+1 and t>last_t and dt==t-last_t,'app window noncontiguous or inconsistent clock')
            gaps.append(dt/1e6)
        last_t=t;last_frame=frame
        receipt_count+=int(r.get('input_consumed','0'))
        held+=r.get('input_held','false')=='true';pending+=r.get('pending','false')=='true'
        if 'source' in r:sources.append(int(r['source']))
        if 'area_m2' in r:areas.append(float(r['area_m2']))
        need(r.get('screenshot','false')!='true','screenshot work inside measured frame window')
    need(all(math.isfinite(a) and a>=0 for a in areas),'invalid canonical area')
    need(all(x<=y for x,y in zip(sources,sources[1:])) and all(x<=y for x,y in zip(areas,areas[1:])),'nonmonotone native source/area')
    return {'duration_s':(last_t-t0)/1e9,'frames':len(a),'app_interval':distribution(gaps),'actual_positive_receipt_rows':receipt_count,
            'held_frames':held,'pending_frames':pending,'source_start':sources[0] if sources else None,'source_end':sources[-1] if sources else None,
            'area_delta_m2':areas[-1]-areas[0] if areas else None,'source_file_sha256':sha(path)}

def present_rows(path: Path,pid:int,begin:float,end:float)->dict:
    with path.open(newline='',encoding='utf-8-sig') as f: rows=list(csv.DictReader(f))
    need(end>begin and bool(rows),'invalid actual PresentMon window')
    selected=[]; chains=set(); modes=set()
    for r in rows:
        if int(r.get('ProcessID','-1'))!=pid:continue
        t=number(r.get('CPUStartQPCTime'))
        need(t is not None,'PresentMon requires --qpc_time_ms for exact actual window alignment')
        if begin<=t<=end:
            selected.append(r);chains.add(r.get('SwapChainAddress'));modes.add(r.get('PresentMode'))
    need(len(selected)>=2 and len(chains)==1 and None not in chains and len(modes)==1,'ambiguous or undersampled actual swapchain/present mode')
    times=[float(r['CPUStartQPCTime']) for r in selected];need(all(x<y for x,y in zip(times,times[1:])),'nonmonotone actual present CPU timestamp')
    displayed=[];gpubusy=[];gputime=[];cpu=[];wait=[];latency=[];dropped=0
    for r in selected:
        need('DisplayedTime' in r and 'MsGPUBusy' in r,'actual display+GPU tracking required in v2 PresentMon')
        display=number(r['DisplayedTime']);dropped+=display is None
        if display is not None:displayed.append(display)
        for col,out in [('MsGPUBusy',gpubusy),('MsGPUTime',gputime),('MsCPUBusy',cpu),('MsCPUWait',wait),('DisplayLatency',latency)]:
            v=number(r.get(col));
            if v is not None:out.append(v)
    need(displayed and gpubusy and cpu,'no actual display/GPU/CPU measurements')
    need(times[-1]-times[0]>=max(0.,end-begin-250.),'PresentMon does not cover measured native interval')
    return {'actual_presents':len(selected),'dropped_or_undisplayed':dropped,'displayed_interval':distribution(displayed),
            'cpu_start_interval':distribution([b-a for a,b in zip(times,times[1:])]),'gpu_busy':distribution(gpubusy),'gpu_time':distribution(gputime),
            'cpu_busy':distribution(cpu),'cpu_wait':distribution(wait),'display_latency':distribution(latency),'actual_present_mode':next(iter(modes)),
            'source_file_sha256':sha(path)}

def native_evidence(path:Path,mode:str,begin:float,end:float)->dict:
    text=path.read_text(encoding='utf-8',errors='strict')
    result=re.findall(r'^ALL_TOOL_PROOF RESULT .+$',text,re.M)
    need(len(result)==1,'expected exactly one actual gameplay proof summary; fixture is not gameplay authority')
    line=result[0];need(' pass=true ' in line and ' blank_frames=0 ' in line,'native gameplay proof unsuccessful')
    def int_field(k):
        m=re.search(r'\b'+k+r'=(\d+)\b',line);need(m is not None,f'missing real native {k}');return int(m[1])
    receipts=int_field('accepted_receipts'); completions=int_field('ground_completions')
    if mode=='control':need(receipts==0 and completions==0,'control changed real gameplay')
    elif mode=='configured':need(receipts>=2 and completions>=2,'configured no real repeat impact/receipt')
    else:need(receipts>=2,'sustained no actual positive receipt')
    stamps=re.findall(r'^SNOW_HEIGHTFIELD_BENCH_WINDOW mode=(\w+) qpc_start_ms=([\d.]+) qpc_end_ms=([\d.]+) survey_queries_in_window=(\d+) warmup_ready=(true|false)$',text,re.M)
    clean=len(stamps)==1 and stamps[0][0]==mode and abs(float(stamps[0][1])-begin)<=.01 and abs(float(stamps[0][2])-end)<=.01 and stamps[0][3]=='0' and stamps[0][4]=='true'
    return {'gameplay_receipts':receipts,'configured_positive_completions':completions,'representative_window_certified':clean,'source_file_sha256':sha(path)}

def one(manifest:Path)->dict:
    m=json.loads(manifest.read_text(encoding='utf-8'));dir=manifest.parent
    def file(key):
        p=(dir/m[key]).resolve();need(p.is_file(),f'missing actual evidence file: {key}');return p
    for k in ('binary_sha256','stage_sha256','fixture_sha256'):need(sha_text(m.get(k)),f'invalid {k}')
    need(sha(file('binary'))==m['binary_sha256'],'native binary hash mismatch')
    need(re.fullmatch(r'[0-9a-f]{7,40}',m['revision']) is not None,'no pinned revision')
    need(m['renderer'] in ('old','heightfield') and m['mode'] in ('control','sustained','configured'),'invalid mode/renderer')
    need(m['scene']=='medium-v2-hd-solo' and len(m['resolution'])==2 and all(isinstance(v,int) and v>0 for v in m['resolution']),'unmatched actual fixture config')
    begin,end=map(float,m['window_qpc_ms']);need(math.isfinite(begin) and math.isfinite(end) and end-begin>=8000.,'window shorter than bounded representative measurement')
    a=app_rows(file('app_tsv'));need(abs(a['duration_s']*1000-(end-begin))<300.,'app/present window duration mismatch')
    n=native_evidence(file('native_log'),m['mode'],begin,end)
    if m['mode']=='control':need(a['actual_positive_receipt_rows']==0 and a['area_delta_m2']==0 and a['held_frames']==0,'control input/authority was not neutral')
    else:need(a['actual_positive_receipt_rows']>=2 and a['area_delta_m2'] is not None and a['area_delta_m2']>0 and a['held_frames']>0,'missing actual positive held canonical measurements')
    p=present_rows(file('present_csv'),int(m['process_id']),begin,end)
    match={k:m[k] for k in ('fixture_sha256','stage_sha256','scene','resolution','present_mode','backend','mode')}
    return {'manifest':str(manifest),'renderer':m['renderer'],'revision':m['revision'],'binary_sha256':m['binary_sha256'],'match':match,'app':a,'present':p,'native':n,
            'status':'representative_measurement' if n['representative_window_certified'] else 'diagnostic_only_uncertified_survey_window'}

def main()->int:
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('manifests',nargs='+',type=Path);args=ap.parse_args()
    try:
        runs=[one(p) for p in args.manifests]
        # Do not pool all frames or treat one run as an acceptance threshold.
        # Report each run and matching reproducibility groups, require >=3
        # certified runs for each renderer/mode before A/B interpretation.
        groups={}
        for r in runs:
            key=json.dumps([r['match'],r['renderer']],sort_keys=True);groups.setdefault(key,[]).append(r)
        summary=[]
        for group in groups.values():
            summary.append({'renderer':group[0]['renderer'],'match':group[0]['match'],'runs':len(group),
              'repeat_window_certified':len(group)>=3 and all(r['status']=='representative_measurement' for r in group),
              'display_p95_ms_each':[r['present']['displayed_interval']['p95_ms'] for r in group],
              'display_p99_ms_each':[r['present']['displayed_interval']['p99_ms'] for r in group]})
        print(json.dumps({'runs':runs,'groups':summary,'release_acceptance':False,'note':'Measured distributions only; visual/authority/Koop/performance acceptance remains independent.'},indent=2));return 0
    except (OSError,ValueError,TypeError,KeyError) as e:
        print(json.dumps({'status':'invalid_or_missing_real_evidence','error':str(e),'release_acceptance':False},indent=2));return 2
if __name__=='__main__':raise SystemExit(main())
