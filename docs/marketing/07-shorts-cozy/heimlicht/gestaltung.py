"""E316 · Ein Blick durch die Tür und über die Kreuzung."""
from satz import BOOK, Layer, caption, mark, place


def type_path(source, spec, lang, forced=None):
    pieces = []
    for line, (x, y, size, w, fill, curve) in zip(spec[lang], spec['lines'][lang]):
        options = {'satz': [x,y,size,w,forced or fill,forced or '#FFB978'],
                   'curve': curve, lang: line+'{}'}
        pieces.append(caption(source,options,lang))
    if not forced:
        name = 'licht-'+lang
        pieces[1] = pieces[1].replace('fill="#FFB678"',f'fill="url(#{name})"')
        pieces.insert(0,f'<defs><linearGradient id="{name}" x1="0" x2="0" y1="0" y2="1">'
                      '<stop offset="0" stop-color="#FF9C5B"/><stop offset=".70" stop-color="#FFD488"/>'
                      '<stop offset="1" stop-color="#FFE7A3"/></linearGradient></defs>')
    return ''.join(pieces)


def gradient(name, stops):
    tags = ''.join(f'<stop offset="{top/1920:.8f}" stop-color="{color}" stop-opacity="{a}"/>'
                   for top,color,a in stops)
    return (f'<defs><linearGradient id="{name}" x1="0" x2="0" y1="0" y2="1">{tags}</linearGradient></defs>'
            f'<path d="M0 0H1080V1920H0Z" fill="url(#{name})"/>')


def light(spec):
    if spec.get('himmel'):
        top = [(0,'#45243D',.60),(255,'#5B2C40',.30),(533,'#883D23',0)]
        glow = [(0,'#281522',.10),(260,'#281522',.06),(533,'#281522',0)]
        return [Layer('licht','Abendlicht im Himmel',gradient('randlicht',top),'satz'),
                Layer('grund','Schatten unter der Schrift',gradient('satzlicht',glow),'satz')]
    edge = [(0,'#31202A',.46),(380,'#50251A',.09),(797,'#472128',0),
            (1360,'#422640',0),(1920,'#171423',.69)]
    shade = [(0,'#2A171D',0),(280,'#281522',.06),(520,'#37161C',.29),
             (620,'#442023',.32),(810,'#502225',0)]
    return [Layer('licht', 'Abendlicht an den Rändern',gradient('randlicht',edge),'satz'),
            Layer('grund', 'Schatten unter der Schrift',gradient('satzlicht',shade),'satz')]


def lettering(source, spec, lang):
    arc = f'rotate({spec["angle"]} 500 590)'
    shadow = type_path(source,spec,lang,'#1F121C')
    copper = type_path(source,spec,lang,'#9C492B')
    ink=spec.get('tinte','#411D24')
    outline = type_path(source,spec,lang,ink)
    frame = f'''<g transform="{arc}" stroke-linejoin="round">
        <g transform="translate(0 16)" stroke="#1F121C" opacity=".58" stroke-width="84">{shadow}</g>
        <g transform="translate(0 9)" stroke="#9C492B" stroke-width="87">{copper}</g>
        <g stroke="{ink}" stroke-width="84">{outline}</g></g>'''
    fill = f'<g transform="{arc}">{type_path(source,spec,lang)}</g>'
    return [Layer('kante-'+lang,'Kontur · '+lang.upper(),frame,lang),
            Layer('titel-'+lang,'Titel · '+lang.upper(),fill,lang)]


def scene(source,key,path=None):
    spec = BOOK[key]
    path = path or source/f'bilder/{key}.png'
    layers = [Layer('kamera','Originalaufnahme',place(path,0,0,1080,1920)),
              *light(spec),
              Layer('arbeitstitel','Arbeitstitel · Eisplanet',mark(source,spec),'logo')]
    for lang in ('de','en'):
        layers.extend(lettering(source,spec,lang))
    return spec,layers
