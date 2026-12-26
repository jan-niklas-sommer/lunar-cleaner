"""Validate the original PCM engine effects without pretending to perform human listening."""
import array, json, math, sys, wave
from pathlib import Path
root=Path(__file__).resolve().parents[2]
files=sorted((root/'assets/audio/engines').rglob('*.wav'))
assert len(files)==56, f'expected 56 assets, found {len(files)}'
seams=[]; peaks=[]; summaries={}
for f in files:
    m=json.loads(f.with_suffix('.wav.json').read_text(encoding='utf-8'))
    with wave.open(str(f),'rb') as wav:
        assert (wav.getnchannels(),wav.getsampwidth(),wav.getframerate())==(1,2,48000)
        n=wav.getnframes(); samples=array.array('h',wav.readframes(n))
        if sys.byteorder!='little': samples.byteswap()
    assert n==m['loop_end_frame'] and m['loop_start_frame']==0
    peak=max(abs(s) for s in samples)/32768
    power=math.sqrt(sum(s*s for s in samples)/n)/32768
    assert 0.003 < power < .4 and peak < .95, (f,power,peak)
    assert abs(power-m['rms'])<.001
    peaks.append(peak)
    if m['loop']:
        seam=abs(samples[0]-samples[-1])/32768
        max_step=max(abs(a-b) for a,b in zip(samples,samples[1:]))/32768
        seams.append(seam); assert seam <= max(max_step,.002), (f,seam,max_step)
    else:
        assert abs(samples[0])<32 and abs(samples[-1])<32
    if m['state']=='load' and m['perspective']=='outside':
        summaries[m['vehicle']]=(m['mean_rpm'],round(power,3),m['render_wall_seconds'])
print(f'{len(files)} PCM WAVs valid, largest peak {max(peaks):.4f}, largest loop seam sample delta {max(seams):.4f}')
print('load/outside (rpm, RMS, wall seconds for 2.7 s loop):',summaries)
