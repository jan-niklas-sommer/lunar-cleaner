from pathlib import Path
import random, sys

OUT=Path(__file__).resolve().parents[1]
SRC=OUT/'source'
INK='#24484A'
def path(d,f='none',s='none',w=1,extra=''):
    return f'<path d="{d}" fill="{f}" stroke="{s}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round" {extra}/>'
def ellipse(x,y,rx,ry,c,extra=''):
    return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{c}" {extra}/>'
def group(content,id):return f'<g id="{id}">{content}</g>'
def master(name,w,h,body,desc):
    if (SRC/(name+'.svg')).exists() and '--rebuild-masters' not in sys.argv: return
    (SRC/(name+'.svg')).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><title>{desc}</title>{body}</svg>',encoding='utf-8')
def dashes(d,c,w,l):return path(d,s=c,w=w,extra=f'stroke-dasharray="{l}"')
def pigment(seed,n,x0,y0,x1,y1):
    r=random.Random(seed); a=[]
    for i in range(n):
        x,y=r.uniform(x0,x1),r.uniform(y0,y1)
        if i%7==0:
            a.append(path(f'M{x:.1f} {y:.1f}l{r.uniform(1,3):.1f} -.3',s='#956D4A',w='.72',extra='opacity=".14"'))
        else:
            a.append(ellipse(f'{x:.1f}',f'{y:.1f}',f'{r.uniform(.35,1.3):.2f}',f'{r.uniform(.26,.65):.2f}', '#B99865' if i%3 else '#FFFFFF', 'opacity=".25"'))
    return ''.join(a)
cover='M48 27Q68 16 117 20C223 12 374 23 490 15Q537 14 552 29Q568 44 567 83L572 271Q569 359 578 508L581 647Q580 667 559 676Q480 686 396 680L116 689Q72 690 43 681Q27 675 24 650L17 150Q15 70 23 48Q28 33 48 27Z'
paper='M63 40Q95 29 142 30C239 25 337 37 442 24Q486 20 535 28Q550 30 552 50Q555 113 553 190L558 357Q557 491 566 624L564 646Q559 658 542 659L449 661Q328 657 232 668L121 673Q84 673 58 665Q41 658 43 633L36 179Q33 78 39 61Q43 48 63 40Z'
def alpine():
    # Indigo-dusted, hand-carved glacier on inside back cover. Low in margin, not behind type.
    a=path('M406 642q27-7 54-26l17 9 23-26 20 15 11-6 28 31-3 10-144 5z','#C8D7C8')
    a+=path('M439 639l21-21 17 10 23-28 20 16 11-7 24 28-23-18-10 5-18-15-13 22-11 0-5 5-11-7z','#779B93')
    a+=path('M483 623l17-23 13 10-9-3-7 12-1-5z','#F9F4DC')
    for x,y,z in [(532,636,1),(546,639,.8),(520,642,.59),(421,643,.52),(432,638,.78),(537,651,.58)]:
        a+=f'<g transform="translate({x} {y}) scale({z})">'+path('M-1 6V-21M0-19l-4 8 4-2 4 2-4-8M0-14l-7 9 7-2 7 2-7-9M0-7l-8 9 8-2 8 2-8-9',s='#588781',w='1.8')+'</g>'
    a+=path('M403 652q18-4 32-1t22-1m20 1q26-7 44-5m-61-4 7-2',s='#769B91',w='1.3')
    return a
