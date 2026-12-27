"""Package accepted native 720p captures; all failed runs remain external."""
import argparse,hashlib,json,shutil
from pathlib import Path
from PIL import Image,ImageDraw
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
p=argparse.ArgumentParser(__doc__)
p.add_argument('native',type=Path);p.add_argument('out',type=Path)
a=p.parse_args()
data=json.loads((a.native/'summary.json').read_text('utf-8'))
assert len(data)==10 and {(x['case'],x['language'])for x in data}=={(case,lang)for case in ['home','coop','shop','hud','stress'] for lang in ['de','en']}
assert len({x['exe_sha256']for x in data})==1 and all(not x['issues']and not x['layout_errors'] for x in data)
a.out.mkdir(parents=True,exist_ok=False)
for row in data:
    k=row['case']+'-'+row['language'];source=a.native/k
    image=source/'native.png';log=source/'native.log'
    assert sha(image)==row['source_png_sha256'] and sha(log)==row['native_log_sha256']
    im=Image.open(image).convert('RGB');assert im.size==(1280,720)
    proof=a.out/(k+'.jpg');im.save(proof,quality=94,subsampling=0)
    shutil.copyfile(log,a.out/(k+'.log'))
    row['review_jpeg_sha256']=sha(proof)
    row['review_jpeg']=proof.name
(a.out/'summary.json').write_text(json.dumps(data,indent=2,ensure_ascii=False)+'\n','utf-8')
