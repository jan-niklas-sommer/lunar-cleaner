#!/usr/bin/env python3
"""Independent file/seam check, offline reference audition, native capture analysis.
Offline mix is deliberately not labelled as the Bevy/game mixer. Actual native
process WAV and event/cursor logs are analyzed separately.
"""
import argparse, csv, hashlib, json, math, re, sys, wave
from pathlib import Path
import numpy as np
from scipy import signal
from PIL import Image,ImageDraw,ImageFont

ROOT=Path(__file__).resolve().parents[3]
ASSETS=ROOT/"assets"
OUT=ASSETS/"studio/ambience"
RATE=48000
PATHS=[str(p.relative_to(ASSETS)).replace("\\","/") for p in (OUT/"ice_wind.wav",OUT/"hangar_air.wav",OUT/"released_forest.wav",OUT/"ice_storm.wav")]
GAINCOLS=("ice","hangar","forest_gain","storm_gain","engine_out","engine_in")
ENGINE=["audio/engines/road/g_klasse_rpm1900_load_outside.wav","audio/engines/road/g_klasse_rpm1900_load_cabin.wav"]
WARNING="audio/world/motion_reserve.wav"
WARNS=[11.65,20.95,28.8,34.75]
CALLS=[(16.15,0,[35.,1.4,-3.]),(19.15,2,[46.,1.6,-4.])]
STAGES=[("ice",1.3,4.0),("hangar",7.1,8.7),("hangar_engine",10.0,11.3),("forest",15.2,17.0),
    ("forest_engine",18.1,20.6),("storm",24.2,26.0),("storm_engine",27.1,28.4),("sheltered_storm",33.55,34.45)]
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def rms(x):return float(np.sqrt(np.mean(np.asarray(x,dtype=np.float64)**2)))
def db(x):return float(20*np.log10(max(float(x),1e-12)))
def read(p):
    with wave.open(str(p),"rb") as w:
        assert w.getsampwidth()==2,(p,w.getsampwidth())
        r,c=w.getframerate(),w.getnchannels()
        x=np.frombuffer(w.readframes(w.getnframes()),dtype="<i2").astype(np.float64).reshape(-1,c)/32768
    return r,x
def save(p,x,r=RATE):
    q=np.round(np.clip(x,-1,32767/32768)*32768).astype("<i2")
    with wave.open(str(p),"wb") as w:
        w.setparams((q.shape[1],2,r,len(q),"NONE","not compressed"));w.writeframes(q.tobytes())
def audio_metrics(x):
    p=float(np.max(np.abs(x)))
    return {"rms_dbFS":round(db(rms(x)),3),"peak_dbFS":round(db(p),3),"crest_db":round(db(p/max(rms(x),1e-12)),3),
        "clipped_channel_samples":int(np.count_nonzero(np.abs(x)>=32767/32768))}
def bands(x,r):
    f,p=signal.welch(np.asarray(x),r,nperseg=8192)
    all_=max(float(p.sum()),1e-15)
    return {f"{a}-{b}_hz":round(float(p[(f>=a)&(f<b)].sum())/all_,4)
        for a,b in [(0,80),(80,250),(250,700),(700,2000),(2000,6000),(6000,24000)]}
def generator_digest_method(raw, expected):
    """Only restore exact recorded generator bytes after Git text checkout.

    E180's original Windows Set-Content ended a LF script with an extra
    CRLF blank line. Git canonicalized that text during integration.
    The historic digest remains authoritative. No nonblank line, spaces,
    code, asset bytes or recording hashes are relaxed. If no equivalent
    EOL/trailing-blank representation exactly hashes to it, fail closed.
    """
    hashed=lambda b:hashlib.sha256(b).hexdigest()
    if hashed(raw)==expected:
        return "raw-exact"
    lf=raw.replace(b"\r\n",b"\n")
    if b"\r" in lf:
        return None  # not a standard CRLF/LF checkout
    core=lf.rstrip(b"\n")
    # Canonical line endings and at most one trailing blank line cover the
    # documented original format. Each candidate must hit the historic SHA.
    candidates={
        "lf":core+b"\n",
        "crlf":core.replace(b"\n",b"\r\n")+b"\r\n",
        "lf-extra-blank-crlf":core+b"\n\r\n",
        "lf-extra-blank-lf":core+b"\n\n",
        "crlf-extra-blank":core.replace(b"\n",b"\r\n")+b"\r\n\r\n",
    }
    for method,normalized in candidates.items():
        if hashed(normalized)==expected:
            return method
    return None

