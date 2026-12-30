"""Theatrical lettering. Separate, editable SVG overlays, only on the language tracks."""
from __future__ import annotations
from pathlib import Path
import math, html, base64
import resvg_py


def make(root, wh, event, lang, folder, index, measure):
    w, h = wh
    first, end, cy, de, en, info = event
    lines = (en if lang=='en' else de).split('|')
    logo = info.get('logo')
    lwidth = int(info.get('brand_width',730)) if logo else 0
    lheight = math.ceil(lwidth*292/965) if logo else 0
    mw = info.get('width',748)
    large = int(info.get('size',76))
    sizes = [math.floor(min(large*(.87 if len(lines)>1 and j==0 else 1),
              (mw-34)/max(.01,measure(s,root)))) for j,s in enumerate(lines)]
    assert all(v>=39 for v in sizes),[sizes,lines]
    advance = [math.ceil(1.11*v) for v in sizes]
    if not any(lines):
        advance=sizes=[]
    gw = max([lwidth,204]+[math.ceil(measure(s,root)*sz)+16 for s,sz in zip(lines,sizes)])
    gh = lheight + (26 if lwidth and advance else 0) + sum(advance) + (52 if advance else 0)
    gw += gw%2
    gh += gh%2
    x = 2*round((int(info.get('x',488 if h>w else w/2))-gw/2)/2)
    y = 2*round((cy-gh/2)/2)
    safe = [96,54,1824,1026] if w>h else [66,269,902,1248]
    ink = [x-7,y-7,x+gw+7,y+gh+7]
    assert ink[0]>=safe[0] and ink[1]>=safe[1] and ink[2]<=safe[2] and ink[3]<=safe[3],(ink,lines)
    cx = gw//2
    pale = info.get('light',False)
    fill,trim=('#fff1cd','#12353c') if pale else ('#103c43','#fff2d6')
    edge = '#0a3039'
    v=[f'<svg width="{gw+32}" height="{gh+32}" viewBox="-16 -16 {gw+32} {gh+32}" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">',
       '<g stroke-linecap="round" stroke-linejoin="round">']
    cursor=0
    if lwidth:
        path=root/'09-key-art/lettering'/('eisplanet-breit-'+logo+'.png')
        v.append(f'<image x="{cx-lwidth/2}" y="0" width="{lwidth}" height="{lheight}" xlink:href="data:image/png;base64,{base64.b64encode(path.read_bytes()).decode()}"/>')
        cursor = lheight+26
    for j,(s,sz,lh) in enumerate(zip(lines,sizes,advance)):
        line=html.escape(s)
        ty=cursor+round(lh/2+.319*sz)
        v.append(f'<g font-family="Fira Sans" font-weight="700" font-size="{sz}" text-anchor="middle" id="zeile-{j+1}">')
        for dy,stroke,sw,color,alpha in ((3,'#06252d',8,'#06252d',.29),(0,trim,6.6,trim,.92),(0,'none',0,fill,1)):
            v.append(f'<text x="{cx}" y="{ty+dy}" stroke="{stroke}" stroke-width="{sw}" fill="{color}" opacity="{alpha}">{line}</text>')
        v.append('</g>')
        cursor+=lh
    if sizes:
        # Two short tracks and a sprout. The page ends on a hand-cut line.
        v.append(f'<g transform="translate({cx} {cursor+33})" id="keim">')
        stem='M-11 0 Q-41 -2 -92 -4 Q-68 1 -11 0 M11 0 Q44 -4 92 -3 Q50 1 11 0'
        v.append(f'<path d="{stem}" stroke="{edge}" stroke-width="6.4" fill="none"/>')
        v.append(f'<path d="{stem}" stroke="#ee9b51" stroke-width="2.4" fill="#ee9b51"/>')
        v.append(f'<path d="M1 4 Q-2 -18 -21 -16 Q-18 4 1 4Z" fill="#aad16a" stroke="{edge}" stroke-width="3.1"/>')
        v.append(f'<path d="M1 2 Q-4 -21 19 -24 Q24 -5 1 2Z" fill="#91c767" stroke="{edge}" stroke-width="3.1"/>')
        v.append(f'<path d="M0 10 Q-1 -5 8 -12 M1 5 L-10 -7" stroke="{edge}" stroke-width="2.6" fill="none"/></g>')
    v.append('</g></svg>')
    svg = ''.join(v)
    folder.mkdir(parents=True,exist_ok=True)
    file=folder/f'{index:02}.png'
    file.with_suffix('.svg').write_text(svg,encoding='utf-8')
    file.write_bytes(resvg_py.svg_to_bytes(svg_string=svg,font_dirs=[str(root/'02-capture/fonts')],skip_system_fonts=True))
    return dict(png=file,x=x-16,y=y-16,start=first,end=end,safe=safe,ink=ink,px=min(sizes) if sizes else large)
