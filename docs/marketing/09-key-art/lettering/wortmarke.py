"""E318 – gezeichnete, austauschbare Wortmarke für interne Eisplanet-Vorabausgaben.

Die Pfade sind von Hand gezeichnet und benötigen keine installierte Schrift.
Alle Maße sind Gestaltungskoordinaten. Das Skript rastert seine eigenen Vektoren.
"""
from __future__ import annotations

import argparse
import io
import shutil
from pathlib import Path
from xml.etree import ElementTree as ET

import resvg_py
from PIL import Image

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[3]
# Pro Glyphe: Kontur mit Punzen, wenige durchgehende Schnitte für den Lichtsaum.
# Oberkante der Versalie liegt bei 0, Grundlinie bei 150 Einheiten.
LETTER = {
    'E': (
        'M18 5 Q63 -2 110 0 Q122 1 121 13 L119 26 Q118 38 107 38 '
        'L51 38 L48 59 L87 56 Q99 55 99 65 L98 81 Q97 90 87 90 '
        'L46 92 L44 115 Q77 115 108 108 Q120 106 120 118 L120 136 '
        'Q120 145 110 147 Q71 154 18 153 Q4 152 4 140 L10 56 '
        'L9 16 Q9 7 18 5Z',
        'M17 51 18 29 M54 67 Q68 64 87 64 M50 123 Q79 123 107 116',
    ),
    'i': (
        'M7 61 Q7 53 15 51 L36 49 Q46 49 45 60 L42 108 Q42 121 50 126 '
        'Q56 130 52 140 Q45 155 26 152 Q3 151 3 127 L5 92Z '
        'M2 21 Q1 0 25 -2 Q48 -3 49 17 Q51 38 27 41 Q3 44 2 21Z',
        'M15 85 16 63 29 60 M12 18 Q15 6 29 7',
    ),
    's': (
        'M96 52 Q103 58 99 66 L91 79 Q88 84 80 80 Q64 70 49 71 '
        'Q37 72 39 78 Q40 82 62 87 Q101 94 102 118 Q104 148 61 153 '
        'Q27 156 5 142 Q-1 137 2 129 L10 114 Q14 108 23 113 '
        'Q47 125 61 122 Q70 118 60 113 Q57 111 36 107 Q5 101 4 78 '
        'Q4 47 45 41 Q73 37 96 52Z',
        'M14 76 Q19 50 53 49 Q73 48 90 59 M14 130 18 122 25 125',
    ),
    'p': (
        'M7 55 Q8 45 17 45 L34 44 Q44 43 44 54 '
        'Q55 40 77 41 Q113 43 112 90 Q111 144 71 151 Q51 154 39 144 '
        'L41 176 Q41 186 31 189 L12 193 Q2 194 2 182 L6 92Z '
        'M39 99 C38 113 42 122 55 122 Q74 122 76 94 Q77 71 60 71 Q41 72 39 99Z',
        'M14 98 15 55 28 54 M51 58 Q69 42 88 55 M12 168 13 130',
    ),
    'l': (
        'M9 10 Q10 2 20 1 L40 -2 Q50 -3 49 8 L42 103 Q41 118 53 120 '
        'Q61 121 59 129 L56 142 Q54 151 39 152 Q1 154 3 115 L8 44Z',
        'M15 77 19 14 35 10',
    ),
    'a': (
        'M67 52 Q69 43 77 44 L96 45 Q106 45 105 56 L102 106 '
        'Q101 119 110 126 Q116 130 112 138 Q105 152 90 152 Q75 151 68 139 '
        'Q55 157 33 153 Q0 147 1 103 Q2 54 39 43 Q56 38 67 52Z '
        'M35 102 Q35 124 50 123 Q66 123 68 96 Q71 72 55 71 Q36 72 35 102Z',
        'M11 96 Q14 63 40 53 M77 63 80 54 94 54',
    ),
    'n': (
        'M6 57 Q6 48 15 47 L32 44 Q42 42 42 56 '
        'Q57 40 76 41 Q109 41 106 82 L103 137 Q103 148 94 149 L75 151 '
        'Q64 152 65 140 L68 91 Q68 77 59 77 Q44 77 42 102 '
        'L40 137 Q40 148 31 149 L12 151 Q0 152 2 138 L6 84Z',
        'M13 111 16 58 28 55 M54 59 Q70 43 89 56',
    ),
    'e': (
        'M98 127 Q105 136 95 142 Q78 155 48 153 Q2 150 1 104 '
        'Q0 49 51 42 Q100 36 103 80 Q104 101 85 105 L39 112 '
        'Q48 133 80 116 Q88 112 93 120Z '
        'M35 91 L71 83 Q70 64 54 66 Q37 68 35 91Z',
        'M11 96 Q13 62 43 53 Q68 46 83 56 M50 137 Q68 140 86 128',
    ),
    't': (
        'M23 27 Q23 19 33 16 L53 12 Q64 10 63 21 L61 47 L81 45 '
        'Q90 44 90 53 L89 69 Q89 77 81 78 L59 79 L57 108 '
        'Q56 125 76 116 Q85 112 88 121 L91 135 Q92 143 84 147 '
        'Q67 155 47 152 Q16 149 18 112 L20 82 10 82 Q1 83 1 74 '
        'L2 60 Q2 52 10 51 L22 50Z',
        'M30 54 32 28 43 25 M11 65 12 60 29 58 M67 57 81 55',
    ),
}
PREFIX = [('E', 0, 0, -3), ('i', 128, -1, 1.5), ('s', 187, 0, -2.5)]
SUFFIX = [('p', 0, 0, -2), ('l', 118, -4, 1), ('a', 181, 1, -2),
          ('n', 300, 0, 1), ('e', 413, -2, -2.5), ('t', 525, -6, 2)]
