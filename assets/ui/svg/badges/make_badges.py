"""E164 original Cozy expedition patches. Pencil/vector authoring only.
No external images, fonts or imported E185 art. Render with pinned existing resvg-py and Pillow.
Editable SVG masters are generated from these individually drawn paths.
"""
from pathlib import Path
from io import BytesIO
import argparse, hashlib, json, random
from PIL import Image, ImageDraw, ImageFont
import resvg_py
ROOT=Path(__file__).parent
INK='#173D42'; PAPER='#FFF1CF'; CREAM='#FAE6B5'; MINT='#D5E8D9'; SKY='#B9DCE0'; ICE='#84B8C6'; BLUE='#4B8394'; APR='#F5B272'; RUST='#B56A4C'; LILAC='#C5B9CD'; PLUM='#817D9D'; GREEN='#5D9073'; SAND='#CBAF82'; DARK='#476668'; YELLOW='#F4D687'
MOTIFS={'breath':'Erster Atemzug / First Breath','first_vein':'Erste Ader / First Vein','coop':'Zusammen / Together','fleet':'Flotte / Fleet','research':'Forschung / Research','orbit':'Orbit / Orbit','prestige':'Neuanfang / New Horizons','mundgeruch':'Mundgeruch / Bad Breath','leicht_uebertrieben':'Leicht übertrieben / Slight Overkill'}
STATES=('locked','started','earned'); SIZES=(24,48,96,192)
def p(d,fill=INK,s=INK,w=3,other=''):return f'<path d="{d}" fill="{fill}" stroke="{s}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round" {other}/>'
def l(d,s=INK,w=3,other=''):return p(d,'none',s,w,other)
def el(x,y,rx,ry,c,s=INK,w=2.8,other=''):return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{c}" stroke="{s}" stroke-width="{w}" {other}/>'
def r(x,y,w,h,rx,c,s=INK,sw=2.8):return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{c}" stroke="{s}" stroke-width="{sw}"/>'
def star(x,y,scale=1,c=CREAM):return f'<g transform="translate({x} {y}) scale({scale})">'+p('M0 -8Q2 -2 8 0Q2 2 0 8Q-2 2 -8 0Q-2 -2 0 -8Z',c,INK,1.3)+'</g>'
def group(body,x=0,y=0,s=1):return f'<g transform="translate({x} {y}) scale({s})">{body}</g>'
def pebble(x,y,s=1):return group(p('M-7 5L-9-1-3-7 5-6 10 0 6 6Z',ICE,INK,2)+l('M-4-3L3-4 5 0',PAPER,1.6),x,y,s)
def hill():return p('M20 124Q48 110 67 117T110 116Q145 103 172 122L172 151 20 151Z',MINT,'none')+l('M24 128q24-9 49-6m69-5q14 1 24 7',BLUE,1.6)
def shard(x,y,s=1,color=ICE):return group(p('M-11 13L-14-6 0-25 12-10 14 13 0 20Z',color,INK,2.4)+p('M0-25L4-8 0 20-11 13-14-6Z',PAPER,INK,1.8)+p('M4-8L12-10 14 13 0 20Z',BLUE,INK,1.8)+l('M-8-4L0-12',CREAM,2),x,y,s)
def astronaut(x,y,s=1,body=APR,flip=False):
 h=(p('M-23 23Q-30 4-17-9Q-14-28 3-30 22-29 28-10Q36 9 23 24L19 34-18 34Z',body,INK,3.8)+p('M-18-11Q-8-23 7-21 23-19 26-4L20 12 7 15-10 9Z',MINT,INK,3)+p('M-9-6Q2-14 16-8L20 3 12 11 2 10-7 4Z',CREAM,INK,2.3)+el(11,-1,2.6,3.5,INK,'none')+l('M7-5q4-3 8 0',INK,1.6)+p('M-22 21Q0 28 24 18L25 29Q0 39-22 30Z',BLUE,INK,3)+l('M-12-19q7-6 15-6',PAPER,3)+p('M-22 30L23 29 28 43-27 43Z',body,INK,3)+r(-1,30,11,8,2,PAPER,INK,2)+l('M-15 33v7m33-8v6',INK,1.5))
 return f'<g transform="translate({x} {y}) scale({-s if flip else s} {s})">{h}</g>'
