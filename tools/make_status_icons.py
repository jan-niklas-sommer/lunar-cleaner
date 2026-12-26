"""E147 original status icon geometry. Produces editable standalone SVGs.
No external paths, fonts, downloads or embedded raster artwork.
Rebuild sources only: python tools/make_status_icons.py --output assets/ui/svg/status
Use the canonical E145 SVG exporter for raster images.
"""
from pathlib import Path
import argparse, html

# Shared E145 color roles; added ordered ice tones only for semantically distinct strata.
NIGHT='#102737'; STEEL='#396478'; ICE='#76D8EB'; SNOW='#EAF7FA'; HEAT='#FFB45F'; ALERT='#FF917B'
PALETTE={'dark':NIGHT,'steel':STEEL,'ice':ICE,'snow':SNOW,'heat':HEAT,'alert':ALERT,
         'mid':'#A6DDE8','blue':'#388EBD','shadow':'#213D50','alien':'#B7D989','ancient':'#ABBAB3',
         'coin':'#F9D29A','none':'none','line':NIGHT,'light':SNOW,'outer':'#A6DDE8','precip':'#76D8EB','ray':'#FFB45F'}
LIGHT_PALETTE={**PALETTE,'snow':'#D9EDF0','ice':'#5BBFD4','mid':'#97C9D7','heat':'#F59D3C','alert':'#E97764','coin':'#F2C27D','outer':STEEL,'precip':'#396478','ray':'#9B5420'}

class Icon:
    def __init__(self): self.parts=[]
    def shape(self, tag, attrs, fill='none', stroke='line', sw=3, mono='outline'):
        self.parts.append((tag,attrs,fill,stroke,sw,mono))
    def p(self,d,fill='none',stroke='line',sw=3,mono='outline'):
        self.shape('path',{'d':d},fill,stroke,sw,mono)
    def c(self,x,y,r,fill='none',stroke='line',sw=3,mono='outline'):
        self.shape('circle',{'cx':x,'cy':y,'r':r},fill,stroke,sw,mono)
    def r(self,x,y,w,h,rx,fill='none',stroke='line',sw=3,mono='outline'):
        self.shape('rect',{'x':x,'y':y,'width':w,'height':h,'rx':rx},fill,stroke,sw,mono)
    def e(self,x,y,rx,ry,fill='none',stroke='line',sw=3,mono='outline'):
        self.shape('ellipse',{'cx':x,'cy':y,'rx':rx,'ry':ry},fill,stroke,sw,mono)
    def line(self,d,c='line',w=3): self.p(d,'none',c,w)
    def tint(self,d,c): self.p(d,c,'none',0,'omit')
    def dot(self,x,y,r,c='heat'): self.c(x,y,r,c,'none',0,'solid')
    def output(self,slug,title,variant):
        palette=LIGHT_PALETTE if variant=='light' else PALETTE
        mono=variant in ('ink','snow')
        lines=[]
        for tag,attrs,fill,stroke,sw,mode in self.parts:
            if mono:
                if mode=='omit': continue
                if mode=='solid': f='white' if fill!='none' else 'none'
                else: f='black' if fill!='none' else 'none'
                s='white' if stroke!='none' else 'none'
                if mode=='cut': f='black';s='black' if stroke!='none' else 'none'
            else: f=palette[fill];s=palette[stroke]
            params={**attrs,'fill':f,'stroke':s}
            if sw>0 and s!='none': params.update({'stroke-width':sw,'stroke-linecap':'round','stroke-linejoin':'round'})
            lines.append('    <'+tag+' '+' '.join(f'{k}="{v}"' for k,v in params.items())+'/>')
        # Optical framing: preserve a full transparent pixel even at 16px.
        if slug.startswith(('ice-snow','warning','weather-blizzard')):
            lines=['    <g transform="translate(24 24) scale(0.90) translate(-24 -24)">', *lines, '    </g>']
        h='<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48">\n'
        h+=f'  <title>{html.escape(title)}</title>\n  <desc>Original Eisplanet E147 · {slug} · {variant}</desc>\n'
        if mono:
            h+='  <defs>\n  <mask id="ink" x="0" y="0" width="48" height="48" maskUnits="userSpaceOnUse">\n    <rect width="48" height="48" fill="black"/>\n'+ '\n'.join(lines)+'\n  </mask>\n  </defs>\n'
            h+=f'  <rect width="48" height="48" fill="{NIGHT if variant=="ink" else SNOW}" mask="url(#ink)"/>\n'
        else: h+='  <g>\n'+'\n'.join(lines)+'\n  </g>\n'
        return h+'</svg>\n'

