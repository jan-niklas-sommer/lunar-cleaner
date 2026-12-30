"""E316 · Prüft reale Ausgaben und speichert Zuschnitt-, Ebenen- und Kontrastnachweise."""
from __future__ import annotations

import argparse
from io import BytesIO
import json
from pathlib import Path
import shutil
from xml.etree import ElementTree as ET
from zipfile import ZipFile

import numpy as np
from PIL import Image

import cover
from cover import HERE, convert, prepare, raster, scale, verify_source
from quellen import check, digest
from satz import BOOK, VERSIONS, caption, place


def inside(a, b):
    return b[0] <= a[0] < a[2] <= b[2] and b[1] <= a[1] < a[3] <= b[3]


def luminance(rgb):
    values = rgb.astype('float64') / 255
    linear = np.where(values <= .04045, values/12.92, ((values+.055)/1.055)**2.4)
    return linear @ np.array([.2126, .7152, .0722])


def contrast(alpha, art, label):
    solid = np.array(alpha) >= 250
    letters, paper = luminance(np.asarray(label)[solid]), luminance(np.asarray(art)[solid])
    ratio = (np.maximum(letters, paper)+.05) / (np.minimum(letters, paper)+.05)
    return {'kernpixel': int(solid.sum()), **dict(zip(('min', 'p01', 'median'),
            [round(float(v), 3) for v in np.percentile(ratio, [0, 1, 50])]))}


def read(png, size, mode):
    with Image.open(png) as image:
        check(image.format == 'PNG' and list(image.size) == size and image.mode == mode,
              'Formatfehler ' + str(png))
        return image.copy()


