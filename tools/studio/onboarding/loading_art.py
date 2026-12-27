"""E184 original scenic loading art. Editable SVG sources + deterministic PNGs.
Authoring only: use existing resvg-py 0.6.0 (MIT OR Apache-2.0), Pillow.
No external images, logos or fonts. Shapes art-directed after E168 nature groups,
not intended as an actual game screenshot or simulation state.
"""
from pathlib import Path
import random, io, hashlib, argparse
import resvg_py
from PIL import Image
ROOT=Path(__file__).resolve().parents[3]/'assets/studio/e184'
DEF='''<defs>
<linearGradient id="sky" x2="0" y2="1"><stop stop-color="#152c47"/><stop offset=".54" stop-color="#689bad"/><stop offset="1" stop-color="#d6e4d3"/></linearGradient>
<linearGradient id="cold" x2="0" y2="1"><stop stop-color="#daeaf0"/><stop offset="1" stop-color="#70b1c6"/></linearGradient>
<linearGradient id="ocean" x2="0" y2="1"><stop stop-color="#3e7796"/><stop offset="1" stop-color="#143a4f"/></linearGradient>
<linearGradient id="darkice" x2=".3" y2="1"><stop stop-color="#91dae1"/><stop offset="1" stop-color="#326783"/></linearGradient>
<linearGradient id="warm" x2="0" y2="1"><stop stop-color="#ffe4a0"/><stop offset="1" stop-color="#d68b48"/></linearGradient>
<linearGradient id="steel" x2="0" y2="1"><stop stop-color="#91aeb6"/><stop offset="1" stop-color="#365464"/></linearGradient>
<radialGradient id="glow"><stop stop-color="#ffc76d" stop-opacity=".65"/><stop offset="1" stop-color="#ffc76d" stop-opacity="0"/></radialGradient>
<radialGradient id="sunhalo"><stop stop-color="#fff5c3" stop-opacity=".72"/><stop offset="1" stop-color="#fff5c3" stop-opacity="0"/></radialGradient>
</defs>'''
def p(d,fill,extra=''):return f'<path d="{d}" fill="{fill}" {extra}/>'
def e(x,y,rx,ry,c,op=1):return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{c}" opacity="{op}"/>'
def line(d,c,w=2,op=1):return f'<path d="{d}" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" opacity="{op}"/>'
def group(x,y,s,body):return f'<g transform="translate({x} {y}) scale({s})">{body}</g>'
def pine(x,y,s,shade=False):
 c=['#335e5e','#477f75','#72a595'] if not shade else ['#2b515b','#3e6970','#618e91']
 return group(x,y,s,e(3,0,31,9,'#25485a',.28)+p('M-3 -7L2 -138L8 -6Z','#6c6464')+p('M2 -151Q-10 -119 -27 -97L-16 -96Q-36 -76 -44 -55L-29 -57Q-48 -32 -51 -22Q-18 -9 5 -19Q31 -10 53 -24L33 -60L46 -56Q26 -86 17 -98L28 -99Z',c[0])+p('M2 -151Q-9 -119 -27 -97L1 -104L-40 -58L1 -70L-51 -22L7 -28L2 -151Z',c[1])+p('M2 -151L25 -105L7 -110L28 -80L9 -86L40 -34L6 -46Z',c[2])+p('M-8 -123Q1 -108 22 -105L5 -132L1 -151Z','#d4e6df', 'opacity=".62"'))
