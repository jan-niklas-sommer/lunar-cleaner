"""E316 · Reguläre Dorfaufnahmen außerhalb der separaten Wohnraumstudie."""
from __future__ import annotations

import argparse
import csv
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import re
import shutil

from PIL import Image, ImageStat

PINS = {'bots':'cb18269055c43aba87b0616dcf756e516700c02a',
        'wald':'546b4eb0593f4ee735841e65fee639b0b3eb05a2'}
FONTS = ('FiraSans-Bold.ttf', 'FiraSans-License.txt', 'QUELLE.md')


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()


def check(ok, error):
    if not ok:
        raise ValueError(error)


def junction(lib, ending):
    """Prüft die sieben regulären Fortsetzungen nur am gesicherten E311-Material."""
    raw=lib/'02-capture/raw'

    def take(name):
        folder=raw/name
        info=json.loads((folder/'take.json').read_bytes())
        index=json.loads((folder/'index.json').read_bytes())
        check(info['take']==index['take']==name and info['director']['MODE']=='earn' and
              info['assets']=='bots' and info['build']['revision']==PINS['bots'] and
              info['internal'] and not info.get('extra') and info['returncode']==0 and
              info['manifest_sha256']==ending['manifest_sha256'] and
              digest(folder/'take.json')==index['source_sha256'],name)
        return info,(folder/'ereignisse.txt').read_text('utf8')

    previous,events=take('eisern16')
    purchase=re.search(r'^EARN PURCHASE .*?source=(\d+) .*?id=flammenwerfer index=7 paid=([\d.]+) '
                       r'.*?before=([\d.]+) after=([\d.]+) area_before=([\d.]+) area_after=([\d.]+) '
                       r'owned=true selected=true',events,re.M)
    check(purchase and Decimal(purchase[3])-Decimal(purchase[2])==Decimal(purchase[4])
          and Decimal(purchase[2])>0 and purchase[5]==purchase[6],'Bezahlt und ausgewählt')
    seq,area=int(purchase[1]),Decimal(purchase[6])
    start=seq
    chain=[]
    for suffix in ('01','01b','01c','02','03','02b','03b'):
        info,events=take('angerdorf'+suffix)
        check(info['resumed']==previous['take'] and
              info['source_sha256']==previous['checkpoint_sha256'],'Fortsetzung '+suffix)
        first=seq+1
        for line in events.splitlines():
            if line.startswith('BILL '):
                item=line.split()
                amount,total=Decimal(item[5]),Decimal(item[6])
                check(int(item[2])==seq+1 and item[4]=='Some(7)' and amount>0 and
                      abs(area+amount-total)<=Decimal('0.00000001'),'Flächenfolge '+suffix)
                area,seq=total,seq+1
        check(seq>=first,'Keine Buchung '+suffix)
        chain.append(dict(take=info['take'],uebernommen_von=previous['take'],
                          eingang_sha256=info['source_sha256'],ausgang_sha256=info['checkpoint_sha256'],
                          erste_buchung=first,letzte_buchung=seq))
        previous=info
    check(ending['resumed']==previous['take'] and ending['source_sha256']==previous['checkpoint_sha256'],
          'Aufnahmezustand')
    return dict(ab='eisern16',erste_buchung=start+1,letzte_buchung=seq,anzahl=seq-start,
                letzte_flaeche_m2=str(area),abschnitte=chain)


