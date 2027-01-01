#!/usr/bin/env python3
"""Compare genuine isolated native runs; no runner, game edits, or fake PASS.

Usage: benchmark.py run.json [run2.json ...]
Manifest (paths relative to manifest):
  {"renderer":"old|heightfield|lease", "mode":"control|sustained|configured",
   "revision":"<commit>", "binary":"<exe>", "binary_sha256":"<sha256>",
   "stage_sha256":"<sha256>", "fixture_sha256":"<sha256>",
   "scene":"medium-v2-hd-solo", "resolution":[1280,800], "present_mode":"...",
   "backend":"...", "native_log":"native.log", "app_tsv":"heat-timing.tsv",
   "present_csv":"present.csv", "process_id":1234,
   "window_qpc_ms":[<actual marker start>,<actual marker end>]}
`app_tsv`, `present_csv` and `window_qpc_ms` may be absent for native-only
lease diagnostics. No PresentMon file means no measured GPU/display pacing.
`launch_json` is the actual walk-launch record; verify its binary/stage/revision
before interpreting a matching comparison. Existing gameplay heat-timing.tsv
is accepted for diagnostics. A representative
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
    with path.open(newline='',encoding='utf-8-sig') as f:
        reader=csv.DictReader(f,delimiter='\t')
        required=set('native_frame elapsed_ns app_gap_ns phase tool input_held input_consumed pending source area_m2 screenshot focused camera layer visible control'.split())
        need(required<=set(reader.fieldnames or []),'missing real native app/authority/optical columns')
        rows=list(reader)
    need(bool(rows),'no actual app rows')
    # Native heat proof measures raw held Burst only. Drain remains available
    # in the source artifact but not part of active input pacing.
    a=[r for r in rows if r['phase']=='Burst']
    need(len(a)>=2,'no actual active window')
    t0=int(a[0]['elapsed_ns']);last_t=t0;last_frame=int(a[0]['native_frame'])
    gaps=[]; receipt_count=0; held=0; pending=0; sources=[]; areas=[]; receipt_rows=[]; all_drawable=True
    tool=a[0]['tool']; control=a[0]['control'];need(control in ('true','false'),'invalid control mode')
    def flag(r,k):
        need(r[k] in ('true','false'),f'invalid actual {k} flag')
        return r[k]=='true'
    for i,r in enumerate(a):
        frame=int(r['native_frame']);t=int(r['elapsed_ns']);dt=int(r['app_gap_ns'])
        need(frame>0 and t>=0 and dt>=0 and r['tool']==tool and r['control']==control,'invalid/mixed actual app window')
        if i:
            need(frame==last_frame+1 and t>last_t and dt==t-last_t,'app window noncontiguous or inconsistent clock')
            gaps.append(dt/1e6)
        last_t=t;last_frame=frame
        consumed=int(r['input_consumed']);source=int(r['source']);area=float(r['area_m2'])
        need(consumed>=0 and source>=0 and math.isfinite(area) and area>=0,'invalid actual receipt/source/area')
        if i:
            need(source>=sources[-1] and area>=areas[-1],'nonmonotone native source/area')
            need((consumed>0)==(source>sources[-1] and area>areas[-1]),'actual app receipt not aligned to positive native progression')
            need(consumed>0 or (source==sources[-1] and area==areas[-1]),'unwitnessed native progression')
        receipt_count+=consumed
        if consumed:receipt_rows.append((source,area.hex(),consumed))
        held+=flag(r,'input_held');pending+=flag(r,'pending');sources.append(source);areas.append(area)
        need(not flag(r,'screenshot'),'screenshot work inside measured frame window')
        all_drawable &= all([flag(r,k) for k in ('focused','camera','layer','visible')])
    return {'duration_s':(last_t-t0)/1e9,'frames':len(a),'frame_range':[int(a[0]['native_frame']),last_frame],
            'tool':tool,'control':control=='true','all_drawable':all_drawable,'app_interval':distribution(gaps),
            'actual_positive_receipt_rows':receipt_count,'receipt_ticks':len(receipt_rows),'receipt_rows':receipt_rows,
            'held_frames':held,'pending_frames':pending,'source_start':sources[0],'source_end':sources[-1],
            'area_start_hex':areas[0].hex(),'area_end_hex':areas[-1].hex(),'area_delta_m2':areas[-1]-areas[0],
            'source_file_sha256':sha(path)}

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


def lease_work_evidence(line:str|None)->dict|None:
    if line is None:return None
    pattern=(r'HEIGHTFIELD_LEASE_PROOF RESULT pass=(true|false) chunk=ChunkId\((\d+)\) '
             r'source_start=(\d+) source_end=(\d+) frontier_start=(\d+) frontier_end=(\d+) '
             r'cpu_suppressed_delta=(\d+) cpu_started_delta=(\d+) cpu_published_delta=(\d+) '
             r'cpu_discarded_delta=(\d+) outstanding_debt=(true|false) baseline_built_tick=(\d+) '
             r'active_slot_acks=(\d+) actual_receipts=(\d+) blank_frames=(\d+) '
             r'paid_area_delta_m2=([^ ]+) fallback_lane_loss_recovery=(\w+)')
    m=re.fullmatch(pattern,line)
    need(m is not None,'malformed actual lease work proof terminal')
    passed,chunk,source0,source1,frontier0,frontier1,suppressed,started,published,discarded,debt,built,acks,receipts,blank,area,recovery=m.groups()
    v=[int(x) for x in (chunk,source0,source1,frontier0,frontier1,suppressed,started,published,discarded,built,acks,receipts,blank)]
    chunk,source0,source1,frontier0,frontier1,suppressed,started,published,discarded,built,acks,receipts,blank=v
    area=float(area);need(math.isfinite(area) and area>=0,'invalid actual lease paid area')
    certified=(passed=='true' and source1>source0 and frontier1>frontier0 and suppressed>0 and started==0 and published==0
               and debt=='true' and acks==3 and receipts>0 and blank==0 and area>0)
    return {'native_pass':passed=='true','cpu_work_suppression_certified':certified,'chunk':chunk,
            'source_range':[source0,source1],'frontier_range':[frontier0,frontier1],
            'cpu_suppressed_delta':suppressed,'cpu_started_delta':started,'cpu_published_delta':published,
            'cpu_discarded_delta':discarded,'outstanding_debt':debt=='true','baseline_built_tick':built,'active_slot_acks':acks,
            'actual_receipts':receipts,'blank_frames':blank,'paid_area_delta_m2':area,'fallback_lane_loss_recovery':recovery,
            'scope':'native local CPU-work suppression and acknowledged drawable state; paid area is canonical m², not currency; not timed frame, GPU/display or fallback-loss proof'}

def native_evidence(path:Path,mode:str,begin:float|None,end:float|None)->dict:
    text=path.read_text(encoding='utf-8-sig',errors='strict')
    result=re.findall(r'^ALL_TOOL_PROOF RESULT .+$',text,re.M)
    need(len(result)==1,'expected exactly one actual gameplay proof summary; fixture is not gameplay authority')
    line=result[0];need(' pass=true ' in line and ' blank_frames=0 ' in line,'native gameplay proof unsuccessful')
    tool_match=re.search(r'\btool=([^ ]+)',line);need(tool_match is not None,'missing actual native selected tool');tool=tool_match[1]
    def int_field(k):
        m=re.search(r'\b'+k+r'=(\d+)\b',line);need(m is not None,f'missing real native {k}');return int(m[1])
    receipts=int_field('accepted_receipts'); completions=int_field('ground_completions')
    if mode=='control':need(receipts==0 and completions==0,'control changed real gameplay')
    elif mode=='configured':need(receipts>=2 and completions>=2,'configured no real repeat impact/receipt')
    else:need(receipts>=2,'sustained no actual positive receipt')
    # Preserve the exact observed canonical receipt and target sequence. Two
    # visually similar scripted runs may have different aim or cadence; do not
    # label those a matched authority A/B solely from similar final area.
    rows=[]
    for row in re.findall(r'^ALL_TOOL_PROOF receipt .+$',text,re.M):
        m=re.search(r'\bsequence=(\d+) chunk=ChunkId\((\d+)\) foot=ChunkId\((\d+)\) area=([^ ]+) delta_m2=([^ ]+) actual_contact=DVec3\(([^,]+), ([^,]+), ([^)]+)\)$',row)
        need(m is not None,'missing actual native receipt identity/contact')
        seq,chunk,foot=map(int,m.groups()[:3]);area,delta,*point=map(float,m.groups()[3:])
        need(seq>0 and math.isfinite(area) and math.isfinite(delta) and 0<delta<=area and all(math.isfinite(v) for v in point),'invalid native receipt')
        need(not rows or seq>rows[-1][0] and area>float.fromhex(rows[-1][3]),'nonmonotone actual native receipt sequence')
        rows.append((seq,chunk,foot,area.hex(),delta.hex(),*(v.hex() for v in point)))
    need(len(rows)==receipts,'actual native receipt lines do not match proof summary')
    stamps=re.findall(r'^SNOW_HEIGHTFIELD_BENCH_WINDOW mode=(\w+) qpc_start_ms=([\d.]+) qpc_end_ms=([\d.]+) survey_queries_in_window=(\d+) warmup_ready=(true|false)$',text,re.M)
    clean=begin is not None and end is not None and len(stamps)==1 and stamps[0][0]==mode and abs(float(stamps[0][1])-begin)<=.01 and abs(float(stamps[0][2])-end)<=.01 and stamps[0][3]=='0' and stamps[0][4]=='true'
    lease=re.findall(r'^HEIGHTFIELD_LEASE_PROOF RESULT .+$',text,re.M)
    need(len(lease)<=1,'ambiguous native lease proof terminal')
    work=lease_work_evidence(lease[0] if lease else None)
    if work is not None:
        starts=re.findall(r'^ALL_TOOL_PROOF burst_start .*? source=(\d+) area=([^ ]+) remote_required=false$',text,re.M)
        witness=False
        if len(starts)==1 and rows:
            source0=int(starts[0][0]);area0=float(starts[0][1]);area1=float.fromhex(rows[-1][3])
            witness=(math.isfinite(area0) and area0>=0 and work['actual_receipts']==receipts and work['source_range']==[source0,rows[-1][0]]
                     and all(r[1]==work['chunk'] for r in rows) and work['paid_area_delta_m2']==area1-area0)
        work['matched_actual_native_receipts']=witness
        work['cpu_work_suppression_certified'] &= witness
    return {'tool':tool,'gameplay_receipts':receipts,'configured_positive_completions':completions,'receipt_sequence':rows,
            'representative_window_certified':clean,'lease_terminal':lease[0] if lease else None,
            'lease_work':work,
            'source_file_sha256':sha(path)}


def one(manifest:Path)->dict:
    m=json.loads(manifest.read_text(encoding='utf-8'));dir=manifest.parent
    def file(key):
        p=(dir/m[key]).resolve();need(p.is_file(),f'missing actual evidence file: {key}');return p
    for k in ('binary_sha256','stage_sha256','fixture_sha256'):need(sha_text(m.get(k)),f'invalid {k}')
    need(sha(file('binary'))==m['binary_sha256'],'native binary hash mismatch')
    need(re.fullmatch(r'[0-9a-f]{7,40}',m['revision']) is not None,'no pinned revision')
    need(m['renderer'] in ('old','heightfield','lease') and m['mode'] in ('control','sustained','configured'),'invalid mode/renderer')
    need(m['scene']=='medium-v2-hd-solo' and len(m['resolution'])==2 and all(isinstance(v,int) and v>0 for v in m['resolution']),'unmatched actual fixture config')
    launch=None;launch_profile=None
    if m.get('launch_json'):
        launch=json.loads(file('launch_json').read_text(encoding='utf-8-sig'))
        need(str(launch['rev']).startswith(m['revision']) and launch['exe_sha256']==m['binary_sha256'] and launch['stage_sha']==m['stage_sha256'],'actual launch pin mismatch')
        flags=launch['selected_forests'];need(isinstance(flags,dict),'missing actual launch profile')
        pilot=flags.get('FOREST_SNOW_HEIGHTFIELD_PILOT','0');lease=flags.get('FOREST_SNOW_HEIGHTFIELD_LEASE','0')
        need((pilot,lease)=={'old':('0','0'),'heightfield':('1','0'),'lease':('1','1')}[m['renderer']],'actual renderer/lease flags differ from manifest')
        need(flags.get('FOREST_PLANET_SIZE')=='medium' and flags.get('FOREST_SESSION_NETWORK_SCOPE')=='local' and flags.get('FOREST_PLANET_GENERATION_V2')=='1','actual launch not matched Medium V2 local Solo')
        # Allow only the actual renderer toggles and per-run private slot /
        # capture output path to differ. Other proof/trace flags stay part
        # of matching setup and cannot conceal differing instrumentation.
        ignored={'FOREST_SNOW_HEIGHTFIELD_PILOT','FOREST_SNOW_HEIGHTFIELD_LEASE','FOREST_BOOK_PAGED_V2_SOLO_SLOT','FOREST_PERF_FRAMES','TRACE_CHROME'}
        launch_profile={'selected_forests':{k:v for k,v in flags.items() if k not in ignored},'rust_log':launch.get('rust_log'),'assets_source':launch.get('assets_source')}
    begin=end=None
    if m.get('window_qpc_ms') is not None:
        begin,end=map(float,m['window_qpc_ms']);need(math.isfinite(begin) and math.isfinite(end) and end-begin>=8000.,'window shorter than bounded representative measurement')
    a=app_rows(file('app_tsv')) if m.get('app_tsv') else None
    if a is not None and begin is not None and end is not None:
        need(abs(a['duration_s']*1000-(end-begin))<300.,'app/present window duration mismatch')
    n=native_evidence(file('native_log'),m['mode'],begin,end)
    if a is not None:
        if m['mode']=='control':need(a['control'] and a['actual_positive_receipt_rows']==0 and a['area_delta_m2']==0 and a['held_frames']==0,'control input/authority was not neutral')
        else:need(not a['control'] and a['actual_positive_receipt_rows']>=2 and a['area_delta_m2']>0 and a['held_frames']>0,'missing actual positive held canonical measurements')
        need(a['all_drawable'] and a['tool']==n['tool'],'actual app sample has unfocused/nondrawable intervals or tool mismatch')
    p=None
    if m.get('present_csv'):
        need(begin is not None and end is not None,'PresentMon requires declared QPC interval; no guessed time alignment')
        p=present_rows(file('present_csv'),int(m['process_id']),begin,end)
    match={k:m[k] for k in ('revision','binary_sha256','fixture_sha256','stage_sha256','scene','resolution','present_mode','backend','mode')}
    match.update(actual_tool=n['tool'],actual_launch_profile=launch_profile)
    # No representative verdict from a manifest alone or from synthetic
    # geometry screenshots. Need native clean sample and actual in-window
    # receipt witness; tail/drain receipts cannot silently be treated as timed.
    in_window=False
    if a is not None:
        native_by_seq={r[0]:r[3] for r in n['receipt_sequence']}
        in_window=a['actual_positive_receipt_rows']==n['gameplay_receipts'] and all(native_by_seq.get(seq)==area for seq,area,_ in a['receipt_rows'])
    certified=launch is not None and n['representative_window_certified'] and a is not None and in_window
    if m['renderer']=='lease':certified=certified and bool(n['lease_work'] and n['lease_work']['cpu_work_suppression_certified'])
    status=('representative_measurement' if p is not None else 'representative_app_only_no_display_gpu') if certified else 'diagnostic_only_uncertified_survey_window'
    return {'manifest':str(manifest),'renderer':m['renderer'],'revision':m['revision'],'binary_sha256':m['binary_sha256'],'match':match,
            'app':a,'present':p,'native':n,'actual_launch_verified':launch is not None,'all_native_receipts_in_app_window':in_window,'status':status}


def matched_pairs(runs:list[dict])->list[dict]:
    pairs=[]
    for baseline in runs:
        if baseline['renderer']=='lease':continue
        for candidate in runs:
            if candidate['renderer']!='lease' or baseline['match']!=candidate['match']:continue
            # Same binary, stage, fixture, mode and settings are necessary,
            # not sufficient: the actual accepted receipt targets/area must
            # also match exactly. A slightly different route stays diagnostic.
            receipts_equal=baseline['native']['receipt_sequence']==candidate['native']['receipt_sequence']
            app_ok=receipts_equal and all(r['status'] in ('representative_measurement','representative_app_only_no_display_gpu') for r in (baseline,candidate))
            display_ok=app_ok and all(r['status']=='representative_measurement' for r in (baseline,candidate))
            pairs.append({'baseline':baseline['manifest'],'candidate':candidate['manifest'],'same_binary_and_fixture':True,
                          'exact_receipt_trajectory_match':receipts_equal,'paired_app_metrics_eligible':app_ok,
                          'paired_display_gpu_metrics_eligible':display_ok,'lease_native_terminal_present':candidate['native']['lease_terminal'] is not None,
                          'lease_cpu_work_suppression_certified':bool(candidate['native']['lease_work'] and candidate['native']['lease_work']['cpu_work_suppression_certified']),
                          'note':'A compatible manifest/receipt pair is not release acceptance; no pooled FPS or causal claim from diagnostic windows.'})
    return pairs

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
              'repeat_app_window_certified':len(group)>=3 and all(r['status'] in ('representative_measurement','representative_app_only_no_display_gpu') for r in group),
              'display_p95_ms_each':[r['present']['displayed_interval']['p95_ms'] if r['present'] else None for r in group],
              'display_p99_ms_each':[r['present']['displayed_interval']['p99_ms'] if r['present'] else None for r in group],
              'app_p95_ms_each':[r['app']['app_interval']['p95_ms'] if r['app'] else None for r in group],
              'exact_receipt_trajectory_match':all(r['native']['receipt_sequence']==group[0]['native']['receipt_sequence'] for r in group)})
        print(json.dumps({'runs':runs,'groups':summary,'matched_lease_pairs':matched_pairs(runs),'release_acceptance':False,'note':'Measured distributions only; visual/authority/Koop/performance acceptance remains independent.'},indent=2));return 0
    except (OSError,ValueError,TypeError,KeyError) as e:
        print(json.dumps({'status':'invalid_or_missing_real_evidence','error':str(e),'release_acceptance':False},indent=2));return 2
if __name__=='__main__':raise SystemExit(main())
