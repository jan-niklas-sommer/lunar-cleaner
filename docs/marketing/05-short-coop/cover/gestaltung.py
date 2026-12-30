"""E314 · Die Doppelseite entsteht aus zwei durchgehend unveränderten Aufnahmen."""
from satz import BOOK, Layer, caption, mark, place


def text(source, spec, lang, shadow=False):
    first, second = spec[lang]
    pieces = []
    for line, (x, y, size, w, fill) in zip((first, second), spec['line']):
        color = '#082128' if shadow else fill
        options = {'satz': [x, y, size, w, color, color], lang: line + '{}'}
        pieces.append(caption(source, options, lang))
    return ''.join(pieces)


def scene(source):
    spec = BOOK
    bottom = spec['seam']
    gx, gy = spec['plate']['guest']
    hx, hy = spec['plate']['host']
    defs = f'''<defs>
      <clipPath id="gast"><path d="{bottom}H-4V-16Z"/></clipPath>
      <clipPath id="host"><path d="{bottom}H1088V-16Z"/></clipPath>
      <linearGradient id="trennstrich" x1="0" x2="0.5" y1="0" y2="1">
        <stop stop-color="#ab522b"/><stop offset=".18" stop-color="#ffbf70"/>
        <stop offset=".32" stop-color="#fff5c3"/><stop offset=".49" stop-color="#8bd3b2"/>
        <stop offset=".73" stop-color="#fff5c3"/><stop offset=".94" stop-color="#efa25e"/>
        <stop offset="1" stop-color="#b44d1d"/>
      </linearGradient>
      <linearGradient id="satzhintergrund" x1="0" y1="0" x2="0" y2="1">
        <stop stop-color="#173d42" stop-opacity="0"/>
        <stop offset=".42" stop-color="#173d42" stop-opacity="0"/>
        <stop offset=".525" stop-color="#10383f" stop-opacity=".85"/>
        <stop offset=".645" stop-color="#092b32" stop-opacity=".92"/>
        <stop offset=".79" stop-color="#0f313d" stop-opacity="0"/>
      </linearGradient>
      <linearGradient id="rand" x1="0" y1="0" x2="0" y2="1">
        <stop stop-color="#133c48" stop-opacity=".79" />
        <stop offset=".058" stop-color="#285260" stop-opacity=".43"/>
        <stop offset=".102" stop-color="#436371" stop-opacity=".16"/>
        <stop offset=".14" stop-color="#173d42" stop-opacity="0"/>
        <stop offset=".76" stop-color="#0f313d" stop-opacity="0"/>
        <stop offset=".79" stop-color="#0f313d" stop-opacity=".09"/>
        <stop offset="1" stop-color="#112f3a" stop-opacity=".95"/>
      </linearGradient>
    </defs>'''
    orange = f'<g clip-path="url(#gast)">{place(source / "V12/guest.png",gx,gy,1080,1920)}</g>'
    violet = f'<g clip-path="url(#host)">{place(source / "V12/host.png",hx,hy,1080,1920)}</g>'
    seam = f'''<g fill="none">
      <path d="{bottom}" stroke="#103b42" stroke-width="21"/>
      <path d="{bottom}" stroke="url(#trennstrich)" stroke-width="10"/>
    </g>'''
    layers = [
        Layer('himmel', 'Papierton · Himmel der rechten Kamera',
              defs + '<path d="M0 0H1080V1920H0Z" fill="#a3b4bd"/>'),
        Layer('orange', 'Gast · Parka in Orange', orange),
        Layer('violett', 'Host · Parka in Violett', violet),
        Layer('naht', 'Kupfernaht', seam),
        Layer('lichtkante', 'Randlicht', '<path d="M0 0H1080V1920H0Z" fill="url(#rand)"/>'),
        Layer('licht', 'Schatten unter dem Satz',
              '<path d="M0 0H1080V1920H0Z" fill="url(#satzhintergrund)"/>', 'satz'),
        Layer('arbeitstitel', 'Arbeitstitel · Eisplanet', mark(source, spec), 'logo')]
    for lang in ('de', 'en'):
        copy = f'''<g transform="rotate({spec["angle"]} 500 1050)">
          <g transform="translate(0 8)" opacity=".74">{text(source,spec,lang,True)}</g>
          {text(source,spec,lang)}
        </g>'''
        layers.append(Layer('titel-' + lang, 'Titel · ' + lang.upper(), copy, lang))
    return spec, layers