def breath():
 return hill()+astronaut(60,77,1.12,ICE)+p('M84 81Q97 72 106 79Q113 68 123 75Q130 69 140 77Q147 83 142 91Q151 98 142 105Q131 111 123 105Q112 116 102 106Q89 105 93 93Z',PAPER,INK,3)+l('M98 88q12-8 20-3m-14 14q12 6 21-2',BLUE,3)+shard(143,111,.65)+p('M129 132q16-10 33-1l-9 8-20 1Z',SKY,INK,2)+star(151,65,.7,APR)
def bad_breath():
 # Unmistakable ridiculous puffy cheeks and a little mint-colored stink cloud.
 body=p('M28 117Q15 95 27 66Q37 44 61 47 82 45 97 66L98 89 83 114 83 131 35 135Z',ICE,INK,4)+p('M37 67Q53 51 77 58L91 75 84 94 67 103 46 95Z',MINT,INK,3)+p('M48 72Q68 59 83 73L91 83Q99 93 88 100L76 105 58 99Z',CREAM,INK,3.2)+el(70,79,3.5,4.7,INK,'none')+l('M65 70q5-6 10 0',INK,2.3)+el(84,91,9,7,APR,INK,2.4)+p('M92 88q5-3 8 2l-5 5z',RUST,INK,2.3)+l('M36 58q12-9 23-8',PAPER,4)+p('M31 119q22 9 52-5l-1 16-47 7z',BLUE,INK,3)+l('M49 128v5m13-9v5',PAPER,2)
 cloud=p('M97 92Q104 83 114 85Q111 71 124 69Q135 62 142 74Q154 69 161 82Q173 89 162 100Q158 108 146 105Q139 118 124 107Q112 115 105 104Z',MINT,INK,3.4)+l('M110 92q9-8 16-3m4-8q10-8 13 1m-20 18q8 6 17-3',GREEN,2.8)+star(152,63,.7,YELLOW)+l('M133 54q-6-5-2-10m21 9q6-5 1-10',RUST,2.4)
 return hill()+body+cloud+shard(143,128,.5,LILAC)
def vein():
 return p('M23 126L31 108 49 103 54 87 75 80 96 87 111 75 136 89 140 107 164 119 151 137 111 148 66 142 32 139Z',SAND,INK,3.8)+p('M32 126l29-21 20 8 14 19 24-20 35 9-14 17-41 8-47-5Z',RUST,INK,2.4)+shard(60,105,.65,LILAC)+shard(93,92,1.43,ICE)+shard(130,113,.83,LILAC)+star(63,58,1,CREAM)+star(128,52,.65,APR)+l('M42 135l7-1m60 9 9-3m-47-10 6 4m74-27 7 3',PAPER,2.4)
def coop():
 return hill()+astronaut(53,78,.92,ICE)+astronaut(139,77,.92,APR,True)+p('M55 114Q72 107 88 105L105 94 114 98 118 108 105 119 84 128 65 130Z',ICE,INK,3.5)+p('M137 113Q120 107 106 105L97 95 87 98 84 109 96 120 115 129 135 131Z',APR,INK,3.5)+p('M85 99l10-4q5 1 10 6l12 9-11 12-12-7-10-7Z',CREAM,INK,3)+l('M94 103l12 9m-17-3 10 7',RUST,2)+star(96,44,1.15,YELLOW)+star(124,48,.5,PAPER)
def truck(x,y,s=1,c=APR):
 return group(p('M-35-9L-32-24-9-28 7-18 30-17 36-8 36 7-34 7Z',c,INK,3)+p('M-27-23l18-1 8 11-27 0Z',SKY,INK,2.4)+p('M5-15h25v12H4Z',BLUE,INK,2.1)+el(-21,7,9,9,INK,INK,2)+el(22,7,9,9,INK,INK,2)+el(-21,7,3.5,3.5,SAND,'none')+el(22,7,3.5,3.5,SAND,'none')+r(-36,-7,8,7,2,CREAM,INK,1.5)+l('M-8-8h8m11 10h14',PAPER,2),x,y,s)
