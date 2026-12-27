"""Original E185 badge family; editable vector masters and deterministic rasters.
No imported artwork: E145's existing palette and design language only.
resvg-py 0.6.0 and Pillow are authoring tools, never runtime dependencies.
"""
from pathlib import Path
from io import BytesIO
from PIL import Image,ImageDraw
import resvg_py, argparse, hashlib, json
ROOT=Path(__file__).resolve().parents[3]/'assets/studio/badge_art'
IDS=('breath','crystal','team','fleet','research','orbit','prestige')
STATES=('locked','started','earned')
SIZES=(24,48,96,192)
INK='#102737'; ICE='#76D8EB'; WHITE='#EAF7FA'; STEEL='#396478'; WARM='#FFB45F'; PALE='#A9D7DD'
DEFS='''<defs>
<linearGradient id="well" x2="0" y2="1"><stop stop-color="#234b5b"/><stop offset="1" stop-color="#142d40"/></linearGradient>
<linearGradient id="rim" x2=".3" y2="1"><stop stop-color="#d6f0ee"/><stop offset=".40" stop-color="#72a7b3"/><stop offset="1" stop-color="#375b70"/></linearGradient>
<linearGradient id="gold" x2=".23" y2="1"><stop stop-color="#fff1b7"/><stop offset=".38" stop-color="#ffb45f"/><stop offset="1" stop-color="#b36939"/></linearGradient>
<linearGradient id="ice" x2=".1" y2="1"><stop stop-color="#e1fafa"/><stop offset=".40" stop-color="#94dfeb"/><stop offset="1" stop-color="#3c8bae"/></linearGradient>
<radialGradient id="warmglow"><stop stop-color="#ffb45f" stop-opacity=".6"/><stop offset="1" stop-color="#ffb45f" stop-opacity="0"/></radialGradient>
</defs>'''
def p(d,c,stroke=INK,w=3,other=''):return f'<path d="{d}" fill="{c}" stroke="{stroke}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" {other}/>'
def l(d,c,w=3,other=''):return p(d,'none',c,w,other)
def el(x,y,rx,ry,c,stroke='none',w=1,other=''):return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{c}" stroke="{stroke}" stroke-width="{w}" {other}/>'
def r(x,y,w,h,rx,c,stroke=INK,sw=3):return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{c}" stroke="{stroke}" stroke-width="{sw}"/>'
def spark(x,y,s,c=WHITE):return f'<path d="M0 -9Q1 -2 9 0Q1 2 0 9Q-1 2 -9 0Q-1 -2 0 -9Z" fill="{c}" transform="translate({x} {y}) scale({s})"/>'
def motif(id):
 if id=='breath':
  # Side-profile astronaut, cheeks puffed through defrosted face opening. Large readable plume meets ice.
  return (el(59,127,30,9,'#0d2233',other='opacity=".62"')+p('M31 111Q26 94 32 71Q38 50 58 46Q79 43 90 60L96 78 90 96 77 103 76 121 44 131 28 122Z','url(#ice)',w=4)+p('M45 61Q60 48 78 59L89 76 86 90 72 102 53 94Q44 83 45 61Z','#284e64',w=3)+p('M56 64Q66 57 77 64L86 78 80 91 70 95 59 89Z','#d4e5cf',w=3)+p('M63 74Q68 68 74 75','none',INK,2.7)+el(75,77,2.8,3.8,INK)+p('M81 82L90 86 81 89Z','#e7c89d',w=2.2)+l('M77 91q5 5 10 0',INK,2.7)+p('M29 113Q51 124 76 110L76 125 48 136 23 126Z','#4a7584',w=3)+p('M34 66Q46 51 59 52L54 56 41 74Z',WHITE,'none',1)+p('M94 85Q109 73 121 81Q135 68 145 77Q153 83 150 92Q165 99 155 108L145 110Q132 126 116 111Q98 111 99 99L90 93Z',WHITE,w=3.3)+l('M100 90Q115 83 125 91M103 100Q117 106 133 101',ICE,3.7)+p('M132 123L143 111 159 115 165 130 153 138 134 136Z','url(#ice)',w=3)+l('M145 116L145 128 153 134',WHITE,2.5)+el(156,142,8,2.5,ICE)+spark(117,69,.65,WARM)+spark(150,66,.5))
 if id=='crystal':
  # Unique clustered faceted geode emerging from a teal rock base with a golden glint.
  return (el(96,137,64,13,'#0d2233',other='opacity=".75"')+p('M33 123L28 107 48 91 68 98 99 91 143 96 163 118 150 138 91 145 48 137Z','#426a80',w=4)+p('M30 108L48 92 69 102 92 95 141 98 157 116 128 125 70 128Z','#7594a2',w=3)+p('M49 105L43 70 56 52 68 64 79 105 67 124 53 120Z','url(#ice)',w=4)+p('M56 53L64 68 68 109 56 120Z',WHITE,INK,2.2)+p('M76 110L75 53 96 28 117 50 117 106 99 132 82 122Z','url(#ice)',w=4)+p('M96 30L101 53 100 130 82 122 83 54Z',WHITE,INK,2.7)+p('M101 52L115 51 115 105 100 130Z','#448eac','none',1)+p('M118 109L126 73 144 60 154 76 150 111 133 131Z','url(#ice)',w=4)+p('M143 61L144 82 133 131 120 111Z','#a6e0e8',INK,2.4)+l('M99 48L90 59M61 74L61 105M141 83L137 101',WHITE,2.8)+spark(133,40,1.05,WARM)+spark(44,45,.65)+spark(151,49,.55))
 if id=='team':
  # Two warm-vs-cool pressurised suits connecting in a deliberate mittens handshake.
  def suit(x,flip=False,accent=ICE):
   b=p('M-34 46Q-39 24 -26 11 22 11Q38 24 32 45L34 74 -33 74Z','#50798c',w=3.8)+p('M-30 47H31L34 71 -33 71Z',accent,w=3)+p('M-17 37L-21 25 -10 19 8 19 14 29 10 39Z','#233e50',w=3)+el(0,0,29,30,'url(#ice)',INK,4)+p('M-20 -9Q-7 -26 11 -16L22 -8 19 11 9 17 -16 11Z','#1b3548',w=3)+p('M-17 -12Q-5 -21 9 -15L16 -9 -12 -7Z',WHITE,'none',1)+l('M-11 0Q-5 -6 0 0M5 0Q11 -6 15 0',accent,3.4)+p('M20 31L38 44 52 34 58 45 40 61 19 49Z','#6a9aa8',w=3.4)+p('M50 33L59 29 68 37 64 47 54 49 48 43Z','url(#gold)',w=3.6)
   return f'<g transform="translate({x} 78) scale({-1 if flip else 1} 1)">{b}</g>'
  return el(96,145,67,13,'#0d2233',other='opacity=".68"')+suit(52,False,ICE)+suit(140,True,WARM)+spark(96,99,.9,WARM)+spark(94,35,.75)+l('M87 46L96 38 105 46',WHITE,3)
 if id=='fleet':
  # Original industrial truck/rover convoy, wheel silhouettes and step heights stand apart.
  def truck(x,y,s,body):
   b=el(0,22,32,8,'#0d2233',other='opacity=".72"')+p('M-37 6L-31 -16 -12 -18 3 -32 18 -32 30 -15 37 -9 37 12 -37 12Z',body,w=4)+p('M3 -28H16L25 -15H-2Z','#19394e',w=3)+l('M7 -25H14L18 -20',WHITE,2.4)+p('M-33 -12H-13V1H-34Z','#4e7486',w=2.8)+p('M31 -7H38V0H30Z','url(#gold)',w=2)+p('M-39 3H38V12H-39Z','#456478',w=3)+el(-23,13,12,12,INK,WHITE,2.4)+el(22,13,12,12,INK,WHITE,2.4)+el(-23,13,5,5,'#8fbac3',INK,1.7)+el(22,13,5,5,'#8fbac3',INK,1.7)+l('M-32 19L-29 22M16 19L19 23',STEEL,2)
   return f'<g transform="translate({x} {y}) scale({s})">{b}</g>'
  return l('M32 130Q67 96 123 61',PALE,5,other='opacity=".5"')+truck(109,55,.69,'#6babb7')+truck(75,89,.87,'#79b9c3')+truck(107,122,1.22,'url(#gold)')+spark(139,28,.65,WARM)
 if id=='research':
  # Workbench microscope plus vial, specimen held by a real stage and lamp.
  return (el(95,139,61,11,'#0d2233',other='opacity=".7"')+p('M41 126H145L151 139 39 139Z','#527987',w=4)+p('M99 124L114 101 113 69Q110 46 84 39L73 50 86 62Q105 76 95 94L83 116Z','url(#ice)',w=4)+p('M78 34L91 41 82 59 68 52Z','#91b3c2',w=3.4)+p('M72 30L85 37 82 44 69 38Z','url(#gold)',w=3)+p('M67 52L84 61 72 79 60 73Z','#c6dce0',w=3.4)+p('M61 73L73 79 69 88 57 83Z','#467789',w=3)+p('M47 98H101V108H47Z','#73b0ba',w=3)+p('M53 94L65 86 77 92 77 99 55 100Z',ICE,w=2.4)+p('M79 109H99L95 126H77Z','#94bcc5',w=3)+el(107,76,6,6,'url(#gold)',INK,2.8)+p('M125 71H145L143 94 155 120Q156 129 145 133H124Q114 128 118 117L127 95Z','#b6edf0',w=3.7)+p('M120 115Q136 108 153 115L155 123Q154 130 145 132H124Q117 129 120 115Z','url(#gold)',INK,2.6)+r(123,67,24,7,3,'#58818c',INK,2.5)+el(136,120,2,2,WHITE)+el(142,116,2.5,2.5,WHITE)+l('M129 77L129 95',WHITE,2.5)+spark(60,40,.75,WARM)+spark(135,45,.58))
 if id=='orbit':
  # A comically huge beam from a heavy orbital platform onto one tiny ice chip.
  # Not an engineering diagram: only illustrative achievement motif.
  return (el(96,139,65,11,'#0d2233',other='opacity=".7"')+p('M34 125Q78 111 158 130L159 143 33 143Z','#527c8c',w=3.8)+p('M34 125Q81 116 158 130L137 136 48 134Z','#a8d1d7',w=3)+p('M61 51L65 31 116 31 131 47 117 65 72 65Z','#678da3',w=4)+p('M68 35H113L124 47 115 56H71Z','url(#ice)',w=3)+p('M83 64H112L108 76H86Z','url(#gold)',w=3.5)+p('M62 44L43 37 18 42 17 58 43 59 63 54Z','#3c6890',w=3.6)+p('M129 43L151 36 174 43 173 59 151 59 128 54Z','#3c6890',w=3.6)+l('M26 44V56M34 42V57M43 40V55M53 44V54M141 44V55M152 39V57M162 41V57M20 50H58M133 50H171',ICE,2)+p('M85 76L109 76 119 121 79 121Z','#ffb45f','none',1,other='opacity=".66"')+p('M93 75L102 75 107 125 90 125Z','#ffe8a6','none',1)+el(98,127,47,38,'url(#warmglow)')+p('M93 128L100 122 106 129 99 134Z','url(#ice)',INK,2.2)+spark(99,123,.83,WHITE)+l('M80 123L74 119M118 124L124 119',WARM,3)+spark(42,76,.6)+spark(146,78,.65))
 if id=='prestige':
  # Real medal trophy: two handles, cup / sturdy stem, frost etched star and warm ribbons.
  return (el(96,142,58,12,'#0d2233',other='opacity=".7"')+p('M54 54L39 49Q26 49 28 64Q31 86 57 90L61 80Q43 73 43 63L56 65Z','url(#gold)',w=4)+p('M138 54L153 49Q166 49 164 64Q161 86 135 90L131 80Q149 73 149 63L136 65Z','url(#gold)',w=4)+p('M54 43H138L135 75Q132 96 105 105L106 123 124 132 124 143H68V132L86 123 87 105Q60 96 57 75Z','url(#gold)',w=4.5)+p('M60 45H132L128 56H64Z',WHITE,INK,2.7)+p('M67 60Q73 83 88 94L78 91Q63 80 63 60Z','#ffe6ab','none',1)+p('M96 63L103 79 122 81 108 92 112 108 96 99 80 108 84 92 70 81 89 79Z',WHITE,INK,3.2)+p('M81 128H111L122 137H70Z','#ffe3a2',INK,2.6)+p('M70 138H123V143H70Z','#9a6849','none',1)+spark(48,30,.8,WHITE)+spark(147,29,.9,WARM)+spark(37,111,.65)+spark(156,111,.65))
 raise KeyError(id)

