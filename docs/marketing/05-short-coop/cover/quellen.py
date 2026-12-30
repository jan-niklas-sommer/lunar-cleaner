"""E314 · Quelle der beiden getrennten Koop-Aufnahmen im Titelbild."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

from PIL import Image, ImageStat

DUO = {'guest': (289, 942, 'orange'), 'host': (475, 1128, 'violett')}
ART = ('lettering/eisplanet-breit-hell.svg',
       'lettering/eisplanet-breit-dunkel.svg')
FONTS = ('FiraSans-Bold.ttf', 'FiraSans-License.txt', 'QUELLE.md')


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def check(ok, error):
    if not ok:
        raise ValueError(error)


def take(folder: Path, role: str):
    """Prüft nur die für die Zuordnung benötigten Werte. Private Logtexte bleiben lokal."""
    name = 'zwei02-' + role
    start, frame, color = DUO[role]
    log = folder / 'logs' / (name + '.log')
    lines = log.read_text(encoding='utf-8', errors='ignore').splitlines()
    def events(kind):
        marker = f'DUO {kind} role={role} '
        return [dict(re.findall(r'(\w+)=([^\s]+)', s[s.index(marker):]))
                for s in lines if marker in s]

    check([e['profile'] for e in events('PROFILE')] == ['V12'], name + ' Profil')
    check([int(e['clock']) for e in events('START')] == [start], name + ' Start')
    check(start < frame < int(events('END')[0]['clock']), name + ' Bereich')
    states = events('CHECK')
    before = max((e for e in states if int(e['clock']) <= frame), key=lambda e: int(e['clock']))
    after = min((e for e in states if int(e['clock']) >= frame), key=lambda e: int(e['clock']))
    fields = ('world', 'seq', 'mask', 'area_m2', 'cue', 'parka')
    state = tuple(before[k] for k in fields)
    check(state == tuple(after[k] for k in fields) and state[-2:] == ('meet', 'true'),
          name + ' kein stabiler Zustand')
    path = folder / 'captures' / name / f'f-{frame:07}.png'
    with Image.open(path) as im:
        check(im.size == (1080, 1920) and min(ImageStat.Stat(im).stddev[:3]) > 12,
              name + ' Größe oder Kontrast')
    return path, state, {
        'perspektive': role, 'parka_im_bild': color, 'profil': 'V12',
        'lokaler_beleg': 'logs/' + log.name, 'duo_start': start, 'bild': frame,
        'bilder_nach_start': frame - start, 'umgebende_pruefpunkte': [int(before['clock']), int(after['clock'])],
        'aktion': before['cue'], 'sequenz': int(before['seq']), 'flaeche_m2': before['area_m2'],
    }


def prepare(folder: Path, package: Path):
    root = package / 'quellen'
    art = folder / 'Eisplanet-Intern/09-key-art'
    info = json.loads((art / 'manifest.json').read_text(encoding='utf-8'))
    check(not info['title_final'] and info['status'] == 'internal_only', 'Arbeitstitel prüfen')
    asset_hashes = {r['path']: r['sha256'] for r in info['files']}
    sources, states = {}, []

    def store(src, local, **details):
        dest = root / local
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dest)
        check(digest(src) == digest(dest), local)
        sources[local] = {'quelle': src.relative_to(folder).as_posix(), 'sha256': digest(dest),
                          'bytes': dest.stat().st_size, **details}

    for file in ART:
        path = art / file
        check(digest(path) == asset_hashes[file], 'E318-Hash ' + file)
        store(path, 'E318/' + path.name, art='Illustration' if path.suffix == '.png' else 'SVG')
    for role in DUO:
        path, state, attrs = take(folder, role)
        states.append(state)
        store(path, 'V12/' + role + '.png', **attrs)
    check(states[0] == states[1], 'Welt oder Buchung weicht ab')
    check(len({frame-start for start, frame, _ in DUO.values()}) == 1, 'Versetzte Aufnahme')
    for file in FONTS:
        store(folder / 'capture/assets/fonts' / file, 'schrift/' + file, lizenz='SIL OFL 1.1')
    report = {'auftrag': 'E314 · Titelbild intern', 'welt_und_froststand_gleich': True,
              'bildquellen': sources}
    (root / 'quellen.json').write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n',
                                      encoding='utf-8', newline='\n')
    print(f'{len(sources)} Quellen geprüft. Beide V12-Kameras 653 Bilder ab ihrem DUO START.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('basis', type=Path)
    parser.add_argument('paket', type=Path)
    args = parser.parse_args()
    prepare(args.basis.resolve(), args.paket.resolve())