def book():
    a='<defs><clipPath id="paper">'+path(paper,'white')+'</clipPath></defs>'
    a+=group(path(cover,'#233C46',extra='transform="translate(2 5)" opacity=".37"')+path(cover,'#2C6264','#28494E',3.3)+path('M48 36Q26 44 27 91L34 621Q34 658 48 671L61 675Q47 656 47 630L42 117Q38 58 54 42Z','#54837D')+dashes('M45 45Q28 60 31 130L37 638Q39 671 58 675Q92 686 160 679L467 671Q541 675 564 664','#A6C6AB',1.8,'5 7'),'teal-bound-linen-cover')
    for y,c,angle in [(98,'#EB9B6B',-3),(182,'#79BDB7',2),(264,'#E9CB78',-2)]:
        a+=f'<g transform="rotate({angle} 558 {y})">'+path(f'M544 {y}q11-4 25-2l13 0q5 1 5 5l1 35q0 5-7 6l-37-1z',c,'#5C6656',1.8)+path(f'M573 {y+9}l7 0m-6 6 6 0',s='#694F40',w='1.25',extra='opacity=".55"')+'</g>'
    a+=path(paper,'#AEC6B7','#435D56',2.4,extra='transform="translate(5 6)"')+path(paper,'#E6D1A5','#AD9874',1.2,extra='transform="translate(3 3)"')+path(paper,'#FFF1CF','#625F51',2)
    a+='<g clip-path="url(#paper)">'+path('M33 44Q56 25 83 27Q62 39 61 96L67 647Q69 674 84 680L42 676Z','#EDD9B6')+pigment(71,470,40,25,570,674)+alpine()+'</g>'
    for j,y in enumerate([99,276,443,604]):
        a+=ellipse(54,y+1,7,8,'#C0A780')+ellipse(53,y,4.2,4.8,'#695F4A')+path(f'M22 {y-5}Q29 {y-12} 43 {y-7}L53 {y}',s='#354E50',w=6)+path(f'M22 {y-6}Q31 {y-12} 41 {y-8}L52 {y-1}',s='#D2A66C',w=3.1)
    a+=path('M88 51l43-4m-30 8 9-1M360 39q19 1 38-1M78 646q20 9 39 7m-28 5 11 1',s='#CCA674',w='1.35',extra='opacity=".7"')
    a+=path('M546 47q3 10 1 31l-4-11z','#DECDAA',extra='opacity=".6"')
    master('fieldbook',600,704,a,'Expeditions-Feldbuch aus Leinen und warmem Zeichenpapier')
book()

strip='M18 10Q41 6 69 8C141 6 198 10 260 7Q328 3 400 8Q415 8 423 13L432 26Q436 35 432 46L424 57Q418 62 399 62C303 64 244 60 167 64L51 64Q23 64 14 57Q8 52 7 42L7 29Q8 17 18 10Z'
def buttons():
    for name,paper,hem,thread in [('primary','#F5B272','#B8744D','#FBD59B'),('rest','#D5E8D9','#8FAFA6','#F2F1D8'),('hot','#BADFCC','#759F90','#FCF5D6'),('down','#EAA56A','#AE754F','#F9C98C'),('disabled','#E0DECB','#C3C2AD','#F1ECD8')]:
        shift=3 if name=='down' else 0
        a=f'<defs><clipPath id="strip">{path(strip,"white")}</clipPath></defs>'
        a+=path(strip,hem,INK,1.4,extra='transform="translate(0 3)"' if not shift else '')
        art=path(strip,paper,'#849486' if name=='disabled' else '#4D6962',1.8)
        art+=path('M18 18q10-6 28-6l45-1m27 0 11-.1m210-.4q47-2 68 2M416 56q-9 3-30 3',s=thread,w=2)
        art+='<g clip-path="url(#strip)">'+pigment(30,68,9,7,430,64)+'</g>'
        # Edge only: all center and icon territory remain live type / icon safe.
        for x,y in [(15,32),(15,39),(417,30),(419,35),(416,40)]:
            art+=ellipse(x,y,1.2,.9,hem)
        if name=='disabled':
            art+=path('M394 43l9-13m-4 14 9-13',s='#959E91',w=1.6)
        a+=f'<g transform="translate(0 {shift})">{art}</g>'
        master('button-'+name,440,72,a,'Bedienlasche / '+name)
    outer='M17 7Q41 3 68 5C141 3 198 7 259 4Q327 0 400 5Q419 5 427 12L435 24Q440 36 436 47L429 59Q421 66 399 66C300 67 243 64 166 67L51 68Q22 68 11 60Q4 54 3 43L3 28Q4 14 17 7Z'
    a=path(outer,s='#FFFAE3',w=6)+path(outer,s='#1A6869',w=3.1)
    # Pencil edge, notch hints for keyboard focus; not color alone.
    a+=path('M24 3l18-1m-21 66 14 1M391 1l17 1m-18 65 15-1',s='#244F54',w=1.8)
    master('focus-ring',440,72,a,'Tastaturfokus: heller und tintenfarbener Außenstrich')
    a=path('M15 49q-4-10-2-22l4-8M424 49q4-8 3-17m-11 20Q361 56 303 53T177 55L35 56',s='#A04939',w=2.8)
    a+=path('M395 21l8 13h-17z','#F3B292','#954631',1.4)+path('M394.7 25.5v3.7m0 1.8v.2',s='#753D35',w=1.6)
    master('error-ring',440,72,a,'Ungültige Eingabe: innere Rötelmarke und Warnzeichen')
