#!/usr/bin/env python3
"""Make a silent proof clip from actual native screenshot time stamps, no interpolation."""
import sys,subprocess
from pathlib import Path
p=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();ffmpeg=sys.argv[3]
images=sorted((p/'sequence').glob('*.png'))
assert len(images)>35
times=[int(x.stem.split('-')[-1])/1000 for x in images]
assert all(a<b for a,b in zip(times,times[1:]))
assert not out.exists()
listing=out.with_suffix('.ffconcat')
assert not listing.exists()
with listing.open('w',encoding='utf-8') as f:
 f.write('ffconcat version 1.0\n')
 for i,x in enumerate(images):
  duration=times[i+1]-times[i] if i+1<len(images) else 1/15
  f.write(f"file '{x.as_posix()}'\nduration {duration:.6f}\n")
 f.write(f"file '{images[-1].as_posix()}'\n")
subprocess.run([ffmpeg,'-hide_banner','-loglevel','error','-n','-safe','0','-f','concat','-i',str(listing),'-vf','fps=30,format=yuv420p','-an','-c:v','libx264','-preset','fast','-crf','20','-movflags','+faststart',str(out)],check=True)
print('native images=',len(images),'actual time span=',times[-1]-times[0], 'output=',out)
