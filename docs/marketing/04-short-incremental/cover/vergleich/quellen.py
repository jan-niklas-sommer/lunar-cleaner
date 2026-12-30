"""E313 · Ausrüstung vergleichen. Die beiden Kamerabilder sind eigenständige Aufnahmen."""
from __future__ import annotations

import argparse
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import re
import shutil

from PIL import Image, ImageStat

FRAME = 257
TAKES = {
    'spur0p': ('atem', 0, '3e4e896f66e1afc6af55bce279a9e906473660694e6ed4714abac2eb694a4516'),
    'spur6p': ('doppel_unkrautbrenner', 6, '73e01402ffcb1ecc98d3291b6fe7a5d58eeeb10f4a8949cc2e6e238abd1c1615'),
}
FONTS = ('FiraSans-Bold.ttf', 'FiraSans-License.txt', 'QUELLE.md')
EXE = '2d0c24d50c6a44a23a2a5b849d764a1c3484528d274fa4201d30646709d61c29'
PIN = 'cb18269055c43aba87b0616dcf756e516700c02a'
BANK = 'da33b72ba7e00ceddd5c7ee4c069920e11a13885ef19d2b70b04445ffed258bd'


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def check(ok, error):
    if not ok:
        raise ValueError(error)


def take(folder: Path, name: str):
    """Übernimmt nur die geprüften Quellen und die fachlich nötigen Protokolldaten."""
    tool, stage, expected = TAKES[name]
    source = folder / 'captures' / name
    raw = folder / 'Eisplanet-Intern/02-capture/raw' / name
    meta = source / 'take.json'
    data = json.loads(meta.read_bytes())
    build, camera = data['build'], data['director']
    check(data['take'] == name and data['internal'] and not data.get('extra')
          and data['frames'] == 148 and data['returncode'] == 0, name)
    check(build['revision'] == PIN and not build['original_build'] and build['compatibility']
          and data['executable_sha256'] == EXE and data['manifest_sha256'] == BANK
          and data['assets'] == 'bots', 'Interner Build oder Bank weicht ab')
    check((camera['WIDTH'], camera['HEIGHT'], camera['FPS'], camera['MODE'], camera['HUD']) ==
          (1080, 1920, 30, 'rail', 'off'), 'Kameraanforderung')
    check(data['profile']['VISUAL_MOOD'] == 'clear-ice-day', 'Licht')
    image = source / f'f-{FRAME:07}.png'
    check(digest(image) == expected, 'Motiv neu sichten ' + name)
    for f in (image, meta, source / 'controls.tsv', source / 'rail.tsv'):
        check(f.read_bytes() == (raw / f.name).read_bytes(), 'E311-Archiv ' + name + '/' + f.name)
    with Image.open(image) as original:
        check(original.size == (1080, 1920) and original.mode == 'RGB'
              and min(ImageStat.Stat(original).stddev) > 3, 'Leere Aufnahme ' + name)
    log = (folder / 'logs' / (name + '.log')).read_text(encoding='utf-8', errors='replace')
    check(re.search(r'^CAMERA MARK clock=53 seed=42 radius=2000 keys=4 acts=5$', log, re.M),
          'Welt oder Steuerung')
    record = [s.split() for s in log.splitlines() if s.startswith(f'CAMERA RECORD {FRAME} ')]
    check(len(record) == 1 and record[0][3:6] == ['205', 'true', 'true']
          and record[0][9] == tool, 'Werkzeug oder Kameratakt')
    row = record[0]
    before = [s.split() for s in log.splitlines() if s.startswith('BILL ')
              and camera['FIRST'] <= int(s.split()[1]) <= FRAME]
    check(len(before) == 1 and before[0][4] == f'Some({stage})' and before[0][2] == row[8],
          'Genau eine bestätigte Buchung in diesem Ausschnitt erforderlich')
    receipt = before[0]
    info = dict(aufnahme=name, bild=FRAME, kameratakt=int(row[3]), werkzeug=tool,
                buchungsnummer=int(row[8]), sekunden=row[-1], weg=row[14], neigung=row[15],
                buchung_frame=int(receipt[1]), buchung_m2=receipt[5],
                protokoll=f'logs/{name}.log', take_sha256=digest(meta),
                archiv=raw.relative_to(folder / 'Eisplanet-Intern').as_posix())
    if stage == 6:
        check(data.get('resumed') == 'eisern14b', 'Falsche Fortsetzung')
        origin = folder / 'captures/eisern14b/take.json'
        prev = json.loads(origin.read_bytes())
        check(data['source_sha256'] == prev['checkpoint_sha256'] and
              origin.read_bytes() == (raw.parent / 'eisern14b/take.json').read_bytes(),
              'Fortsetzung ohne übereinstimmenden Spielstand')
        events = (folder / 'logs/eisern14b.log').read_text(encoding='utf8', errors='replace')
        buy = re.search(
            r'^EARN PURCHASE clock=(\d+) frame=(\d+) source=(\d+) sim=[\d.]+ '
            r'id=doppel_unkrautbrenner index=6 paid=([\d.]+) spent=[\d.]+ before=([\d.]+) '
            r'after=([\d.]+) area_before=([\d.]+) area_after=([\d.]+) owned=true selected=true$',
            events, re.M)
        check(buy and Decimal(buy[5]) - Decimal(buy[4]) == Decimal(buy[6]) and buy[7] == buy[8]
              and int(buy[3]) + 1 == info['buchungsnummer'], 'Ausrüstung nicht bestätigt')
        info['kauf'] = dict(take='eisern14b', spielstand_sha256=data['source_sha256'],
                            takt=int(buy[1]), vorgaenger=int(buy[3]), bezahlt=buy[4],
                            kasse_vorher=buy[5], kasse_nachher=buy[6], aktiv=True)
    else:
        check(not data.get('resumed'), 'Atem muss aus dem Neustart stammen')
    return image, info