def verify_assets():
    m=json.loads((OUT/"manifest.json").read_text(encoding="utf-8-sig"))
    generator=(ROOT/m["source"]).read_bytes()
    method=generator_digest_method(generator,m["generator_sha256"])
    assert method is not None,"Generator digest changed (not the documented EOL/trailing-blank checkout representation)"
    print(f"E180 generator SHA verified ({method}): worktree={hashlib.sha256(generator).hexdigest()} historic={m['generator_sha256']}",file=sys.stderr)
    for key, path in (("field_index_sha256", OUT/"foley/sources.json"),
                      ("field_dsp_sha256", ASSETS/"audio/field_dsp.py")):
        canonical = path.read_text(encoding="utf-8").encode("utf-8")
        assert hashlib.sha256(canonical).hexdigest() == m[key], path
    for row in m["project_sources"]:assert sha(ASSETS/row["asset"])==row["sha256"]
    rows=[]
    for a in m["layers"]:
        p=OUT/a["file"];r,x=read(p);x=x[:,0]
        assert sha(p)==a["sha256"] and r==RATE and len(x)==a["frames"]==a["loop_end_frame"]
        assert a["loop_start_frame"]==0 and len(x)/r>=16
        assert np.count_nonzero(x)/len(x)>.999
        dif=np.abs(np.diff(x));seam=abs(x[0]-x[-1])
        q=float(np.mean(dif<=seam)*100)
        # Compare actual seam curvature and 20ms straddling energy against
        # internal neighbors, so silent/duplicated ramps cannot masquerade as continuity.
        seam_curve=abs(x[1]-2*x[0]+x[-1])+abs(x[0]-2*x[-1]+x[-2])
        curve=np.abs(np.diff(x,n=2));curve_pct=float(100*np.mean(curve*2<=seam_curve))
        k=RATE//50;joined=np.r_[x[-k//2:],x[:k//2]]
        segment=np.array([rms(x[i:i+k]) for i in range(0,len(x)-k,k)])
        seam_level=db(rms(joined));segment_level=np.percentile([db(v) for v in segment],[.1,99.9])
        assert q<15 and curve_pct<95 and segment_level[0]-2<=seam_level<=segment_level[1]+2
        a2=dict(a,**audio_metrics(x),seam_derivative_percentile=round(q,4),seam_curvature_percentile=round(curve_pct,4),
            seam_20ms_dbFS=round(seam_level,3),internal_20ms_0_1_to_99_9_dbFS=[round(float(v),3) for v in segment_level],
            energy_fraction=bands(x,r))
        assert not a2["clipped_channel_samples"];rows.append(a2)
    # Interior damping and forest/storm air must be spectrally distinct.
    high=lambda row:row["energy_fraction"]["2000-6000_hz"]+row["energy_fraction"]["6000-24000_hz"]
    assert high(rows[1])<.12*high(rows[2])
    assert high(rows[3])>high(rows[0])
    return rows