def inspect(root, key):
    spec, layers, render = prepare(root, key)
    size, safe = spec['size'], spec['safe']
    content = spec.get('content', safe)
    for name, box in spec['subjects'].items():
        check(inside(box, content), 'Fokus außerhalb ' + name)
    svg = (root / f'master/{key}.svg').read_text(encoding='utf-8')
    check(svg == render(layers, hidden=True), 'Master weicht von Satz ab ' + key)
    check('href="file:' not in svg and 'href="http' not in svg, 'Externe Referenz ' + key)
    with ZipFile(root / f'master/{key}.ora') as archive:
        check(archive.testzip() is None and archive.read('mimetype') == b'image/openraster',
              'ORA-Fehler ' + key)
        xml = ET.fromstring(archive.read('stack.xml'))
        stack = list(reversed(xml.findall('./stack/layer')))
        check(len(stack) == len(layers), 'Ebenenanzahl ' + key)
        plates, limits = {}, {}
        for layer, node in zip(layers, stack):
            src = node.get('src')
            check(src == 'data/' + layer.key + '.png' and node.get('name') == layer.label
                  and (node.get('visibility') == 'visible') == layer.visible('de'), 'Ebene ' + src)
            plate = read(BytesIO(archive.read(src)), size, 'RGBA')
            bounds = plate.getchannel('A').getbbox()
            check(bounds is not None, 'Leere Ebene ' + src)
            if layer.role in ('de', 'en', 'logo'):
                limits[layer.key] = bounds
                check(inside(bounds, safe), f'{key} · {layer.role} · {bounds} außerhalb {safe}')
            plates[layer.key] = plate
        check(all(limits['arbeitstitel'][3] + 8 <= limits['kante-' + k][1] for k in ('de', 'en')),
              'Zu wenig Abstand zur Marke ' + key)
        check(all(limits['arbeitstitel'][3] < 420 <= limits['kante-' + k][1] for k in ('de', 'en')),
              'Angeschnittene Typografie im mittigen Quadrat')
        for k in ('de', 'en'):
            check(limits['kante-' + k][3] < min(r[1] for r in spec['subjects'].values()),
                  'Satz überdeckt das Hauptmotiv')
        check(archive.read('mergedimage.png') == (root / f'intern/{key}-de.png').read_bytes(),
              'ORA-Vorschau ' + key)
    report = {'titel': spec['title'], 'art': spec['type'], 'ebenen': [l.key for l in layers],
              'textreserve': safe, 'satzgrenzen': limits, 'motivreserve': content,
              'motivgrenzen_manuell': spec['subjects'], 'pruefung': {}}
    seen = set()
    native_master = read(BytesIO(raster(svg)), size, 'RGBA')
    for version in VERSIONS:
        file = f'{key}-{version}.png'
        path = root / 'intern' / file
        seen.add(digest(path))
        flat = read(path, size, 'RGB')
        if version == 'de':
            check(np.array_equal(np.asarray(native_master)[:, :, :3], np.asarray(flat)),
                  'SVG-Master weicht vom Export ab ' + file)
        source = root / f'quellen/bilder/{key}.png'
        if version == 'clean':
            check(path.read_bytes() == source.read_bytes(), 'Original verändert ' + key)
        with Image.open(source) as original:
            if 'erhalt_ab_zeile' in spec:
                row=spec['erhalt_ab_zeile']
                check(0<=row<original.height and
                      np.array_equal(np.asarray(original)[row:],np.asarray(flat)[row:]),
                      'Farbabweichung im Vordergrund · '+version)
                report['pixelidentisch_ab_y']=row
            for name, rect in spec['subjects'].items():
                check(np.array_equal(np.asarray(original.crop(rect)), np.asarray(flat.crop(rect))),
                      'Farbabweichung ' + name + ' · ' + version)
        preview = root / 'sichtung' / file
        check(preview.read_bytes() == convert(path.read_bytes(), None,
              scale(360)), 'Kleinansicht weicht ab ' + file)

        tiny = root / f'sichtung/{key}-{version}-180.png'
        check(tiny.read_bytes() == convert(path.read_bytes(), None, scale(180)),
              'Miniaturansicht weicht ab ' + file)
        # Rechnet den ORA-Stapel unabhängig vom SVG-Renderer zur Kontrolle im Speicher zusammen.
        test = Image.new('RGBA', size, (0, 0, 0, 0))
        for layer in layers:
            if layer.key == 'titel-' + version[:2]:
                art = test.convert("RGB")
            if layer.visible(version):
                test = Image.alpha_composite(test, plates[layer.key])
        check(test.getchannel('A').getextrema() == (255, 255), 'Lücke in ORA ' + file)
        delta = np.abs(np.asarray(test, dtype=np.int16)[:, :, :3] - np.asarray(flat, dtype=np.int16))
        mean = float(delta.mean())
        check(mean < .7, 'Ebenenabgleich ' + file)
        proof = {'ora_mittlere_rgb_abweichung_8bit': round(mean, 5),
                 'ora_max_rgb_abweichung_8bit': int(delta.max())}
        proof['motivfelder_pixelidentisch'] = True
        if version != 'clean':
            proof['titelkontrast'] = contrast(plates['titel-' + version[:2]].getchannel('A'), art, flat)
        report['pruefung'][version] = proof
    check(len(seen) == len(VERSIONS), 'Identische Varianten ' + key)
    return report


def box(rect, color='0xFBD282', thickness=4):
    l, t, r, b = rect
    return f'drawbox=x={l}:y={t}:w={r-l}:h={b-t}:color={color}:t={thickness}'


def shield(size, rect):
    w, h = size
    l, t, r, b = rect
    areas = [[0, 0, w, t], [0, b, w, h], [0, t, l, b], [r, t, w, b]]
    return [box(a, '0x071F2A@0.68', 'fill') for a in areas]