# NAVIGATION: four different silhouette footprints; one warm actionable focal point.
def homebase(i):
    i.p('M6 38V21Q6 16 11 13L20 7Q24 4 28 7L37 13Q42 16 42 21V38Q42 41 39 41H9Q6 41 6 38Z','mid')
    i.tint('M29 9L37 14Q41 17 41 22V39H34V18Z','steel')
    i.p('M14 39V26Q14 21 19 21H29Q34 21 34 26V39Z','dark')
    i.p('M19 38V27H29V38Z','heat','line',2.5)
    i.line('M24 7V14M11 20H15M33 20H37')
    i.line('M5 41H43','line',3)

def planet_map(i):
    i.p('M7 12L17 7Q18 6 20 7L30 12L39 8Q42 7 42 11V31Q42 34 39 35L30 40L18 34L9 39Q6 40 6 36V15Q6 13 7 12Z','snow')
    i.tint('M19 8L30 13V39L19 34Z','mid')
    i.line('M18 8V33M30 13V36','steel',2.5)
    i.p('M36 19C36 13 31 11 27 13C23 15 22 19 24 23L30 31L35 23Q36 21 36 19Z','heat')
    i.c(30,19,2.4,'snow','line',1.8)
    i.line('M10 28L13 25L16 26','steel',2.5)

def shop(i):
    i.p('M16 12V9Q16 6 20 6H28Q32 6 32 9V12','none','outer',3)
    i.r(6,12,36,29,6,'mid')
    i.tint('M8 28H40V35Q40 39 35 39H13Q8 39 8 35Z','steel')
    i.line('M7 25H41')
    i.r(20,21,8,7,2,'heat')
    i.line('M10 33H15M33 33H38','snow',2.5)

def statistics(i):
    i.p('M7 8V37Q7 41 11 41H41','none','outer',3.3)
    i.r(13,28,6,9,2,'ice')
    i.r(23,21,6,16,2,'mid')
    i.r(33,13,6,24,2,'heat')
    i.line('M12 17L21 12L28 14L37 6','outer',2.8)
    i.line('M31 6H37V12','outer',2.8)

# RESOURCE: plausible assembly cues, no microscopic labels or identical container glyphs.
def money(i):
    i.p('M11 18Q8 18 8 21V28Q8 34 20 37Q32 34 32 28V21','coin')
    i.e(20,21,12,6,'coin')
    i.line('M12 28Q20 32 28 28','line',2.5)
    i.p('M22 6L34 7L41 17L36 29L24 31L16 22L17 13Z','heat')
    i.tint('M33 9L39 18L34 27L29 28L31 16Z','coin')
    i.p('M27 12L34 16L32 23L25 25L22 18Z','snow','line',2.4)
    i.line('M27 12L25 25','line',2)

def gas(i):
    i.p('M19 12V7H28V12M15 7H32','none','outer')
    i.p('M11 18Q11 13 16 11H32Q37 13 37 18V35Q37 41 31 41H17Q11 41 11 35Z','mid')
    i.tint('M29 13Q35 15 35 20V35Q35 39 31 39H27V13Z','steel')
    i.r(15,21,18,12,2.5,'snow','line',2.5)
    i.p('M26 23Q18 28 23 31Q26 34 29 30Q31 27 26 23Z','heat','line',1.8)
    i.line('M15 38H33','line',2.5)

def plasma(i):
    i.p('M16 7H32V12L36 18V30L32 36V41H16V36L12 30V18L16 12Z','steel')
    i.r(16,16,16,16,4,'ice','line',2.8)
    i.p('M25 14Q16 24 22 25Q16 30 25 34Q33 28 27 23Q31 20 25 14Z','heat','line',2.3)
    i.line('M17 11H31M17 37H31','snow',2.4)
    i.line('M7 20V28M41 20V28','ice',3)

