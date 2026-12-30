"""Freeze private *film* takes. Explicit allow list, no game logs or network saves.
Run from the media workroom (the folder containing captures/ and Eisplanet-Intern/).
By default each raw PNG gets a separate directory entry on the same volume.
"""
from pathlib import Path
import argparse, csv, hashlib, json, os, re, shutil, struct

def h(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()

def read(p):return json.loads(p.read_text(encoding="utf-8"))
def json_write(p,data):
    p.parent.mkdir(parents=True,exist_ok=True)
    p.write_text(json.dumps(data,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8')

def file(src,dst,link=False):
    if src.is_symlink() or not src.is_file():raise ValueError(src)
    dst.parent.mkdir(exist_ok=True,parents=True)
    if not dst.exists():
        if link:
            try:os.link(src,dst)
            except OSError:shutil.copyfile(src,dst)
        else:shutil.copyfile(src,dst)
    if dst.is_symlink():raise ValueError(dst)
    sha=h(src)
    if not dst.samefile(src) and h(dst)!=sha:raise ValueError('different earlier copy: '+str(dst))
    return sha

def load_builds(out):
    index={}
    for bank in ('wald','home','bots','v17','v19','source-baseline','frost19','frostwald'):
        source=Path(bank)/'forest/asset-manifest.json'
        if source.exists():
            file(source,out/'banken'/bank/source.name)
    for p in (out/'build').glob('*/film-build.json'):
        info=read(p)
        key=p.parent.name
        for rel,sha in info['director'].items():assert h(p.parent/rel)==sha,rel
        probe=Path('probes')/(key+'.exe')
        if probe.exists():
            index[h(probe)]=key
    for extra in ('pilot',):
        probe=Path('probes')/(extra+'.exe')
        if probe.exists():index[h(probe)]=extra
    return index

def safe(text):
    if re.search(r'(?i)C:[\\/]|\.forest-join|(?:\b\d{1,3}\.){3}\d{1,3}\b|https?://|CHATGPT_|INVITE=|pass(word|phrase)=',text):
        raise ValueError('unsafe text')
    return text

def notes(src,out,slug,director):
    # Only signed-off, structured decimal readbacks. No unfiltered log enters the delivery.
    keep=('CAT STUDY ','CAMERA MARK ','EARN BEGIN ','EARN STATE ','EARN OPEN ','EARN REVIEW ','EARN ORDER ',
          'EARN PURCHASE ','EARN INDUSTRY_PAID ','EARN COMMAND ','EARN ROBOT ','EARN ROBOT_BEGIN ','EARN ROBOT_HOLD ',
          'EARN VEHICLE_ORDER ','EARN VEHICLE ','EARN DRIVE ','EARN VEHICLE_HOLD ','EARN PARKED ',
          'EARN TOUR_START ','EARN TOUR_POSE ','EARN TOUR_KEYS ','EARN TOUR_END ',
          'EARN HOLD ','EARN ROAD clock=','EARN SINGLE_WORKING ','EARN TWO_SMALL_WORKING ',
          'EARN VILLAGE_WALK ','EARN VILLAGE_WORK ','EARN BOTH_WORKING ',
          'TRAUFE HIT ','TRAUFE LIVE ','BILL ','DUO START ','CAMERA SLATE ')
    if director.get('MODE')=='robots':
        keep+=('EARN NEAR_STAND ','EARN NEAR_LOOK ','EARN YARD ','EARN SIGHT ','EARN SURVEY ','EARN PAD_CHECK ','EARN SEARCH ',
               'EARN SEARCH_STAND ','EARN SEARCH_BOUNDS ','EARN SITE_REJECT ')
    if str(director.get('DUO_FIRESTEEL'))=='1':
        assert director['MODE'] in ('host','guest')
        keep+=('DUO PROFILE ','DUO PLAN ','DUO TAKE ','DUO CHECK ','DUO WORKBENCH ',
               'DUO REVIEW ','DUO ORDER ','DUO PURCHASE ','DUO RIG ','DUO END ','CAMERA RECORD ')
    evidence=[]
    with src.open(encoding='utf-8',errors='replace') as f:
        for line in f:
            if line.startswith(('CAMERA BLOCK ','EARN BLOCK ','DUO BLOCK ','CAT BLOCK ','EARN TOUR_STOP ')):
                raise ValueError('capture was stopped by validation: '+slug)
            if line.startswith(keep):
                evidence.append(safe(line.rstrip()))
    if evidence:(out/'ereignisse.txt').write_text('\n'.join(evidence)+'\n',encoding='utf-8')
    return len(evidence)

def pack(slug,out,builds,copy):
    assert re.fullmatch('[a-z0-9][a-z0-9_-]{1,60}',slug)
    src=Path('captures')/slug
    dst=out/'raw'/slug
    inf=src/'take.json'
    facts=read(inf)
    safe(inf.read_text(encoding='utf-8'))
    assert facts['internal'] and facts['returncode']==0 and facts['take']==slug
    director=facts['director']
    machine=builds[facts['executable_sha256']]
    if machine!='pilot':assert facts['build']==read(out/'build'/machine/'film-build.json'),machine
    assert facts['manifest_sha256']==h(out/'banken'/facts['assets']/'asset-manifest.json')
    dst.mkdir(parents=True,exist_ok=True)
    events=notes(Path('logs')/(slug+'.log'),dst,slug,director)
    file(inf,dst/inf.name)
    for script in ('rail.tsv','controls.tsv'):
        if (src/script).exists():
            safe((src/script).read_text(encoding='utf-8'))
            file(src/script,dst/script)
    frames=sorted(src.glob('f-???????.png'))
    assert len(frames)==facts['frames'],slug
    if not frames:raise ValueError('empty: '+slug)
    hashes=dst/'frames.csv'
    with hashes.open('w',encoding='utf-8',newline='') as f:
        c=csv.writer(f,lineterminator='\n')
        c.writerow(['frame','bytes','sha256'])
        for p in frames:
            with p.open('rb') as stream:
                header=stream.read(24)
            assert header[:8]==b'\x89PNG\r\n\x1a\n' and struct.unpack('>II',header[16:])==(director['WIDTH'],director['HEIGHT'])
            c.writerow([int(p.stem[2:]),p.stat().st_size,file(p,dst/p.name,not copy)])
    summary=dict(take=slug,build=machine,first=frames[0].name,last=frames[-1].name,
                 images=len(frames),event_lines=events,source_sha256=h(inf),frames_sha256=h(hashes))
    json_write(dst/'index.json',summary)
    print(slug,machine,len(frames),events,flush=True)
    return facts

def checkpoint(slug,out):
    info=read(out/'raw'/slug/'take.json')
    assert info['director']['MODE'] not in ('host','guest') and not info['extra']
    assert info.get('checkpoint_sha256') and info.get('source_sha256')!=info['checkpoint_sha256']
    sub='world.forest-globe-compact'+('-extended' if info['assets'] in ('bots','frost19') else '')+'-checkpoint'
    src=Path.home()/'.eisplanet-film/private'/slug/sub
    assert h(src)==info['checkpoint_sha256']
    file(src,out/'solo'/slug/sub)

if __name__=='__main__':
    q=argparse.ArgumentParser(description=__doc__)
    q.add_argument('takes',nargs='*')
    q.add_argument('--solo',nargs='*',default=[])
    q.add_argument('--copy',action='store_true',help='Independent PNG copies even on the same disk')
    q.add_argument('--output',type=Path,default=Path('Eisplanet-Intern/02-capture'))
    args=q.parse_args()
    idx=load_builds(args.output)
    for slug in args.takes:pack(slug,args.output,idx,args.copy)
    for slug in args.solo:checkpoint(slug,args.output)
