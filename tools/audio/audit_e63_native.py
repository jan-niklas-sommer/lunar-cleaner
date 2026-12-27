#!/usr/bin/env python3
"""Objective real game-process-only PCM/road telemetry audit; no synthesis,
normalization, external sound, or subjective verdict. Extract exact raw slices
with approximate UTC-to-WASAPI alignment, preserving actual levels."""
import argparse
from array import array
from collections import Counter, defaultdict
import csv
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path
import re
import sys
import wave

MARK = re.compile(r"ENGINE_AUDITION_MARK utc_ms=(\d+) real_s=([\d.]+) kind=(g_klasse|unimog) id=(\d+) stage=([a-z_]+)")
CUE = re.compile(r"road-audio shift id=(\d+) kind=(g_klasse|unimog) seq=(\d+) gear=(-?\d+) target=(-?\d+) rpm=([\d.]+) load=([\d.]+) remaining=([\d.]+) t=([\d.]+)")
START = re.compile(r"GAME_CAPTURE START pid=(\d+) utc=(\S+) format=44100x2x16")
END = re.compile(r"GAME_CAPTURE END pid=(\d+) utc=(\S+) frames=(\d+) seconds=([\d.]+) nonsilent_samples=(\d+) peak=([\d.]+) rms=([\d.]+) discontinuities=(\d+)")
FIELDS = "utc_ms real_s kind id stage driver cockpit listener_dist_m speed_m_s rpm load gear target shift_seq shift_remaining_s throttle working energy".split()
KINDS = ("g_klasse", "unimog")

def check(value, message):
    if not value:
        raise ValueError(message)

def sha(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1<<20),b''):
            h.update(chunk)
    return h.hexdigest()

def epoch_ms(s):
    return datetime.fromisoformat(s.replace('Z','+00:00')).timestamp()*1000.0

def finite(v):
    x=float(v);check(math.isfinite(x),'nonfinite native telemetry');return x

def parse_rows(path):
    with path.open(encoding='utf-8-sig',newline='') as f:
        reader=csv.DictReader(f);check(reader.fieldnames==FIELDS,'unexpected actual telemetry schema')
        rows=list(reader)
    check(80<len(rows)<3200,'actual native telemetry count out of bounds')
    for r in rows:
        check(r['kind'] in KINDS and r['driver'] in ('own','helper','none') and r['cockpit'] in ('true','false') and r['working'] in ('true','false'),'invalid actual telemetry identity/state')
        for key in ('utc_ms','id','gear','target','shift_seq'):
            r[key]=int(r[key])
        for key in ('real_s','listener_dist_m','speed_m_s','rpm','load','shift_remaining_s','throttle','energy'):
            r[key]=finite(r[key])
        check(r['listener_dist_m']>=0 and r['rpm']>=0 and r['shift_remaining_s']>=0 and r['id']>=0 and r['shift_seq']>=0,'invalid actual physical-state telemetry')
    check(all(a['utc_ms']<=b['utc_ms'] and a['real_s']<=b['real_s'] for a,b in zip(rows,rows[1:])),'actual native clock moved backward')
    return rows

def parse_marks(text):
    result=defaultdict(list)
    for m in MARK.finditer(text):
        utc,real,kind,vid,stage=m.groups(); result[kind].append((stage,int(utc),float(real),int(vid)))
    for kind in KINDS:
        check(result[kind],f'missing actual {kind} native markers')
        check(len({x[3] for x in result[kind]})==1,f'{kind} identity changed during take')
        check(all(a[1]<=b[1] and a[2]<=b[2] for a,b in zip(result[kind],result[kind][1:])),f'{kind} markers out of time order')
    return result

def one(marks,kind,name,last=False):
    found=[x for x in marks[kind] if x[0]==name]
    check(found,f'missing observed marker {kind}/{name}')
    if not last:check(len(found)==1,f'duplicate observed marker {kind}/{name}')
    return found[-1][1]

