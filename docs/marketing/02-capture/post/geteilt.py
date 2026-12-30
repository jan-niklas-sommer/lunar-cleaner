"""Synchronous diptych for real V12 clean feeds. Lettering is added only in the edit."""
from pathlib import Path
import tempfile
import json
from sound import ff,write,digest

def prepare(data,files,raw,temp,folder):
    offset=0
    proof=[]
    for i,cut in enumerate(data['cuts']):
        take,first,length,*rest=cut
        if str(i) not in data.get('splits',{}):
            offset+=length
            continue
        other,start,y1,y2,*orient=data['splits'][str(i)]
        side=orient==['side']
        wide=orient==['wide']
        assert not orient or side or wide
        limit=540 if side else 960
        assert not rest and 0<=y1<=limit and 0<=y2<=limit
        pair,role=take.split('-')
        assert pair.startswith('zwei') and pair[4:].isdigit() and other==pair+('-guest' if role=='host' else '-host')
        target=temp/f"paar-{i}"
        target.mkdir()
        sources=[]
        args=[]
        timing=[]
        for t,k in [(take,first),(other,start)]:
            inf=raw/t/'take.json'
            m=json.loads(inf.read_text(encoding="utf-8"))
            d=m["director"]
            assert m["returncode"]==0 and m["profile"]['FIELDBOOK_COMPACT_NETWORK']==1
            wh=[1920,1080] if wide else [1080,1920]
            assert [d['WIDTH'],d['HEIGHT']]==wh==data['size']
            assert d['FPS']==30 and d['HUD']=='off' and d['EVERY']==1
            if wide:
                events=(raw/t/'ereignisse.txt').read_text(encoding="utf-8").splitlines()
                clock,=[int(l.split("clock=")[1].split()[0]) for l in events if l.startswith('DUO START ')]
                assert all(int(l.split()[-1])==clock for l in events if l.startswith('CAMERA SLATE '))
                timing.append(k-clock)
            assert m['take']==t and m["internal"] and k>=d["FIRST"]
            args+=["-threads",2,"-framerate",30,"-start_number",k,"-start_number_range",1,"-i",raw/t/"f-%07d.png"]
            assert all((raw/t/f'f-{n:07d}.png').is_file() for n in range(k,k+length))
            sources.append(dict(take=t,start=k,frames=length,take_json_sha256=digest(inf)))
        fx=(f"[0:v]format=rgb24,crop=1080:960:0:{y1}[a];[1:v]format=rgb24,crop=1080:960:0:{y2}[b];"
            "[a][b]vstack=2:shortest=1,drawbox=x=0:y=950:w=1080:h=20:color=0x10363b:t=fill,"
            "drawbox=x=0:y=957:w=1080:h=6:color=0xf5b26f:t=fill[v]")
        if side:
            fx=(f"[0:v]format=rgb24,crop=540:1920:{y1}:0[a];[1:v]format=rgb24,crop=540:1920:{y2}:0[b];"
                "[a][b]hstack=2:shortest=1,drawbox=x=533:y=0:w=14:h=1920:color=0x10363b:t=fill,"
                "drawbox=x=538:y=0:w=4:h=1920:color=0xf5b26f:t=fill[v]")
        if wide:
            assert timing[0]==timing[1],timing
            fx=(f"[0:v]format=rgb24,crop=960:1080:{y1}:0[a];[1:v]format=rgb24,crop=960:1080:{y2}:0[b];"
                "[a][b]hstack=2:shortest=1,drawbox=x=953:y=0:w=14:h=1080:color=0x10363b:t=fill,"
                "drawbox=x=958:y=0:w=4:h=1080:color=0xf5b26f:t=fill[v]")
        ff(*args,"-filter_complex_threads","3","-filter_complex",fx,"-map","[v]","-frames:v",length,
           "-compression_level",2,"-threads",3,"-start_number",0,target/"f-%07d.png")
        files[offset:offset+length]=[target/f"f-{n:07d}.png" for n in range(length)]
        proof.append(dict(timeline_frame=offset,sources=sources,orientation="wide" if wide else "side" if side else "top",origin1=y1,origin2=y2,filter=fx))
        offset+=length
    if proof:write(folder/'gegenblick.json',proof)
    return files