FACES = {
    "dunkel": ("#173D42", "#216064", "#fff4d8", "#faaf63", "#173D42", "#68aba3"),
    "hell": ("#fff1cf", "#fffdf1", "#173D42", "#e98747", "#153641", "#ffffff"),
}


def place(glyph, x, y, angle, small=False):
    if small:
        angle *= .5
    compact_l = 'translate(0 19) scale(1 .875) ' if glyph == 'l' and x < 200 else ''
    return (f'translate({x} {y}) {compact_l}rotate({angle:g} 48 96) '
            'translate(8 0) skewX(-3.2)')


def outline(glyph, x, y, angle, small=False, silhouette=False):
    tr = place(glyph, x, y, angle, small)
    path = LETTER[glyph][0]
    if silhouette and glyph == "n":
        path = path.replace("L68 91 Q68 77 59 77 Q44 77 42 102",
                            "L68 110 Q66 105 56 105 Q44 105 42 118")
    if silhouette and glyph in "pae":
        path = path.split("Z ")[0]+"Z"
    role = "grund" if silhouette else "zeichen"
    return f'      <path id="{role}-{glyph}" d="{path}" transform="{tr}"/>'


def lines(form):
    if form == "breit":
        return [("eins", 20, 70, 1, PREFIX + [
            (g, x + 297, y, a) for g, x, y, a in SUFFIX])]
    if form == "klein":
        return [("oben", 179, 36, 1.18, PREFIX), ("unten", 22, 216, 1, SUFFIX)]
    return [("oben", 154, 40, 1.35, PREFIX), ("unten", 22, 245, 1, SUFFIX)]


def snow(compact, variant):
    cap = ('M4 13 C-4 3 8-9 24-9 Q43-24 67-14 Q84-21 100-10 '
           'C129-15 135 7 125 17 Q119 24 114 17 Q108 10 93 14 L68 12 '
           'Q61 12 60 22 Q60 31 54 32 Q47 31 48 21 Q48 15 41 15 '
           'L28 17 Q23 19 20 23 Q12 34 8 25Z')
    if compact:
        cap = 'M5 8Q3-7 26-9 44-23 67-14 85-22 98-10 126-15 124 8L81 8 61 11 43 8 18 11Z'
    edge = '#173D42' if variant == 'hell' else '#295660'
    top = ('M6 4Q10-6 28-7Q43-21 68-11Q84-19 99-7Q119-10 122 3L101 2 80 4 52 3 39 5 18 2Z' if compact else
           'M5 6Q7-6 28-7 43-21 68-11 84-19 99-7 118-10 124 2Q110 1 105 7L91 5 72 8 47 4 35 8Z')
    return f"""      <g id="schnee" transform="{place('E', 0, 0, -3, compact)}">
        <path d="{cap}" fill="#b5e3dd" stroke="{edge}" stroke-width="5"/>
        <path d="{top}" fill="#fffff5"/>
      </g>"""