def trace(folder, name, frame):
    """Erfasst nur die für das Motiv benötigten Merkmale. Keine Rohlogs im Paket."""
    raw = folder/'captures'/name
    data = json.loads((raw/'take.json').read_bytes())
    director = data['director']
    check(data['internal'] and data['returncode']==0 and data['frames'] > 0, name)
    bank=data['assets']
    check(bank in PINS and data['build']['revision']==PINS[bank] and data['build']['compatibility'],
          'Aufnahmestand')
    check(director['MODE'] in ('guest','rail') and not data.get('extra') and
          director['HUD']=='off' and director['FPS']==30,'Reguläre Aufnahme')
    check(director['FIRST']<=frame<=director['LAST'] and frame%director['EVERY']==0,'Bildtakt')
    manifest = folder/bank/'forest/asset-manifest.json'
    check(data['manifest_sha256']==digest(manifest) and
          json.loads(manifest.read_bytes())['source_commit']==PINS[bank],'Bank')
    text = (folder/'logs'/(name+'.log')).read_text('utf8',errors='replace')
    info = {'take':name, 'frame':frame, 'fps':director['FPS'], 'lokaler_beleg':'logs/'+name+'.log',
            'aufnahme_sha256':digest(raw/'take.json'),'bank':bank,'asset_manifest_sha256':digest(manifest),
            'quellstand':PINS[bank],'exe_sha256':data['executable_sha256'],'kompatibilitaetsfassung':True,
            'wohnstudie':False, 'modus':director['MODE']}
    if director['MODE']=='guest':
        start = re.search(r'^DUO START role=guest clock=(\d+)',text,re.M)
        marks=[(int(f),cue,world,int(n),mask) for f,cue,world,n,mask in re.findall(
            r'^DUO CHECK role=guest clock=(\d+) cue=(\w+) world=([a-f0-9]+) seq=(\d+) mask=([a-f0-9]+)',
            text,re.M)]
        before=max(row for row in marks if row[0]<=frame)
        after=min(row for row in marks if row[0]>=frame)
        check(start and int(start[1])<frame and before[2:]==after[2:] and after[0]-before[0]<=30,
              'Aufnahme zwischen bestätigten Zuständen')
        check(data['profile']['FIELDBOOK_COMPACT_NETWORK']==1,'Koop-Profil')
        info.update(profil='V12',start=int(start[1]),beide_takte=[before[0],after[0]],
                    welt_praefix=before[2],buchung=before[3],maske_praefix=before[4])
    else:
        record = re.search(rf'^CAMERA RECORD {frame} .*',text,re.M)
        check(record and record[0].split()[4:6]==['true','true'],'Kamerabeleg')
        info.update(kameratakt=int(record[0].split()[3]),buchung=int(record[0].split()[8]))
        if data.get('resumed'):
            earlier=json.loads((raw.parent/data['resumed']/'take.json').read_bytes())
            check(earlier['checkpoint_sha256']==data['source_sha256'],'Fortsetzung')
            info.update(fortsetzung=data['resumed'],spielstand_sha256=data['source_sha256'])
            if name=='spurabend2':
                info['dorfweg']=junction(folder/'Eisplanet-Intern',data)
                check(info['buchung']==info['dorfweg']['letzte_buchung'] and
                      abs(Decimal(record[0].split()[10])-Decimal(info['dorfweg']['letzte_flaeche_m2']))
                      <=Decimal('0.00000001'),'Dreh und gespeicherter Stand')
    return info


def prepare(folder, package):
    config = json.loads(Path(__file__).with_name('layout.json').read_bytes())
    target = package/'quellen'
    sources = {}

    def add(src,local,expected,**meta):
        check(digest(src)==expected, 'Geänderter Stand '+str(src))
        dest = target/local
        dest.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(src,dest)
        check(digest(dest)==expected,'Kopie '+local)
        sources[local] = {'quelle':src.relative_to(folder).as_posix(),'sha256':expected,
                          'bytes':src.stat().st_size,**meta}

    for key,spec in config.items():
        name,frame,hash_value = spec['take'],spec['frame'],spec['sha256']
        check(re.fullmatch(r'[a-z0-9_-]+',name), 'Aufnahme')
        info=trace(folder,name,frame)
        original = folder/'captures'/name/f'f-{frame:07d}.png'
        archive = folder/'Eisplanet-Intern/02-capture/raw'/name
        index = json.loads((archive/'index.json').read_bytes())
        check(index['source_sha256']==digest(archive/'take.json')==info['aufnahme_sha256']
              and index['frames_sha256']==digest(archive/'frames.csv'), 'E311-Archiv')
        with (archive/'frames.csv').open(encoding='utf-8-sig',newline='') as f:
            entries=[r for r in csv.DictReader(f) if int(r['frame'])==frame]
        check(len(entries)==1 and entries[0]['sha256']==hash_value==digest(archive/original.name),
              'E311-Originalbild')
        info.update(archiv='02-capture/raw/'+name+'/'+original.name,build=index['build'],
                    archiv_index_sha256=digest(archive/'index.json'))
        with Image.open(original) as im:
            check(im.size==(1080,1920) and im.mode=='RGB' and im.format=='PNG'
                  and min(ImageStat.Stat(im).stddev[:3])>12, name+' Maß oder Kontrast')
        add(original,'bilder/'+key+'.png',hash_value,**info)
    art=folder/'Eisplanet-Intern/09-key-art'
    info=json.loads((art/'manifest.json').read_bytes())
    check(not info['title_final'] and info['status']=='internal_only','Arbeitstitel')
    hashes={r['path']:r['sha256'] for r in info['files']}
    file='lettering/eisplanet-breit-hell.svg'
    add(art/file,'E318/'+Path(file).name,hashes[file],art='SVG')
    for f in FONTS:
        add(folder/'capture/assets/fonts'/f,'schrift/'+f,digest(folder/'Eisplanet-Intern/02-capture/fonts'/f),
            lizenz='SIL OFL 1.1')
    report={'auftrag':'E316 · Dorfmotiv intern','bildquellen':sources}
    (target/'quellen.json').write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n',
                                       encoding='utf8',newline='\n')
    print(len(sources),'Quellen mit Aufnahme und Archiv abgeglichen.')


if __name__=='__main__':
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('basis',type=Path)
    cli.add_argument('paket',type=Path)
    args=cli.parse_args()
    prepare(args.basis.resolve(),args.paket.resolve())
