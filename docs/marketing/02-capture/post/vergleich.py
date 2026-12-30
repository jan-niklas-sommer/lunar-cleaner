"""Two real tool passes, same camera, scale and controls. Never crop an in-game HUD."""
from __future__ import annotations
import hashlib, json, re
from sound import ff,write,digest


def mat(raw, slug):
    assert re.fullmatch('[a-z0-9][a-z0-9_-]*',slug)
    folder=raw/slug
    facts=json.loads((folder/'take.json').read_text(encoding='utf-8'))
    cam=facts['director']
    assert facts['internal'] and not facts['returncode'] and facts['take']==slug
    assert (cam['FPS'],cam['EVERY'],cam['WIDTH'],cam['HEIGHT'],cam['HUD'])==(30,1,1080,1920,'off')
    assert cam['MODE']=='rail' and facts['profile']['FIELDBOOK_INDUSTRY']==1
    return facts,folder


def prepare(p, files, raw, temp, folder):
    if not p.get('comparisons'): return files
    assert p['size']==[1080,1920]
    offset=0
    proof=[]
    for j,(left,frame,n,*tail) in enumerate(p['cuts']):
        if str(j) in p['comparisons']:
            right,x1,x2,split=p['comparisons'][str(j)]
            assert str(j) not in p.get('splits',{}) and not tail
            assert 240<=split<=840 and 0<=x1<=1080-split and 0<=x2<=split
            dest=temp/f'gleich-{j}'
            dest.mkdir()
            a,ap=mat(raw,left)
            b,bp=mat(raw,right)
            for key in ('executable_sha256','manifest_sha256','profile','request'):
                assert a[key]==b[key],key
            common={t:digest(ap/t) for t in ('controls.tsv','rail.tsv')}
            assert all(digest(bp/t)==d for t,d in common.items())
            args=[]
            parts=[]
            for take,facts,directory,origin in ((left,a,ap,x1),(right,b,bp,x2)):
                h=hashlib.sha256()
                for i in range(frame,frame+n):
                    h.update(bytes.fromhex(digest(directory/f'f-{i:07d}.png')))
                parts.append(dict(take=take,start=frame,frames=n,original_x=origin,
                    sequence_sha256=h.hexdigest(),original_sha256=digest(directory/'take.json'),
                    resumed=facts['resumed'],checkpoint_sha256=facts['source_sha256']))
                args+=['-threads',2,'-framerate',30,'-start_number',frame,'-start_number_range',1,
                       '-i',directory/'f-%07d.png']
            fx=(f'[0:v]format=rgb24,crop={split}:1920:{x1}:0[a];'
                f'[1:v]format=rgb24,crop={1080-split}:1920:{x2}:0[b];'
                f'[a][b]hstack=2:shortest=1,drawbox=x={split-6}:y=0:w=12:h=1920:color=0x10363b:t=fill,'
                f'drawbox=x={split-2}:y=0:w=4:h=1920:color=0xf5b26f:t=fill[v]')
            ff(*args,'-filter_complex_threads',3,'-filter_complex',fx,'-map','[v]','-frames:v',n,
               '-compression_level',2,'-threads',3,'-start_number',0,dest/'f-%07d.png')
            files[offset:offset+n]=[dest/f'f-{i:07d}.png' for i in range(n)]
            proof.append(dict(timeline_frame=offset,sources=parts,common_sha256=common,
               boundary=split,scale=1,filter=fx))
        offset+=n
    assert len(proof)==len(p['comparisons'])
    write(folder/'vergleich.json',proof)
    return files
