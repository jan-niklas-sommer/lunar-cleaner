"""Verify every silent reference pair against the archived host and guest and their start marks."""
import argparse, csv, hashlib, json, re
from fractions import Fraction
from pathlib import Path
import av, cv2, numpy as np

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def lane(folder):
    events=(folder/'ereignisse.txt').read_text(encoding="utf-8")
    mark,=re.findall(r'^CAMERA SLATE (\d+)$',events,re.M)
    with (folder/'frames.csv').open(encoding='utf-8',newline='') as f:
        ids={int(r['frame']):r['sha256'] for r in csv.DictReader(f)}
    return folder,int(mark),ids

def picture(lane,n,size):
    folder,zero,ids=lane
    p=folder/f'f-{zero+n:07d}.png'
    data=p.read_bytes()
    assert hashlib.sha256(data).hexdigest()==ids[zero+n],p.name
    bgr=cv2.imdecode(np.frombuffer(data,np.uint8),cv2.IMREAD_COLOR)
    assert bgr.shape==(2*size[1],2*size[0],3)
    return cv2.resize(bgr,size,interpolation=cv2.INTER_AREA)

def check(root,take):
    raw=root/'02-capture/raw'
    a,b=[lane(raw/(take+'-'+role)) for role in ('host','guest')]
    proof=Path(__file__).resolve().parent.parent/'02-capture/check'/('duo-'+take+'.json')
    details=json.loads(proof.read_text(encoding="utf-8"))
    assert details["world_mask_sequence_area_and_crossed_positions_match"]==8
    for role,zero in [('host',a[1]),('guest',b[1])]:
        assert details['shared'][0][role+'_frame']==zero
    wide=take=='zwei11'
    clip=root/'05-short-coop/beleg'/(take+'.mp4')
    size=(960,540) if wide else (540,960)
    maximum=0.
    with av.open(str(clip)) as container:
        assert not container.streams.audio and len(container.streams.video)==1
        for index,frame in enumerate(container.decode(video=0)):
            assert frame.pts*frame.time_base==Fraction(index,30)
            source=np.concatenate([picture(lane,index-20,size) for lane in (a,b)],axis=0 if wide else 1)
            compressed=frame.to_ndarray(format='bgr24')
            diff=cv2.mean(cv2.absdiff(compressed,source))
            maximum=max(maximum, sum(diff[:3])/3)
        assert index==970 and maximum<6,(take,index,maximum)
    print(take,index+1,round(maximum,4),flush=True)
    return dict(take=take,bytes=clip.stat().st_size,sha256=sha(clip),frames=index+1,fps=30,
                horizontal=not wide,first_host=a[1]-20,first_guest=b[1]-20,
                last_host=a[1]+950,last_guest=b[1]+950,maximum_mean_bgr_error=round(maximum,5),
                world=details['world_sha256'],state_report=sha(proof))

if __name__=='__main__':
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('root',type=Path)
    args.add_argument('report',type=Path)
    opt=args.parse_args()
    cv2.setNumThreads(1)
    result=[check(opt.root,'zwei'+i) for i in ('08','09','10','11')]
    opt.report.write_text(json.dumps(result,indent=2,allow_nan=False)+'\n',encoding='utf-8')
