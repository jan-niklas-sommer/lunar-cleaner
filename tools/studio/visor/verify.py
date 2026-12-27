#!/usr/bin/env python3
"""Verify E177 native visual witness, measured aim invariance and bounded effects.
Input directory contains native on/off/reduced runs (same fixture). No mocked metrics.
"""
import csv,math,statistics,sys,json,hashlib
from pathlib import Path
from PIL import Image,ImageChops
root=Path(sys.argv[1])
shots=("idle","primary","terminal","frost","burner","explosion","before_vehicle","vehicle_settled","menu_settled","camera_disabled","frost_disabled","final_clear")
shot_times=(.60,1.14,1.72,2.69,3.28,4.18,5.11,5.67,6.79,7.72,8.42,8.96)
def pct(v,q):return sorted(v)[max(0,math.ceil(q*len(v))-1)]
def describe(v):
    assert v and all(math.isfinite(x) and x>0 for x in v)
    return dict(n=len(v),mean=statistics.mean(v),p50=pct(v,.5),p95=pct(v,.95),p99=pct(v,.99))
measure={}
for mode in ('on','off','reduced'):
    folder=root/mode
    with (folder/'samples.csv').open() as f:raw=list(csv.DictReader(f))
    rows=[]
    for r in raw:
        x={k:float(r[k]) for k in ('time_s','frame_ms','frost_alpha','roll_rad','residue_visible','residue_queued','aim_delta','position_delta')}
        x.update({k:r[k] for k in ('context','frost_enabled','camera_enabled','reduced','residue_enabled')})
        x['gpu']=float(r['gpu_fresh_ms']) if r['gpu_fresh_ms'] else None
        rows.append(x)
    assert len(rows)>120 and all(a['time_s']<=b['time_s'] for a,b in zip(rows,rows[1:]))
    assert all(r['aim_delta']<=.000001 and r['position_delta']==0 for r in rows),(mode,'aim changed')
    assert all(0<=r['frost_alpha']<=.90 and abs(r['roll_rad'])<=.014 and 0<=r['residue_visible']<=r['residue_queued']<=6 for r in rows),(mode,'budget')
    select=lambda a,b:[r for r in rows if a<=r['time_s']<=b]
    assert all(r['residue_visible']==0 for r in select(0.,1.53)),(mode,'secondary plume started before primary cleared')
    assert all(r['residue_queued']==0 and r['roll_rad']==0 and r['frost_alpha']<=.005 for r in select(5.62,5.72)+select(6.76,6.89)),(mode,'context not cleared')
    assert all(r['roll_rad']==0 for r in select(7.56,8.19)),(mode,'camera disabled but moved')
    assert all(r['frost_alpha']==0 for r in select(8.23,9.30)),(mode,'frost disabled but visible')
    if mode=='on':
        assert max(r['residue_visible'] for r in select(1.59,2.01))>0,'terminal residue absent'
        assert max(r['frost_alpha'] for r in select(2.40,2.85))>.15,'frost absent'
        assert max(r['frost_alpha'] for r in select(3.60,3.95))<.055,'burner did not clear condensation'
        assert max(abs(r['roll_rad']) for r in select(4.14,4.35))>.001,'explosion camera response absent'
        assert max(r['frost_alpha'] for r in select(7.69,7.84))>.05,'camera option suppressed frost'
        assert max(abs(r['roll_rad']) for r in select(8.36,8.54))>.001,'frost option suppressed camera'
    else:
        assert all(r['roll_rad']==0 for r in rows),(mode,'reduced or disabled motion')
        if mode=='off': assert all(r['frost_alpha']==0 and r['residue_visible']==0 and r['residue_queued']==0 for r in rows)
        else:
            assert max(r['residue_visible'] for r in rows)<=1
            assert max(r['frost_alpha'] for r in rows)>0
    wh=None;reticle_hashes={};hashes={}
    for n in shots:
        p=folder/f'{n}.png'
        with Image.open(p) as im:
            im.load()
            if wh is None:wh=im.size
            assert im.size==wh
            x=im.width//2;y=im.height//2
            # Exact target markers, not background between them.
            rgb=im.convert("RGB")
            pix=[rgb.getpixel((x-6,y)),rgb.getpixel((x+5,y)),rgb.getpixel((x,y-6)),rgb.getpixel((x,y+5))]
            reticle_hashes[n]=pix
        hashes[p.name]=hashlib.sha256(p.read_bytes()).hexdigest()
    # Valid reticle marker color at native center crossbars, stable across the trajectory.
    expected=reticle_hashes['idle']
    assert all((g>180 and b>150 and r<150) for r,g,b in expected),(mode,expected)
    assert all(pix==expected for pix in reticle_hashes.values()),(mode,'reticle changed')
    # Exclude screenshot-adjacent samples and final write interval from performance.
    eligible=[r for r in rows if .3<r['time_s']<9.0 and all(abs(r['time_s']-t)>.12 for t in shot_times)]
    frame=describe([r['frame_ms'] for r in eligible])
    gpu_values=[r['gpu'] for r in eligible if r['gpu'] is not None]
    measure[mode]=dict(resolution=wh,frames_total=len(rows),frame_ms=frame,gpu_graph_ms=describe(gpu_values) if gpu_values else None,max_residue=int(max(r['residue_visible'] for r in rows)),max_queued=int(max(r['residue_queued'] for r in rows)),max_frost=max(r['frost_alpha'] for r in rows),peak_roll_rad=max(abs(r['roll_rad']) for r in rows),max_aim_delta=max(r['aim_delta'] for r in rows),position_delta=max(r['position_delta'] for r in rows),reticle_rgb=expected,screenshot_hashes=hashes,csv_sha=hashlib.sha256((folder/'samples.csv').read_bytes()).hexdigest())
