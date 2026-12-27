"""E155 paired baseline/after native proof runner (prep; no game run yet).
Only execute after explicit GPU allocation. Uses verified original Git assets for
historic executable and real latest matching checkout for the new executable.
No normal profile, global input, save creation or gameplay-state modification.
"""
import argparse,hashlib,json,os,pathlib,struct,subprocess,time
from PIL import Image,ImageChops
P=pathlib.Path
BASE_SHA='75e2527bb0d02756cde239b84b93cc6949967b7d3bef046f225a55243d5ae02f'
BASE_REV='a0a6e4916c89e4813bd249893b50b799154ee527'
BASE_TREE='3e658967e5f90011730aa2d6117e894fe1785a42'
PAIR_SHA='44c050fbe460a590e708b17608e20448736fa5ddeaf993e827c0aeee5a90421b'

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def verify_source(side,exe,cwd):
 actual=sha(exe);assert (cwd/'assets'/'balancing.toml').is_file(),cwd
 if side=='before':
  m=json.loads((cwd/'baseline-manifest.json').read_text('utf-8-sig'))
  assert (actual,m['baseline_exe_sha256'],m['revision'],m['assets_tree'])==(BASE_SHA,BASE_SHA,BASE_REV,BASE_TREE),'baseline mismatch'
  assert {p.relative_to(cwd).as_posix() for p in (cwd/'assets').rglob('*') if p.is_file()}==set(m['assets']),'old asset file set mismatch'
  for path,f in m['assets'].items():
   p=cwd/path
   assert p.stat().st_size==f['bytes'] and sha(p)==f['sha256'],('old asset bytes mismatch',path)
  return actual,m['revision']
 return actual,subprocess.check_output(['git','rev-parse','HEAD'],cwd=cwd,text=True).strip()

def main():
 q=argparse.ArgumentParser(__doc__)
 for side in ('before','after'):
  q.add_argument('--'+side+'-exe',type=P,required=True);q.add_argument('--'+side+'-cwd',type=P,required=True)
 q.add_argument('--out',type=P,required=True);q.add_argument('--dpi',type=float,default=1.5)
 q.add_argument('--paired-save',type=P,help='E153 generated isolated saved scene with verified exact SHA; not a personal save')
 q.add_argument('--paired-frames',type=int,default=1600)
 q.add_argument('--full-first-minute',action='store_true',help='actual native earned purchase, not the complete continuous route; use proof_gate.py for that')
 q.add_argument('--drive',action='store_true',help='actual fixture Buy/Enter/Drive not necessarily at gate')
 q.add_argument('--side',choices=['both','before','after'],default='both');q.add_argument('--one-size',choices=['720','ultrawide']);q.add_argument('--dry-run',action='store_true');a=q.parse_args()
 a.out=a.out.resolve();assert not a.out.exists(),'fresh proof output required'
 if a.paired_save:
  a.paired_save=a.paired_save.resolve(strict=True);assert sha(a.paired_save)==PAIR_SHA,'not the generated E153 paired fixture save'
 sides=('before','after') if a.side=='both' else (a.side,)
 sources={side:(getattr(a,side+'_exe').resolve(strict=True),getattr(a,side+'_cwd').resolve(strict=True)) for side in sides}
 provenance={side:verify_source(side,*sources[side]) for side in sides}
 sizes=[(1280,720),(2520,1080)] if a.one_size is None else [(1280,720) if a.one_size=='720' else (2520,1080)]
 plan=[('menu-e145',[],520),('shop',['--solo'],520)]
 if a.paired_save:plan.append(('station:paired',['--load-save',str(a.paired_save),'--solo'],a.paired_frames))
 if a.full_first_minute:plan.append(('first-minute',[],6000))
 if a.drive:plan.append(('vehicle:g_klasse',['--solo'],1200))
 print('SOURCE PROVENANCE',provenance,'sizes',sizes,'cases',plan,flush=True)
 if a.dry_run:
  print('DRY-RUN: verified old EXE/assets hashes and plan; no writes or game launch');return
 a.out.mkdir(parents=True,exist_ok=False);results=[]
 for side in sides:
  exe,cwd=sources[side];hx,rev=provenance[side]
  for w,h in sizes:
   for case,args,frames in plan:
    name=f'{side}-{case.replace(":","-")}-{w}x{h}';dest=a.out/name;dest.mkdir();profile=dest/'userdata';profile.mkdir();image=dest/'capture.png'
    env={k:v for k,v in os.environ.items() if not k.startswith('EISPLANET_REVIEW_') and k not in ('EISPLANET_VOLUME','EISPLANET_DEMO','EISPLANET_START','EISPLANET_WEAR','EISPLANET_WEAR_PERF','EISPLANET_MACHINE_VIEW')}
    env.update(LOCALAPPDATA=str(profile),XDG_DATA_HOME=str(profile),RUST_LOG='info',EISPLANET_REVIEW_CASE=case,EISPLANET_REVIEW_PNG=str(image),EISPLANET_REVIEW_FRAMES=str(frames),EISPLANET_REVIEW_SIZE=f'{round(w/a.dpi)}x{round(h/a.dpi)}')
    if side=='after' and case=='menu-e145' and w==1280:
     seq=dest/'menu-strip';seq.mkdir();env['EISPLANET_REVIEW_SEQUENCE']=str(seq)
    start=time.monotonic();proc=subprocess.run([str(exe),*args],cwd=cwd,env=env,capture_output=True,timeout=140)
    log=(proc.stdout+b'\n'+proc.stderr).decode('utf-8','replace');(dest/'native.log').write_text(log,encoding='utf-8')
    forbidden=('panicked at','AssetLoaderError','Failed to load asset','Path not found','UI review timed out')
    if proc.returncode or not image.exists() or any(x in log for x in forbidden):raise RuntimeError(f'{name} failed: {proc.returncode}, see {dest}/native.log')
    actual=struct.unpack('>II',image.read_bytes()[16:24]);assert abs(actual[0]-w)<=1 and abs(actual[1]-h)<=1,(name,'physical pixels',actual)
    im=Image.open(image).convert('RGB');assert ImageChops.difference(im,Image.new('RGB',im.size,im.getpixel((0,0)))).getbbox(),(name,'blank')
    if case=='first-minute' and 'affordable=true bought=true' not in log:raise RuntimeError(f'{name}: actual earnings/purchase unconfirmed')
    if case.startswith('vehicle:') and 'vehicle=Some(VehicleId(' not in log:raise RuntimeError(f'{name}: actual vehicle entry unconfirmed')
    if case=='station:paired':assert sha(a.paired_save)==PAIR_SHA,'paired save changed'
    lines=[line for line in log.splitlines() if 'REVIEW:' in line and any(word in line for word in ('case=','normal sequence','player tool=','vehicle=g_klasse','first tool purchase'))]
    results.append(dict(id=name,exe_sha256=hx,checkout_revision=rev,actual_pixels=actual,wall_s=round(time.monotonic()-start,3),paired_save_sha256=PAIR_SHA if case=='station:paired' else None,game_evidence=lines))
    (a.out/'summary.json').write_text(json.dumps(results,indent=2),encoding='utf-8');print(name,'native capture OK; human inspect same pose, actual terrain and screen',actual,lines,flush=True)
if __name__=='__main__':main()
