"""Glutchen: original Eisplanet heater mascot. Editable vector masters.
Build: python tools/heater_export.py [--root DIRECTORY] [--check]
Requires resvg-py==0.6.0 and Pillow (authoring only). No third-party artwork.
All geometry in a 320x320 viewBox; independently animated layer IDs and pivots.
"""
from argparse import ArgumentParser
from pathlib import Path
from math import sin, cos, pi
from io import BytesIO
from importlib.metadata import version
import json
import resvg_py
from PIL import Image, ImageDraw, ImageFont

STATES = ("frieren", "erklaeren", "jubeln", "erschrecken", "schlafen")
FRAMES = 16
SIZE = 192
COLS = 8
GAP = 2
PITCH = SIZE + GAP
INK = "#102737"
SNOW = "#EAF7FA"
ICE = "#76D8EB"
WARM = "#FFB45F"
STEEL = "#396478"

DEFS = """<defs>
<linearGradient id="shell" x1="0.15" y1="0" x2="0.81" y2="1"><stop stop-color="#D2F5FB"/><stop offset=".23" stop-color="#91E5EF"/><stop offset=".58" stop-color="#5DBCCC"/><stop offset="1" stop-color="#396B83"/></linearGradient>
<linearGradient id="skirt" x2=".2" y2="1"><stop stop-color="#7EACB9"/><stop offset="1" stop-color="#355467"/></linearGradient>
<linearGradient id="vis" x2=".3" y2="1"><stop stop-color="#244453"/><stop offset=".5" stop-color="#102737"/><stop offset="1" stop-color="#172B39"/></linearGradient>
<linearGradient id="copper" x2=".6" y2="1"><stop stop-color="#FFE2A9"/><stop offset=".35" stop-color="#FFB45F"/><stop offset=".69" stop-color="#DD8748"/><stop offset="1" stop-color="#A95736"/></linearGradient>
<linearGradient id="rubber" x2=".45" y2="1"><stop stop-color="#597787"/><stop offset=".35" stop-color="#2B4D60"/><stop offset="1" stop-color="#172D3B"/></linearGradient>
<linearGradient id="mitten" x1=".2" y1="0" x2=".83" y2="1"><stop stop-color="#FFDEA2"/><stop offset=".36" stop-color="#FFB45F"/><stop offset=".8" stop-color="#E58B49"/><stop offset="1" stop-color="#B36238"/></linearGradient>
<radialGradient id="core" cx=".49" cy=".29" r=".86"><stop stop-color="#FFF1BF"/><stop offset=".33" stop-color="#FFD37A"/><stop offset=".65" stop-color="#FF9E46"/><stop offset="1" stop-color="#B85A36"/></radialGradient>
<radialGradient id="heatAura" cx=".5" cy=".5" r=".5"><stop stop-color="#FFB45F" stop-opacity=".45"/><stop offset="1" stop-color="#FFB45F" stop-opacity="0"/></radialGradient>
<radialGradient id="shadow" cy=".43" r=".54"><stop stop-color="#102737" stop-opacity=".43"/><stop offset="1" stop-color="#102737" stop-opacity="0"/></radialGradient>
<clipPath id="window"><path d="M111 107Q112 95 126 95L195 95Q209 95 212 109L215 129Q215 143 199 146L124 146Q109 145 108 130Z"/></clipPath>
<clipPath id="grille"><path d="M119 174Q121 165 130 163L191 163Q199 164 203 174L201 207 161 215 121 205Z"/></clipPath>
</defs>"""

def f(v): return f"{v:.3f}".rstrip("0").rstrip(".")

def g(id, body, attrs=""):
    return f'<g id="{id}" {attrs}>{body}</g>'

