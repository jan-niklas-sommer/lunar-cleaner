"""E316 · Eigenständiger Satz auf jeweils genau einem ungeschnittenen Originalbild."""
from satz import BOOK, Layer, caption, mark, place


def text(source, spec, lang, forced=None):
    pieces = []
    for line, (x, y, size, w, fill, curve) in zip(spec[lang], spec['lines'][lang]):
        color = forced or fill
        options = {'satz': [x, y, size, w, color, forced or '#FFB978'],
                   'curve': curve, lang: line if '{' in line else line + '{}'}
        pieces.append(caption(source, options, lang))
    return ''.join(pieces)


def tonal(name, stops):
    return ''.join([
        f'<defs><linearGradient id="{name}" x1="0" x2="0" y1="0" y2="1">',
        *(f'<stop offset="{top/1920:.8f}" stop-color="{color}" stop-opacity="{a}"/>'
          for top, color, a in stops),
        f'</linearGradient></defs><path d="M0 0H1080V1920H0Z" fill="url(#{name})"/>'])


def light(key):
    if key == '05-ofen':
        edge = [(0, '#24151e', .58), (357, '#4b1f26', 0), (1431, '#4b1f26', 0),
                (1920, '#231424', .72)]
        lettering = [(0, '#321319', 0), (835, '#471b21', 0), (970, '#301421', .42),
                     (1181, '#2b111e', .57), (1262, '#301925', .40), (1493, '#421827', 0)]
    else:
        edge = [(0, '#082a38', .45), (372, '#173d42', 0), (1381, '#173d42', 0),
                (1920, '#142438', .62)]
        lettering = [(0, '#234559', .20), (302, '#224158', .07),
                     (528, '#163445', .1), (724, '#2a3941', 0)]
    return [Layer('randlicht', 'Licht an den Kanten', tonal('lichtrand', edge), 'satz'),
            Layer('licht', 'Schatten unter dem Satz', tonal('rueckwand', lettering), 'satz')]


def scene(source, key, path=None):
    spec = BOOK[key]
    path = path or source / f'bilder/{key}.png'
    layers = [Layer('kamera', 'Originalaufnahme', place(path, 0, 0, 1080, 1920)),
              *light(key),
              Layer('arbeitstitel', 'Arbeitstitel · Eisplanet', mark(source, spec), 'logo')]
    for lang in ('de', 'en'):
        ofen = key == '05-ofen'
        stroke = '#55212B' if ofen else '#153840'
        arc = f'rotate({spec["angle"]} 500 {1070 if ofen else 590})'
        rim = '' if ofen else (
            '<g stroke="#873f27" stroke-width="73" transform="translate(0 5)">'
            + text(source, spec, lang, '#873f27') + '</g>')
        contour = f'''<g transform="{arc}" stroke-linejoin="round">
          <g transform="translate(0 12)" opacity=".69">{text(source,spec,lang,"#130f1b")}</g>
          {rim}<g stroke="{stroke}" stroke-width="77">{text(source,spec,lang,stroke)}</g>
        </g>'''
        line = f'<g transform="{arc}">{text(source,spec,lang)}</g>'
        layers.append(Layer('kante-' + lang, 'Kontur · ' + lang.upper(), contour, lang))
        layers.append(Layer('titel-' + lang, 'Titel · ' + lang.upper(), line, lang))
    return spec, layers
