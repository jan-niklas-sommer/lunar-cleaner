"""E181: run and package actual native Focus/Enter/capture routes; no live game."""
import argparse,hashlib,json,os,subprocess,sys,time
from pathlib import Path
from PIL import Image,ImageChops
sys.stdout.reconfigure(encoding='utf-8',errors='backslashreplace')
STAGES=['00-start','01-capturing','02-conflict','03-swapped','04-controller','05-controller-edit','06-device-reset','07-discard-dialog','08-discard-canceled','09-discarded','10-restored-keyboard','11-second-page','12-third-page']
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(a):
    assert sha(a.exe)==a.sha.lower(),'immutable example mismatch'
    a.out=a.out.resolve();a.out.mkdir(parents=True,exist_ok=False)
    rows=[]
    for size in a.sizes:
        expected=(1280,720)if size=='720'else(2520,1080)
        for lang in ['de','en']:
            dest=a.out/(size+'-'+lang);dest.mkdir();profile=dest/'userdata';profile.mkdir()
            env={k:v for k,v in os.environ.items()if not k.startswith('EISPLANET_REVIEW_')}
            env.update(LOCALAPPDATA=str(profile),XDG_DATA_HOME=str(profile),RUST_LOG='info')
            start=time.monotonic();q=subprocess.run([str(a.exe.resolve()),lang,str(dest),size],cwd=a.repo,env=env,capture_output=True,timeout=100)
            log=(q.stdout+b'\n'+q.stderr).decode('utf-8','replace')
            (dest/'native.log').write_text(log,'utf-8')
            lines=[l for l in log.splitlines()if l.startswith('E181 NATIVE stage=')]
            issues=[];files=[]
            if q.returncode:issues.append(f'exit {q.returncode}')
            if 'backend: Vulkan'not in log:issues.append('native Vulkan adapter not logged')
            if f'E181 NATIVE COMPLETE lang={lang} screens=13 errors=0 no_persistence=true'not in log:issues.append('route completion failed')
            if 'E181 proposal validated: revision=181 changed_slots=2, no application or config write'not in log:issues.append('native Confirm proposal unverified')
            if 'E181 NATIVE CAPTURE frame=215 key=KeyB'not in log:issues.append('native duplicate input unverified')
            if log.count('E181 NATIVE ACTIVATE')!=14:issues.append('native activation count differs')
            if len(lines)!=len(STAGES):issues.append('native stage count differs')
            for k in STAGES:
                path=dest/(k+'.png');marker=next((x for x in lines if x.startswith(f'E181 NATIVE stage={k} ')),'')
                if not(marker and 'state=true'in marker and marker.endswith('errors=0')and f'physical={expected[0]}x{expected[1]}' in marker):issues.append(f'{k}: stage state/geometry not confirmed')
                if not path.exists():issues.append(f'{k}: missing screenshot');continue
                im=Image.open(path).convert('RGB');px=im.size
                if px!=expected:issues.append(f'{k}: unexpected resolution {px}')
                if not ImageChops.difference(im,Image.new('RGB',im.size,im.getpixel((0,0)))).getbbox():issues.append(f'{k}: blank')
                files.append({'stage':k,'size':px,'source_png_sha256':sha(path),'native_marker':marker})
            if any(x in log for x in ('panicked at','Failed to load asset','AssetLoaderError')):issues.append('runtime or asset issue')
            rows.append({'lang':lang,'size':size,'physical_pixels':expected,'exe_sha256':a.sha.lower(),'native_log_sha256':sha(dest/'native.log'),'images':files,'issues':issues,'wall_s':round(time.monotonic()-start,3)})
            (a.out/'summary.json').write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n','utf8')
            print(dest.name, 'frames',len(files),'issues',issues,flush=True)
            print('\n'.join(x for x in log.splitlines()if 'E181 CHECK ERROR'in x or 'E181 route unavailable'in x),flush=True)
    return 1 if any(x['issues']for x in rows)else 0
def pack(a):
    src=a.native.resolve();rows=json.loads((src/'summary.json').read_text('utf8'))
    assert {(x['size'],x['lang'])for x in rows}>={('720','de'),('720','en')}
    assert len({x['exe_sha256']for x in rows})==1 and all(not x['issues']for x in rows)
    a.out.mkdir(parents=True,exist_ok=False)
    for row in rows:
        key=row['size']+'-'+row['lang'];source=src/key
        log=source/'native.log';assert sha(log)==row['native_log_sha256']
        (a.out/(key+'.log')).write_bytes(log.read_bytes())
        for image in row['images']:
            path=source/(image['stage']+'.png');assert sha(path)==image['source_png_sha256']
            if row['size']=='uw' and image['stage']not in ('02-conflict','03-swapped','04-controller','10-restored-keyboard'):continue
            im=Image.open(path).convert('RGB')
            if row['size']=='uw':im.thumbnail((1260,1080),Image.Resampling.LANCZOS)
            p=a.out/(key+'-'+image['stage']+'.jpg');im.save(p,quality=91,subsampling=0)
            image.update({'review_jpeg':p.name,'review_size':im.size,'review_sha256':sha(p)})
    (a.out/'summary.json').write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n','utf8')
    return 0
p=argparse.ArgumentParser(__doc__);sub=p.add_subparsers(dest='command',required=True)
r=sub.add_parser('run');r.add_argument('--exe',type=Path,required=True);r.add_argument('--sha',required=True);r.add_argument('--repo',type=Path,required=True);r.add_argument('--out',type=Path,required=True);r.add_argument('--sizes',nargs='+',choices=['720','uw'],default=['720'])
k=sub.add_parser('pack');k.add_argument('--native',type=Path,required=True);k.add_argument('--out',type=Path,required=True)
a=p.parse_args();raise SystemExit(run(a)if a.command=='run'else pack(a))
