"""E196 driver for existing, real localhost game review routes. No new protocol,
no arbitrary actions, no cargo and no regular saves. Run --help for options.
"""
from __future__ import annotations
import argparse, csv, hashlib, json, math, os, re, shutil, stat, subprocess, sys, time
from dataclasses import dataclass
from pathlib import Path
from winjob import WindowsJob, WinError, require_windows

HASH=re.compile(r'[0-9a-f]{64}',re.I); COMMIT=re.compile(r'[0-9a-f]{40}',re.I)
MATERIALS=('snow','glacier','crystal'); GIB=1024**3; MAX_JSON=16*1024*1024
CPU_CASES=(
 ('ordinary','net::sync::ordinary_pair_test::e105_ordinary_guest_breath_earns_and_buys_first_tool_over_actual_localhost',42),
 ('depth_repair','net::sync::tests::e103_localhost_volume_repair_delayed_delta_partnerwechsel_and_rejoin',77),
 ('save','net::sync::tests::e228_worker_saves_exact_captured_tick_while_real_localhost_delta_and_heat_advance',77),
 ('pose','net::sync::tests::e228_pose_stream_advances_during_withheld_terrain_ack_and_reconciles_exactly',77))
SAMPLE_FIELDS=('cycle','route','elapsed_s','process_pid','creation_filetime','role_identity','cpu_s','working_set_bytes','private_bytes','io_read_bytes','io_write_bytes','io_other_bytes','tcp_active_connections','tcp_estats_available_connections','tcp_active_bytes_out','tcp_active_bytes_in')
class Failure(RuntimeError): pass

def need(ok,msg):
 if not ok: raise Failure(msg)

