"""Associate completed browser observations with the exact local exports being delivered."""
import argparse, csv, hashlib, json, shutil
from pathlib import Path


def digest(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def bind(root, page, run, ledger, only=None):
    with ledger.open(encoding='utf-8',newline='') as f:clips=list(csv.DictReader(f))
    if only:
        clips=[c for c in clips if any(t in Path(c["path"]).name for t in only)]
    assert clips
    count=0
    for how in ('desk','phone'):
        inp=run/how
        session=read(inp/'lauf.json')
        assert session['complete_playback'] and session['mode']==how and not session['errors']
        assert session['page_sha256']==digest(page)
        inventory=read(inp/'pruefung.json')
        assert len(inventory)==session['clips']
        for c in clips:
            mp4=root/c['path']
            item,=[row for row in inventory if row['clip']==mp4.name]
            assert digest(mp4)==c['sha256']
            r=item['result']
            assert item['time']<.1 and item['muted']==(how=='phone') and r['rate']==1
            assert not r['corrupt'] and r['audioBytes']>0 and abs(r["time"]-int(c["frames"])/30)<.05
            assert r['frames']+1>=int(c["frames"]) and item['elapsed_s']+.2>=item['duration']
            out=mp4.parent.parent/'pruefung'/'player'/how
            out.mkdir(parents=True,exist_ok=True)
            shots={}
            for suffix in ('start','final'):
                src=inp/(mp4.name+'-'+suffix+'.jpg')
                if src.exists():
                    dest=out/(mp4.stem+'-'+suffix+'.jpg')
                    shutil.copyfile(src,dest)
                    shots[dest.name]=digest(dest)
            record=dict(sha256=c['sha256'],session=session,playback=item,stills=shots)
            (out/(mp4.stem+'.json')).write_text(json.dumps(record,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
            count+=1
    print(ledger.parent.name,count,'completed playback checks')


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('run',type=Path)
    cli.add_argument('ledgers',type=Path,nargs='+')
    cli.add_argument('--root',type=Path,default=Path('Eisplanet-Intern'))
    cli.add_argument('--only',nargs='+',help='Teilmenge wie beim Browserlauf, nach Dateiname')
    opt=cli.parse_args()
    for entry in opt.ledgers:bind(opt.root,opt.root/'Sichtung.html',opt.run,entry,opt.only)