def audit_route(rows,marks,game_log):
    cues=list(CUE.finditer(game_log))
    counts=Counter((int(m[1]),int(m[3])) for m in cues)
    check(cues and max(counts.values())==1,'missing real audio cue dispatch or duplicate vehicle/shift sequence')
    result={}
    for kind in KINDS:
        rr=[r for r in rows if r['kind']==kind]
        mid=marks[kind][0][3]
        check(rr and {r['id'] for r in rr}=={mid},f'{kind} actual telemetry identity mismatch')
        for name in ('before_actual_seat','seated_chase_visual_audio_cabin','cabin_idle','cabin_forward','cabin_coast','cabin_reload','cabin_brake_reverse','cabin_throttle_release','seated_chase_visual','actual_exit','actual_unseated_stopped_tail'):
            one(marks,kind,name)
        candidates=[r for r in rr if r['stage']=='cabin_forward' and r['driver']=='own' and r['cockpit']=='true' and r['gear']>0 and r['target']>r['gear'] and r['shift_remaining_s']>0 and r['load']<0.01]
        check(candidates,f'{kind} actual forward upshift absent')
        shifts=[]
        for seq in sorted({r['shift_seq'] for r in candidates}):
            c=next(r for r in candidates if r['shift_seq']==seq)
            before=[r['rpm'] for r in rr if r['utc_ms']<=c['utc_ms'] and c['utc_ms']-r['utc_ms']<=180 and r['stage']=='cabin_forward']
            after=[r['rpm'] for r in rr if r['shift_seq']==seq and r['gear']==c['target'] and r['shift_remaining_s']<=0 and r['stage']=='cabin_forward']
            if before and after and max(before)-min(after)>35:
                check(counts[(mid,seq)]==1,f'{kind} actual gear shift {seq} had no unique matching audio dispatch')
                cue=next(m for m in cues if int(m[1])==mid and int(m[3])==seq)
                check(int(cue[4])==c['gear'] and int(cue[5])==c['target'] and float(cue[7])<.01 and float(cue[8])>0,f'{kind}: actual audio cue disagreed with authoritative gear/load pause')
                shifts.append(dict(seq=seq,gear=c['gear'],target=c['target'],rpm_before=max(before),rpm_after=min(after),utc_ms=c['utc_ms']))
        check(shifts,f'{kind}: actual upshift RPM fall and exact cue correlation not proven')
        check(any(r['stage']=='cabin_coast' and r['driver']=='own' and abs(r['throttle'])<.01 and r['load']<.08 and r['speed_m_s']>.4 for r in rr),f'{kind}: actual coasting missing')
        check(any(r['stage']=='cabin_reload' and r['throttle']>.5 and r['load']>.12 and r['speed_m_s']>.4 for r in rr),f'{kind}: actual reloading missing')
        check(any(r['stage']=='cabin_brake_reverse' and r['gear']<0 and r['speed_m_s']<-.4 and r['throttle']<-.5 for r in rr),f'{kind}: actual reverse missing')
        check(any(r['stage']=='actual_exit' and r['driver']=='none' and abs(r['speed_m_s'])<.15 and r['rpm']<100 for r in rr),f'{kind}: actual driver stop missing')
        result[kind]=dict(id=mid,forward_upshifts=shifts,maximum_rpm=max(r['rpm'] for r in rr))
    near=one(marks,'unimog','actual_external_near_witness');far=one(marks,'unimog','actual_external_far_witness')
    def external_at(ts):
        rr=[r for r in rows if r['kind']=='unimog' and r['driver']=='helper' and r['cockpit']=='false' and abs(r['utc_ms']-ts)<=180 and r['rpm']>100 and abs(r['speed_m_s'])>.2]
        check(rr,'missing actual active external helper at measured listener distance');return min(rr,key=lambda r:abs(r['utc_ms']-ts))
    x,y=external_at(near),external_at(far)
    check(y['listener_dist_m']>x['listener_dist_m']+15.,'actual helper did not provide an independently measured farther scene')
    check(any(r['kind']=='unimog' and r['stage']=='parked_engine_tail' and r['driver']=='none' and abs(r['speed_m_s'])<.15 and r['rpm']<100 for r in rows),'actual helper recall/complete stop missing')
    return dict(vehicles=result,helper_near_m=x['listener_dist_m'],helper_far_m=y['listener_dist_m'],unique_road_dispatch_count=len(counts))

