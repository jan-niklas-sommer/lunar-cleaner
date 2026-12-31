"""E346 original vector icon bank for A Little Warmer.

Source paths below are editable, SVG output is standalone. Pillow renders the
same shape geometry at 6x antialiasing (no browser, GPU, GLB or game build).
Run once from this directory; the generated manifest is the integration map.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import hashlib
import json
import math
import re

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[3]
INK = '#18383F'; SURFACE = '#194852'; CARD = '#285C65'; EDGE = '#12323B'
CREAM = '#FFF1D6'; MUTED = '#BCD9D8'; ICE = '#99D5E7'; WARM = '#F8B85A'
COPPER = '#CC6539'; GREEN = '#B5E5B1'; ERROR = '#FFB5A1'
GRADS = {
    'cream': (CREAM, MUTED), 'ice': (CREAM, ICE, CARD),
    'metal': (MUTED, CARD, INK), 'teal': (ICE, CARD),
    'paint': (GREEN, CARD), 'warm': (CREAM, WARM, COPPER),
    'copper': (WARM, COPPER), 'ember': (CREAM, ERROR, COPPER),
    'glass': (CREAM, ICE), 'dark': (CARD, EDGE),
}
SIZES = (24, 40, 64, 96, 192)


@dataclass(frozen=True)
class Shape:
    kind: str
    geom: tuple | str
    fill: str | None
    stroke: str | None
    width: float = 2.25


def P(d, f=None, s=INK, w=2.25): return Shape('path', d, f, s, w)
def R(x,y,w,h,r,f,s=INK,sw=2.25): return Shape('rect',(x,y,w,h,r),f,s,sw)
def E(x,y,rx,ry,f,s=INK,w=2.25): return Shape('ellipse',(x,y,rx,ry),f,s,w)
def L(d,s=INK,w=2.0): return P(d,None,s,w)
def H(d,w=1.6): return L(d,CREAM,w)
def dot(x,y,c=CREAM,r=1.45): return E(x,y,r,r,c,None)


def flame(x=0,y=0, cold=False):
    # Shape is drawn in a 20x22 tile, pointed upward/left like the actual VFX.
    c1,c2 = (ICE,CREAM) if cold else ('copper','warm')
    return [P(f'M{x+17} {y+21} C{x+5} {y+22} {x+2} {y+15} {x+4} {y+9} Q{x+3} {y+5} {x} {y+1} Q{x+11} {y+3} {x+13} {y+8} Q{x+16} {y+10} {x+18} {y+4} Q{x+24} {y+16} {x+17} {y+21}Z',c1,INK,1.8),
            P(f'M{x+16} {y+19} Q{x+9} {y+19} {x+10} {y+12} Q{x+12} {y+14} {x+16} {y+10} Q{x+19} {y+16} {x+16} {y+19}Z',c2,None)]


def gauge(x,y,r=6):
    return [E(x,y,r,r,'warm'),E(x,y,r-2,r-2,CREAM,INK,1.1),
            L(f'M{x-2.6} {y+1.6} L{x} {y} L{x+2.0} {y-2.5}',COPPER,1.3),dot(x,y,INK,0.9)]


def drop(x,y,r=7,fill='ice'):
    return [P(f'M{x} {y-r-2} Q{x-r} {y-1} {x-r} {y+3} C{x-r} {y+r+2} {x+r} {y+r+2} {x+r} {y+3} Q{x+r} {y-2} {x} {y-r-2}Z',fill),
            H(f'M{x-3} {y+1} Q{x-5} {y+5} {x-1} {y+6}',1.35)]


def crystal(x,y,r=10,fill='ice'):
    return [P(f'M{x} {y-r} L{x+r*.72} {y-r*.25} L{x+r*.55} {y+r*.75} L{x-r*.22} {y+r} L{x-r*.75} {y-r*.2}Z',fill),
            P(f'M{x} {y-r} L{x+r*.18} {y+r*.22} L{x-r*.22} {y+r} L{x-r*.75} {y-r*.2}Z',ICE,None),
            L(f'M{x} {y-r} L{x+r*.18} {y+r*.22} L{x+r*.72} {y-r*.25}',CREAM,1.4)]


def flake(cx=32,cy=32,r=22, color=COPPER):
    # Original art/handkit.py::flake: six straight arms, diagonal branches
    # at .068/.115 of each arm, branch lengths .045/.115 of arm.
    a=[]
    for k in range(6):
        t=-math.pi/2+k*math.pi/3; dx,dy=math.cos(t),math.sin(t)
        x,y=cx+dx*r,cy+dy*r
        a.append(L(f'M{cx} {cy} L{x:.3f} {y:.3f}',color,max(.85,r*.20)))
        bx,by=cx+dx*r*.068/.115,cy+dy*r*.068/.115
        for side in (-1,1):
            u=t+side*math.pi/4
            ex,ey=bx+math.cos(u)*r*.045/.115,by+math.sin(u)*r*.045/.115
            a.append(L(f'M{bx:.3f} {by:.3f} L{ex:.3f} {ey:.3f}',color,max(.62,r*.155)))
    return a


def wheel(x,y,r):
    return [E(x,y,r,r,'dark'), E(x,y,r*.54,r*.54,'metal',INK,1.5),
            E(x,y,r*.25,r*.25,MUTED,INK,1.3), L(f'M{x-r*.67} {y-r*.48} L{x-r*.33} {y-r*.73}',MUTED,1.2)]


def coil(x,y, width, n=4):
    return [L(f'M{x+i*width/n:.2f} {y-4} Q{x+i*width/n-4:.2f} {y} {x+i*width/n:.2f} {y+4}',WARM,2.4) for i in range(n)]


ICONS = {}
def add(key, category, label, shapes, reference):
    assert key not in ICONS
    ICONS[key] = (category,label,shapes,reference)


TOOL_REF = 'docs/abnahme/global-materials/tools-day.jpg; src/forest_planet/global_cozy_hud.rs::TOOLS (57fcbb20)'
VEH_REF = 'docs/abnahme/E283; assets/models/vehicle_previews (legacy references); active fleet IDs'
ROBOT_REF = 'docs/abnahme/robot-visual-upgrade; art/claude-cozy/infrastructure/review/robots'
SUPPLY_REF = 'src/forest_planet/global_supply.rs::BuildKind; art/claude-cozy/infrastructure/review/supply'


# 14 exact selectable tools. Deliberately separate characteristic muzzles,
# reservoirs, hand grips and body silhouettes. There is NO weapon for breath.
add('atem','tool','Breath',[
    P('M10 40 Q18 37 23 39 C20 32 24 26 31 27 Q34 17 44 20 C53 21 55 31 51 35 Q59 41 54 48 Q48 56 39 51 Q33 57 25 52 Q18 51 19 45 Q12 46 7 44Z','ice'),
    H('M30 30 Q35 22 43 23'),H('M25 42 Q30 37 35 40'),
    L('M5 31 Q10 26 19 29 M9 22 Q14 20 18 23',CARD,2.8),dot(47,32,CREAM,2)
],TOOL_REF)
add('feuerstock','tool','Flint & steel',[
    P('M10 44 L32 23 Q35 21 38 25 L18 51 Q14 54 10 50Z','metal'),
    R(8,38,19,14,4,'copper'),H('M11 41 L20 41'),
    P('M25 43 L46 27 L52 32 L32 50 Q28 52 25 48Z','cream'),
    L('M33 42 L46 31',CARD),flame(38,7)[0],P('M49 19 L54 17 L52 22Z',WARM,None),
    L('M35 17 L31 10 M41 12 L42 5 M53 25 L59 25',WARM,2.4)
],TOOL_REF)
add('feuerzeug','tool','Lighter',[
    R(19,31,26,27,6,'ember'), P('M22 51 Q32 54 43 51 L43 55 Q37 59 25 56Z',COPPER,None),
    R(17,26,30,8,3,'metal'), P('M23 27 L24 15 Q26 10 35 12 Q43 13 43 22 L41 27Z','metal'),
    L('M28 17 L37 20 M28 20 L37 23',CREAM,1.5), E(35,21,5,5,'warm',INK,1.4),
    *flame(36,5), H('M23 36 L23 47'), E(32,43,6,6,CREAM,INK,1.2), *flake(32,43,3.8,COPPER)
],TOOL_REF)
add('sturmfeuerzeug','tool','Storm lighter',[
    R(19,31,28,27,6,'teal'), R(17,26,32,9,3,'metal'),
    P('M25 26 L25 13 Q31 9 37 13 L45 21 L40 27Z','metal'), E(40,20,7,7,'copper'),E(40,20,3.2,3.2,CREAM,INK,1.0),
    P('M37 15 Q28 3 6 8 Q16 13 25 18 Q32 22 37 20Z','ice'),H('M10 9 L32 16'),
    H('M23 36 L23 47'),R(22,51,21,3,1.5,WARM,None),dot(41,40,CREAM,2.5)
],TOOL_REF)
add('bunsenbrenner','tool','Bunsen torch',[
    R(24,30,20,28,6,'warm'),R(22,31,24,7,2,'cream'),R(22,50,24,5,2,COPPER),
    P('M22 30 Q17 22 24 16 Q32 10 42 17 Q49 23 44 30Z','metal'),E(37,23,11,10,'cream'),
    P('M29 20 L20 14 L18 8 L25 7 L34 16Z','copper'),
    P('M23 10 Q12 3 4 5 Q9 13 16 17 Q20 16 23 10Z','warm'),H('M7 6 L18 12'),
    E(37,23,6,6,'warm',INK,1.4), H('M30 40 L30 47'),L('M20 24 L16 27',COPPER,3.2)
],TOOL_REF)
add('unkrautbrenner','tool','Weed burner',[
    P('M21 33 L31 35 L29 56 Q24 60 17 56 L18 43Z','copper'),R(17,43,13,5,2,'metal'),
    P('M14 21 L24 17 L35 17 L52 19 Q57 25 53 34 L34 36 L21 32Z','paint'),
    E(51,26,7,8,'metal'),R(21,17,5,18,2,'warm'),R(37,17,5,18,2,'warm'),
    P('M15 22 L7 18 L8 12 L20 18Z','metal'),*flame(2,1),H('M27 21 L35 21'),
    E(32,27,5,5,CREAM,INK,1.0), *flake(32,27,3,COPPER), R(24,38,7,4,2,WARM)
],TOOL_REF)
add('doppel_unkrautbrenner','tool','Twin weed burner',[
    P('M20 37 L25 36 L27 51 L20 56 L14 51Z','metal'),R(16,45,11,12,3,'copper'),
    P('M20 29 L43 26 L51 34 L44 43 L25 45 L15 37Z','warm'),
    R(18,19,36,13,5,'teal'),E(54,25,7,7,'metal'),E(54,25,3,3,CREAM,INK,1),
    R(13,31,36,11,4,'teal'),E(49,36,7,7,'metal'),E(49,36,3,3,CREAM,INK,1),
    L('M19 18 L19 11 L24 11 M17 30 L12 25 L12 20',COPPER,2.7),
    P('M20 20 L10 16 L6 11 L14 10 L25 16Z','warm',INK,1.7),
    P('M12 32 L5 28 L4 22 L11 22 L17 28Z','warm',INK,1.7),H('M26 22 L41 22'),H('M22 33 L37 33')
],TOOL_REF)
add('flammenwerfer','tool','Flamethrower',[
    P('M32 36 L33 52 L24 57 L18 51 L24 38Z','metal'),R(22,45,7,13,3,'copper'),
    P('M23 23 L53 30 Q59 35 55 42 L43 47 L17 32Z','ember'),
    R(40,33,12,9,4,'metal'),L('M35 31 L33 26 M41 33 L39 28 M47 35 L45 31',CREAM,2),
    E(19,26,10,12,'warm'),E(16,24,6,8,'dark'),
    P('M14 24 C5 21 3 14 6 8 Q8 11 12 11 Q9 6 13 3 Q18 12 20 20 Q20 23 14 24Z','copper'),
    P('M15 21 Q10 17 11 12 Q16 14 17 20Z','warm',None),H('M27 27 L43 34')
],TOOL_REF)
add('grosser_flammenwerfer','tool','Heavy flamethrower',[
    P('M25 38 L18 40 L17 55 L22 57 L31 44Z','metal'),R(15,46,8,12,3,'copper'),
    P('M17 25 L47 25 Q55 26 57 35 Q58 43 49 47 L23 44Z','teal'),
    R(29,25,5,20,2,'warm'),R(42,25,5,21,2,'warm'),E(53,36,7,12,'metal'),
    P('M18 22 L9 26 L10 41 L23 44 L29 35 L26 25Z','metal'),E(13,33,8,10,'dark'),
    L('M18 29 L21 29 M18 36 L21 36',WARM,2.6),R(35,18,10,9,4,'warm'),
    P('M8 32 Q2 24 6 18 Q4 13 3 9 Q13 12 17 20 Q23 28 8 32Z','copper',INK,1.8),
    P('M10 28 Q8 23 10 19 Q17 24 10 28Z','warm',None), H('M30 30 L40 30')
],TOOL_REF)
add('lava_gun','tool','Lava gun',[
    P('M27 35 L33 44 L29 56 Q24 60 19 55 L23 40Z','ember'),R(22,43,9,4,2,'metal'),
    P('M13 21 L38 16 L48 20 L55 28 L54 38 L45 43 L21 36 L14 28Z','ember'),
    P('M12 18 L25 16 L26 29 L15 32 L9 26Z','metal'),R(20,25,14,5,2,'warm'), R(21,25,4,5,1.2,COPPER),
    *gauge(45,19,7),L('M35 37 L37 40 L45 40',WARM,2),*drop(9,8,5,'warm'),H('M35 23 L43 25')
],TOOL_REF)
add('lavawerfer','tool','Lava launcher',[
    P('M23 36 L21 52 L16 57 L12 55 L16 39Z','metal'),R(13,46,8,12,3,'warm'),
    P('M18 23 L38 18 L52 22 L58 34 L52 47 L29 50 L14 38Z','paint'),
    P('M25 27 L37 24 L39 32 L29 35Z','copper',INK,1.5),R(43,13,10,11,3,'metal'),R(41,12,14,4,2,'warm'),
    E(16,31,10,11,'metal'),E(13,30,6,7,'dark'),
    P('M8 23 L4 15 L11 10 L17 12 L20 20 L14 25Z','copper'),P('M7 14 L10 18 L13 14 L17 19',None,WARM,2.5),
    H('M25 23 L36 21'),E(46,45,4,4,'warm',INK,1.2)
],TOOL_REF)
add('plasmapistole','tool','Plasma pistol',[
    P('M27 36 L29 52 L21 57 L16 52 L20 38Z','metal'),
    P('M17 25 L39 18 L51 21 Q59 28 54 38 L38 43 L19 36Z','teal'),
    E(50,30,9,12,'warm'),E(50,30,6,8,'dark'),dot(49,29,ICE,4.0),
    R(18,22,6,15,2,'warm'),R(12,21,8,13,2,'metal'),
    E(9,17,5,5,'ice'),P('M9 10 L10.2 15.8 L16 17 L10.2 18.2 L9 24 L7.8 18.2 L2 17 L7.8 15.8Z',CREAM,None),
    H('M28 25 L38 24'),R(24,42,6,4,2,WARM)
],TOOL_REF)
add('plasmagewehr','tool','Plasma rifle',[
    P('M34 38 L30 54 L24 57 L19 53 L23 39Z','metal'),R(21,45,9,11,2,'copper'),
    P('M22 26 L42 17 L56 24 L58 37 L44 48 L29 42Z','copper'),
    P('M31 26 L42 22 L52 26 L52 34 L37 40 L31 33Z','teal',INK,1.5),*gauge(49,37,5.5),
    P('M23 27 L12 20 L16 12 L32 18 L36 24Z','metal'),*coil(15,18,14,4),
    P('M12 15 Q4 5 4 16 Q4 24 11 20Z','ice'),L('M3 11 Q11 9 12 15 M5 22 Q12 22 12 18',ICE,2.1),H('M35 24 L43 22')
],TOOL_REF)
add('plasmawerfer','tool','Plasma launcher',[
    P('M25 38 L20 54 L13 57 L9 52 L17 39Z','metal'),R(13,46,9,11,3,'ember'),
    P('M16 22 Q29 13 45 19 Q57 24 58 37 Q53 50 38 52 Q23 51 15 37Z','warm'),
    E(47,35,13,15,'copper'),E(48,35,8,10,'dark'),P('M47 25 L48 34 L55 28 L52 37 L49 45 L46 37 L41 42 L44 33Z',ICE,INK,1.0),
    R(30,11,8,9,3,'cream'),L('M34 11 L34 7',INK,2.1),dot(34,7,WARM,2.4),
    E(20,26,4,6,'teal',INK,1.1),E(29,26,3,4,'teal',INK,1.0),
    P('M12 22 L7 18 L10 10 L16 9 L19 15 L17 20Z','ice'),H('M26 20 L34 19')
],TOOL_REF)

# Actual five vehicle classes. Keep physical body read, distinguishing
# transport from the three dedicated heating vehicles and final UFO beam.
add('g_klasse','vehicle','G-Class · transport',[
    P('M7 25 L18 18 L43 18 L56 26 L58 42 L52 48 L12 48 L6 41Z','paint'),
    P('M18 18 L27 11 L47 12 L55 21 L43 23Z','cream'),
    P('M11 27 L19 22 L31 22 L31 35 L11 35Z','glass'),P('M35 23 L43 23 L51 28 L51 34 L35 35Z','glass'),
    L('M9 38 L55 38 M33 22 L33 43',INK,2),R(8,41,9,5,1.8,'ember'),R(49,40,8,5,2,'warm'),
    L('M39 37 L44 37',CREAM,1.8),*wheel(18,47,8),*wheel(47,47,8),H('M25 14 L43 14')
],VEH_REF)
add('cessna','vehicle','Cessna · belly heater',[
    P('M8 36 L20 31 L29 23 L46 24 Q55 25 59 30 L57 38 L40 42 L25 43 L15 46 L7 42Z','cream'),
    P('M18 31 L7 19 L12 17 L25 29Z','copper'),P('M29 24 L28 14 L34 12 L36 23Z','warm'),
    P('M19 18 L44 10 L55 15 L34 24 L13 27 L8 23Z','cream'),P('M21 21 L44 14 L48 15 L27 23Z',COPPER,None),
    P('M37 27 L45 27 L49 31 L47 36 L37 36Z','glass'),L('M24 37 L51 37',COPPER,3),
    L('M57 18 L58 43',CARD,2.4),E(58,31,3,7,MUTED,INK,1.3),
    L('M25 44 L24 50 M46 41 L45 48',INK,2),*wheel(24,52,4.2),*wheel(45,50,4.2),
    P('M30 43 L35 43 L39 48 L37 51 L31 47Z','copper',INK,1.5)
],VEH_REF)
add('unimog','vehicle','Unimog · heating truck',[
    P('M6 22 L22 22 L30 31 L30 43 L58 43 L57 48 L7 48 L6 40Z','warm'),
    P('M9 24 L20 24 L27 31 L27 35 L9 35Z','glass'),R(8,38,10,5,2,'cream'),
    R(29,28,27,15,7,'teal'),R(33,28,4,15,1.5,'copper'),R(50,28,4,15,1.5,'warm'),
    P('M27 24 L29 15 L37 15 L39 27 L30 28Z','warm'),P('M33 16 L41 11 L51 12 L55 19 L51 24 L41 23Z','teal'),
    E(53,18,6,6,'copper'),E(54,18,3.2,3.2,'dark',INK,1),L('M43 14 L48 14',CREAM,1.4),
    *wheel(16,49,9),*wheel(45,49,9),L('M9 19 L20 19',CREAM,2.2)
],VEH_REF)
add('hovercraft','vehicle','Hovercraft · heater',[
    P('M6 39 Q12 34 24 33 L50 33 Q58 34 59 44 Q56 53 34 55 Q12 55 6 48Z','dark'),
    P('M7 35 Q18 28 24 27 L43 25 L54 30 L58 38 Q45 44 14 43Z','warm'),
    P('M18 28 L26 19 L37 20 L41 28 L30 34 L17 34Z','teal'),P('M26 21 L34 22 L37 27 L25 29Z','glass',INK,1.5),
    E(46,24,10,12,'metal'),E(46,24,7,9,'dark',INK,1.2),L('M46 15 L46 33 M39 21 L53 27 M53 21 L39 27',MUTED,2.2),dot(46,24,WARM,2.5),
    P('M19 27 L13 22 L6 25 L9 30 L17 31Z','copper'),H('M13 46 Q32 51 49 45'),L('M18 38 L34 38',CREAM,2)
],VEH_REF)
add('ufo','vehicle','UFO · late-game melt beam',[
    P('M23 39 L16 55 Q32 59 48 55 L40 39Z','ice',None),
    P('M6 29 Q20 20 32 22 Q45 22 58 29 L58 36 Q49 45 32 45 Q14 45 6 36Z','metal'),
    E(32,29,25,9,'cream'),P('M9 29 Q18 35 32 35 Q46 35 55 29 L54 34 Q45 40 32 40 Q18 40 10 34Z','teal'),
    E(32,28,13,6,'glass',INK,1.7),P('M22 28 C22 18 26 11 32 11 C39 11 42 18 42 28 Q32 32 22 28Z','glass',INK,1.8),H('M26 23 Q26 15 32 14'),
    *[dot(x,y,WARM,1.8) for x,y in [(15,36),(24,38),(33,39),(42,38),(50,36)]],L('M26 46 L24 53 M38 46 L41 53',CREAM,1.6)
],VEH_REF+'; fleet_profiles.rs::VEHICLE_IDS current ufo; historical raumschiff alias only')
add('jetpack','equipment','Jetpack',[
    R(22,12,20,36,7,'teal'),R(9,19,15,30,6,'copper'),R(40,19,15,30,6,'copper'),
    R(10,25,13,5,2,'warm'),R(41,25,13,5,2,'warm'),R(16,48,8,5,2,'metal'),R(40,48,8,5,2,'metal'),
    P('M20 53 L17 59 L13 54Z','warm',None),P('M44 53 L47 59 L51 54Z','warm',None),
    P('M27 22 L36 22 L37 32 L32 38 L27 32Z','cream'),H('M26 15 L35 15'),L('M18 18 L18 14 L27 14 M46 18 L46 14 L37 14',INK,2.4)
],SUPPLY_REF+'; art/claude-cozy/infrastructure/review/equipment/jetpack_vergleich.jpg')


def robot_body(large=False):
    if large:
        return [P('M7 39 L13 32 L49 32 L57 40 L55 50 L47 54 L16 54 L7 49Z','dark'),
                *[E(x,44,4.5,4.5,'metal',INK,1.4) for x in (17,28,39,49)],
                P('M13 35 L16 21 L29 16 L47 19 L52 35Z','warm'),R(20,25,24,11,3,'teal'),
                P('M28 17 L30 11 L41 11 L45 16 L44 23 L31 23Z','copper'),E(44,17,5,5,'dark'),
                E(45,17,2,2,WARM,None),R(18,21,5,7,2,'cream'),R(46,29,8,5,2,'copper'),H('M22 22 L28 19')]
    return [P('M10 40 L17 35 L47 35 L54 40 L51 50 L14 50 L10 46Z','dark'),
            *[E(x,44,4.5,4.5,'metal',INK,1.4) for x in (20,32,44)],
            P('M16 36 L16 24 L23 17 L43 17 L48 24 L48 36Z','warm'),
            R(22,22,17,10,4,'teal'),dot(27,27,CREAM,1.9),dot(35,27,CREAM,1.9),
            P('M43 24 L51 18 L57 22 L55 30 L48 31Z','copper'),E(54,24,3.7,4.0,'dark',INK,1.3),dot(54,24,WARM,1.5),
            L('M29 17 L29 10 L33 8',INK,2),dot(34,8,WARM,2.2),H('M19 25 L19 32')]


add('kleiner_roboter','robot','Small heating robot',robot_body(),ROBOT_REF)
add('grosser_roboter','robot','Large heating robot',robot_body(True),ROBOT_REF)
add('fahrzeughelfer','equipment','Vehicle helper',[
    P('M11 37 L15 26 L23 20 L44 20 L53 28 L53 44 L10 45Z','cream'),
    R(19,22,24,14,5,'teal'),E(26,29,2.8,3,ICE,None),E(36,29,2.8,3,ICE,None),
    P('M16 37 L6 40 L8 46 L19 46 M49 37 L59 40 L57 46 L46 46Z','metal'),
    *wheel(19,48,6),*wheel(43,48,6),R(26,14,10,7,3,'warm'),L('M31 13 L31 8',INK,2),dot(31,8,COPPER,2.6)
],ROBOT_REF+'; historical helper not an extra purchasable RobotKind')
add('gasanschluss','industry','Gas connector',[
    P('M7 43 L20 36 L43 36 L57 43 L56 53 L11 53Z','cream'),R(20,22,22,22,5,'teal'),
    R(24,12,14,12,4,'copper'),R(21,10,20,4,2,'warm'),
    P('M42 25 L50 25 Q55 25 55 31 L55 37 L47 37 L47 33 L42 33Z','copper'),
    *gauge(31,31,6.8),R(25,41,13,5,2,'metal'),H('M24 21 L24 26')
],SUPPLY_REF)
add('pipeline','industry','Gas pipeline',[
    P('M10 19 L19 12 L35 16 L35 30 L53 36 L55 47 L45 53 L26 46 Q20 44 20 37 L20 24 L10 31Z','copper'),
    E(13,25,8,8,'metal'),E(13,25,4.5,4.5,'dark',INK,1.4),E(49,44,8,9,'metal'),E(50,44,4.8,5.4,'dark',INK,1.4),
    R(20,17,15,5,2,'warm'),P('M34 31 L41 33 L40 45 L34 43Z','warm',INK,1.5),H('M26 24 L26 34 Q26 39 31 41')
],SUPPLY_REF)
add('speicher','industry','Energy storage',[
    P('M8 48 L15 42 L48 42 L57 48 L54 55 L10 55Z','cream'),R(13,15,38,35,7,'teal'),
    R(19,11,26,8,3,'metal'),R(17,21,30,20,4,'dark'),R(21,25,22,12,2,'ice'),
    P('M33 25 L25 32 L31 32 L29 37 L39 29 L33 29Z',WARM,INK,1.0),
    R(13,43,38,5,2,'copper'),dot(20,46,CREAM,1.2),dot(44,46,CREAM,1.2),H('M17 17 L28 17')
],SUPPLY_REF)
add('solarzelle','industry','Solar panel',[
    P('M26 31 L21 49 L10 54 L13 57 L51 57 L55 53 L42 49 L38 30Z','metal'),
    P('M9 17 L47 10 L58 35 L18 43Z','warm'),P('M13 19 L45 14 L53 32 L21 39Z','teal'),
    L('M24 17 L32 37 M34 16 L43 34 M17 28 L49 22 M20 34 L51 28',ICE,1.5),
    H('M17 20 L44 15'),E(53,8,4,4,'warm',COPPER,1.1),L('M53 1 L53 3 M59 4 L60 3 M46 5 L44 3',COPPER,1.8)
],SUPPLY_REF)
add('gasgenerator','industry','Gas generator',[
    P('M7 45 L13 40 L50 40 L57 46 L53 54 L9 54Z','cream'),R(11,21,42,27,5,'copper'),
    R(16,26,19,14,3,'dark'),L('M20 29 L31 29 M20 33 L31 33 M20 37 L31 37',MUTED,1.6),
    E(44,33,8,8,'teal'),P('M44 26 L38 33 L43 33 L41 39 L50 31 L45 31Z',WARM,INK,1.2),
    P('M18 20 L18 13 L27 13 L27 20Z','metal'), P('M45 20 L45 12 L51 10 L55 14 L51 20Z','metal'),
    R(14,44,35,3,1.2,WARM,None),H('M13 25 L13 35')
],SUPPLY_REF+'; current BuildKind::GasGenerator')
add('gasfeld','industry','Gas field',[
    P('M7 46 Q11 36 21 41 Q30 28 37 39 Q45 33 56 46 L53 53 L11 53Z','paint'),
    P('M23 44 L28 35 L36 35 L41 43Z','dark'),P('M28 35 Q19 23 25 17 Q28 15 31 20 Q29 10 37 9 Q45 12 41 22 Q50 19 50 26 Q46 34 36 35Z','ice'),
    H('M33 26 Q30 21 34 17'),L('M14 48 L18 46 M43 46 L47 48',GREEN,2)
],SUPPLY_REF)


def house():
    return [P('M12 30 L32 14 L51 30 L49 53 L15 53Z','warm'),
            P('M7 29 L28 10 Q32 7 36 11 L58 29 L53 35 L32 17 L11 35Z','ice'),
            R(28,36,13,17,3,'copper'),R(17,34,8,10,2,'glass'),L('M21 34 L21 44 M17 39 L25 39',INK,1.3),
            R(45,11,7,13,2,'copper'),H('M12 28 L29 13'),dot(37,44,WARM,1.2)]


def map_icon():
    return [P('M7 16 L23 9 L42 15 L57 9 L57 49 L41 56 L23 50 L7 56Z','cream'),
            P('M23 10 L42 15 L41 55 L23 49Z','ice',None),
            L('M23 11 L23 50 M42 16 L41 55',CARD,1.8),L('M12 42 Q21 31 28 37 Q34 43 47 28',CARD,2.7),
            E(44,23,7,7,'copper'),P('M40 26 L44 36 L48 26Z','copper',None),dot(44,23,CREAM,2.2),
            L('M13 21 L19 18 M46 46 L51 44',MUTED,1.7)]


def pin():
    return [P('M32 58 C26 47 12 39 12 24 Q12 7 32 6 Q52 7 52 24 C52 39 40 48 32 58Z','copper'),
            E(32,24,10,10,'cream'),E(32,24,5.5,5.5,'teal',INK,1.2),H('M16 20 Q20 10 29 10')]


def gear():
    return [P('M26 7 L38 7 L40 14 L46 17 L53 15 L59 25 L54 31 L54 36 L58 42 L51 53 L44 51 L39 54 L37 59 L26 59 L23 52 L17 48 L11 50 L5 40 L10 34 L10 28 L5 22 L12 12 L19 15 L24 12Z','metal'),
            E(32,33,15,15,'cream'),E(32,33,8,8,'teal'),H('M15 22 L20 19 M27 11 L35 11')]


def person(x=32,y=15,scale=1):
    r=9*scale; w=13*scale
    return [E(x,y,r,r,'warm'), P(f'M{x-w} {y+30*scale} Q{x-w} {y+12*scale} {x} {y+11*scale} Q{x+w} {y+12*scale} {x+w} {y+30*scale} Q{x} {y+35*scale} {x-w} {y+30*scale}Z','teal'),
            H(f'M{x-5*scale} {y-4*scale} Q{x-3*scale} {y-7*scale} {x+2*scale} {y-6*scale}',1.3*scale)]


STATUS_REF='assets/ui/svg/status; src/forest_planet/global_map_adapter.rs; global_weather.rs (57fcbb20)'
MENU_REF='src/studio/cozy_menu/mod.rs::Art icon IDs (57fcbb20)'
add('nav-homebase','navigation','Homebase',house(),STATUS_REF)
add('nav-map','navigation','Map',map_icon(),STATUS_REF)
add('nav-shop','navigation','Workbench shop',[
    R(12,21,40,33,6,'warm'),R(9,18,46,9,3,'cream'),P('M17 29 L47 29 L44 47 L20 47Z','copper'),
    P('M22 18 L23 9 Q32 5 41 9 L42 18Z',None,INK,3.8),E(32,38,7,7,'cream'),P('M29 33 L35 33 L35 43 L29 43Z','metal',INK,1.0),H('M17 25 L26 25')
],STATUS_REF)
add('nav-statistics','navigation','Statistics',[
    R(9,8,46,48,5,'cream'), L('M17 18 L17 48 L48 48',INK,2.6),R(22,35,6,12,1.5,'teal'),R(32,27,6,20,1.5,'ice'),R(42,19,6,28,1.5,'warm'),
    L('M19 30 L30 22 L41 13',COPPER,2.5),dot(30,22,COPPER,1.6),dot(41,13,COPPER,1.6)
],STATUS_REF)
add('nav-marker','navigation','Map marker',pin(),STATUS_REF)
add('nav-garage','navigation','Garage',[
    P('M8 25 L32 10 L56 25 L54 55 L10 55Z','cream'),P('M7 25 L32 8 L58 25 L54 31 L32 17 L10 31Z','teal'),R(15,30,34,25,3,'dark'),
    R(19,38,27,16,5,'warm'),P('M23 38 L27 30 L38 30 L42 38Z','glass'),R(21,51,6,5,1.5,'metal'),R(38,51,6,5,1.5,'metal'),H('M19 42 L24 42'),H('M39 42 L43 42')
],MENU_REF)
add('nav-research','navigation','Research',[
    R(25,7,14,9,3,'metal'),P('M28 16 L28 28 L12 49 Q11 56 19 57 L46 57 Q54 55 50 48 L36 28 L36 16Z','cream'),
    P('M17 44 Q24 40 33 44 Q42 47 48 43 L51 50 Q51 54 46 54 L19 54 Q15 53 17 44Z','teal',INK,1.5),
    *[dot(x,y,ICE,r) for x,y,r in [(27,47,2),(36,41,2.3),(40,49,1.3)]],H('M29 31 L22 41'),dot(42,16,WARM,3)
],MENU_REF)
add('nav-industry','navigation','Industry',[
    P('M8 30 L19 22 L19 33 L34 24 L34 34 L49 26 L55 34 L55 55 L8 55Z','cream'),R(43,11,8,18,2,'copper'),R(41,8,12,5,2,'metal'),
    *[R(x,40,7,8,1.7,'teal',INK,1.3) for x in (13,24,35)],R(46,45,7,10,1.5,'dark'),H('M10 31 L17 26')
],MENU_REF)
add('nav-fieldbook','navigation','Fieldbook',[
    P('M7 14 Q20 7 32 14 Q44 8 57 14 L57 52 Q44 47 32 56 Q19 47 7 52Z','cream'),
    P('M7 14 Q19 7 32 14 L32 56 Q19 47 7 52Z','ice',None),L('M32 15 L32 55',INK,2.2),
    L('M13 23 L24 21 M13 30 L25 28 M13 37 L25 35 M39 23 L51 21 M39 30 L51 28 M39 37 L49 35',CARD,2),
    P('M40 12 L48 11 L48 28 L44 24 L40 28Z','copper',INK,1.4)
],MENU_REF)
add('icon-solo','navigation','Solo',person(),MENU_REF)
add('icon-duo','navigation','Co-op',person(42,19,.78)+person(23,16,.91),MENU_REF)
add('icon-settings','navigation','Settings',gear(),MENU_REF)
add('icon-back','navigation','Back',[
    P('M7 31 L24 13 L31 19 L24 27 L50 27 L50 19 L58 19 L58 43 Q58 49 50 49 L25 49 L32 41 L24 34 L17 42Z','warm'),H('M12 31 L24 18'),L('M34 44 L50 44',COPPER,2.4)
],MENU_REF)
add('icon-controller','input','Controller',[
    P('M12 17 Q22 14 29 19 L35 19 Q43 14 52 17 Q60 22 59 43 Q59 50 53 49 L42 39 L22 39 L11 49 Q5 50 5 43 Q4 22 12 17Z','cream'),
    L('M15 28 L25 28 M20 23 L20 33',INK,4.2),E(42,28,3.5,3.5,'teal',INK,1.2),E(50,23,3.5,3.5,'warm',INK,1.2),
    dot(31,32,COPPER,2),H('M10 21 L17 19')
],MENU_REF)
add('icon-keyboard','input','Keyboard',[
    R(5,15,54,34,5,'cream'),*[R(10+x*9,20+y*8,6,6,1.3,'teal',INK,0.9) for x in range(5) for y in range(2)],
    R(12,37,8,6,1.3,'teal',INK,1.0),R(23,37,23,6,1.3,'warm',INK,1.0),R(49,37,5,6,1.3,'teal',INK,1.0),H('M9 17 L28 17')
],MENU_REF)
add('icon-mouse','input','Mouse',[
    R(18,9,28,47,14,'cream'),L('M18 29 L46 29 M32 9 L32 29',INK,2.3),R(28,15,8,12,3,'copper'),H('M22 32 Q21 44 26 49')
],MENU_REF)
add('icon-check','status','Confirmed',[
    E(32,32,23,23,'paint'),P('M15 32 L22 25 L29 33 L43 17 L50 24 L30 48Z',CREAM,INK,2),H('M16 17 Q23 10 32 11')
],MENU_REF)
add('icon-lock','status','Locked',[
    P('M19 27 L19 19 Q19 8 32 8 Q45 8 45 19 L45 27 L38 27 L38 19 Q38 15 32 15 Q26 15 26 19 L26 27Z','metal'),
    R(12,25,40,29,6,'warm'),E(32,36,4,4,'dark',None),P('M30 38 L34 38 L36 46 L28 46Z','dark',None),H('M16 30 L24 30')
],MENU_REF)
add('warning','status','Warning',[
    P('M31 8 Q34 5 37 10 L58 46 Q61 54 53 55 L11 55 Q3 54 7 47Z','warm'),R(29,20,6,20,2.4,INK,None),E(32,47,3.3,3.3,INK,None),H('M13 44 L31 14')
],STATUS_REF)
add('icon-error','status','Error',[
    E(32,32,24,24,'ember'),L('M22 22 L42 42 M42 22 L22 42',INK,5.5),H('M13 24 Q17 13 27 11')
],MENU_REF)
add('icon-info','status','Information',[
    E(32,32,24,24,'ice'),E(32,18,3.7,3.7,INK,None),R(29,27,6,19,2,INK,None),H('M13 24 Q17 13 27 11')
],MENU_REF)
add('icon-pause','input','Pause',[
    E(32,32,24,24,'cream'),R(20,18,9,28,3,'teal'),R(35,18,9,28,3,'teal'),H('M13 23 Q19 13 27 11')
],MENU_REF)


def coin(x,y,r):
    return [E(x,y+3,r,r*.79,'copper'),E(x,y,r,r*.79,'warm'),E(x,y,r*.7,r*.55,None,COPPER,1.7),
            H(f'M{x-r*.68} {y-r*.25} Q{x-r*.46} {y-r*.53} {x} {y-r*.6}',1.6)]


add('resource-money','resource','Currency',coin(25,39,18)+coin(41,24,16)+[
    L('M44 19 Q35 15 35 23 Q35 31 45 29 M34 22 L44 22 M34 26 L43 26',COPPER,1.8)
],STATUS_REF)
add('resource-area','resource','Thawed area (m²)',[
    P('M7 31 L31 16 L58 31 L33 51Z','ice'),P('M7 31 L33 51 L33 56 L7 37Z','teal'),P('M33 51 L58 31 L58 36 L33 56Z','metal'),
    P('M17 31 L32 22 L47 31 L32 43Z','paint',INK,1.7),L('M13 29 L52 29 M20 40 L40 20',CREAM,1.4),
    L('M22 15 L42 15 M22 11 L22 18 M42 11 L42 18',CARD,2.2)
],STATUS_REF+'; actual m² progression unit')
add('resource-gas','resource','Gas',[
    R(17,14,30,43,9,'teal'),R(24,7,16,10,3,'metal'),R(20,9,24,4,2,'warm'),R(16,23,32,5,2,'warm'),R(16,45,32,5,2,'copper'),
    *flame(22,26,True),H('M20 17 L20 22'),H('M20 52 L27 54')
],STATUS_REF)
add('resource-power','resource','Energy',[
    R(15,10,34,47,7,'teal'),R(25,5,14,6,2,'metal'),R(19,15,26,37,4,'cream'),
    P('M36 17 L24 34 L32 34 L28 49 L42 30 L34 30Z','warm'),H('M20 16 L27 16')
],STATUS_REF)
add('resource-plasma','resource','Plasma',[
    E(32,32,23,23,'teal'),E(32,32,18,18,'ice'), E(32,32,11,11,'glass',ICE,2.0),
    P('M32 12 L35 28 L51 32 L35 35 L32 52 L29 35 L13 32 L29 28Z',CREAM,None),
    L('M14 37 Q32 12 51 24 M16 20 Q35 46 50 42',ICE,2.0),H('M13 27 Q14 16 24 11')
],STATUS_REF)
add('resource-water','resource','Meltwater',drop(32,31,20,'ice')+[
    P('M24 43 Q33 47 39 42 L37 47 Q30 50 24 43Z',CREAM,None)
],STATUS_REF)


def snow_cloud():
    return [P('M14 38 Q7 35 9 26 Q11 18 21 20 Q25 8 36 12 Q43 13 45 20 Q56 18 58 30 Q59 40 48 42 L16 42Z','ice'),
            H('M20 24 Q24 15 33 16'),H('M11 31 Q13 25 20 25')]


def sun(cx=32,cy=32,r=15):
    a=[]
    for k in range(8):
        t=k*math.pi/4; a.append(L(f'M{cx+math.cos(t)*(r+4):.1f} {cy+math.sin(t)*(r+4):.1f} L{cx+math.cos(t)*(r+9):.1f} {cy+math.sin(t)*(r+9):.1f}',COPPER,3.5))
    return a+[E(cx,cy,r,r,'warm'),H(f'M{cx-r*.65:.1f} {cy-2} Q{cx-r*.35:.1f} {cy-r*.7:.1f} {cx+2} {cy-r*.68:.1f}')]


add('weather-clear','weather','Clear',sun(),STATUS_REF)
add('weather-cloudy','weather','Cloudy',sun(43,19,8)+snow_cloud(),STATUS_REF)
add('weather-snow','weather','Snow',snow_cloud()+flake(32,51,9,CARD)+[dot(14,48,CARD,2.1),dot(49,49,CARD,2.1)],STATUS_REF)
add('weather-sleet','weather','Sleet',snow_cloud()+drop(23,48,4,'ice')+flake(40,52,6,CARD),STATUS_REF)
add('weather-fog','weather','Fog',[
    P('M13 26 Q11 18 20 17 Q24 7 35 12 Q42 15 43 20 Q54 18 57 27 L54 31 L15 31Z','ice'),
    L('M8 35 Q21 32 32 35 Q44 38 56 35 M11 44 Q22 41 32 44 Q44 47 51 44 M18 52 L46 52',CARD,4.4),
    L('M10 34 L21 33 M14 43 L25 42',CREAM,1.2)
],STATUS_REF)
add('weather-freezing-rain','weather','Freezing rain',snow_cloud()+drop(18,48,4,'ice')+drop(34,48,5,'ice')+drop(50,48,4,'ice'),STATUS_REF)
add('weather-thunderstorm','weather','Thunderstorm',snow_cloud()+[
    P('M34 34 L19 49 L31 49 L24 59 L46 42 L34 42Z','warm',INK,1.8)
],STATUS_REF)
add('weather-front-approaching','weather','Front approaching',[
    P('M12 28 Q12 19 21 19 Q25 10 35 13 Q40 17 41 23 Q53 25 52 34 L15 34Z','teal'),
    L('M7 42 Q20 37 42 42 L52 42 M38 35 L52 42 L38 49 M8 52 L26 52',INK,6.1),
    L('M7 42 Q20 37 42 42 L52 42 M38 35 L52 42 L38 49 M8 52 L26 52',WARM,3.8)
],STATUS_REF)
add('weather-blizzard','weather','Blizzard',snow_cloud()+[
    L('M7 46 Q17 40 31 46 Q41 49 56 44 M8 54 Q23 50 43 55',CARD,3.5),
    *flake(50,52,6,ICE),*flake(17,44,5,CREAM)
],STATUS_REF)


# Frost families preserve the seven historical symbol IDs for readers that
# still expose them; the current forest frost marker has its own ice-snow key.
add('ice-snow','frost','Snow / remaining frost',[
    P('M7 39 Q13 32 22 35 Q24 23 34 22 Q45 22 47 34 Q54 34 58 44 Q59 52 49 55 L16 55 Q5 54 7 39Z','ice'),
    *flake(32,34,11,CARD),H('M14 43 Q18 38 24 40')
],STATUS_REF)
add('ice-normal','frost','Normal ice',crystal(32,31,23,'ice'),STATUS_REF)
add('ice-blue','frost','Blue ice',[
    P('M13 46 L15 25 L29 6 L43 20 L50 13 L58 31 L45 53 L26 57Z','teal'),
    P('M29 6 L33 31 L26 57 L13 46 L15 25Z','ice',None),P('M43 20 L43 37 L58 31 L45 53 L33 31Z','ice',None),
    H('M29 7 L33 31 L43 20 M33 31 L43 37 L50 14',1.8)
],STATUS_REF)
add('ice-glacier','frost','Glacier',[
    P('M5 48 L17 25 L28 32 L41 8 L58 42 L54 54 L10 54Z','ice'),
    P('M41 8 L37 30 L43 42 L33 54 L18 51 L28 32Z','teal',None),L('M18 25 L22 42 L15 52 M37 30 L47 27',CREAM,2)
],STATUS_REF)
add('ice-black','frost','Black ice',crystal(32,31,23,'dark')+[
    P('M32 8 L36 34 L50 24 L44 46 L26 53 L15 26Z','metal',None),L('M32 9 L36 34 L26 52 M35 27 L20 23 M32 41 L44 43',ICE,2.4),H('M15 26 L31 10',1.8)
],STATUS_REF)
add('ice-crystal','frost','Crystal ice',crystal(17,38,12,'teal')+crystal(46,34,12,'ice')+crystal(31,27,19,'ice'),STATUS_REF)
add('ice-ancient','frost','Ancient ice',[
    P('M10 19 L31 8 L53 19 L52 47 L32 57 L12 49Z','teal'),P('M32 11 L33 23 L19 35 L32 44 L32 56',None,CREAM,2.4),
    P('M38 18 L46 24 L46 35 L38 40 L32 34 L33 25Z','warm',INK,1.6),dot(23,21,MUTED,1.5)
],STATUS_REF)
add('ice-alien','frost','Alien ice',[
    P('M11 45 L15 23 L31 7 L49 17 L56 42 L42 55 L22 55Z','paint'),
    P('M31 9 L33 29 L19 42 L23 54 L11 45 L15 23Z','teal',None),P('M34 22 L44 32 L35 45 L24 33Z','ice'),
    L('M31 9 L34 22 M44 32 L53 40 M34 46 L41 53',CREAM,1.8)
],STATUS_REF)


def tree(x,y,r=17,fill='paint'):
    return [R(x-3,y+1,6,r,2.2,'copper'),
            P(f'M{x} {y-r-12} L{x+r*.72} {y-r*.1} L{x+r*.39} {y-r*.1} L{x+r} {y+r*.6} Q{x} {y+r} {x-r} {y+r*.6} L{x-r*.4} {y-r*.1} L{x-r*.72} {y-r*.1}Z',fill),
            P(f'M{x} {y-r-12} L{x+r*.7} {y-r*.1} L{x+r*.39} {y-r*.1} L{x} {y-r*.4} L{x-r*.4} {y-r*.1} L{x-r*.72} {y-r*.1}Z','ice',None),
            H(f'M{x-r*.56} {y+r*.32} Q{x-r*.2} {y+r*.44} {x+r*.15} {y+r*.31}',1.35)]


BIOME_REF='src/forest_planet/biome.rs::ALL_BIOMES (57fcbb20)'
add('biome-conifer','biome','Conifer forest',tree(17,35,12)+tree(47,37,11)+tree(32,36,19),BIOME_REF)
add('biome-mixedwood','biome','Mixed wood',tree(17,36,12)+[
    R(39,31,7,23,2,'copper'),P('M30 33 Q22 22 32 18 Q32 8 43 9 Q53 10 54 19 Q63 23 57 33 Q49 40 38 35Z','paint'),
    P('M32 18 Q31 13 40 12 Q48 10 53 18 Q43 22 38 18Z',GREEN,None),L('M42 43 L42 52',CREAM,1.3)
],BIOME_REF)
add('biome-meadow','biome','Meadow',[
    P('M6 48 Q18 36 31 44 Q44 34 58 42 L56 55 L7 55Z','paint'),L('M17 49 Q16 35 13 29 M17 49 Q19 35 23 32 M39 49 Q42 35 46 28',CARD,2.5),
    *[E(x,y,5,5,'cream',INK,1.4) for x,y in [(15,26),(24,30),(43,23),(48,31)]],*[dot(x,y,WARM,2.5) for x,y in [(15,26),(24,30),(43,23),(48,31)]],
    H('M10 49 Q18 45 26 48')
],BIOME_REF)
add('biome-wetland','biome','Wetland',[
    P('M4 39 Q16 32 29 38 Q43 32 60 41 L57 53 Q33 60 7 51Z','ice'),
    L('M13 44 Q25 40 37 44 M28 50 Q41 46 50 49',CREAM,2.3),
    L('M19 41 L17 17 M23 40 L24 24 M45 43 L47 17 M40 42 L40 24',CARD,2.7),
    R(14,12,6,14,3,'copper'),R(44,11,6,14,3,'copper'),P('M27 43 Q24 31 32 28 Q37 34 33 41Z','paint',INK,1.5)
],BIOME_REF)
add('biome-highland','biome','Highland',[
    P('M6 51 L23 18 L31 31 L45 8 L59 51Z','metal'),P('M6 51 L16 31 L20 34 L23 18 L31 31 L45 8 L36 29 L40 41 L28 51Z','teal',None),P('M23 18 L30 31 L20 34 L16 31Z','ice'),
    P('M45 8 L53 29 L43 25 L36 29Z','ice'),L('M32 35 L45 51 M16 40 L23 46',MUTED,2),H('M41 18 L45 12')
],BIOME_REF)
add('biome-tundra','biome','Tundra',[
    P('M6 42 Q15 37 24 39 Q45 29 58 41 L55 54 L8 54Z','ice'),P('M19 40 L25 27 L38 27 L43 42Z','metal'),
    P('M25 27 L38 27 L43 34 L34 37 L23 33Z','cream'),L('M13 48 L15 36 L20 41 M48 47 L48 35 L44 40 M48 39 L53 35',CARD,2.4),
    *flake(47,18,8,CARD)
],BIOME_REF)
add('biome-desert','biome','Desert',[
    P('M6 46 Q17 37 29 43 Q48 30 58 43 L56 54 L8 54Z','warm'),P('M10 48 Q34 55 54 45 L56 53 L9 55Z','copper',None),
    P('M27 43 L27 23 Q27 17 32 17 Q37 17 37 23 L37 30 L42 30 L42 23 Q42 20 46 20 Q49 20 49 24 L49 35 L37 39 L37 46Z','paint'),
    P('M26 31 L20 31 L20 25 Q20 21 16 21 Q13 22 13 26 L13 35 L26 39Z','paint'),H('M31 23 L31 38'),
    E(13,13,6,6,'warm',COPPER,1.5)
],BIOME_REF)


RESEARCH_REF='src/forest_planet/global_research.rs::ResearchTrack.key (57fcbb20)'
add('thermodynamik','research','Thermodynamics',[
    R(23,7,18,40,9,'cream'),E(32,47,13,13,'copper'),R(29,15,6,30,3,'warm',COPPER,1.3),E(32,47,7,7,'warm',None),
    L('M36 17 L41 17 M36 25 L41 25 M36 33 L41 33',CARD,1.6),*flake(12,21,6,CARD),L('M48 40 Q44 33 49 28 Q55 22 51 18',COPPER,3.8)
],RESEARCH_REF)
add('geologie','research','Geology',crystal(27,36,20,'ice')+crystal(48,40,10,'teal')+[
    P('M11 53 L21 45 L32 49 L41 45 L51 52 L43 57 L18 57Z','copper'),P('M40 11 L51 13 L58 21 L54 26 L41 21 L34 16Z','metal'),L('M44 20 L28 41',COPPER,4.2)
],RESEARCH_REF)
add('maschinenbau','research','Engineering',gear()+[
    P('M14 48 L35 25 Q32 18 39 13 L44 17 L39 22 L43 27 L49 22 Q53 31 45 35 L38 34 L23 56Z','warm',INK,1.6)
],RESEARCH_REF)
add('robotik','research','Robotics',robot_body()+[
    P('M11 14 L19 14 L19 10 L25 16 L19 22 L19 18 L11 18Z','ice',INK,1.4)
],RESEARCH_REF)
add('plasmatechnologie','research','Plasma technology',[
    R(14,10,36,44,12,'metal'),R(19,15,26,34,6,'teal'),E(32,32,12,12,'ice'),
    P('M32 18 L35 29 L46 32 L35 35 L32 46 L29 35 L18 32 L29 29Z',CREAM,None),R(22,9,20,7,2,'warm'),R(22,49,20,7,2,'warm'),
    H('M19 17 L19 25'),dot(46,43,WARM,1.7)
],RESEARCH_REF)


# Common progress/equipment state adornments. They are distinct IDs because
# actual state is supplied by the existing widget; no baked fake gameplay.
add('status-online','status','Connected',[
    E(32,32,23,23,'paint'),L('M15 31 Q32 12 49 31 M22 38 Q32 26 42 38',INK,3.5),E(32,46,3,3,INK,None),H('M16 19 Q22 12 32 11')
],MENU_REF)
add('status-offline','status','Disconnected',[
    E(32,32,23,23,'metal'),L('M15 31 Q32 12 49 31 M22 38 Q32 26 42 38',CREAM,3.5),E(32,46,3,3,CREAM,None),L('M14 15 L51 50',ERROR,4.5)
],MENU_REF)
add('status-heat','status','Heat',[
    P('M30 7 Q27 17 35 24 Q39 27 42 18 C54 28 57 42 46 51 Q40 58 29 57 C11 55 7 41 16 28 Q19 35 21 35 Q20 19 30 7Z','copper'),
    P('M31 27 Q29 37 35 40 Q38 35 40 31 Q47 42 39 48 Q29 55 24 47 Q19 38 31 27Z','warm',None),H('M26 16 Q21 25 23 32')
],MENU_REF)
add('status-frost','status','Frost',[
    E(32,32,23,23,'ice'),*flake(32,32,18,COPPER),H('M14 20 Q22 10 32 11')
],MENU_REF+'; original flake geometry')


ALIASES = {'raumschiff':'ufo', 'nav-map-marker':'nav-marker',
           'nav-home':'nav-homebase', 'research-thermodynamics':'thermodynamik',
           'research-geology':'geologie','research-engineering':'maschinenbau',
           'research-robotics':'robotik','research-plasma':'plasmatechnologie',
           'gas_generator':'gasgenerator'}
SELECTED = [E(54,54,7,7,'warm',INK,2.1),
            L('M50 54 L53 57 L58 50',INK,2.2)]


def svg_paint(fill):
    return 'none' if fill is None else f'url(#{fill})' if fill in GRADS else fill


def svg_shape(s):
    common=f'fill="{svg_paint(s.fill)}" stroke="{svg_paint(s.stroke)}" stroke-width="{s.width}" stroke-linejoin="round" stroke-linecap="round"'
    if s.kind=='path': return f'<path d="{s.geom}" {common}/>'
    if s.kind=='rect':
        x,y,w,h,r=s.geom; return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" {common}/>'
    x,y,rx,ry=s.geom; return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" {common}/>'


def svg_doc(key, shapes, state):
    defs=''.join(f'<linearGradient id="{n}" x1="0" y1="0" x2="0" y2="1">'+''.join(
        f'<stop offset="{i/(len(v)-1):.4f}" stop-color="{color}"/>' for i,color in enumerate(v))+'</linearGradient>' for n,v in GRADS.items())
    opacity='0.52' if state=='disabled' else '1'
    extra=SELECTED if state=='selected' else []
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'+
        '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">\n'+
        f'<title>A Little Warmer — {key} ({state})</title>\n<defs>{defs}</defs>\n<g opacity="{opacity}">\n'+
        '\n'.join(svg_shape(s) for s in shapes+extra)+'\n</g>\n</svg>\n')


TOKEN=re.compile(r'[MLCQZ]|[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?')


def geometry(d):
    """Absolute M/L/Q/C/Z only; same coordinates as the SVG. Curves sampled
    at subpixel resolution; independent paths closed only when authored."""
    tokens=TOKEN.findall(d); i=0; result=[]; pts=[]
    while i<len(tokens):
        op=tokens[i]; i+=1
        if op=='Z':
            if pts: result.append((pts,True)); pts=[]
            continue
        n={'M':2,'L':2,'Q':4,'C':6}[op]
        vals=list(map(float,tokens[i:i+n])); i+=n
        if op=='M':
            if pts: result.append((pts,False))
            pts=[tuple(vals)]
        elif op=='L': pts.append(tuple(vals))
        elif op=='Q':
            a=pts[-1]; b=vals[:2]; c=vals[2:]
            for j in range(1,21):
                t=j/20; k=1-t; pts.append(tuple(k*k*a[q]+2*k*t*b[q]+t*t*c[q] for q in (0,1)))
        elif op=='C':
            a=pts[-1]; b=vals[:2]; c=vals[2:4]; v=vals[4:]
            for j in range(1,29):
                t=j/28; k=1-t; pts.append(tuple(k**3*a[q]+3*k*k*t*b[q]+3*k*t*t*c[q]+t**3*v[q] for q in (0,1)))
    if pts: result.append((pts,False))
    return result


RENDER=384
SS=RENDER/64


def rgb(s): return tuple(int(s[i:i+2],16) for i in (1,3,5))


def grad_patch(name,w,h):
    colors=tuple(map(rgb,GRADS[name])); vals=[]
    for y in range(h):
        f=y/max(1,h-1)*(len(colors)-1); j=min(len(colors)-2,int(f)); t=f-j
        vals.append(tuple(round((1-t)*a+t*b) for a,b in zip(colors[j],colors[j+1]))+(255,))
    strip=Image.new('RGBA',(1,h)); strip.putdata(vals)
    return strip.resize((w,h))


def apply_mask(canvas,mask,paint):
    box=mask.getbbox()
    if box is None: return
    w,h=box[2]-box[0],box[3]-box[1]
    fill=grad_patch(paint,w,h) if paint in GRADS else Image.new('RGBA',(w,h),rgb(paint)+(255,))
    canvas.paste(fill,box[:2],mask.crop(box))


def render_shapes(shapes,canvas=None):
    canvas=Image.new('RGBA',(RENDER,RENDER)) if canvas is None else canvas.copy()
    def coords(seq): return [(round(x*SS),round(y*SS)) for x,y in seq]
    for s in shapes:
        masks=[Image.new('L',(RENDER,RENDER)) for _ in range(2)]
        fill,stroke=(ImageDraw.Draw(im) for im in masks); width=max(1,round(s.width*SS)); half=width/2
        if s.kind=='path':
            for pts,closed in geometry(s.geom):
                p=coords(pts)
                if s.fill is not None and len(p)>2: fill.polygon(p,fill=255)
                if s.stroke is not None and len(p)>1:
                    line=p+[p[0]] if closed else p
                    stroke.line(line,fill=255,width=width,joint='curve')
                    for x,y in (p[:1] if closed else (p[0],p[-1])):
                        stroke.ellipse((round(x-half),round(y-half),round(x+half),round(y+half)),fill=255)
        elif s.kind=='rect':
            x,y,w,h,r=s.geom; x,y,w,h,r=[q*SS for q in (x,y,w,h,r)]
            box=(round(x),round(y),round(x+w),round(y+h))
            if s.fill is not None: fill.rounded_rectangle(box,radius=round(r),fill=255)
            if s.stroke is not None:
                outer=tuple(round(q+(-half if i<2 else half)) for i,q in enumerate(box))
                inner=tuple(round(q+(half if i<2 else -half)) for i,q in enumerate(box))
                stroke.rounded_rectangle(outer,radius=round(r+half),fill=255)
                if inner[0]<inner[2] and inner[1]<inner[3]: stroke.rounded_rectangle(inner,radius=max(0,round(r-half)),fill=0)
        else:
            x,y,rx,ry=[q*SS for q in s.geom]; box=tuple(round(q) for q in (x-rx,y-ry,x+rx,y+ry))
            if s.fill is not None: fill.ellipse(box,fill=255)
            if s.stroke is not None:
                outer=tuple(round(q+(-half if i<2 else half)) for i,q in enumerate(box))
                inner=tuple(round(q+(half if i<2 else -half)) for i,q in enumerate(box))
                stroke.ellipse(outer,fill=255)
                if inner[0]<inner[2] and inner[1]<inner[3]: stroke.ellipse(inner,fill=0)
        if s.fill is not None: apply_mask(canvas,masks[0],s.fill)
        if s.stroke is not None: apply_mask(canvas,masks[1],s.stroke)
    return canvas


def asset_path(p): return str(p.relative_to(REPO/'assets')).replace('\\','/')


def file_hash(p): return hashlib.sha256(p.read_bytes()).hexdigest()


def fira(size,bold=False): return ImageFont.truetype(str(REPO/'assets/fonts'/('FiraSans-Bold.ttf' if bold else 'FiraSans-Regular.ttf')),size)


def centered(draw,where,text,font,fill):
    x,y=where; w=draw.textlength(text,font=font); draw.text((int(x-w/2),y),text,font=font,fill=fill)


def title(draw,text,sub,color):
    draw.text((22,12),text,font=fira(25,True),fill=color)
    draw.text((23,45),sub,font=fira(13),fill=color)


def contacts(keys,size,background,file):
    bg=background; fg=INK if bg==CREAM else CREAM
    cell_w=max(145,size+28); cell_h=max(74,size+44); cols=8 if size<=64 else 5
    rows=math.ceil(len(keys)/cols)
    canvas=Image.new('RGBA',(cols*cell_w+36,rows*cell_h+91),bg)
    draw=ImageDraw.Draw(canvas)
    title(draw,f'A LITTLE WARMER / {size}px',f'E346 · Native pixel-size render, {len(keys)} icons · {"Cream" if bg==CREAM else "Petrol"}',fg)
    for i,k in enumerate(keys):
        x=18+(i%cols)*cell_w;y=80+(i//cols)*cell_h
        icon=Image.open(ROOT/'raster'/f'{k}-{size}.png').convert('RGBA')
        canvas.alpha_composite(icon,(x+(cell_w-size)//2,y))
        centered(draw,(x+cell_w/2,y+size+4),k,fira(11),fg)
    canvas.convert('RGB').save(file,quality=95,subsampling=0)


def comparisons():
    keys=['atem','feuerzeug','unkrautbrenner','doppel_unkrautbrenner','grosser_flammenwerfer','lava_gun','plasmagewehr','plasmawerfer','g_klasse','cessna','unimog','hovercraft','ufo','nav-homebase','nav-map','resource-money','ice-glacier','weather-blizzard']
    cellw=206; cellh=108; cols=5
    canvas=Image.new('RGBA',(cols*cellw+36,math.ceil(len(keys)/cols)*cellh+94),SURFACE);d=ImageDraw.Draw(canvas)
    title(d,'BEFORE / AFTER','Existing released icon raster → new original vectors, both exactly 64px. No in-game integration claimed.',CREAM)
    for i,k in enumerate(keys):
        x=18+(i%cols)*cellw;y=82+(i//cols)*cellh; oldid='raumschiff' if k=='ufo' else k
        old=None
        for folder in ('equipment','status'):
            p=REPO/'assets/studio/cozy/icons'/folder/'raster'/f'{oldid}-96.png'
            if p.exists(): old=Image.open(p).convert('RGBA');break
        if old is not None: canvas.alpha_composite(old.resize((64,64),Image.Resampling.LANCZOS),(x+8,y))
        else: d.text((x+10,y+28),'not found',font=fira(10),fill=ERROR)
        canvas.alpha_composite(Image.open(ROOT/'raster'/f'{k}-64.png').convert('RGBA'),(x+112,y))
        d.line((x+84,y+32,x+98,y+32),fill=WARM,width=2);d.polygon([(x+98,y+32),(x+94,y+28),(x+94,y+36)],fill=WARM)
        centered(d,(x+cellw/2,y+70),k,fira(12),CREAM)
    canvas.convert('RGB').save(ROOT/'proof'/'before-after.jpg',quality=95,subsampling=0)


def state_proof():
    keys=['feuerzeug','doppel_unkrautbrenner','plasmawerfer','ufo','kleiner_roboter','solarzelle','nav-map','resource-money','weather-blizzard','biome-desert']
    cols=5; w=228; h=110
    canvas=Image.new('RGBA',(cols*w+36,2*h+96),SURFACE); d=ImageDraw.Draw(canvas)
    title(d,'NORMAL / SELECTED / DISABLED','States preserve silhouette. Confirmed selection has an explicit check, inactive value is reduced opacity.',CREAM)
    for i,k in enumerate(keys):
        x=18+(i%cols)*w;y=81+(i//cols)*h
        for j,state in enumerate(('normal','selected','disabled')):
            suf='' if state=='normal' else '-'+state
            bg=SURFACE if i<5 else CREAM
            d.rounded_rectangle((x+j*72,y,x+j*72+66,y+66),radius=8,fill=bg,outline=CARD,width=1)
            canvas.alpha_composite(Image.open(ROOT/'raster'/f'{k}{suf}-64.png').convert('RGBA'),(x+j*72+1,y+1))
        centered(d,(x+w/2,y+71),k,fira(13),CREAM)
    canvas.convert('RGB').save(ROOT/'proof'/'states.jpg',quality=95,subsampling=0)


def main():
    for d in ('svg','raster','proof'): (ROOT/d).mkdir(exist_ok=True)
    manifest={'schema':1,'core_source_pin':'57fcbb20','view_box':[0,0,64,64],
              'sizes':SIZES,'aliases':ALIASES,'ids':{},'sha256':{}}
    for key,(cat,label,shapes,reference) in ICONS.items():
        normal=render_shapes(shapes)
        # Preserve the selected check composition and disabled group's alpha.
        selected=render_shapes(SELECTED,normal)
        disabled=normal.copy(); disabled.putalpha(disabled.getchannel('A').point(lambda a:round(a*.52)))
        row={'category':cat,'label_en':label,'reference':reference,'states':{},'license':'Original project artwork; no third-party art.'}
        for state,img in [('normal',normal),('selected',selected),('disabled',disabled)]:
            suffix='' if state=='normal' else '-'+state
            src=ROOT/'svg'/f'{key}{suffix}.svg'; src.write_text(svg_doc(key,shapes,state),encoding='utf-8',newline='\n')
            files={}
            sizes=(24,40,64,96,192) if state=='normal' and cat in ('tool','vehicle','robot','industry','equipment') else (24,40,64,96) if state=='normal' else (64,96)
            for size in sizes:
                out=ROOT/'raster'/f'{key}{suffix}-{size}.png'
                raster=img.resize((size,size),Image.Resampling.LANCZOS)
                assert raster.getchannel('A').getbbox() is not None
                raster.save(out,compress_level=6)
                files[str(size)]=asset_path(out);manifest['sha256'][asset_path(out)]=file_hash(out)
            row['states'][state]={'svg':asset_path(src),'raster':files}
            manifest['sha256'][asset_path(src)]=file_hash(src)
        manifest['ids'][key]=row
    (ROOT/'manifest.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2,sort_keys=True)+'\n',encoding='utf-8',newline='\n')
    runtime_aliases={**{key:key for key in ICONS},**ALIASES}
    (ROOT/'runtime-aliases.txt').write_text(''.join(f'{key}={value}\n' for key,value in sorted(runtime_aliases.items()) if (ROOT/'raster'/f'{value}-64.png').is_file()),encoding='ascii',newline='\n')
    for size in (24,40,64):
        for bg,name in ((SURFACE,'petrol'),(CREAM,'cream')):contacts(list(ICONS),size,bg,ROOT/'proof'/f'{size}-{name}.jpg')
    shop=[k for k,v in ICONS.items() if v[0] in ('tool','vehicle','robot','industry','equipment')]
    contacts(shop,192,SURFACE,ROOT/'proof'/'shop-192.jpg')
    comparisons();state_proof()
    print(f'E346 created {len(ICONS)} original icon IDs, {len(ALIASES)} aliases; {len(list((ROOT/"raster").glob("*.png")))} PNG variants.')


if __name__=='__main__': main()