buttons()
def badge(name,body):
    master('icon-'+name,64,64,body,'Feldbuch-Signet '+name)
def helmet(x,y,scale,fill):
    b=path('M7 29q0-13 9-20 8-7 17-3 13 5 13 20l-1 8q-3 9-18 10-17 1-20-10z',fill,INK,2.4)
    b+=path('M14 23q7-4 23-3 5 1 5 6-1 10-14 11-11 1-15-6-2-5 1-8z','#477278',INK,2)
    b+=path('M18 25q4-2 10-2m4 0h3',s='#EAF1D4',w=2.3)+path('M21 12q5-4 10-2M6 38l4-2m23 6 5-2',s='#6D8376',w=1.6)
    return f'<g transform="translate({x} {y}) scale({scale})">{b}</g>'
badge('solo',helmet(1,3,1.2,'#F6E3A9')+path('M45 52l4 4 9-11',s=INK,w=3))
badge('duo',helmet(-2,1,.87,'#8CC5C3')+helmet(20,18,.85,'#F3CC9E'))
badge('settings',path('M48 6q-12-1-17 9-3 6-2 12L11 44q-7 6-3 12 4 7 11 3L40 37q10 1 15-8 4-6 2-14l-11 9-7-6z','#81B7AA',INK,2.5)+ellipse(14.5,51.5,2.6,2.6,'#F9E8BF')+path('M22 44l11-12m12-2q6-1 8-6',s='#DDF0CD',w=2)+path('M14 9v8m-4-4h8',s='#B27A4D',w=2.4))
badge('back',path('M13 18l16-10-2 10q16 0 22 7 9 10 3 26-1-13-10-18-6-4-18-3l-1 10L7 24z','#F0C88B',INK,2.8)+path('M15 23l8-6m8 6q9 0 14 4',s='#FFF0CA',w=2))
def sticker():
    original=(OUT.parents[2]/'ui/svg/heater/erklaeren.svg').read_text(encoding='utf-8-sig')
    art=original[original.index('<defs>'):original.rindex('</svg>')]
    a=path('M12 41Q13 23 36 22Q43 8 61 11Q75 8 86 21Q94 14 108 20Q124 25 118 44Q122 58 110 67Q110 88 102 101L106 109Q93 117 71 116L52 114Q37 121 23 112L25 101Q16 101 9 92Q4 85 10 77Q2 60 12 51Z','#8C9C8D',extra='opacity=".45" transform="translate(1 3)"')
    a+=path('M12 41Q13 23 36 22Q43 8 61 11Q75 8 86 21Q94 14 108 20Q124 25 118 44Q122 58 110 67Q110 88 102 101L106 109Q93 117 71 116L52 114Q37 121 23 112L25 101Q16 101 9 92Q4 85 10 77Q2 60 12 51Z','#FBF8DB','#A29978',1.0)
    # Actual E149 art, not a second mascot or a redrawn imitation. Grip stays legible.
    a+=f'<g transform="translate(-1 0) scale(.408)">{art}</g>'
    a+=path('M43 14l20-8 5 9-23 7z','#DFBE72',extra='opacity=".78"')+path('M49 14l11-4',s='#F6E4AE',w=1.4)
    master('glutchen-sticker',128,128,a,'Glütchen: E149 Original mit Papierbeschnitt')
sticker()
if __name__=='__main__':
    import resvg_py
    files=sorted(SRC.glob('*.svg'))
    for src in files:
        svg=src.read_text(encoding='utf-8')
        dest=OUT/(src.stem+'.png')
        data=resvg_py.svg_to_bytes(svg_string=svg,skip_system_fonts=True,dpi=96)
        if not dest.exists() or dest.read_bytes()!=data:dest.write_bytes(data)
    print(f'{len(files)} editable sources and native PNGs')
