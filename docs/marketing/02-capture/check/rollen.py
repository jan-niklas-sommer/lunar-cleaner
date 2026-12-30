"""Verify the frozen sources and write small, relocatable take and film ledgers."""
import argparse, csv, hashlib, json
from pathlib import Path


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def sha(path):
    assert not path.is_symlink() and path.is_file(),path
    with path.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()


def write(dst, rows):
    assert rows
    with dst.open("w",encoding="utf-8",newline="") as f:
        out=csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
        out.writeheader()
        out.writerows(rows)


def takes(base, out, deep):
    base=base/'02-capture'
    inventory={}
    total=0
    for p in sorted((base/'raw').glob('*/index.json')):
        index=read(p)
        src=p.parent
        label=index['take']
        assert label not in inventory and label==src.name
        meta=read(src/'take.json')
        assert sha(src/'take.json')==index['source_sha256']
        assert sha(src/'frames.csv')==index['frames_sha256']
        assert meta['take']==label and meta['internal'] and meta['returncode']==0
        director=meta['director']
        profile=meta["assets"]
        assert sha(base/'banken'/profile/'asset-manifest.json')==meta['manifest_sha256']
        assert profile in ('wald','home','bots')
        assert (profile=='home')==(meta['extra']==['--gesamtprobe'])
        if index['build']!='pilot':
            code=base/'build'/index["build"]
            assert read(code/'film-build.json')==meta['build']
            for rel,q in meta['build']['director'].items():
                assert sha(code/rel)==q
        else:
            assert label=='first02'
        if meta['resumed']:
            parent=base/'raw'/meta['resumed']/'take.json'
            m=read(parent)
            assert m['assets']==profile and m['checkpoint_sha256']==meta['source_sha256'],label
            states=list((base/'solo'/meta['resumed']).glob('*checkpoint'))
            assert len(states)==1 and sha(states[0])==meta["source_sha256"]
        retained=list((base/'solo'/label).glob('*checkpoint'))
        if retained:
            assert not meta['extra'] and director['MODE'] not in ('host','guest')
            assert len(retained)==1 and sha(retained[0])==meta['checkpoint_sha256']
            assert meta['checkpoint_sha256']!=meta.get('source_sha256')
        if index['event_lines']:
            assert len((src/'ereignisse.txt').read_text(encoding='utf-8').splitlines())==index['event_lines']
        with (src/'frames.csv').open(encoding='utf-8',newline='') as f:
            frames=list(csv.DictReader(f))
        ids=[int(a['frame']) for a in frames]
        assert len(frames)==meta['frames']==index['images'] and ids==sorted(set(ids)),label
        assert index['first']==f'f-{ids[0]:07}.png' and index['last']==f'f-{ids[-1]:07}.png'
        if deep:
            for a in frames:
                frame=src/('f-%07d.png'%int(a['frame']))
                assert frame.stat().st_size==int(a['bytes']) and sha(frame)==a['sha256'],frame
        total+=len(frames)
        inventory[label]=dict(take=label,bank=profile,revision=meta['build']['revision'],camera=index["build"],
                          mode=director['MODE'],resumed=meta['resumed'],hud=director['HUD'],mood=meta['profile'].get("VISUAL_MOOD",""),
                          width=director["WIDTH"],height=director["HEIGHT"],fps=director["FPS"],
                          images=len(ids),first=ids[0],last=ids[-1],stride=director['EVERY'],
                          png_bytes=sum(int(a['bytes']) for a in frames),
                          source_sha256=index["source_sha256"],frames_csv_sha256=index["frames_sha256"],
                          checkpoint_sha256=meta['checkpoint_sha256'] if retained else "",
                          status={"wald":"fieldbook_internal","home":"complete_internal","bots":"industry_pre288_internal"}[profile])
    write(out/'rollen.csv',list(inventory.values()))
    print('Takes',len(inventory),'PNG', total,'full byte check' if deep else 'index check')


def movies(base, sub, out):
    items=[]
    root=base/sub
    for export in sorted(root.glob('**/projekte/*/export.json')):
        dst=export.parent
        folder=dst.parent.parent
        stem=dst.name
        p=read(dst/'schnitt.json')
        assert p['name']==stem and p['package']==sub
        rep=folder/'pruefung'
        side=read(rep/(stem+'-gleichlauf.json'))
        assert side['frames']==p['frames'] and side['byte_identical_sound'] and not side['findings'],stem
        sources=read(dst/'lineage.json')['takes']
        for slug,attrs in sources.items():
            src=base/'02-capture/raw'/slug
            assert attrs['meta']==sha(src/'take.json')
            if attrs['extra']:assert p.get('internal_only')=='complete_internal'
        if p.get("splits"):
            split=read(dst/'gegenblick.json')
            assert len(split)==len(p["splits"])
            for view in split:
                for source in view["sources"]:
                    src=base/'02-capture/raw'/source['take']
                    assert source["take_json_sha256"]==sha(src/'take.json')
                    assert read(src/'take.json')['director']['HUD']=='off'
        else:
            lineage=hashlib.sha256()
            table={}
            with (dst/'frames.csv').open(encoding='utf-8',newline='') as f:
                frames=list(csv.DictReader(f))
            assert len(frames)==p['frames']
            for i,frame in enumerate(frames):
                take,filename=frame['raw_png'].split('/')
                assert int(frame['timeline30'])==i and take in sources
                if take not in table:
                    with (base/'02-capture/raw'/take/'frames.csv').open(encoding='utf-8',newline='') as f:
                        table[take]={('f-%07d.png'%int(r['frame'])):bytes.fromhex(r['sha256']) for r in csv.DictReader(f)}
                lineage.update(table[take][filename])
            assert lineage.hexdigest()==read(export)['source_sha256_in_frame_order'],stem
        for name,attrs in read(export)['videos'].items():
            clip=folder/'intern'/name
            assert clip.stat().st_size==attrs['bytes'] and sha(clip)==attrs['sha256']
            details=read(rep/(clip.stem+'.json'))
            assert not details['errors'] and details['video']['frames']==p['frames']
            lang=clip.stem.rsplit('-',1)[1]
            ver=side['versions'][lang]
            assert ver['tp']<=-1.0 and abs(ver['lufs']+14)<=1
            if lang!='clean':assert clip.with_suffix('.srt').is_file()
            items.append(dict(path=clip.relative_to(base).as_posix(),bytes=attrs['bytes'],sha256=attrs['sha256'],
                frames=p["frames"],width=p["size"][0],height=p["size"][1],fps=30,lufs=ver['lufs'],dbtp=ver['tp'],
                review='/'.join(ver["review"]),edit=sha(dst/'schnitt.json'),report=sha(rep/(clip.stem+'.json')),
                status=p.get('internal_only','internal_preview')))
    assert set(r['path'] for r in items)=={f.relative_to(base).as_posix() for f in root.glob('**/intern/*.mp4')}
    write(out/'filme.csv',items)
    print('Films',sub,len(items))


if __name__=="__main__":
    cmd=argparse.ArgumentParser(description=__doc__)
    cmd.add_argument('package')
    cmd.add_argument('directory',type=Path)
    cmd.add_argument('--root',type=Path,default=Path('Eisplanet-Intern'))
    cmd.add_argument('--deep',action='store_true')
    a=cmd.parse_args()
    if a.package=='02-capture':takes(a.root,a.directory,a.deep)
    movies(a.root,a.package,a.directory)