def stats(raw):
    samples=array('h');samples.frombytes(raw)
    if sys.byteorder!='little':samples.byteswap()
    check(samples and len(samples)%2==0,'bad stereo PCM sample count')
    n=len(samples);peak=max(map(abs,samples));rms=math.sqrt(sum(x*x for x in samples)/n)/32768
    side=math.sqrt(sum((samples[i]-samples[i+1])**2 for i in range(0,n,2))/(n*2))/32768
    return dict(frames=n//2,nonzero_fraction=sum(x!=0 for x in samples)/n,clipped=sum(abs(x)>=32767 for x in samples),peak_dbfs=20*math.log10(max(peak/32768,1e-12)),rms_dbfs=20*math.log10(max(rms,1e-12)),stereo_side_dbfs=20*math.log10(max(side,1e-12)))

def audio_windows(source,cap_log,marks,route,root):
    st=START.search(cap_log);end=END.search(cap_log)
    check(st and end and st[1]==end[1],'actual PID-specific WASAPI start/end not proven')
    start_ms,end_ms=epoch_ms(st[2]),epoch_ms(end[2]);frames=int(end[3]);discontinuities=int(end[8]);rate=44100
    with wave.open(str(source),'rb') as f:
        check((f.getnchannels(),f.getsampwidth(),f.getframerate(),f.getcomptype(),f.getnframes())==(2,2,rate,'NONE',frames),'actual native stereo capture header mismatch')
        raw=f.readframes(frames)
    check(len(raw)==frames*4,'truncated actual process audio')
    whole=stats(raw);check(whole['nonzero_fraction']>.01 and whole['clipped']==0,'whole real process audio silent or clipped')
    clock_diff=abs((end_ms-start_ms)/1000-frames/rate)
    # UTC-to-packet indexing is only an approximate alignment (existing
    # recorder does not retain per-packet QPC). Reject unsuitable recordings
    # rather than pretending sub-frame timing or missing audio is proven.
    check(clock_diff<=0.75 and discontinuities<=1,f'actual capture clock/discontinuity unsuitable for aligned slices: gap={clock_diff:.3f}s flags={discontinuities}')
    windows={}
    def clip(name,begin,end,require_sound=True):
        i=round((begin-start_ms)*rate/1000);j=round((end-start_ms)*rate/1000)
        check(0<=i<j<=frames and j-i>=rate//3,f'actual native window {name} outside captured audio: {i}..{j}/{frames}')
        data=raw[i*4:j*4];info=stats(data)
        check(info['clipped']==0 and (not require_sound or info['nonzero_fraction']>.01),f'actual native window {name} silent or clipped')
        windows[name]=(data,dict(info,utc_ms_start=begin,utc_ms_end=end,start_s=i/rate,end_s=j/rate))
    for kind in KINDS:
        def m(name):return one(marks,kind,name)
        clip(kind+'_entry_idle',max(m('before_actual_seat')-300,start_ms),min(m('cabin_forward'),m('before_actual_seat')+3300))
        shift=route['vehicles'][kind]['forward_upshifts'][0]['utc_ms']
        clip(kind+'_actual_upshift',max(m('cabin_forward'),shift-900),min(m('cabin_coast'),shift+950))
        clip(kind+'_coast_reload',max(m('cabin_coast')-150,m('cabin_forward')),min(m('cabin_brake_reverse')+120,m('cabin_coast')+2700))
        clip(kind+'_brake_reverse',max(m('cabin_brake_reverse'),m('cabin_throttle_release')-2500),min(m('cabin_throttle_release')+250,m('seated_chase_visual')))
        clip(kind+'_exit_stop',max(m('actual_exit')-350,m('seated_chase_visual')),m('actual_unseated_stopped_tail'),False)
    for suffix in ('near','far'):
        ts=one(marks,'unimog',f'actual_external_{suffix}_witness');clip('unimog_external_'+suffix,ts-600,ts+100)
    end=one(marks,'unimog','actual_audition_end');clip('unimog_parked_tail',end-1000,end,False)
    dest=root/'raw-audition-slices';dest.mkdir(exist_ok=False)
    for name,(data,meta) in windows.items():
        path=dest/(name+'.wav')
        with path.open('xb') as f:
            with wave.open(f,'wb') as out:out.setnchannels(2);out.setsampwidth(2);out.setframerate(rate);out.writeframes(data)
        meta['file']=str(path.relative_to(root)).replace('\\','/');meta['sha256']=sha(path)
    return dict(exact_process_pid=int(st[1]),native_pcm_rate=rate,full_raw_sha256=sha(source),capture_wall_vs_pcm_delta_s=clock_diff,reported_discontinuities=discontinuities,alignment='approximate UTC to captured packets; not sample-accurate or isolated engine stem',whole_mix=whole,windows={k:v[1] for k,v in windows.items()})

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--commit',required=True);p.add_argument('--exe-sha',required=True);p.add_argument('--assets-sha',required=True);args=p.parse_args()
    root=args.root.resolve(strict=True);proof=root/'proof';logs=root/'logs'
    receipt=(proof/'e63.ok').read_text(encoding='utf-8-sig')
    check(receipt.startswith('E63_NATIVE_ENGINE_AUDITION_V1\nstatus=PASS\n') and f'commit={args.commit}\n' in receipt and '\nno_save=true\n' in receipt,'actual same clean integrated native route receipt missing')
    game='\n'.join((logs/name).read_text(encoding='utf-8-sig',errors='replace') for name in ('game.stdout.log','game.stderr.log'))
    marks=parse_marks(receipt);rows=parse_rows(proof/'e63-telemetry.csv');route=audit_route(rows,marks,game)
    audio=audio_windows(root/'game-process.wav',(logs/'capture.stdout.log').read_text(encoding='utf-8-sig'),marks,route,root)
    summary=dict(status='objective_evidence_ready',commit=args.commit,exe_sha256=args.exe_sha,assets_sha256=args.assets_sha,actual_game_only=True,actual_native_route=route,audio=audio,telemetry_sha256=sha(proof/'e63-telemetry.csv'),screenshots=[dict(file=x.name,sha256=sha(x)) for x in sorted(proof.glob('*.png'))],subjective_listening_complete=False,before_after_equal_loudness_comparison=False,physical_two_pc=False,own_chase_audio_perspective='cabin while actual local driver seated; C only camera visual in current mixer')
    with (root/'summary.json').open('x',encoding='utf-8') as f:json.dump(summary,f,indent=2,ensure_ascii=False);f.write('\n')
    print('Actual isolated game-only raw mix, unique confirmed gear cue + RPM-drop, load/coast/reverse and external distance slices ready. Subjective listening and before/after remain open.')
if __name__=='__main__':main()