def data_csv(path):return np.genfromtxt(path,delimiter=",",names=True,dtype=None,encoding="utf-8")
def verify_trace(a,native=False):
    t=a["t"];g=np.column_stack([a[c] for c in GAINCOLS])
    assert np.isfinite(g).all() and (g>=0).all() and (g<=1.00001).all()
    assert g[:,:4].sum(axis=1).max()<=1.00001
    assert t[-1]>36.9 and t[0]<.16
    assert np.all(np.diff(t)>0)
    if native:
        cursors=np.column_stack([a[k] for k in ("cursor_ice","cursor_hangar","cursor_forest","cursor_storm","cursor_engine_out","cursor_engine_in")])
        assert not (cursors<0).any()
        assert (np.diff(cursors,axis=0)>=-.05).all(), "Native sink cursor reversed/restarted"
        # Native sinks persist through entire route; all 4 layers advance while near-silent.
        assert (cursors[-1]>34.).all()
    frames=[864000,768000,917504,1056000]
    for k,n in zip(("ice_phase","hangar_phase","forest_phase","storm_phase"),frames):
        # Trace has rounded time only; allow 2 frames at wrap.
        expected=np.floor(t*RATE)%n
        err=np.abs((a[k]-expected+n/2)%n-n/2)
        assert err.max()<=2
    med={}
    for name,l,h in STAGES:
        sel=(t>=l)&(t<=h)
        med[name]={k:round(float(np.median(a[k][sel])),4) for k in GAINCOLS}
    assert med["ice"]["ice"]>.4 and med["hangar"]["hangar"]>.55
    assert med["forest"]["forest_gain"]>.50 and med["storm"]["storm_gain"]>.55
    assert med["sheltered_storm"]["hangar"]>.60
    assert med["hangar_engine"]["engine_in"]>.7 and med["forest_engine"]["engine_out"]>.7 and med["storm_engine"]["engine_out"]>.7
    return {"samples":len(t),"dt_max_s":round(float(np.diff(t).max()),4),"max_ambience_gain_sum":round(float(g[:,:4].sum(axis=1).max()),6),"stage_median_prebus_gains":med}
def render_reference(trace_path,dest):
    a=data_csv(trace_path);stats=verify_trace(a)
    t=np.arange(37*RATE)/RATE
    n=len(t)
    pos=np.column_stack([np.interp(t,a["t"],a[k]) for k in ("camera_x","camera_y","camera_z")])
    def spatial(anchor):
        # Approximate stereo constant-power panning + distance decay. The
        # native capture uses Bevy/Rodio's own spatial response, not this model.
        delta=np.asarray(anchor)-pos;d=np.linalg.norm(delta,axis=1)
        pan=np.clip(delta[:,0]/np.maximum(d,.1),-.93,.93)
        return np.column_stack([np.sqrt((1-pan)/2),np.sqrt((1+pan)/2)])/(1+(d*.08)**2)[:,None]
    mix=np.zeros((n,2));base=np.zeros_like(mix);stems={}
    for i,(p,k) in enumerate(zip(PATHS+ENGINE,GAINCOLS)):
        rate,x=read(ASSETS/p);assert rate==RATE
        src=x[np.arange(n)%len(x),0]
        g=np.interp(t,a["t"],a[k])*(.12 if i<4 else .25)
        pan=spatial([1.5,2.4,-4.]) if i==1 else spatial([35.,2.,-3.]) if i==2 else np.ones((n,2))
        v=(src*g)[:,None]*pan;mix+=v
    for t0,which,anchor in CALLS:
        _,x=read(ASSETS/f"audio/ice_layers/forest_call_{which}.wav")
        start=round(t0*RATE);length=len(x)
        mix[start:start+length]+=x*(.38*.12)*spatial(anchor)[start:start+length]
    base[:]=mix
    for t0 in WARNS:
        _,x=read(ASSETS/WARNING);start=round(t0*RATE);mix[start:start+len(x)]+=x*.93*.29
    # No normalizing or limiting: bus budgets are part of the proof.
    save(dest,mix)
    ref={"provenance":"Offline reference from exact Rust control CSV; approximate panning, not native mixer",
        "sha256":sha(dest),"route":stats,"audio":audio_metrics(mix),"warning_mix":[
        {"seconds":t0,"reference_warning_rms_dbFS":round(db(rms(mix[round(t0*RATE):round(t0*RATE)+9600]-base[round(t0*RATE):round(t0*RATE)+9600])),2),
         "background_rms_dbFS":round(db(rms(base[round(t0*RATE):round(t0*RATE)+9600])),2)} for t0 in WARNS]}
    assert ref["audio"]["clipped_channel_samples"]==0
    return ref