def power(i):
    i.r(19,5,10,6,2,'mid')
    i.r(11,10,26,32,5,'mid')
    i.tint('M30 12H32Q35 12 35 15V37Q35 40 32 40H30Z','steel')
    i.p('M25 15L17 27H23L22 37L32 23H25Z','heat','line',2.4)
    i.line('M16 14H20','snow',2.4)

# ICE: eight different silhouette/topology patterns, independent of hue.
def snow(i):
    i.p('M5 33Q5 29 11 28Q10 19 20 17Q26 10 34 19Q41 20 41 28Q45 30 43 35Q42 39 37 39H11Q5 39 5 33Z','snow')
    i.tint('M7 33Q13 35 20 31Q32 37 41 31V36Q41 38 36 38H11Q7 38 7 33Z','mid')
    i.line('M11 28Q18 24 24 28Q29 31 34 29','steel',2.7)
    i.line('M29 5V15M25 7L33 13M25 13L33 7','precip',2.1)

def ice(i):
    i.p('M7 21L21 9Q24 7 27 9L41 18Q43 20 42 24L39 35L25 41L8 33Q5 32 6 27Z','mid')
    i.p('M7 21L24 28L40 19L27 10Q24 8 21 10Z','snow','line',2.7)
    i.tint('M25 29L40 21L37 34L25 39Z','ice')
    i.line('M24 28L25 40','line',2.5)
    i.line('M12 23L20 18','steel',2.5)

def glacier(i):
    i.p('M6 38L9 17L15 10L20 13L26 5L33 13L39 9L43 36Q43 41 39 41H10Q5 41 6 38Z','ice')
    i.tint('M32 13L39 11L41 38H34Z','blue')
    i.p('M9 17L15 11L20 14L26 6L32 14L38 10L40 22L31 18L23 22L15 19L8 26Z','snow','line',2.3)
    i.line('M15 20L13 36M23 23L24 37M31 19L34 37','line',2.6)

def blue_ice(i):
    i.p('M7 28L15 10Q17 7 21 7L33 11L42 25L35 39Q33 42 29 41L13 36Z','blue')
    i.tint('M16 11L21 9L32 12L40 25L33 26L26 17Z','mid')
    i.line('M11 27Q17 16 24 19Q31 23 37 22','snow',3)
    i.line('M16 33Q23 24 32 29L37 27','ice',3)

def black_ice(i):
    i.p('M9 27L15 12L30 6L35 15L42 23L33 40L17 41L6 34Z','shadow')
    i.tint('M15 13L30 8L34 15L19 20L11 29Z','steel')
    i.line('M15 13L23 25L17 29L28 31L31 39','snow',3.2)
    i.line('M35 16L28 21','ice',2.6)
    # light edge inside the keyline keeps dark material legible in dark HUD.
    i.tint('M7 34L18 39L33 38L37 31L32 36L18 35Z','mid')

def crystal(i):
    i.p('M6 31L7 20L13 12L20 22L20 11L26 4L32 12L32 24L39 18L43 24L41 35L28 43L12 39Z','mid')
    i.p('M20 22L20 11L26 5L32 12L32 28L28 42Z','snow','line',2.6)
    i.tint('M26 8L30 13V27L27 34Z','ice')
    i.line('M13 14L14 33L27 41M39 19L36 31L29 41','line',2.4)

def ancient(i):
    i.p('M7 16Q7 12 11 12L17 7L36 10L41 18L40 34L33 41L11 39Q7 38 7 34Z','ancient')
    i.p('M8 16L17 8L35 10L40 18L30 21L20 18Z','snow','line',2.6)
    i.line('M8 24L18 21L28 27L40 24M8 32L18 29L29 34L39 31','line',3.0)
    i.tint('M12 36L18 32L28 37L36 35L32 39Z','steel')
    i.dot(34,15,2,'heat')

def alien(i):
    i.p('M6 23Q15 15 17 7L25 12L32 6Q35 16 42 22Q43 23 42 26Q33 33 31 42L24 36L16 42Q14 33 6 26Z','alien')
    i.p('M14 24Q24 13 34 24Q24 35 14 24Z','shadow','line',2.8)
    i.c(24,24,4.4,'ice','line',2)
    i.dot(24,24,1.6,'snow')
    i.line('M23 6L25 12M24 36L24 41','steel',2.3)

