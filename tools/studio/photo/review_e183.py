"""Verify E183 native photo-mode captures and encode real-time silent proof videos.
No synthetic frames. A fixed-rate timeline repeats the nearest recorded frame.
Example: python tools/studio/photo/review_e183.py --raw-root C:/dev/eisplanet-graphics-target --run r3 --exe ... --ffmpeg ... --archive docs/studio/e183/proof-r3
"""
from pathlib import Path
import argparse, hashlib, json, re, shutil, subprocess
import numpy as np
from PIL import Image, ImageStat

def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def rgb(path): return np.array(Image.open(path).convert('RGB'))
def mae(a,b): return float(np.abs(a.astype(np.int16)-b.astype(np.int16)).mean())
def changed(a,b): return float(np.any(a!=b,axis=2).mean())
def magenta(a):
    a=a.astype(np.int16)
    return int(((a[:,:,0]-a[:,:,1]>60)&(a[:,:,2]-a[:,:,1]>40)&(a[:,:,0]>150)).sum())

def main():
    p=argparse.ArgumentParser();p.add_argument('--raw-root',required=True,type=Path);p.add_argument('--run',default='r3');p.add_argument('--exe',required=True,type=Path);p.add_argument('--ffmpeg',required=True,type=Path);p.add_argument('--archive',required=True,type=Path);args=p.parse_args()
    root=args.raw_root.resolve(strict=True);exe=args.exe.resolve(strict=True);ff=args.ffmpeg.resolve(strict=True);archive=args.archive.resolve();
    if archive.exists(): raise ValueError(f'New proof directory required: {archive}')
    prep=root/'prep-e183';runs={};sources={}
    for mode,dims in [('compact',(1280,720)),('wide',(2520,1080))]:
        raw=root/f'proof-e183-{args.run}-{mode}';log=(prep/f'native-{args.run}-{mode}.log').read_text('utf8');err=(prep/f'native-{args.run}-{mode}.err').read_text('utf8');
        assert re.search(r'E183 PROOF PASS frames=\d+ exact=%dx%d shot=1 denied=1 restored=true'%dims,log)
        assert 'CAPTURE denied Unknown active=false (no write)' in log and 'restore_camera=true' in log and 'unchanged_player=true' in log and 'guest_moved=true' in log
        assert 'panicked' not in err and 'PROOF FAIL' not in err and 'ShaderError' not in err
        rows=re.findall(r'^E183 FRAME (\d+) t=(\d+\.\d+) (\S+)$',log,re.M)
        assert len(rows)>=50 and len(rows)==len(list(raw.glob('frame-*.png')))
        times=[float(row[1]) for row in rows];assert times==sorted(times) and times[-1]>6.2
        frames=[]
        for i,(index,t,state) in enumerate(rows):
            assert int(index)==i
            path=raw/f'frame-{int(index):03d}.png';im=Image.open(path).convert('RGB');assert im.size==dims and sum(ImageStat.Stat(im).stddev)>35,(mode,path)
            frames.append({'file':path.name,'sha256':sha(path),'time_s':float(t),'state':state})
        photo=raw/'photo-001'/'photo.png';assert Image.open(photo).size==dims and len(list(raw.glob('photo-*/photo.png')))==1
        def image(i):return rgb(raw/f'frame-{i:03d}.png')
        # Find representative native states by actual timestamps rather than guessed frame number.
        nearest=lambda x,state:min((i for i,f in enumerate(frames) if f['state']==state),key=lambda i:abs(frames[i]['time_s']-x))
        sel={'before':nearest(.1,'game'),'entry':nearest(1.2,'photo-controls'),'framed':nearest(2.58,'photo-controls'),'clean':nearest(3.77,'photo-clean'),'saved':nearest(4.62,'photo-controls'),'after':nearest(6.0,'game')}
        a,b,c,d=image(sel['before']),image(sel['after']),image(sel['clean']),rgb(photo)
        before_after=mae(a,b);clean_photo=mae(c,d);ma=[magenta(x) for x in [a,c,d]]
        assert changed(a,b)<0.02 and before_after<1.0,(mode,before_after)
        assert clean_photo<1.0,(mode,clean_photo)
        assert ma[0]>100 and ma[1]==0 and ma[2]==0,(mode,ma)
        t=re.search(r'world_ticks_before=(\d+) after=(\d+)',log);assert t and int(t.group(2))>int(t.group(1))
        runs[mode]={'native_dimensions':dims,'frames':frames,'raw_pngs':len(frames),'photo_sha256':sha(photo),'selection':sel,'before_after_rgb_mae_255':before_after,'before_after_changed_fraction':changed(a,b),'clean_vs_photo_rgb_mae_255':clean_photo,'synthetic_magenta_signature_pixels_before_clean_photo':ma,'world_ticks_before':int(t.group(1)),'world_ticks_after':int(t.group(2))}
        sources[mode]=(raw,photo,log,frames,sel)
    archive.mkdir(parents=True)
    for mode,(raw,photo,log,frames,sel) in sources.items():
        dest=archive/mode;dest.mkdir();shutil.copyfile(photo,dest/'photo.png');assert sha(photo)==sha(dest/'photo.png')
        for name,i in sel.items():Image.open(raw/f'frame-{i:03d}.png').convert('RGB').save(dest/f'{name}.jpg',quality=92,subsampling=0)
        (dest/'native-route.txt').write_text('\n'.join(x for x in log.splitlines() if x.startswith('E183 '))+'\n',encoding='utf8')
        times=[f['time_s'] for f in frames];concat=dest/'capture-times.txt'
        lines=['ffconcat version 1.0']
        for i,f in enumerate(frames):
            lines.append(f"file '{(raw/f['file']).as_posix()}'")
            lines.append(f'duration {max(.001,(times[i+1] if i+1<len(times) else 6.5)-times[i]):.5f}')
        lines.append(f"file '{(raw/frames[-1]['file']).as_posix()}'")
        concat.write_text('\n'.join(lines)+'\n',encoding='utf8');movie=dest/'route.mp4'
        subprocess.run([str(ff),'-hide_banner','-loglevel','error','-f','concat','-safe','0','-i',str(concat),'-t','6.5','-vf','fps=30','-an','-c:v','libx264','-preset','medium','-crf','22','-threads','4','-pix_fmt','yuv420p','-movflags','+faststart',str(movie)],check=True)
        decode=subprocess.run([str(ff),'-v','error','-i',str(movie),'-f','null','NUL'],check=True,capture_output=True,text=True);assert not decode.stderr
        # No private local absolute paths in repo: durations and original hashes are in manifest.
        concat.unlink();runs[mode]['route_sha256']=sha(movie);runs[mode]['route_bytes']=movie.stat().st_size
    (archive/'manifest.json').write_text(json.dumps({'binary_sha256':sha(exe),'native_modes':runs,'clip':'6.5s, 30 fps, H.264, no music/audio, actual native snapshots with measured durations, no interpolation','qa':'synthetic marker color gate + visual inspection; not generic secret detection'},indent=2)+'\n',encoding='utf8')
    print(json.dumps({m:{k:v for k,v in run.items() if k!='frames'} for m,run in runs.items()},indent=2))
if __name__=='__main__':main()