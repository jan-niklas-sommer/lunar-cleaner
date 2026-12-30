"""E318 · Weltbogen B. Editierbare Illustration, nur zur internen Prüfung.

Aus diesem Ordner mit Python 3.11+, resvg-py und Pillow bauen
    python -B wortmarke.py --export PFAD
    python -B weltbogen.py --export PFAD

Die Arbeitsdatei weltbogen.svg ist vollständig eigenständig. Ihre benannten
Ebenen trennen Himmel, Wald, beide Hütten, Boden, Frost, Roboter, Kater,
die beiden Spieler und Papier. Die Miniaturen liegen als Pfade in defs.
Die 16:9-Ausgabe ist keine Steam-Capsule und kein Gameplay. Ihr offener
Himmel links trägt genau eine zusätzliche Ebene mit dem internen Titel.
Die in die Montage kopierten IDs sind mit 'titel-' gekennzeichnet.
Für die Reinzeichnung im hellen Himmel stapel-dunkel auf x=42, y=205
mit Breite 600 (1600 × 900) einsetzen. Stapel-hell dient der Gegenprobe.
Unter 300 px sichtbarer Markenbreite die reduzierte Zeichnung 'klein'
bei gleicher Breite auf y=221 setzen. 'breit' für einzeilige Endkarten.
Die Grundgrafik bleibt stets titelfrei. 'Eisplanet' ist ein Arbeitstitel.
Für einen Titelwechsel die Ebene Arbeitstitel austauschen und neu prüfen.

Eigene Vektoren nach der internen Studie B und den Motivvorlagen im Projekt
    art/claude-cozy/figur/review/posen_vorn.jpg
    art/claude-cozy/villages/review/dorf_bewohnt_platz.jpg
    art/claude-cozy/nature/review/vergleich_baeume.jpg
    docs/abnahme/homebase-leben/katze.jpg
    docs/abnahme/robot-visual-upgrade/groessenvergleich.jpg
    docs/abnahme/robot-visual-upgrade/schneefahrt.jpg
Keine externen Schriften, Texturen oder eingebetteten Bilder.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sys
from importlib.metadata import version
from pathlib import Path
from xml.etree import ElementTree as ET

from PIL import Image

from wortmarke import raster

HERE = Path(__file__).resolve().parent
SVG = '{http://www.w3.org/2000/svg}'
INK = '{http://www.inkscape.org/namespaces/inkscape}'
XLINK = '{http://www.w3.org/1999/xlink}'
MASTER = (6400, 3600)


def validate(source: str) -> list[str]:
    """Alle Symbole, Ebenen, Farbverläufe und Masken müssen lokal auflösbar sein."""
    root = ET.fromstring(source)
    if root.tag != SVG + 'svg':
        raise ValueError('Kein SVG-Dokument')
    ids, refs, layers = set(), set(), []
    for node in root.iter():
        if node.tag.rsplit('}', 1)[-1] in ('image', 'text', 'script', 'foreignObject'):
            raise ValueError(f'Nicht zugelassenes Element {node.tag}')
        name = node.get('id')
        if name:
            if name in ids:
                raise ValueError(f'Doppelte ID {name}')
            ids.add(name)
        if node.get(INK + 'groupmode') == 'layer':
            if not name or not node.get(INK + 'label'):
                raise ValueError('Ebene ohne Bearbeitungsnamen')
            layers.append(name)
        for key, value in node.attrib.items():
            if key in (XLINK + 'href', 'href'):
                if not value.startswith('#'):
                    raise ValueError(f'Externer Verweis {value}')
                refs.add(value[1:])
            for url in re.findall(r'url\(([^)]+)\)', value):
                if not url.startswith('#'):
                    raise ValueError(f'Externe Füllung {url}')
                refs.add(url[1:])
    if refs - ids:
        raise ValueError(f'Fehlende Elemente {sorted(refs - ids)}')
    return layers


def compose(base: str, form: str, variant: str) -> str:
    """Nur eine zusätzliche, ausblendbare Titelebene über das Original legen."""
    logo = (HERE / f'eisplanet-{form}-{variant}.svg').read_text(encoding='utf-8')
    validate(logo)
    root = ET.fromstring(logo)
    width = float(root.attrib['viewBox'].split()[2])
    inner = logo.split('<svg', 1)[1].split('>', 1)[1].rsplit('</svg>', 1)[0]
    for node in root.iter():
        name = node.get('id')
        if name:
            inner = inner.replace(f'id="{name}"', f'id="titel-{name}"')
            inner = inner.replace(f'#{name}"', f'#titel-{name}"')
            inner = inner.replace(f'#{name})', f'#titel-{name})')
    y = 221 if form == 'klein' else 205
    title = f'''  <g id="arbeitstitel" inkscape:groupmode="layer"
     inkscape:label="04 · Arbeitstitel · {form} · {variant} · nur intern"
     transform="translate(42 {y}) scale({600 / width})"
     stroke-linejoin="round" stroke-linecap="round" fill-rule="evenodd">
{inner.strip()}
  </g>
'''
    source = base.replace('ohne Titel und ohne Spielbild',
                          'mit internem Arbeitstitel, ohne Spielbild')
    return source.rsplit('</svg>', 1)[0] + title + '</svg>\n'


def save(source: str, path: Path, size: tuple[int, int]) -> None:
    """Direkter Vektorrender in der Zielgröße. Die PNGs enthalten keine Textfonts."""
    art = raster(source, size[0])
    if art.size != size or art.getextrema()[3] != (255, 255):
        raise ValueError(f'Vollformat oder Deckung prüfen: {path.name} {art.size}')
    art.save(path, dpi=(300, 300))
    with Image.open(path) as check:
        check.verify()


def build(export: Path) -> None:
    export.mkdir(parents=True, exist_ok=True)
    for path in [Path(__file__), HERE / 'wortmarke.py', HERE / 'weltbogen.svg',
                 *sorted(HERE.glob('eisplanet-*.svg'))]:
        shutil.copyfile(path, export / path.name)
    base = (HERE / 'weltbogen.svg').read_text(encoding='utf-8')
    layers = validate(base)
    if len(layers) != 14 or 'arbeitstitel' in layers:
        raise ValueError('Die titelneutrale Szene benötigt 14 benannte Ebenen.')
    save(base, export / 'weltbogen.png', MASTER)
    save(base, HERE / 'weltbogen-820.png', (820, 462))
    shutil.copyfile(HERE / 'weltbogen-820.png', export / 'weltbogen-820.png')
    for variant in ('dunkel', 'hell'):
        master = compose(base, 'stapel', variant)
        if validate(master) != layers + ['arbeitstitel']:
            raise ValueError('Titel und Motiv müssen einzeln editierbar sein.')
        stem = f'weltbogen-{variant}'
        (export / (stem + '.svg')).write_text(master, encoding='utf-8', newline='\n')
        save(master, export / (stem + '.png'), MASTER)
        save(master, export / f'probe-{stem}-820.png', (820, 462))
        compact = compose(base, 'klein', variant)
        validate(compact)
        for size in [(462, 260), (184, 104), (120, 68)]:
            save(compact, export / f'probe-{stem}-{size[0]}.png', size)
    stats = {
        'einsatz': 'Interne Illustration B. Eisplanet ist ein Arbeitstitel.',
        'technik': {'python': sys.version.split()[0], 'resvg-py': version('resvg-py'),
                    'Pillow': version('Pillow')},
        'ebenen_grundbild': layers,
        'montage': 'arbeitstitel als separate Ebene 04 in weltbogen-dunkel.svg und weltbogen-hell.svg',
        'pruefung': 'Lokale Referenzen, eindeutige IDs, benannte Ebenen, PNG-Format und Vollfläche',
        'dateien': {},
    }
    for path in sorted(export.iterdir()):
        if path.suffix not in ('.png', '.svg', '.py'):
            continue
        if not path.stem.startswith(('weltbogen', 'eisplanet-', 'probe-', 'wortmarke',
                                     'referenz-a-heimweg')):
            continue
        info = {'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
        if path.suffix == '.png':
            with Image.open(path) as check:
                info['pixel'] = list(check.size)
                if path.name.startswith('eisplanet-'):
                    if check.mode != 'RGBA' or check.getextrema()[3] != (0, 255):
                        raise ValueError(f'Fehlende Transparenz {path.name}')
                    info['alpha'] = '0–255'
            with Image.open(path) as check:
                check.verify()
        if path.suffix == '.svg':
            validate(path.read_text(encoding='utf-8'))
        stats['dateien'][path.name] = info
    (export / 'lettering-qa.json').write_text(
        json.dumps(stats, ensure_ascii=False, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(f'{len(layers)} Ebenen im Bild, 1 separate Wortmarke, '
          f'{len(stats["dateien"])} Dateien im Prüfnachweis.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--export', required=True, type=Path)
    target = parser.parse_args().export.resolve()
    if target == HERE:
        parser.error('Die Medienausgabe braucht einen separaten Zielordner.')
    build(target)