def baseplate(state):
 shape='M57 12H135L170 44 177 115 148 157 96 177 44 157 15 115 22 44Z'
 b=p(shape, '#294958',INK,5)+p('M58 19H134L164 47 170 113 143 151 96 169 49 151 22 113 28 47Z','url(#gold)' if state=='earned' else 'url(#rim)',INK,3.2)+p('M62 27H130L156 51 161 110 137 142 96 161 55 142 31 110 36 51Z','url(#well)',INK,3.8)+l('M61 27H131M36 51L31 110 55 142',WHITE,2.3,other='opacity=".50"')
 if state=='locked': b+=l('M23 45L31 37M161 36L169 45M20 116L30 126','#a9b5b6',3.3)
 elif state=='started': b+=l('M58 19H88M103 19H134L164 47M170 112L160 127',WARM,5,other='stroke-dasharray="12 5"')
 else:b+=p('M50 148L60 169 78 162 95 180 109 162 131 169 143 148Z','url(#gold)',INK,3)+spark(48,30,.6,WARM)+spark(145,30,.6,WARM)
 return b

def marker(state):
 x,y=145,144
 if state=='locked':
  b=el(x,y,25,25,'#253c4a',INK,4)+el(x,y,21,21,'#647b84',WHITE,2)+l('M135 141V134Q135 122 145 122Q155 122 155 134V141',INK,6)+r(133,139,24,19,4,WHITE,INK,3)+el(145,147,2.5,3,INK)+l('M145 149V153',INK,2.4)
 elif state=='started':
  b=el(x,y,25,25,'#253c4a',INK,4)+el(x,y,21,21,'#284f64',ICE,2.5)+l('M145 126A18 18 0 0 1 162 143',WARM,4.2)+l('M163 145A18 18 0 0 1 145 162A18 18 0 0 1 127 145A18 18 0 0 1 143 126',WHITE,3,other='stroke-dasharray="3 4"')+l('M145 134V145L153 150',WHITE,3.5)+el(145,145,2.2,2.2,WARM)
 else:
  b=el(x,y,25,25,'#253c4a',INK,4)+el(x,y,21,21,'url(#gold)',WHITE,2)+l('M134 144L142 153 157 135',INK,6.3)+l('M135 143L142 150 156 134',WHITE,2.3)
 return b

