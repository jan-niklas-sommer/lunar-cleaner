//! Opt-in wall-clock instrumentation for the actual native entry. No simulation writes.
//! File schema and interpretation: docs/abnahme/performance-sprint/benchmark.md.
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    time::{Duration,Instant},
    sync::atomic::{AtomicBool,AtomicU64,Ordering},
};

// Only installed for an explicit trace+CSV diagnostic run. In ordinary play
// the existing frame probe installs no systems, and marker callers return
// after one relaxed atomic load (no clocks, allocation, span or ID creation).
static MARKERS:AtomicBool=AtomicBool::new(false);
static CURRENT_FRAME:AtomicU64=AtomicU64::new(0);
static NEXT_PULSE:AtomicU64=AtomicU64::new(0);
static NEXT_JOB:AtomicU64=AtomicU64::new(0);
// Only the explicit verified scripted HD route may arm the bounded window.
// This is an observation flag, never a gameplay/readiness grant.
static HD_WALK_ARMED:AtomicBool=AtomicBool::new(false);
pub(crate) fn arm_hd_walk_capture(){HD_WALK_ARMED.store(true,Ordering::Relaxed);}
// Store the actual native FrameCount (offset by one so native 0 is valid)
// alongside the existing app CSV identity. Neither is a gameplay grant.
static HD_HEAT_ARM_NATIVE:AtomicU64=AtomicU64::new(0);
static HD_HEAT_ARM_APP:AtomicU64=AtomicU64::new(0);
pub(crate) fn arm_hd_heat_capture(native_frame:u32){
    let frame=CURRENT_FRAME.load(Ordering::Relaxed);
    if !trace_markers_enabled()||frame==0{return;}
    HD_HEAT_ARM_APP.store(frame,Ordering::Relaxed);
    HD_HEAT_ARM_NATIVE.store(u64::from(native_frame)+1,Ordering::Relaxed);
}


#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct TracePulseId(u64);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum TracePulseStage{Input,Enqueue,WorkerBegin,WorkerEnd,Publish,Hud,ToolVisible}
impl TracePulseStage{
    const fn label(self)->&'static str{match self{
        Self::Input=>"input",Self::Enqueue=>"enqueue",Self::WorkerBegin=>"worker_begin",
        Self::WorkerEnd=>"worker_end",Self::Publish=>"publish",Self::Hud=>"hud",Self::ToolVisible=>"tool_visible",
    }}
}
/// Caller must supply the actual admitted job/frontier; no diagnostic ID is
/// permitted to grant authority. `None` is unbound (job_id=0), not a guessed
/// first job. Frontier 0 is valid; explicit `frontier_known` distinguishes it.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct TraceJob{job_id:u64,frontier:u64}

pub(crate) fn trace_markers_enabled()->bool{MARKERS.load(Ordering::Relaxed)}

/// Call only at a real observed input event. Copy the returned trace-only ID
/// through the existing receipt and accepted async job; never mint a second
/// ID to fill a missing stage, and never write it into gameplay/save state.
pub(crate) fn trace_input()->Option<TracePulseId>{
    if !trace_markers_enabled()||CURRENT_FRAME.load(Ordering::Relaxed)==0{return None;}
    let previous=NEXT_PULSE.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|v|v.checked_add(1)).ok()?;
    let pulse=TracePulseId(previous+1);
    trace_pulse(Some(pulse),TracePulseStage::Input,None);
    Some(pulse)
}

/// Mint a bounded, process-local diagnostic job ID only at a real admitted
/// enqueue (not on candidate selection). Copy the actual frontier directly
/// from the existing accepted SnowJobKey. No pulse association => no marker.
pub(crate) fn trace_enqueue(pulse:Option<TracePulseId>,frontier:u64)->Option<TraceJob>{
    if !trace_markers_enabled()||pulse.is_none()||CURRENT_FRAME.load(Ordering::Relaxed)==0{return None;}
    let previous=NEXT_JOB.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|v|v.checked_add(1)).ok()?;
    let job=TraceJob{job_id:previous+1,frontier};
    trace_pulse(pulse,TracePulseStage::Enqueue,Some(job));
    Some(job)
}

/// Trace-only instant witness represented by a very short entered INFO span:
/// Bevy 0.20.1 ChromeLayer names spans with formatted fields (unlike events).
/// Async worker may cross frame boundary; ID is the last STARTED native probe
/// frame at the instant of observation, not a render-complete/display timestamp.
/// No payload text, coordinates, secret, unbounded collections or allocations
/// before the explicit flag and valid trace-only ID check.
pub(crate) fn trace_pulse(pulse:Option<TracePulseId>,stage:TracePulseStage,job:Option<TraceJob>){
    if !trace_markers_enabled(){return;}
    let Some(pulse)=pulse else{return;};
    let frame_id=CURRENT_FRAME.load(Ordering::Relaxed);
    if frame_id==0{return;}
    let (job_id,frontier,frontier_known)=match job{
        Some(job) if job.job_id!=0=>(job.job_id,job.frontier,true),
        Some(_)=>return, // zero reserved for unbound; never fabricate linkage
        None=>(0,0,false),
    };
    let _entered=bevy::log::info_span!("forest_perf_pulse",pulse_id=pulse.0,frame_id,
        stage=stage.label(),job_id,frontier,frontier_known).entered();
}

