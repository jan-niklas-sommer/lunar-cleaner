"""Run 5 native E170 layouts in both languages on the allocated GPU only."""
import argparse,hashlib,json,os,re,subprocess,time,sys
sys.stdout.reconfigure(encoding="utf-8",errors="backslashreplace")
from pathlib import Path
from PIL import Image,ImageChops
def sha(f): return hashlib.sha256(f.read_bytes()).hexdigest()
p=argparse.ArgumentParser(__doc__)
p.add_argument('--exe',type=Path,required=True)
p.add_argument('--sha',required=True)
p.add_argument('--repo',type=Path,required=True)
p.add_argument('--out',type=Path,required=True)
p.add_argument('--cases',nargs='*',choices=['home','coop','shop','hud','stress'],default=['home','coop','shop','hud','stress'])
a=p.parse_args()
assert sha(a.exe)==a.sha.lower(),'wrong immutable build'
a.out=a.out.resolve(); a.out.mkdir(parents=True,exist_ok=False)
results=[]
for case in a.cases:
    for lang in ['de','en']:
        name=f'{case}-{lang}'
        out=a.out/name;out.mkdir();profile=out/'userdata';profile.mkdir();image=out/'native.png'
        env={k:v for k,v in os.environ.items() if not k.startswith('EISPLANET_REVIEW_')}
        env.update(LOCALAPPDATA=str(profile),XDG_DATA_HOME=str(profile),RUST_LOG='info')
        start=time.monotonic()
        q=subprocess.run([str(a.exe.resolve()),lang,case,str(image)],cwd=a.repo,env=env,capture_output=True,timeout=45)
        log=(q.stdout+b'\n'+q.stderr).decode('utf-8','replace')
        (out/'native.log').write_text(log,'utf-8')
        marker=next((x for x in log.splitlines() if 'E170 NATIVE layout' in x),'')
        errors=[x for x in log.splitlines() if 'LAYOUT ERROR' in x]
        issues=[]
        if q.returncode:issues.append(f'exit {q.returncode}')
        if not marker or not marker.endswith('errors=0'):issues.append('layout marker failed')
        if image.exists():
            im=Image.open(image).convert('RGB');px=im.size
            if px!=(1280,720):issues.append(f'not native 720p: {px}')
            if not ImageChops.difference(im,Image.new('RGB',im.size,im.getpixel((0,0)))).getbbox():issues.append('blank screenshot')
        else:issues.append('screenshot missing');px=None
        if 'backend: Vulkan' not in log:issues.append('native Vulkan adapter not logged')
        if any(s in log for s in ('panicked at','Failed to load asset','AssetLoaderError')):issues.append('runtime or asset issue')
        row={'case':case,'language':lang,'physical_pixels':px,'exe_sha256':a.sha.lower(),'source_png_sha256':sha(image) if image.exists() else None,'native_log_sha256':sha(out/'native.log'),'layout':marker,'layout_errors':errors,'issues':issues,'wall_s':round(time.monotonic()-start,3)}
        results.append(row)
        print(name,marker,issues,errors,flush=True)
        (a.out/'summary.json').write_text(json.dumps(results,indent=2,ensure_ascii=False)+'\n','utf-8')
raise SystemExit(1 if any(x['issues'] for x in results) else 0)