def capture_analysis(p):
    rate,x=read(p/"process.wav")
    assert rate==44100 and x.shape[1]==2 and 36<len(x)/rate<45
    a=data_csv(p/"native-route.csv");trace=verify_trace(a,True)
    events=list(csv.DictReader((p/"events.csv").open()))
    ready=dict(line.strip().split("=",1) for line in (p/"audio.ready").read_text().splitlines() if "=" in line)
    cap=int(ready["start_unix_ms"])
    start=int(events[0]["unix_ms"])
    offset=(start-cap)/1000
    assert 0<=offset<1.6
    logs="".join(q.read_text(errors="replace") for q in p.glob("*.wasapi.log"))
    found=re.search(r"discontinuities=(\d+)",logs);assert found and int(found[1])==0,logs
    done=dict(line.split("=",1) for line in (p/"done.txt").read_text().splitlines())
    assert done["sinks"]=="6" and done["warning"]=="4" and done["forest_calls"]=="2" and done["source_errors"]=="0"
    for name,_,_ in STAGES:
        q=p/f"{name}.png"
        assert q.is_file(),str(q)
        with Image.open(q) as im:assert im.size==(1280,720)
    shifts=np.array([.01,.31]);warn=[]
    # Warning captured from actual project source. Isolate upper mechanical attack
    # band from low-frequency engine; fit known template in a local search window.
    wr,template=read(ASSETS/WARNING)
    template=signal.resample_poly(template[:,0],rate,wr)
    sos=signal.butter(4,[1000,6500],fs=rate,btype="bandpass",output="sos")
    target=signal.sosfiltfilt(sos,template)
    waveform=signal.sosfiltfilt(sos,x.mean(axis=1))
    norm=float(np.dot(target,target))
    for ev in (e for e in events if e["kind"]=="warning"):
        expected=(int(ev["unix_ms"])-cap)/1000
        st=max(0,round((expected-.04)*rate));end=round((expected+.35)*rate)+len(target)
        w=waveform[st:end]
        for_overlap=signal.correlate(w,target,mode="valid",method="fft")
        energies=signal.fftconvolve(w*w,np.ones(len(target)),mode="valid")
        rho=for_overlap/np.sqrt(np.maximum(energies,1e-15)*norm)
        i=int(np.argmax(rho));seg=w[i:i+len(target)]
        scale=float(np.dot(seg,target)/norm);res=seg-scale*target
        onset=(st+i)/rate
        snr=db(rms(scale*target)/max(rms(res),1e-12))
        row={"event":int(ev["index"]),"route_s":float(ev["route_s"]),"expected_capture_s":round(expected,5),
            "detected_capture_s":round(onset,5),"lag_ms":round((onset-expected)*1000,2),
            "normalized_template_correlation_1_6p5khz":round(float(rho[i]),4),
            "template_to_residual_db_1_6p5khz":round(snr,3),"fitted_scale":round(scale,4)}
        assert rho[i]>.66 and snr>1.0,(row,"Warning not sufficiently identifiable over engine")
        warn.append(row)
    assert len(warn)==4
    stats=[]
    for name,l,h in STAGES:
        samples=x[round((offset+l)*rate):round((offset+h)*rate)]
        assert len(samples)>0
        stats.append({"stage":name,"start_s":l,"end_s":h,**audio_metrics(samples),
            "left_rms_dbFS":round(db(rms(samples[:,0])),3),"right_rms_dbFS":round(db(rms(samples[:,1])),3),
            "energy_fraction":bands(samples.mean(axis=1),rate)})
    # Verify forest calls separately from warning. Do not equate cue file with
    # human audibility, but matched filtering confirms captured source and panning.
    calls=[]
    for e in (e for e in events if e["kind"]=="forest_call"):
        sr,y=read(ASSETS/e["asset"]);y=signal.resample_poly(y[:,0],rate,sr)
        s=signal.butter(3,[1200,5300],fs=rate,btype="bandpass",output="sos")
        template2=signal.sosfiltfilt(s,y);expect=(int(e["unix_ms"])-cap)/1000
        a0=round((expect-.04)*rate);b0=round((expect+.35)*rate)+len(y)
        seg=signal.sosfiltfilt(s,x[a0:b0],axis=0)
        ch=[]
        for k in (0,1):
            corr=signal.correlate(seg[:,k],template2,mode="valid",method="fft")
            energy=signal.fftconvolve(seg[:,k]**2,np.ones(len(y)),mode="valid")
            val=corr/np.sqrt(np.maximum(energy,1e-15)*np.dot(template2,template2))
            j=int(np.argmax(val))
            ch.append((float(val[j]),float(corr[j]/np.dot(template2,template2))))
        ti=float(e["route_s"])
        camera=np.array([np.interp(ti,a["t"],a[k]) for k in ("camera_x","camera_y","camera_z")])
        anchor=np.asarray(CALLS[int(e["index"])][2])
        delta=anchor-camera;distance=float(np.linalg.norm(delta))
        # Diagnostic comparison only, not a second output/mixer implementation.
        # Camera faces -Z; right is +X in this fixture. Equal-power is an independent
        # model with squared channel gains summing to attenuation squared.
        pan=float(delta[0]/max(distance,1e-12))
        attenuation=1/(1+(distance*.08)**2)
        ref=np.sqrt(np.array([(1-pan)/2,(1+pan)/2]))*attenuation
        assert abs(float(np.sum(ref**2))-attenuation**2)<1e-9
        assert (ref[0]>ref[1])==(anchor[0]<camera[0])
        assert (1/(1+(distance*2*.08)**2))<attenuation
        # Pinned rodio-0.22.2/src/source/spatial.rs::set_positions:
        # (distance-to-this-ear minus other-ear) strangely increases the pan factor.
        # Distance gain itself can compensate at some edge positions; global swap
        # is NOT correct. Recompute the native library formula for the real positions.
        scaled=delta*.08
        dl=float(np.linalg.norm(scaled+np.array([.15*.08,0.,0.])))
        dr=float(np.linalg.norm(scaled-np.array([.15*.08,0.,0.])))
        gap=.30*.08
        rodio=np.array([min(1.,((dl-dr)/gap+1)/4+.5)*min(1.,1/dl**2),
                        min(1.,((dr-dl)/gap+1)/4+.5)*min(1.,1/dr**2)])
        fit=np.asarray([ch[0][1],ch[1][1]])
        calls.append({"source":e["asset"],"route_s":ti,"left_ncc":round(ch[0][0],4),"right_ncc":round(ch[1][0],4),
            "left_fit":round(ch[0][1],5),"right_fit":round(ch[1][1],5),
            "camera_abs_m":camera.tolist(),"source_abs_m":anchor.tolist(),"distance_m":round(distance,3),
            "expected_side":"left" if pan<0 else "right",
            "equal_power_reference_left_right":np.round(ref,5).tolist(),
            "equal_power_reference_right_over_left_db":round(db(ref[1]/ref[0]),3),
            "pinned_rodio_formula_left_right":np.round(rodio,5).tolist(),
            "pinned_rodio_right_over_left_db":round(db(rodio[1]/rodio[0]),3),
            "native_matched_right_over_left_db":round(db(fit[1]/max(fit[0],1e-12)),3),
            "native_dominant_side":"left" if fit[0]>fit[1] else "right"})
    metrics=audio_metrics(x);assert metrics["clipped_channel_samples"]==0 and metrics["peak_dbFS"]<-1.5
    return {"provenance":"Actual native process-only WASAPI; local system gain retained, no desktop/Mic",
        "sha256":sha(p/"process.wav"),"seconds":len(x)/rate,"rate_hz":rate,"capture_to_route_offset_s":offset,
        "audio":metrics,"discontinuities":int(found[1]),"route":trace,"stages":stats,"warnings":warn,
        "forest_calls":calls,"sinks_end":done,"listening_judgment":"No subjective listening claim; see separate README."}
