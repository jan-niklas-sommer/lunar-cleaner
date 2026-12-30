"""Check native milestones, delivery hashes and framing of the real grass patch."""
import argparse, csv, hashlib, json, re
from decimal import Decimal
from pathlib import Path
import cv2 as cv
import numpy as np


def take(root,name):
    folder=root/'02-capture/raw'/name
    events=(folder/'ereignisse.txt').read_text(encoding="utf-8").splitlines()
    with (folder/'frames.csv').open(encoding="utf-8",newline="") as src:
        frames={int(r['frame']):r['sha256'] for r in csv.DictReader(src)}
    def get(n):
        block=(folder/('f-%07d.png'%n)).read_bytes()
        assert hashlib.sha256(block).hexdigest()==frames[n]
        return cv.imdecode(np.frombuffer(block,np.uint8),cv.IMREAD_COLOR)
    return folder,events,get


def check(root):
    result={}
    for name in ['ast04','licht01','holzweg01']:
        p,events,get=take(root,name)
        hits=[int(line.split()[2]) for line in events if line.startswith("TRAUFE HIT ") and line.endswith("changed=true")]
        if name=='ast04':
            assert len(hits)==16 and hits[0]==295 and hits[-1]==400
        else: assert hits==([248,263] if name=='licht01' else [472,487])
        result[name]=dict(contact_frames=hits,bank=json.loads((p/'take.json').read_text())['assets'])
    payments=None
    for name in ['herz07','herz08','herz09','herz10']:
        p,events,get=take(root,name)
        rows=[line.split() for line in events if line.startswith("BILL ")]
        assert [int(r[2]) for r in rows]==list(range(1200,1215))
        assert all(r[3:5]==['0','Some(3)'] for r in rows)
        if payments is None:payments=rows
        assert payments==rows
        result[name]=dict(frames=[int(r[1]) for r in rows],delta_m2=str(sum(Decimal(r[5]) for r in rows)),total_m2=rows[-1][6])
        if name=='herz08':
            assert len([line for line in (p/'rail.tsv').read_text().splitlines() if line and not line.startswith('#')])==1
            delta=np.max(cv.absdiff(get(480),get(600)),axis=2)>32
            assert delta.shape==(2160,3840)
            result[name]['different_over_32']=int(np.count_nonzero(delta))
        if name in ('herz07','herz10'):
            # Conservative detection of sunlit or shaded green against neutral snow.
            inside=outside=0
            bounds=[1080,1920,0,0]
            for i in range(509,631):
                b,g,r=cv.split(get(i).astype(np.int16))
                y,x=np.nonzero((g-b>15)&(g-r>2))
                ok=(x>=66)&(x<902)&(y>=269)&(y<1248)
                inside+=int(ok.sum())
                outside+=len(ok)-int(ok.sum())
                if x.size:
                    bounds=[min(bounds[0],int(x.min())),min(bounds[1],int(y.min())),
                            max(bounds[2],int(x.max())),max(bounds[3],int(y.max()))]
            assert inside>1000000
            result[name].update(green_bounds_inclusive=bounds,inside_safe=inside,outside_safe=outside)
    assert result['herz07']['outside_safe']>result['herz10']['outside_safe']
    return result


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('root',type=Path)
    cli.add_argument('report',type=Path)
    opts=cli.parse_args()
    cv.setNumThreads(1)
    data=check(opts.root)
    opts.report.write_text(json.dumps(data,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    for key in ('herz07','herz08','herz10'):print(key,data[key])
