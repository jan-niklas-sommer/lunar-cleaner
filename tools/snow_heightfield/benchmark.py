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

def matched_visual(directory:Path)->dict:
    # Native exact same camera, swatches and lights. Do not equate any optical
    # comparison to canonical authority or product-art acceptance.
    try:
        import numpy as np
        from PIL import Image,ImageFilter
    except ImportError as e:
        raise ValueError(f'Visual analyzer requires an existing Python environment containing numpy and Pillow; run the same command with that interpreter (performance manifest mode needs neither). Missing: {e.name}') from e
    from collections import Counter
    def erode(mask,r):
        return np.asarray(Image.fromarray((mask*255).astype('uint8')).filter(ImageFilter.MinFilter(2*r+1)))>0
    def load(pose,name):
        file=directory/f'matched-{pose}-{name}.png';need(file.is_file(),f'missing native capture {file.name}')
        return np.asarray(Image.open(file).convert('RGB')).astype('int16'),sha(file)
    results=[]
    pose_ids=sorted({int(m[1]) for p in directory.glob('matched-*-earth-shadow.png') if (m:=re.fullmatch(r'matched-(\d+)-earth-shadow\.png',p.name))})
    need(pose_ids in [list(range(2)),list(range(7))],'need complete two-pose or seven-pose grazing suite')
    for pose in pose_ids:
        names=['earth-shadow','zero-shadow','mixed-shadow','mixed-no-shadow','frozen-shadow','earth-no-shadow','earth-shadow-repeat']
        loaded={n:load(pose,n) for n in names};images={n:loaded[n][0] for n in names}
        e,z,m,mn,f,en,repeat=[images[n] for n in names]
        need(len({v.shape for v in images.values()})==1,'unmatched native image dimensions')
        # All empty background pixels have the exact native clear color.
        # Determine it from the reference border, not the candidate geometry.
        border=np.concatenate((e[0], e[-1],e[:,0],e[:,-1]),axis=0)
        bg,count=Counter(map(tuple,border.tolist())).most_common(1)[0]
        need(count>=len(border)*.1,'no reliable finite-fixture clear color')
        def sky(a):return np.max(np.abs(a-np.array(bg)),axis=2)<=2
        def green(a):return (a[:,:,1]>a[:,:,0]+12)&(a[:,:,1]>a[:,:,2]+12)
        def diff(a,b):return np.max(np.abs(a-b),axis=2)
        support=erode(~sky(e),4);need(support.sum()>10000,'insufficient actual interior Earth support')
        baseline=diff(e,repeat); zero=diff(e,z); zero_bad=(zero>np.maximum(3,baseline+2))&support
        # Any candidate background inside eroded Earth is a true through-slit,
        # not a finite outer edge. No assumption about cleared mask silhouette.
        slits=sky(m)&support; frozen_slits=sky(f)&support
        # Deep green core identified independently in both shadow conditions;
        # erode 12 screen pixels to remove possible real nearby-shell shadows.
        # Compare *incremental* shadow difference against Earth self-shadow.
        core=erode(green(m)&green(mn)&green(e)&green(en)&support,12)
        need(core.sum()>1000,'no representative exposed core in matched capture')
        extra=(mn.astype('float32')-m).mean(axis=2)-(en.astype('float32')-e).mean(axis=2)
        extra_dark=(extra>8)&core
        # Also report positive/frozen coverage visibly remaining. This catches
        # a non-drawing shader falsely appearing to have perfect zero behavior.
        frozen_white=(np.max(f,axis=2)-np.min(f,axis=2)<25)&(f.mean(axis=2)>100)&support
        mixed_white=(np.max(m,axis=2)-np.min(m,axis=2)<25)&(m.mean(axis=2)>100)&support
        need(frozen_white.sum()>1000 and mixed_white.sum()>300,'no meaningful visible positive shell')
        walls={}
        wall_names=['mixed-wall-shadow','mixed-wall-no-shadow','zero-wall-shadow','frozen-wall-shadow']
        present=[(directory/f'matched-{pose}-{n}.png').is_file() for n in wall_names]
        if any(present):
            need(all(present),'incomplete real wall comparison captures')
            wall_data={n:load(pose,n) for n in wall_names};need(all(v[0].shape==e.shape for v in wall_data.values()),'unmatched wall image dimensions')
            w,wn,wz,wf=[wall_data[n][0] for n in wall_names]
            wall_extra=(wn.astype('float32')-w).mean(axis=2)-(mn.astype('float32')-m).mean(axis=2)
            # Exact same top and canonical bytes; no-shadow difference is a
            # direct optical wall witness rather than merely changed shadows.
            visible_change=(diff(wn,mn)>np.maximum(3,baseline+2))&support
            zero_extra=(diff(wz,z)>np.maximum(3,baseline+2))&support
            frozen_extra=(diff(wf,f)>np.maximum(3,baseline+2))&support
            walls={'visible_wall_changed_pixels_no_shadow':int(visible_change.sum()),'zero_wall_excess_difference_pixels':int(zero_extra.sum()),'frozen_wall_excess_difference_pixels':int(frozen_extra.sum()),'wall_mixed_interior_sky_slits':int((sky(w)&support).sum()),'deep_core_added_shadow_pixels':int(((wall_extra>8)&core).sum()),'wall_capture_sha256':{n:wall_data[n][1] for n in wall_names}}
        elif pose>0 and results[0].get('wall_diagnostic'):
            raise ValueError('wall captures missing second matched pose')
        repeat_path=directory/f'matched-{pose}-mixed-wall-no-shadow-repeat.png'
        if repeat_path.is_file():
            need(bool(walls),'unexpected wall repeat without comparison')
            wr,wr_sha=load(pose,'mixed-wall-no-shadow-repeat');need(wr.shape==e.shape,'unmatched wall repeat dimensions')
            wall_repeat_diff=diff(wr,wn);walls['wall_repeat_excess_difference_pixels']=int(((wall_repeat_diff>np.maximum(3,baseline+2))&support).sum());walls['wall_repeat_max_difference']=int(wall_repeat_diff[support].max());walls['wall_capture_sha256']['mixed-wall-no-shadow-repeat']=wr_sha
        elif len(pose_ids)==7:
            raise ValueError('missing actual fixed-pose wall repeat in grazing suite')
        results.append({'pose':pose,'support_pixels':int(support.sum()),'reference_repeat_diff_gt3':int(((baseline>3)&support).sum()),'all_zero_excess_difference_pixels':int(zero_bad.sum()),'all_zero_max_difference':int(zero[support].max()),'mixed_interior_sky_slits':int(slits.sum()),'frozen_interior_sky_slits':int(frozen_slits.sum()),'deep_green_core_pixels':int(core.sum()),'deep_core_extra_dark_pixels':int(extra_dark.sum()),'deep_core_extra_dark_p99':float(np.percentile(extra[core],99)),'frozen_white_pixels':int(frozen_white.sum()),'mixed_white_pixels':int(mixed_white.sum()),'capture_sha256':{n:loaded[n][1] for n in names},'wall_diagnostic':walls})
    need(all(bool(r['wall_diagnostic'])==bool(results[0]['wall_diagnostic']) for r in results),'mismatched wall pose evidence')
    return {'matched_diagnostic':results,'release_acceptance':False,'note':'Uniform zero controls are synthetic shader inputs; mixed footprint is actual canonical fixture. All-zero excess difference and true interior sky slits should be near zero. Mixed extra shadow is diagnostic, not geometrically conclusive: remaining adjacent shell can cast real shadows. Inspect masks and edge silhouette before approval.'}

def main()->int:
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('manifests',nargs='*',type=Path);ap.add_argument('--visual',type=Path);args=ap.parse_args()
    try:
        if args.visual:
            need(not args.manifests,'visual mode is independent of performance manifests');print(json.dumps(matched_visual(args.visual),indent=2));return 0
        need(args.manifests,'supply actual measurement manifests or --visual')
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
