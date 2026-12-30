"""Lay out three editable plates with the original project references.

Run in a checkout with the full asset bank, or point --repo at the reference
checkout. SVG master links are portable relative to the repository. No image
is recoloured or used to manufacture a product shot.
"""
import argparse
import html
import json
import hashlib
from pathlib import Path
import subprocess
from PIL import Image
import resvg_py

G = 'docs/abnahme/global-materials/'
I = 'docs/abnahme/ice-shell/bilder/'
H = 'docs/abnahme/homebase-leben/katze.jpg'
R = 'docs/abnahme/robot-visual-upgrade/'
F = 'art/claude-cozy/figur/review/'
INK, PARCHMENT = '#173D42', '#FFF1CF'
plates = [
    ('01', 'Taupunkt', 'Wo das erste Holz durchscheint.', 'Hör erst das Eis. Dann die Vögel.',
     ['#183E48','#57788E','#B5D9DF','#FFF4DB','#95B855'],
     [('Das Gewicht des Winters',I+'high-eaves.webp', (.5,.49,.93)),
      ('Unter der Kruste',I+'facade-part.webp',(.52,.51,.91)),
      ('Die erste freie Stelle',I+'pine-part.webp',(.51,.43,.84)),
      ('Ein Weg zum Haus',G+'arch.jpg',(.51,.562,.74))]),
    ('02', 'Feierabend', 'Der Weg nach Hause wird grün.', 'Die Kamera sinkt auf Pfotenhöhe.',
     ['#283B41','#873F28','#D47139','#F5B272','#FFF1CF'],
     [('Am Kamin',H,(.228,.177,.318)),
      ('Der rote Briefkasten',G+'wellside.jpg',(.665,.355,.383)),
      ('Die Fensterläden',I+'high-logs.webp',(.27,.40,.49)),
      ('Die kurze Katzenwäsche',H,(.739,.226,.360))]),
    ('03', 'Spurwechsel', 'Erst ein Fleck. Dann ein ganzer Weg.', 'Halt den Blick auf dem Boden.',
     ['#173D42','#38999B','#D5E8D9','#ECB24D','#CA572D'],
     [('Klein und groß',R+'groessenvergleich.jpg',(.50,.54,.99)),
      ('Wolle und Leder',F+'detail.jpg',(.170,.48,.270)),
      ('Wärme in Fahrtrichtung','docs/abnahme/E282/3-arbeit.jpg',(.670,.519,.550)),
      ('Kupfer und Mint',R+'heizkoepfe.jpg',(.745,.283,.36))])
]
def plate(repo, target, index, info, sources):
    num, title, lead, note, swatch, refs = info
    fg, bg = (PARCHMENT,INK) if index==1 else (INK,'#FFF8E6')
    acc = '#F7AB65' if index==1 else '#A44723'
    line = '#5B746A' if index==1 else '#B1C1AE'
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1600" height="1000" viewBox="0 0 1600 1000"><rect width="1600" height="1000" fill="{bg}"/>']
    def text(x,y,s,msg,fill=fg,bold=False,mono=False,track=0):
        font = 'Fira Mono' if mono else 'Fira Sans'
        out.append(f'<text x="{x}" y="{y}" letter-spacing="{track}" font-family="{font}" font-size="{s}" font-weight="{700 if bold else 400}" fill="{fill}">{html.escape(msg)}</text>')
    def path(d,color=line,w=2):
        out.append(f'<path d="{d}" stroke="{color}" stroke-width="{w}" stroke-linecap="round" fill="none"/>')
    text(70,67,20,'EISPLANET    /    FELDNOTIZEN',acc,True,False,3)
    text(1284,67,19,'MOTIV     '+num+'   /   03',fg,False,True)
    path('M70 88 Q715 90 1530 88')
    text(66,196,104,title,fg,True)
    text(848,151,35,lead,fg,True)
    text(849,194,28,note,fg)
    # Offset, asymmetric picture spread. Each label belongs to its original.
    boxes = [(70,250,768,533),(858,250,326,258),(1204,250,326,258),(858,562,672,221)]
    for k, ((caption,source,detail),(x,y,w,h)) in enumerate(zip(refs,boxes)):
        photo = repo/source
        with Image.open(photo) as im: a,b = im.size
        cx,cy,width=detail
        scale=max(w/(a*width),h/b)
        px=x+min(0,max(w-a*scale,w*.5-a*scale*cx))
        py=y+min(0,max(h-b*scale,h*.5-b*scale*cy))
        sources.append(dict(board=num,caption=caption,path=source,sha256=hashlib.sha256(photo.read_bytes()).hexdigest()))
        out.append(f'<defs><clipPath id="w{k}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="7"/></clipPath></defs>')
        out.append(f'<image clip-path="url(#w{k})" x="{px:.3f}" y="{py:.3f}" width="{a*scale:.3f}" height="{b*scale:.3f}" preserveAspectRatio="none" xlink:href="../../../{source}"/>')
        text(x+1,y+h+29,20,chr(65+k),acc,True,True)
        path(f'M{x+24} {y+h+22} h19',acc)
        text(x+54,y+h+29,21,caption,fg)
    path('M70 846 Q730 844 1530 846')
    for k,col in enumerate(swatch):
        x=70+k*215
        out.append(f'<path d="M{x} 879 q44 -2 72 0 l-2 49 -68 1Z" fill="{col}" stroke="{line}" stroke-width="1"/>')
        text(x+83,913,21,col,fg,False,True)
    text(1235,898,20,'REFERENZEN AUS DEM SPIEL',fg,True,False,1)
    text(1235,928,20,'Art Direction  ·  intern',fg)
    out.append('</svg>')
    master='\n'.join(out)
    (target/f'board-{num}.svg').write_text(master+'\n',encoding='utf-8')
    return master.replace('../../../',repo.as_posix()+'/')
def main():
    here=Path(__file__).resolve().parent
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo',type=Path,default=here.parents[2])
    parser.add_argument('--export',type=Path,required=True)
    parser.add_argument('--ffmpeg',default='ffmpeg')
    args=parser.parse_args()
    args.export.mkdir(parents=True,exist_ok=True)
    repo=args.repo.resolve()
    sources=[]
    for i,info in enumerate(plates):
        master=plate(repo,here,i,info,sources)
        png=args.export/f'board-{info[0]}.png'
        png.write_bytes(resvg_py.svg_to_bytes(svg_string=master,font_dirs=[str(repo/'assets/fonts')],skip_system_fonts=True))
        subprocess.run([args.ffmpeg,'-y','-loglevel','error','-i',str(png),'-q:v','3','-pix_fmt','yuvj444p',str(here/(png.stem+'.jpg'))],check=True)
    (here/'quellen.json').write_text(json.dumps(sources,indent=2,ensure_ascii=False)+'\n',encoding='utf-8')
if __name__=='__main__':
    main()
