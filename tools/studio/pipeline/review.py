"""E188 offline comparison of two complete native pipeline runs; compact proof."""
import argparse,hashlib,json,re,shutil
from pathlib import Path
from PIL import Image,ImageChops,ImageStat,ImageDraw
from pipeline import load,dump,verify_prepared
from glb_manifest import digest


def native_hashes(root):return {p.relative_to(root/'native').as_posix():digest(p) for p in (root/'native').rglob('*.png')}

def captures(root,folder):
    p=root/'native'/f'{folder}.log';txt=p.read_text(encoding='utf-8',errors='replace')
    records=[s for s in txt.splitlines() if s.startswith('E175 capture ')]
    if not records or 'E175 native capture complete:' not in txt:raise ValueError(f'Native viewer not complete: {folder}')
    return records

def pixel_change(a,b):
    aa=Image.open(a).convert('RGB');bb=Image.open(b).convert('RGB')
    if aa.size!=bb.size:raise ValueError('Different native dimensions')
    d=ImageChops.difference(aa,bb)
    return {'size':list(d.size),'changed_pixels':sum(any(x) for x in d.get_flattened_data()),'diff_bbox':d.getbbox(),'mean_absolute_rgb_8bit':ImageStat.Stat(d).mean}

def row_board(rows,target,size=(640,360)):
    w,h=size;cols=max(len(row) for row in rows);board=Image.new('RGB',(cols*w,len(rows)*(h+22)),(17,29,39));d=ImageDraw.Draw(board)
    for i,row in enumerate(rows):
        for j,(label,path,crop) in enumerate(row):
            with Image.open(path) as im:
                im=im.convert('RGB')
                if crop:im=im.crop(crop)
                im=im.resize(size,Image.Resampling.LANCZOS);board.paste(im,(j*w,i*(h+22)+22))
            d.text((j*w+8,i*(h+22)+5),label,fill=(229,242,249))
    board.save(target,quality=90,method=5)