def sample(root, key):
    folder = root / 'sicher'
    folder.mkdir(exist_ok=True)
    band = [65, 269, 1015, 1248]
    safe = BOOK[key]['safe']
    for version in ('de', 'en'):
        raw = (root / f'intern/{key}-{version}.png').read_bytes()

        def view(name, *filters):
            convert(raw, folder / f'{key}-{version}-{name}.png', *filters)

        checks = [box(band, '0xFFF1CF', 3), box(safe, '0xFFA55A', 4)]
        checks.extend(box(rect, '0x6EFCDE', 3) for rect in BOOK[key]['subjects'].values())
        hidden = shield(BOOK[key]['size'], band)
        view('sichtfeld', *hidden, *checks, scale(360))
        view('bedienung', *hidden, scale(360))
        view('quadrat', 'crop=1080:1080:0:420', scale(270))
        view('raster', 'crop=1080:1440:0:240', scale(270))
        view('feed', 'crop=1080:1350:0:285', scale(270))



class Sheet:
    def __init__(self, root, size, title, note):
        self.root = root
        self.size = size
        self.parts = [f'<rect width="{size[0]}" height="{size[1]}" fill="#123138"/>']
        self.text(size[0]/2, 60, title, 42, size[0]-96)
        self.text(size[0]/2, 102, note, 24, size[0]-96, '#BFDCC4')

    def text(self, cx, y, label, size, width, ink='#FFF1CF'):
        self.parts.append(caption(self.root / 'quellen',
                                  {'de': label + '{}', 'satz': [cx, y, size, width, ink, ink]}, 'de'))

    def photo(self, name, x, y, w):
        path = self.root / (name + '.png')
        with Image.open(path) as im:
            h = im.height * w / im.width
        self.parts.append(place(path, x, y, w, h))
        return round(h)

    def store(self, name):
        w, h = self.size
        art = (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
               f'width="{w}" height="{h}">' + ''.join(self.parts) + '</svg>')
        screen = self.root / 'sichtung' / (name + '.png')
        convert(raster(art), screen)
        convert(screen.read_bytes(), HERE / (name + '.jpg'), scale(960), jpeg=True)



def sheets(root, key):
    suffix = '-b' if key.endswith('-b') else ''
    sheet = Sheet(root, (1176, 1330), BOOK[key]['title'],
                  f'E316  /  {BOOK[key]["take"]} · {BOOK[key]["frame"]}  /  Interne Sichtung mit Arbeitstitel')
    for i, (version, label) in enumerate((('de', 'Deutsch'), ('en', 'Englisch'),
                                          ('clean', 'Ohne Text'))):
        x = i * 380 + 28
        sheet.text(x+180, 160, label, 26, 350, '#F5B272')
        sheet.photo(f'sichtung/{key}-{version}', x, 181, 360)
    for i, version in enumerate(('de', 'en', 'de-ohne-marke', 'en-ohne-marke', 'clean')):
        sheet.photo(f'sichtung/{key}-{version}-180', 58+220*i, 937, 180)
    sheet.text(588, 894, '180 Pixel Breite   /   DE und EN mit und ohne Wortmarke   /   Textfrei',
               24, 1070, '#BFDCC4')
    sheet.store('kontakt' + suffix)

    sheet = Sheet(root, (1264, 1460), 'Sichtfeld im Hochformat',
                  'Dunkel = verdeckt   /   Apricot = Satzreserve   /   Mint = Abgleich mit den Originalpixeln')
    for i, lang in enumerate(('de', 'en')):
        y = 140 + i * 656
        sheet.photo(f'sicher/{key}-{lang}-sichtfeld', 27, y, 360)
        sheet.photo(f'sicher/{key}-{lang}-bedienung', 403, y, 360)
        sheet.photo(f'sicher/{key}-{lang}-quadrat', 856, y+5, 270)
        sheet.photo(f'sicher/{key}-{lang}-raster', 815, y+299, 174)
        sheet.photo(f'sicher/{key}-{lang}-feed', 1002, y+299, 174)
        sheet.text(991, y+579, lang.upper() + '   /   1:1, 3:4 und 4:5', 22, 400, '#F5B272')
        sheet.text(991, y+609, 'Simulierter Mittelschnitt', 19, 400, '#BFDCC4')
    sheet.store('beschnitt' + suffix)


