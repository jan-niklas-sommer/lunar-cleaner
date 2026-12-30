"""Rebuild one 30p internal version from untouched game frames and bilingual edit decisions."""
from __future__ import annotations

import argparse, csv, hashlib, json, os, re, shutil, struct, subprocess, sys
from pathlib import Path
from fractions import Fraction

import sound, geteilt, tempfile
from sound import ff, write, digest
from titel import captions, title

def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))

def stamp(i):
    return f'{i//108000:02}:{i//1800%60:02}:{i//30%60:02}:{i%30:02}'

def check(name):
    if not re.fullmatch('[a-z0-9][a-z0-9_-]*',name):raise ValueError(name)
    return name

def lineage(project, raw, dst):
    """Integer-frame edits. Only cuts, sustained stills or declared time compression."""
    files, sources, cuts, plan=[],{},[],['TITLE: '+project['name'],'FCM: NON-DROP FRAME','']
    for i,scene in enumerate(project['cuts']):
        slug,start,frames,*tail=scene
        assert type(start)==type(frames)==int and frames>0 and start>=0
        step=tail[0] if tail else 1
        skip=Fraction(str(step))
        assert skip>=0
        directory=raw/check(slug)
        facts=read(directory/'take.json')
        info=facts['director']
        if slug not in sources:
            sources[slug]=dict(exe=facts['executable_sha256'],build=facts['build']['revision'],
                assets=facts['manifest_sha256'],meta=digest(directory/'take.json'),fps=info['FPS'],hud=info['HUD'],
                profile=facts['assets'],extra=facts['extra'],resumed=facts['resumed'])
        assert project['size']==[info['WIDTH'],info['HEIGHT']],(slug,project['size'],info)
        assert facts.get('returncode')==0 and facts['internal']
        if info['FPS']!=30 and step!=0:
            assert project.get('time_compression') and 30*skip>=info['FPS'],(step,info)
        head=len(files)
        indices=[start+int(j*skip) for j in range(frames)]
        paths=[directory/f'f-{n:07d}.png' for n in indices]
        for path in set(paths):
            if not path.is_file():raise OSError(str(path))
        files+=paths
        # The JSON and frame map are authoritative for speed changes and holds.
        plan+=[f"{i+1:03}  T{i+1:03}     V     C        {stamp(start)} {stamp(indices[-1]+1)} {stamp(head)} {stamp(head+frames)}",
               f"* FROM CLIP NAME: {slug}",f"* SOURCE FPS: {info['FPS']}  STEP: {step}"]
        if skip!=1 or info['FPS']!=30:plan.append(f"M2   T{i+1:03}    {float(skip)*30:.3f}           {stamp(start)}")
        plan.append('')
        cuts.append([head,head+frames,slug,start,indices[-1]+1,step,info['FPS'],info['HUD']])
    if 'frames' in project:assert project['frames']==len(files),(project['frames'],len(files))
    if project['profile']=='social':assert len(files)%3==0
    write(dst/'lineage.json',dict(timeline_fps=30,frames=len(files),cuts=cuts,takes=sources))
    (dst/'schnitt.edl').write_text('\n'.join(plan),encoding='utf-8')
    with (dst/'frames.csv').open('w',encoding='utf-8',newline='') as h:
        c=csv.writer(h,lineterminator='\n')
        c.writerow(['timeline30','raw_png'])
        for i,file in enumerate(files):c.writerow([i,file.relative_to(raw).as_posix()])
    return files

