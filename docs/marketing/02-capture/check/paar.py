"""Read the ungraded, native before and after frames. No synthetic masks or frame edits."""
from pathlib import Path
import cv2, hashlib, json, shutil
import numpy as np
import resvg_py, io
from PIL import Image

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

if __name__=="__main__":
    source=Path('captures')
    out=Path('Eisplanet-Intern/02-capture/referenz')
    out.mkdir(exist_ok=True,parents=True)
    colors=['#C9DC88','#F0A257']
    records=[]
    v=['<svg width="1064" height="827" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" font-family="Fira Sans" fill="#FFF2D6">',
       '<rect width="100%" height="100%" fill="#10363B"/>',
       '<text font-size="35" font-weight="700" x="30" y="52">Wo der erste Atemzug ankommt</text>',
       '<text font-size="17" x="30" y="83">Drei feste Blickwinkel · Originalbilder aus drei verbundenen Feldbuch-Runden · V12</text>']
    for i,(take,pre,post,description,y) in enumerate((
        ('zwei02-host',474,516,'A · Tag, Host',136),
        ('zwei03-host',480,520,'B · Abend, Host',136),
        ('zwei05-guest',294,341,'C · Tag, Gast beobachtet die Arbeit des Hosts',503))):
        x0=30 if i!=1 else 492
        v.append(f'<text font-size="18" font-weight="700" x="{x0}" y="{y-11}">{description}</text>')
        frames=[]
        for j,n in enumerate([pre,post]):
            frame=source/take/f'f-{n:07d}.png'
            target=out/((chr(97+i))+['-winter','-erster-fleck'][j]+'.png')
            shutil.copyfile(frame,target)
            assert sha(target)==sha(frame)
            data=cv2.imread(str(target))
            assert data is not None
            frames.append(data)
            w,h=(519,292) if i==1 else (164,292)
            x=x0+(w+7)*j if i!=1 else x0
            yy=y if i!=1 else y+j*335
            v.append(f'<image x="{x}" y="{yy}" width="{w}" height="{h}" xlink:href="{target.resolve().as_posix()}"/>')
            v.append(f'<text x="{x}" y="{yy+h+19}" fill="{colors[j]}" font-size="14">{"Vorher" if j==0 else "Nachher"} · Bild {n}</text>')
            records.append(dict(path=target.name,source=frame.relative_to(source).as_posix(),sha256=sha(target),bytes=target.stat().st_size))
        a,b=frames
        diff=np.max(cv2.absdiff(a,b),axis=-1)
        h,w=diff.shape
        mask=diff>=15
        ys,xs=np.where(mask)
        print(take,len(xs),[int(k) for k in (min(xs),min(ys),max(xs),max(ys))])
        assert w*h==1920*1080 and 80<len(xs)<h*w*.15
        records[-1]['compare']=dict(rgb_15_pixels=int(mask.sum()),rgb_15_bounds=[int(k) for k in (min(xs),min(ys),max(xs),max(ys))],
            unchanged_8bit=float(np.mean(diff==0)))
    v.append('</svg>')
    (out/'paar.json').write_text(json.dumps(records,indent=2)+'\n',encoding='utf-8')
    data=resvg_py.svg_to_bytes(svg_string=''.join(v),font_dirs=[str(out.parent/'fonts')],skip_system_fonts=True)
    Image.open(io.BytesIO(data)).convert('RGB').save(Path(__file__).with_name('paar.jpg'),quality=92,optimize=True,subsampling=0)
