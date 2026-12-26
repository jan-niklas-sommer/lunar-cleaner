#!/usr/bin/env python3
"""E148 actual native screenshot/movie plus process-loopback signal analysis.
Uses captured frame timestamps and real WAV samples, not re-created UI audio.
Requires FFmpeg (provide path), numpy, stdlib; no game changes.
"""
import argparse, csv, datetime as dt, json, pathlib as p, re, statistics, subprocess, wave, hashlib
import numpy as np

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('run', type=p.Path)
parser.add_argument('--ffmpeg', required=True)
parser.add_argument('--assets', type=p.Path, default=p.Path('assets/audio/menu'))
parser.add_argument('--out', type=p.Path, required=True)
a=parser.parse_args()
run=a.run.resolve(); out=a.out.resolve(); out.mkdir(exist_ok=False, parents=True)
ansi=re.compile(r'\x1b\[[0-9;]*m')
lines=ansi.sub('',(run/'run.err').read_text(encoding='utf-8',errors='replace')).splitlines()

def wall(line):
    return dt.datetime.fromisoformat(line.split(' ',1)[0].replace('Z','+00:00')).timestamp()

points=[]; states=[]; events=[]; receipts={}
for line in lines:
    if m:=re.search(r'REVIEW MOTION state frame=(\d+) time=([\d.]+) focus=(.*?) hover=(.*?) scale=([\d.]+) lift=Px\(([-\d.]+)\) layout=([\d.]+)x([\d.]+) center=([\d.-]+),([\d.-]+).*alpha: ([\d.]+)',line):
        frame, time, focus, hover, scale, lift, w,h,x,y,alpha=m.groups()
        states.append(dict(frame=int(frame),time=float(time),focus=focus,hover=hover,scale=float(scale),lift=float(lift),size=(float(w),float(h)),center=(float(x),float(y)),alpha=float(alpha)))
        points.append(wall(line)-float(time))
    if m:=re.search(r'menu-audio cue=(\w+) frame-time=([\d.]+)',line): events.append((m.group(1),float(m.group(2))))
    if m:=re.search(r'REVIEW SHOP receipt seq=(\d+) kind=(.*?) reason=(.*)',line):
        receipts[m.group(1)]=dict(kind=m.group(2),reason=m.group(3))
assert states and events and len(receipts)==2, 'missing authority/motion/audio telemetry'
assert sum(c=='reject' for c,_ in events)==1 and sum(c=='purchase' for c,_ in events)==1, events
assert len(set(tuple(s['size']) for s in states if s['size'][0]>1))==1, 'Icon computed size changed'
origin=statistics.median(points)
ready=dict(row.split('=',1) for row in (run/'audio.ready').read_text().splitlines())
start=float(ready['start_unix_ms'])/1000
with wave.open(str(run/'loopback.wav'),'rb') as wav:
    n=wav.getnframes(); rate=wav.getframerate(); channels=wav.getnchannels(); assert wav.getsampwidth()==2
    raw=np.frombuffer(wav.readframes(n),dtype='<i2').reshape(-1,channels).astype(np.float64)/32768
actual=raw.mean(axis=1)
assert np.max(np.abs(actual))>0.0001, 'Silent actual loopback'
frames=[]
for image in sorted((run/'sequence').glob('frame-*-ms-*.png')):
    t=int(image.stem.split('-')[-1])/1000
    if origin+t>=start and origin+t<start+n/rate: frames.append((t,image))
assert len(frames)>40, 'too few measured native frames'
first,last=frames[0][0], frames[-1][0]
duration=last-first+ min(0.035,max(0., start+n/rate-(origin+last)))
with (out/'native.ffconcat').open('w',encoding='utf-8') as f:
    f.write('ffconcat version 1.0\n')
    for i,(t,image) in enumerate(frames):
        length=(frames[i+1][0]-t) if i+1<len(frames) else duration-(t-first)
        f.write(f"file '{image.as_posix()}'\nduration {max(length,0.001):.6f}\n")
    f.write(f"file '{frames[-1][1].as_posix()}'\n")
# Preserve measured native mix gain. Match WAV timeline to UTC-aligned real frames.
seek=origin+first-start
subprocess.run([a.ffmpeg,'-hide_banner','-loglevel','error','-n','-safe','0','-f','concat','-i',str(out/'native.ffconcat'),'-ss',f'{seek:.6f}','-i',str(run/'loopback.wav'),'-t',f'{duration:.6f}','-vf','fps=30,format=yuv420p','-c:v','libx264','-preset','fast','-crf','20','-c:a','aac','-b:a','128k','-movflags','+faststart',str(out/'native.mp4')],check=True)
# Match native playback waveforms to exact authored UI source recordings, within
# 200ms of the logged dispatch; amplitude normalized only for matching, never output.
def cue_ref(c):
    with wave.open(str(a.assets/f'{c}.wav'),'rb') as f:
        src=np.frombuffer(f.readframes(f.getnframes()),dtype='<i2').reshape(-1,f.getnchannels()).mean(axis=1).astype(np.float64)/32768
        n=max(1,round(len(src)*rate/f.getframerate()))
    return np.interp(np.arange(n)*len(src)/n,np.arange(len(src)),src)
