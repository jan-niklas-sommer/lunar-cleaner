#!/usr/bin/env python3
"""Verify local E172 raw measurements and paired native captures. No recording or network.
Usage: python tools/studio/metrics/verify.py docs/studio/e172/proof
"""
import csv,json,math,statistics,sys,hashlib
from pathlib import Path
from PIL import Image,ImageChops
root=Path(sys.argv[1])
def pct(x,q):
    return sorted(x)[max(0,math.ceil(q*len(x))-1)]
def measure(x):
    return dict(n=len(x),mean_ms=statistics.mean(x),p50_ms=pct(x,.5),p95_ms=pct(x,.95),p99_ms=pct(x,.99))
runs={}
for p in root.iterdir():
    if not p.is_dir() or not (p/'frames.csv').exists():continue
    values={k:v for k,v in (i.split('=',1) for i in (p/'summary.txt').read_text('utf-8-sig').strip().split())}
    with (p/'frames.csv').open() as f: rows=list(csv.DictReader(f))
    raw=[float(r['frame_ms']) for r in rows];assert len(rows)==int(values['samples']) and all(math.isfinite(x) and x>0 for x in raw),p
    assert len({int(r['tick']) for r in rows})==len(rows)
    summary=measure(raw)
    for k in ('mean_ms','p50_ms','p95_ms','p99_ms'): assert abs(summary[k]-float(values[k]))<0.003,(p,k)
    assert all(r['network_kind']=='DEMONSTRATION' for r in rows)
    # A shared rolling snapshot refresh is not a new independent GPU timestamp.
    # De-duplicate snapshot refresh time and ignore missing values; do not infer utilization.
    snapshots={r['metrics_refresh_s']:r for r in rows}
    def source(name):
        xs=[float(r[name]) for r in snapshots.values() if r[name]!='']
        assert all(math.isfinite(x) and x>=0 for x in xs)
        return None if not xs else dict(n_snapshot_updates=len(xs),median=statistics.median(xs),minimum=min(xs),maximum=max(xs))
    with Image.open(p/'capture.png') as im:
        im.verify();assert im.size==tuple(map(int,values['resolution'].split('x'))),(p,im.size)
    m=dict(config=values,frame_times=summary,sources=dict(gpu_render_ms=source('gpu_render_ms'),cpu_system_percent=source('cpu_system_pct'),cpu_process_percent=source('cpu_process_pct'),ram_process_gib=source('ram_process_gib'),ram_system_percent=source('ram_system_pct')),sha256={name:hashlib.sha256((p/name).read_bytes()).hexdigest() for name in ('frames.csv','summary.txt','capture.png')})
    runs[p.name]=m
pairs={}
paired_image_comparison={}
for scene in ('base','forest','machines'):
    options=sorted({m['config']['resolution'] for m in runs.values() if m['config']['scene']==scene})
    for res in options:
        matches={m['config']['visible']:m for m in runs.values() if m['config']['scene']==scene and m['config']['resolution']==res}
        if 'true' not in matches or 'false' not in matches:continue
        on,off=matches['true'],matches['false']
        for k in ('imported','seed','warmup','samples','vsync'):assert on['config'][k]==off['config'][k],(scene,res,k)
        a,b=on['frame_times'],off['frame_times']
        pairs[f'{scene}-{res}']={k:round((a[k]/b[k]-1)*100,3) for k in ('mean_ms','p50_ms','p95_ms','p99_ms')}
        on_path=next(root/k/'capture.png' for k,m in runs.items() if m is on)
        off_path=next(root/k/'capture.png' for k,m in runs.items() if m is off)
        with Image.open(on_path) as x,Image.open(off_path) as y:
            diff=ImageChops.difference(x.convert('RGB'),y.convert('RGB'))
            # 320 native pixel panel + 12 margin, exclude 345 px and verify identical scene.
            outside=diff.crop((0,0,x.width-345,x.height))
            inside=diff.crop((x.width-345,0,x.width,x.height))
            hist=outside.histogram()
            pixels=outside.width*outside.height
            bad=sum(sum(hist[ch*256+3:(ch+1)*256]) for ch in range(3))
            assert bad/(3*pixels)<0.0005,(scene,res,'different scene outside panel')
            assert inside.getbbox() is not None,(scene,res,'panel not visibly toggled')
            paired_image_comparison[f'{scene}-{res}']=dict(identical_rgb_outside_panel=outside.getbbox() is None,changed_channel_fraction_above_2=bad/(3*pixels),panel_difference_bbox=inside.getbbox())

assert all(f'{s}-1280x720' in pairs for s in ('base','forest','machines')),pairs
print(json.dumps(dict(runs=runs,paired_delta_percent_on_minus_off=pairs,paired_image_comparison=paired_image_comparison,method="Same binary, scene import count, seed, fixed-frame camera, warmup and count; captures excluded from measurements. Snapshot sources de-duplicated by display refresh; not GPU utilization or simulation load.",network="simulation only; no telemetry"),indent=2))
