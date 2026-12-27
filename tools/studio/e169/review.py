"""E169 CPU-only proof archiver; no game launch or render of fabricated imagery."""
import argparse, csv, hashlib, json, statistics, subprocess
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def read(path):
    with Image.open(path) as im:
        im.load()
        assert im.size == (1280,720), (path,im.size)
        return np.asarray(im.convert('RGB'),dtype=np.int16)

def pair(a,b,region=None):
    if region:
        x0,y0,x1,y1=region
        a,b=a[y0:y1,x0:x1],b[y0:y1,x0:x1]
    d=np.abs(a-b)
    return dict(rgb_mean_abs=round(float(d.mean()),6),
                max_channel=int(d.max()), changed_fraction=round(float(np.any(d!=0,axis=2).mean()),6))

def main():
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--raw',required=True,type=Path)
    p.add_argument('--archive',required=True,type=Path)
    p.add_argument('--ffmpeg',required=True,type=Path)
    args=p.parse_args()
    base=args.raw.resolve(strict=True)
    dst=args.archive.resolve()
    ff=args.ffmpeg.resolve(strict=True)
    assert dst!=base and not dst.exists()
    with (base/'samples.csv').open(encoding='utf8') as f: samples=list(csv.DictReader(f))
    names=['off-before']+[f'{site}-{n:02}' for site in ('eq','pole') for n in range(49)]+[f'pan-{n:02}' for n in range(25)]+['reduced-a','reduced-b','off-after']
    assert [s['name'] for s in samples if not s['name'].startswith('perf-')]==names
    files=[base/(n+'.png') for n in names]
    assert all(f.is_file() for f in files)
    ready=json.loads((base/'ready.json').read_text(encoding='utf8'))
    assert ready['model_instances']==17 and ready['accepted_captures']==127
    # Native observer already rejects blank render prep. Recheck saved PNGs
    # independently: ensure the known fixture actually contains foreground
    # pixels and every ON panorama contains visible sky, not a clear color.
    for n in names:
        a=read(base/(n+'.png'))
        ground=a[np.ix_(list(range(575,710,11)),list(range(80,1200,29)))]
        top_sample=a[np.ix_(list(range(15,280,13)),list(range(40,1240,47)))]
        assert int((ground.max(axis=(0,1))-ground.min(axis=(0,1))).max())>=15,n
        if not n.startswith('off-'):
            assert int((top_sample.max(axis=(0,1))-top_sample.min(axis=(0,1))).max())>=12,n
    metrics={'source_png_sha256':{f.name:sha(f) for f in files},'image_dimensions':[1280,720],'ready':ready}
    top=(350,28,930,155)
    def png(n):return read(base/(n+'.png'))
    for a,b in [('off-before','off-after'),('reduced-a','reduced-b'),('eq-00','eq-48'),('pole-00','pole-48'),('pan-00','pan-24')]:
        metrics[a+'--'+b]=pair(png(a),png(b))
    for site,steps in [('eq',49),('pole',49),('pan',25)]:
        diffs=[]
        previous=None
        for n in range(steps):
            image=png(f'{site}-{n:02}')
            if previous is not None:
                diffs.append(pair(previous,image,top)['rgb_mean_abs'])
            previous=image
        metrics[site+'-top-center-step-mae']={'max':max(diffs),'median':statistics.median(diffs),'values':diffs}
    night,noon=png('eq-00'),png('eq-24')
    metrics['equator-night--noon-top-center']=pair(night,noon,top)
    metrics['top-center-noon_rgb_mean']=noon[28:155,350:930].mean(axis=(0,1)).tolist()
    metrics['top-center-night_rgb_mean']=night[28:155,350:930].mean(axis=(0,1)).tolist()
    metrics['performance']={k:json.loads((base/(k+'.json')).read_text()) for k in ('perf-off','perf-on','perf-off-replay')}
    # Exact conditions should be essentially screen-identical. Tiny renderer
    # rounding/ambient timing variance is quantified instead of concealed.
    metrics['thresholds']={
        'off_visual_equal':metrics['off-before--off-after']['rgb_mean_abs']<0.25,
        'reduced_visual_equal':metrics['reduced-a--reduced-b']['rgb_mean_abs']<0.25,
        'cyclic_eq_equal':metrics['eq-00--eq-48']['rgb_mean_abs']<0.25,
        'cyclic_pole_equal':metrics['pole-00--pole-48']['rgb_mean_abs']<0.25,
        'pan_wrap_equal':metrics['pan-00--pan-24']['rgb_mean_abs']<0.25,
        'day_night_visible':metrics['equator-night--noon-top-center']['rgb_mean_abs']>15.,
    }
    dst.mkdir(parents=False,exist_ok=False)
    (dst/'metrics.json').write_text(json.dumps(metrics,indent=2)+'\n',encoding='utf-8')
    (dst/'samples.csv').write_bytes((base/'samples.csv').read_bytes())
    (dst/'ready.json').write_bytes((base/'ready.json').read_bytes())
    # Compact true-native JPGs plus actual sample sequences; no image interpolation.
    reps=['off-before','off-after','eq-00','eq-12','eq-16','eq-24','eq-35','eq-39',
          'pole-00','pole-12','pole-24','pole-36','pole-48','pan-00','pan-06','pan-12','pan-18','pan-24',
          'reduced-a','reduced-b']
    for n in reps:
        with Image.open(base/(n+'.png')) as im:
            im.convert('RGB').save(dst/(n+'.jpg'),quality=94,subsampling=0,optimize=True)
    for site in ('eq','pole','pan'):
        # Cyclic deterministic samples at 12 FPS for review; not realtime
        # weather speed or a recording of wall-clock frame times.
        cmd=[str(ff),'-v','error','-y','-framerate','12','-start_number','0',
             '-i',str(base/(site+'-%02d.png')),'-c:v','libx264','-preset','medium',
             '-crf','19','-pix_fmt','yuv420p',str(dst/(site+'.mp4'))]
        subprocess.run(cmd,check=True)
        subprocess.run([str(ff),'-v','error','-i',str(dst/(site+'.mp4')),'-f','null','NUL'],check=True)
    panel=['off-before','eq-00','eq-12','eq-16','eq-24','eq-35','eq-39','pole-00',
           'pole-12','pole-24','pole-36','pan-06']
    canvas=Image.new('RGB',(960,4*202),(20,28,42))
    draw=ImageDraw.Draw(canvas)
    for j,n in enumerate(panel):
        x=j%3*320;y=j//3*202
        with Image.open(base/(n+'.png')) as im:
            canvas.paste(im.convert('RGB').resize((320,180),Image.Resampling.LANCZOS),(x,y))
        draw.text((x+8,y+183),n,fill='white')
    canvas.save(dst/'contact.jpg',quality=93,subsampling=0)
    print(json.dumps({k:v for k,v in metrics.items() if k!='source_png_sha256'},indent=2))
    if not all(metrics['thresholds'].values()):
        raise SystemExit('An image threshold failed; inspect and fix before acceptance.')

if __name__=='__main__':main()
