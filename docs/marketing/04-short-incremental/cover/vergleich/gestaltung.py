"""E313 · Zwei echte Spielbilder im selben Maßstab mit eigener Satzebene."""
import re
from xml.etree import ElementTree as ET

from satz import BOOK, Layer, caption, mark, place, rename


def text(source, spec, lang, forced=None):
    pieces = []
    for line, (x, y, size, w, fill, curve) in zip(spec[lang], spec['lines'][lang]):
        color = forced or fill
        options = {'satz': [x, y, size, w, color, forced or '#FFB978'],
                   'curve': curve, lang: line if '{' in line else line + '{}'}
        pieces.append(caption(source, options, lang))
    return ''.join(pieces)


def paper():
    return """<defs>
      <linearGradient id="tinte" x1="0" x2="0.62" y1="0" y2="1">
        <stop stop-color="#0C2634"/><stop offset="1" stop-color="#1D5250"/>
      </linearGradient>
    </defs>"""


def title(source, spec, lang):
    arc = f'rotate({spec["angle"]} 500 545)'
    contour = (
        f'<g transform="{arc}" stroke-linejoin="round">'
        + '<g transform="translate(1 11)" stroke="#823A2A" stroke-width="137">'
        + text(source, spec, lang, '#823A2A') + '</g>'
        + '<g stroke="#11343A" stroke-width="140">'
        + text(source, spec, lang, '#11343A') + '</g></g>')
    line = f'<g transform="{arc}">{text(source,spec,lang)}</g>'
    return [Layer('kante-' + lang, 'Kontur · ' + lang.upper(), contour, lang),
            Layer('titel-' + lang, 'Titel · ' + lang.upper(), line, lang)]


def stamp(source, key, x, y, size, angle):
    svg = (source / f'zeichen/{key}.svg').read_text(encoding='utf-8')
    begin_x, begin_y, width, _ = map(float, ET.fromstring(svg).attrib['viewBox'].split())
    content = rename(re.split(r'<svg\b[^>]*>', svg)[1].split('</svg>')[0], 'symbol-' + key)
    return f"""<g transform="translate({x} {y}) rotate({angle})">
      <path d="M-104 1C-104 -67 -61 -108 4 -108Q108 -108 107 1Q112 103 -1 107C-63 108 -107 73 -104 1Z"
          stroke="#132D33" stroke-width="18" fill="#FFF2CC"/>
      <path d="M-104 1C-104 -67 -61 -108 4 -108Q108 -108 107 1Q112 103 -1 107C-63 108 -107 73 -104 1Z"
          stroke="#E59552" stroke-width="7" fill="none"/>
      <g transform="translate({-size/2} {-size/2}) scale({size/width}) translate({-begin_x} {-begin_y})">{content}</g>
    </g>"""


def scene(source, key):
    spec = BOOK[key]
    seam = spec['naht']
    defs = paper() + f'''<defs>
      <clipPath id="rechts"><path d="{seam}H1084V-5Z"/></clipPath>
    </defs>'''
    x1, x2, y = spec['versatz']
    breath = place(source/'bilder/spur0p.png', x1, y, 1080, 1920)
    burner = place(source/'bilder/spur6p.png', x2, y, 1080, 1920)
    border = f"""<g stroke-linecap="round" fill="none">
      <path d="{seam}" stroke="#224548" stroke-width="16"/>
      <path d="{seam}" stroke="#F0B573" stroke-width="6"/>
    </g>"""
    arrow = f"""<g fill="none" stroke-linecap="round" stroke-linejoin="round">
      <g transform="translate(0 {spec['pfeil']})">
        <path d="M179 11C144 138 305 201 437 74 M370 70Q420 80 441 69Q418 107 425 138"
              stroke="#FFF1CF" stroke-width="37"/>
        <path d="M181 11C144 138 305 201 437 74 M370 70Q420 80 441 69Q418 107 425 138"
              stroke="#184147" stroke-width="19"/>
      </g>
    </g>"""
    masthead = """<path d="M-5 0H1085V122C770 196 505 125 294 206Q130 248 -5 217Z" fill="url(#tinte)"/>
          <path d="M-5 229C221 272 275 165 581 170S940 165 1088 135" fill="none" stroke="#BC6434" stroke-width="8"/>
          <path d="M-5 201C221 247 278 144 581 149S940 146 1088 116" fill="none" stroke="#C1D8AB" stroke-width="4" stroke-dasharray="17 15"/>"""

    start = '<g clip-path="url(#startlinie)">' + border + '</g>'
    border = '<g clip-path="url(#strich)">' + border + '</g>'
    defs += """<defs>
      <clipPath id="strich"><rect width="1080" height="1320" y="607"/></clipPath>
      <clipPath id="startlinie"><rect width="1080" height="608" y="0"/></clipPath>
    </defs>"""
    flare = f"""<g transform="translate(201 {spec['pfeil'] - 91})" stroke="#1B494A" stroke-linecap="round" fill="none" stroke-width="16">
      <path d="M-63 -48L-89 -71M-36 -85L-54 -134M13 -90Q14 -123 23 -137"/>
    </g>"""
    height = spec['unten']
    edge_bottom = f"""<g transform="translate(0 {height})">
      <path d="M-8 -21C285 -92 653 73 1088 -18V650H-8Z" fill="url(#tinte)" stroke="#EDAB6D" stroke-width="12"/>
      <path d="M-8 9C285 -62 653 103 1088 12" fill="none" stroke="#E4D9B7" stroke-width="5" stroke-dasharray="21 17"/>
    </g>"""
    currents = []
    for i in range(13):
        y1 = 1470 + i*42
        y2 = 1630 + i*39
        y3 = 1495 + i*33
        y4 = 1670 + i*32
        path = (f"M-20 {y1} C126 {y1-54} 143 {y2+34} 377 {y2} "
                f"S627 {y3-53} 746 {y3+35} S899 {y4} 1115 {y4-70}")
        currents.append(f'<path d="{path}" stroke-width="{2.5 if i%4 else 6}" '
                        f'stroke="#8DC2AC" opacity="{.13 if i%4 else .18}" fill="none"/>')
    layers = [
        Layer('untergrund', 'Stationstinte', defs + '<rect width="1080" height="1920" fill="#13353A"/>'),
        Layer('atem', 'Links · Atem', breath),
        Layer('brenner', 'Rechts · Doppelter Unkrautbrenner', '<g clip-path="url(#rechts)">' + burner + '</g>'),
        Layer('naht', 'Trennlinie', border),
        Layer('anfang', 'Linienanfang ohne Schrift', start, 'pur'),
        Layer('rand', 'Fuß', edge_bottom),
        Layer('isolinien', 'Höhenlinien auf der Einfassung', ''.join(currents)),
        Layer('links', 'Feldzeichen · Atem',stamp(source, 'atem', 239, 1362, 176, -7), 'satz'),
        Layer('rechts-zeichen', 'Feldzeichen · Brenner',stamp(source, 'doppel_unkrautbrenner', 690, 1362, 179, 3), 'satz'),
        Layer('tafel', 'Kopf', masthead),
        Layer('weg', 'Vergleichspfeil', flare + arrow, 'satz'),
        Layer('arbeitstitel', 'Arbeitstitel · Eisplanet', mark(source, spec), 'logo')]
    return spec, layers + title(source, spec, 'de') + title(source, spec, 'en')