/// Runs only in marker mode and only in the same main App as the CSV probe.
/// First establishes the current frame ID; existing Last closes that exact
/// interval. Workers read the same atomic instead of a separate FrameCount.
fn begin_trace_frame(trace:Res<FrameTrace>){
    if !trace_markers_enabled(){return;}
    let next=trace.frame.checked_add(1).unwrap_or(0);
    CURRENT_FRAME.store(next,Ordering::Relaxed);
}

fn trace_frame_marker(frame_id:u64,elapsed_ns:u128,app_gap_ns:u128,phase:&'static str){
    if !trace_markers_enabled(){return;}
    if CURRENT_FRAME.load(Ordering::Relaxed)!=frame_id{return;}
    let (Ok(elapsed_ns),Ok(app_gap_ns))=(u64::try_from(elapsed_ns),u64::try_from(app_gap_ns))else{return;};
    let _entered=bevy::log::info_span!("forest_perf_frame",frame_id,elapsed_ns,app_gap_ns,phase).entered();
}

#[derive(Resource)]
struct FrameTrace {
    out: BufWriter<std::fs::File>,
    start: Instant,
    previous: Option<Instant>,
    frame: u64,
    failed: bool,
    last_play_frame:Option<u64>,
    last_written_frame:Option<u64>,
}

/// Install after all other native application plugins, before `app.run()`.
/// No extra systems or allocation in ordinary play (env flag absent).
pub(super) fn install(app: &mut App) {
    let requested_markers=matches!(std::env::var("FOREST_PERF_TRACE_MARKERS").as_deref(),Ok("1")|Ok("true"));
    let bounded=BoundedTrace::requested(requested_markers).expect("invalid explicit bounded performance capture; refusing unattended run");
    install_render(app);
    install_occlusion(app);
    let Some(path) = std::env::var_os("FOREST_PERF_FRAMES") else {
        if requested_markers{eprintln!("FOREST_PERF trace markers require explicit FOREST_PERF_FRAMES");}
        return;
    };
    let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => file,
        Err(err) => {
            assert!(bounded.is_none(),"bounded performance capture could not create new frame CSV: {err}");
            eprintln!("FOREST_PERF frames unavailable: {err}");
            return;
        }
    };
    let mut out = BufWriter::with_capacity(64 * 1024, file);
    if let Err(err) = writeln!(
        out,
        "frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode"
    ) {
        assert!(bounded.is_none(),"bounded performance capture could not write frame header: {err}");
        eprintln!("FOREST_PERF header unavailable: {err}");
        return;
    }
    app.insert_resource(FrameTrace {
        out,
        start: Instant::now(),
        previous: None,
        frame: 0,
        failed: false,
        last_play_frame:None,
        last_written_frame:None,
    })
    .add_systems(Last, frame);
    if requested_markers{
        CURRENT_FRAME.store(0,Ordering::Relaxed);
        NEXT_PULSE.store(0,Ordering::Relaxed);
        NEXT_JOB.store(0,Ordering::Relaxed);
        MARKERS.store(true,Ordering::Relaxed);
        app.add_systems(First,begin_trace_frame);
    }
    if let Some(bounded)=bounded{
        HD_WALK_ARMED.store(false,Ordering::Relaxed);
        HD_HEAT_ARM_NATIVE.store(0,Ordering::Relaxed);HD_HEAT_ARM_APP.store(0,Ordering::Relaxed);
        app.insert_resource(bounded).add_systems(Last,bounded_trace_stop.after(frame));
    }
}

