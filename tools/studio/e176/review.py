"""CPU-only E176 native proof archiver; no fake or interpolated motion."""
import argparse,csv,hashlib,json,statistics,subprocess
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def read(p):
    with Image.open(p) as im:
        im.load(); assert im.size==(1280,720),p
        return np.asarray(im.convert('RGB'),dtype=np.int16)
def metric(a,b):
    d=np.abs(a-b)
    return dict(rgb_mean_abs=round(float(d.mean()),6),max_channel=int(d.max()),changed_fraction=round(float(np.any(d!=0,axis=2).mean()),6))
def main():
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--raw',required=True,type=Path);p.add_argument('--archive',required=True,type=Path)
    p.add_argument('--ffmpeg',required=True,type=Path);a=p.parse_args()
    base=a.raw.resolve(strict=True);dst=a.archive.resolve();ff=a.ffmpeg.resolve(strict=True)
    assert dst!=base and not dst.exists()
    ready=json.loads((base/'ready.json').read_text(encoding='utf8'))
    assert ready['ready_models']==ready['expected_models'] and ready['ready_models']>100
    with (base/'samples.csv').open(encoding='utf8') as f: rows={r['name']:r for r in csv.DictReader(f)}
    names=['off-before','ground-only','volume-only','low-mixed','high-mixed','snow-only','ice-rain-only','flash-none','flash-visible','flash-reduced','still-a','still-b','outside-shelter','inside-off','inside-on']+[f'flight-{i:03}' for i in range(73)]+['off-after']
    assert list(rows)==names and ready['accepted']==len(names)==89
    metrics={'ready':ready,'png_sha256':{},'semantic':{}}
    for n,r in rows.items():
        path=base/(n+'.png');img=read(path);metrics['png_sha256'][path.name]=sha(path)
        # Native content gate is also independently checked here.
        sample=img[35:-35:19,45:-45:31]
        assert int((sample.max(axis=(0,1))-sample.min(axis=(0,1))).max())>27,n
        low=r['quality']=='GroundLow'; caps=(280,220) if low else (900,650)
        ss,rr=int(r['snow_quads']),int(r['rain_quads'])
        assert ss<=caps[0] and rr<=caps[1],n
        assert int(r['steps']) in (0,10,32) and int(r['volumes']) in (0,1),n
        if r['enabled']=='false' or r['exterior']=='false':
            assert ss==rr==int(r['volumes'])==float(r['effective_flash'])==0,n
        if r['precip']=='false':assert ss==rr==0,n
        if r['reduce_flash']=='true':assert float(r['effective_flash'])==0.,n
    for name in ['ground-only','volume-only','low-mixed','high-mixed','snow-only','ice-rain-only','outside-shelter']:
        metrics['semantic'][name]={k:rows[name][k] for k in ('volumes','steps','snow_quads','rain_quads','shelter_excluded','effective_flash')}
    assert int(rows['ground-only']['steps'])==10 and int(rows['volume-only']['steps'])==32
    assert int(rows['snow-only']['snow_quads'])>100 and int(rows['snow-only']['rain_quads'])==0
    assert int(rows['ice-rain-only']['rain_quads'])>100 and int(rows['ice-rain-only']['snow_quads'])==0
    assert int(rows['outside-shelter']['shelter_excluded'])>0
    alt=[float(rows[f'flight-{i:03}']['alt_m']) for i in range(73)]
    assert alt[0]==16. and alt[-1]==0. and all(a>=b for a,b in zip(alt,alt[1:]))
    metrics['flight']={'samples':len(alt),'start_altitude_m':alt[0],'end_altitude_m':alt[-1],
         'ground_contact_first_sample':next(i for i,v in enumerate(alt) if v==0.),
         'initial_fog':float(rows['flight-000']['fog']),'final_fog':float(rows['flight-072']['fog'])}
    comparisons={}
    for x,y in [('off-before','off-after'),('inside-off','inside-on'),('flash-none','flash-reduced'),('flash-none','flash-visible'),('still-a','still-b'),('ground-only','volume-only'),('low-mixed','ground-only'),('high-mixed','volume-only')]:
        comparisons[x+'--'+y]=metric(read(base/(x+'.png')),read(base/(y+'.png')))
    metrics['comparisons']=comparisons
    keys=['perf-off','perf-low','perf-high','perf-low-replay','perf-high-replay']
    metrics['performance']={k:json.loads((base/(k+'.json')).read_text()) for k in keys}
    gpu=metrics['performance']
    passes={k:comparisons[k]['rgb_mean_abs']<0.25 for k in ('off-before--off-after','inside-off--inside-on','flash-none--flash-reduced','still-a--still-b')}
    passes.update({
        'flash_visible_bounded':0.30<comparisons['flash-none--flash-visible']['rgb_mean_abs']<18 and comparisons['flash-none--flash-visible']['max_channel']<48,
        'fog_profiles_visible':comparisons['ground-only--volume-only']['rgb_mean_abs']>2.,
        'both_precip_native':comparisons['high-mixed--volume-only']['changed_fraction']>0.001 and comparisons['low-mixed--ground-only']['changed_fraction']>0.0004,
        'gpu_total_actually_measured':all(r['gpu_samples']>=80 and r['gpu_p50_ms']>0 for r in gpu.values()),
        'gpu_fog_quality_cost':all(gpu['perf-low'+suffix]['fog_gpu_samples']>=60 and gpu['perf-high'+suffix]['fog_gpu_samples']>=60 and gpu['perf-low'+suffix]['fog_gpu_p50_ms']<gpu['perf-high'+suffix]['fog_gpu_p50_ms'] for suffix in ('','-replay')),
    })
    metrics['passes']=passes
    dst.mkdir(parents=False,exist_ok=False)
    (dst/'metrics.json').write_text(json.dumps(metrics,indent=2)+'\n',encoding='utf8')
    for f in ['ready.json','samples.csv']+[(k+'.json') for k in keys]:
        (dst/f).write_bytes((base/f).read_bytes())
    reps=['off-before','off-after','ground-only','volume-only','low-mixed','high-mixed','snow-only','ice-rain-only','flash-none','flash-visible','flash-reduced','still-a','still-b','outside-shelter','inside-off','inside-on','flight-000','flight-018','flight-036','flight-048','flight-057','flight-072']
    for n in reps:
        with Image.open(base/(n+'.png')) as im:im.convert('RGB').save(dst/(n+'.jpg'),quality=94,subsampling=0,optimize=True)
    subprocess.run([str(ff),'-v','error','-y','-threads','2','-framerate','12','-start_number','0','-i',str(base/'flight-%03d.png'),'-c:v','libx264','-preset','medium','-crf','19','-pix_fmt','yuv420p',str(dst/'flight.mp4')],check=True)
    subprocess.run([str(ff),'-v','error','-threads','2','-i',str(dst/'flight.mp4'),'-f','null','NUL'],check=True)
    panel=['off-before','ground-only','volume-only','low-mixed','high-mixed','snow-only','ice-rain-only','flash-visible','inside-on','flight-000','flight-036','flight-057']
    canvas=Image.new('RGB',(960,808),(22,28,40));draw=ImageDraw.Draw(canvas)
    for i,n in enumerate(panel):
        x=i%3*320;y=i//3*202
        with Image.open(base/(n+'.png')) as im:canvas.paste(im.convert('RGB').resize((320,180),Image.Resampling.LANCZOS),(x,y))
        draw.text((x+8,y+183),n,fill='white')
    canvas.save(dst/'contact.jpg',quality=93,subsampling=0)
    print(json.dumps({k:v for k,v in metrics.items() if k not in ('png_sha256','performance')},indent=2))
    if not all(passes.values()):raise SystemExit('E176 objective checks not ready; inspect, fix and re-run')
if __name__=='__main__':main()
