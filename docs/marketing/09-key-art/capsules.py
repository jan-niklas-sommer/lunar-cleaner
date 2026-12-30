"""Assemble internal artboards from unretouched painted plates and authored SVG paths.

Each standalone SVG carries the original source pixels and editable paths.
Krita/OpenRaster receives the same layers as a flattened bitmap per group.
"""
from pathlib import Path
import argparse, base64, json, subprocess, zipfile, re, hashlib, struct
from xml.etree import ElementTree as ET
import resvg_py

HERE=Path(__file__).resolve().parent
def sha(f):
    with open(f,'rb') as src: return hashlib.file_digest(src,"sha256").hexdigest()
def dimensions(image):
    with image.open('rb') as f:
        header=f.read(24)
        assert header[:8]==b'\x89PNG\r\n\x1a\n'
        return struct.unpack('>II',header[16:24])
def layers(root,recipe):
    plate=root/'illustrations'/(recipe['plate']+'.png')
    iw,ih=dimensions(plate)
    w,h=recipe['size']
    s=max(w/iw,h/ih)
    px,py=recipe['camera']
    x,y=(w-iw*s)*px,(h-ih*s)*py
    b64=base64.b64encode(plate.read_bytes()).decode('ascii')
    bitmap=f'<image id="gouache" width="{iw*s:.7f}" height="{ih*s:.7f}" x="{x:.7f}" y="{y:.7f}" xlink:href="data:image/png;base64,{b64}"/>'
    result=[("Illustration · "+recipe["plate"],bitmap)]
    if recipe.get('mark'):
        logo=(HERE/'lettering'/('eisplanet-'+recipe['mark']+'.svg')).read_text(encoding="utf-8")
        view=ET.fromstring(logo).attrib['viewBox'].split()
        x,y,width=recipe['box']
        scale=width/float(view[-2])
        inner=re.split(r'<svg\b[^>]*>',logo,maxsplit=1)[1].split('</svg>')[0]
        assert x>=0 and x+width<w and y>=0 and y+float(view[-1])*scale<h
        paths=f'<g transform="translate({x} {y}) scale({scale:.10f})" stroke-linejoin="round" stroke-linecap="round" fill-rule="evenodd">{inner}</g>'
        result.append(("Arbeitstitel · ausblendbar",paths))
    return result
def board(recipe,stack,scale):
    w,h=recipe['size']
    groups="".join(f'<g id="layer{i}" inkscape:groupmode="layer" inkscape:label="{label}">{element}</g>' for i,(label,element) in enumerate(stack))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
    xmlns:xlink="http://www.w3.org/1999/xlink" width="{w*scale}" height="{h*scale}" viewBox="0 0 {w} {h}">
    <title>Eisplanet · Interne Vorabfassung · {recipe['name']}</title>
    <desc>Illustration. Kein Gameplay. Keine Veröffentlichungsfreigabe.</desc>{groups}</svg>'''
def resize(exe,source,out,w,h):
    args=[str(exe),'-v','error','-y','-i',str(source),'-vf',f'scale={w}:{h}:flags=lanczos+accurate_rnd,format=rgb24','-frames:v','1',str(out)]
    subprocess.run(args,check=True)
    assert dimensions(out)==(w,h)
def bake(root,recipe,exe,preview):
    name=recipe['name']
    w,h=recipe['size']
    k=2 if preview else 4
    master=root/'master'/name
    store=root/'intern'
    review=root/'pruefung'
    for d in (master,store,review): d.mkdir(parents=True,exist_ok=True)
    stack=layers(root,recipe)
    svg=board(recipe,stack,k)
    (master/(name+'.svg')).write_text(svg,encoding='utf-8')
    path=master/(name+'.png')
    path.write_bytes(resvg_py.svg_to_bytes(svg_string=svg))
    assert dimensions(path)==(w*k,h*k)
    export=store/(name+'.png')
    resize(exe,path,export,w,h)
    thumb=review/(name+'-preview.png')
    resize(exe,export,thumb,min(w,600),round(h*min(w,600)/w))
    if name=='03-small':
        for tw,th in ((120,45),(184,69)):
            resize(exe,export,review/(name+f'-{tw}.png'),tw,th)
    if not preview:
        with zipfile.ZipFile(master/(name+'.ora'),'w',compression=zipfile.ZIP_STORED) as z:
            z.writestr('mimetype','image/openraster')
            im=ET.Element('image',w=str(w*k),h=str(h*k),name=name,version='0.0.3')
            branch=ET.SubElement(im,'stack')
            for i,(label,elem) in reversed(list(enumerate(stack))):
                png=f'data/layer{i}.png'
                z.writestr(png,resvg_py.svg_to_bytes(svg_string=board(recipe,[(label,elem)],k)))
                ET.SubElement(branch,'layer',{'name':label,'src':png,'x':'0','y':'0','opacity':'1.0','visibility':'visible','composite-op':'svg:src-over'})
            z.writestr('stack.xml',ET.tostring(im,encoding="utf-8",xml_declaration=True))
            z.write(path,'mergedimage.png')
            ratio=256/max(w,h)
            icon=review/(name+'-icon.png')
            resize(exe,export,icon,round(w*ratio),round(h*ratio))
            z.write(icon,'Thumbnails/thumbnail.png')
        with zipfile.ZipFile(master/(name+'.ora')) as z:
            assert z.testzip() is None
            assert len(ET.fromstring(z.read('stack.xml')).findall('stack/layer'))==len(stack)
            assert sha(path)==hashlib.sha256(z.read('mergedimage.png')).hexdigest()
    print(name,w,h,sha(export),flush=True)

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--ffmpeg",default="ffmpeg")
    parser.add_argument("--preview",action="store_true")
    parser.add_argument("--only",nargs="+",default=[])
    args=parser.parse_args()
    for recipe in json.loads((HERE/'layout.json').read_text(encoding='utf-8')):
        if args.only and recipe['name'] not in args.only: continue
        bake(args.root,recipe,args.ffmpeg,args.preview)