def snowflake(x,y,s,opacity=1,angle=0):
    return f'<g transform="translate({f(x)} {f(y)}) rotate({f(angle)}) scale({f(s)})" opacity="{f(opacity)}" fill="none" stroke="#B6EEFA" stroke-width="2.4" stroke-linecap="round">' \
           '<path d="M-9 0H9M0 -9V9M-6.4 -6.4L6.4 6.4M-6.4 6.4L6.4 -6.4"/><circle r="2" fill="#EAF7FA" stroke="none"/></g>'

def spark(x,y,s,opacity=1):
    return f'<path d="M0 -8Q1 -1 8 0Q1 1 0 8Q-1 1 -8 0Q-1 -1 0 -8Z" fill="#FFE5AA" transform="translate({f(x)} {f(y)}) scale({f(s)})" opacity="{f(opacity)}"/>'

def arm(left, angle):
    # Local +X is the extension direction. Pivot at the fixed axle, cuff overlaps glove.
    hand = """<g stroke-linejoin="round" stroke-linecap="round">
    <path d="M4 -9H28Q34 -9 36 -2V7Q34 11 28 11H4Z" fill="url(#rubber)" stroke="#102737" stroke-width="4.3"/>
    <path d="M13 -7V8M20 -7V8M27 -7V8" fill="none" stroke="#7296A4" stroke-width="2"/>
    <path d="M30 -12Q28 -16 35 -17L43 -16V16L35 17Q30 16 30 12Z" fill="#396478" stroke="#102737" stroke-width="4"/>
    <path d="M39 -17L44 -18 44 17 39 18Z" fill="#77BBC5"/>
    <path d="M44 -16Q45 -24 53 -24L60 -22Q71 -27 76 -19Q81 -10 78 7Q76 18 67 22L57 23Q47 23 43 14L43 2Q35 1 35 -7Q35 -14 44 -16Z" fill="url(#mitten)" stroke="#102737" stroke-width="4.3"/>
    <path d="M49 -15Q51 -20 56 -18L61 -16Q68 -21 71 -16Q74 -13 74 -8" fill="none" stroke="#FFE8BE" stroke-width="3.3"/>
    <path d="M48 13Q54 18 65 18L71 15M47 -12Q51 -8 51 -2" fill="none" stroke="#B56B3E" stroke-width="2.6"/>
    <path d="M62 -10L70 -8M63 -4L71 -2" fill="none" stroke="#EDAC67" stroke-width="2.2"/>
    </g>"""
    x=91 if left else 231
    return g("arm_left" if left else "arm_right",
             f'<g transform="translate({x} 153) scale({-1 if left else 1} 1) rotate({f(angle)})">{hand}</g>')

def feet():
    return """<g id="feet" stroke="#102737" stroke-width="4.5" stroke-linejoin="round">
    <path d="M105 218L137 219 145 241 140 255Q139 259 129 259H103Q96 259 97 248L101 232Z" fill="url(#rubber)"/>
    <path d="M183 219L215 218 222 232 227 248Q228 259 219 259H191Q183 259 181 253L177 241Z" fill="url(#rubber)"/>
    <path d="M99 243H141M181 243H225" stroke="#396478" stroke-width="3"/>
    <path d="M108 244V253M116 244V253M124 244V253M132 244V253M191 244V253M199 244V253M207 244V253M215 244V253" stroke="#65818C" stroke-width="2.4" stroke-linecap="round"/>
    </g>"""