fn frame(
    mut trace: ResMut<FrameTrace>,
    window: Query<&Window, With<PrimaryWindow>>,
    play: Option<Res<crate::NativeSessionPlay>>,
    field: Option<Res<crate::cozy_menu::FieldState>>,
) {
    if trace.failed {
        return;
    }
    let now = Instant::now();
    let previous = trace.previous.replace(now);
    trace.frame += 1;
    let Some(previous) = previous else {
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    // Phase is a read of actual native presentation state, NOT proof of a displayed
    // frame. The first interval spanning a phase transition is excluded by analyzer.
    let phase = match play.as_deref() {
        Some(play) if play.fatal_visual => "fatal",
        Some(_) if field.as_deref().is_some_and(|s| !s.is_hidden()) => "menu",
        Some(play) if play.snow_ready => "play",
        Some(_) => "loading",
        None => "menu",
    };
    let index = trace.frame;
    let elapsed = now.duration_since(trace.start).as_nanos();
    let gap = now.duration_since(previous).as_nanos();
    trace_frame_marker(index,elapsed,gap,phase);
    let result = writeln!(
        trace.out,
        "{index},{elapsed},{gap},{phase},{},{},{},{:?}",
        window.resolution.physical_width(),
        window.resolution.physical_height(),
        window.focused,
        window.present_mode
    )
    .and_then(|_| {
        if index % 120 == 0 {
            trace.out.flush()
        } else {
            Ok(())
        }
    });
    if let Err(err) = result {
        trace.failed = true;
        MARKERS.store(false,Ordering::Relaxed);
        eprintln!("FOREST_PERF frames stopped: {err}");
    }else{
        trace.last_written_frame=Some(index);
        if phase=="play"{trace.last_play_frame=Some(index);}
    }
}

// Deliberate diagnostic-only soft cutoff. The trace writer is still owned by
// Bevy LogPlugin: normal AppExit gives its FlushGuard the opportunity to finish
// the JSON. This is not a file quota, gameplay/E339 success or display proof.
const BOUNDED_TRACE_HIGH_WATER:u64=96*1024*1024;
const BOUNDED_TRACE_OVERALL:Duration=Duration::from_secs(60);
const BOUNDED_TRACE_MIN_PLAY_FRAMES:u64=30;
fn cutoff_reason(overall:Duration,play:Option<Duration>,goal:Duration,play_frames:u64,
    trace_bytes:Option<u64>,csv_failed:bool)->Option<&'static str>{
    if csv_failed{return Some("frame_csv_failed");}
    if trace_bytes.is_none(){return Some("trace_stat_unavailable");}
    if trace_bytes.is_some_and(|n|n>=BOUNDED_TRACE_HIGH_WATER){return Some("trace_high_water");}
    if overall>=BOUNDED_TRACE_OVERALL{return Some("overall_60s");}
    if play_frames>=BOUNDED_TRACE_MIN_PLAY_FRAMES&&play.is_some_and(|d|d>=goal){return Some("play_budget");}
    None
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum BoundedCaptureKind{LegacyChrome,HdWalk,HdHeat}
#[derive(Resource)]
struct BoundedTrace{
    kind:BoundedCaptureKind,
    path:Option<std::path::PathBuf>,
    goal:Duration,
    started:Instant,
    first_play:Option<Instant>,
    play_frames:u64,
    last_stat:Instant,
    bytes:Option<u64>,
    stopped:bool,
}
impl BoundedTrace{
    fn requested(markers:bool)->Result<Option<Self>,String>{
        use std::{env,path::{Path,PathBuf}};
        let proof=env::var("FOREST_ROAD_WALK_PROOF").ok();
        let hd_walk=proof.as_deref()==Some("trace");
        let hd_heat=proof.as_deref().is_some_and(hd_heat_trace_selector);
        let Some(raw)=env::var_os("FOREST_PERF_BOUNDED_SECONDS")else{
            return if hd_walk||hd_heat{Err("HD capture requires explicit bounded seconds".into())}else{Ok(None)};
        };
        let seconds=raw.to_str().and_then(|s|s.parse::<u64>().ok()).filter(|n|(8..=12).contains(n))
            .ok_or("bounded seconds must be 8..12")?;
        if hd_walk||hd_heat{return Self::requested_hd_walk(seconds,markers,hd_heat).map(Some);}
        if !cfg!(feature="perf-chrome-trace")||!markers{
            return Err("bounded capture requires opt-in perf-chrome-trace build and actual marker flag".into());
        }
        if env::var("FOREST_FIELDBOOK").as_deref()!=Ok("1")
            ||env::var("FOREST_FIELDBOOK_COMPACT_SOLO").as_deref()!=Ok("1")
            ||env::var("FOREST_LIFE_PROOF_HOME").as_deref()!=Ok("1")
            ||env::var_os("FOREST_LIFE_PROOF_WARM").is_some(){
            return Err("bounded capture requires the explicit cold-home Compact Solo proof".into());
        }
        let trace=PathBuf::from(env::var_os("TRACE_CHROME").ok_or("explicit trace path required")?);
        let frames=PathBuf::from(env::var_os("FOREST_PERF_FRAMES").ok_or("explicit frame path required")?);
        let proof=PathBuf::from(env::var_os("FOREST_LIFE_PROOF").ok_or("explicit life proof path required")?);
        let slot=PathBuf::from(env::var_os("FOREST_BOOK_COMPACT_SOLO_SLOT").ok_or("explicit private slot required")?);
        let expected=|path:&Path,name:&str|path.is_absolute()&&path.file_name().and_then(|n|n.to_str())==Some(name);
        if !expected(&trace,"chrome-cpu.json")||!expected(&frames,"frames.csv")
            ||!expected(&proof,"life-proof")||!expected(&slot,"e353.forest-globe-compact-checkpoint"){
            return Err("bounded capture paths must use the dedicated wrapper filenames".into());
        }
        let canonical_parent=|path:&Path|path.parent().ok_or("invalid capture parent")?.canonicalize()
            .map_err(|_|"capture parent does not exist");
        let parent=canonical_parent(&trace)?;
        if canonical_parent(&frames)?!=parent||canonical_parent(&proof)?!=parent||frames.exists(){
            return Err("bounded capture requires fresh sibling proof and frames paths".into());
        }
        // The earlier LifeProof registration already creates this directory;
        // it must still be empty and not an alias before the first app tick.
        let proof_meta=std::fs::symlink_metadata(&proof).map_err(|_|"cold-home proof was not installed")?;
        if !proof_meta.file_type().is_dir()||proof_meta.file_type().is_symlink()
            ||std::fs::read_dir(&proof).map_err(|_|"proof directory unavailable")?.next().is_some(){
            return Err("bounded capture proof directory must be empty and real".into());
        }
        let private=crate::private_join_path(&slot)?;
        if private.exists(){return Err("bounded capture cannot reuse a private slot".into());}
        let meta=std::fs::symlink_metadata(&trace).map_err(|_|"Chrome writer did not create its trace file")?;
        if !meta.file_type().is_file()||meta.file_type().is_symlink(){
            return Err("Chrome trace is not a regular file".into());
        }
        let now=Instant::now();
        Ok(Some(Self{kind:BoundedCaptureKind::LegacyChrome,path:Some(trace),goal:Duration::from_secs(seconds),started:now,first_play:None,
            play_frames:0,last_stat:now,bytes:Some(meta.len()),stopped:false}))
    }
    fn requested_hd_walk(seconds:u64,markers:bool,heat:bool)->Result<Self,String>{
        use std::{env,path::PathBuf};
        if cfg!(feature="shipping"){return Err("HD capture is development-only".into());}
        let chrome=cfg!(feature="perf-chrome-trace");
        if heat&&!chrome{return Err("HD heat trace requires explicit perf-chrome-trace build".into());}
        let trace=env::var_os("TRACE_CHROME").map(PathBuf::from);
        check_hd_trace_mode(chrome,markers,trace.is_some())?;
        if !chrome&&env::var_os("FOREST_PERF_TRACE_MARKERS").is_some(){
            return Err("normal HD timing requires the Chrome marker variable absent".into());
        }
        for flag in ["FOREST_STATION_NATIVE_QA","FOREST_PLANET_GENERATION_V2","FOREST_FIELDBOOK",
            "FOREST_FIELDBOOK_EXTENDED","FOREST_FIELDBOOK_PAGED_GROUND","FOREST_OWNER_TREE_BANK",
            "FOREST_FIELDBOOK_NORMAL_WORLD","FOREST_FIELDBOOK_NORMAL_STATION"]{
            if env::var(flag).as_deref()!=Ok("1"){return Err(format!("HD walking capture requires {flag}=1"));}
        }
        if heat&&(env::var("FOREST_FIELDBOOK_CONFIGURED_HEAT").as_deref()!=Ok("1")||env::var("FOREST_PLANET_SIZE").as_deref()!=Ok("medium")){
            return Err("HD heat trace requires ordinary medium V2 configured-heat session".into());
        }
        if env::var("FOREST_SESSION_NETWORK_SCOPE").as_deref()!=Ok("local")
            ||!matches!(env::var("FOREST_PLANET_SIZE").as_deref(),Ok("small"|"medium"|"large"))
            ||["FOREST_SESSION_ROLE","FOREST_STATION_NATIVE_AUTOPROOF","FOREST_STATION_NATIVE_SAVE_CREATE",
                "FOREST_STATION_NATIVE_SAVE_RESTORE","FOREST_LIFE_PROOF","FOREST_LIFE_PROOF_HOME","FOREST_LIFE_PROOF_WARM",
                "FOREST_GLOBAL_PROOF","FOREST_BOOK_PAGED_HOST_SLOT","FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT",
                "FOREST_BOOK_COMPACT_SOLO_SLOT","FOREST_FIELDBOOK_COMPACT_SOLO","FOREST_PERF_RENDER",
                "FOREST_PERF_OCCLUSION","FOREST_SNOW_PAGES"].iter().any(|k|env::var_os(k).is_some()){
            return Err("HD walking capture requires isolated ordinary V2 local Solo without other proofs or rendering trials".into());
        }
        let root=PathBuf::from(env::var_os("FOREST_ASSET_ROOT").ok_or("explicit private asset root required")?);
        if !root.is_absolute()||!root.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.contains("500k"))
            ||!root.join(".fleet-500k-preflight.json").is_file(){return Err("HD walking capture requires verified private 500k asset stage".into());}
        // The actual road-walk installer independently validates the selected
        // loaded non-Sandbox economy, authority and verified actual route.
        let frames=PathBuf::from(env::var_os("FOREST_PERF_FRAMES").ok_or("explicit HD frames path required")?);
        let slot=PathBuf::from(env::var_os("FOREST_BOOK_PAGED_V2_SOLO_SLOT").ok_or("explicit private V2 slot required")?);
        let cwd=env::current_dir().map_err(|e|e.to_string())?.canonicalize().map_err(|e|e.to_string())?;
        let bytes=check_hd_walk_paths(&cwd,&frames,&slot,trace.as_deref())?;
        // Reject outside user's home and never reuse a real or alias checkpoint.
        let private=crate::private_join_path(&slot)?;
        if private!=slot.parent().ok_or("invalid HD slot parent")?.canonicalize().map_err(|e|e.to_string())?.join(slot.file_name().ok_or("invalid HD slot filename")?)
            ||!absent_path(&private){return Err("HD walking capture requires absent canonical private slot".into());}
        let now=Instant::now();
        Ok(Self{kind:if heat{BoundedCaptureKind::HdHeat}else{BoundedCaptureKind::HdWalk},path:trace,goal:Duration::from_secs(seconds),started:now,first_play:None,
            play_frames:0,last_stat:now,bytes:Some(bytes),stopped:false})
    }
}
fn hd_heat_trace_selector(proof:&str)->bool{
    const TOOLS:[&str;14]=["atem","feuerstock","feuerzeug","sturmfeuerzeug","bunsenbrenner",
        "unkrautbrenner","doppel_unkrautbrenner","flammenwerfer","grosser_flammenwerfer",
        "lava_gun","lavawerfer","plasmapistole","plasmagewehr","plasmawerfer"];
    proof.strip_prefix("heat:").and_then(|v|v.strip_suffix(":trace")).is_some_and(|id|TOOLS.contains(&id))
}
fn check_hd_trace_mode(feature:bool,markers:bool,path:bool)->Result<(),String>{
    if feature&&(!markers||!path){return Err("HD diagnostic build requires explicit Chrome output and marker flag; never launch it as ordinary QA".into());}
    if !feature&&(markers||path){return Err("normal HD timing must not request Chrome trace or markers".into());}
    Ok(())
}
fn absent_path(path:&std::path::Path)->bool{
    matches!(std::fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn check_hd_walk_paths(cwd:&std::path::Path,frames:&std::path::Path,slot:&std::path::Path,
    trace:Option<&std::path::Path>)->Result<u64,String>{
    use std::path::Path;
    if !cwd.is_absolute()||!cwd.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.starts_with("road-walk-")){
        return Err("HD capture requires new private road-walk-* run directory".into());
    }
    let sibling=|p:&Path,name:&str|p.is_absolute()&&p.file_name().and_then(|n|n.to_str())==Some(name)
        &&p.parent().and_then(|p|p.canonicalize().ok()).as_deref()==Some(cwd);
    if !sibling(frames,"frames.csv")||!absent_path(frames)
        ||!sibling(slot,"fleet-v2.forest-globe-paged-extended-solo-checkpoint")||!absent_path(slot){
        return Err("HD capture requires fresh sibling frames.csv and absent exact V2 checkpoint".into());
    }
    if let Some(trace)=trace{
        if !sibling(trace,"chrome-cpu.json"){return Err("HD Chrome capture requires dedicated sibling output".into());}
        // The compiled Bevy LogPlugin has already opened its writer. External
        // launch preflight MUST verify absence and exact path before app start.
        let meta=std::fs::symlink_metadata(trace).map_err(|_|"Chrome writer did not create its trace file")?;
        if !meta.file_type().is_file()||meta.file_type().is_symlink(){return Err("HD Chrome output is not regular file".into());}
        Ok(meta.len())
    }else{Ok(0)}
}
fn bounded_trace_stop(mut bounded:ResMut<BoundedTrace>,mut frames:ResMut<FrameTrace>,
    hd_walk:Option<Res<crate::forest_road_walk_proof::WalkProof>>,
    hd_heat:Option<Res<crate::forest_road_walk_proof::HeatProof>>,
    native_frame:Option<Res<bevy::diagnostic::FrameCount>>,mut exit:MessageWriter<AppExit>){
    if bounded.stopped{return;}
    let now=Instant::now();
    let heat_native=HD_HEAT_ARM_NATIVE.load(Ordering::Relaxed);
    let heat_app=HD_HEAT_ARM_APP.load(Ordering::Relaxed);
    let hd_armed=match bounded.kind{
        BoundedCaptureKind::HdWalk=>HD_WALK_ARMED.load(Ordering::Relaxed),
        BoundedCaptureKind::HdHeat=>heat_native!=0,
        BoundedCaptureKind::LegacyChrome=>false,
    };
    let hd_missing_row=hd_armed&&frames.last_written_frame!=Some(frames.frame);
    let heat_arm_mismatch=bounded.kind==BoundedCaptureKind::HdHeat&&hd_armed
        &&(heat_app==0||(bounded.first_play.is_none()&&heat_app!=frames.frame));
    let active=match bounded.kind{
        BoundedCaptureKind::LegacyChrome=>frames.last_play_frame==Some(frames.frame)&&!frames.failed,
        // Count all real intervals once armed, including a real temporary
        // readiness drop or loading transition (not just successful frames).
        BoundedCaptureKind::HdWalk|BoundedCaptureKind::HdHeat=>hd_armed&&!frames.failed&&!hd_missing_row&&!heat_arm_mismatch,
    };
    if active{
        if bounded.first_play.is_none(){
            bounded.first_play=Some(now);
            if bounded.kind==BoundedCaptureKind::HdWalk{println!("FOREST_PERF_HD_WALK_START app_frame={}",frames.frame);}
            if bounded.kind==BoundedCaptureKind::HdHeat{println!("FOREST_PERF_HD_HEAT_START app_frame={} native_frame={}",frames.frame,heat_native-1);}
        }
        bounded.play_frames=bounded.play_frames.saturating_add(1);
    }
    if now.duration_since(bounded.last_stat)>=Duration::from_millis(100){
        bounded.last_stat=now;
        bounded.bytes=match bounded.path.as_ref(){Some(path)=>std::fs::symlink_metadata(path).ok()
            .filter(|m|m.file_type().is_file()&&!m.file_type().is_symlink()).map(|m|m.len()),None=>Some(0)};
    }
    let elapsed=now.duration_since(bounded.started);
    let play=bounded.first_play.map(|start|now.duration_since(start));
    let reason=if bounded.kind==BoundedCaptureKind::HdHeat&&crate::forest_road_walk_proof::hd_heat_trace_failed(hd_heat.as_deref()){
        Some("native_heat_fault")
    }else if heat_arm_mismatch{Some("heat_arm_frame_mismatch")}
    else{cutoff_reason(elapsed,play,bounded.goal,bounded.play_frames,bounded.bytes,frames.failed||hd_missing_row)};
    if let Some(reason)=reason{
        bounded.stopped=true;
        let flush_ok=match frames.out.flush(){Ok(())=>true,Err(err)=>{eprintln!("FOREST_PERF bounded CSV flush failed: {err}");false}};
        // This is a timing cutoff, never a complete walk or visual proof.
        if bounded.kind==BoundedCaptureKind::HdWalk{
            let stop=if !flush_ok{"frame_csv_failed"}else if reason=="play_budget"{"walk_budget"}else{reason};
            println!("FOREST_PERF_HD_WALK_CUTOFF reason={stop} app_frame={} walk_frames={} elapsed_ms={} trace_bytes={}",
                frames.frame,bounded.play_frames,elapsed.as_millis(),bounded.bytes.unwrap_or(0));
            let actual_route=crate::forest_road_walk_proof::hd_walk_trace_summary(hd_walk.as_deref(),stop);
            exit.write(if stop=="walk_budget"&&actual_route{AppExit::Success}else{AppExit::error()});
        }else if bounded.kind==BoundedCaptureKind::HdHeat{
            let stop=if !flush_ok{"frame_csv_failed"}else if reason=="play_budget"{"heat_budget"}else{reason};
            println!("FOREST_PERF_HD_HEAT_CUTOFF reason={stop} app_frame={} native_frame={:?} heat_frames={} elapsed_ms={} trace_bytes={}",
                frames.frame,native_frame.as_deref().map(|f|f.0),bounded.play_frames,elapsed.as_millis(),bounded.bytes.unwrap_or(0));
            let valid=crate::forest_road_walk_proof::hd_heat_trace_summary(hd_heat.as_deref(),stop);
            exit.write(if stop=="heat_budget"&&valid{AppExit::Success}else{AppExit::error()});
        }else{
            println!("FOREST_PERF_BOUNDED_CUTOFF reason={} play_frames={} elapsed_ms={} trace_bytes={}",
                reason,bounded.play_frames,elapsed.as_millis(),bounded.bytes.unwrap_or(0));
            // Preserve legacy cutoff semantics for archived comparisons.
            exit.write(AppExit::Success);
        }
    }
}
#[cfg(test)]
mod bounded_trace_tests{
    use super::*;
    #[test]
    fn hd_heat_selector_is_catalog_exact_and_trace_only(){
        for id in ["atem","lava_gun","plasmawerfer"]{assert!(hd_heat_trace_selector(&format!("heat:{id}:trace")));}
        for value in ["trace","heat","heat:lava_gun","heat:lava_gun:stress","heat:lava_gun:control","heat:lava_gun:remote:trace","heat:unknown:trace","heat::trace"]{
            assert!(!hd_heat_trace_selector(value),"{value}");
        }
    }
    #[test]
    fn hd_trace_mode_is_fail_closed(){
        assert!(check_hd_trace_mode(false,false,false).is_ok());
        assert!(check_hd_trace_mode(true,true,true).is_ok());
        for (f,m,p) in [(false,true,false),(false,false,true),(false,true,true),(true,false,false),(true,true,false),(true,false,true)]{
            assert!(check_hd_trace_mode(f,m,p).is_err());
        }
    }
    #[test]
    fn hd_paths_are_exact_fresh_siblings(){
        let tmp=std::env::temp_dir().join(format!("road-walk-frame-probe-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&tmp).unwrap();
        let root=tmp.canonicalize().unwrap();
        let frames=root.join("frames.csv");let slot=root.join("fleet-v2.forest-globe-paged-extended-solo-checkpoint");let chrome=root.join("chrome-cpu.json");
        assert_eq!(check_hd_walk_paths(&root,&frames,&slot,None).unwrap(),0);
        assert!(check_hd_walk_paths(&root,&frames,&slot,Some(&chrome)).is_err());
        std::fs::write(&chrome,b"abc").unwrap();assert_eq!(check_hd_walk_paths(&root,&frames,&slot,Some(&chrome)).unwrap(),3);
        assert!(check_hd_walk_paths(&root,&root.join("foreign.csv"),&slot,None).is_err());
        assert!(check_hd_walk_paths(&root,&frames,&root.join("other.save"),None).is_err());
        assert!(check_hd_walk_paths(&root,&frames,&slot,Some(&root.join("other.json"))).is_err());
        std::fs::write(&frames,b"prior").unwrap();assert!(check_hd_walk_paths(&root,&frames,&slot,None).is_err());std::fs::remove_file(&frames).unwrap();
        std::fs::write(&slot,b"prior").unwrap();assert!(check_hd_walk_paths(&root,&frames,&slot,None).is_err());std::fs::remove_file(&slot).unwrap();
        std::fs::remove_file(&chrome).unwrap();std::fs::remove_dir(&root).unwrap();
    }
    #[test]
    fn actual_play_and_safety_budgets_are_distinct(){
        let sec=Duration::from_secs;
        let check=|overall:u64,play:Option<u64>,frames:u64,bytes:Option<u64>,failed:bool|cutoff_reason(sec(overall),play.map(sec),sec(10),frames,bytes,failed);
        assert_eq!(check(15,Some(10),30,Some(1),false),Some("play_budget"));
        assert_eq!(check(15,Some(10),29,Some(1),false),None);
        assert_eq!(check(15,Some(9),100,Some(1),false),None);
        assert_eq!(check(59,None,0,Some(1),false),None);
        assert_eq!(check(60,None,0,Some(1),false),Some("overall_60s"));
        assert_eq!(check(1,None,0,Some(BOUNDED_TRACE_HIGH_WATER),false),Some("trace_high_water"));
        assert_eq!(check(1,None,0,None,false),Some("trace_stat_unavailable"));
        assert_eq!(check(1,None,0,Some(1),true),Some("frame_csv_failed"));
    }
}

/// Separate diagnostic run: actual Bevy render spans, not inferred from app FPS.
/// Timestamp queries/readback can perturb timings; disable for the A/B pacing run.
#[derive(Resource)]
struct RenderTrace {
    out: BufWriter<std::fs::File>,
    start: Instant,
    last: std::collections::HashMap<String, bevy::platform::time::Instant>,
    frame: u64,
    failed: bool,
}

fn install_render(app: &mut App) {
    use bevy::render::diagnostic::RenderDiagnosticsPlugin;
    let Some(path) = std::env::var_os("FOREST_PERF_RENDER") else {
        return;
    };
    let file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(f) => f,
        Err(err) => {
            eprintln!("FOREST_PERF render diagnostics unavailable: {err}");
            return;
        }
    };
    let mut out = BufWriter::with_capacity(64 * 1024, file);
    if let Err(err) = writeln!(out, "read_frame,elapsed_ns,path,span_ms") {
        eprintln!("FOREST_PERF render diagnostic header unavailable: {err}");
        return;
    }
    if !app.is_plugin_added::<RenderDiagnosticsPlugin>() {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render_app.add_systems(bevy::render::Render, report_timestamp_features);
    } else {
        eprintln!("FOREST_PERF_GPU no RenderApp; GPU timing unavailable");
    }
    app.insert_resource(RenderTrace {
        out,
        start: Instant::now(),
        last: Default::default(),
        frame: 0,
        failed: false,
    })
    .add_systems(Last, render_spans);
}

fn render_spans(
    mut trace: ResMut<RenderTrace>,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
) {
    if trace.failed {
        return;
    }
    trace.frame += 1;
    let frame = trace.frame;
    let elapsed = trace.start.elapsed().as_nanos();
    for diagnostic in diagnostics.iter() {
        let path = diagnostic.path().as_str();
        if !path.starts_with("render/")
            || !(path.ends_with("/elapsed_gpu") || path.ends_with("/elapsed_cpu"))
        {
            continue;
        }
        let Some(m) = diagnostic.measurement() else {
            continue;
        };
        if !m.value.is_finite() || m.value < 0. {
            continue;
        }
        if let Some(last) = trace.last.get_mut(path) {
            if *last == m.time {
                continue;
            }
            *last = m.time;
        } else {
            trace.last.insert(path.to_owned(), m.time);
        }
        // Paths are engine labels, but quote them as normal CSV regardless.
        if let Err(err) = writeln!(
            trace.out,
            "{frame},{elapsed},\"{}\",{}",
            path.replace('"', "\"\""),
            m.value
        ) {
            trace.failed = true;
            eprintln!("FOREST_PERF render diagnostics stopped: {err}");
            return;
        }
    }
    if frame % 120 == 0 {
        if let Err(err) = trace.out.flush() {
            trace.failed = true;
            eprintln!("FOREST_PERF render diagnostics flush stopped: {err}");
        }
    }
}

fn report_timestamp_features(
    device: Res<bevy::render::renderer::RenderDevice>,
    mut reported: Local<bool>,
) {
    if *reported {
        return;
    }
    *reported = true;
    use bevy::render::render_resource::WgpuFeatures as F;
    let features = device.features();
    eprintln!(
        "FOREST_PERF_GPU timestamp_query={} inside_passes={} inside_encoders={}",
        features.contains(F::TIMESTAMP_QUERY),
        features.contains(F::TIMESTAMP_QUERY_INSIDE_PASSES),
        features.contains(F::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    );
}

// Explicit A/B experiment only: absent flag means the shipping/default camera
// owner is untouched. Keep DepthPrepass-only separate from GPU occlusion.
use bevy::core_pipeline::prepass::{DepthPrepass, DeferredPrepass};
use bevy::render::{
    batching::gpu_preprocessing::GpuPreprocessingSupport,
    occlusion_culling::OcclusionCulling,
    renderer::{RenderAdapter, RenderDevice},
    view::NoIndirectDrawing,
};
#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum OcclusionTrial { Depth, Occlusion }
#[derive(Resource)]
struct TrialSupport(bool);
#[derive(Component)]
struct TrialDepth;
#[derive(Component)]
struct TrialOcclusion;
fn install_occlusion(app: &mut App) {
    let mode=match std::env::var("FOREST_PERF_OCCLUSION").as_deref(){
        Ok("depth")=>OcclusionTrial::Depth,
        Ok("occlusion")=>OcclusionTrial::Occlusion,
        Ok(other)=>{eprintln!("FOREST_PERF_OCCLUSION unknown mode {other}");return;},
        Err(_)=>return,
    };
    app.insert_resource(mode)
        .add_systems(Startup, check_occlusion_device)
        .add_systems(PostUpdate, apply_occlusion_trial);
}
fn check_occlusion_device(world:&mut World){
    let support=world.contains_resource::<RenderDevice>()
        && world.contains_resource::<RenderAdapter>()
        && GpuPreprocessingSupport::from_world(world).is_culling_supported();
    eprintln!("FOREST_PERF_OCCLUSION gpu_culling_supported={support}");
    world.insert_resource(TrialSupport(support));
}
fn apply_occlusion_trial(
    mut commands: Commands,
    trial: Res<OcclusionTrial>,
    support: Option<Res<TrialSupport>>,
    play: Option<Res<crate::NativeSessionPlay>>,
    cameras: Query<(Entity,&Camera,Has<DepthPrepass>,Has<DeferredPrepass>,Has<NoIndirectDrawing>,
        Has<OcclusionCulling>,Has<TrialDepth>,Has<TrialOcclusion>),
        (With<Camera3d>, Or<(With<crate::GlobalCamera>,With<crate::native_split_camera::SplitPartnerCamera>)>)>,
){
    for (id,camera,depth,deferred,no_indirect,occ,owned_depth,owned_occ) in &cameras {
        let allowed=play.is_some() && camera.is_active && !deferred && !no_indirect
            && (*trial==OcclusionTrial::Depth || support.as_ref().is_some_and(|s|s.0));
        if !allowed {
            if owned_occ {commands.entity(id).remove::<(TrialOcclusion,OcclusionCulling)>();}
            if owned_depth {commands.entity(id).remove::<(TrialDepth,DepthPrepass)>();}
            continue;
        }
        if !depth {
            commands.entity(id).insert((TrialDepth,DepthPrepass));
        }
        if *trial==OcclusionTrial::Occlusion && !occ {
            commands.entity(id).insert((TrialOcclusion,OcclusionCulling));
            eprintln!("FOREST_PERF_OCCLUSION enabled camera={id:?}");
        }
    }
}
