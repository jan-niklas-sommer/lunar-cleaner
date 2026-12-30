"""Verify every delivered 30p frame against the common clean edit plus its declared title area.
Compare all compressed audio packets and the 1:1 timing of the corresponding tracks.
An editorial pass, manual viewing at small size and listening are still required.
"""
from pathlib import Path
import argparse, csv, hashlib, json
from itertools import zip_longest
import av, cv2
import numpy as np
from check import inspect

def read(path):return json.loads(path.read_text(encoding="utf-8"))
def write(path,data):
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(data,ensure_ascii=False,indent=2,allow_nan=False)+"\n",encoding="utf-8")

def packets(file):
    h=hashlib.sha256()
    with av.open(str(file)) as c:
        for p in c.demux(audio=0):
            if p.size:
                h.update(p.size.to_bytes(4,"big"))
                h.update(bytes(p))
    return h.hexdigest()

def luma(file):
    with av.open(str(file)) as c:
        c.streams.video[0].codec_context.thread_count=2
        for n,f in enumerate(c.decode(video=0)):
            assert f.pts*f.time_base*30==n and not f.is_corrupt,(file,n)
            assert f.format.name=="yuv420p"
            p=f.planes[0]
            y=np.frombuffer(p,dtype=np.uint8,count=p.line_size*f.height).reshape(f.height,-1)[:,:f.width]
            yield y

def verify(package,stem,skip=False):
    edit=package/"projekte"/stem
    project=read(edit/"schnitt.json")
    versions=project.get("versions",["clean","de","en"])
    reports=package/"pruefung"
    files={lang:package/"intern"/(stem+"-"+lang+".mp4") for lang in versions}
    n=read(edit/"lineage.json")["frames"]
    facts={}
    failure=[]
    for lang,file in files.items():
        dest=reports/(file.stem+".json")
        if skip and dest.is_file():
            rep=read(dest)
            assert hashlib.file_digest(open(file,"rb"),"sha256").hexdigest()==rep["sha256"]
        else:
            rep=inspect(file,project["profile"])
            write(dest,rep)
        assert rep["video"]["frames"]==n and rep["video"]["fps"]=="30"
        if rep["errors"]:failure.append([lang,rep["errors"]])
        facts[lang]=dict(audio_packets=packets(file),review=rep["review"],tp=rep["audio"]["true_peak_dbtp"],lufs=rep["audio"]["integrated_lufs"])
    assert len({d["audio_packets"] for d in facts.values()})==1
    assert "clean" in files
    editions=[lang for lang in versions if lang!="clean"]
    titles={lang:read(edit/lang/"titel.json") for lang in editions}
    frames=[]
    visible={lang:[0 for _ in titles[lang]] for lang in editions}
    for i,planes in enumerate(zip_longest(luma(files['clean']),*(luma(files[lang]) for lang in editions))):
        assert all(y is not None for y in planes)
        y=planes[0]
        record=[i,float(np.mean(y))]
        for lang,z in zip(editions,planes[1:]):
            d=cv2.absdiff(y,z)
            count=0
            for j,box in enumerate(titles[lang]):
                if not box['start']<=i<box['end']:continue
                l,t,r,b=box['ink']
                a,c,e,f=box['safe']
                assert a<=l<r<=e and c<=t<b<=f
                inside=cv2.countNonZero(cv2.threshold(d[t:b,l:r],28,255,cv2.THRESH_BINARY)[1])
                if inside>800:visible[lang][j]+=1
                count+=inside
                d[max(0,t-24):b+24,max(0,l-24):r+24]=0
            outside=cv2.mean(d)[0]
            if outside>3.5:failure.append([lang,i,"outside title luma MAE",round(outside,4)])
            record+=[count,outside]
        frames.append(record)
    assert len(frames)==n
    for lang in editions:
        for j,box in enumerate(titles[lang]):
            if visible[lang][j]<box['end']-box['start']-8:failure.append([lang,j,"caption missing"])
    columns=["index","clean_mean_luma"]+[field for lang in editions for field in [lang+"_title_px_over28",lang+"_outside_MAE"]]
    with (reports/(stem+"-frames.csv")).open('w',encoding='utf-8',newline="") as stream:
        writer=csv.writer(stream,lineterminator="\n")
        writer.writerow(columns)
        writer.writerows([[round(x,6) if isinstance(x,float) else x for x in line] for line in frames])
    summary=dict(frames=n,versions=facts,byte_identical_sound=True,checked_title_frames=visible,
        max_outside_MAE={k:round(max(line[3+2*j] for line in frames),5) for j,k in enumerate(editions)},findings=failure)
    write(reports/(stem+'-gleichlauf.json'),summary)
    print(stem,n,[(k,f['tp'],f['lufs'],f['review']) for k,f in facts.items()],failure[:3],flush=True)
    return bool(failure)

if __name__=="__main__":
    cv2.setNumThreads(1)
    av.logging.set_level(av.logging.PANIC)
    arg=argparse.ArgumentParser(description=__doc__)
    arg.add_argument("package",type=Path)
    arg.add_argument("stems",nargs="+")
    arg.add_argument("--reuse",action='store_true')
    a=arg.parse_args()
    raise SystemExit(int(any([verify(a.package,s,a.reuse) for s in a.stems])))