def delivery(root, info):
    folder = root / 'bearbeitung'
    folder.mkdir(exist_ok=True)
    for name in ('README.md', 'layout.json', 'quellen.py', 'satz.py', 'gestaltung.py', 'cover.py',
                 'pruefen.py', 'kontakt.jpg', 'beschnitt.jpg',
                 *(('kontakt-b.jpg', 'beschnitt-b.jpg') if len(BOOK)>1 else ())):
        if (HERE / name).resolve() != (folder / name).resolve():
            if name == 'README.md':
                text = (HERE / name).read_text(encoding='utf-8')
                (folder / name).write_text(text.replace('](manifest.json)', '](../manifest.json)'),
                                           encoding='utf-8', newline='\n')
            else:
                shutil.copyfile(HERE / name, folder / name)
    # Nur die eigenen Medienordner aufnehmen. Der Index selbst bleibt aus dem Index heraus.
    inventory = []
    for directory in ('bearbeitung', 'quellen', 'master', 'intern', 'sichtung', 'sicher'):
        for file in sorted((root / directory).rglob('*')):
            if not file.is_file() or '__pycache__' in file.parts:
                continue
            record = {'pfad': file.relative_to(root).as_posix(), 'bytes': file.stat().st_size,
                      'sha256': digest(file)}
            if file.suffix in ('.png', '.jpg'):
                with Image.open(file) as im:
                    record['pixel'] = list(im.size)
                    im.verify()
            inventory.append(record)
    manifest = {
        'auftrag': 'E316 · Titelbild', 'status': 'internal_only', 'title_final': False,
        'ablage': 'Eisplanet-Intern/07-shorts-cozy/heimlicht/cover',
        'motive': info, 'quellen': verify_source(root), 'dateien': inventory,
    }
    (root / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n',
                                       encoding='utf-8', newline='\n')
    if HERE != root and HERE != folder:
        shutil.copyfile(root / 'manifest.json', HERE / 'manifest.json')
    print(f'{len(inventory)} Dateien im Index · {sum(v["bytes"] for v in inventory):,} Bytes')


def verify(root):
    report = json.loads((root / 'manifest.json').read_text(encoding='utf-8'))
    for item in report['dateien']:
        file = root / item['pfad']
        check(file.stat().st_size == item['bytes'] and digest(file) == item['sha256'],
              'Datei weicht ab ' + item['pfad'])
    actual = {f.relative_to(root).as_posix() for f in root.rglob('*') if f.is_file() and '__pycache__' not in f.parts}
    expected = {r['pfad'] for r in report['dateien']} | {'manifest.json'}
    check(expected == actual, 'Nicht indizierte Dateien ' + str(actual ^ expected))
    print('Alle indizierten Dateien stimmen überein.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('paket', type=Path)
    parser.add_argument('--ffmpeg', default=cover.FFMPEG)
    parser.add_argument('--check', action='store_true', help='Nur Größen und SHA-256 im Index prüfen')
    parser.add_argument('--proof', action='store_true', help='Sichtung ohne Paketabschluss')
    args = parser.parse_args()
    cover.FFMPEG = args.ffmpeg
    root = args.paket.resolve()
    if not args.check:
        verify_source(root)
        data = {}
        for key in BOOK:
            data[key] = inspect(root, key)
            print(key, data[key]['satzgrenzen'], flush=True)
            for version, metrics in data[key]['pruefung'].items():
                if version != 'clean':
                    minimum = metrics['titelkontrast']['min']
                    check(minimum >= 4.5, 'Kontrast im Buchstabenkern ' + version)
                    print(version, minimum)
            sample(root, key)
            sheets(root, key)
        if not args.proof:
            delivery(root, data)
    if not args.proof:
        verify(root)
