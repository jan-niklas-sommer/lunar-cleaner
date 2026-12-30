"""E312 · Waldplanet · der Eiszapfen am Ast · Herkunft der Originalaufnahme."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

from PIL import Image, ImageStat

TAKES = {'01-fruehling': ('ast04', 299)}
ART = ('lettering/eisplanet-breit-hell.svg',)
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
    check(len(status) == 1 and status[0][3:6] == ['247', 'true', 'true']
          and status[0][9] == 'sturmfeuerzeug', 'Kamerapunkt oder Werkzeug weicht ab')
    hits = [s for s in lines if s.startswith('TRAUFE HIT 295 ') and 'site=VegetationSnow' in s
            and 'changed=true' in s]
    live = [s for s in lines if s.startswith('TRAUFE LIVE 247 ') and 'visible=true' in s
            and 'tree_fraction=0.7200000' in s]
    check(len(hits) == len(live) == 1, 'Kein eindeutiger Schmelzpunkt')
    same = re.search(r'mesh=(\S+)', hits[0]).group(1) == re.search(r'mesh=(\S+)', live[0]).group(1)
    check(same, 'Nicht dieselbe Baumgeometrie')
    info.update(aufnahme='Waldplanet · Winterast', kamera=247, werkzeug=status[0][9],
                kontakt=295, ziel='VegetationSnow', gleiche_geometrie=True,
                tree_fraction='0.7200000', kamera_sekunden=status[0][-1])
    path = folder / 'captures' / name / f'f-{frame:07}.png'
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