def plot(p,report):
    rate,x=read(p/"process.wav");off=report["native"]["capture_to_route_offset_s"]
    trace=data_csv(p/"native-route.csv")
    W,H=1600,790
    im=Image.new("RGB",(W,H),"#10212c");d=ImageDraw.Draw(im)
    try: font=ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf",23);small=ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf",16);bold=ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf",30)
    except OSError:font=small=bold=ImageFont.load_default()
    d.text((32,22),"E180  |  ACTUAL NATIVE PROCESS AUDIO",font=bold,fill="#d3f0fb")
    d.text((35,69),"Continuous 37-second audition  /  WASAPI process only  /  relative bus targets and captured stereo",font=font,fill="#91bacb")
    left,right=70,W-45;xx=lambda t:round(left+(right-left)*max(0,min(37,t))/37)
    colors=["#9ec9e9","#f8b96d","#8cdb94","#5ba7dd","#d47c83","#d4a3e6"]
    for j,k in enumerate(GAINCOLS):
        d.text((70+j*245,114),k,font=small,fill=colors[j])
        pts=[(xx(t),round(384-221*g)) for t,g in zip(trace["t"],trace[k])]
        d.line(pts,fill=colors[j],width=3)
    for y in [163,274,384]:d.line((left,y,right,y),fill="#254554",width=1)
    for t in range(0,38,5):
        d.line((xx(t),160,xx(t),655),fill="#2c4a59");d.text((xx(t)-8,665),str(t),font=small,fill="#a9c5d0")
    # Actual waveform envelope, unnormalized caption. Scale refers to max across full route.
    maxamp=np.max(np.abs(x));mid=535;half=95
    for col in range(left,right):
        t=(col-left)/(right-left)*37
        l=round((off+t)*rate);h=min(len(x),l+round(rate*37/(right-left)))
        if h>l:
            seg=x[l:h];peak=np.max(np.abs(seg),axis=0)
            d.line((col,mid-round(peak[0]/maxamp*half),col,mid),fill="#83d8e6")
            d.line((col,mid,col,mid+round(peak[1]/maxamp*half)),fill="#eab779")
    for w in report["native"]["warnings"]:
        t=w["detected_capture_s"]-off
        d.line((xx(t),150,xx(t),638),fill="#f58b8b",width=2)
        d.text((xx(t)-13,413),f"W{w['event']+1}",font=small,fill="#f58b8b")
    d.text((70,709),"TOP: pre-bus gains   |   BOTTOM: captured waveform envelope L/R (relative display only)   |   red: detected original warning",font=small,fill="#e4d8c6")
    im.save(p/"native-analysis.png")
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline-trace",type=Path,required=True)
    parser.add_argument("--offline-wav",type=Path,required=True)
    parser.add_argument("--native",type=Path)
    parser.add_argument("--report",type=Path,required=True)
    args=parser.parse_args()
    report={"assets":verify_assets(),"offline":render_reference(args.offline_trace,args.offline_wav),
            "audition_inputs":[{"asset":k,"sha256":sha(ASSETS/k)} for k in ENGINE+[WARNING]+[f"audio/ice_layers/forest_call_{i}.wav" for i in range(3)]]}
    if args.native:
        report["native"]=capture_analysis(args.native)
        plot(args.native,report)
    args.report.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(json.dumps(report,indent=2))
if __name__=="__main__":main()
