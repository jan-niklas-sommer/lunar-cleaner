"""E196 driver tests. Native game / GPU never launched by this suite."""
import json, os, pathlib, subprocess, sys, tempfile, time, unittest
from unittest.mock import patch
import runner as r
from winjob import WindowsJob

REPO=pathlib.Path(__file__).resolve().parents[2]

class RunnerSafety(unittest.TestCase):
 def test_schedule_fixed_rotation_exact_no_arbitrary_commands(self):
  a=r.schedule(0,'short',True);b=r.schedule(1,'long',True);c=r.schedule(2,'long',False)
  self.assertEqual(len(a),6);self.assertEqual(a[1].material,'snow');self.assertEqual(b[0].material,'glacier');self.assertEqual(c[1].material,'crystal')
  self.assertEqual(r.schedule(0,'short',True),a)
  self.assertEqual({x.seed for x in a},{42,77})
  with self.assertRaises(r.Failure):r.schedule(0,'cpu',False)
  with self.assertRaises(r.Failure):r.schedule(-1,'short',True)
  with self.assertRaises(r.Failure):r.cmd_for(r.Route('x','mix',42,material='anything'),REPO,REPO/'eisplanet.exe',None,'pwsh',REPO/'test','0'*40,'0'*64)

 def test_fresh_output_and_protected_source(self):
  with tempfile.TemporaryDirectory() as d:
   root=pathlib.Path(d); protected=root/'source';protected.mkdir()
   sentinel=protected/'save.eis';sentinel.write_text('do not touch')
   with self.assertRaises(r.Failure):r.fresh_root(protected/'e196-soak-bad',(protected,))
   self.assertFalse((protected/'e196-soak-bad').exists())
   made=r.fresh_root(root/'e196-soak-good',(protected,));self.assertTrue((made/'E196-SOAK-V1.marker').is_file())
   with self.assertRaises(r.Failure):r.fresh_root(made)
   self.assertEqual(sentinel.read_text(),'do not touch')

 def test_private_environment_and_fingerprint(self):
  with tempfile.TemporaryDirectory() as d:
   root=pathlib.Path(d);driver=root/'driver';driver.mkdir();assets=root/'assets';assets.mkdir();(assets/'x').write_bytes(b'123')
   with patch.dict(os.environ,{'EISPLANET_DEV_REPLAY':'1','LUNEX_TEST':'secret','APPDATA':'private','HTTP_PROXY':'example'}):
    env=r.child_env(driver)
    self.assertFalse(any(k.startswith(('EISPLANET_','LUNEX_')) for k in env));self.assertNotIn('HTTP_PROXY',env)
    self.assertEqual(pathlib.Path(env['APPDATA']),driver/'roam');self.assertEqual(os.environ['APPDATA'],'private')
   a=r.asset_tree(assets);(assets/'x').write_bytes(b'456');b=r.asset_tree(assets);self.assertNotEqual(a[0],b[0]);self.assertEqual(a[1:],b[1:])

 def test_actual_historical_grove_markers_no_render_frame_as_tick(self):
  p=REPO/'docs/review/e104-pair-769cc64/summary.json';receipt=json.loads(p.read_text(encoding='utf-8-sig'))
  rows=[]
  for run in receipt['runs']:rows.extend(r.parse_lines(run.get('markers',[])+run.get('join',[]),source=run['name'],seed=42))
  g=[a for a in rows if a['kind']=='native_grove'];self.assertEqual(len(g),8);self.assertEqual(len({(x['money'],x['earned'],x['removed_m3'],x['receipt_seq']) for x in g}),1)
  self.assertEqual(len([a for a in rows if a['kind']=='native_join']),4);self.assertIsNone(r.last_tick(rows))
  self.assertEqual(next(x for x in rows if x['kind']=='native_join')['snapshot_protocol_bytes'],29101)

 def test_actual_historical_fixed_seed_mix_receipt_and_negative(self):
  p=REPO/'docs/review/e110/native-pair/snow-dfd7769/results.json';d=json.loads(p.read_text(encoding='utf-8-sig'));rows=[]
  for run in d['runs']:rows+=r.parse_lines(run.get('fixture',[]),source=run['name'],seed=42)
  route=r.Route('moving-and-heat','mix',42,material='snow')
  check=r.validate_native(route,d,d['commit'].lower(),d['exe_sha256'].lower(),rows);self.assertEqual(check['connections'],2)
  bad=[dict(x) for x in rows]
  next(x for x in bad if x['kind']=='native_mix_result')['duplicate_receipts']=1
  with self.assertRaises(r.Failure):r.validate_native(route,d,d['commit'].lower(),d['exe_sha256'].lower(),bad)
  with self.assertRaises(r.Failure):r.validate_native(route,d,d['commit'].lower(),d['exe_sha256'].lower(),[])

 def test_exact_cpu_test_and_no_zero_pass(self):
  route=next(x for x in r.schedule(0,'cpu',True) if x.name=='save');line='E228 CPU localhost: actual pending delta; captured tick 5 exact 1700 bytes; host and guest continued to tick 8 without replacement snapshot'
  rows=r.parse_lines([line],source='cpu_stdout',seed=77)
  self.assertEqual(r.last_tick(rows)['tick'],8);self.assertEqual(rows[0]['save_payload_bytes'],1700)
  self.assertTrue(r.validate_cpu(route,'test result: ok. 1 passed; 0 failed;',rows)['checks']['actual_exact_test'])
  with self.assertRaises(r.Failure):r.validate_cpu(route,'test result: ok. 0 passed; 0 failed;',rows)
  with self.assertRaises(r.Failure):r.validate_cpu(route,'test result: ok. 1 passed; 0 failed;',[])

 def test_private_invite_and_replay_envelope(self):
  with tempfile.TemporaryDirectory() as d:
   base=pathlib.Path(d);root=base/'own';root.mkdir();guest=root/'guest';guest.mkdir()
   invite=root/'invite.private';invite.write_text('127.0.0.1:12345\nQWERTY22\n')
   raw=guest/'game.private.out';raw.write_text('127.0.0.1:12345 QWERTY22 observed\n')
   replay=root/'e195-diagnosis.replay';replay.write_bytes(b'EISRPLY1fake-fixture-binary')
   files=r.safe_route_files(root);verify=r.replay_info(files,root);self.assertEqual(len(verify),1);self.assertFalse(verify[0]['playback_validated'])
   r.redact_evidence(files,root,base,base/'eisplanet.exe');self.assertFalse(invite.exists());self.assertFalse(raw.exists())
   cleaned=(guest/'game.stdout.log').read_text();self.assertNotIn('QWERTY22',cleaned);self.assertNotIn('127.0.0.1:12345',cleaned)
   replay.write_bytes(b'WRONG123wrong');self.assertFalse(r.replay_info(r.safe_route_files(root),root))

 @unittest.skipUnless(os.name=='nt','Windows Job API required')
 def test_real_job_owns_descendants_but_leaves_separate_process(self):
  # Both are harmless synthetic children created only for this test.
  outside=subprocess.Popen([sys.executable,'-c','import time;time.sleep(20)'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,creationflags=subprocess.CREATE_NO_WINDOW)
  try:
   with tempfile.TemporaryDirectory() as d:
    root=pathlib.Path(d)
    with (root/'out').open('wb') as o,(root/'err').open('wb') as e,WindowsJob() as job:
     script='import sys,subprocess,time;subprocess.Popen([sys.executable,"-c","import time;time.sleep(20)"]);print("owned",flush=True);time.sleep(20)'
     job.launch([sys.executable,'-c',script],cwd=root,env=dict(os.environ),stdout=o,stderr=e)
     end=time.monotonic()+4
     while len(job.pids())<2 and time.monotonic()<end:time.sleep(.05)
     self.assertGreaterEqual(len(job.pids()),2);self.assertNotIn(outside.pid,job.pids())
     rows=job.sample(sys.executable);self.assertTrue(rows);self.assertTrue(all(x['working_set_bytes']>0 for x in rows))
     job.stop();self.assertEqual(job.pids(),[]);self.assertIsNone(outside.poll())
    self.assertTrue(job.drained)
  finally:
   if outside.poll() is None:outside.terminate()
   outside.wait(timeout=5)

if __name__=='__main__':unittest.main()