# A cold-first terminal cloud is genuinely rendered, not merely a visible state.
for shot in ('terminal','frost'):
 with Image.open(root/'on'/f'{shot}.png') as a,Image.open(root/'off'/f'{shot}.png') as b:
    w,h=a.size;diff=ImageChops.difference(a.convert('RGB'),b.convert('RGB')).crop((w*3//10,h*24//100,w*7//10,h*65//100))
    hist=diff.histogram()
    changed=sum(sum(hist[ch*256+6:(ch+1)*256]) for ch in range(3))
    assert changed>300,(shot,'no observable terminal vapor on the actual framebuffer')
    measure['on'][shot+'_center_changed_channels_gt5']=changed
# No invisible prewarm artifact in idle and visible edge crystals at the same native camera.
def diff_box(a,b,region=None):
 with Image.open(a) as x,Image.open(b) as y:
    delta=ImageChops.difference(x.convert('RGB'),y.convert('RGB'))
    if region:delta=delta.crop(region)
    hist=delta.histogram()
    return delta.getbbox(),sum(sum(hist[c*256+6:(c+1)*256]) for c in range(3))
assert diff_box(root/'on'/'idle.png',root/'off'/'idle.png')[0] is None,'visible prewarm artifact'
for mode in ('on','reduced'):
    w,h=measure[mode]['resolution'];region=(w-round(h*.36),0,w,round(h*.36))
    _,changed=diff_box(root/mode/'frost.png',root/'off'/'frost.png',region)
    assert changed>300,(mode,'frost not visible in optical edge')
    measure[mode]['frost_edge_changed_channels_gt5']=changed
assert measure['on']['frost_edge_changed_channels_gt5']>measure['reduced']['frost_edge_changed_channels_gt5']
if (root/'uw'/'frost.png').exists():
    u=root/'uw'
    for n in ('idle','terminal','frost','burner','vehicle_settled'):
        with Image.open(u/f'{n}.png') as im:
            assert im.size==(2520,1080)
            x,y=1260,540
            assert [im.convert('RGB').getpixel((x+dx,y+dy)) for dx,dy in [(-6,0),(5,0),(0,-6),(0,5)]]==[tuple(p) for p in measure['on']['reticle_rgb']]
    _,changed=diff_box(u/'frost.png',u/'idle.png',(2520-340,0,2520,340))
    assert changed>300
    measure['uw']=dict(resolution=[2520,1080],frost_edge_changed_channels_gt5=changed,reticle_rgb=measure['on']['reticle_rgb'])
assert measure['on']['resolution']==measure['off']['resolution']==measure['reduced']['resolution']
assert measure['on']['reticle_rgb']==measure['off']['reticle_rgb']==measure['reduced']['reticle_rgb']
print(json.dumps(dict(runs=measure,method="Native Bevy. The same read-only scene and confirmed event fixture in each mode. Raw E172 Real frame times and distinct GPU timestamp observations; GPU absent remains null. Screenshot windows excluded. No authoritative camera writes, network, gameplay or audio generated."),indent=2))
