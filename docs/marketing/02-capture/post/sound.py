"""Non-destructive multitrack edit. One picture frame = 1600 samples, no network input."""
from __future__ import annotations
from pathlib import Path
import hashlib, json, math, os, re, shutil, subprocess
from functools import lru_cache

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly, butter, sosfilt

FPS, SR = 30, 48_000
TICK = SR//FPS
FF = os.environ.get('FFMPEG') or shutil.which('ffmpeg') or 'E:/Studio/tools/ffmpeg.exe'

def digest(path):
    with open(path,'rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()

def write(path, data):
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(data,ensure_ascii=False,indent=2,allow_nan=False)+'\n',encoding='utf-8')

def ff(*args, capture=False):
    a=[FF,'-hide_banner','-nostdin','-y','-loglevel','info' if capture else 'error', *map(str,args)]
    r=subprocess.run(a,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    log=r.stderr.decode('utf-8','replace')
    if r.returncode: raise RuntimeError(log[-2500:]+'\n'+' '.join(a)[-1000:])
    return log

def measure(wav):
    text=ff('-i',wav,'-vn','-af','loudnorm=I=-14.2:TP=-1.85:LRA=8:print_format=json','-f','null','-',capture=True)
    data=json.loads(text[text.rfind('{'):text.rfind('}')+1])
    return {k:float(v) if k!='normalization_type' else v for k,v in data.items()}

@lru_cache(maxsize=42)
def wave(path,speed):
    x,hz=sf.read(path,dtype='float32',always_2d=True)
    assert 1<=x.shape[1]<=2 and .7<=speed<=1.35
    hz=int(round(hz*speed))
    if hz!=SR:
        d=math.gcd(SR,hz)
        x=resample_poly(x,SR//d,hz//d,axis=0).astype(np.float32)
    # Close footfalls and the sharp upper edge of the tool recordings are intentionally
    # filtered in the editorial mix. Original stems in assets/ remain unmodified.
    band={'step_ice':(180,4200),'step_ground':(135,4800),'atem':(80,6500),'ice_hiss':(330,6400)}.get(path.stem)
    if band:
        x=sosfilt(butter(2,band,btype='bandpass',fs=SR,output='sos'),x,axis=0).astype(np.float32)
    if path.stem=='glut':
        # The pine cracks have up to 37 dB more crest than the continuous bed.
        # Tame each peak on both channels together in a short look-ahead window.
        from scipy.ndimage import maximum_filter1d
        track=np.max(np.abs(x),axis=1)
        env=maximum_filter1d(track,round(.063*SR))
        gain=np.minimum(1.,(.0011/np.maximum(env,.0011))**.94)
        scale=np.interp(np.arange(len(gain)),np.arange(0,len(gain),120),gain[::120])
        x*=scale[:,None]
        x=sosfilt(butter(2,(96,6300),btype='bandpass',fs=SR,output='sos'),x,axis=0).astype(np.float32)
    return x

def loop(x,n,fade=.065):
    """Equal-power splice for the actual recorded loop, preserve original pitch."""
    if len(x)>=n: return x[:n].copy()
    ov=min(int(SR*fade),len(x)//4)
    t=np.linspace(0,np.pi/2,ov)[:,None]
    while len(x)<n:
        x=np.concatenate([x[:-ov],x[-ov:]*np.cos(t)+x[:ov]*np.sin(t),x[ov:]],axis=0).astype('float32')
    return x[:n].copy()

def level(peak, ceiling):
    """Linked stereo reduction in dB. Nothing nonlinear is applied to individual samples."""
    from scipy.ndimage import maximum_filter1d, uniform_filter1d
    from scipy.signal import lfilter
    # Soft 2 dB knee ending 1 dB above the threshold.
    excess = 20*np.log10(np.maximum(peak, 1.e-10) / ceiling)
    demand = np.where(excess >= 1., excess, np.square(np.maximum(excess+1., 0.))*.25)
    # A common envelope covers both channels. Its 17 ms plateau around a peak is
    # wider than the smoothing kernel, so no sample can exceed the requested cap.
    held = maximum_filter1d(demand, 2*round(.0085*SR)+1, mode="nearest")
    # Slow release from close notes. An isolated transient returns to the original
    # level quickly. Two short boxes produce a smooth S-shaped attack and release.
    coef = 1.-math.exp(-1./(.037*SR))
    after = lfilter([coef],[1.,coef-1.],held)
    after = np.maximum(held, after)
    after = uniform_filter1d(after, round(.006*SR)+1,mode="nearest")
    after = uniform_filter1d(after, round(.006*SR)+1,mode="nearest")
    assert np.min(after-demand)>-2.e-4
    return np.power(10.,-.05*np.maximum(0.,after)).astype('float32')


def session(root, out, length, events, mastering="soft"):
    assert mastering in ("soft", "lookahead")
    library=root/'02-capture/audio/assets'
    stems=out/'stems'
    stems.mkdir(parents=True,exist_ok=True)
    bank={p.stem:p for p in library.rglob('*.wav')}
    bank['weg-im-schnee']=root/'08-trailers/music/weg-im-schnee.wav'
    bank['zwei-schritte']=root/'05-short-coop/music/zwei-schritte.wav'
    bank['schneesaum']=root/'03-short-thaw/music/schneesaum.wav'
    bank['gruss']=root/'08-trailers/music/gruss.wav'
    bank['draht']=root/'06-short-automation/music/draht.wav'
    bank['klopf']=root/'08-trailers/geraeusche/klopf.wav'
    bank['tatze']=root/'03-short-thaw/music/tatze.wav'
    bank['feierabend']=root/'04-short-incremental/music/feierabend.wav'
    bank['fahrtwind']=root/'04-short-incremental/music/fahrtwind.wav'
    bank['werkbank']=root/'04-short-incremental/music/werkbank.wav'
    bank['glut']=root/'07-shorts-cozy/geraeusche/glut.wav'
    bank['koerbchen']=root/'07-shorts-cozy/music/koerbchen.wav'
    bank['ufer']=root/'07-shorts-cozy/music/ufer.wav'
    bank['fenster']=root/'07-shorts-cozy/music/fenster.wav'
    size=int(length)*TICK
    sub={}
    marks=[]
    for item in events:
        # [start frame, asset, target RMS dBFS, duration frames or 0, pan, pitch, fade-in s, fade-out s, offset s, bus]
        at,name,db,*options=item
        assert name in bank, name
        file=bank[name]
        assert len(options)<=8
        duration,pan,speed,enter,leave,start,bus,ramp=options+[0,0.,1.,.003,.015,0.,'foley',[]][len(options):]
        assert -1<=pan<=1 and -65<=db<=-8 and bus in ('atmo','foley','score','werkzeug','schritte','buch')
        a=int(round(at*TICK))
        assert 0<=a<size
        sound=wave(file,speed)
        y=sound[round(SR*start):]
        n=min(size-a,round(TICK*duration) if duration else len(y))
        assert n and len(y)
        if bus=='score' and n>len(y)+SR//8:raise ValueError('music selection exceeds take')
        x=loop(y,n, .37 if bus=='atmo' else .034) if bus!='score' else np.pad(y[:n],((0,max(0,n-len(y))),(0,0)))
        power=np.sqrt(np.mean(np.square(x,dtype='float64')))
        factor=10**(db*.05)/power
        x=x*np.array([[math.sqrt(1.-pan),math.sqrt(1.+pan)]],dtype='float32')*float(factor)
        ne,nl=min(n//2,round(enter*SR)),min(n//2,round(leave*SR))
        if ne: x[:ne]*=np.sin(np.linspace(0,np.pi/2,ne))[:,None]**2
        if nl: x[-nl:]*=np.cos(np.linspace(0,np.pi/2,nl))[:,None]**2
        if ramp:
            assert all(0<=f<=n/TICK and -45.<=db<=9. for f,db in ramp)
            assert all(k[0]<v[0] for k,v in zip(ramp,ramp[1:]))
            when,levels=zip(*ramp)
            x*=10**(.05*np.interp(np.arange(n)/TICK,when,levels))[:,None]
        if bus not in sub: sub[bus]=np.zeros((size,2),dtype=np.float32)
        sub[bus][a:a+n]+=x
        marks.append(dict(source=file.relative_to(root).as_posix(),sha256=digest(file),sample=a,count=n,
            input_offset_s=start,speed=speed,gain_db=round(20*math.log10(factor),5),pan=pan,fade_in=ne,fade_out=nl,bus=bus,ramp_db_per_frame=ramp))
    mix=sum(sub.values())
    assert len(mix)==size and np.isfinite(mix).all()
    # Float buses pre master. Their sample-exact sum remains fully editable.
    for bus,x in sub.items():sf.write(stems/(bus+'.wav'),x,SR,subtype='FLOAT')
    pre=out/'premix.wav'
    sf.write(pre,mix,SR,subtype='FLOAT')
    master=out/'master.wav'
    # Transparent soft peak control ahead of the actual integrated meter. Keep the
    # floor of the game air and the quieter passages instead of normalising phrases.
    m0=measure(pre)
    target=10**((-14.2-m0['input_i'])/20)
    cap=10**((-2.08 if mastering=="lookahead" else -2.66)/20)
    for count in range(5):
        peak=np.max(abs(mix),axis=1,keepdims=True)*target
        if mastering=="lookahead":
            comp=level(peak[:,0],cap)[:,None]
        else:
            onset=cap*.67
            f=np.maximum(peak-onset,0)/(cap-onset)
            comp=np.minimum(1.,(onset+(cap-onset)*np.tanh(f))/np.maximum(peak,1.e-10))
        result=target*mix*comp
        sf.write(master,result,SR,subtype='PCM_24')
        m1=measure(master)
        probe=out/'aac-test.m4a'
        ff('-i',master,'-c:a','aac','-b:a','288k','-ac','2','-ar','48000',probe)
        aac=measure(probe)
        probe.unlink()
        if m1['input_tp']>-1.75 or aac['input_tp']>-1.46:cap*=.87
        elif abs(m1['input_i']+14.2)<.18:break
        target*=10**((-14.2-m1['input_i'])*.05)
    if aac['input_tp']>-1.1 or abs(m1['input_i']+14.2)>.65 or m1['input_tp']>-1.24:raise ValueError(m1)
    write(out/'session.json',dict(sample_rate=SR,samples=size,frames=length,events=marks,
        buses=sorted(sub),premix=m0,master=m1,test_aac=aac,master_gain=target,limiter=cap,
        **(dict(processor=mastering,peak_reduction_db=round(float(-20*np.log10(comp.min())),3),
                gain_reduced=round(float(np.mean(comp<.9999)),6)) if mastering=="lookahead" else
                dict(softened=round(float(np.mean(comp<.9999)),6))),sha256=digest(master)))
    return master