def sha(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
 return h.hexdigest()

def plain(path,*,is_file=None):
 p=Path(path); need(p.is_absolute(),'Absolute local path required')
 if os.name=='nt':need(re.match(r'^[A-Za-z]:[\\/]',str(p)) is not None,'No UNC/device/relative paths')
 need('..' not in p.parts,'No parent traversal')
 for q in (p,*p.parents):
  st=q.lstat();need(not stat.S_ISLNK(st.st_mode) and not (getattr(st,'st_file_attributes',0)&0x400),'Symbolic/reparse path rejected')
 if is_file is not None:need(p.is_file() if is_file else p.is_dir(),'Wrong local path type')
 return p.resolve(strict=True)

def fresh_root(path,protected=()):
 p=Path(path);need(re.fullmatch(r'e196-soak-[A-Za-z0-9._-]+',p.name),'Fresh e196-soak-* directory required')
 parent=plain(p.parent,is_file=False);p=parent/p.name
 need(not any(p.is_relative_to(q) for q in protected),'Evidence cannot be inside frozen source/runtime')
 need(not p.exists() and not p.is_symlink(),'Output already exists; no overwrite')
 p.mkdir(exist_ok=False);p=plain(p,is_file=False)
 write_new(p/'E196-SOAK-V1.marker','EISPLANET_E196_SOAK_V1\n');return p

def write_new(p,text):
 with p.open('x',encoding='utf-8',newline='\n') as f:f.write(text)

def write_json(p,value):write_new(p,json.dumps(value,ensure_ascii=False,indent=2,allow_nan=False)+'\n')
def read_json(p):
 plain(p,is_file=True);need(p.stat().st_size<=MAX_JSON,'Evidence JSON exceeds bound')
 def reject(_):raise Failure('Nonfinite JSON value')
 return json.loads(p.read_text(encoding='utf-8-sig'),parse_constant=reject)

def tree_paths(root):
 plain(root,is_file=False)
 for directory,dirs,files in os.walk(root,followlinks=False):
  here=Path(directory)
  for name in dirs:plain(here/name,is_file=False)
  for name in files:yield plain(here/name,is_file=True)

def asset_tree(root):
 rows=[];total=0
 for p in tree_paths(root):
  rel=p.relative_to(root).as_posix();need(not any(c in rel for c in '\t\r\n'),'Ambiguous asset name')
  n=p.stat().st_size;total+=n;rows.append(f'{rel}\t{n}\t{sha(p).upper()}')
 need(bool(rows),'Empty frozen asset tree');rows.sort(key=lambda s:s.encode('utf-16-be')) # E191 ordinal order
 return hashlib.sha256('\n'.join(rows).encode()).hexdigest(),total,len(rows)

def exact_hash(value,regex=HASH):
 need(isinstance(value,str) and regex.fullmatch(value),'Invalid expected full fingerprint');return value.lower()

def fingerprint(exe):
 exe=plain(exe,is_file=True);need(exe.name.lower()=='eisplanet.exe','Expected actual eisplanet.exe')
 h,n,count=asset_tree(plain(exe.parent/'assets',is_file=False))
 return dict(exe_sha256=sha(exe),assets_sha256=h,asset_bytes=n,asset_files=count)

def child_env(root):
 skip={'BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','RUST_BACKTRACE','APPDATA','LOCALAPPDATA','XDG_DATA_HOME','XDG_CONFIG_HOME','XDG_CACHE_HOME','TEMP','TMP','TMPDIR','HTTP_PROXY','HTTPS_PROXY','ALL_PROXY','NO_PROXY'}
 env={k:v for k,v in os.environ.items() if not k.upper().startswith(('EISPLANET_','LUNEX_')) and k.upper() not in skip and '=' not in k}
 for name in ('local','roam','temp','cache','config'):(root/name).mkdir(exist_ok=False)
 env.update(LOCALAPPDATA=str(root/'local'),APPDATA=str(root/'roam'),XDG_DATA_HOME=str(root/'local'),XDG_CONFIG_HOME=str(root/'config'),XDG_CACHE_HOME=str(root/'cache'),TEMP=str(root/'temp'),TMP=str(root/'temp'),TMPDIR=str(root/'temp'),NO_COLOR='1')
 return env

@dataclass(frozen=True)
class Route:
 name:str;kind:str;seed:int;material:str|None=None;mode:str|None=None;test:str|None=None;timeout:int=150

def schedule(cycle,profile,has_cpu):
 need(isinstance(cycle,int) and cycle>=0,'Cycle must be nonnegative');need(profile in ('cpu','short','long'),'Unknown profile')
 if profile=='cpu':need(has_cpu,'CPU profile requires frozen test executable')
 native=[] if profile=='cpu' else [Route('grove-and-purchase','grove',42,mode='Both',timeout=650),Route('moving-and-heat','mix',42,material=MATERIALS[cycle%3],timeout=340)]
 if profile=='long' and cycle%2:native.reverse()
 cpu=[Route(name,'cpu',seed,test=test,timeout=140) for name,test,seed in CPU_CASES] if has_cpu else []
 if cycle%2:cpu.reverse()
 return native+cpu

def routes_as_json(routes):return [dict(name=r.name,kind=r.kind,seed=r.seed,material=r.material,mode=r.mode,source_test=r.test,timeout_s=r.timeout) for r in routes]

def cmd_for(r,repo,exe,test_exe,pwsh,out,commit,expected_sha):
 if r.kind=='cpu':
  need(test_exe is not None and r.test in {x[1] for x in CPU_CASES},'Invalid exact test route');return [str(test_exe),'--exact',r.test,'--nocapture','--test-threads=1']
 if r.kind=='grove':
  need(r.mode=='Both','Invalid grove route');return [str(pwsh),'-NoProfile','-NonInteractive','-File',str(repo/'tools/qa_e104_grove_pair.ps1'),'-Exe',str(exe),'-Repo',str(repo),'-RunDir',str(out),'-ExpectedCommit',commit,'-ExpectedSha256',expected_sha,'-Mode',r.mode,'-TimeoutSeconds','105','-WithoutCapture']
 if r.kind=='mix':
  need(r.material in MATERIALS,'Invalid material route');return [str(pwsh),'-NoProfile','-NonInteractive','-File',str(repo/'tools/audio/review_e110.ps1'),'-Exe',str(exe),'-RunDir',str(out),'-ExpectedSha',expected_sha,'-Commit',commit,'-Mode','Pair','-Materials',r.material,'-FixedSeed','-TimeoutSeconds','105','-WithoutCapture']
 raise Failure('Unknown route')

# Only typed allowlisted production fields, never raw lines in portable summary.
PATTERNS={
 'native_purchase':(r'NORMAL_PAIR_PURCHASE role=(host|guest) fingerprint=\S+ earned=([0-9.]+) money=([0-9.]+) removed_m3=([0-9.]+) actual_guest_receipt=true elapsed_s=([0-9.]+)','role earned money removed_m3 elapsed_s'),
 'native_grove':(r'GROVE_PAIR_OBSERVATION kind=(Host|Guest|ResumeHost|Rejoin) view=(ground|flight).*?receipt=(?:Some\((\d+)\)|None) money=([0-9.]+) earned=([0-9.]+) removed_m3=([0-9.]+).*?frame=(\d+)','role view receipt_seq money earned removed_m3 render_frame'),
 'native_grove_heat':(r'GROVE_PAIR_REAL_HEAT seed=(\d+).*?receipt=(?:Some\((\d+)\)|None) removed_m3=([0-9.]+) earned=([0-9.]+) money=([0-9.]+) no_test_money=true','seed receipt_seq removed_m3 earned money'),
 'native_join':(r'Koop-Volumen (Steuerung bereit|Gast steuerbar): Generation (\d+), Delta (\d+), (\d+) Bytes, ([0-9.]+)s','direction generation delta_seq snapshot_protocol_bytes join_elapsed_s'),
 'native_funding':(r'ICE_MIX_FUND accelerated_setup=true deltas=(\d+) receipt=(?:Some\((\d+)\)|None) earned_delta=([0-9.]+) balance=([0-9.]+)','deltas receipt_seq earned_delta money'),
 'native_mix_result':(r'ICE_REVIEW_RESULT material=(schnee|gletschereis|kristalleis) contacts=(\d+) break_sink=(\w+) contact_sink=(\w+) m3_delta=([0-9.]+) income_delta=([0-9.]+) overlap_frames=(\d+) scanner=(true|false) guest_speed=([0-9.]+) duplicate_receipts=(\d+) stopped=true role=Host','material contacts break_sink contact_sink removed_m3_delta income_delta overlap_render_frames scanner speed_m_s duplicate_receipts'),
 'native_mix_guest_result':(r'ICE_REVIEW_RESULT material=(schnee|gletschereis|kristalleis) contacts=(\d+) break_sink=(\w+) contact_sink=(\w+) overlap_frames=(\d+) guest_speed=([0-9.]+) duplicate_receipts=(\d+) stopped=true role=Guest remote_direct_m3=([0-9.]+)','material contacts break_sink contact_sink overlap_render_frames speed_m_s duplicate_receipts remote_direct_m3'),
 'native_mix_receipt':(r'ICE_MIX_RECEIPT kind=(Host|Guest|Rejoin) seq=(\d+) material=([a-z]+) direct_m3=([0-9.]+)','role receipt_seq material direct_m3'),
 'native_mix_rejoin':(r'ICE_MIX_REJOIN_GUEST_RESULT actual_matching_snapshot=true no_stale_layer_or_engine_sink=true no_history_receipt=true receipt=(?:Some\((\d+)\)|None)','receipt_seq'),
 'cpu_ordinary':(r'E105 ORDINARY HEADLESS PASS seed=(\d+) first_paid_tick=(\d+) affordable_tick=(\d+) bought_tick=(\d+) simulated_s=([0-9.]+) wall_s=([0-9.]+) pulses=(\d+) paid_batches=(\d+) earned=([0-9.]+) before=([0-9.]+) price=([0-9.]+) balance=([0-9.]+) removed_m3=([0-9.]+) receipt_seq=(\d+) order_seq=(\d+) local_tcp=true exact_profile_tiles_receipt_wallet=true no_test_money=true guest_input_only=true','seed first_paid_tick affordable_tick bought_tick simulated_s wall_s pulses paid_batches earned before price money removed_m3 receipt_seq order_seq'),
 'cpu_depth':(r'E103 LOCALHOST initial (\d+)ms/(\d+) bytes; repaired delayed delta (\d+) bytes; replacement (\d+)ms/(\d+) bytes\. Exact profile/patches/residual/ledger/radial height\.','initial_ms initial_protocol_bytes repair_protocol_bytes rejoin_ms rejoin_protocol_bytes'),
 'cpu_save':(r'E228 CPU localhost: actual pending delta; captured tick (\d+) exact (\d+) bytes; host and guest continued to tick (\d+) without replacement snapshot','captured_tick save_payload_bytes continued_tick'),
 'cpu_pose':(r'E228 actual localhost pose frame (\d+) bytes, guest remained at committed terrain tick (\d+) while player/vehicle motion advanced; late commit (\d+) and next exact convergence (\d+), fresh rejoin old packet ignored','pose_message_bytes terrain_tick late_commit_tick converged_tick'),
 'replay_ready':(r'E195_CAPTURE_READY (\d+) ticks, (\d+) bytes, local isolated e195-diagnosis\.replay','ticks bytes'),
 'replay_divergence':(r'E195_REPLAY_DIVERGENCE tick=(\d+) component=([a-zA-Z0-9_.-]+)','tick component'),
 'replay_abort':(r'E195_CAPTURE_ABORTED|E195_REPLAY_REJECTED',''),
 'native_wallet':(r'REVIEW: normal elapsed=([0-9.]+)s balance=([0-9.]+)','elapsed_s money')}
PATTERNS={k:(re.compile(exp),fields.split()) for k,(exp,fields) in PATTERNS.items()}

def typed(v):
 if v is None:return None
 if v=='true':return True
 if v=='false':return False
 if re.fullmatch(r'\d+',v):return int(v)
 if re.fullmatch(r'\d+(?:\.\d+)?',v):
  f=float(v);need(math.isfinite(f),'Nonfinite numeric receipt');return f
 return v

def parse_lines(lines,*,source,seed):
 rows=[]
 for line in lines:
  for label,(rx,fields) in PATTERNS.items():
   m=rx.search(line)
   if not m:continue
   values={k:typed(v) for k,v in zip(fields,m.groups())}
   if 'seed' in values:need(values['seed']==seed,'Actual reported seed differs from scheduled source')
   rows.append(dict(kind=label,source=source,seed=seed,**{k:v for k,v in values.items() if k!='seed'}))
 return rows

def redact(text,root,repo,exe):
 text=re.sub(r'127\.0\.0\.1:\d{1,5}','[LOOPBACK]',text)
 text=re.sub(r'(?<![A-Z0-9_])[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}(?![A-Z0-9_])','[REDACTED INVITE]',text)
 for path in (root,repo,exe.parent):text=re.sub(re.escape(str(path)),'<isolated-path>',text,flags=re.I)
 return re.sub(r'(?i)[a-z]:\\users\\[^\\\s]+','<user-home>',text)

def safe_route_files(root):
 if not root.exists():return []
 plain(root,is_file=False);result=[]
 roles={'seed','fixed-seed','host','guest','rejoin','resume-host','normal-host','normal-guest',*(f'pair-{m}' for m in MATERIALS)}
 names={'results.json','game.stdout.log','game.stderr.log','game.private.out','game.private.err','invite.private','invite-normal.private','invite-first.private','invite-resume.private','e195-diagnosis.replay'}
 for p in root.iterdir():
  if p.name in roles and p.is_dir():result.extend(safe_route_files(p))
  elif p.name in names:result.append(plain(p,is_file=True))
 return result

def route_rows(files,root,seed):
 rows=[]
 for f in files:
  if f.name not in ('game.stdout.log','game.stderr.log','game.private.out','game.private.err'):continue
  with f.open('r',encoding='utf-8-sig',errors='replace') as stream:rows.extend(parse_lines(stream,source=f.relative_to(root).as_posix(),seed=seed))
 return rows

def sanitize_file(f,dest,root,repo,exe,tokens=()):
 plain(f,is_file=True)
 if dest.exists():dest=dest.with_name(dest.stem+'.interrupted.log')
 with f.open('r',encoding='utf-8-sig',errors='replace') as src,dest.open('x',encoding='utf-8',newline='\n') as out:
  for line in src:
   for token in tokens:
    if token:line=line.replace(token,'[REDACTED INVITE]')
   out.write(redact(line,root,repo,exe))
 plain(f,is_file=True);f.unlink() # only own explicit private file, after closed Job

def redact_evidence(files,root,repo,exe):
 invites=[p for p in files if p.name.startswith('invite') and p.name.endswith('.private')];tokens=[]
 for f in invites:
  need(f.stat().st_size<=1024,'Unexpected rendezvous file size');tokens+=f.read_text(encoding='utf-8-sig',errors='replace').splitlines()
 for f in files:
  if f.name in ('game.private.out','game.private.err'):sanitize_file(f,f.with_name('game.stdout.log' if f.suffix=='.out' else 'game.stderr.log'),root,repo,exe,tokens)
 for f in invites:plain(f,is_file=True);f.unlink()

def replay_info(files,root):
 result=[]
 for f in files:
  if f.name!='e195-diagnosis.replay':continue
  n=f.stat().st_size
  if not (8<n<=8*1024*1024):continue
  with f.open('rb') as h:magic=h.read(8)
  if magic==b'EISRPLY1':result.append(dict(path=f.relative_to(root).as_posix(),bytes=n,sha256=sha(f),envelope='EISRPLY1',playback_validated=False))
 return result

def validate_native(r,receipt,commit,expected_sha,rows):
 need(str(receipt.get('commit','')).lower()==commit and str(receipt.get('exe_sha256','')).lower()==expected_sha,'Native evidence build identity mismatch')
 need(receipt.get('frozen_unchanged') is True and 'failure' not in receipt,'Native route incomplete or frozen runtime changed')
 if r.kind=='grove':
  checks=('passed','all_eight_observations_equal','save_files_unchanged','ordinary_duo_first_purchase')
  need(all(receipt.get(k) is True for k in checks) and receipt.get('mode')=='Both','Grove/purchase native proof gates incomplete')
  need(receipt.get('public_tunnel') is False and receipt.get('physical_second_pc') is False,'Expected genuine localhost only')
  runs=receipt.get('runs',[]);need(len(runs)==7 and all(x.get('exit_code')==0 for x in runs),'Expected seven real role exits')
  buys=[a for a in rows if a['kind']=='native_purchase'];need(len(buys)>=2 and len({(a['money'],a['earned'],a['removed_m3']) for a in buys})==1,'Ordinary native purchase missing or divergent')
  obs=[a for a in rows if a['kind']=='native_grove'];need(len(obs)>=8 and len({(a['money'],a['earned'],a['removed_m3'],a['receipt_seq']) for a in obs})==1,'Grove accounting receipts diverged')
  return dict(route='real_native_ordinary_and_grove',connections=3,checks={k:True for k in checks})
 need(receipt.get('test_mode')=='Pair' and receipt.get('material_cases') in ([r.material],r.material),'Wrong native moving-tool fixture')
 seed=receipt.get('fixed_seed',{});need(seed.get('seed')==42 and seed.get('actual_save') is True and seed.get('version')==4,'Actual fixed V4 seed absent')
 pairs=receipt.get('pairs',[]);need(len(pairs)==1 and pairs[0].get('material')==r.material,'Missing exact material pair')
 gates=('host','guest','rejoin','host_scanner','host_no_history');need(all(pairs[0].get(x) is True for x in gates),'Native mix overlap/rejoin gates incomplete')
 need(len(receipt.get('runs',[]))==3 and all(x.get('pass') is True for x in receipt['runs']),'Expected three native role proofs')
 host=[a for a in rows if a['kind']=='native_mix_result'];guest=[a for a in rows if a['kind']=='native_mix_guest_result'];rejoin=[a for a in rows if a['kind']=='native_mix_rejoin']
 need(bool(host and guest and rejoin),'No actual native motor/heat/rejoin receipts')
 need(all(a['duplicate_receipts']==0 and a['overlap_render_frames']>0 and a['material']=={'snow':'schnee','glacier':'gletschereis','crystal':'kristalleis'}[r.material] for a in host+guest),'Motor overlap or duplicate receipt regression')
 return dict(route='real_native_moving_tool_mix',connections=2,checks={k:True for k in gates})

def validate_cpu(r,stdout,rows):
 # --exact can exit 0 with no test. Require one REAL pass and unique receipt.
 need(re.search(r'test result: ok\. 1 passed; 0 failed;',stdout),'Expected exactly one real Rust test pass')
 expected={'ordinary':'cpu_ordinary','depth_repair':'cpu_depth','save':'cpu_save','pose':'cpu_pose'}[r.name]
 need(len([a for a in rows if a['kind']==expected])==1,'Missing unique actual CPU route metric')
 return dict(route='headless_in_process_two_real_localhost_endpoints',checks={'actual_exact_test':True,'actual_protocol_marker':True})

def last_tick(rows):
 fields=('first_paid_tick','affordable_tick','bought_tick','captured_tick','continued_tick','terrain_tick','late_commit_tick','converged_tick','tick')
 for r in reversed(rows):
  values=[r[k] for k in fields if k in r and r[k] is not None]
  if values:return dict(source=r['source'],kind=r['kind'],tick=max(values))
 return None # never mistake render frame/snapshot seq for actual fixed tick

def summarize_samples(rows):
 per={}
 for a in rows:
  p=per.setdefault((a['process_pid'],a['creation_filetime']),dict(pid=a['process_pid'],creation_filetime=a['creation_filetime'],samples=0,peak_working_set_bytes=None,peak_private_bytes=None,latest_cpu_s=None))
  p['samples']+=1
  for k,src in (('peak_working_set_bytes','working_set_bytes'),('peak_private_bytes','private_bytes'),('latest_cpu_s','cpu_s')):
   if a[src] is not None:p[k]=max(p[k] or 0,a[src])
 return list(per.values())

def execute(r,cycle,folder,repo,exe,test_exe,pwsh,commit,expected_sha,writer,sample_file,deadline,free_floor):
 folder.mkdir(exist_ok=False);driver_dir=folder/'driver';driver_dir.mkdir(exist_ok=False)
 out=folder/'native';env=child_env(driver_dir)
 stdout=driver_dir/'driver.private.out.log';stderr=driver_dir/'driver.private.err.log'
 args=cmd_for(r,repo,exe,test_exe,pwsh,out,commit,expected_sha); target=test_exe if r.kind=='cpu' else exe
 began=time.monotonic();samples=[];rows=[];status='failed';issue=None;code=None;validation=None;replays=[];job=None
 write_json(folder/'schedule.json',routes_as_json([r])[0])
 try:
  with stdout.open('xb') as so,stderr.open('xb') as se,WindowsJob() as job:
   job.launch(args,cwd=repo,env=env,stdout=so,stderr=se)
   while True:
    for a in job.sample(target):
     row=dict(cycle=cycle,route=r.name,elapsed_s=round(time.monotonic()-began,4),process_pid=a.pop('pid'),role_identity='owned_executable_pid_generation_not_inferred_role',**a)
     writer.writerow(row);samples.append(row)
    sample_file.flush();code=job.poll()
    if code is not None:
     end=time.monotonic()+1
     while job.pids() and time.monotonic()<end:time.sleep(.05)
     need(not job.pids(),'Driver exited while owned descendants remain');break
    need(time.monotonic()<min(deadline,began+r.timeout),'Route exceeded planned time budget')
    need(shutil.disk_usage(folder).free>=free_floor,'Stopped owned route before disk reserve is crossed')
    time.sleep(.25)
  need(code==0,f'Actual route driver returned exit {code}')
  if r.kind=='cpu':
   need(stdout.stat().st_size<=MAX_JSON,'CPU route log exceeds bound');text=stdout.read_text(encoding='utf-8-sig',errors='replace')
   rows=parse_lines(text.splitlines(),source='cpu_stdout',seed=r.seed);validation=validate_cpu(r,text,rows)
  else:
   rows=route_rows(safe_route_files(out),out,r.seed);validation=validate_native(r,read_json(out/'results.json'),commit,expected_sha,rows)
  need(bool(samples),'No actual process memory/timing samples; cannot accept route');status='passed'
 except (Failure,OSError,RuntimeError,ValueError,KeyError,KeyboardInterrupt) as err:
  issue=redact(str(err),folder,repo,exe) if isinstance(err,(Failure,WinError)) else type(err).__name__
  if isinstance(err,KeyboardInterrupt):issue='StoppedByOperator'
  try:
   if r.kind=='cpu' and stdout.exists():
    with stdout.open('r',encoding='utf-8-sig',errors='replace') as f:rows=parse_lines(f,source='cpu_stdout',seed=r.seed)
   elif out.exists():rows=route_rows(safe_route_files(out),out,r.seed)
  except (OSError,ValueError,Failure):pass
 finally:
  # Job context has drained all owned descendants or raised. Cleanup only
  # known own files; no deletion of logs, saves, copied assets or profiles.
  if job is None or job.drained:
   if out.exists():
    files=safe_route_files(out);replays=replay_info(files,out);redact_evidence(files,out,repo,exe)
   for path in (stdout,stderr):
    if path.exists():sanitize_file(path,path.with_name(path.name.replace('.private','')),folder,repo,exe)
  else:
   status='failed';issue='OwnedJobDrainUnconfirmed; evidence remains private and isolated'
  result=dict(status=status,route=r.name,kind=r.kind,seed=r.seed,material=r.material,driver_exit=code,wall_s=round(time.monotonic()-began,4),failure=issue,validation=validation,memory=summarize_samples(samples),sample_count=len(samples),last_observed_actual_tick=last_tick(rows),replay_files=replays,replay_available=bool(replays),metrics=rows)
  write_json(folder/'route.json',result)
 return result

def git_source(repo,commit):
 head=subprocess.run(['git','-C',str(repo),'rev-parse','HEAD'],check=True,capture_output=True,text=True,timeout=15).stdout.strip();need(head.lower()==commit,'Frozen source commit mismatch')
 dirty=subprocess.run(['git','-C',str(repo),'status','--porcelain','--untracked-files=all'],check=True,capture_output=True,text=True,timeout=15).stdout.splitlines();need(not dirty,'Frozen source checkout must be clean')

def run(args):
 require_windows();repo=plain(args.repo,is_file=False);exe=plain(args.exe,is_file=True)
 commit=exact_hash(args.commit,COMMIT);exe_sha=exact_hash(args.exe_sha256);assets_sha=exact_hash(args.assets_sha256)
 git_source(repo,commit);frozen=fingerprint(exe);need(frozen['exe_sha256']==exe_sha and frozen['assets_sha256']==assets_sha,'Frozen executable/assets mismatch')
 test_exe=plain(args.cpu_test_exe,is_file=True) if args.cpu_test_exe else None
 need(bool(test_exe)==bool(args.cpu_test_sha256),'Provide CPU exact test executable and SHA256 together')
 test_sha=exact_hash(args.cpu_test_sha256) if test_exe else None
 if test_exe:need(re.fullmatch(r'eisplanet-(?:tests|[0-9a-f]{16})\.exe',test_exe.name,re.I) and sha(test_exe)==test_sha,'Frozen exact Eisplanet CPU test executable mismatch')
 if args.cycles is None:args.cycles=2400 if args.profile=='long' else 1
 need(1<=args.cycles<=2400,'Cycle bound 1..2400');need(1<=args.min_free_gib<=1000 and 1<=args.max_output_gib<=1000,'Bound local disk use')
 if args.profile=='long':need(args.minutes is not None and 120<=args.minutes<=480,'Long soak campaign requires 120..480 minutes')
 else:need(args.minutes is None,'Only long profile accepts --minutes')
 chosen=schedule(0,args.profile,bool(test_exe));pwsh=None
 if args.profile!='cpu':
  need(shutil.which('pwsh') is not None,'PowerShell 7 needed for trusted native runners');pwsh=plain(shutil.which('pwsh'),is_file=True)
  for path in (repo/'tools/qa_e104_grove_pair.ps1',repo/'tools/audio/review_e110.ps1',repo/'tools/test_world.ps1'):plain(path,is_file=True)
 root=fresh_root(args.out,(repo,exe.parent));max_output=args.max_output_gib*GIB;free_floor=args.min_free_gib*GIB
 started=time.monotonic();deadline=started+(args.minutes*60 if args.profile=='long' else sum(r.timeout for r in chosen)*args.cycles+60)
 runs=[];cause=None;completed=0;prior_route_bytes=0
 write_json(root/'plan.json',dict(profile=args.profile,campaign_wall_target_minutes=args.minutes,cycle_limit=args.cycles,build_commit=commit,**frozen,cpu_test_sha256=test_sha,controlled_seeds=[42,77] if test_exe else [42],cycle0=routes_as_json(chosen),material_rotation=list(MATERIALS),sample_interval_s=.25,no_regular_saves=True,continuous_session=False))
 try:
  with (root/'process.csv').open('x',encoding='utf-8',newline='') as sample_file:
   writer=csv.DictWriter(sample_file,fieldnames=SAMPLE_FIELDS);writer.writeheader()
   for cycle in range(args.cycles):
    if args.profile=='long' and time.monotonic()>=deadline:break
    for i,r in enumerate(schedule(cycle,args.profile,bool(test_exe))):
     if args.profile=='long' and time.monotonic()>=deadline:break
     # Reserve enough for full copied E104 guest assets, screenshots and logs.
     usage=prior_route_bytes+(root/'process.csv').stat().st_size;reserve=frozen['asset_bytes']+128*1024*1024 if r.kind!='cpu' else 64*1024*1024
     need(usage+reserve<=max_output and shutil.disk_usage(root).free>=reserve+free_floor,'Stopped before exhausting evidence disk budget')
     need(sha(exe)==exe_sha and (test_exe is None or sha(test_exe)==test_sha),'Frozen executable changed before route')
     folder=root/f'cycle-{cycle:04d}-{i:02d}-{r.name}'
     result=execute(r,cycle,folder,repo,exe,test_exe,pwsh,commit,exe_sha,writer,sample_file,deadline+(r.timeout if args.profile=='long' else 0),free_floor)
     prior_route_bytes+=sum(p.stat().st_size for p in tree_paths(folder))
     runs.append(dict(cycle=cycle,route=r.name,seed=r.seed,status=result['status'],evidence=folder.name+'/route.json',last_observed_actual_tick=result['last_observed_actual_tick'],wall_s=result['wall_s']))
     write_json(root/f'checkpoint-{cycle:04d}-{i:02d}.json',runs[-1]);need(result['status']=='passed',f'Actual route failed: {r.name} seed={r.seed}; see route evidence')
     need(prior_route_bytes+(root/'process.csv').stat().st_size<=max_output,'Evidence budget exceeded; no further route started')
    else:
     completed+=1;print(f'E196 cycle {cycle} completed; {len(runs)} real route receipts',flush=True)
    if args.profile=='long' and time.monotonic()>=deadline:break
 except (Failure,OSError,RuntimeError,ValueError,KeyboardInterrupt) as err:cause=str(err) if isinstance(err,(Failure,WinError)) else type(err).__name__
 finally:
  elapsed=time.monotonic()-started
  try:unchanged=fingerprint(exe)==frozen and (test_exe is None or sha(test_exe)==test_sha)
  except (Failure,OSError):unchanged=False
  target_met=(elapsed>=args.minutes*60 if args.profile=='long' else completed==args.cycles)
  validation=unchanged and target_met and cause is None and bool(runs) and all(x['status']=='passed' for x in runs)
  summary=dict(status='repeated_routes_passed' if validation else 'incomplete_or_failed',profile=args.profile,elapsed_wall_s=round(elapsed,3),completed_cycles=completed,scheduled_duration_met=target_met,frozen_unchanged=unchanged,failure=cause,routes=runs,full_E196_acceptance=False,continuous_multihour_single_pair=False,physical_two_computers=False,remaining=['continuous long-lived host and guest session','simultaneous authoritative both-player heat in native route','full native tick duration and continuous transport-byte instrumentation','actual E195 replay of all relevant failed actions; existing E195 does not record unsupported machinery'])
  write_json(root/'summary.json',summary);print(json.dumps({k:summary[k] for k in ('status','profile','elapsed_wall_s','completed_cycles','failure','full_E196_acceptance')},ensure_ascii=False),flush=True)
 return 0 if validation else 1

def parser():
 p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='command',required=True)
 fp=sub.add_parser('fingerprint',help='Read exact frozen EXE and asset tree SHA256; no process launch');fp.add_argument('--exe',required=True)
 plan=sub.add_parser('plan',help='Show deterministic built-in route schedule only');plan.add_argument('--profile',choices=('short','long','cpu'),default='short');plan.add_argument('--cycle',type=int,default=0);plan.add_argument('--with-cpu',action='store_true')
 r=sub.add_parser('run',help='Only existing real local review routes; exclusive native slot required')
 for name in ('repo','exe','commit','exe-sha256','assets-sha256','out'):r.add_argument('--'+name,required=True)
 r.add_argument('--profile',choices=('short','long','cpu'),default='short');r.add_argument('--cycles',type=int);r.add_argument('--minutes',type=int);r.add_argument('--cpu-test-exe');r.add_argument('--cpu-test-sha256');r.add_argument('--min-free-gib',type=int,default=4);r.add_argument('--max-output-gib',type=int,default=40)
 return p

def main(argv=None):
 args=parser().parse_args(argv)
 try:
  if args.command=='fingerprint':print(json.dumps(fingerprint(Path(args.exe)),indent=2));return 0
  if args.command=='plan':print(json.dumps(routes_as_json(schedule(args.cycle,args.profile,args.with_cpu)),indent=2));return 0
  return run(args)
 except (Failure,OSError,RuntimeError,ValueError,subprocess.SubprocessError) as err:
  print(f'E196 rejected: {str(err) if isinstance(err,(Failure,WinError)) else type(err).__name__}',file=sys.stderr);return 2
if __name__=='__main__':raise SystemExit(main())
