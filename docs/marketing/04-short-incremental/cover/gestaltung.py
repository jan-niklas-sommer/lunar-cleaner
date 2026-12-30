"""E313 · Eigenständiger Satz auf genau einer Aufnahme."""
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


def light():
    edge = [(0, '#092D3B', .47), (410, '#1D4546', 0), (1290, '#422640', 0),
            (1920, '#1A2436', .78)]
    lettering = [(0, '#29384C', 0), (270, '#294854', .14), (512, '#111B36', .36),
                 (683, '#3F2B37', .41), (834, '#362932', 0)]
    return [Layer('randlicht', 'Licht an den Kanten', tonal('lichtrand', edge), 'satz'),
            Layer('licht', 'Schatten unter dem Satz', tonal('rueckwand', lettering), 'satz')]


def scene(source, key, path=None):
    spec = BOOK[key]
    path = path or source / f'bilder/{key}.png'
    layers = [Layer('kamera', 'Originalaufnahme', place(path, 0, 0, 1080, 1920)),
              *light(),
              Layer('arbeitstitel', 'Arbeitstitel · Eisplanet', mark(source, spec), 'logo')]
    for lang in ('de', 'en'):
        stroke = '#243443'
        arc = f'rotate({spec["angle"]} 500 602)'
        rim = (
            '<g stroke="#812F23" stroke-width="73" transform="translate(0 5)">'
            + text(source, spec, lang, '#812F23') + '</g>')
        contour = f'''<g transform="{arc}" stroke-linejoin="round">
          <g transform="translate(0 12)" opacity=".69">{text(source,spec,lang,"#130f1b")}</g>
          {rim}<g stroke="{stroke}" stroke-width="77">{text(source,spec,lang,stroke)}</g>
        </g>'''
        line = f'<g transform="{arc}">{text(source,spec,lang)}</g>'
        layers.append(Layer('kante-' + lang, 'Kontur · ' + lang.upper(), contour, lang))
        layers.append(Layer('titel-' + lang, 'Titel · ' + lang.upper(), line, lang))
    return spec, layers
