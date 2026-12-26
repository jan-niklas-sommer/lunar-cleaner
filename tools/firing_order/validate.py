"""Validate game PCM from the pinned offline Firing Order bench, not hearing."""
import array, json, math, sys, wave
from pathlib import Path
root=Path(__file__).resolve().parents[2]
# E68 offline listening probes are not source loops and have no source sidecar.
base=root/'assets/audio/engines'
files=sorted(f for family in ('road','air','plasma') for f in (base/family).glob('*.wav'))
assert len(files)==108, f'expected 108 source effects, found {len(files)}'
seams=[]; peaks=[]; summaries={}; bands={}; shifts=0; wall=[]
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
    if m['state'].startswith('band_'):
        rpm=int(m['target_rpm'])
        assert abs(m['mean_rpm']-rpm) < 1., (f,m['mean_rpm'],rpm)
        assert f.stem == f"{m['vehicle']}_rpm{rpm}_{m['state'][5:]}_{m['perspective']}"
        assert m['loop'] and n==129600
        bands[(m['vehicle'],rpm,m['state'][5:],m['perspective'])]=power
        wall.append(m['render_wall_seconds'])
    if m['state']=='shift':
        assert not m['loop'] and m['seconds']<.16
        shifts+=1
assert len(bands)==48 and shifts==4
contrasts=[]; cab_ratios=[]
for key,rpms in {"g_klasse":[750,1200,1900,2800,4100,5800],
                  "unimog":[650,900,1250,1700,2200,2600]}.items():
    for rpm in rpms:
        for perspective in ('outside','cabin'):
            ratio=bands[(key,rpm,'load',perspective)]/bands[(key,rpm,'coast',perspective)]
            assert ratio > 1.15, (key,rpm,perspective,ratio)
            contrasts.append(ratio)
        for state in ('coast','load'):
            ratio=bands[(key,rpm,state,'cabin')]/bands[(key,rpm,state,'outside')]
            assert ratio < 1.2, (key,rpm,state,ratio)
            cab_ratios.append(ratio)
print(f'{len(files)} PCM WAVs valid, largest peak {max(peaks):.4f}, largest loop seam sample delta {max(seams):.4f}')
print('load/outside (rpm, RMS, wall seconds for 2.7 s loop):',summaries)
print(f'E86: {len(bands)} exact RPM operating points, {shifts} original shift impulses; '
      f'load/coast RMS ratio {min(contrasts):.2f}-{max(contrasts):.2f}; '
      f'cabin/outside RMS ratio {min(cab_ratios):.2f}-{max(cab_ratios):.2f}; '
      f'band RMS {min(bands.values()):.3f}-{max(bands.values()):.3f}; '
      f'render {min(wall):.2f}-{max(wall):.2f}s per 2.7s loop.')