def fleet():
 return p('M20 78q34-30 143-24l8 24-90 12-51 26Z',MINT,'none')+p('M39 88q48-33 132-18l-8 23-110 9Z',SAND,'none')+p('M27 109q54-25 143-19l-1 24-129 17Z',MINT,'none')+p('M18 127q49-28 157-17l-10 34-125 9Z',SAND,'none')+el(117,75,29,4,DARK,'none',other='opacity=".28"')+truck(117,64,.78,ICE)+el(121,103,34,5,DARK,'none',other='opacity=".28"')+truck(121,89,.98,GREEN)+el(75,132,43,5,DARK,'none',other='opacity=".38"')+truck(75,115,1.18,APR)+l('M35 139q36 8 64 1m35-17 18-3m-81-65 11-2',PAPER,2.3)+star(49,56,.85,APR)
def research():
 return p('M34 129Q80 125 157 128L151 142 36 142Z',SAND,INK,3.1)+p('M50 124Q58 105 86 103L118 98 126 116 131 129 49 129Z',BLUE,INK,3.6)+p('M75 103Q45 74 64 53L85 42 100 52 77 71Q68 82 95 96L104 106Z',APR,INK,4)+p('M88 46L111 64 102 78 78 61Z',MINT,INK,3)+p('M103 68l11 8-9 14-10-7Z',INK,INK,2)+p('M79 94h49l3 9-49 2Z',CREAM,INK,3)+shard(112,91,.44,ICE)+p('M136 83L143 83 143 96 155 115Q158 128 142 129 126 128 130 116L136 96Z',PAPER,INK,3)+p('M132 113q10-6 20 0l1 10-17 2Z',APR,INK,1.8)+l('M143 88v9m-5 19 5-3',PAPER,2)+star(126,46,.7,YELLOW)
def orbit():
 return el(93,95,52,48,SKY,INK,3.6)+p('M45 95Q57 70 84 76T135 82L140 112Q123 138 88 143L53 125Z',ICE,INK,2.5)+p('M50 75l17-16 19-9 7 10-11 14-20 4Z',MINT,INK,2.2)+p('M97 100l21-11 20 5-4 15-21 17-20-8Z',MINT,INK,2.2)+l('M27 104Q65 29 144 47Q177 57 155 86',PLUM,3.2,other='stroke-dasharray="5 5"')+group(p('M-14-10L10-10 14 10-14 10Z',CREAM,INK,3)+p('M-34-4L-15-4-15 7-34 7Z',BLUE,INK,2.3)+p('M14-4h19v11H14Z',BLUE,INK,2.3)+l('M-25-3v10m49-10v10',PAPER,1.5)+el(0,0,6,6,APR,INK,2)+l('M0-10v-10',INK,2.2)+el(0,-21,3,3,APR,INK,1.5),139,47,.87)+star(40,47,.65,YELLOW)+star(153,108,.7,PAPER)
def overkill():
 # An absurd giant warm sunbeam from orbit illuminating a tiny ice chip.
 # Nontechnical, whimsical award art only.
 return hill()+p('M34 40L142 41 126 68 49 68Z',PLUM,INK,3.6)+p('M46 41l12-12h57l16 12Z',CREAM,INK,3)+p('M28 53l-11-8 3-12 30 3-1 13Z',BLUE,INK,3)+p('M136 51l20-15 14 2 4 14-33 10Z',BLUE,INK,3)+p('M60 67H123L150 129Q96 146 44 129Z',APR,'none')+p('M77 69h28l19 60Q96 138 71 129Z',PAPER,'none')+l('M64 72l-18 51m80-48 18 42',RUST,2.5,other='stroke-dasharray="8 6"')+el(96,130,29,8,YELLOW,'none')+shard(96,126,.38,ICE)+star(97,97,.7,PAPER)+l('M30 119l-5-9m4 8-9 1m143 0 7-9m-5 13 9 1',INK,2.2)+star(153,72,.5,PAPER)