matched=[]
for c,t in events:
    expected=origin+t-start
    if expected < -0.02 or expected > n/rate: continue
    ref=cue_ref(c); ref-=ref.mean()
    lo=max(0,round((expected-.04)*rate)); hi=min(n,round((expected+.23)*rate)+len(ref))
    signal=actual[lo:hi]
    if len(signal)<len(ref): continue
    # FFT correlation with real loopback, not quadratic convolution.
    length=1<<(len(signal)+len(ref)-2).bit_length()
    xcorr=np.fft.irfft(np.fft.rfft(signal,length)*np.conj(np.fft.rfft(ref,length)),length)[:len(signal)-len(ref)+1]
    position=int(np.argmax(np.abs(xcorr)))
    observed=signal[position:position+len(ref)]; observed_centered=observed-observed.mean()
    similarity=float(abs(np.dot(observed_centered,ref))/max(1e-12,np.linalg.norm(ref)*np.linalg.norm(observed_centered)))
    matched.append(dict(cue=c,dispatch_time=t,capture_time=(lo+position)/rate,offset_ms=round(((lo+position)/rate-expected)*1000,2),similarity=round(similarity,3),peak_dbfs=round(20*np.log10(max(1e-12,np.max(np.abs(observed)))),2),rms_dbfs=round(20*np.log10(max(1e-12,np.sqrt(np.mean(observed**2)))),2)))
# Independent whole-recording detection of receipt signatures. Normalize by each
# captured window's variance to reject coincidental high amplitude impulses.
unique_receipts={}
for c in ['reject','purchase']:
    ref=cue_ref(c); ref-=ref.mean(); count=len(ref)
    width=1<<(len(actual)+count-2).bit_length()
    corr=np.fft.irfft(np.fft.rfft(actual,width)*np.conj(np.fft.rfft(ref,width)),width)[:len(actual)-count+1]
    sums=np.r_[0.,np.cumsum(actual)]; squares=np.r_[0.,np.cumsum(actual**2)]
    win_sums=sums[count:]-sums[:-count]; win_squares=squares[count:]-squares[:-count]
    var=np.maximum(0.,win_squares-win_sums**2/count)
    sim=np.abs(corr)/np.maximum(1e-12,np.linalg.norm(ref)*np.sqrt(var))
    sim[var < 0.00001]=0.
    candidates=[]
    while np.max(sim)>=0.65:
        idx=int(np.argmax(sim)); candidates.append(dict(time_s=round(idx/rate,5),similarity=round(float(sim[idx]),4)))
        # Do not count neighbouring peaks of one resonant transient as repeats.
        guard=round(rate*0.35); sim[max(0,idx-guard):idx+guard+1]=0.
    unique_receipts[c]=candidates
summary=dict(native_frames=len(frames),duration_s=round(duration,3),video_audio_start_offset_s=round(seek,3),wav_samples=n,wav_channels=channels,wav_samplerate=rate,wav_peak_dbfs=round(20*np.log10(np.max(np.abs(raw))),2),wav_rms_dbfs=round(20*np.log10(np.sqrt(np.mean(raw**2))),2),unique_receipt_waveforms=unique_receipts,zero_clip=int(np.sum(np.abs(raw)>=32767/32768)),distinct_computed_sizes=sorted(set(tuple(s['size']) for s in states)),scale_min=min(s['scale'] for s in states),scale_max=max(s['scale'] for s in states),lift_min=min(s['lift'] for s in states),lift_max=max(s['lift'] for s in states),receipt=receipts,audio_events=events,playback_matches=matched,source_sha256={c:hashlib.sha256((a.assets/f'{c}.wav').read_bytes()).hexdigest() for c in set(c for c,_ in events)})
(out/'metrics.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False),encoding='utf-8')
with (out/'motion.csv').open('w',encoding='utf-8',newline='') as f:
    writer=csv.writer(f); writer.writerow(['frame','time','focus','hover','scale','lift','w','h','x','y','alpha'])
    for s in states: writer.writerow([s['frame'],s['time'],s['focus'],s['hover'],s['scale'],s['lift'],*s['size'],*s['center'],s['alpha']])
print(json.dumps(summary,indent=2,ensure_ascii=False))
