"""E312 · Waldplanet · die Herzspur im Schnee · Herkunft der Originalaufnahme."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

from PIL import Image, ImageStat

TAKES = {'01-herz': ('herz07', 630)}
ART = ('lettering/eisplanet-breit-dunkel.svg',)
FONTS = ('FiraSans-Bold.ttf', 'FiraSans-License.txt', 'QUELLE.md')


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def check(ok, error):
    if not ok:
        raise ValueError(error)


def take(folder: Path, key: str):
    """Übernimmt die Bilder. Private Logtexte bleiben lokal."""
    name, frame = TAKES[key]
    log = folder / 'logs' / (name + '.log')
    lines = log.read_text(encoding='utf-8', errors='ignore').splitlines()
    info = {'lokaler_beleg': 'logs/' + log.name, 'bild': frame}
    status = [s.split() for s in lines if s.startswith(f'CAMERA RECORD {frame} ')]
    check(len(status) == 1 and status[0][3:6] == ['578', 'true', 'true']
          and status[0][8:10] == ['1214', 'sturmfeuerzeug'], 'Kamerapunkt oder Werkzeug weicht ab')
    bills = [s.split() for s in lines if s.startswith('BILL ') and int(s.split()[1]) < frame]
    check([int(row[2]) for row in bills] == list(range(1200, 1215)), 'Buchungen weichen ab')
    meta = folder / 'captures' / name / 'take.json'
    facts = json.loads(meta.read_bytes())
    check(facts['take'] == name and facts['returncode'] == 0 and facts['internal']
          and facts['assets'] == 'wald' and not facts['extra'] and facts['director']['HUD'] == 'off',
          'Aufnahmetyp stimmt nicht')
    check(digest(folder / 'wald/forest/asset-manifest.json') == facts['manifest_sha256'],
          'Assetbank weicht ab')
    info.update(aufnahme='Waldplanet · Herzspur', kamera=578, werkzeug=status[0][9],
                buchungen=len(bills), erster_kontakt=int(bills[0][1]), letzter_kontakt=int(bills[-1][1]),
                bildstand=int(status[0][8]), kamera_sekunden=status[0][-1], take_sha256=digest(meta),
                bildbank_sha256=facts['manifest_sha256'], exe_sha256=facts['executable_sha256'],
                commit=facts['build']['revision'], mood=facts['profile']['VISUAL_MOOD'])
    path = folder / 'captures' / name / f'f-{frame:07}.png'
    check(digest(path) == 'cd7a2308f5ef6493e23855d96444525e0152420541e365c19f4fe6a8ff1948e9', 'Bildstand')
    with Image.open(path) as im:
        check(im.size == (1080, 1920) and im.mode == 'RGB'
              and min(ImageStat.Stat(im).stddev[:3]) > 12, name + ' Größe oder Kontrast')
    return path, info


def prepare(folder: Path, package: Path):
    root = package / 'quellen'
    art = folder / 'Eisplanet-Intern/09-key-art'
    info = json.loads((art / 'manifest.json').read_text(encoding='utf-8'))
    check(not info['title_final'] and info['status'] == 'internal_only', 'Arbeitstitel prüfen')
    asset_hashes = {r['path']: r['sha256'] for r in info['files']}
    sources = {}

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
        store(path, 'E318/' + path.name, art='SVG')
    for key in TAKES:
        path, attrs = take(folder, key)
        store(path, 'bilder/' + key + '.png', **attrs)
    for file in FONTS:
        store(folder / 'capture/assets/fonts' / file, 'schrift/' + file, lizenz='SIL OFL 1.1')
    report = {'auftrag': 'E312 · Titelbilder intern', 'bildquellen': sources}
    (root / 'quellen.json').write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n',
                                      encoding='utf-8', newline='\n')
    print(f'{len(sources)} Quellen geprüft. Unbeschnittenes Original in voller Größe.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('basis', type=Path)
    parser.add_argument('paket', type=Path)
    args = parser.parse_args()
    prepare(args.basis.resolve(), args.paket.resolve())
