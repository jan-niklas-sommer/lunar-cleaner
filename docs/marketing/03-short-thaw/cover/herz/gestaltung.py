"""E312 · Ungeschnittene Herzspur mit zweizeiligem Titelsatz."""
from satz import BOOK, Layer, caption, mark, place


def text(source, spec, lang, forced=None):
    rows = []
    for line, (x, y, size, w, fill, curve) in zip(spec[lang], spec['lines'][lang]):
        options = {'satz': [x, y, size, w, forced or fill, forced or '#A34E2D'],
                   'curve': curve, lang: line if '{' in line else line + '{}'}
        rows.append(caption(source, options, lang))
    return ''.join(rows)


def scene(source, key, path=None):
    spec = BOOK[key]
    path = path or source / f'bilder/{key}.png'
    layers = [Layer('kamera', 'Originalaufnahme', place(path, 0, 0, 1080, 1920)),
              Layer('arbeitstitel', 'Arbeitstitel · Eisplanet', mark(source, spec), 'logo')]
    for lang in ('de', 'en'):
        arc = f'rotate({spec["angle"]} 516 512)'
        edge = f'''<g transform="{arc}" stroke-linejoin="round">
             <g stroke="#FFF5DF" stroke-width="54">{text(source,spec,lang,"#FFF5DF")}</g>
             </g>'''
        line = f'<g transform="{arc}">{text(source, spec, lang)}</g>'
        layers.append(Layer('kante-' + lang, 'Kontur · ' + lang.upper(), edge, lang))
        layers.append(Layer('titel-' + lang, 'Titel · ' + lang.upper(), line, lang))
    return spec, layers
