import hashlib,json,subprocess,sys,tomllib,wave
from pathlib import Path
from xml.etree import ElementTree as ET
from PIL import Image
root=Path(sys.argv[1]).resolve(); assets=root/'assets/ui/svg'
def git(*args):return subprocess.check_output(['git','-C',str(root),*args],text=True,encoding='utf-8').strip()
def digest(files):
 h=hashlib.sha256()
 for p in sorted(files):
  h.update(p.relative_to(root).as_posix().encode());h.update(b'\x00');h.update(hashlib.sha256(p.read_bytes()).digest())
 return h.hexdigest()
def ck(v,s):
 if not v:raise RuntimeError(s)
families={}
for name,commit in {'foundation':'5e43c50','equipment':'bd0fca6','status':'f263d08','heater':'43d4cf7'}.items():
 d=assets/name; masters=list(d.glob('*.svg')); optical=list((d/'optical16').glob('*.svg'))
 for f in masters+optical:
  e=ET.fromstring(f.read_text('utf-8-sig'));ck(e.tag=='{http://www.w3.org/2000/svg}svg' and 'viewBox' in e.attrib, str(f))
 tier=[]
 for master in masters:
  for t in (16,24,48,96):
   p=d/'raster'/f'{master.stem}-{t}.png'
   with Image.open(p) as im:
    im.load(); ck(im.size==(t,t) and im.mode=='RGBA' and im.getchannel('A').getextrema()[0]==0 and im.getchannel('A').getextrema()[1]>=224,str(p))
   tier.append(p)
 all_files=[p for p in d.rglob('*') if p.is_file()]
 diff=git('diff','--name-only',commit,'HEAD','--',d.relative_to(root).as_posix())
 dirty=git('status','--porcelain','--',d.relative_to(root).as_posix())
 ck(not diff and not dirty,f'{name} differs from accepted assets: {diff} {dirty}')
 families[name]=dict(masters=len(masters),optical_overrides=len(optical),tier_pngs=len(tier),accepted_asset_commit=commit,working_copy_sha256=digest(all_files))
bal=tomllib.loads((root/'assets/balancing.toml').read_text('utf-8-sig'))
keys=set(bal['werkzeuge'])|set(bal['fahrzeuge']);ck(keys=={f.stem for f in (assets/'equipment').glob('*.svg')},'shop bindings')
r=assets/'heater/raster'; meta=json.loads((r/'atlas.json').read_text('utf-8'))
unique={}; gutter=[]
with Image.open(r/'heater-atlas.png') as im:
 im.load();ck(im.mode=='RGBA' and list(im.size)==meta['size'],'atlas shape')
 a=im.getchannel('A');S=meta['frame_size'];pitch=S+meta['padding'];cols=meta['columns']
 for label,idx in meta['states'].items():
  frame_hashes=set()
  for k in range(idx,idx+meta['frame_count']):
   x=k%cols*pitch;y=k//cols*pitch; tile=im.crop((x,y,x+S,y+S)); ck(tile.getchannel('A').getextrema()==(0,255),label)
   frame_hashes.add(hashlib.sha256(tile.tobytes()).hexdigest())
  unique[label]=len(frame_hashes)
 for c in range(1,cols):
  x=c*pitch;gutter.append(a.crop((x-meta['padding'],0,x,im.height)).getextrema())
 for n in range(1,meta['rows']):
  y=n*pitch;gutter.append(a.crop((0,y-meta['padding'],im.width,y)).getextrema())
 ck(all(pair==(0,0) for pair in gutter),'nonempty sampling gutter')
 ck(min(unique.values())>1,'static atlas state')
audio={};audio_root=root/'assets/audio/menu'
for f in sorted(audio_root.glob('*.wav')):
 with wave.open(str(f),'rb') as w:audio[f.stem]=dict(frames=w.getnframes(),hz=w.getframerate(),channels=w.getnchannels(),sha256=hashlib.sha256(f.read_bytes()).hexdigest())
for report in ('normal-720','reduced-2520'):
 found=json.loads((root/f'docs/abnahme/e148/{report}-metrics.json').read_text('utf-8'))['source_sha256']
 ck(all(audio[k]['sha256']==v for k,v in found.items()),f'E148 actual {report} reference no longer matches')
print(json.dumps(dict(git=git('rev-parse','HEAD'),status='pass_static_only',families=families,all_shop_ids=len(keys),atlas=dict(size=meta['size'],fps=meta['fps'],distinct_frames_per_state=unique,transparent_2px_gutters=len(gutter)),menu_audio=audio,previous_capture_ref_wavs_unchanged=True,notes='Asset integrity only. Does not replace genuine current session and process-only loopback.'),indent=2))