def leaf(compact, base):
    detail = '' if compact else '''
        <path d="M38-15q-6-8-16-11m30 7q13-15 29-19" stroke="#fff4b1" stroke-width="3.3" fill="none"/>'''
    return f"""      <g id="austrieb" transform="translate({base} -6)">
        <path d="M48 15Q48-18 25-23M46 7Q56-20 78-36" fill="none" stroke="#173D42" stroke-width="8"/>
        <path d="M44-7Q13-6 6-37 40-40 44-7Z" stroke="#173D42" stroke-width="5.5" fill="#70ab54"/>
        <path d="M48-10Q48-46 97-50 86-9 48-10Z" stroke="#173D42" stroke-width="5.5" fill="#a5cb50"/>{detail}
      </g>"""

def wordmark(form, variant):
    compact = form == "klein"
    width, height = {"breit": (965, 292), "klein": (670, 435),
                     "stapel": (670, 470)}[form]
    dark, light, paper, warm, edge, glint = FACES[variant]
    sw = 19 if compact else 17
    parts = [f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
     width="{width}" height="{height}" viewBox="0 0 {width} {height}"
     stroke-linejoin="round" stroke-linecap="round" fill-rule="evenodd">
  <title>Eisplanet · interner Arbeitstitel · {form} · {variant}</title>
  <desc>Handgezeichnete Wortmarke mit Schneehaube auf dem E und grünem Austrieb am t. Nur für die interne Gestaltungsprüfung.</desc>
  <defs>
    <linearGradient id="tinte" x1="0.5" y1="0" x2="0.5" y2="1">
      <stop stop-color="{light}" offset="0"/><stop stop-color="{dark}" offset=".65"/>
    </linearGradient>"""]
    for row, _, _, _, placements in lines(form):
        for role in ('form', 'grund'):
            parts.append(f'    <g id="{role}-{row}">')
            for glyph, x, y, angle in placements:
                parts.append(outline(glyph, x, y, angle, compact, role == 'grund'))
            parts.append('    </g>')
    parts.append('  </defs>')
    for row, tx, ty, scale, placements in lines(form):
        transform = f"translate({tx} {ty}) scale({scale:g})"
        ref = f"#grund-{row}"
        parts.append(f'  <g id="wort-{row}" transform="{transform}">')
        if not compact:
            parts.append(f'    <use xlink:href="{ref}" transform="translate(0 11)" fill="{edge}" stroke="{edge}" stroke-width="{sw+5}"/>')
            parts.append(f'    <use xlink:href="{ref}" transform="translate(0 6)" fill="{edge}" stroke="{edge}" stroke-width="{sw+5}"/>')
            parts.append(f'    <use xlink:href="{ref}" transform="translate(0 11)" fill="{warm}" stroke="{warm}" stroke-width="{sw}"/>')
        else:
            parts.append(f'    <use xlink:href="{ref}" transform="translate(2 5)" fill="{warm}" stroke="{warm}" stroke-width="{sw+3}"/>')
        if not compact:
            parts.append(f'    <use xlink:href="{ref}" fill="{paper}" stroke="{edge}" stroke-width="{sw+5}"/>')
        parts.append(f'    <use xlink:href="{ref}" fill="{paper}" stroke="{paper}" stroke-width="{sw}"/>')
        for g, x, y, angle in placements:
            tr = place(g, x, y, angle, compact)
            if g == 'E':
                # Auch die schmalen Zwischenräume der Querbalken erhalten Papier.
                parts.append(f'    <path d="M39 34H91L94 64H38ZM29 84H92L90 119H26Z" transform="{tr}" fill="{paper}"/>')
            if g == 'n':
                parts.append(f'    <path d="M35 58H73V128Q55 119 35 128Z" transform="{tr}" fill="{paper}"/>')
        parts.append(f'    <use xlink:href="#form-{row}" fill="url(#tinte)"/>')
        if not compact:
            parts.append(f'    <g id="licht-{row}" fill="none" stroke="{glint}" stroke-width="4" opacity=".58">')
            for g, x, y, angle in placements:
                parts.append(f'      <path d="{LETTER[g][1]}" transform="{place(g, x, y, angle)}"/>')
            parts.append('    </g>')
        for g, x, _, _ in placements:
            if g == 'E':
                parts.append(snow(compact, variant))
            if g == 't':
                parts.append(leaf(compact, x))
        parts.append('  </g>')
    parts.append('</svg>')
    return '\n'.join(parts) + '\n'


def raster(source, width):
    data = resvg_py.svg_to_bytes(svg_string=source, width=width, skip_system_fonts=True)
    return Image.open(io.BytesIO(data)).convert('RGBA')


def write_marks(export):
    for form in ('breit', 'stapel', 'klein'):
        for variant in FACES:
            source = wordmark(form, variant)
            root = ET.fromstring(source)
            ids = [node.get('id') for node in root.iter() if node.get('id')]
            assert len(ids) == len(set(ids)) and len([i for i in ids if i.startswith('zeichen-')]) == 9
            assert not any(node.tag.rsplit('}', 1)[-1] in ('text', 'image', 'script') for node in root.iter())
            for node in root.iter():
                link = node.get('{http://www.w3.org/1999/xlink}href')
                assert link is None or link.startswith('#') and link[1:] in ids
            stem = f'eisplanet-{form}-{variant}'
            file = HERE / (stem + '.svg')
            file.write_text(source, encoding='utf-8', newline='\n')
            shutil.copyfile(file, export / file.name)
            art = raster(source, 4096)
            left, top, right, bottom = art.getbbox()
            assert min(left, top, art.width-right, art.height-bottom) >= 16
            art.save(export / (stem + '.png'), dpi=(300, 300))
            print(stem, art.size, art.getbbox())


def composite(base, logo, prefix, x, y, width):
    """Prüfmontage der Vektorebenen. Prefix trennt die IDs beider Illustrationen."""
    import re
    def inner(svg):
        return svg.split('>',2)[2].rsplit('</svg>',1)[0]
    layer = inner(logo)
    for symbol in re.findall(r' id="([^"]+)"', layer):
        layer = layer.replace(f'id="{symbol}"', f'id="{prefix}-{symbol}"')
        layer = layer.replace(f'#{symbol}"', f'#{prefix}-{symbol}"')
        layer = layer.replace(f'#{symbol})', f'#{prefix}-{symbol})')
    w, _ = [int(n) for n in re.search(r'viewBox="0 0 (\d+) (\d+)"',logo).groups()]
    aspect = 174 / 462
    return f"""<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
        viewBox="0 0 1600 {1600*aspect}" width="462" height="174">
      <g transform="translate(0 -128)">{inner(base)}</g>
      <g transform="translate({x} {y}) scale({width/w})"
         stroke-linejoin="round" stroke-linecap="round" fill-rule="evenodd">
        {layer}
      </g>
    </svg>"""


def proofs(export):
    reference = PROJECT / 'docs/marketing/01-creative/studies/a-heimweg.svg'
    if not reference.is_file():
        reference = HERE / 'referenz-a-heimweg.svg'
    if reference.resolve() != (export / 'referenz-a-heimweg.svg').resolve():
        shutil.copyfile(reference, export / 'referenz-a-heimweg.svg')
    base = reference.read_text(encoding='utf-8')
    for form, x, y, width in [('klein', 22, 12, 615), ('stapel', 30, 7, 603), ('breit', 21, 64, 759)]:
        for variant in FACES:
            joined = composite(base, wordmark(form, variant), "zeichen", x, y, width)
            for w, h in [(120,45), (184,69), (462,174)]:
                # Zielauflösung im Seitenverhältnis der jeweiligen Kleinansicht.
                # Direkt aus den Vektordaten rendern, ohne eine zweite JPG-Generation.
                shot = raster(joined.replace('width="462" height="174"',
                                           f'width="{w}" height="{h}"'), w)
                assert shot.size == (w, h)
                name = f'probe-{form}-{variant}-{w}.png'
                shot.save(export / name)
                if form == 'klein' and variant == 'dunkel':
                    shot.save(HERE / f'probe-{w}.png')

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--export', required=True, type=Path)
    args = parser.parse_args()
    args.export.mkdir(parents=True, exist_ok=True)
    if args.export.resolve() == HERE:
        parser.error('Für die Medienausgabe einen eigenen Ablageordner wählen.')
    shutil.copyfile(__file__, args.export / Path(__file__).name)
    write_marks(args.export)
    proofs(args.export)
