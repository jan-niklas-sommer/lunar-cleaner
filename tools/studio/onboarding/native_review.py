"""Run and package real E184 native screenshots. No live save or fabricated progress."""
import argparse,hashlib,json,os,subprocess,sys,time
from pathlib import Path
from PIL import Image,ImageChops
sys.stdout.reconfigure(encoding='utf-8',errors='backslashreplace')
STAGES=['00-loading-terrain','01-new-player','02-movement','03-skipped','04-repeated','05-payout','06-purchase','07-purchased','08-late-guest','09-guest-ack','10-native-hint-hidden','11-loading-assets','12-loading-host','13-loading-ended','14-mascot-disabled']
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(a):
 assert sha(a.exe)==a.sha.lower(),'immutable example mismatch'
 a.out=a.out.resolve();a.out.mkdir(parents=True,exist_ok=False);rows=[]
 for size in a.sizes:
  pixels=(1280,720)if size=='720'else(2520,1080)
  for lang in ['de','en']:
   dest=a.out/(size+'-'+lang);dest.mkdir();profile=dest/'userdata';profile.mkdir()
   env={k:v for k,v in os.environ.items()if not k.startswith('EISPLANET_REVIEW_')}
   env.update(LOCALAPPDATA=str(profile),XDG_DATA_HOME=str(profile),RUST_LOG='info')
   start=time.monotonic();q=subprocess.run([str(a.exe.resolve()),lang,str(dest),size],cwd=a.repo,env=env,capture_output=True,timeout=140)
   log=(q.stdout+b'\n'+q.stderr).decode('utf-8','replace');(dest/'native.log').write_text(log,'utf8');issues=[];files=[]
   if q.returncode:issues.append(f'exit {q.returncode}')
   if 'backend: Vulkan'not in log:issues.append('native Vulkan adapter not logged')
   if f'E184 NATIVE COMPLETE lang={lang} screens=15 errors=0'not in log:issues.append('route completion failed')
   if 'movement=1 no_game_writes=true'not in log:issues.append('native movement/isolated state not verified')
   if 'E184 LOAD CLEARED native same_frame=true'not in log:issues.append('native loading stayed visible after delivery edge')
   if log.count('E184 NATIVE ACTIVATE')!=3:issues.append('native activation count differs')
   if len([l for l in log.splitlines()if l.startswith('E184 NATIVE stage=')])!=15:issues.append('native stages missing')
   for stage in STAGES:
    file=dest/(stage+'.png');marker=next((x for x in log.splitlines()if x.startswith('E184 NATIVE stage='+stage+' ')),'')
    if not(marker and 'state=true'in marker and marker.endswith('errors=0')and f'physical={pixels[0]}x{pixels[1]}'in marker and 'nature=111/111'in marker):issues.append(stage+': state, geometry, nature not confirmed')
    if not file.exists():issues.append(stage+': missing screenshot');continue
    im=Image.open(file).convert('RGB');px=im.size
    if px!=pixels:issues.append(stage+': wrong resolution '+str(px))
    if not ImageChops.difference(im,Image.new('RGB',im.size,im.getpixel((0,0)))).getbbox():issues.append(stage+': blank')
    files.append({'stage':stage,'size':px,'source_png_sha256':sha(file),'native_marker':marker})
   if any(x in log for x in ('panicked at','Failed to load asset','AssetLoaderError')):issues.append('runtime or asset issue')
   rows.append({'lang':lang,'size':size,'physical_pixels':pixels,'exe_sha256':a.sha.lower(),'native_log_sha256':sha(dest/'native.log'),'images':files,'issues':issues,'wall_s':round(time.monotonic()-start,3)})
   (a.out/'summary.json').write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n','utf8')
   print(dest.name,'frames',len(files),'issues',issues,flush=True);print('\n'.join(x for x in log.splitlines()if 'E184 CHECK ERROR' in x or 'panicked at' in x),flush=True)
   if issues and a.fail_fast:return 1
 return 1 if any(x['issues']for x in rows)else 0
def pack(a):
 src=a.native.resolve();rows=json.loads((src/'summary.json').read_text('utf8'));assert len(rows)==4 and len({x['exe_sha256']for x in rows})==1 and all(not x['issues']for x in rows)
 a.out.mkdir(parents=True,exist_ok=False)
 for row in rows:
  key=row['size']+'-'+row['lang'];source=src/key;log=source/'native.log';assert sha(log)==row['native_log_sha256'];(a.out/(key+'.log')).write_bytes(log.read_bytes())
  for image in row['images']:
   path=source/(image['stage']+'.png');assert sha(path)==image['source_png_sha256']
   if row['size']=='uw' and image['stage']not in ('00-loading-terrain','01-new-player','08-late-guest','12-loading-host','13-loading-ended'):continue
   im=Image.open(path).convert('RGB')
   if row['size']=='uw':im.thumbnail((1260,1080),Image.Resampling.LANCZOS)
   p=a.out/(key+'-'+image['stage']+'.jpg');im.save(p,quality=90,subsampling=0);image.update({'review_jpeg':p.name,'review_size':im.size,'review_sha256':sha(p)})
 (a.out/'summary.json').write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n','utf8'); return 0
p=argparse.ArgumentParser(__doc__);sub=p.add_subparsers(dest='command',required=True)
r=sub.add_parser('run');r.add_argument('--exe',type=Path,required=True);r.add_argument('--sha',required=True);r.add_argument('--repo',type=Path,required=True);r.add_argument('--out',type=Path,required=True);r.add_argument('--sizes',nargs='+',choices=['720','uw'],default=['720','uw']);r.add_argument('--fail-fast',action='store_true')
k=sub.add_parser('pack');k.add_argument('--native',type=Path,required=True);k.add_argument('--out',type=Path,required=True)
a=p.parse_args();raise SystemExit(run(a)if a.command=='run'else pack(a))
