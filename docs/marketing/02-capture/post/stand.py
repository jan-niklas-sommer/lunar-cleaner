"""Extract presentation cards strictly from decoded, delivered frames.
The final clean frame may be used for replacement artwork with matching title SVG.
"""
from pathlib import Path
import argparse, csv, json, struct
from sound import ff,write,digest

def still(clip,n,dst):
    dst.parent.mkdir(exist_ok=True,parents=True)
    ff('-threads',3,'-i',clip,'-an','-vf','select=eq(n\\,'+str(n)+'),format=rgb24',
       '-frames:v','1','-c:v','png','-compression_level',7,'-threads',2,dst)
    with dst.open('rb') as f:header=f.read(24)
    return list(struct.unpack('>II',header[16:]))

def render(package,stem,poster=None):
    project=package/'projekte'/stem
    cut=json.loads((project/'schnitt.json').read_text(encoding="utf-8"))
    media=json.loads((project/'export.json').read_text(encoding="utf-8"))['videos']
    with (project/'frames.csv').open(encoding='utf-8',newline='') as f:
        timeline=list(csv.DictReader(f))
    assert len(timeline)==cut['frames']
    report=[]
    for name,file in media.items():
        src=package/'intern'/name
        assert digest(src)==file['sha256']
        lang=src.stem.split('-')[-1]
        entries=[('ende',len(timeline)-1)]
        if poster is not None and lang=='clean':entries+= [('poster',poster)]
        for label,n in entries:
            assert 0<=n<len(timeline)
            out=package/'standbilder'/f'{stem}-{label}-{lang}.png'
            assert still(src,n,out)==cut['size']
            report.append(dict(file=out.name,clip=name,frame=n,raw=timeline[n]['raw_png'],
                               source_sha256=file['sha256'],sha256=digest(out),pixel=cut['size']))
    write(package/'standbilder'/f'{stem}.json',report)
    print(stem,len(report),'stills',flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('package',type=Path)
    p.add_argument('stem',nargs='+')
    p.add_argument('--poster',type=int)
    args=p.parse_args()
    for name in args.stem:render(args.package,name,args.poster)