def motion(native,target):
    images=sorted(native.glob('sweep-*.png'));steps=[int(re.match(r'sweep-(\d+)',p.name)[1]) for p in images]
    if steps[0]!=0 or steps[-1]!=88:raise ValueError('Incomplete real sweep')
    frames=[]
    for p in images:
        with Image.open(p) as im:frames.append(im.convert('RGB').resize((720,496),Image.Resampling.LANCZOS))
    durations=[50*(b-a) for a,b in zip(steps,steps[1:]+[89])]
    frames[0].save(target,save_all=True,append_images=frames[1:],duration=durations,loop=0,quality=80,method=5)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--a',type=Path,required=True);p.add_argument('--b',type=Path,required=True);p.add_argument('--dest',type=Path,required=True);args=p.parse_args();a=args.a.resolve();b=args.b.resolve();out=args.dest.resolve()
    pa=verify_prepared(a);pb=verify_prepared(b);fa=load(a/'final.json');fb=load(b/'final.json')
    if pa!=pb or fa!=fb:raise ValueError('Fresh-run input/export/LOD/cost mismatch')
    ah=native_hashes(a);bh=native_hashes(b)
    if ah.keys()!=bh.keys() or len(ah)!=99:raise ValueError('Native frame inventory mismatch')
    camera={};summary={};groups={};lod={}
    for r in (a,b):
        cam={k:captures(r,k) for k in ('source-vehicle','runtime-vehicle','source-forest','runtime-forest','final-forest')}
        if cam['source-vehicle']!=cam['runtime-vehicle'] or not(cam['source-forest']==cam['runtime-forest']==cam['final-forest']):raise ValueError('Before/after camera mismatch')
        camera[r.name]=cam
        group={k:next(s for s in (r/'native'/f'{k}.log').read_text(encoding='utf-8',errors='replace').splitlines() if s.startswith('E175 E168 ')) for k in ('source-forest','runtime-forest','final-forest')}
        if not all('111 anchors' in s for s in group.values()) or '87216 source triangles' not in group['final-forest']:raise ValueError('Actual native group did not use corrected LOD')
        groups[r.name]=group
        lod[r.name]={k:[line for line in (r/'native'/f'lod-{k}.log').read_text(encoding='utf-8',errors='replace').splitlines() if line.startswith(('E174_SWITCH','E174_NATIVE_PASS'))] for k in ('vehicle','tree')}
        if not any('switches=4 images=36 seat_error=0e0' in s for s in lod[r.name]['vehicle']) or not any('switches=2 images=34' in s for s in lod[r.name]['tree']):raise ValueError('LOD sweep missing')
        pack=load(r/'package-lint.json')
        if pack['packaged']!=3 or not pack['all_static_pass'] or not all(v['static_pass'] and not v['anchor_issues'] for v in pack['reports']):raise ValueError('Curated package static check failed')
        f0=r/'native/source-forest/00-forest-hero.png';f1=r/'native/runtime-forest/00-forest-hero.png';f2=r/'native/final-forest/00-forest-hero.png'
        summary[r.name]={'source_vs_rejected_group':pixel_change(f0,f1),'source_vs_curated_group':pixel_change(f0,f2),'source_vs_runtime_vehicle':{x.name:pixel_change(x,r/'native/runtime-vehicle'/x.name) for x in sorted((r/'native/source-vehicle').glob('*.png'))},'package_static_pass':pack['packaged']}
    if camera[a.name]!=camera[b.name] or groups[a.name]!=groups[b.name] or lod[a.name]!=lod[b.name]:raise ValueError('Native repeated camera or route mismatch')
    va=load(a/'native/viewer-binaries.json');vb=load(b/'native/viewer-binaries.json')
    if va!=vb:raise ValueError('Native viewer binary mismatch')
    out.mkdir(parents=True,exist_ok=False)
    dump(out/'prepare.json',pa);dump(out/'final.json',fa)
    report={'schema_version':1,'complete_fresh_runs':[a.name,b.name],'prepare_equal':True,'prepare_file_sha256':[digest(a/'prepare.json'),digest(b/'prepare.json')], 'final_equal':True,'final_file_sha256':[digest(a/'final.json'),digest(b/'final.json')],'native_png_count_each':len(ah),'native_png_byte_identical_count':sum(ah[k]==bh[k] for k in ah),'native_png_sha256_A':ah,'native_png_sha256_B':bh,'native_exe_sha256':va,'cameras':camera,'native_group_counts':groups,'lod_sweeps':lod,'pixel_measurements':summary}
    dump(out/'proof-manifest.json',report)
    av=a/'native';veh=['00-vehicle-hero.png','01-vehicle-front.png','02-vehicle-rear.png','03-vehicle-side.png','04-vehicle-underside.png','06-vehicle-grazing.png']
    row_board([[(f'Original / {n[3:-4]}',av/'source-vehicle'/n,None) for n in veh[:3]],[(f'Export-Runtime / {n[3:-4]}',av/'runtime-vehicle'/n,None) for n in veh[:3]],[(f'Original / {n[3:-4]}',av/'source-vehicle'/n,None) for n in veh[3:]],[(f'Export-Runtime / {n[3:-4]}',av/'runtime-vehicle'/n,None) for n in veh[3:]]],out/'vehicle-before-after.webp',size=(560,315))
    channels=['07-vehicle-base.png','08-vehicle-normal.png','09-vehicle-ao.png','10-vehicle-roughness.png','11-vehicle-metallic.png','12-vehicle-emission.png']
    row_board([[(f'Original / {n[3:-4]}',av/'source-vehicle'/n,None) for n in channels[:3]],[(f'Export / {n[3:-4]}',av/'runtime-vehicle'/n,None) for n in channels[:3]],[(f'Original / {n[3:-4]}',av/'source-vehicle'/n,None) for n in channels[3:]],[(f'Export / {n[3:-4]}',av/'runtime-vehicle'/n,None) for n in channels[3:]]],out/'vehicle-channels.webp',size=(510,287))
    stages=[('source-forest','ORIGINAL: 87,722 triangles'),('runtime-forest','REJECTED full roundtrip: birch shading'),('final-forest','CURATED: 87,216 triangles')]
    row_board([[(label,av/folder/'00-forest-hero.png',None) for folder,label in stages],[(label+' (same crop)',av/folder/'00-forest-hero.png',(380,245,910,550)) for folder,label in stages]],out/'forest-correction.webp',size=(690,388))
    for kind in ('vehicle','tree'):
        folder=av/f'lod-{kind}';s=pa['lod'][kind]['stages'];row_board([[(f'{x["name"]} / {x["triangles"]:,} tris / {x["mesh_bytes"]:,} B',folder/f'compare-{i}.png',None) for i,x in enumerate(s)]],out/f'{kind}-lod-comparison.webp',size=(700,482));motion(folder,out/f'{kind}-lod-motion.webp')
    # Compact raw-log excerpts, source checks and image hash ledger retained.
    log=[]
    for r in (a,b):
        log.append(f'RUN {r.name}')
        log.extend(groups[r.name].values());log.extend(x for lines in camera[r.name].values() for x in lines);log.extend(x for lines in lod[r.name].values() for x in lines);log.append((r/'reports/curate.log').read_text(encoding='utf-8',errors='replace').strip())
    (out/'native-log.txt').write_text('\n'.join(log)+'\n',encoding='utf-8')
    print('E188 PROOF',len(ah),'native images per run; byte-identical',report['native_png_byte_identical_count'])
if __name__=='__main__':main()
