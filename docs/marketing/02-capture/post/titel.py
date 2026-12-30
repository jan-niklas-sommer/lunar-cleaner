"""Bilingual film titles. All positions are in output pixels, in the edit decision list."""
from __future__ import annotations
import base64, html, io, math
from pathlib import Path
import resvg_py
from fontTools.ttLib import TTFont
from functools import lru_cache

def stamp(delay):
    t=round(delay*1000/30)
    return f"{t//3600000:02}:{t//60000%60:02}:{t//1000%60:02},{t%1000:03}"

def captions(events,i):
    pieces=[]
    for a,b,y,de,en,*_ in events:
        text=(de,en)[i].replace('|','\n').strip()
        if text:pieces.append(f"{len(pieces)+1}\n{stamp(a)} --> {stamp(b)}\n{text}\n")
    return '\n'.join(pieces)

@lru_cache(maxsize=3)
def face(root):
    return TTFont(root/'02-capture/fonts/FiraSans-Bold.ttf')

def ink_width(text,root):
    f=face(root)
    m=f.getBestCmap()
    return sum(f['hmtx'][m[ord(c)]][0] for c in text)/f['head'].unitsPerEm

def title(root, dimensions, event, lang, folder, index):
    w,h=dimensions
    p=h>w
    a,b,y,de,en,*extra=event
    options=extra[0] if extra else {}
    if options.get('letter'):
        import brief
        return brief.make(root,dimensions,event,lang,folder,index,ink_width)
    lines=(de if lang=='de' else en).split('|')
    # Defaults reserve the lower third, right-hand buttons and the upper title rail.
    max_width=options.get('width',776 if p else 1160)
    cx=int(options.get('x',488 if p else 960))
    logo=options.get('logo')
    size=math.floor(min(options.get('size',76 if p else 69),(max_width-108)/max([ink_width(t,root) for t in lines]+[.1])))
    assert size >= (44 if p else 39), [lines,size]
    lh=round(1.05*size)
    rw=math.ceil(max(ink_width(t,root) for t in lines)*size)+96
    rh=lh*len(lines)+30
    if not any(lines): rw=rh=0
    ly=0
    lx=0
    if logo:
        lx=options.get('brand_width',620 if p else 796)
        ly=math.ceil(lx*292/965)
    pad=16
    cw=max(rw,lx)+pad*2
    ch=rh+ly+(12 if ly and rh else 0)+pad*2
    if cw%2:cw+=1
    if ch%2:ch+=1
    left=2*round((cx-cw/2)/2)
    top=2*round((y-ch/2)/2)
    limit=(66,269,902,1248) if p else (96,54,1824,1026)
    box=(left+pad-5,top+pad-4,left+cw-pad+5,top+ch-pad+5)
    assert box[0]>=limit[0] and box[1]>=limit[1] and box[2]<=limit[2] and box[3]<=limit[3], (box,lines)
    v=[f'<svg width="{cw}" height="{ch}" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {cw} {ch}">']
    if logo:
        path=root/'09-key-art/lettering'/('eisplanet-breit-'+logo+'.png')
        v.append(f'<image x="{(cw-lx)/2}" y="{pad}" width="{lx}" height="{ly}" xlink:href="data:image/png;base64,{base64.b64encode(path.read_bytes()).decode()}"/>')
    if rh:
        # A two-colour cut-paper bookmark, with a folded corner and a sprig.
        inverse=options.get('light',False)
        bg,ink,outline=('#FFF0CE','#103840','#15393E') if inverse else ('#103940','#FFF2D6','#FFF4D8')
        x=(cw-rw)/2
        y=ch-rh-pad
        path=(f'M18 2 Q{rw*.42} 6 {rw-18} 0 Q{rw+2} 0 {rw} 19 L{rw-2} {rh-16} '
            f'Q{rw-1} {rh+1} {rw-19} {rh} L16 {rh-2} Q-1 {rh-2} 1 {rh-21} L0 21 Q0 2 18 2Z')
        v.append(f'<g transform="translate({x} {y})"><path d="{path}" fill="#072A32" opacity=".27" transform="translate(0 6)"/>')
        v.append(f'<path d="{path}" fill="{bg}" stroke="{outline}" stroke-width="3.3" stroke-linejoin="round"/>')
        v.append(f'<path d="M1 22 Q0 2 18 2 L43 2 Q28 5 17 21 L2 39Z" fill="#F19B55"/>')
        v.append(f'<g transform="translate({rw-16} {rh-7}) rotate(-14)"><path d="M0 0 C-22 -1 -26 -12 -24 -20 Q-4 -21 0 0" fill="#B5CD63" stroke="#113C3E" stroke-width="2.7"/><path d="M-1 0 Q-1 -26 23 -27 Q25 -4 -1 0" fill="#81B85D" stroke="#113C3E" stroke-width="2.7"/><path d="M-14 -12L-1 0L13 -16M-1 0L-1 13" fill="none" stroke="#113C3E" stroke-width="3" stroke-linecap="round"/></g>')
        for j,line in enumerate(lines):
            v.append(f'<text x="{rw/2}" y="{round(16+lh*.50+size*.323+j*lh)}" font-family="Fira Sans" font-weight="700" font-size="{size}" fill="{ink}" text-anchor="middle">{html.escape(line)}</text>')
        v.append('</g>')
    v.append('</svg>')
    svg=''.join(v)
    folder.mkdir(parents=True,exist_ok=True)
    file=folder/f'{index:02}.png'
    file.with_suffix('.svg').write_text(svg,encoding='utf-8')
    file.write_bytes(resvg_py.svg_to_bytes(svg_string=svg,font_dirs=[str(root/'02-capture/fonts')],skip_system_fonts=True))
    return dict(png=file,x=left,y=top,start=a,end=b,safe=limit,ink=box,px=size)
