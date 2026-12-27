#!/usr/bin/env python3
"""Verify four interleaved off/on/on/off blocks in each native E172 process.
No network, no synthesized frame or GPU data."""
import csv,math,statistics,hashlib,json,sys
from pathlib import Path
from PIL import Image,ImageChops
root=Path(sys.argv[1])
def summary(v):
    assert all(math.isfinite(x) and x>0 for x in v)
    if not v:return None
    v=sorted(v)
    p=lambda q:v[max(0,math.ceil(q*len(v))-1)]
    return dict(n=len(v),mean=statistics.mean(v),p50=p(.5),p95=p(.95),p99=p(.99))
r={}
for scene,res,count in [('base','1280x720',13),('forest','1280x720',400),('machines','1280x720',110),('base','2520x1080',13)]:
    path=root/(scene+'-cycle-'+res)
    blocks=[]
    baseline=None
    for i,visible in enumerate(('off','on','on','off'),1):
        p=path/f'block-{i:02}-{visible}'
        config=dict(x.split('=',1) for x in (p/'summary.txt').read_text('utf-8-sig').strip().split())
        assert (config['scene'],config['imported'],config['resolution'],config['cycle'],config['block'],config['visible'],config['seed'],config['warmup'],config['vsync'])==(scene,str(count),res,'true',str(i),str(visible=='on').lower(),'172','120','off')
        with (p/'frames.csv').open() as f:raw=list(csv.DictReader(f))
        dt=[float(x['frame_ms']) for x in raw]
        assert len(raw)==int(config['samples']) and [int(x['tick']) for x in raw]==list(range(121,121+len(raw)))
        f=summary(dt)
        for k in ('mean','p50','p95','p99'):assert abs(f[k]-float(config[k+'_ms']))<.003
        assert all(x['network_kind']=='DEMONSTRATION' for x in raw)
        gpu=[float(x['gpu_fresh_graph_ms']) for x in raw if x['gpu_fresh_graph_ms']]
        gs=summary(gpu)
        # Fresh GPU timing may be absent on hardware without timestamp queries; keep null.
        cpu_snap={x['metrics_refresh_s']:x for x in raw}
        def snapshots(name):
            q=[float(x[name]) for x in cpu_snap.values() if x[name]!='']
            assert all(math.isfinite(x) and x>=0 for x in q)
            return statistics.median(q) if q else None
        with Image.open(p/'capture.png') as im:
            x=im.convert('RGB')
            assert x.size==tuple(map(int,res.split('x')))
        if baseline is None:baseline=x
        diff=ImageChops.difference(baseline,x)
        outside=diff.crop((0,0,x.width-345,x.height))
        inside=diff.crop((x.width-345,0,x.width,x.height))
        assert outside.getbbox() is None,(scene,res,i,'camera/world mismatch')
        if visible=='on':assert inside.getbbox() is not None
        elif i==4:assert diff.getbbox() is None,(scene,res,'hide did not restore original frame')
        blocks.append(dict(block=i,visible=visible,frames=f,fresh_gpu=gs,cpu_system_median_pct=snapshots('cpu_system_pct'),cpu_process_median_pct=snapshots('cpu_process_pct'),ram_process_median_gib=snapshots('ram_process_gib'),ram_system_median_pct=snapshots('ram_system_pct'),sha256={name:hashlib.sha256((p/name).read_bytes()).hexdigest() for name in ('frames.csv','summary.txt','capture.png')},_dt=dt,_gpu=gpu))
    def pool(k,ids):
        return summary([x for i in ids for x in blocks[i][k]])
    a,b=pool('_dt',[0,3]),pool('_dt',[1,2])
    ag,bg=pool('_gpu',[0,3]),pool('_gpu',[1,2])
    def delta(x,y):
        if not (x and y):return None
        return {k:dict(delta_ms=round(y[k]-x[k],4),delta_pct=round((y[k]/x[k]-1)*100,3)) for k in ('mean','p50','p95','p99')}
    adj=[delta(blocks[0]['frames'],blocks[1]['frames']),delta(blocks[3]['frames'],blocks[2]['frames'])]
    for x in blocks:del x['_dt'];del x['_gpu']
    r[scene+'-'+res]=dict(blocks=blocks,pooled_frame_ms={'off':a,'on':b,'delta':delta(a,b)},pooled_fresh_gpu_ms={'off':ag,'on':bg,'delta':delta(ag,bg)},adjacent_frame_deltas=adj,identical_world_pixels=True,hide_returns_exact_native_frame=True)
print(json.dumps(dict(runs=r,method="Same-process ABBA, 120 fresh warm-up frames/block, identical scene/seed/camera, fixed frame count. Fresh distinct Bevy GPU timestamps, not display-sample duplicates. Variance due OS and concurrent CPU builds may remain; review adjacent paired deltas. Real GPU timestamp differences are distinct from wall frame time; no GPU utilization claim.",network="simulation; no telemetry"),indent=2))