def rock(x,y,s):return group(x,y,s,e(0,0,50,12,'#32576c',.26)+p('M-44 -8L-35 -34 -11 -46 25 -44 45 -19 40 -7 0 3Z','#557b8b')+p('M-35 -34L-11 -46 25 -44 42 -20 2 -16Z','#a2c6c8')+p('M-34 -33L2 -16 0 3 -44 -8Z','#7295a0')+line('M-18 -37L-4 -29 17 -29','#d6e4e6',2,.6))
def beacon(x,y,s):return group(x,y,s,e(0,1,55,14,'#1d3348',.29)+p('M-28 -7L-18 -18 18 -18 28 -7 18 2 -19 2Z','#456875')+p('M-13 -21L-10 -122 10 -122 13 -21Z','url(#steel)')+p('M-14 -125L-18 -139 -11 -152 11 -152 18 -139 14 -125Z','#283d4b')+e(0,-138,58,50,'url(#glow)')+p('M-10 -145L10 -145 10 -130 -10 -130Z','url(#warm)')+line('M0 -155V-171','#8cb7ba',3)+line('M-2 -95V-25','#e7efe4',2,.7)+p('M-26 -34H26V-26H-26Z','#d29a55'))
def outpost(x,y,s):
 b=e(8,9,180,28,'#284858',.36)+p('M-163 -4L-153 -104 -57 -176 75 -177 154 -107 163 -4Z','#355569')+p('M-153 -104L-57 -176 75 -177 143 -112 -64 -108Z','#c6dfdd')+p('M-64 -108L-57 -176 75 -177 154 -107Z','#537b89')+p('M-153 -104H-64V-4H-163Z','#84b8be')+p('M-60 -106H152V-6H-60Z','#608c98')+p('M-149 -100H-65V-78H-149Z','#e7efdf')+p('M-30 -90H77V-6H-30Z','#253f4c')+p('M-24 -83H71V-6H-24Z','#d0b77b')+p('M-19 -78H65V-7H-19Z','#697e78')+p('M-12 -74H58V-7H-12Z','#223a46')
 for yy in (-67,-52,-37,-22):b+=line(f'M-10 {yy}H57','#8ca7a7',3)
 b+=p('M92 -92H136V-49H92Z','#213c4a')+p('M97 -87H131V-54H97Z','url(#warm)')+line('M113 -87V-54','#765742',2)+p('M-159 -7H154L180 10H-178Z','#aac6c7')+p('M-181 10H180V18H-181Z','#53717c')+p('M-70 -109H153V-101H-70Z','#1b4655')+p('M-158 -102H-62V-96H-158Z','#6e6f67')+e(115,-71,62,55,'url(#glow)')+line('M-104 -129L-43 -166 47 -166','#f0f3db',3,.8)
 return group(x,y,s,b)
def base():
 return '<rect width="1200" height="560" fill="url(#sky)"/>'+e(839,114,180,145,'url(#sunhalo)')+e(839,114,35,35,'#f9e6af')+p('M0 254L122 153 212 211 336 87 419 172 489 121 569 201 679 105 788 217 950 116 1022 170 1200 104V560H0Z','#46788d')+p('M0 286L135 196 234 260 366 134 471 234 573 167 682 229 801 147 939 252 1067 158 1200 238V560H0Z','#679fae')+p('M218 255L366 134 421 195 363 181 327 216 300 208Z','#b7d6d5')+p('M706 216L801 147 856 188 811 180 781 190Z','#c4ded9')+p('M950 240L1067 158 1114 189 1065 180 1029 202Z','#c5dcdb')+p('M0 291Q251 226 433 288T817 271T1200 263V560H0Z','#8cbabf')
def details(seed,n=55):
 rng=random.Random(seed); out=''
 for i in range(n):
  x=rng.randint(20,1180); y=rng.randint(320,555); l=rng.randint(5,22)
  out+=line(f'M{x} {y}q{l/2} -2 {l} 0','#e6f4ea',rng.choice([1,1.4,2]),rng.uniform(.15,.55))
 return out
def field():
 b=base()+p('M0 329Q173 238 349 296T706 304T1200 284V560H0Z','url(#cold)')+p('M0 403Q140 329 321 362T608 335 916 332T1200 340V560H0Z','#aacdd3')
 b+=p('M0 560Q100 453 209 444 345 434 439 372 528 350 691 354 888 382 1200 358V560Z','#668f9c')+p('M0 560Q171 448 299 459 445 456 578 372 742 375 881 402 1200 387V560Z','#779b9a')+p('M340 560Q400 519 481 479 587 433 647 418 722 403 808 427L898 560Z','#6c8e87')+p('M443 560Q541 489 666 459 737 439 812 462L853 560Z','#b0c6a9')
 for x,y,s in [(51,414,1.05),(153,370,.65),(268,359,.75),(368,326,.42),(904,330,.52),(1010,373,.9),(1143,435,1.22),(1187,390,.88)]:b+=pine(x,y,s,x>1000)
 for x,y,s in [(38,514,.92),(166,511,.52),(261,455,.5),(922,493,.7),(1101,524,1.2)]:b+=rock(x,y,s)
 b+=outpost(711,377,.72)+beacon(444,399,.58)+details(184)+p('M674 441Q731 407 798 443L845 477 798 506 703 488Z','url(#darkice)')+line('M678 442L737 459 777 445M737 459L733 484M778 445L807 470','#d7f0eb',2,.8)+line('M683 437Q730 412 783 435','#f2f7e9',4,.8)
 # Deliberate abstract footprints guide eye from clearing to outpost; illustration only.
 for x,y,s in [(523,529,1),(546,510,.9),(566,494,.8),(593,477,.72),(615,464,.64),(637,448,.58)]:b+=group(x,y,s,p('M-9 -7Q-13 3 -6 9L5 9Q10 1 4 -8Z','#426d76','opacity=".55"'))
 return b