def prepare(folder: Path, package: Path):
    root = package / 'quellen'
    art = folder / 'Eisplanet-Intern/09-key-art'
    info = json.loads((art / 'manifest.json').read_text(encoding='utf-8'))
    check(not info['title_final'] and info['status'] == 'internal_only', 'Arbeitstitel prüfen')
    asset_hashes = {r['path']: r['sha256'] for r in info['files']}
    sources = {}
    check(digest(folder / 'bots/forest/asset-manifest.json') == BANK, 'Assetbank unbekannt')

    def store(src, local, **details):
        dest = root / local
        dest.parent.mkdir(parents=True, exist_ok=True)
        if not dest.exists() or dest.read_bytes() != src.read_bytes():
            shutil.copyfile(src, dest)
        check(digest(src) == digest(dest), local)
        sources[local] = {'quelle': src.relative_to(folder).as_posix(), 'sha256': digest(dest),
                          'bytes': dest.stat().st_size, **details}

    logo = 'lettering/eisplanet-breit-dunkel.svg'
    path = art / logo
    check(digest(path) == asset_hashes[logo], 'E318-Hash ' + logo)
    store(path, 'E318/' + path.name, art='SVG')
    items = [take(folder, name) for name in TAKES]
    for f in ('rail.tsv', 'controls.tsv'):
        left, right = (img.parent / f for img, _ in items)
        check(left.read_bytes() == right.read_bytes(), 'Kamera oder Steuerung unterschiedlich')
        store(left, 'kamera/' + f, rechte_aufnahme_sha256=digest(right))
    for k in ('bild', 'kameratakt', 'sekunden', 'weg', 'neigung'):
        check(items[0][1][k] == items[1][1][k], 'Abweichung ' + k)
    for image, attrs in items:
        store(image, 'bilder/' + attrs['aufnahme'] + '.png', **attrs)
    for file in FONTS:
        store(folder / 'capture/assets/fonts' / file, 'schrift/' + file, lizenz='SIL OFL 1.1')
    equipment = Path('studio/cozy/icons/equipment')
    for symbol, _, _ in TAKES.values():
        reference = equipment / 'raster' / (symbol + '-48.png')
        source = folder / 'capture/assets' / equipment / (symbol + '.svg')
        bitmap = folder / 'bots' / reference
        check(bitmap.read_bytes() == (folder / 'capture/assets' / reference).read_bytes(),
              'Anderes Feldzeichen ' + symbol)
        store(source, 'zeichen/' + source.name, art='Projekt-SVG', quelle_bank=reference.as_posix(),
              png_48_sha256=digest(bitmap), projektstand='546b4eb0593f4ee735841e65fee639b0b3eb05a2')
    report = dict(auftrag='E313 · Vergleich intern', ablauf='zwei getrennte Durchläufe',
                  build='hofbau · interne Kompatibilitätsfassung', pin=PIN, exe_sha256=EXE,
                  bank='bots', bank_sha256=BANK, seed=42, radius_m=2000, bildrate=30,
                  aufloesung=[1080, 1920], skala=[1, 1], bildquellen=sources)
    (root / 'quellen.json').write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n',
                                      encoding='utf-8', newline='\n')
    print(f'{len(sources)} Quellen geprüft. Kamera, Steuerung und Frame stimmen überein.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('basis', type=Path)
    parser.add_argument('paket', type=Path)
    args = parser.parse_args()
    prepare(args.basis.resolve(), args.paket.resolve())