# WEATHER: precipitation/slash shapes never rely on color. Cloud outlines are the same family.
def cloud(i,dy=0):
    # y-offset is available to keep particles separate and optically balanced.
    i.p(f'M8 {26+dy}Q4 {24+dy} 5 {19+dy}Q6 {14+dy} 13 {14+dy}Q15 {7+dy} 23 {7+dy}Q31 {7+dy} 33 {14+dy}Q42 {12+dy} 43 {21+dy}Q43 {27+dy} 36 {27+dy}H12Q9 {27+dy} 8 {26+dy}Z','snow')
    i.tint(f'M7 {21+dy}Q12 {24+dy} 19 {20+dy}Q31 {25+dy} 40 {19+dy}V22Q40 {25+dy} 35 {25+dy}H12Q8 {25+dy} 7 {21+dy}Z','mid')

def clear(i):
    i.c(24,24,10.5,'heat')
    i.tint('M20 15Q29 15 33 23Q33 32 24 33Q19 30 20 26Q25 23 20 15Z','coin')
    i.line('M24 5V9M24 39V43M5 24H9M39 24H43M11 11L14 14M34 34L37 37M11 37L14 34M34 14L37 11','ray',3.4)

def blizzard(i):
    cloud(i)
    i.line('M13 32L8 38M27 31L22 37M39 32L34 38','precip',3.3)
    i.dot(15,42,1.9,'outer');i.dot(28,42,1.9,'outer')
    i.line('M10 13H3','steel',2.5)

def fog(i):
    cloud(i,-1)
    i.line('M7 32Q14 29 21 32Q30 35 41 31M7 39Q15 36 22 39Q30 42 41 38','precip',3.3)

def freeze_rain(i):
    cloud(i)
    i.p('M12 30L8 37L15 38L17 30Z','ice','line',2.3)
    i.p('M25 30L20 40L28 39L30 30Z','ice','line',2.3)
    i.p('M38 31L34 38L41 39L43 31Z','ice','line',2.3)

def thunder(i):
    cloud(i,-1)
    i.p('M24 20L16 33H23L20 43L34 29H27L31 20Z','heat','line',3)
    i.line('M9 32L7 38M40 31L38 36','precip',3)

def warning(i):
    i.p('M19 8Q24 1 29 8L43 33Q46 40 39 41H9Q2 40 5 33Z','alert')
    i.tint('M8 33L21 9Q24 5 26 9L17 30Q14 35 8 37Z','heat')
    i.line('M24 15V27','dark',4.2)
    i.dot(24,34,2.2,'dark')

ICONS=[('nav-homebase','Homebase',homebase),('nav-map','Planetenkarte',planet_map),('nav-shop','Werkbank / Shop',shop),('nav-statistics','Statistik',statistics),
       ('resource-money','Teamgeld',money),('resource-gas','Gas',gas),('resource-plasma','Plasma',plasma),('resource-power','Strom',power),
       ('ice-snow','Schnee',snow),('ice-normal','Normales Eis',ice),('ice-glacier','Gletschereis',glacier),('ice-blue','Blaueis',blue_ice),('ice-black','Schwarzeis',black_ice),('ice-crystal','Kristalleis',crystal),('ice-ancient','Uraltes Eis',ancient),('ice-alien','Alien-Eis',alien),
       ('weather-clear','Klar',clear),('weather-blizzard','Schneesturm',blizzard),('weather-fog','Nebel',fog),('weather-freezing-rain','Eisregen',freeze_rain),('weather-thunderstorm','Gewitter',thunder),('warning','Warnung',warning)]

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
    root=args.output;root.mkdir(parents=True,exist_ok=True)
    for key,title,draw in ICONS:
        icon=Icon();draw(icon)
        for variant in ('color','light','ink','snow'):
            slug=key+('' if variant=='color' else '-'+variant)
            (root/(slug+'.svg')).write_text(icon.output(slug,title,variant),encoding='utf-8',newline='\n')
    print(f'{len(ICONS)} motifs x 4 variants = {len(ICONS)*4} original editable SVGs')
if __name__=='__main__': main()
