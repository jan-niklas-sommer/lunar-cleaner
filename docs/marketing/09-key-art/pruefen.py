"""Verify the self-contained internal artwork package and its rendered layers."""
from pathlib import Path
import sys, hashlib, json, zipfile, shutil, re, base64, io
from xml.etree import ElementTree as ET
from PIL import Image, ImageChops
from PIL.Image import Resampling

HERE=Path(__file__).resolve().parent
RECIPE=json.loads((HERE/'layout.json').read_text(encoding="utf-8"))
def sha(path):
    with path.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()
def compare(master,ora):
    with zipfile.ZipFile(ora) as z:
        assert not z.testzip()
        assert z.read("mimetype")==b"image/openraster"
        tree=ET.fromstring(z.read('stack.xml'))
        ordered=tree.findall('stack/layer')
        assert len(ordered)==(1 if "05-background" in ora.name else 2)
        assert hashlib.sha256(z.read("mergedimage.png")).hexdigest()==sha(master)
        assert max(Image.open(io.BytesIO(z.read('Thumbnails/thumbnail.png'))).size)<=256
        with Image.open(master) as source:
            size=source.size
            for i,layer in enumerate(reversed(ordered)):
                assert layer.get("visibility")=="visible"
                img=Image.open(io.BytesIO(z.read(layer.get("src")))).convert("RGBA")
                assert img.size==size
                if i==0: flat=img
                else:
                    assert img.getchannel("A").getextrema()==(0,255)
                    flat=Image.alpha_composite(flat,img)
            diff=ImageChops.difference(flat.convert("RGB"),source.convert("RGB"))
            histogram=diff.histogram()
            delta=sum((i%256)*v for i,v in enumerate(histogram))/(3*size[0]*size[1])
            assert delta<0.7,delta
            return round(delta,5)
def check(root):
    assert [r["size"] for r in RECIPE]==[[1232,706],[920,430],[462,174],[748,896],[1438,810]]
    for r in RECIPE:
        name=r['name']
        src=root/"master"/name
        output=root/"intern"/(name+".png")
        with Image.open(output) as bitmap:
            assert list(bitmap.size)==r['size'] and bitmap.mode=='RGB'
            bitmap.verify()
        with Image.open(src/(name+".png")) as full:
            assert full.size==tuple(4*v for v in r['size'])
        svg=(src/(name+".svg")).read_text(encoding='utf-8')
        tree=ET.fromstring(svg)
        ns='{http://www.w3.org/2000/svg}'
        assert len(tree.findall(ns+'g'))==(2 if r.get('mark') else 1)
        assert not tree.findall('.//'+ns+'text')
        refs=re.findall('href="([^"]+)"',svg)
        assert all(x.startswith(('#','data:')) for x in refs)
        plate=base64.b64decode(next(x.split(',')[1] for x in refs if x.startswith("data:")))
        assert hashlib.sha256(plate).hexdigest()==sha(root/'illustrations'/(r['plate']+'.png'))
        delta=compare(src/(name+".png"),src/(name+".ora"))
        print(name,r["size"],"RGB OK. Mean layer difference",delta,flush=True)
    for w,h in [(120,45),(184,69)]:
        assert Image.open(root/f"pruefung/03-small-{w}.png").size==(w,h)
    faces = list((root/"lettering").glob("eisplanet-*.svg"))
    assert len(faces)==6
    for f in faces:
        assert sha(f)==sha(HERE/"lettering"/f.name)
        with Image.open(f.with_suffix(".png")) as png:
            assert png.width==4096 and png.getchannel("A").getextrema()==(0,255)
    for v in ['weltbogen','weltbogen-dunkel','weltbogen-hell']:
        assert Image.open(root/f"lettering/{v}.png").size==(6400,3600)
    print("Six transparent wordmarks, three globe renders and both small proofs verified.")
def index(root):
    rows=[]
    for f in sorted(root.rglob('*')):
        if f.is_dir() or f==root/"manifest.json": continue
        rel=f.relative_to(root).as_posix()
        assert not f.is_symlink() and f.stat().st_size>0
        record=dict(path=rel,bytes=f.stat().st_size,sha256=sha(f))
        if f.suffix.lower() in (".png",".jpg",".webp"):
            with Image.open(f) as img:
                record.update(size=list(img.size),channels=img.mode)
                img.verify()
        rows.append(record)
    return dict(ticket="E318",status="internal_only",title="Eisplanet",title_final=False,
                disclosure="Illustrations, no gameplay. Painted plates generated with OpenAI ImageGen. Type paths and globe drawn as SVG.",
                files=rows)
if __name__=="__main__":
    root=Path(sys.argv[1]).resolve(strict=True)
    check(root)
    manifest=root/"manifest.json"
    if "--index" in sys.argv:
        manifest.write_text(json.dumps(index(root),ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    assert index(root)==json.loads(manifest.read_text(encoding="utf-8"))
    print("OK",sha(manifest))