TITLES={'breath':'Mundgeruch / Bad Breath','crystal':'Kristallader / Crystal Vein','team':'Team / Team','fleet':'Flotte / Fleet','research':'Forschung / Research','orbit':'Leicht übertrieben / Slight Overkill','prestige':'Prestige / Prestige'}
def vector(id,state):
 body=motif(id); opacity='.72'if state=='locked'else'1'
 return f'<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 192 192" role="img"><title>{TITLES[id]} — {state}</title><desc>Original Eisplanet E185 badge; state is represented by a separate shape marker.</desc>{DEFS}<g id="frame">{baseplate(state)}</g><g id="motif" opacity="{opacity}">{body}</g><g id="state_marker">{marker(state)}</g></svg>\n'

def main():
 ap=argparse.ArgumentParser();ap.add_argument('--check',action='store_true');ap.add_argument('--contact',type=Path);a=ap.parse_args()
 (ROOT/'svg').mkdir(exist_ok=True);(ROOT/'raster').mkdir(exist_ok=True)
 hashed={}
 def put(path,data):
  if a.check:assert path.read_bytes()==data, str(path)
  else:path.write_bytes(data)
  hashed[str(path.relative_to(ROOT)).replace('\\','/')]=hashlib.sha256(data).hexdigest()
 for id in IDS:
  for state in STATES:
   text=vector(id,state);put(ROOT/'svg'/f'{id}-{state}.svg',text.encode('utf8'));raw=resvg_py.svg_to_bytes(svg_string=text);im=Image.open(BytesIO(raw)).convert('RGBA');assert im.size==(192,192)
   for size in SIZES:
    buf=BytesIO();im.resize((size,size),Image.Resampling.LANCZOS).save(buf,format='PNG',optimize=True);put(ROOT/'raster'/f'{id}-{state}-{size}.png',buf.getvalue())
 manifest=['schema_version = 1','sizes = [24,48,96,192]','states = ["locked","started","earned"]','# Art identities only; E163 supplies authoritative award IDs, criteria and state.']
 for id in IDS:
  manifest+=['','[[badges]]',f'id = "{id}"',f'title_key = "badges.motif.{id}.title"',f'description_key = "badges.motif.{id}.description"',f'locked_svg = "studio/badge_art/svg/{id}-locked.svg"',f'started_svg = "studio/badge_art/svg/{id}-started.svg"',f'earned_svg = "studio/badge_art/svg/{id}-earned.svg"',f'raster_pattern = "studio/badge_art/raster/{id}-{{state}}-{{size}}.png"']
 put(ROOT/'manifest.toml',('\n'.join(manifest)+'\n').encode('utf8'))
 # Ledger excludes itself. Generated sources are deterministic, 7×3 SVG; 7×3×4 PNG.
 put(ROOT/'hashes.json',(json.dumps(hashed,indent=2,sort_keys=True)+'\n').encode('utf8'))
 if a.contact:
  canvas=Image.new('RGB',(7*144,3*152+30),'#132b3a');d=ImageDraw.Draw(canvas)
  for c,id in enumerate(IDS):
   d.text((c*144+15,9),id.upper(),fill='#eaf7fa')
   for r,state in enumerate(STATES):
    p=ROOT/'raster'/f'{id}-{state}-192.png';im=Image.open(p).convert('RGBA');im.thumbnail((104,104),Image.Resampling.LANCZOS);x=c*144+20;y=30+r*152;canvas.paste(im,(x,y),im)
    small=Image.open(ROOT/'raster'/f'{id}-{state}-24.png').convert('RGBA');canvas.paste(small,(x+9,y+111),small);small=Image.open(ROOT/'raster'/f'{id}-{state}-48.png').convert('RGBA');canvas.paste(small,(x+45,y+104),small);d.text((x+87,y+118),state[0].upper(),fill='#eaf7fa')
  canvas.save(a.contact,quality=95)
 print(f'E185 {len(IDS)} original motifs / {len(STATES)} states / {len(SIZES)} raster sizes; {len(hashed)-1} hashed files; deterministic {"PASS" if a.check else "written"}')
if __name__=='__main__':main()
