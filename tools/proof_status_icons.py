"""Capture native Bevy E147 HUD/map and honest catalogue, no personal save.
python tools/proof_status_icons.py --exe <eisplanet.exe> --out <new-folder> --dpi 1.5
A/B uses same save/pose; optional --before-exe captures the actual previous build.
Dark A/B uses the same E147 binary and isolated appearance fixture.
"""
import argparse, hashlib, json, os, struct, subprocess, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASES={
 'hud-before':dict(noicons=True), 'hud-after':dict(),
 'dark-before':dict(noicons=True,dark=True), 'dark-after':dict(dark=True),
 'map-before':dict(noicons=True,map=True), 'map-after':dict(map=True),
 'catalog-after':dict(catalog=True),
}

def sha256(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def run(exe,args,cwd,env):
 start=time.monotonic()
 proc=subprocess.run([str(exe),*map(str,args)],cwd=cwd,env=env,capture_output=True,timeout=140)
 lines=(proc.stdout+b'\n'+proc.stderr).decode('utf8','replace').splitlines()
 errors=[l for l in lines if 'panicked at' in l or ('ui/svg/status' in l and ('ERROR' in l or 'not found' in l))]
 if proc.returncode or errors: raise RuntimeError(f'exit {proc.returncode}; errors={errors}; tail={lines[-18:]}')
 return round(time.monotonic()-start,4),lines

def main():
 p=argparse.ArgumentParser(__doc__);p.add_argument('--exe',type=Path,required=True);p.add_argument('--out',type=Path,required=True)
 p.add_argument('--before-exe',type=Path,help='optional true previous build for hud-before and map-before');p.add_argument('--dpi',type=float,default=1.5);p.add_argument('--width',type=int,default=1280);p.add_argument('--height',type=int,default=720)
 p.add_argument('--frames',type=int,default=1600);p.add_argument('--case',choices=CASES,nargs='*',default=list(CASES));p.add_argument('--cwd',type=Path,default=ROOT)
 args=p.parse_args();exe=args.exe.resolve(strict=True);out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
 profile=out/'isolated-profile';profile.mkdir(exist_ok=True)
 env={k:v for k,v in os.environ.items() if not k.startswith('EISPLANET_REVIEW_') and k not in ('EISPLANET_START','EISPLANET_DEMO')}
 env.update(LOCALAPPDATA=str(profile),XDG_DATA_HOME=str(profile),RUST_LOG='info',EISPLANET_REVIEW_SIZE=f'{int(args.width/args.dpi+0.5)}x{int(args.height/args.dpi+0.5)}')
 fixture=out/'fixture-open-ice.eis'
 if not fixture.exists():
  elapsed,logs=run(exe,['--solo','--save-and-exit',fixture],args.cwd,dict(env,EISPLANET_REVIEW_STATUS_OPEN_ICE_FIXTURE='1'))
  if not any('E147: isolated save fixture on open ice' in l for l in logs): raise RuntimeError(f'No explicit open-ice setup: {logs[-18:]}')
  if not fixture.is_file(): raise RuntimeError(f'No isolated fixture save created. {logs[-18:]}')
  print('Created isolated comparison fixture',elapsed,flush=True)
 for name in args.case:
  flags=CASES[name];image=out/f'{name}.png';log=out/f'{name}.json'
  if image.exists() or log.exists(): raise RuntimeError(f'Refusing to overwrite capture {name}')
  e=dict(env,EISPLANET_REVIEW_PNG=str(image),EISPLANET_REVIEW_FRAMES=str(args.frames),EISPLANET_REVIEW_CASE='map' if flags.get('map') else 'status-hud')
  for flag,var in [('noicons','NOICONS'),('dark','DARK'),('catalog','CATALOG')]:
   if flags.get(flag): e['EISPLANET_REVIEW_STATUS_'+var]='1'
  selected_exe=args.before_exe.resolve(strict=True) if args.before_exe and name in ('hud-before','map-before') else exe
  elapsed,lines=run(selected_exe,['--load-save',fixture,'--solo'],args.cwd,e)
  if not image.exists(): raise RuntimeError(f'No native capture {name}; {lines[-15:]}')
  dims=struct.unpack('>II',image.read_bytes()[16:24])
  relevant=[l for l in lines if any(s in l for s in ('E147_STATUS_READY','E147: isolated review','REVIEW: case='))]
  if abs(dims[0]-args.width)>1 or abs(dims[1]-args.height)>1: raise RuntimeError(f'{name} wrong physical PNG dimensions: {dims}')
  if not flags.get('noicons') and not any('E147_STATUS_READY' in l for l in relevant): raise RuntimeError(f'{name} missing real decoded-image readiness; {lines[-20:]}')
  if flags.get('dark') and not any('E147: isolated review' in l for l in relevant): raise RuntimeError(f'{name} missing isolated dark fixture')
  log.write_text(json.dumps({'case':name,'dimensions':dims,'frames':args.frames,'wall_s':elapsed,'exe_sha256':sha256(selected_exe),'fixture_sha256':sha256(fixture),'logs':relevant},indent=2),encoding='utf8')
  print(name,dims,elapsed,relevant,flush=True)
if __name__=='__main__': main()