def body():
    return """<g id="casing" stroke="#102737" stroke-width="4.7" stroke-linejoin="round" stroke-linecap="round">
    <!-- The handle is a thick folded tube with feet seated into sockets on the shell. -->
    <path d="M124 83L124 65Q124 50 140 50L172 50Q185 50 187 65L188 78" fill="none" stroke="#102737" stroke-width="13"/>
    <path d="M124 83L124 65Q124 50 140 50L172 50Q185 50 187 65L188 78" fill="none" stroke="url(#copper)" stroke-width="8"/>
    <path d="M132 55L168 55" stroke="#FFE5B2" stroke-width="2.7"/>
    <path d="M82 150C78 121 82 96 101 81Q116 69 143 69L178 70Q203 70 219 84C237 98 244 121 241 153L233 208Q230 233 207 241L169 246 123 241Q95 238 88 209Z" fill="url(#shell)"/>
    <!-- Inset lower bumper and shadow hem; shared contour hugs casing -->
    <path d="M87 204Q122 222 161 223Q201 222 234 205L231 218Q225 235 207 241L169 246 124 241Q96 237 91 217Z" fill="url(#skirt)" stroke-width="3.8"/>
    <path d="M100 222Q111 228 121 229L138 233M182 233L208 228Q221 225 226 221" fill="none" stroke="#AEC7CB" stroke-width="2.6"/>
    <!-- Pale reflected sky contoured to the shoulder. -->
    <path d="M92 120Q97 92 126 81Q140 76 162 78L178 79Q198 80 207 87L172 86Q114 84 92 120Z" fill="#EAF7FA" stroke="none" opacity=".8"/>
    <path d="M226 115Q239 145 228 188L221 209Q216 214 210 216L218 183Q225 154 226 115Z" fill="#2C6C81" opacity=".45" stroke="none"/>
    <path d="M114 81L111 89M196 82L199 90" stroke="#4F899A" stroke-width="3"/>
    <!-- Screwed hinge housings connect to the visible arm roots. -->
    <path d="M82 138Q90 135 100 143L103 159Q100 170 88 170L80 164 78 146Z" fill="#396478" stroke-width="3.6"/>
    <path d="M223 145Q233 134 242 139L245 147 242 164Q234 171 224 167L220 159Z" fill="#396478" stroke-width="3.6"/>
    <circle cx="91" cy="153" r="8" fill="#8EC7D0" stroke-width="2.7"/><path d="M87 153H95" stroke-width="2"/>
    <circle cx="231" cy="153" r="8" fill="#8EC7D0" stroke-width="2.7"/><path d="M227 153H235" stroke-width="2"/>
    <!-- Side vent louvers are shallow cut recesses, not floating stripes -->
    <path d="M99 174L112 176M100 181L112 183M101 188L112 190M210 176L223 173M210 183L222 180M210 190L220 188" fill="none" stroke="#315F73" stroke-width="3.5"/>
    <path d="M122 229L128 230M194 230L200 229" stroke="#203C4D" stroke-width="2.8"/>
    </g>
    <g id="face_housing">
    <path d="M102 106Q104 90 125 89L197 89Q216 90 220 107L222 130Q222 150 202 153L121 153Q102 152 101 134Z" fill="#396478" stroke="#102737" stroke-width="4"/>
    <path d="M111 107Q112 95 126 95L195 95Q209 95 212 109L215 129Q215 143 199 146L124 146Q109 145 108 130Z" fill="url(#vis)"/>
    <path d="M114 104Q117 97 133 97H194L200 99L152 102 119 110Z" fill="#8FE7EE" opacity=".25"/>
    <path d="M111 138Q116 144 129 144H194Q208 143 212 135" fill="none" stroke="#76D8EB" stroke-width="1.5" opacity=".36"/>
    <path d="M155 156H166" stroke="#C9F5F7" stroke-width="2.4" stroke-linecap="round"/>
    </g>"""

