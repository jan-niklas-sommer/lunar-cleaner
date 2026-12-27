"""Independently re-detect UI receipt sounds in the retained E155 process recordings.
Run: python docs/review/e155/ui-audio/verify.py (NumPy and Pillow).
Full fresh-capture code: tools/proof_icon_motion.ps1 and tools/assemble_icon_motion_proof.py.
"""
from pathlib import Path
import hashlib,json,wave
import numpy as np
from PIL import Image
d=Path(__file__).resolve().parent
repo=d.parents[3]
def readwav(p):
 with wave.open(str(p),'rb') as f:
  assert f.getsampwidth()==2
  return np.frombuffer(f.readframes(f.getnframes()),'<i2').reshape(-1,f.getnchannels()).astype('float64')/32768,f.getframerate()
for name,wh in [('normal-720',(1280,720)),('reduced-2520',(2520,1080))]:
 case=d/name; report=json.loads((case/'acceptance.json').read_text('utf-8-sig'))
 wav=case/'process.wav'; data,sr=readwav(wav); signal=data.mean(axis=1)
 assert report['files']['recording_sha256']==hashlib.sha256(wav.read_bytes()).hexdigest()
 assert (np.abs(data)>=32767/32768).sum()==0
 assert np.isclose(20*np.log10(abs(data).max()),report['peak_dbfs'],atol=.006)
 for cue in ['purchase','reject']:
  ref,ss=readwav(repo/f'assets/audio/menu/{cue}.wav');ref=ref.mean(axis=1)
  n=max(1,round(len(ref)*sr/ss))
  ref=np.interp(np.arange(n)*len(ref)/n,np.arange(len(ref)),ref);ref-=ref.mean()
  power=1<<(len(signal)+n-2).bit_length()
  corr=np.fft.irfft(np.fft.rfft(signal,power)*np.conj(np.fft.rfft(ref,power)),power)[:len(signal)-n+1]
  cs=np.r_[0.,np.cumsum(signal)];cs2=np.r_[0.,np.cumsum(signal**2)]
  vari=np.maximum(0,(cs2[n:]-cs2[:-n])-(cs[n:]-cs[:-n])**2/n)
  sim=abs(corr)/np.maximum(1e-12,np.linalg.norm(ref)*np.sqrt(vari));sim[vari<.00001]=0
  peaks=[]
  while sim.max()>=.65:
   idx=int(sim.argmax());peaks.append((idx/sr,float(sim[idx])))
   w=round(sr*.35);sim[max(0,idx-w):idx+w+1]=0
  assert len(peaks)==1,(name,cue,peaks)
  documented=report['cue_matches'][cue]
  assert abs(peaks[0][0]-documented['capture_time'])<.002 and abs(peaks[0][1]-documented['similarity'])<.005
  with Image.open(case/(cue+'.png')) as im:im.verify();assert im.size==wh
  print(f'{name} {cue}: one match at {peaks[0][0]:.3f}s (r={peaks[0][1]:.3f})')
 inp=(case/'input.txt').read_text('utf-8-sig'); assert 'PASS:' in inp and 'Buy->Equip steady focus=shop:tool:feuerstock' in inp
 print(f'{name}: unclipped and native dimensions verified.')