def prestige():
 return el(94,103,50,43,MINT,INK,2.8)+p('M34 120Q73 96 142 116L133 146H47Z',ICE,INK,3)+p('M65 46Q92 39 118 48L116 82Q109 102 94 106 72 99 65 80Z',APR,INK,3.5)+p('M65 57Q42 47 41 69T72 89M118 57Q141 48 142 67T115 87','none',INK,5)+p('M72 56Q61 50 51 55L50 69 62 78Z',YELLOW,INK,2.2)+p('M116 57q12-8 19 1l-1 13-11 8z',YELLOW,INK,2.2)+p('M88 103l12 0 0 19 15 5-2 10H76l-3-10 15-5Z',YELLOW,INK,3)+star(94,74,1.65,PAPER)+l('M76 58q7-4 16-3m-7 75 19 0',PAPER,2.5)+star(45,42,.75,APR)+star(143,42,.65,PAPER)+p('M45 117l-12-8 4 12-9 3 18 2z',GREEN,INK,1.7)+p('M142 118l14-10-5 13 12 3-20 3z',GREEN,INK,1.7)
DRAW={'breath':breath,'first_vein':vein,'coop':coop,'fleet':fleet,'research':research,'orbit':orbit,'prestige':prestige,'mundgeruch':bad_breath,'leicht_uebertrieben':overkill}
OUTER='M39 17Q91 7 149 16Q170 20 178 47L181 119Q180 140 160 153L125 170Q101 179 78 170L29 149Q12 139 11 115L12 53Q12 28 39 17Z'
INNER='M42 28Q93 17 147 27Q164 30 168 51L169 113Q169 132 150 143L121 156Q99 165 80 157L36 139Q23 130 23 112L24 54Q26 35 42 28Z'
def vector(id,state):
    rng=random.Random(494+list(MOTIFS).index(id)*37)
    accents=''.join(l(f'M{x:.1f} {y:.1f}q{a*.4:.1f} {-a*.25:.1f} {a:.1f} -.3',rng.choice([PAPER,'#8C7756',BLUE]),rng.uniform(.7,1.1),other='opacity=".23"') for x,y,a in [(rng.uniform(24,166),rng.uniform(28,154),rng.uniform(1.6,4.3)) for _ in range(83)])
    rim={'locked':'#B7BCAD','started':CREAM,'earned':APR}[state];wash={'locked':'#E9E5CF','started':'#E9F0D8','earned':MINT}[state]
    ribbon= p('M43 149L43 181 62 175 78 186 91 161Z',APR,INK,3)+l('M49 160v15m17-10 6 10',CREAM,2.5) if state=='earned' else ''
    shadow=p(OUTER,SAND,'none',other='transform="translate(1 5)" opacity=".65"')
    frame=shadow+ribbon+p(OUTER,rim,INK,3.6)+p(INNER,wash,INK,2.7)+l('M38 23Q89 13 147 22Q164 27 171 46M17 56L17 111Q19 130 32 141',PAPER,2.7)+l('M32 30Q96 15 159 32M27 125q5 11 22 17m65 17 25-11',INK,1.5,other='stroke-dasharray="2 5" opacity=".62"')
    if state=='locked':mark=el(155,146,24,24,'#E1DFCD',INK,3)+l('M144 145v-8q0-12 11-12t11 12v8',INK,5)+r(139,140,32,25,5,DARK,INK,2)+el(155,149,3,3,PAPER,'none')+l('M155 150v6',PAPER,3)
    elif state=='started':mark=el(155,146,24,24,CREAM,INK,3.6)+el(155,146,16,16,MINT,INK,2.2)+l('M155 134v12l9 5',INK,3.5)+l('M141 127q13-8 25 0',RUST,3.3,other='stroke-dasharray="4 5"')+star(171,129,.65,APR)
    else:mark=el(155,146,24,24,APR,INK,3.5)+el(155,146,17,17,PAPER,INK,1.7)+l('M145 145l7 8 15-16',GREEN,5.4)+star(173,125,.65,YELLOW)
    opacity='0.58' if state=='locked' else '1'
    motif=DRAW[id]()
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 192 192" role="img"><title>{MOTIFS[id]} – {state}</title><desc>Original hand-drawn Eisplanet expedition patch; independent visible state marker.</desc><defs><clipPath id="well"><path d="{INNER}"/></clipPath></defs><g id="frame">{frame}</g><g clip-path="url(#well)" opacity="{opacity}" id="illustration">{motif}</g><g clip-path="url(#well)" id="pencil">{accents}</g><g id="state_marker">{mark}</g></svg>\n'
def export(check=False):
    hashes={}
    for id in MOTIFS:
        for state in STATES:
            text=vector(id,state).encode('utf-8'); file=ROOT/f'{id}-{state}.svg'
            image=Image.open(BytesIO(resvg_py.svg_to_bytes(svg_string=text.decode()))).convert('RGBA')
            assert image.size==(192,192)
            outputs={file:text}
            for size in SIZES:
                im=image if size==192 else image.resize((size,size),Image.Resampling.LANCZOS)
                stream=BytesIO();im.save(stream,'PNG',compress_level=9);outputs[ROOT/'raster'/f'{id}-{state}-{size}.png']=stream.getvalue()
            for file,data in outputs.items():
                hashes[str(file.relative_to(ROOT)).replace('\\','/')]=hashlib.sha256(data).hexdigest()
                if check:assert file.read_bytes()==data, str(file)
                else:file.parent.mkdir(exist_ok=True,parents=True);file.write_bytes(data)
    file=ROOT/'hashes.json';data=(json.dumps(hashes,sort_keys=True,indent=2)+'\n').encode()
    if check:assert file.read_bytes()==data
    else:file.write_bytes(data)
    print(f'{len(MOTIFS)*3} independently editable SVGs, {len(MOTIFS)*3*len(SIZES)} alpha PNGs; {len(hashes)} exact SHA-256 sources checked')
def contact():
    try:
        font=ImageFont.truetype(str(ROOT.parents[2]/'fonts/FiraSans-Regular.ttf'),15);bold=ImageFont.truetype(str(ROOT.parents[2]/'fonts/FiraSans-Bold.ttf'),22);small=ImageFont.truetype(str(ROOT.parents[2]/'fonts/FiraSans-Regular.ttf'),12)
    except OSError:
        font=ImageFont.load_default(size=15);bold=ImageFont.load_default(size=22);small=ImageFont.load_default(size=12)
    width=1600;height=844;im=Image.new('RGB',(width,height),PAPER);d=ImageDraw.Draw(im);d.rounded_rectangle((14,14,width-14,height-14),radius=20,outline=INK,width=3,fill='#F6E9C9');d.text((36,30),'EISPLANET  /  EXPEDITION FIELD BOOK',font=bold,fill=INK);d.text((36,64),'Original pocket-sized achievement patches • locked / in progress / earned • native 24 px and 48 px checks',font=font,fill=DARK)
    col=155; x0=155
    for i,(id,title) in enumerate(MOTIFS.items()):
        x=x0+i*col; name=title.split(' / ')[0];d.text((x+col/2,104),name,font=font,fill=INK,anchor='mm')
        for j,state in enumerate(STATES):
            y=123+j*180;cell=Image.new('RGBA',(width,height),(0,0,0,0));badge=Image.open(ROOT/'raster'/f'{id}-{state}-192.png').resize((148,148),Image.Resampling.LANCZOS);im.paste(badge,(x+3,y),badge)
            if i==0:d.text((24,y+75),('LOCKED','IN PROGRESS','EARNED')[j],font=font,fill=INK)
        for j,size in enumerate((24,48)):
            badge=Image.open(ROOT/'raster'/f'{id}-earned-{size}.png');im.paste(badge,(x+25+60*j,692),badge)
        d.text((x+col/2,756),'24 / 48 px',font=small,fill=DARK,anchor='mm')
    d.text((36,797),'Hand-drawn vector silhouettes, muted pigment, embossed paper edges and a distinct shape marker for each state. Artwork proof only.',font=font,fill=INK)
    out=ROOT/'Cozy-Badges-Contact.jpg';im.save(out,quality=95,subsampling=0);print(out)
if __name__=='__main__':
    a=argparse.ArgumentParser();a.add_argument('--check',action='store_true');a.add_argument('--contact',action='store_true');args=a.parse_args();export(args.check)
    if args.contact:contact()