def eyes(state,t,blink):
    props={
        "frieren": ('M128 119l5 -3 8 3','M180 119l7 -3 7 3','M151 134l5 -4 5 4 5 -4 5 4', "#C9F5F7"),
        "erklaeren": ('M128 121v-8','M181 119v-8','M155 134q6 4 12 -2', SNOW),
        "jubeln": ('M126 120q7 -13 15 0','M179 120q7 -13 15 0','M150 130q11 14 22 0Z', SNOW),
        "erschrecken": ('M128 116a5 6 0 1 0 10 0a5 6 0 1 0 -10 0','M182 116a5 6 0 1 0 10 0a5 6 0 1 0 -10 0','M156 130q5 -5 10 0v5q-5 5 -10 0Z', SNOW),
        "schlafen": ('M127 119q7 5 15 0','M179 119q7 5 15 0','M157 133q5 3 9 0', "#87BCC9"),
    }
    left,right,mouth,col=props[state]
    # independent eye translation, then lid mask plus closed LED expression.
    sl=0 if state=="jubeln" or state=="schlafen" else 2*sin(t)
    shape='3.7' if state=="erschrecken" else '5.6'
    eye = f'<g fill="none" stroke="{col}" stroke-width="{shape}" stroke-linecap="round" stroke-linejoin="round"><path d="{left}"/><path d="{right}"/></g>'
    mouth_fill=col if state in ("jubeln","erschrecken") else "none"
    return g("eyes",
        f'<g clip-path="url(#window)" transform="translate({f(sl)} 0)">{eye}</g>')+g("mouth",f'<path d="{mouth}" stroke="{col}" stroke-width="3" fill="{mouth_fill}" stroke-linecap="round" stroke-linejoin="round"/>')+g("eyelids",
        f'<g opacity="{f(blink)}"><path d="M123 108H147V126H123ZM176 108H199V126H176Z" fill="#162F3E"/><path d="M127 119Q134 122 142 119M180 119Q187 122 194 119" stroke="{col}" stroke-width="4.8" fill="none" stroke-linecap="round"/></g>')
def warmth(state,t):
    pulse=.5+.5*sin(t-0.8)
    base={"frieren":.30,"erklaeren":.83,"jubeln":1.0,"erschrecken":.58,"schlafen":.23}[state]
    intensity=min(1.,base+pulse*.12)
    return g("heat_halo", f'<ellipse cx="161" cy="191" rx="74" ry="62" fill="url(#heatAura)" opacity="{f(intensity*.9)}"/>')+"""<g id="core_socket" stroke="#102737" stroke-linejoin="round">
    <path d="M115 167Q119 156 130 156L191 156Q201 157 207 169L207 208 162 219 116 208Z" fill="#396478" stroke-width="3.8"/>
    <path d="M119 174Q121 165 130 163L191 163Q199 164 203 174L201 207 161 215 121 205Z" fill="#6F493A" stroke-width="3.2"/>
    </g>"""+g("core_light", f'<g clip-path="url(#grille)"><path d="M118 160H204V216H118Z" fill="url(#core)" opacity="{f(intensity)}"/><path d="M139 203L147 173 156 189 165 171 185 202" fill="none" stroke="#FFF1BF" stroke-linecap="round" stroke-linejoin="round" stroke-width="9" opacity="{f(.4*intensity)}"/></g>')+"""<g id="grille" stroke="#102737" stroke-linejoin="round" stroke-linecap="round">
    <path d="M128 166L138 209M149 163L151 212M172 163L169 212M193 166L184 209" fill="none" stroke-width="7.5"/>
    <path d="M127 167L136 205M148 165L150 208M171 165L168 208M192 167L183 205" fill="none" stroke="#7997A0" stroke-width="2.1"/>
    <path d="M121 205L161 215 201 207" fill="none" stroke="#203C4D" stroke-width="3.4"/>
    </g>"""

