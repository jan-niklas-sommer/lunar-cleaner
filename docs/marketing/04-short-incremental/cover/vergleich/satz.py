"""E313 · Ebenensatz und Pfadtext für die Titelbilder."""
from __future__ import annotations

import base64
from dataclasses import dataclass
from functools import lru_cache
import html
import math
import json
from pathlib import Path
import re
from xml.etree import ElementTree as ET

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
import uharfbuzz as hb


BOOK = json.loads(Path(__file__).with_name('layout.json').read_text(encoding='utf-8'))
VERSIONS = ('clean', 'de', 'en', 'de-ohne-marke', 'en-ohne-marke')
INK = 'http://www.inkscape.org/namespaces/inkscape'
XLINK = 'http://www.w3.org/1999/xlink'


@dataclass
class Layer:
    key: str
    label: str
    art: str
    role: str = 'clean'

    def visible(self, version):
        return (self.role == 'clean' or (self.role == 'pur' and version == 'clean')
                or self.role == version[:2] or
                (self.role == 'logo' and version in ('de', 'en')) or
                (self.role == 'satz' and version != 'clean'))


def board(spec, layers, version='de', hidden=False):
    w, h = spec['size']
    def write(i, layer):
        show = layer.visible(version)
        if not hidden and not show:
            return ''
        label = f'{i+1:02} · ' + html.escape(layer.label)
        style = '' if show else ' style="display:none"'
        return (f'<g id="{layer.key}" inkscape:groupmode="layer" inkscape:label="{label}"{style}>\n'
                + layer.art + '\n</g>')
    groups = '\n'.join(write(i, layer) for i, layer in enumerate(layers))
    return f'''<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="{INK}" xmlns:xlink="{XLINK}"
 width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<title>{spec["title"]} · E313 · interner Entwurf</title>
<desc>{spec["type"]}. Eisplanet ist Arbeitstitel. Keine Veröffentlichung.</desc>
{groups}
</svg>'''


@lru_cache(maxsize=8)
def bitmap(file):
    return 'data:image/png;base64,' + base64.b64encode(file.read_bytes()).decode('ascii')


def place(file, x, y, w, h):
    return (f'<image xlink:href="{bitmap(file)}" x="{x}" y="{y}" width="{w}" height="{h}" '
            'preserveAspectRatio="xMidYMid slice"/>')


def rename(body, prefix):
    for name in re.findall(r' id="([^"]+)"', body):
        body = body.replace(f'id="{name}"', f'id="{prefix}-{name}"')
        body = body.replace(f'#{name}"', f'#{prefix}-{name}"')
        body = body.replace(f'#{name})', f'#{prefix}-{name})')
    return body


def mark(source, spec):
    face, x, y, width = spec['logo']
    svg = (source / f'E318/eisplanet-breit-{face}.svg').read_text(encoding='utf-8')
    view = ET.fromstring(svg).attrib['viewBox'].split()
    content = rename(re.split(r'<svg\b[^>]*>', svg)[1].split('</svg>')[0], 'titel')
    return (f'<g transform="translate({x} {y}) scale({width/int(view[2]):.10f})" '
            f'stroke-linejoin="round" stroke-linecap="round" fill-rule="evenodd">{content}</g>')


@lru_cache(maxsize=1)
def load_font(path):
    face = hb.Face(path.read_bytes())
    return TTFont(path), hb.Font(face), face.upem


def caption(source, spec, lang):
    cx, baseline, size, maxwidth, ink, accent = spec['satz']
    raw = spec[lang]
    text = raw.replace('{', '').replace('}', '')
    start, end = raw.index('{'), raw.index('}') - 1
    font, shaper, upem = load_font(source / 'schrift/FiraSans-Bold.ttf')
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(shaper, buf, {'kern': True, 'liga': True})
    width = sum(p.x_advance for p in buf.glyph_positions)
    scale = min(size / upem, maxwidth / width)
    glyphs = font.getGlyphSet()
    paths = []
    curve = spec.get("curve", 0)
    x = 0
    for glyph, pos in zip(buf.glyph_infos, buf.glyph_positions):
        if glyph.codepoint == 0:
            raise ValueError('Fehlendes Schriftzeichen ' + text)
        pen = SVGPathPen(glyphs)
        glyphs[font.getGlyphName(glyph.codepoint)].draw(pen)
        color = accent if start <= glyph.cluster < end else ink
        path = pen.getCommands()
        if path:
            anchor = x + pos.x_advance/2
            t = 2*anchor/width-1
            arc = -curve*t*t/scale
            angle = -math.degrees(math.atan(4*curve*t/(scale*width)))
            paths.append(f'<path fill="{color}" transform="translate({anchor:.2f} {arc:.2f}) '
                         f'rotate({angle:.3f}) translate({pos.x_offset-pos.x_advance/2:.2f} '
                         f'{pos.y_offset})" d="{path}"/>')
        x += pos.x_advance
    return (f'<g transform="translate({cx-width*scale/2:.4f} {baseline}) scale({scale:.9f} '
            f'{-scale:.9f})" aria-label="{html.escape(text)}"><title>{html.escape(text)}</title>\n'
            + '\n'.join(paths) + '\n</g>')