def encode(project, files, mix, plates, out, stem):
    args=[sound.FF,'-hide_banner','-nostdin','-loglevel','warning','-y','-threads','4','-filter_complex_threads','4',
        '-f','image2pipe','-framerate','30','-c:v','png','-i','pipe:0','-i',str(mix)]
    n=len(plates)
    filters=['[0:v]settb=1/30,setpts=N,format=rgb24,split='+str(n)+''.join(f'[b{i}]' for i in range(n))]
    ix=2
    for i,(lang,items) in enumerate(plates.items()):
        tag=f'b{i}'
        for j,g in enumerate(items):
            args+=['-threads','1','-i',str(g['png'])]
            dst=f'o{i}_{j}'
            # The titles occupy their declared safe boxes throughout. Soft four-frame heads and tails.
            x,y,a,b=g['x'],g['y'],g['start'],g['end']
            duration=b-a
            assert duration>=8 and 0<=a<b<=len(files)
            fades=''
            if a>0: fades+=',fade=t=in:s=0:n=4:alpha=1'
            if b<len(files): fades+=f',fade=t=out:s={duration-4}:n=4:alpha=1'
            filters.append(f'[{ix}:v]format=rgba,loop=loop={duration-1}:size=1:start=0,settb=1/30,setpts=N{fades},setpts=PTS+{a}[mark{ix}]')
            filters.append(f'[{tag}][mark{ix}]overlay=x={x}:y={y}:enable=\'between(n,{a},{b-1})\':eof_action=pass:format=rgb[{dst}]')
            ix+=1
            tag=dst
        filters.append(f'[{tag}]scale=w=iw:h=ih:in_range=pc:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p,setsar=1[v{i}]')
    args+=['-filter_complex',';'.join(filters)]
    products=[]
    for i,lang in enumerate(plates):
        path=out/f'{stem}-{lang}.mp4'
        products.append(path)
        # Storefront H.264 outputs have an explicit HRD floor for quiet winter scenes.
        rate=['-crf','15','-maxrate','28M','-bufsize','44M']
        if project['profile']=='trailer':
            rate=['-b:v','14M','-minrate','14M','-maxrate','14M','-bufsize','28M','-x264-params','nal-hrd=cbr:force-cfr=1']
        args+=['-map',f'[v{i}]','-map','1:a:0','-c:v','libx264','-preset','veryfast','-threads','4',
            '-profile:v','high','-level','4.2','-pix_fmt','yuv420p','-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709',
            '-g','60','-keyint_min','15','-fps_mode','passthrough',*rate,
            '-c:a','aac','-b:a','288k','-ac','2','-ar','48000','-movflags','+faststart',
            '-map_metadata','-1','-metadata','title=Eisplanet | Interne Vorabfassung | '+stem+' | '+lang,
            '-metadata','comment=Arbeitstitel. Keine Veröffentlichung. Pre-release, strictly internal.',
            '-video_track_timescale','30000',str(path)]
    log=out.parent/'projekte'/stem/'encode.log'
    with log.open('wb') as stream:
        process=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,stderr=stream,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
        tray=hashlib.sha256()
        try:
            last=None
            for file in files:
                if last!=file:
                    data=file.read_bytes()
                    assert data[:8]==b'\x89PNG\r\n\x1a\n' and list(struct.unpack('>II',data[16:24]))==project['size']
                    h=hashlib.sha256(data).digest()
                    last=file
                tray.update(h)
                process.stdin.write(data)
        except BrokenPipeError:
            pass
        finally:
            try:process.stdin.close()
            except BrokenPipeError:pass
            status=process.wait()
    if status:raise RuntimeError(log.read_text(encoding='utf-8',errors='replace')[-2400:])
    return products,tray.hexdigest()

def produce(file, root, raw, only=None, package=None, prep=False):
    project=read(file)
    stem=check(project['name'])
    package=package or root/check(project['package'])
    if project.get("internal_only")=="complete_internal":
        package=package/"internal/homebase-study"
    folder=package/'projekte'/stem
    folder.mkdir(parents=True,exist_ok=True)
    write(folder/'schnitt.json',project)
    files=lineage(project,raw,folder)
    out=package/'intern'
    out.mkdir(exist_ok=True)
    print(stem,len(files),'frames',flush=True)
    mix=sound.session(root,folder/'ton',len(files),project['sound'],project.get('mastering','soft'))
    graphics={}
    text=project.get('text',[])
    languages=only or project.get('versions',['clean','de','en'])
    for lang in languages:
        items=[]
        assert lang in ('de','en','clean')
        if lang!='clean':
            (out/f'{stem}-{lang}.srt').write_text(captions(text,int(lang=='en')),encoding='utf-8')
            items=[title(root,project['size'],event,lang,folder/lang,j) for j,event in enumerate(text)]
            write(folder/lang/'titel.json',[dict(g,png=g['png'].name) for g in items])
        graphics[lang]=items
    if prep:return
    with tempfile.TemporaryDirectory(dir=folder,prefix='film-') as tmp:
        files=geteilt.prepare(project,files,raw,Path(tmp),folder)
        if project.get('comparisons'):
            import vergleich
            files=vergleich.prepare(project,files,raw,Path(tmp),folder)
        movies,seq=encode(project,files,mix,graphics,out,stem)
    write(folder/'export.json',dict(source_sha256_in_frame_order=seq,edit_sha256=digest(file),
        videos={p.name:{'bytes':p.stat().st_size,'sha256':digest(p)} for p in movies}))
    for movie in movies:print(movie.name,movie.stat().st_size,flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('project',type=Path,nargs='+')
    p.add_argument('--root',default=Path('Eisplanet-Intern'),type=Path)
    p.add_argument('--raw',default=Path('captures'),type=Path)
    p.add_argument('--out',type=Path)
    p.add_argument('--prepare',action='store_true')
    p.add_argument('--only',nargs='+',choices=['clean','de','en'])
    args=p.parse_args()
    for file in args.project:produce(file,args.root.resolve(),args.raw.resolve(),args.only,args.out,args.prepare)