def particles(state, t, quiet):
    phase=t/(2*pi)
    if state=="frieren":
        return g("frost_particles",
            snowflake(60,77-4*sin(t),1.1,.95*.9,10*sin(t))+snowflake(253,69-3*cos(t),1.28,.9,12*cos(t))+
            snowflake(50,120+4*cos(t),.66,.7,20)+f'<g opacity="{f(.6 if quiet else .25+.35*(.5+.5*sin(t)))}" fill="#D1F2F9"><ellipse cx="224" cy="104" rx="9" ry="4"/><ellipse cx="232" cy="101" rx="6" ry="5"/><ellipse cx="240" cy="102" rx="8" ry="4"/></g>')
    if state=="jubeln":
        return g("cheer_sparks", spark(73,54-6*sin(t),.9,.9)+spark(245,63-5*cos(t),1.1,.9)+spark(274,103,.55,.72)+spark(43,94,.7,.8))
    if state=="erschrecken":
        return g("surprise_marks", '<path d="M251 58L258 75M273 72L262 84M278 95L263 96M65 71L76 85M53 88L72 95" stroke="#FFB45F" stroke-width="5" stroke-linecap="round"/>')
    if state=="schlafen":
        # vector Zs (no fonts) drifting gently; no text node.
        return g("sleep_marks",f'<g transform="translate(0 {f(-4*sin(t))})" opacity=".8" fill="none" stroke="#A3DCE4" stroke-width="3.8" stroke-linejoin="round" stroke-linecap="round"><path d="M237 87H247L236 98H249"/><path d="M256 68H272L255 85H274"/><path d="M283 43H302L281 64H303"/></g>')
    return g("help_sparks", spark(251,77,.65,.7))

def make_pose(state, i=0, quiet=False):
    t = 0 if quiet else 2*pi*i/FRAMES
    s, c=sin(t),cos(t)
    poses = {
        "frieren":(65+4*sin(3*t),66+4*cos(3*t),.8*sin(3*t),2*sin(3*t),0),
        "erklaeren":(51,-52+8*s,0,0,1.3*s),
        "jubeln":(-58+7*s,-66-7*s,0,-12*max(0,s),-2*s),
        "erschrecken":(-35+8*s,-44-7*s,-3*s,0,3.8+1.5*s),
        "schlafen":(77,74,0,1.6*s,2.4),
    }
    la,ra,dx,dy,tilt = poses[state]
    if quiet: dx=0;dy=0
    blink=0.0 if quiet or state in ("schlafen","jubeln","erschrecken") else (1 if i==12 else .54 if i in (11,13) else 0)
    shadow_s=max(.78,1+dy*.018)
    shadow_pos=f'translate(161 259) scale({f(shadow_s)} 1) translate(-161 -259)'
    robot=feet()+body()+warmth(state,t)+eyes(state,t,blink)+arm(True,la)+arm(False,ra)
    pose=g("robot", robot,f'transform="translate({f(dx)} {f(dy)}) rotate({f(tilt)} 161 246)"')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320" role="img"><title>Glutchen – {state}</title>{DEFS}'
            f'<ellipse id="ground_shadow" cx="161" cy="260" rx="73" ry="13" fill="url(#shadow)" transform="{shadow_pos}"/>{pose}{particles(state,t,quiet)}</svg>')

def raster(svg, size):
    return resvg_py.svg_to_bytes(svg_string=svg,width=size,height=size,skip_system_fonts=True,dpi=96)

