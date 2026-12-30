"""E311 · Lokaler Katalog der Spielgeräusche im Waldplanet-Capture.

Es werden ausschließlich vorhandene Originalbytes geprüft und kopiert.
Kein Netzwerk, Audio-Renderer, Build, Spielstart oder Schreibzugriff auf Git.
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import io
import json
import math
import operator
import re
import subprocess
import sys
import wave
import zipfile
import zlib
from array import array
from collections import defaultdict
from pathlib import Path

from einsatz import LOOP, cues

PIN = '546b4eb0593f4ee735841e65fee639b0b3eb05a2'
HERE = Path(__file__).resolve().parent
CC0 = 'https://creativecommons.org/publicdomain/zero/1.0/'
MIT = 'tools/firing_order/upstream/LICENSE'
AUDIO = 'assets/audio/'
AMBIENCE = 'assets/studio/ambience/'
BANKS = {k: AUDIO + k + '/' for k in
         ('tools', 'menu', 'engines', 'ice_layers', 'world', 'biomes', 'waldflotte')}
BANKS['ambience'] = AMBIENCE
CREDIT = {k: p + ('README.md' if k == 'ice_layers' else 'CREDITS.md') for k, p in BANKS.items()}
INDEX = {k: BANKS[k] + 'foley/sources.json' for k in ('tools', 'menu', 'engines', 'ambience')}
ICE_INDEX = BANKS['ice_layers'] + 'foley/index.json'
ICE_PACK = BANKS['ice_layers'] + 'foley/field.pcm.zlib'
ICE_LIST = BANKS['ice_layers'] + 'manifest.json'
AIR_LIST = AMBIENCE + 'manifest.json'
WORLD_PACK = BANKS['world'] + 'recordings.npz'
PROFILE = 'assets/balancing.toml'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(test, error):
    if not test:
        raise ValueError(error)


def pinned(source, files):
    """Objektinhalte direkt aus dem festgelegten Baum, unabhängig von CRLF im Arbeitsordner."""
    git = ['git', '-C', str(source), '--no-optional-locks']
    head = subprocess.check_output(git + ['rev-parse', 'HEAD'], text=True).strip()
    require(head == PIN, 'Falscher Capture-Stand ' + head)
    names = sorted(set(files))
    request = ''.join(f'{PIN}:{name}\n' for name in names).encode()
    data = io.BytesIO(subprocess.check_output(git + ['cat-file', '--batch'], input=request))
    blobs = {}
    for name in names:
        header = data.readline().decode().strip().split()
        require(len(header) == 3 and header[1] == 'blob', f'Kein Blob für {name}')
        blob = data.read(int(header[2]))
        require(data.read(1) == b'\n', f'Unvollständiges Git-Objekt {name}')
        blobs[name] = (header[0], blob)
    return blobs


def load(source, ordered):
    sources = (set(CREDIT.values()) | set(INDEX.values()) |
               {AUDIO + 'CREDITS.md', AUDIO + 'rewards/CREDITS.md', MIT,
                ICE_INDEX, ICE_LIST, AIR_LIST})
    sources.update(p + '.json' for p in ordered if p.startswith(BANKS['engines']))
    meta = pinned(source, sources | {PROFILE, ICE_PACK, WORLD_PACK})
    cuts = {}
    for bank, index in INDEX.items():
        for key in json.loads(meta[index][1]):
            cuts[(bank, key)] = BANKS[bank] + 'foley/' + key + '.pcm'
    files = pinned(source, set(ordered) | set(cuts.values()))
    return meta | files, sources, cuts


def provenance(blobs, cuts):
    """Zuordnung der verwendeten Ausschnitte zu den lokalen Credits und Belegdateien."""
    read = lambda path: blobs[path][1]
    inputs = {}
    for bank, index in INDEX.items():
        for key, entry in json.loads(read(index)).items():
            clip = read(cuts[(bank, key)])
            require(entry['license'] == CC0 and len(clip) == entry['frames'] * 2
                    and sha(clip) == entry['sha256'], f'Foley-Prüfung {bank}/{key}')
            inputs[f'{bank}:{key}'] = (entry['author'], entry['title'], entry['source'],
                'CC0-1.0', index, 'PCM16-Ausschnitt', entry['sha256'])

    ice = json.loads(read(ICE_INDEX))
    manifest = json.loads(read(ICE_LIST))
    raw = zlib.decompress(read(ICE_PACK))
    require(ice['license_url'] == CC0 and manifest['license'] == 'CC0-1.0'
            and sha(raw) == ice['pcm_sha256']
            and sha(read(ICE_INDEX)) == manifest['foley']['index_sha256']
            and sha(read(ICE_PACK)) == manifest['foley']['archive_sha256'], ICE_INDEX)
    for entry in ice['sources']:
        for key, segment in entry['segments'].items():
            start = segment['archive_frame'] * 2
            n = segment['duration_ms'] * 48 * 2
            clip = raw[start:start+n]
            require(len(clip) == n, f'Archivfolge {key}')
            inputs['ice_layers:' + key] = (entry['author'], entry['title'], entry['url'],
                'CC0-1.0', ICE_INDEX, 'PCM16-Ausschnitt', sha(clip))
    for row in manifest['assets']:
        path = BANKS['ice_layers'] + row['file']
        if path in blobs:
            require(sha(read(path)) == row['sha256'], f'Abweichung {path}')
    ambience = json.loads(read(AIR_LIST))
    require(ambience['license'].startswith('CC0-1.0') and
            ambience['field_index_sha256'] == sha(read(INDEX['ambience'])), AIR_LIST)
    for row in ambience['layers']:
        path = AMBIENCE + row['file']
        require(sha(read(path)) == row['sha256'], f'Abweichung {path}')
    for row in ambience['project_sources']:
        require(sha(read('assets/' + row['asset'])) == row['sha256'], row['asset'])

    world_credit = CREDIT['world']
    originals, mapping = {}, defaultdict(list)
    with zipfile.ZipFile(io.BytesIO(read(WORLD_PACK))) as archive:
        for line in read(world_credit).decode().splitlines():
            if not re.match(r'\| \d+ \|', line):
                continue
            number, first, second, third, fourth = (s.strip() for s in line.strip('|').split('|'))
            if first.startswith('['):
                title, url = re.fullmatch(r'\[(.+)\]\((.+)\)', first).groups()
                originals[number] = (second, title, url)
                continue
            key = first.strip(chr(96))
            data = archive.read(key + '.npy')
            require(data[:8] == b'\x93NUMPY\x01\x00', 'NPY-Format ' + key)
            offset = 10 + int.from_bytes(data[8:10], 'little')
            clip = data[offset:]
            require(len(clip) == 2 * int(third) and b'<i2' in data[10:offset], 'PCM16 ' + key)
            inputs['world:' + key] = (*originals[number], 'CC0-1.0', world_credit,
                                       'PCM16-Ausschnitt', sha(clip))
            for name in fourth.split(', '):
                mapping[name].append(key)
    require(len(originals) == 17 and len(mapping) == 20, 'Welt-Credits unvollständig')

    water = 'assets/audio/biomes/riparian_trickle.wav'
    require(sha(read(water)) in read(CREDIT['biomes']).decode(), 'Ufer-WAV ohne Hashbeleg')
    inputs['biomes:swale'] = ('Sidpatil/Ksd5', 'Swale.ogg',
        'https://commons.wikimedia.org/wiki/File:Swale.ogg', 'CC0-1.0', CREDIT['biomes'],
        'Bearbeitetes Spiel-WAV', sha(read(water)))
    ufo = read(CREDIT['waldflotte']).decode()
    for key, name in [('hum', 'ufo-hover.wav'), ('ray', 'ufo-beam.wav')]:
        line = next(s for s in ufo.splitlines() if name in s)
        text = re.search('[a-f0-9]{64}', line).group()
        inputs['waldflotte:' + key] = ('OpenAI Sound · Projekt E285', name,
            'Lokale Sitzung vom 28.12.2026', 'Rechte offen', CREDIT['waldflotte'],
            'Session-Take laut Credits, Original nicht im Pin', text)
    for bank, path in CREDIT.items():
        if bank != 'waldflotte':
            require(CC0 in read(path).decode(), 'Lizenzbeleg fehlt in ' + path)
    require(CC0 in read(AUDIO + 'CREDITS.md').decode(), 'Angabe für eigene Spielgeräusche fehlt')
    require(b'Copyright (c) 2026 Meenic' in read(MIT), 'MIT-Hinweis fehlt')
    return inputs, mapping


def wav_metadata(path, data):
    with wave.open(io.BytesIO(data), 'rb') as wav:
        frames, rate = wav.getnframes(), wav.getframerate()
        pcm = wav.readframes(frames)
        require(wav.getcomptype() == 'NONE' and wav.getsampwidth() == 2 and
                wav.getnchannels() == 1 and len(pcm) == frames * 2, f'PCM16 mono {path}')
        require(rate == (32000 if path.startswith(BANKS['biomes']) else 48000),
                f'Abweichende Abtastrate {path}')
    samples = array('h', pcm)
    if sys.byteorder == 'big':
        samples.byteswap()
    peak = max(abs(min(samples)), abs(max(samples)))
    require(0 < peak < 32767, f'Stille oder digitaler Vollanschlag {path}')
    rms = math.sqrt(sum(map(operator.mul, samples, samples)) / frames)
    db = lambda value: f'{20 * math.log10(value / 32768):.2f}'
    return (frames, rate, f'{frames / rate:.9f}', db(peak), db(rms))


def table(rows):
    text = io.StringIO(newline='')
    csv.writer(text, lineterminator='\n').writerows(rows)
    return text.getvalue().encode('utf-8')


def catalog(source, v19, wald):
    rules = cues()
    stages = {'v19': v19, 'wald': wald}
    for key, base in stages.items():
        found = {'assets/' + p.relative_to(base).as_posix() for p in base.rglob('*.wav')}
        require(found == rules.keys(), f'WAV-Bestand {key} abweichend: {sorted(found ^ rules.keys())}')
    blobs, credits, cuts = load(source, rules)
    inputs, world_mapping = provenance(blobs, cuts)
    for key, base in stages.items():
        require((base / 'balancing.toml').read_bytes() == blobs[PROFILE][1], f'Profil {key}')
    columns = ('pfad', 'status', 'signal', 'wiedergabe', 'einsatz', 'dauer_s', 'frames',
               'hz', 'format', 'sample_peak_dbfs', 'rms_dbfs', 'bytes', 'sha256', 'git_blob',
               'v19_sha256', 'wald_sha256', 'rechte_werbung', 'rechte_wav_weitergabe',
               'credits', 'quellschluessel', 'spielcode_am_pin')
    ready, held, used = [columns], [columns], set()
    export = {k: blobs[k][1] for k in sorted(credits)}
    for path, cue in sorted(rules.items()):
        blob, raw = blobs[path]
        require((source / path).read_bytes() == raw, f'Lokaler Capture weicht ab {path}')
        digest = sha(raw)
        hashes = [sha((s / path.removeprefix('assets/')).read_bytes()) for s in stages.values()]
        require(hashes == [digest, digest], f'Abweichende Stage {path}')
        frames, rate, seconds, peak, rms = wav_metadata(path, raw)
        bank = next(k for k, directory in BANKS.items() if path.startswith(directory))
        name = Path(path).stem
        names = world_mapping[name] if cue.schnitte == '@world' else cue.schnitte.split()
        ids = [key if ':' in key else bank + ':' + key for key in names]
        require(ids and all(k in inputs for k in ids), 'Unklare Quellen ' + path)
        used.update(ids)
        if bank == 'engines':
            loop = json.loads(blobs[path + '.json'][1])
            require(loop['loop'] and cue.modus == LOOP and loop['loop_start_frame'] == 0
                    and loop['loop_end_frame'] == frames, 'Schleifenpunkte ' + path)
        open_rights = any(inputs[k][3] != 'CC0-1.0' for k in ids)
        require(open_rights == (cue.status == 'Rechte offen'), 'Uneindeutige Lizenz ' + path)
        rights = 'offen' if open_rights else 'CC0-1.0 laut Projekt'
        refs = {CREDIT[bank], AUDIO + 'CREDITS.md'}
        refs.update(inputs[k][4] for k in ids)
        if bank == 'engines' or bank == 'waldflotte' and name != 'ufo_beam':
            refs.update((CREDIT['engines'], MIT))
        if bank == 'ambience':
            refs.add(AIR_LIST)
        if bank == 'ice_layers':
            refs.add(ICE_LIST)
        if name == 'released_forest':
            refs.add(CREDIT['ice_layers'])
        row = (path, cue.status, cue.signal, cue.modus, cue.aktion, seconds, frames, rate,
               'PCM16 mono', peak, rms, len(raw), digest, blob, *hashes, rights, rights,
               ' | '.join(sorted(refs)), ' '.join(ids), cue.beleg)
        if cue.status == 'Schnitt':
            export[path] = raw
            ready.append(row)
        else:
            held.append(row)
    require((len(ready), len(held)) == (60, 8), 'Anzahl freigegebener Signale prüfen')
    keys = [('schluessel', 'urheber', 'aufnahme', 'fundstelle', 'lizenz', 'quellenbeleg',
             'hash_gegenstand', 'sha256')]
    keys.extend((key, *inputs[key]) for key in sorted(used))
    checks = {
        'pin': PIN,
        'umfang': 'Gestagtes Original-WAV, gleiche Bytes in Git, Capture, v19 und wald.',
        'beide_stages': len(rules),
        'exportiert': len(ready)-1,
        'nur_quellbeleg': sum(c.status == 'Nur Quellbeleg' for c in rules.values()),
        'rechte_offen': sum(c.status == 'Rechte offen' for c in rules.values()),
        'gesamter_hoertest': 'ausstehend',
        'balancing_sha256': sha(blobs[PROFILE][1]),
        'quellschluessel': len(used),
        'belegdateien_sha256': {k: sha(blobs[k][1]) for k in sorted(credits)},
        'eingangsarchive_sha256': {k: sha(blobs[k][1]) for k in (ICE_PACK, WORLD_PACK)},
    }
    tables = {'originale.csv': table(ready), 'zurueckgestellt.csv': table(held),
              'quellen.csv': table(keys)}
    checks['tabellen_sha256_lf'] = {k: sha(v) for k, v in tables.items()}
    tables['pruefung.json'] = (json.dumps(checks, ensure_ascii=False, indent=2) + '\n').encode()
    return tables, export


def copy_files(dest, entries, check):
    for relative, raw in entries.items():
        file = dest / relative
        require(file.resolve().is_relative_to(dest.resolve()), f'Pfad außerhalb der Ablage {relative}')
        if not check:
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(raw)
        stored = file.read_bytes()
        if dest == HERE:
            stored = stored.replace(b'\r\n', b'\n')
        require(stored == raw, f'Abweichende Datei {relative}')


def verify(directory):
    """Prüfung der übergebenen Dateien ohne Git, Medien-Downloads oder Quell-Worktree."""
    def rows(name):
        with (directory / name).open(encoding='utf-8', newline='') as f:
            return list(csv.DictReader(f))

    info = json.loads((directory / 'pruefung.json').read_text(encoding='utf-8'))
    require(info['pin'] == PIN, 'Abweichender Pin')
    for name in ('originale.csv', 'zurueckgestellt.csv', 'quellen.csv'):
        text = (directory / name).read_bytes().replace(b'\r\n', b'\n')
        require(sha(text) == info['tabellen_sha256_lf'][name], 'Abweichende Tabelle ' + name)
    ready, held = rows('originale.csv'), rows('zurueckgestellt.csv')
    keys = {item['schluessel'] for item in rows('quellen.csv')}
    expected = {path for path, rule in cues().items() if rule.status == 'Schnitt'}
    present = {p.relative_to(directory).as_posix() for p in directory.rglob('*.wav')}
    require(present == expected == {item['pfad'] for item in ready}, 'Abweichende WAV-Auswahl')
    require({item['pfad'] for item in held} == set(cues()) - expected, 'Ausschlussliste')
    require(len(ready) == 59 and len(held) == 7, 'Falsche Anzahl')
    for item in ready + held:
        path = item['pfad']
        require(item['status'] == cues()[path].status, f'Katalogstatus {path}')
        require(set(item['quellschluessel'].split()) <= keys, f'Ausschnitt fehlt {path}')
        require(item['v19_sha256'] == item['wald_sha256'] == item['sha256'], f'Stage {path}')
        require(set(item['credits'].split(' | ')) <= set(info['belegdateien_sha256']),
                f'Quellenbeleg fehlt {path}')
        if path in expected:
            require(sha((directory / path).read_bytes()) == item['sha256'], f'Export {path}')
    for path, digest in info['belegdateien_sha256'].items():
        require((directory / path).resolve().is_relative_to(directory.resolve()), 'Ungültiger Belegpfad')
        require(sha((directory / path).read_bytes()) == digest, f'Credits {path}')
    print(f'{len(ready)} WAVs geprüft, {len(held)} ausgeschlossen, {len(keys)} Quellschlüssel.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--capture', type=Path)
    parser.add_argument('--v19', type=Path)
    parser.add_argument('--wald', type=Path)
    parser.add_argument('--export', type=Path, required=True)
    parser.add_argument('--pruefen', action='store_true', help='Vollabgleich ohne Schreiben')
    parser.add_argument('--paket', action='store_true', help='Nur Transportprüfung ohne Projekt')
    args = parser.parse_args()
    dest = args.export.resolve()
    if args.paket:
        verify(dest)
        return
    if not all((args.capture, args.v19, args.wald)):
        parser.error('Vollabgleich benötigt --capture, --v19 und --wald.')
    for root in (HERE, args.capture, args.v19, args.wald):
        require(not dest.is_relative_to(root.resolve()) and not root.resolve().is_relative_to(dest),
                f'Überschneidende Eingabe und Ausgabe {root}')
    tables, files = catalog(args.capture, args.v19, args.wald)
    copy_files(HERE, tables, args.pruefen)
    files.update(tables)
    for name in ('einsatz.py', 'originale.py', 'README.md'):
        files[name] = (HERE / name).read_bytes().replace(b'\r\n', b'\n')
    copy_files(dest, files, args.pruefen)
    verify(dest)


if __name__ == '__main__':
    main()
