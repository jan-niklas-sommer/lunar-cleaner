"""E316 · Zwei eigenständige Titelbilder mit je fünf internen Ausgaben."""
from __future__ import annotations

import argparse
from dataclasses import replace
import io
import json
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree as ET
from zipfile import ZipFile, ZipInfo

from PIL import Image
from resvg_py import svg_to_bytes

from gestaltung import scene
from quellen import check, digest
from satz import BOOK, VERSIONS, board


HERE = Path(__file__).parent.resolve()
FFMPEG = 'ffmpeg'


def convert(png, target=None, *filters, jpeg=False):
    """FFmpeg stellt ausschließlich Größe, Ansichten, Prüfraster und Zielformat her."""
    cmd = [FFMPEG, '-loglevel', 'error', '-nostdin', '-y', '-i', 'pipe:0', '-vf',
           ','.join([*filters, 'format=yuvj444p' if jpeg else 'format=rgb24']), '-frames:v', '1',
           '-threads', '1']
    if jpeg:
        cmd += ['-c:v', 'mjpeg', '-q:v', '3']
    else:
        cmd += ['-c:v', 'png', '-pred', 'mixed', '-compression_level', '5']
    return subprocess.run(cmd + ['-f', 'image2pipe', str(target) if target else 'pipe:1'],
                          input=png, check=True, stdout=subprocess.PIPE).stdout


def scale(width=-1, height=-1):
    return f'scale={width}:{height}:flags=lanczos+accurate_rnd'


def verify_source(root):
    source = root / 'quellen'
    data = json.loads((source / 'quellen.json').read_text(encoding='utf-8'))
    for name, info in data['bildquellen'].items():
        check(digest(source / name) == info['sha256'], f'Quelle geändert · {name}')
    return data


def prepare(root, key):
    """SVG-Ressourcen stehen auf Wurzelebene auch bei ausgeblendetem Hintergrund bereit."""
    spec, layers = scene(root / 'quellen', key)
    defs = re.compile(r'<defs>.*?</defs>', re.S)
    merged = ''.join(d for layer in layers for d in defs.findall(layer.art))
    groups = [replace(layer, art=defs.sub('', layer.art)) for layer in layers]

    def render(active, version='de', hidden=False):
        svg = board(spec, active, version, hidden)
        return svg.replace('</desc>', '</desc>\n' + merged, 1)
    return spec, groups, render


def raster(svg):
    return svg_to_bytes(svg_string=svg, skip_system_fonts=True)


def ora(root, key, spec, layers, render):
    """Jede Bildschicht liegt in Originalauflösung als eigenes transparentes PNG vor."""
    w, h = spec['size']
    document = ET.Element('image', w=str(w), h=str(h), version='0.0.3', name=spec['title'])
    group = ET.SubElement(document, 'stack')
    master = (root / f'intern/{key}-de.png').read_bytes()

    def write(file, name, data):
        file.writestr(ZipInfo(name, (2026, 12, 30, 0, 0, 0)), data)

    with ZipFile(root / f'master/{key}.ora', 'w') as archive:
        write(archive, 'mimetype', b'image/openraster')
        for layer in reversed(layers):
            name = 'data/' + layer.key + '.png'
            show = 'visible' if layer.visible('de') else 'hidden'
            ET.SubElement(group, 'layer', name=layer.label, src=name, visibility=show, opacity='1.0',
                          x='0', y='0', **{'composite-op': 'svg:src-over'})
            pixels = raster(render([layer], 'en' if layer.role == 'en' else 'de'))
            with Image.open(io.BytesIO(pixels)) as image:
                check(image.size == (w, h) and image.getbbox(), 'Leere Ebene ' + name)
            write(archive, name, pixels)
        write(archive, 'stack.xml', ET.tostring(document, encoding='utf-8', xml_declaration=True))
        write(archive, 'mergedimage.png', master)
        write(archive, 'Thumbnails/thumbnail.png',
              convert(master, None, scale(256) if w >= h else scale(-1, 256)))


def build(root, key):
    spec, layers, render = prepare(root, key)
    for folder in ('master', 'intern', 'sichtung'):
        (root / folder).mkdir(exist_ok=True)
    master = render(layers, hidden=True)
    tree = ET.fromstring(master)
    ids = [g.get('id') for g in tree.iter() if g.get('id')]
    check(len(ids) == len(set(ids)), 'Doppelte SVG-Kennung ' + key)
    (root / f'master/{key}.svg').write_text(master, encoding='utf-8', newline='\n')
    for version in VERSIONS:
        name = f'{key}-{version}.png'
        path = root / 'intern' / name
        png = raster(render(layers, version))
        with Image.open(io.BytesIO(png)) as image:
            check(image.getchannel('A').getextrema() == (255, 255), 'Lücke im Motiv ' + name)
        if version == 'clean':
            # Der textfreie Export bleibt einschließlich Dateikodierung erhalten.
            path.write_bytes((root / f'quellen/bilder/{key}.png').read_bytes())
        else:
            convert(png, path)
        final = path.read_bytes()
        convert(final, root / 'sichtung' / name, scale(360))
        convert(final, root / f'sichtung/{key}-{version}-180.png', scale(180))
        print(f'{name} · {len(final):,} Bytes', flush=True)
    ora(root, key, spec, layers, render)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('paket', type=Path)
    parser.add_argument('--ffmpeg', default=FFMPEG)
    args = parser.parse_args()
    FFMPEG = args.ffmpeg
    root = args.paket.resolve()
    verify_source(root)
    for key in BOOK:
        build(root, key)