def main():
    parser=ArgumentParser(__doc__)
    parser.add_argument("--root",type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--proof",action="store_true")
    args=parser.parse_args()
    if version("resvg-py") != "0.6.0":
        parser.error("Use resvg-py==0.6.0")
    root=args.root.resolve()
    folder=root/"assets/ui/svg/heater"
    outputs={}
    atlas=Image.new("RGBA",(COLS*SIZE+(COLS-1)*GAP,10*SIZE+9*GAP))
    for st,state in enumerate(STATES):
        svg=make_pose(state,quiet=True)
        outputs[folder/f"{state}.svg"]=(svg+"\n").encode()
        # Companion source in frame generation uses independently parameterised
        # arm, eye, lid, thermal and particle layers.
        for size in (16,24,48,96):
            outputs[folder/"raster"/f"{state}-{size}.png"]=raster(svg,size)
        for i in range(FRAMES):
            k=st*FRAMES+i
            rgba=Image.open(BytesIO(raster(make_pose(state,i), SIZE))).convert("RGBA")
            atlas.paste(rgba,(k%COLS*PITCH,k//COLS*PITCH))
    b=BytesIO();atlas.save(b,format="PNG",optimize=True)
    outputs[folder/"raster"/"heater-atlas.png"]=b.getvalue()
    meta={"frame_size":SIZE,"frame_count":FRAMES,"fps":12,"columns":COLS,"rows":10,"padding":GAP,"states":dict((state,i*FRAMES) for i,state in enumerate(STATES)),"size":list(atlas.size),"decoded_bytes_rgba8":atlas.width*atlas.height*4,"source":"tools/heater_export.py"}
    outputs[folder/"raster"/"atlas.json"]=(json.dumps(meta,indent=2)+"\n").encode()
    if args.proof:
        panel=Image.new("RGB",(j:=5*270,430),"#10212C")
        draw=ImageDraw.Draw(panel)
        font=ImageFont.truetype("arial.ttf",22) if Path("C:/Windows/Fonts/arial.ttf").exists() else ImageFont.load_default(size=22)
        small=ImageFont.truetype("arial.ttf",15) if Path("C:/Windows/Fonts/arial.ttf").exists() else ImageFont.load_default(size=15)
        title=ImageFont.truetype("arialbd.ttf",28) if Path("C:/Windows/Fonts/arialbd.ttf").exists() else ImageFont.load_default(size=28)
        draw.text((22,15),"GLUTCHEN  /  EISPLANET HEATER COMPANION",font=title,fill=SNOW)
        draw.text((24,51),"Original editable SVG • shared E145 palette • 320-unit master / 192-px atlas • illustrated poses",font=small,fill="#A0BDC7")
        for idx,state in enumerate(STATES):
            x=idx*270+10
            draw.rounded_rectangle((x,88,x+250,395),radius=15,fill="#162D3A",outline="#31596B",width=2)
            pic=Image.open(BytesIO(raster(make_pose(state,quiet=True),238))).convert("RGBA")
            panel.paste(pic,(x+6,91),pic)
            draw.text((x+14,325),state.upper(),font=font,fill=SNOW)
            icon=Image.open(BytesIO(raster(make_pose(state,quiet=True),48))).convert("RGBA")
            panel.paste(icon,(x+14,348),icon)
            draw.text((x+73,363),"48 px check",font=small,fill="#A0BDC7")
        b=BytesIO();panel.save(b,format="PNG",optimize=True)
        outputs[root/"docs/review/e149/heater-pose-sheet.png"]=b.getvalue()
        # Movement sheet shows four phases per action; atlas frames, not fake still.
        motion=Image.new("RGB",(5*192, 4*192+50),"#172E3A")
        draw=ImageDraw.Draw(motion)
        for idx,state in enumerate(STATES):
            draw.text((idx*192+8,15),state,font=small,fill=SNOW)
            for k,frame in enumerate((0,4,8,12)):
                af=idx*FRAMES+frame;x=(af%COLS)*PITCH;y=(af//COLS)*PITCH
                im=atlas.crop((x,y,x+SIZE,y+SIZE))
                motion.paste(im,(idx*SIZE,45+k*SIZE),im)
        b=BytesIO();motion.save(b,format="PNG",optimize=True)
        outputs[root/"docs/review/e149/heater-motion-sheet.png"]=b.getvalue()
    stale=[]
    for p,data in outputs.items():
        if args.check:
            if not p.is_file() or p.read_bytes()!=data:stale.append(str(p.relative_to(root)))
        else:
            p.parent.mkdir(parents=True,exist_ok=True)
            if not p.is_file() or p.read_bytes()!=data:p.write_bytes(data)
    if stale:
        print("stale/missing:",", ".join(stale))
        return 1
    print(json.dumps(meta,indent=2))
    print(sum(len(data) for data in outputs.values()),"bytes",len(outputs),"files;","verified" if args.check else "exported")
    return 0
if __name__=="__main__":
    raise SystemExit(main())