def link():
 b=base()+p('M0 340Q180 273 350 304 474 336 570 359T822 330 1200 276V560H0Z','url(#ocean)')
 b+=p('M0 299Q147 260 300 319 386 353 434 401 402 457 303 480L0 560Z','#719b9f')+p('M0 299Q147 260 300 319 386 353 434 401 343 415 277 378 142 336 0 361Z','url(#cold)')+p('M1200 293Q999 274 854 314 782 340 750 396 791 465 908 473L1200 560Z','#4a7685')+p('M1200 293Q999 274 854 314 782 340 750 396 842 396 942 361 1084 326 1200 361Z','url(#cold)')
 for x,y,s in [(77,338,.83),(142,320,.64),(228,345,.47),(981,326,.65),(1069,342,.87),(1150,367,1.12)]:b+=pine(x,y,s)
 for x,y,s in [(74,436,.7),(189,417,.48),(1082,442,.92),(1143,480,1.1),(930,426,.62)]:b+=rock(x,y,s)
 b+=outpost(274,378,.54)+outpost(931,373,.55)+beacon(402,426,.83)+beacon(800,420,.82)
 # Two physically represented signal towers, luminous arcs as an illustration of connection.
 for y,w,op in [(257,3,.37),(237,2,.75),(216,1.6,.38)]:b+=line(f'M404 310Q600 {y} 800 305','#e7c77f',w,op)
 for x,y in [(477,302),(596,260),(721,295)]:b+=e(x,y,3,3,'#ffe0a2',.85)
 b+=p('M414 470L493 450 555 463 542 489 465 500Z','#9ed1d9')+p('M680 515L769 472 848 485 818 523 739 542Z','#75b7c8')+details(185,60)
 for y in [414,440,478,519,547]:b+=line(f'M468 {y}q70 -10 145 0t130 0','#80c6d5',2,.4)
 return b
def workshop():
 b=base()+p('M0 323Q153 258 348 305T715 286T1200 293V560H0Z','url(#cold)')+p('M0 560Q171 418 361 396T802 354T1200 347V560Z','#779c9e')+p('M0 560Q254 490 476 459T944 441T1200 431V560Z','#a6bcb5')
 for x,y,s in [(39,390,.99),(167,374,.57),(307,344,.52),(909,318,.46),(1129,393,1.21)]:b+=pine(x,y,s)
 b+=outpost(672,421,1.28)+beacon(399,459,.64)+rock(1029,493,.8)+rock(98,524,.85)
 # Workshop's foreground open parts bench and a small lit tool silhouette.
 b+=e(464,521,123,22,'#345d65',.38)+p('M374 476L391 457 545 457 565 476 548 490 375 490Z','#d2ae76')+p('M375 490H547V501H375Z','#6a6964')+p('M390 501H408V529H390ZM515 501H534V529H515Z','#45636c')+p('M429 453L461 441 477 448 448 462Z','#425d6a')+p('M463 442L488 431 498 436 477 448Z','#d8bc74')+e(492,435,52,36,'url(#glow)')+line('M410 474H519','#f2d5a0',2)+details(186)
 return b

def main():
 ap=argparse.ArgumentParser();ap.add_argument('--check',action='store_true'); a=ap.parse_args()
 for name,fn in [('field',field),('link',link),('workshop',workshop)]:
  data=f'<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="560" viewBox="0 0 1200 560">{DEF}{fn()}</svg>\n'
  png=resvg_py.svg_to_bytes(svg_string=data)
  im=Image.open(io.BytesIO(png)).convert('RGB'); buf=io.BytesIO();im.save(buf,format='PNG',optimize=True)
  for ext,raw in [('svg',data.encode('utf8')),('png',buf.getvalue())]:
   path=ROOT/f'{name}.{ext}'
   if a.check:assert path.read_bytes()==raw, str(path)
   else:path.write_bytes(raw)
   print(path.name,hashlib.sha256(raw).hexdigest(),len(raw))
if __name__=='__main__':main()
