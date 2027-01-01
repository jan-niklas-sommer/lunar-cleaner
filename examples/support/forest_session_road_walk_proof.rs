//! Explicit private native V2 HD Solo slow-walk visual regression probe.
//! Uses real FieldIntent and the already admitted ordinary movement queue.
use super::*;
use bevy::diagnostic::FrameCount;
use bevy::{
    camera::{
        RenderTarget,
        visibility::{RenderLayers, VisibleEntities},
    },
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess};
use std::{
    io::{BufWriter, Write},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
const FLAG: &str = "FOREST_ROAD_WALK_PROOF";
const SLOT: &str = "fleet-v2.forest-globe-paged-extended-solo-checkpoint";
const MAX_SAMPLE_SHOTS: usize = 48;
const MAX_EVENT_SHOTS: usize = 48;
const WALK_LIMIT: f64 = 34.;
const MIN_WALK: f64 = 20.;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Gates {
    camera: bool,
    layer: bool,
    center: bool,
    ground: bool,
    snow: bool,
    objects: bool,
    foot: bool,
    road_ack: bool,
}
#[derive(Default)]
struct WalkCount {
    previous: Option<DVec3>,
    origin: Option<DVec3>,
    distance: f64,
    net: f64,
    frames: u64,
    offered: u64,
    blocked: u64,
    transitions: u64,
    inactive: u64,
    road_revisions: u64,
    last_key: Option<DecorPresentationKey>,
    last_gates: Option<Gates>,
}
impl WalkCount {
    fn frame(
        &mut self,
        body: Option<DVec3>,
        gates: Gates,
        key: Option<DecorPresentationKey>,
    ) -> Result<bool, String> {
        self.frames += 1;
        if let Some(body) = body {
            if !body.is_finite() {
                return Err("non-finite confirmed walking body".into());
            }
            if let Some(previous) = self.previous {
                let step = body.distance(previous);
                if step > 2. {
                    return Err(format!("nonordinary body step {step}"));
                }
                self.distance += step;
            }
            let start = *self.origin.get_or_insert(body);
            self.net = body.distance(start);
            self.previous = Some(body);
        }
        if self.last_key.is_some() && key != self.last_key {
            self.road_revisions += 1;
        }
        self.last_key = key;
        let changed = self.last_gates.as_ref().is_some_and(|old| *old != gates);
        if changed {
            self.transitions += 1;
        }
        if !gates.camera || !gates.layer {
            self.inactive += 1;
        }
        self.last_gates = Some(gates);
        Ok(changed)
    }
}
#[derive(Clone, Copy, Debug)]
struct PhysicalOffer {
    forward: f64,
    right: f64,
    yaw: f64,
    pitch: f64,
    sprint: bool,
    crouch: bool,
    jump: bool,
    heat: bool,
}
impl PhysicalOffer {
    fn from_input(i: &RuntimeInput) -> Self {
        let m = &i.movement;
        Self {
            forward: m.forward,
            right: m.right,
            yaw: m.yaw_rad,
            pitch: m.pitch_rad,
            sprint: m.sprint,
            crouch: m.crouch,
            jump: m.jump_pressed,
            heat: i.heat_held,
        }
    }
    fn interactive(self) -> bool {
        self.forward != 0.
            || self.right != 0.
            || self.yaw != 0.
            || self.pitch != 0.
            || self.sprint
            || self.crouch
            || self.jump
            || self.heat
    }
    fn walk(self) -> bool {
        self.forward != 0. || self.right != 0.
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CaptureReceipt {
    native_frame: u32,
    proof_frame: u64,
    path: PathBuf,
}
#[derive(Default)]
struct CaptureLedger {
    last: Option<CaptureReceipt>,
    requested: usize,
}
impl CaptureLedger {
    /// Bevy allows one request per render target in an actual frame. The
    /// local proof counter can advance within that same PostUpdate call.
    fn admit(
        &mut self,
        native_frame: u32,
        proof_frame: u64,
        path: PathBuf,
        can_request: bool,
    ) -> Option<(CaptureReceipt, bool)> {
        if let Some(old) = self
            .last
            .as_ref()
            .filter(|r| r.native_frame == native_frame)
        {
            return Some((old.clone(), false));
        }
        if !can_request {
            return None;
        }
        let receipt = CaptureReceipt {
            native_frame,
            proof_frame,
            path,
        };
        self.last = Some(receipt.clone());
        self.requested += 1;
        Some((receipt, true))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkProofMode {
    Visual,
    Trace,
    Heat,
    HeatTool,
}
fn proof_mode(
    value: &std::ffi::OsStr,
    product: bool,
    shipping: bool,
    trace_build: bool,
) -> Result<WalkProofMode, String> {
    if product || shipping {
        return Err("road walk proof is explicit development-only".into());
    }
    match value.to_str() {
        Some("1") => Ok(WalkProofMode::Visual),
        // The same low-overhead walk route works in normal and diagnostic builds.
        Some("trace") => Ok(WalkProofMode::Trace),
        Some("heat") if !trace_build => Ok(WalkProofMode::Heat),
        Some(v) if parse_tool_mode(v).is_some_and(|(_,_,mode)| (mode==BurstMode::Trace)==trace_build) => Ok(WalkProofMode::HeatTool),
        _ => Err("road walk proof requires explicit 1, trace, heat, or heat:<catalog-id>[:remote|:stress|:control|:trace]".into()),
    }
}
#[derive(Resource)]
pub(super) struct WalkProof {
    mode: WalkProofMode,
    trace_armed: bool,
    trace_route_complete: bool,
    start: Instant,
    observed_start: Option<Instant>,
    walk_start: Option<Instant>,
    last_ready_report: Instant,
    manual_frames: u64,
    manual_interaction: bool,
    queued_this: bool,
    queued_dt_s: Option<f64>,
    script_this: bool,
    physical_this: Option<PhysicalOffer>,
    raw_this: (bool, Vec2, bool),
    finished: bool,
    asked: bool,
    slot: PathBuf,
    size: String,
    log: Option<BufWriter<std::fs::File>>,
    out: PathBuf,
    route: Vec<DVec3>,
    at: usize,
    counts: WalkCount,
    capture_press: bool,
    offered_this: bool,
    enabled_this: bool,
    paused_this: bool,
    sample_shots: usize,
    event_shots: usize,
    pending: Arc<AtomicUsize>,
    complete: Arc<AtomicUsize>,
    captures: CaptureLedger,
    final_capture: Option<CaptureReceipt>,
    finishing: Option<(Instant, bool)>,
    last_sample_distance: f64,
}
fn absent(p: &Path) -> bool {
    matches!(std::fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

pub(super) fn install(app: &mut App, root: &Path, product: bool) -> Result<(), String> {
    let Some(value) = std::env::var_os(FLAG) else {
        return Ok(());
    };
    let mode = proof_mode(
        value.as_os_str(),
        product,
        cfg!(feature = "shipping"),
        cfg!(feature = "perf-chrome-trace"),
    )?;
    for flag in [
        "FOREST_STATION_NATIVE_QA",
        "FOREST_PLANET_GENERATION_V2",
        "FOREST_FIELDBOOK",
        "FOREST_FIELDBOOK_PAGED_GROUND",
    ] {
        if std::env::var(flag).as_deref() != Ok("1") {
            return Err(format!("road walk requires {flag}=1"));
        }
    }
    if std::env::var("FOREST_SESSION_NETWORK_SCOPE").as_deref() != Ok("local")
        || [
            "FOREST_SESSION_ROLE",
            "FOREST_STATION_NATIVE_AUTOPROOF",
            "FOREST_STATION_NATIVE_SAVE_CREATE",
            "FOREST_STATION_NATIVE_SAVE_RESTORE",
            "FOREST_LIFE_PROOF",
            "FOREST_GLOBAL_PROOF",
            "FOREST_BOOK_PAGED_HOST_SLOT",
            "FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT",
        ]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        return Err(
            "road walk requires isolated fresh local Fieldbook Solo without other proofs".into(),
        );
    }
    let size = std::env::var("FOREST_PLANET_SIZE").map_err(|_| "missing selected V2 size")?;
    if !matches!(size.as_str(), "small" | "medium" | "large") {
        return Err("invalid V2 size".into());
    }
    let slot = PathBuf::from(
        std::env::var_os("FOREST_BOOK_PAGED_V2_SOLO_SLOT").ok_or("missing dedicated V2 slot")?,
    );
    let out = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if slot.file_name().and_then(|v| v.to_str()) != Some(SLOT)
        || slot.parent().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&out)
        || !absent(&slot)
        || !out
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.starts_with("road-walk-"))
    {
        return Err(
            "road walk requires a new private road-walk-* run and absent exact checkpoint".into(),
        );
    }
    if !root
        .file_name()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.contains("500k"))
        || !root.join(".fleet-500k-preflight.json").is_file()
    {
        return Err("road walk requires verified private 500k asset stage".into());
    }
    let economy = ForestEconomy::load_for_extended(root, true)?;
    if economy.sandbox() || economy.persistence_terms().0.to_bits() != 500_000f64.to_bits() {
        return Err("road walk requires ordinary non-Sandbox 500k economy".into());
    }
    if matches!(mode,WalkProofMode::Heat|WalkProofMode::HeatTool) {
        let tool=if mode==WalkProofMode::HeatTool{value.to_str().and_then(parse_tool_mode)}else{None};
        return install_heat(app, slot, out, &size, &economy,tool);
    }
    let log = if mode == WalkProofMode::Trace {
        let seconds = std::env::var("FOREST_PERF_BOUNDED_SECONDS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let frames = PathBuf::from(
            std::env::var_os("FOREST_PERF_FRAMES")
                .ok_or("trace walk requires explicit private frame CSV")?,
        );
        if !seconds.is_some_and(|s| (8..=12).contains(&s))
            || !frames.is_absolute()
            || frames.parent().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&out)
            || !absent(&frames)
        {
            return Err("trace walk requires bounded 8..12s and absent private frame CSV".into());
        }
        None
    } else {
        let mut log = BufWriter::new(
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(out.join("walk-frames.tsv"))
                .map_err(|e| e.to_string())?,
        );
        writeln!(log,"frame\telapsed_ms\tframe_real_dt_s\tqueued_dt_s\tconfirmed_body\tconfirmed_heading\tconfirmed_camera_forward\tdistance_m\tnet_m\tinput_enabled\tinput_paused\tinput_offered\tqueue_present\tphysical_pre_script\traw_wasd_mouse_heat\tmanual_interaction\tscripted_this\tworld_camera\tworld_layer\tcenter\tground\tsnow_usable\tobject_current\towner_foot_current\troad_ack_current\tsnow_exact\tsnow_dirty\tstream_tick\tstream_active\tstream_desired\troad_worker_busy\tbridge_key\tbridge_applied\troad_applied\tother_active_cameras\troad_error").map_err(|e|e.to_string())?;
        log.flush().map_err(|e| e.to_string())?;
        Some(log)
    };
    app.insert_resource(WalkProof {
        mode,
        trace_armed: false,
        trace_route_complete: false,
        start: Instant::now(),
        observed_start: None,
        walk_start: None,
        last_ready_report: Instant::now(),
        manual_frames: 0,
        manual_interaction: false,
        queued_this: false,
        queued_dt_s: None,
        script_this: false,
        physical_this: None,
        raw_this: (false, Vec2::ZERO, false),
        finished: false,
        asked: false,
        slot,
        size,
        log,
        out,
        route: Vec::new(),
        at: 0,
        counts: default(),
        capture_press: false,
        offered_this: false,
        enabled_this: false,
        paused_this: false,
        sample_shots: 0,
        event_shots: 0,
        pending: default(),
        complete: default(),
        captures: default(),
        final_capture: None,
        finishing: None,
        last_sample_distance: -10.,
    });
    app.add_systems(
        Update,
        capture_input
            .after(native_fresh_homebase_view)
            .before(native_session_input),
    )
    .add_systems(
        Update,
        steer
            .after(native_session_input)
            .before(native_session_dispatch),
    )
    .add_systems(
        PostUpdate,
        observe
            .after(native_book::NativeBookVisibilityReady)
            .after(cozy_menu::loading::Paint)
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
    Ok(())
}

// Separate, explicitly requested ordinary HD Solo plasma regression. No
// screenshots, scene gates or game receipts are synthesized. This observes
// the existing queue/canonical tick; it never creates another gameplay tick.
const HEAT_TOOL:&str="plasmagewehr";
const ALL_HEAT_TOOL_IDS:[&str;14]=[
    "atem","feuerstock","feuerzeug","sturmfeuerzeug","bunsenbrenner",
    "unkrautbrenner","doppel_unkrautbrenner","flammenwerfer","grosser_flammenwerfer",
    "lava_gun","lavawerfer","plasmapistole","plasmagewehr","plasmawerfer",
];
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
enum BurstMode{#[default] Quick,Stress,Control,Trace}
fn parse_tool_mode(value:&str)->Option<(&str,bool,BurstMode)>{
    let raw=value.strip_prefix("heat:")?;
    let (id,remote,mode)=if let Some(id)=raw.strip_suffix(":remote"){(id,true,BurstMode::Quick)}
        else if let Some(id)=raw.strip_suffix(":stress"){(id,false,BurstMode::Stress)}
        else if let Some(id)=raw.strip_suffix(":control"){(id,false,BurstMode::Control)}
        else if let Some(id)=raw.strip_suffix(":trace"){(id,false,BurstMode::Trace)}else{(raw,false,BurstMode::Quick)};
    ALL_HEAT_TOOL_IDS.contains(&id).then_some((id,remote,mode))
}
const BURST_WALL_MIN:Duration=Duration::from_secs(10);
const TIMING_ROW_LIMIT:usize=16000;
const TIMING_HEADER:&str="native_frame\telapsed_ns\tapp_gap_ns\tphase\ttool\tinput_held\tinput_offered\tinput_consumed\tpending\tsource\tarea_m2\tbody_step_m\tlook_step_rad\tscreenshot\tfocused\tcamera\tlayer\tvisible\tqueued_dt_s\tstaged\tfoot_dirty\tcontrol\n";
#[derive(Default)]
struct BurstTiming{
    samples:Vec<String>,start:Option<Instant>,previous:Option<(Instant,u32,DVec3,DVec3)>,
    offered:bool,queue_dt:f64,consumed_count:usize,screenshot:bool,
}
impl BurstTiming{
    fn complete_wall(&self)->bool{self.start.is_some_and(|t|t.elapsed()>=BURST_WALL_MIN)}
    fn flush(&self,path:&Path)->Result<(),String>{
        let file=std::fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(|e|e.to_string())?;
        let mut writer=BufWriter::new(file);writer.write_all(TIMING_HEADER.as_bytes()).map_err(|e|e.to_string())?;
        for row in &self.samples{writer.write_all(row.as_bytes()).map_err(|e|e.to_string())?;}
        writer.flush().map_err(|e|e.to_string())
    }
}

const REPORTED_USER_HEAT_CHUNK:ChunkId=ChunkId(18185);
const HEAT_MAX_SHOTS:usize=8;
fn pinned_heat_chunk(pinned:Option<ChunkId>,actual:Option<ChunkId>)->Option<ChunkId>{
    let actual=actual?;
    if pinned.is_none_or(|old|old==actual){Some(actual)}else{None}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum HeatPhase{Release,Shop,Purchase,Resume,EquipOnly,Aim,Impact,Recover,Seek,Burst,Drain}
#[derive(Clone,Copy,Debug)]
struct HeatBaseline{area:f64,source:u64,balance:f64,frontier:u64}
#[derive(Clone,Copy,Debug)]
struct HeatImpact{serial:u64,point:DVec3,area:f64,source:u64,delta:f64}
#[derive(Clone,Copy)]
struct PendingMotionWitness{
    before:HeatBaseline,clock:crate::global_world_time::WorldTimeSnapshot,
    body:DVec3,look:DVec3,
}
#[derive(Default)]
struct PendingHeatMotion{
    pending_frames:u32,eligible_frames:u32,offers:u32,offered_m:f64,
    moved_m:f64,look_rad:f64,origin:Option<DVec3>,before:Option<PendingMotionWitness>,
    checked:u32,missing_clock:u32,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum VisualReceiver{Ground,Object,Vegetation}
#[derive(Default)]
struct VisualContinuity{
    target:Option<VisualReceiver>,expected:u64,ground:u64,object:u64,blocked:u64,miss:u64,unavailable:u64,drawn:u64,
    missing:u64,bad_endpoint:u64,bad_mount:u64,mount_jump:u64,invalid_read:u64,positive_object_ticks:u64,positive_objects:u64,
    neutral_prefix:u64,transition_expected:u64,transition_drawn:u64,transition_missing:u64,transition_uncertified:u64,
    object_points:std::collections::VecDeque<DVec3>,
    last_object_target:Option<ObjectFrostContact>,last_mount:Option<(u32,Vec3,Vec3,DVec3,bool)>,
    tick_target:Option<(u32,global_session_bridge::SessionHeatTarget)>,started:bool,held_samples:u64,
    first_failure:bool,first_screenshot:bool,last_ok:Option<bool>,
}
impl VisualContinuity{
    fn object_mode(&self)->bool{matches!(self.target,Some(VisualReceiver::Object|VisualReceiver::Vegetation))}
    fn passed(&self)->bool{
        self.target.is_none()||(self.expected>=20&&self.drawn==self.expected&&self.missing==0&&self.bad_endpoint==0&&self.bad_mount==0&&self.mount_jump==0&&self.unavailable==0&&self.invalid_read==0
            &&self.transition_drawn==self.transition_expected&&self.transition_missing==0&&self.transition_uncertified==0
            &&match self.target{Some(VisualReceiver::Ground)=>self.ground>=20,Some(VisualReceiver::Object|VisualReceiver::Vegetation)=>self.object>=20&&self.positive_object_ticks>0,None=>true})
    }
}
#[derive(Default)]
struct ToolBurst{
    remote:bool,configured:bool,crouch:bool,hold_min_s:f64,held_s:f64,offered:u32,
    mode:BurstMode,timing:BurstTiming,trace_armed:bool,visual:VisualContinuity,
    held_button:bool,offers_while_pending:u32,receipt_ticks:u32,moved_m:f64,look_rad:f64,
    pending_before:Option<PendingMotionWitness>,pending_moved_m:f64,pending_look_rad:f64,
    motion_before:Option<(DVec3,DVec3,bool)>,route:Vec<DVec3>,at:usize,
    // Snapshot real already-drawable resident rows before any trigger.
    // Receipt centers are matched back to these exact row versions.
    rows:std::collections::BTreeMap<ChunkId,(u64,u64)>,
    hits:std::collections::BTreeSet<ChunkId>,
    inflight:std::collections::BTreeSet<u64>,launches:u32,cancelled:u32,
    completed:u32,foot_dirty:u64,remote_dirty:u64,first_blank:bool,
    last_source:Option<u64>,last_area:Option<f64>,last_release:Option<(u64,u64)>,
}
impl ToolBurst{
    fn enough(&self,receipts:usize)->bool{
        if self.mode==BurstMode::Control{return receipts==0&&self.timing.complete_wall()&&self.moved_m>0.015&&self.look_rad>0.001;}
        if self.mode==BurstMode::Stress&&!self.timing.complete_wall(){return false;}
        if self.visual.object_mode(){return self.visual.positive_object_ticks>0&&self.moved_m>0.015&&self.look_rad>0.001;}
        receipts>=2&&self.receipt_ticks>=2&&self.held_s>=self.hold_min_s
            &&self.moved_m>0.015&&self.look_rad>0.001
            &&(!self.configured||self.completed>=2)
    }
}
const HUD_DOCKS:[&str;6]=[
    "A Little Warmer HUD Wallet","A Little Warmer HUD Goal","A Little Warmer HUD Radio",
    "A Little Warmer HUD Device","A Little Warmer HUD Scan","A Little Warmer HUD Aim",
];
const HUD_LABEL_MIN:[usize;6]=[1,1,1,2,3,0];
#[derive(Default)]
struct HudContinuity{
    enabled:bool,roots:[Option<Entity>;6],expected:u64,clean:u64,pending:u64,pending_clean:u64,
    blank:u64,all_missing:u64,snapshot_missing:u64,layout_missing:u64,
    pending_blank:u64,world_visible_blank:u64,physical_wait_blank:u64,
    longest_blank:u64,consecutive_blank:u64,first_blank:bool,first_screenshot:bool,
    last:Option<(bool,u8,u8)>,
}
impl HudContinuity{
    fn passed(&self,control:bool)->bool{
        !self.enabled||(self.expected>0&&self.clean==self.expected&&self.blank==0&&(control||self.pending>0))
    }
}
/// Observe the actual existing UI docks after the content update and native UI
/// layout/visibility propagation, not a second HUD or history of old snapshots.
fn hud_node_drawable(world:&World,e:Entity)->bool{
    use bevy::ui::ComputedNode;
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
        &&world.get::<ComputedNode>(e).is_some_and(|n|n.size.is_finite()&&n.size.min_element()>0.)
}
fn hud_dock_camera_current(world:&World,dock:Entity,window:Entity)->bool{
    use bevy::camera::NormalizedRenderTarget;
    use bevy::ui::ComputedUiTargetCamera;
    world.get::<ComputedUiTargetCamera>(dock).and_then(|v|v.get()).is_some_and(|camera|
        world.get::<Camera>(camera).is_some_and(|c|c.is_active&&c.physical_viewport_rect().is_some())
        &&world.get::<RenderTarget>(camera).and_then(|t|t.normalize(Some(window))).is_some_and(|target|
            matches!(target,NormalizedRenderTarget::Window(w) if w.entity()==window)))
}
fn hud_snapshot_mask(world:&World)->(bool,u8){
    let Some(s)=world.get_resource::<cozy_hud::HudSnapshot>()else{return (false,0);};
    let present=[s.wallet.as_ref().is_some_and(|x|!x.trim().is_empty()),
        s.next_goal.as_ref().is_some_and(|x|!x.trim().is_empty()),
        s.radio.as_ref().is_some_and(|x|!x.trim().is_empty()),
        s.device.as_ref().is_some_and(|x|!x.name.trim().is_empty()&&!x.category.trim().is_empty()&&!x.icon.trim().is_empty()),
        s.scan.as_ref().is_some_and(|x|!x.title.trim().is_empty()&&!x.material.trim().is_empty()&&!x.detail.trim().is_empty()),s.reticle];
    (s.active,present.into_iter().enumerate().fold(0,|mask,(i,v)|if v{mask|1<<i}else{mask}))
}
fn hud_actual_mask(world:&mut World,hud:&mut HudContinuity,window:Entity)->u8{
    let missing=hud.roots.iter().zip(HUD_DOCKS).any(|(r,name)|r.is_none_or(|e|world.get::<Name>(e).is_none_or(|n|n.as_str()!=name)));
    if missing{
        let mut roots=[None;6];let mut duplicate=[false;6];
        let mut q=world.query::<(Entity,&Name)>();
        for (e,name) in q.iter(world){if let Some(i)=HUD_DOCKS.iter().position(|v|*v==name.as_str()){
            if roots[i].replace(e).is_some(){duplicate[i]=true;}
        }}
        for i in 0..6{if duplicate[i]{roots[i]=None;}}
        hud.roots=roots;
    }
    let mut mask=0;
    for (i,&root) in hud.roots.iter().enumerate(){
        let Some(e)=root.filter(|e|hud_node_drawable(world,*e)&&hud_dock_camera_current(world,*e,window))else{continue;};
        let Some(children)=world.get::<Children>(e)else{continue;};
        // Real visible UI image and nonempty label entities. Root visibility
        // alone cannot establish that the actual printed content was present.
        let mut art=false;let mut labels=0;
        for child in children.iter(){if hud_node_drawable(world,child){
            art|=world.get::<ImageNode>(child).is_some_and(|img|world.get_resource::<Assets<Image>>().is_some_and(|a|a.get(&img.image).is_some()));
            if world.get::<Text>(child).is_some_and(|text|!text.0.trim().is_empty()){labels+=1;}
        }}
        if art&&labels>=HUD_LABEL_MIN[i]{mask|=1<<i;}
    }
    mask
}
type TopSlotIdentity=(bevy::asset::AssetId<Image>,bevy::asset::UntypedAssetId,bevy::asset::UntypedAssetId);
type WallSlotIdentity=(bevy::asset::AssetId<Mesh>,bevy::asset::AssetId<bevy::render::storage::ShaderBuffer>,bevy::asset::UntypedAssetId,bevy::asset::UntypedAssetId);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct LiveTopWitness{
    chunk:ChunkId,source:u64,frontier:u64,mesh:bevy::asset::AssetId<Mesh>,token:u64,gpu_ack:u64,
    fallback_suppressed:bool,wall_records:usize,wall_revision:u64,
    slots:[Option<TopSlotIdentity>;2],slot_sources:[Option<u64>;2],active_slot:usize,simple_edge:bool,wall_slots:[Option<WallSlotIdentity>;2],
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct LeaseCpuWitness{
    chunk:ChunkId,world:replica::WorldIdentity,epoch:u64,parent:Entity,request:ChunkMeshRequest,
    source:u64,frontier:u64,baseline_built_tick:u64,suppressed:u64,submitted:u64,discarded:u64,recovered:u64,owed:bool,active:bool,
}
fn live_cpu_snapshot(snow:&GlobeSnow)->Option<LeaseCpuWitness>{
    let q=snow.cpu_heightfield_lease_proof()?;
    Some(LeaseCpuWitness{chunk:q.chunk,world:q.world,epoch:q.epoch,parent:q.parent,request:q.request,source:q.source,frontier:q.frontier,baseline_built_tick:q.baseline_built_tick,
        suppressed:q.suppressed,submitted:q.submitted,discarded:q.discarded,recovered:q.recovered,owed:q.owed,active:q.active})
}
fn live_same_cpu_row(pre:LeaseCpuWitness,now:LeaseCpuWitness)->bool{
    pre.chunk==now.chunk&&pre.world==now.world&&pre.epoch==now.epoch&&pre.parent==now.parent&&pre.request==now.request&&pre.baseline_built_tick==now.baseline_built_tick
}
fn live_cpu_suppressed(pre:LeaseCpuWitness,now:LeaseCpuWitness,top:LiveTopWitness,snow:&GlobeSnow)->bool{
    live_same_cpu_row(pre,now)&&now.active&&now.owed&&now.source==top.source&&now.frontier==top.frontier
        &&now.suppressed>pre.suppressed&&now.submitted==pre.submitted&&now.recovered==pre.recovered&&now.discarded>=pre.discarded
        &&snow.resident.get(&now.chunk).is_some_and(|r|r.request==now.request&&r.parent==now.parent&&r.built_tick==pre.baseline_built_tick)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum RouteBenchMode{Old,Pilot,Lease,SimpleEdge}
impl RouteBenchMode{fn key(self)->&'static str{match self{Self::Old=>"old",Self::Pilot=>"pilot",Self::Lease=>"lease",Self::SimpleEdge=>"simple"}}fn leased(self)->bool{matches!(self,Self::Lease|Self::SimpleEdge)}}
const BENCH_DRY_CHUNK:ChunkId=ChunkId(18298);
const BENCH_SWEEP_TARGETS:usize=12;
const BENCH_SWEEP_MIN_TARGETS:usize=7;
const BENCH_SWEEP_SCHEDULE_MS:u64=9_600;
#[derive(Default)]
struct BenchSweep{
    anchors:Vec<DVec3>,anchor_ids:Vec<u16>,press:Option<Instant>,last_slot:Option<usize>,offered_mask:u16,
    receipt_bins:[u32;10],area_bins:[f64;10],anchor_receipts:[u32;BENCH_SWEEP_TARGETS],between_receipts:u32,
    first_receipt_ms:Option<u64>,last_receipt_ms:Option<u64>,
}
impl BenchSweep{
    fn dwell_ms(&self)->u64{BENCH_SWEEP_SCHEDULE_MS/(self.anchors.len().max(1) as u64)}
    fn slot(&self)->usize {self.press.map_or(0,|t|((t.elapsed().as_millis() as u64/self.dwell_ms()) as usize).min(self.anchors.len().saturating_sub(1)))}
    fn actual_receipt(&mut self,point:DVec3,area:f64)->Result<(),String>{
        let elapsed=self.press.ok_or("actual sweep receipt without real raw press")?.elapsed().as_millis() as u64;
        self.first_receipt_ms.get_or_insert(elapsed);self.last_receipt_ms=Some(elapsed);
        let bin=(elapsed/1000).min(9) as usize;self.receipt_bins[bin]+=1;self.area_bins[bin]+=area;
        let nearest=self.anchors.iter().enumerate().map(|(i,a)|(i,a.distance(point))).min_by(|a,b|a.1.total_cmp(&b.1));
        if let Some((i,_))=nearest.filter(|(_,d)|*d<1.6){self.anchor_receipts[i]+=1;}else{self.between_receipts+=1;}
        Ok(())
    }
    fn passed(&self)->bool{
        (BENCH_SWEEP_MIN_TARGETS..=BENCH_SWEEP_TARGETS).contains(&self.anchors.len())&&self.anchor_ids.len()==self.anchors.len()&&self.offered_mask.count_ones()>=self.anchors.len().min(8) as u32
            &&self.receipt_bins.iter().filter(|&&n|n>0).count()>=4
            &&self.anchor_receipts.iter().filter(|&&n|n>0).count()>=3
            &&self.first_receipt_ms.zip(self.last_receipt_ms).is_some_and(|(first,last)|last.saturating_sub(first)>=3000)
    }
}
struct RouteBench{
    mode:RouteBenchMode,aim:Option<DVec3>,origin:Option<DVec3>,look:Option<DVec3>,
    first:Option<(u32,f64)>,last:Option<(u32,f64)>,warmup_ready:bool,survey_queries:u64,old_recovered:bool,window_complete:bool,sweep:Option<BenchSweep>,
}
impl RouteBench{fn new(mode:RouteBenchMode,sweep:bool)->Self{Self{mode,aim:None,origin:None,look:None,first:None,last:None,warmup_ready:false,survey_queries:0,old_recovered:false,window_complete:false,sweep:sweep.then(BenchSweep::default)}}}
#[cfg(windows)]
fn bench_qpc_ms()->Option<f64>{
    #[link(name="kernel32")]
    unsafe extern "system" {fn QueryPerformanceCounter(value:*mut i64)->i32;fn QueryPerformanceFrequency(value:*mut i64)->i32;}
    static FREQUENCY:std::sync::OnceLock<i64>=std::sync::OnceLock::new();
    let mut count=0i64;let frequency=*FREQUENCY.get_or_init(||{let mut f=0; if unsafe{QueryPerformanceFrequency(&mut f)}==0{0}else{f}});
    // These are Windows' read-only monotonic clock APIs, the same QPC domain
    // used by PresentMon --qpc_time_ms. Never substitute wall-clock time.
    if unsafe{QueryPerformanceCounter(&mut count)}==0||frequency<=0||count<0{return None;}
    Some(count as f64*1000./frequency as f64)
}
#[cfg(not(windows))] fn bench_qpc_ms()->Option<f64>{None}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct CapacityFallbackRow{
    chunk:ChunkId,source:u64,frontier:u64,built_tick:u64,entity:Entity,mesh:bevy::asset::AssetId<Mesh>,vertices:usize,indices:usize,
}
#[derive(Default)]
struct CapacityRecovery{
    revoked:Option<LeaseCpuWitness>,first_cpu_recovery:Option<LeaseCpuWitness>,latest:Option<CapacityFallbackRow>,
    released_motion:Option<(DVec3,DVec3,u64,u64)>,release_walk:f64,release_look:f64,
    previous_frame:Option<Instant>,max_gap_ms:f64,gaps_over100:u32,
}
fn capacity_visible_fallback(world:&World,pre:LeaseCpuWitness,source:u64,frontier:u64)->Option<CapacityFallbackRow>{
    let play=world.get_resource::<NativeSessionPlay>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    if play.snow_exact_ready||!play.snow_ready||play.pending.contains(&pre.chunk)||play.pending.frontier(pre.chunk)!=frontier||play.bridge.source_sequence()!=Some(source){return None;}
    let snow=world.get_resource::<GlobeSnow>()?;let row=snow.resident.get(&pre.chunk)?;
    if !row.simple_visual||row.parent!=pre.parent||row.request!=pre.request||row.built_tick<=pre.baseline_built_tick||stream.active_request(pre.chunk)!=Some(row.request)||stream.active_entities(pre.chunk).is_none_or(|(e,_)|e!=row.parent){return None;}
    let (entity,mesh)=row.part.as_ref()?;
    if world.get::<ChildOf>(*entity)?.parent()!=row.parent||world.get::<Mesh3d>(*entity)?.0!=*mesh||world.get::<Visibility>(*entity)!=Some(&Visibility::Inherited)||world.get::<RenderLayers>(*entity).is_some_and(|l|!l.intersects(&RenderLayers::layer(0))){return None;}
    let asset=world.get_resource::<Assets<Mesh>>()?.get(mesh)?;let vertices=asset.count_vertices();let indices=asset.indices()?.len();
    if vertices==0||indices==0||vertices>98_304||indices>98_304{return None;}
    let mut camera=world.try_query_filtered::<(&Camera,Option<&RenderLayers>,&VisibleEntities),With<GlobalCamera>>()?;
    if !camera.iter(world).any(|(c,l,v)|c.is_active&&l.is_none_or(|layers|layers.intersects(&RenderLayers::layer(0)))&&v.entities.values().any(|ids|ids.contains(entity))){return None;}
    Some(CapacityFallbackRow{chunk:pre.chunk,source,frontier,built_tick:row.built_tick,entity:*entity,mesh:mesh.id(),vertices,indices})
}
#[derive(Default)]
struct LiveHeightfieldProof {
    start_body:Option<DVec3>, candidate:Option<ChunkId>, target:Option<DVec3>,
    rejected:std::collections::BTreeSet<ChunkId>,last_seek_probe:Option<(Instant,DVec3,f64)>,seek_moved:f64,last_seek_body:Option<DVec3>,
    before:Option<(LiveTopWitness,u64)>,after:Option<LiveTopWitness>,pre_capture:Option<CaptureReceipt>,post_capture:Option<CaptureReceipt>,
    lease:bool,bench:Option<RouteBench>,capacity:Option<CapacityRecovery>,lease_ack_slots:u8,wall_digest_before:Option<u64>,wall_digest_after:Option<(u64,u64)>,cpu_before:Option<LeaseCpuWitness>,cpu_after:Option<LeaseCpuWitness>,
}
impl LiveHeightfieldProof{
    fn old_bench(&self)->bool{self.bench.as_ref().is_some_and(|b|b.mode==RouteBenchMode::Old)}
    fn simple_bench(&self)->bool{self.bench.as_ref().is_some_and(|b|b.mode==RouteBenchMode::SimpleEdge)}
}
fn live_top_snapshot(world:&World,lease:bool)->Option<LiveTopWitness>{
    if lease{
        let q=forest_snow_heightfield_pilot::qa_lease_snapshot(world)?;
        let active=q.slots.get(q.active_slot)?;
        let slots=q.slots.map(|s|(s.mask,s.staged_material,s.active_material));
        let wall_slots=q.slots.map(|s|Some((s.wall_mesh?,s.wall_buffer?,s.wall_staged_material?,s.wall_active_material?)));
        if q.simple_edge{
            let (Some(a),Some(b))=(wall_slots[0],wall_slots[1])else{return None;};
            // Actual shared fixed wall mesh and independent preallocated slot
            // buffers/materials, not an env flag or a count-only claim.
            if a.0!=b.0||a.1==b.1||a.2==a.3||b.2==b.3||a.2==b.2||a.2==b.3||a.3==b.2||a.3==b.3{return None;}
        }
        if slots[0].0==slots[1].0||slots[0].1==slots[1].1||slots[0].2==slots[1].2||slots[0].1==slots[0].2||slots[1].1==slots[1].2||slots[0].1==slots[1].2||slots[1].1==slots[0].2
            ||active.source!=q.source||q.slots.iter().any(|s|s.source>q.source)||active.wall_records>0&&active.wall_buffer.is_none(){return None;}
        Some(LiveTopWitness{chunk:q.chunk,source:q.source,frontier:q.frontier,mesh:q.mesh,token:q.token,gpu_ack:q.gpu_ack,fallback_suppressed:q.fallback_suppressed,
            wall_records:active.wall_records,wall_revision:active.source,slots:slots.map(Some),slot_sources:q.slots.map(|s|Some(s.source)),active_slot:q.active_slot,simple_edge:q.simple_edge,wall_slots})
    }else{
        let q=forest_snow_heightfield_pilot::qa_snapshot(world)?;
        Some(LiveTopWitness{chunk:q.chunk,source:q.source,frontier:q.frontier,mesh:q.mesh,token:q.token,gpu_ack:q.gpu_ack,fallback_suppressed:q.fallback_suppressed,
            wall_records:q.wall_records,wall_revision:q.wall_revision,slots:[Some((q.mask,q.staged_material,q.active_material)),None],slot_sources:[Some(q.source),None],active_slot:0,simple_edge:false,wall_slots:[None,None]})
    }
}
fn live_same_top(pre:LiveTopWitness,now:LiveTopWitness)->bool{
    pre.mesh==now.mesh&&pre.slots==now.slots&&pre.simple_edge==now.simple_edge&&(!pre.simple_edge||pre.wall_slots==now.wall_slots)
}
fn live_capture_saved(capture:&Option<CaptureReceipt>)->bool{
    capture.as_ref().is_some_and(|r|std::fs::metadata(&r.path).is_ok_and(|m|m.is_file()&&m.len()>0))
}
fn live_mesh_digest(world:&World,snapshot:LiveTopWitness)->Option<u64>{live_asset_mesh_digest(world,snapshot.mesh)}
fn live_asset_mesh_digest(world:&World,id:bevy::asset::AssetId<Mesh>)->Option<u64>{
    use std::hash::{Hash,Hasher};
    let mesh=world.get_resource::<Assets<Mesh>>()?.get(id)?;
    if mesh.count_vertices()==0{return None;}
    let mut hash=std::collections::hash_map::DefaultHasher::new();
    for (attribute,values) in mesh.attributes(){attribute.name.hash(&mut hash);values.get_bytes().hash(&mut hash);}
    for index in mesh.indices()?.iter(){index.hash(&mut hash);}
    Some(hash.finish())
}
fn live_candidate(world:&World,foot:ChunkId,dir:DVec3,start:DVec3,rejected:&std::collections::BTreeSet<ChunkId>,pinned:Option<ChunkId>)->Option<(ChunkId,DVec3)>{
    let stream=world.get_resource::<GlobalStreamRender>()?;let grid=stream.state().grid();
    let view=world.get_resource::<WorldView>()?;let radius=view.terrain.radius_m();
    let mut candidates=std::collections::BTreeSet::from([foot]);
    for _ in 0..2{let old=candidates.clone();for id in old{if let Some(neighbors)=grid.neighbors(id){candidates.extend(neighbors);}}}
    let face=grid.cell_coords(foot)?.0;let start=start.try_normalize()?;let outbound=start.distance(dir)*radius;
    candidates.into_iter().filter_map(|id|{
        if pinned.is_some_and(|required|required!=id)||rejected.contains(&id)||grid.cell_coords(id)?.0!=face||!forest_snow_heightfield_pilot::qa_route_candidate(world,id){return None;}
        let d=grid.center(id)?;let angle=dir.dot(d).clamp(-1.,1.).acos();let distance=angle*radius;
        if !distance.is_finite()||distance>110.||start.distance(d)*radius<outbound-5.{return None;}
        let tangent=(d-dir*d.dot(dir)).try_normalize().unwrap_or(DVec3::ZERO);
        let steps=((distance/2.).ceil() as usize).max(1);
        for i in 0..=steps{
            let a=angle*i as f64/steps as f64;
            let ray=(dir*a.cos()+tangent*a.sin()).normalize();
            // Do not retrace the route toward the actual Homebase spawn.
            if start.distance(ray)*radius<outbound-7.||view.support.walkable_ground(&view.terrain,ray).is_none(){return None;}
            let sample=view.terrain.sample(ray)?;
            if sample.water_surface_radius_m.is_some()||sample.slope_radians()>35f64.to_radians(){return None;}
        }
        Some((id,d,distance))
    }).min_by(|a,b|a.2.total_cmp(&b.2).then(a.0.cmp(&b.0))).map(|(id,d,_)|(id,d))
}
const ROAD_REGRESSION_PAIR:[ChunkId;2]=[ChunkId(18241),ChunkId(18242)];
#[derive(Default)]
struct RoadRegression{
    approach:Option<usize>,seam:Option<DVec3>,anchors:Vec<DVec3>,press:Option<Instant>,offered_mask:u16,receipt_bins:[u32;10],first_receipt_ms:Option<u64>,last_receipt_ms:Option<u64>,
    start_body:Option<DVec3>,last_body:Option<DVec3>,walk_m:f64,
    last_sample:Option<(Instant,DVec3,DVec3,bool)>,max_gap_ms:f64,gaps_over100:u32,pending_frames:u32,both_pending_frames:u32,dirty_walk_m:f64,dirty_look_rad:f64,
    pair_receipts:u32,dirty_ids:std::collections::BTreeSet<ChunkId>,
    pre_capture:Option<CaptureReceipt>,post_capture:Option<CaptureReceipt>,
    recovered:bool,final_rows:Option<[(u64,u64,usize,usize,bool);2]>,road_cap_seen:[bool;2],gpu_road_ack:Option<(ChunkId,u64,u64)>,peak_vertices:usize,peak_indices:usize,
}
/// Identify the exact actual crossing of 18241/18242 along the already
/// verified Homebase road, not a dry alternate or synthetic spawn.
fn road_regression_plan(grid:streaming::ChunkGrid,route:&[DVec3])->Option<(usize,DVec3)>{
    for (i,pair) in route.windows(2).enumerate(){
        let a=pair[0].try_normalize()?;let b=pair[1].try_normalize()?;
        let left=grid.cell_for(a)?;let right=grid.cell_for(b)?;
        if left==right||!ROAD_REGRESSION_PAIR.contains(&left)||!ROAD_REGRESSION_PAIR.contains(&right){continue;}
        let mut lo=a;let mut hi=b;
        for _ in 0..48{let mid=(lo+hi).try_normalize()?;if grid.cell_for(mid)==Some(left){lo=mid}else{hi=mid}}
        let approach=i.saturating_sub(1);
        if !ROAD_REGRESSION_PAIR.contains(&grid.cell_for(route[approach].try_normalize()?)?){return Some((i,(lo+hi).try_normalize()?));}
        return Some((approach,(lo+hi).try_normalize()?));
    }None
}
fn road_regression_ground(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,forward:DVec3,foot:ChunkId)->Option<global_heat::GroundContact>{
    burst_ground(world,scene,id,forward,foot,false).or_else(||burst_ground(world,scene,id,forward,foot,true)).and_then(|(chunk,hit)|ROAD_REGRESSION_PAIR.contains(&chunk).then_some(hit))
}
fn road_regression_anchors(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,foot:ChunkId,seam:DVec3)->Result<Vec<DVec3>,String>{
    let stream=world.get_resource::<GlobalStreamRender>().ok_or("missing actual road stream")?;let grid=stream.state().grid();
    let view=world.get_resource::<WorldView>().ok_or("missing actual road terrain")?;let radius=view.terrain.radius_m();
    let camera=world.get_resource::<NativeSessionPlay>().ok_or("missing actual road camera")?.bridge.runtime().camera();
    let a=grid.center(ROAD_REGRESSION_PAIR[0]).ok_or("missing actual road pair center")?;let b=grid.center(ROAD_REGRESSION_PAIR[1]).ok_or("missing actual road pair center")?;
    let cross=(b-a).try_normalize().ok_or("invalid actual road seam")?;let along=seam.cross(cross).try_normalize().ok_or("invalid seam tangent")?;
    let mut anchors=Vec::new();
    if id=="plasmawerfer"{
        // Preserve the actual proven large Plasma route and targets exactly.
        for (side,along_m) in [(0.,0.),(0.,8.),(0.,-8.)]{
            let ray=(seam+(cross*side+along*along_m)/radius).try_normalize().ok_or("invalid road seam anchor")?;
            let sample=view.terrain.sample(ray).ok_or("missing actual road seam terrain")?;
            if sample.water_surface_radius_m.is_some()||sample.slope_radians()>35f64.to_radians()||view.support.walkable_ground(&view.terrain,ray).is_none(){continue;}
            let target=sample.ground_position();let Some(aim)=(target-camera.origin_body).try_normalize()else{continue;};
            if let Some(hit)=road_regression_ground(world,scene,id,aim,foot).filter(|h|h.point.distance(target)<1.&&ROAD_REGRESSION_PAIR.contains(&grid.cell_for(h.direction).unwrap_or(ChunkId(u32::MAX)))){anchors.push(hit.point);}
        }
    }else{
        let owner=world.get_resource::<NativeSessionPlay>().and_then(|p|p.bridge.economy()).ok_or("missing actual Lava catalog")?;
        let (pulse,_)=owner.server_pulse_profile(owner.selected_index()).ok_or("missing actual Lava pulse")?;
        let reach_radius=f64::from(pulse.radius_m);if !reach_radius.is_finite()||reach_radius<=0.{return Err("invalid actual Lava overlap radius".into());}
        let spacing=(reach_radius*0.85).clamp(0.55,1.3);
        let mut selected:Vec<(f64,DVec3)>=Vec::new();
        // The failed native run offered only +along offsets. Plasma actually
        // resolved only one opposite-direction anchor. Pre-screen both real
        // sides of the same seam from the unchanged proven route position;
        // select finite actual separated contacts, never move the player or
        // invent a receipt. Keep all centres safely within the actual pulse
        // radius of the shared boundary for overlapping dirty work.
        for distance in [0.,1.25,-1.25,2.5,-2.5,3.75,-3.75,5.,-5.,6.25,-6.25,7.5,-7.5,8.75,-8.75,10.,-10.]{
            for fraction in [0.,0.22,-0.22,0.44,-0.44]{
                let side=reach_radius*fraction;let ray=(seam+(cross*side+along*distance)/radius).try_normalize().ok_or("invalid Lava seam hint")?;
                let Some(sample)=view.terrain.sample(ray)else{continue;};
                if sample.water_surface_radius_m.is_some()||sample.slope_radians()>35f64.to_radians()||view.support.walkable_ground(&view.terrain,ray).is_none(){println!("ROAD_PAIR_REGRESSION Lava_anchor_reject along={distance} side={side} reason=not_dry_walkable");continue;}
                let target=sample.ground_position();let Some(aim)=(target-camera.origin_body).try_normalize()else{continue;};
                let Some(hit)=road_regression_ground(world,scene,id,aim,foot)else{println!("ROAD_PAIR_REGRESSION Lava_anchor_reject along={distance} side={side} reason=actual_first_hit_obstructed");continue;};
                let actual_side=(hit.direction-seam).dot(cross)*radius;let actual_along=(hit.direction-seam).dot(along)*radius;
                let error=hit.point.distance(target);let separation=selected.iter().map(|(_,p)|p.distance(hit.point)).fold(f64::INFINITY,f64::min);
                if actual_side.abs()>reach_radius*0.8||actual_along.abs()>12.||error>1.||separation<spacing{println!("ROAD_PAIR_REGRESSION Lava_anchor_reject along={distance} side={side} reason=actual_geometry actual_side={actual_side} actual_along={actual_along} aim_error={error} separation={separation} actual_hit={:?}",hit.point);continue;}
                selected.push((actual_along,hit.point));break;
            }
            if selected.len()>=8{break;}
        }
        // Coherent sweep ordered by actual signed seam distance, rather than
        // cutting back and forth between the pre-screen hint sides.
        selected.sort_by(|a,b|a.0.total_cmp(&b.0));anchors=selected.into_iter().map(|(_,point)|point).collect();
        println!("ROAD_PAIR_REGRESSION Lava_preflight actual_pulse_radius_m={reach_radius} minimum_separation_m={spacing} actual_anchors={} dwell_ms={}",anchors.len(),9_600/anchors.len().max(1));
    }
    if anchors.len()<if id=="plasmawerfer"{2}else{4}{return Err(format!("actual road pair preflight only {} genuine seam targets",anchors.len()));}
    println!("ROAD_PAIR_REGRESSION actual_seam={seam:?} actual_anchors={anchors:?} foot={foot:?}");Ok(anchors)
}
#[derive(Resource)]
pub(super) struct HeatProof{
    start:Instant,phase_since:Instant,phase:HeatPhase,asked:bool,slot:PathBuf,out:PathBuf,
    tool:String,burst:Option<ToolBurst>,live_heightfield:Option<LiveHeightfieldProof>,road_regression:Option<RoadRegression>,
    chunk:Option<ChunkId>,baseline:Option<HeatBaseline>,selected:Option<usize>,equipped:Option<HeatBaseline>,
    target:Option<DVec3>,shot_base:Option<HeatBaseline>,row_before:Option<u64>,launched:Option<u64>,impacts:Vec<HeatImpact>,
    offers:u32,healthy:u32,frames:u64,gameplay_frames:u64,blank:u64,physical_wait:u64,impact_captured:usize,
    motion:PendingHeatMotion,hud:HudContinuity,
    last_gate:Option<(bool,bool,bool,bool,bool,bool,bool,bool,bool)>,capture_press:bool,
    pending:Arc<AtomicUsize>,complete:Arc<AtomicUsize>,captures:CaptureLedger,
    final_capture:Option<CaptureReceipt>,finishing:Option<(Instant,bool)>,error:Option<String>,finished:bool,
}
impl HeatProof{
    fn set(&mut self,phase:HeatPhase){self.phase=phase;self.phase_since=Instant::now();self.healthy=0;}
    fn fail(&mut self,e:impl Into<String>){if self.error.is_none(){self.error=Some(e.into());}}
}
fn install_heat(app:&mut App,slot:PathBuf,out:PathBuf,size:&str,economy:&ForestEconomy,requested:Option<(&str,bool,BurstMode)>)->Result<(),String>{
    let live_heightfield=match std::env::var("FOREST_HEIGHTFIELD_LIVE_PROOF"){Ok(v) if v=="1"=>true,Err(std::env::VarError::NotPresent)=>false,_=>return Err("live heightfield proof flag requires 1".into())};
    if live_heightfield&&(std::env::var("FOREST_SNOW_HEIGHTFIELD_PILOT").as_deref()!=Ok("1")||!requested.is_some_and(|(id,remote,mode)|!remote&&matches!(id,"lava_gun"|"plasmagewehr")&&matches!(mode,BurstMode::Quick|BurstMode::Stress))||std::env::var_os("FOREST_HEAT_VISUAL_PROOF").is_some()){
        return Err("live heightfield proof requires selected pilot and nonremote native ground heat:lava_gun or heat:plasmagewehr quick/stress".into());
    }
    let bench_mode=match std::env::var("FOREST_HEIGHTFIELD_ROUTE_BENCH").as_deref(){
        Ok("old")=>Some(RouteBenchMode::Old),Ok("pilot")=>Some(RouteBenchMode::Pilot),Ok("lease")=>Some(RouteBenchMode::Lease),Ok("simple")=>Some(RouteBenchMode::SimpleEdge),Err(std::env::VarError::NotPresent)=>None,
        _=>return Err("route benchmark requires old, pilot, lease or simple".into())};
    let bench_sweep=match std::env::var("FOREST_HEIGHTFIELD_BENCH_SWEEP").as_deref(){Ok("1")=>true,Err(std::env::VarError::NotPresent)=>false,_=>return Err("benchmark sweep flag requires 1".into())};
    if bench_sweep&&(bench_mode.is_none()||!requested.is_some_and(|(id,remote,mode)|id=="lava_gun"&&!remote&&mode==BurstMode::Stress)){return Err("benchmark sweep is a separate matched Lava-Gun route stress only".into());}
    if let Some(mode)=bench_mode{
        let pilot_on=std::env::var("FOREST_SNOW_HEIGHTFIELD_PILOT").as_deref()==Ok("1");
        let lease_on=std::env::var("FOREST_SNOW_HEIGHTFIELD_LEASE").as_deref()==Ok("1");
        let simple_on=std::env::var("FOREST_SNOW_SIMPLE_EDGE").as_deref()==Ok("1");
        if live_heightfield||pilot_on!=(mode!=RouteBenchMode::Old)||lease_on!=mode.leased()||simple_on!=(mode==RouteBenchMode::SimpleEdge)||!requested.is_some_and(|(id,remote,mode)|!remote&&matches!(id,"lava_gun"|"plasmagewehr"|"plasmawerfer")&&mode==BurstMode::Stress)||std::env::var_os("FOREST_HEAT_VISUAL_PROOF").is_some()||bench_qpc_ms().is_none(){
            return Err("route benchmark requires distinct flags: old no pilot/lease, pilot only, lease both, simple both plus FOREST_SNOW_SIMPLE_EDGE=1; isolated nonremote actual heat stress and Windows QPC; no live proof flag".into());
        }
    }
    let lease=(live_heightfield||bench_mode.is_some())&&std::env::var("FOREST_SNOW_HEIGHTFIELD_LEASE").as_deref()==Ok("1");
    if live_heightfield&&std::env::var("FOREST_SNOW_SIMPLE_EDGE").as_deref()==Ok("1"){return Err("simple edge requires distinct route benchmark mode, not legacy live proof".into());}
    let capacity_recovery=match std::env::var("FOREST_HEIGHTFIELD_CAPACITY_RECOVERY").as_deref(){Ok("1")=>true,Err(std::env::VarError::NotPresent)=>false,_=>return Err("capacity recovery flag requires 1".into())};
    if capacity_recovery&&!(bench_mode==Some(RouteBenchMode::SimpleEdge)&&bench_sweep){return Err("capacity recovery is an explicit separate simple GPU plus strong sweep case".into());}
    let road_regression=match std::env::var("FOREST_HEIGHTFIELD_ROAD_REGRESSION").as_deref(){Ok("1")=>true,Err(std::env::VarError::NotPresent)=>false,_=>return Err("road regression flag requires 1".into())};
    if road_regression&&(live_heightfield||bench_mode.is_some()||!requested.is_some_and(|(id,remote,mode)|!remote&&matches!(id,"lava_gun"|"plasmawerfer")&&mode==BurstMode::Stress)||std::env::var_os("FOREST_HEAT_VISUAL_PROOF").is_some()){return Err("road pair regression requires separate heat:lava_gun:stress or heat:plasmawerfer:stress".into());}
    let trace=requested.is_some_and(|(_,_,mode)|mode==BurstMode::Trace);
    let hud_enabled=match std::env::var("FOREST_HEAT_HUD_PROOF"){Ok(v) if v=="1"=>true,Err(std::env::VarError::NotPresent)=>false,_=>return Err("explicit HUD continuity flag requires value 1".into())};
    if hud_enabled&&trace{return Err("HUD continuity capture is separate from zero-screenshot Chrome trace".into());}
    if trace{
        let seconds=std::env::var("FOREST_PERF_BOUNDED_SECONDS").ok().and_then(|v|v.parse::<u64>().ok());
        let frames=std::env::var_os("FOREST_PERF_FRAMES").map(PathBuf::from);
        let chrome=std::env::var_os("TRACE_CHROME").map(PathBuf::from);
        let sibling=|p:&Path,name:&str|p.is_absolute()&&p.file_name().and_then(|n|n.to_str())==Some(name)
            &&p.parent().and_then(|p|p.canonicalize().ok()).as_ref()==Some(&out);
        if !cfg!(feature="perf-chrome-trace")||std::env::var("FOREST_PERF_TRACE_MARKERS").as_deref()!=Ok("1")
            ||!seconds.is_some_and(|s|(8..=12).contains(&s))||!frames.as_ref().is_some_and(|p|sibling(p,"frames.csv")&&absent(p))
            ||!chrome.as_ref().is_some_and(|p|sibling(p,"chrome-cpu.json")){
            return Err("heat trace requires opt-in Chrome feature + markers + 8..12s bounded owner and dedicated private sibling outputs".into());
        }
    }
    if size!="medium"||crate::private_join_path(&slot).is_err()
        ||(!trace&&["FOREST_PERF_BOUNDED_SECONDS","FOREST_PERF_TRACE_MARKERS","TRACE_CHROME","FOREST_PERF_FRAMES"].iter().any(|k|std::env::var_os(k).is_some()))
        ||["FOREST_PERF_RENDER","FOREST_PERF_OCCLUSION","FOREST_LIFE_PROOF_HOME","FOREST_LIFE_PROOF_WARM",
            "FOREST_FIELDBOOK_COMPACT_SOLO","FOREST_BOOK_COMPACT_SOLO_SLOT"].iter().any(|k|std::env::var_os(k).is_some()){
        return Err("heat proof requires isolated normal medium V2 HD Solo without profiling/render experiments".into());
    }
    for flag in ["FOREST_FIELDBOOK_EXTENDED","FOREST_FIELDBOOK_CONFIGURED_HEAT","FOREST_OWNER_TREE_BANK",
        "FOREST_FIELDBOOK_NORMAL_WORLD","FOREST_FIELDBOOK_NORMAL_STATION"]{
        if std::env::var(flag).as_deref()!=Ok("1"){return Err(format!("heat proof requires {flag}=1"));}
    }
    let (id,remote,mode)=requested.unwrap_or((HEAT_TOOL,false,BurstMode::Quick));
    let (i,t)=economy.tools().iter().enumerate().find(|(_,t)|t.id==id).ok_or("actual configured catalog lacks selected proof tool")?;
    let configured=matches!(&t.effect,preview_economy::ForestHeatEffect::Configured(_));
    if !t.supported||!t.reach_m.is_finite()||t.reach_m<=0.
        ||!t.pulse_s.is_finite()||t.pulse_s<=0.||!t.price.is_finite()
        ||(economy.is_owned(i)!=(id=="atem")){
        return Err("heat proof requires actual fresh supported tool catalog and exact starter ownership".into());
    }
    if requested.is_none()&&(!configured||t.price.to_bits()!=25_000f64.to_bits()){
        return Err("legacy heat proof requires actual fresh purchasable configured plasmagewehr".into());
    }
    if remote&&t.reach_m<6.{return Err("remote proof requires an actually long-range catalog tool".into());}
    let visual_target=match std::env::var("FOREST_HEAT_VISUAL_PROOF").as_deref(){
        Ok("ground")=>Some(VisualReceiver::Ground),Ok("object")=>Some(VisualReceiver::Object),Ok("tree")=>Some(VisualReceiver::Vegetation),Err(std::env::VarError::NotPresent)=>None,
        _=>return Err("visual proof requires explicit ground, object or tree receiver".into()),
    };
    if visual_target.is_some()&&(mode!=BurstMode::Stress||id!="lava_gun"||configured||remote){return Err("visual proof requires isolated heat:lava_gun:stress".into());}
    let burst=requested.map(|_|ToolBurst{remote,configured,crouch:t.reach_m<2.,mode,visual:VisualContinuity{target:visual_target,..default()},
        hold_min_s:(f64::from(t.pulse_s)*2.2).max(0.7),..default()});
    println!("HEAT_PROOF selected_case id={id} burst={} remote={remote} configured={configured} cadence_s={} reach_m={}",burst.is_some(),t.pulse_s,t.reach_m);
    let now=Instant::now();app.insert_resource(HeatProof{start:now,phase_since:now,phase:HeatPhase::Release,
        asked:false,slot,out,tool:id.to_owned(),burst,live_heightfield:(live_heightfield||bench_mode.is_some()).then(||LiveHeightfieldProof{lease,bench:bench_mode.map(|mode|RouteBench::new(mode,bench_sweep)),capacity:capacity_recovery.then(CapacityRecovery::default),..default()}),road_regression:road_regression.then(RoadRegression::default),chunk:None,baseline:None,selected:None,equipped:None,target:None,shot_base:None,row_before:None,launched:None,
        impacts:Vec::new(),offers:0,healthy:0,frames:0,gameplay_frames:0,blank:0,physical_wait:0,impact_captured:0,last_gate:None,
        motion:default(),hud:HudContinuity{enabled:hud_enabled,..default()},capture_press:false,pending:default(),complete:default(),captures:default(),final_capture:None,finishing:None,error:None,finished:false})
        .add_systems(Update,heat_capture_input.after(native_fresh_homebase_view).before(native_session_input))
        .add_systems(Update,heat_steer.after(native_session_input).before(native_session_dispatch));
    // FieldHudContentSet executes in Update; PostUpdate sees its resulting
    // real ECS nodes, final UI layout, target camera and visibility state.
    let observe=heat_observe.after(native_book::NativeBookVisibilityReady)
        .after(cozy_menu::loading::Paint).after(bevy::camera::visibility::VisibilitySystems::CheckVisibility);
    if hud_enabled{app.add_systems(PostUpdate,observe.after(bevy::ui::UiSystems::Prepare));}
    else{app.add_systems(PostUpdate,observe);}
    Ok(())
}
fn heat_baseline(play:&NativeSessionPlay,chunk:ChunkId)->Option<HeatBaseline>{
    let e=play.bridge.economy()?;
    Some(HeatBaseline{area:play.bridge.area_m2()?,source:play.bridge.source_sequence()?,balance:e.balance(),frontier:play.pending.frontier(chunk)})
}
fn heat_capture_input(world:&mut World){
    let Some(p)=world.get_resource::<HeatProof>()else{return;};
    if let Some(b)=p.burst.as_ref(){
        let holding=p.phase==HeatPhase::Burst&&b.mode!=BurstMode::Control&&p.live_heightfield.as_ref().is_none_or(|l|live_capture_saved(&l.pre_capture))&&p.road_regression.as_ref().is_none_or(|r|live_capture_saved(&r.pre_capture))&&p.finishing.is_none()&&p.error.is_none()&&!p.finished;
        let owned=b.held_button;
        if owned&&!holding{
            world.resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
            world.resource_mut::<HeatProof>().burst.as_mut().unwrap().held_button=false;
            return;
        }
        if holding{
            if !owned{
                let focused=world.try_query_filtered::<&Window,With<PrimaryWindow>>().is_some_and(|mut q|q.single(world).is_ok_and(|w|w.focused));
                if !focused||native_loading::input_blocked(world)||!world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden){return;}
                let mut mouse=world.resource_mut::<ButtonInput<MouseButton>>();
                if mouse.pressed(MouseButton::Left){return;}
                // One genuine pressed edge, retained until Drain. The
                // native input system sees held=True on subsequent frames,
                // including pending snow, and keeps its existing strict gate.
                mouse.press(MouseButton::Left);
                let mut proof=world.resource_mut::<HeatProof>();let b=proof.burst.as_mut().unwrap();b.held_button=true;
                if b.mode==BurstMode::Stress{b.timing.start.get_or_insert_with(Instant::now);}
                if let Some(sweep)=proof.live_heightfield.as_mut().and_then(|l|l.bench.as_mut()).and_then(|b|b.sweep.as_mut()){sweep.press.get_or_insert_with(Instant::now);}
                if let Some(road)=proof.road_regression.as_mut(){road.press.get_or_insert_with(Instant::now);}
            }
            return;
        }
    }
    if !matches!(p.phase,HeatPhase::Aim|HeatPhase::Seek)||p.finishing.is_some()||p.error.is_some()||world.get_resource::<Pilot>().is_none_or(|v|v.captured){return;}
    let focused=world.try_query_filtered::<&Window,With<PrimaryWindow>>().is_some_and(|mut q|q.single(world).is_ok_and(|w|w.focused));
    if !focused||native_loading::input_blocked(world)||!world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden){return;}
    let mut mouse=world.resource_mut::<ButtonInput<MouseButton>>();if mouse.pressed(MouseButton::Left){return;}
    mouse.press(MouseButton::Left);world.resource_mut::<HeatProof>().capture_press=true;
}
fn heat_ground(world:&World,scene:&SceneContactQuery<'_,'_>,forward:DVec3,chunk:ChunkId)->Option<global_heat::GroundContact>{
    let play=world.get_resource::<NativeSessionPlay>()?;let e=play.bridge.economy()?;
    if e.selected().id!=HEAT_TOOL||!e.is_owned(e.selected_index())||!e.selected().supported{return None;}
    let (pulse,_)=e.server_configured_profile(e.selected_index())?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let camera=play.bridge.runtime().camera();let frost=play.bridge.surface()?;
    let aim=BodyHeatAim{frame:pilot.frame,origin:camera.origin_body,forward:forward.try_normalize()?,eye_height_m:0.};
    let target=global_object_heat::resolve_heat_target_with_radius(world,scene,&view.terrain,frost,e.selected(),aim,play.bridge.runtime().snow_depth_m(),pulse.radius_m).ok()?;
    let HeatTarget::Ground(g)=target else{return None;};
    (stream.state().grid().cell_for(g.direction)==Some(chunk)&&frost.frost_at(g.direction).is_some_and(|v|v>0)).then_some(g)
}
fn heat_survey(world:&World,scene:&SceneContactQuery<'_,'_>,prior:Option<DVec3>,chunk:ChunkId)->Option<DVec3>{
    let play=world.get_resource::<NativeSessionPlay>()?;let frost=play.bridge.surface()?;let pilot=world.get_resource::<Pilot>()?;
    let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let camera=play.bridge.runtime().camera();let radius=view.terrain.radius_m();let d=pilot.dir.try_normalize()?;
    let forward=pilot.heading.try_normalize()?;let right=forward.cross(d).try_normalize()?;
    // Small deterministic read-only survey: actual dry canonical ground,
    // actual cell/chunk, actual frost >0 and actual first scene contact.
    // Candidate directions are never submitted as receipts or teleports.
    for metres in [6.,9.,12.,16.,24.,32.] { for angle in [0.,0.65,-0.65,1.3,-1.3,2.1,-2.1,3.141592653589793_f64] {
        let t=forward*angle.cos()+right*angle.sin();let a: f64=metres/radius;
        let direction=(d*a.cos()+t*a.sin()).normalize();
        if stream.state().grid().cell_for(direction)!=Some(chunk){continue;}
        let Some(cell)=frost.cell_at(direction)else{continue;};let Some(dir)=frost.cell_direction(cell)else{continue;};
        if frost.frost_cell(cell).is_none_or(|v|v==0)||view.terrain.sample(dir).is_none_or(|s|s.water_surface_radius_m.is_some()){continue;}
        let depth=play.bridge.runtime().snow_depth_m();let Some(r)=view.terrain.frost_support_radius_m(dir)else{continue;};
        let Ok(Some(hit))=global_heat::first_ground_contact_checked(&view.terrain,frost,depth,dir*(r+depth+0.03),-dir,depth+0.06,None)else{continue;};
        if frost.cell_at(hit.direction)!=Some(cell)||prior.is_some_and(|p|p.distance(hit.point)<5.){continue;}
        let Some(aim)=(hit.point-camera.origin_body).try_normalize()else{continue;};
        if let Some(g)=heat_ground(world,scene,aim,chunk).filter(|g|g.point.distance(hit.point)<0.6&&prior.is_none_or(|p|p.distance(g.point)>=5.)){return Some(g.point);}
    }}None
}
/// Optional diagnostic within the first real pending receipt. Never promote
/// an ordinary paused/disabled queue or synthesize the physical witness.
fn heat_pending_motion(world:&mut World,chunk:ChunkId,dt:f64){
    let p=world.resource::<HeatProof>();
    if p.impacts.len()!=1||p.motion.before.is_some()||p.motion.offers>=8||p.motion.offered_m>=0.20||p.motion.moved_m>=0.20{return;}
    let play=world.resource::<NativeSessionPlay>();let pilot=world.resource::<Pilot>();
    let stream=world.resource::<GlobalStreamRender>();let view=world.resource::<WorldView>();
    if !play.pending.contains(&chunk)||!play.queued.as_ref().is_some_and(|(q,_)|q.simulation_paused&&q.local.controls_enabled&&!q.local.shop_open&&q.local.shop.is_none()&&!q.local.heat_held)
        ||!pending_snow_motion_stamp_current(play,pilot,stream,world.get_resource(),world.get_resource(),world.get_resource(),world.get_resource())
        ||!native_loading::pending_snow_motion_pair(world,play,pilot,stream){return;}
    let Some(clock)=play.bridge.confirmed_world_time()else{world.resource_mut::<HeatProof>().motion.missing_clock+=1;return;};
    let Some(before)=heat_baseline(play,chunk)else{return;};
    let body=play.bridge.runtime().movement().foot_body();let look=play.bridge.runtime().camera().forward;
    if !body.is_finite()||!look.is_finite(){return;}
    let remaining=(0.20-p.motion.offered_m).min(0.05);
    let Some(plan)=native_homebase::ready_plan(world,&play.bridge)else{return;};
    let points=plan.access_ground();
    // A real nearby certified access segment, not a free-flight position.
    let Some((at,_))=points.iter().enumerate().min_by(|(_,a),(_,b)|a.distance_squared(body).total_cmp(&b.distance_squared(body)))else{return;};
    if points[at].distance(body)>0.8{return;}
    let Some(target)=points.iter().skip(at).find(|v|v.distance(body)>0.30)else{return;};
    let Some(dir)=body.try_normalize()else{return;};
    let Some(tangent)=(*target-body-dir*(*target-body).dot(dir)).try_normalize()else{return;};
    let next=(dir+tangent*(remaining/body.length())).normalize();
    if stream.state().grid().cell_for(next)!=Some(chunk)||view.support.walkable_ground(&view.terrain,next).is_none(){return;}
    let settings=play.bridge.runtime().settings();
    if !dt.is_finite()||dt<=0.{return;}
    let step_max=settings.walk_speed_m_s*dt.min(settings.max_dt_s);
    if !step_max.is_finite()||step_max<=0.{return;}
    let strength=(remaining/step_max).min(1.0);let budget=step_max*strength;
    let yaw: f64=0.012;let forward=pilot.heading*yaw.cos()+pilot.heading.cross(dir)*yaw.sin();
    let right=forward.cross(dir);
    let offer=(strength*tangent.dot(forward),strength*tangent.dot(right));
    let mut p=world.resource_mut::<HeatProof>();let m=&mut p.motion;
    m.eligible_frames+=1;m.offers+=1;m.offered_m+=budget;m.origin.get_or_insert(body);
    m.before=Some(PendingMotionWitness{before,clock,body,look});
    drop(p);
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((q,_))=play.queued.as_mut(){
        q.local.movement.forward=offer.0;q.local.movement.right=offer.1;q.local.movement.yaw_rad=yaw;
    }
}
fn heat_steer(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    let Some(proof)=world.get_resource::<HeatProof>()else{return;};
    let synthetic=proof.capture_press;let phase=proof.phase;let prior=proof.impacts.last().map(|x|x.point);let old_target=proof.target;let chunk=proof.chunk;
    let owned_button=proof.burst.as_ref().is_some_and(|b|b.held_button);
    if synthetic{world.resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);world.resource_mut::<HeatProof>().capture_press=false;}
    if !matches!(phase,HeatPhase::Aim|HeatPhase::Impact|HeatPhase::Recover|HeatPhase::Seek|HeatPhase::Burst|HeatPhase::Drain)||world.resource::<HeatProof>().finishing.is_some()||world.resource::<HeatProof>().error.is_some(){return;}
    // The pending physical-only input filter retains the *authoritative
    // pose* crouched bit, not the physical crouch key. Exclude only that
    // exact synthetic retention, while checking the actual configured
    // keyboard/mouse and accepted gamepad crouch bindings independently.
    let raw_crouch=world.get_resource::<ButtonInput<KeyCode>>().is_some_and(|k|[KeyCode::ControlLeft,KeyCode::ControlRight].into_iter().any(|x|k.pressed(x)))
        ||world.get_resource::<ControlSettings>().zip(world.get_resource::<ButtonInput<KeyCode>>()).zip(world.get_resource::<ButtonInput<MouseButton>>())
            .is_some_and(|((settings,keys),mouse)|settings.pressed(ControlAction::Crouch,keys,mouse))
        ||world.get_resource::<native_interface::NativeMapFrame>().and_then(|map|map.accepted_pad()).and_then(|id|world.get::<Gamepad>(id))
            .zip(world.get_resource::<ControlSettings>()).is_some_and(|(pad,settings)|settings.pad_pressed(ControlAction::Crouch,pad));
    let raw=raw_crouch||world.get_resource::<ButtonInput<KeyCode>>().is_some_and(|k|[KeyCode::KeyW,KeyCode::KeyA,KeyCode::KeyS,KeyCode::KeyD].into_iter().any(|x|k.pressed(x)))
        ||!synthetic&&!owned_button&&world.get_resource::<ButtonInput<MouseButton>>().is_some_and(|m|m.pressed(MouseButton::Left));
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return;};let Some((queued,dt))=play.queued.as_ref()else{return;};
    let mut physical=PhysicalOffer::from_input(&queued.local);
    let crouched=play.bridge.runtime().movement().crouched();
    let retained_crouch=physical.crouch&&queued.simulation_paused&&crouched&&!raw_crouch
        &&world.resource::<HeatProof>().burst.as_ref().is_some_and(|b|b.crouch);
    if retained_crouch{physical.crouch=false;}
    if owned_button{physical.heat=false;}
    if raw||physical.interactive(){let error=format!("manual movement/heat during isolated heat proof raw={raw} raw_crouch={raw_crouch} physical={physical:?} owned_button={owned_button} paused={} crouched={crouched} retained_crouch={retained_crouch}",queued.simulation_paused);world.resource_mut::<HeatProof>().fail(error);return;}
    if matches!(phase,HeatPhase::Seek|HeatPhase::Burst|HeatPhase::Drain){
        let result=burst_steer(world,contacts);
        if let Err(e)=result{world.resource_mut::<HeatProof>().fail(e);}
        return;
    }
    if phase==HeatPhase::Recover{
        let dt=*dt;
        if let Some(chunk)=chunk{heat_pending_motion(world,chunk,dt);}
        return;
    }
    if phase!=HeatPhase::Aim||!queued.local.controls_enabled||queued.simulation_paused||queued.local.shop_open||queued.local.shop.is_some(){return;}
    let dt=*dt;let camera=play.bridge.runtime().camera();let pilot=world.resource::<Pilot>();let dir=pilot.dir;let heading=pilot.heading;let pitch=pilot.pitch;
    let scene=match contacts.get(world){Ok(v)=>v,Err(_)=>return};
    let Some(chunk)=chunk else{return;};let target=old_target.or_else(||heat_survey(world,&scene,prior,chunk));
    let Some(target)=target else{drop(scene);world.resource_mut::<HeatProof>().fail(format!("no verified frozen visible ground target in actual chosen {chunk:?} survey"));return;};let Some(aim)=(target-camera.origin_body).try_normalize()else{return;};
    let Some(flat)=(aim-dir*aim.dot(dir)).try_normalize()else{return;};
    let yaw=heading.cross(flat).dot(-dir).atan2(heading.dot(flat));let down=aim.dot(dir).clamp(-1.,1.).asin()-pitch;
    let aligned=aim.angle_between(camera.forward)<0.025&&yaw.abs()<0.03&&down.abs()<0.03;
    let hit=aligned&&heat_ground(world,&scene,camera.forward,chunk).is_some_and(|g|g.point.distance(target)<0.6&&prior.is_none_or(|p|p.distance(g.point)>=5.));
    drop(scene);
    let mut p=world.resource_mut::<HeatProof>();
    if p.target.is_none(){p.target=Some(target);println!("HEAT_PROOF target shot={} chunk={chunk:?} point={target:?}",p.impacts.len()+1);}
    if hit{p.offers=p.offers.saturating_add(1);if p.offers>60{p.fail("configured cadence did not accept bounded offered trigger");return;}}
    drop(p);
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){
        // Do not alter controls_enabled, simulation_paused, shop, authority or
        // current camera. Only submit ordinary input while actually admitted.
        frame.local.movement.yaw_rad=if hit{0.}else{yaw.clamp(-2.*dt,2.*dt)};
        frame.local.movement.pitch_rad=if hit{0.}else{down.clamp(-1.5*dt,1.5*dt)};
        frame.local.heat_held=hit;
    }
}
/// Read-only hook from the actual existing confirmed ControlsTick. The
/// production caller owns dispatch/receipt publication; this module never
/// mutates them. No resource in ordinary gameplay => immediate return.
pub(super) fn record_heat_tick(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,stream:&GlobalStreamRender){
    use global_coop_adapter::{ConfiguredVisualEvent,ConfiguredVisualStage};
    let native=world.get_resource::<FrameCount>().map(|v|v.0);
    let Some(mut p)=world.get_resource_mut::<HeatProof>()else{return;};
    if p.finishing.is_some()||p.error.is_some(){return;}
    if let Some(b)=p.burst.as_mut().filter(|b|b.visual.target.is_some()){
        b.visual.tick_target=native.zip(tick.solo_scene.as_ref().and_then(|scene|scene.target));
    }
    if p.burst.is_some(){
        if let Err(e)=burst_tick(&mut p,play,tick,stream){p.fail(e);}
        return;
    }
    let events=&tick.session.configured_visual.events;
    if events.is_empty(){return;}
    let Some(chunk)=p.chunk else{p.fail("configured lifecycle before actual local chunk pinned");return;};
    if play.bridge.role()!=SessionRole::Solo||tick.session.configured_visual.world!=play.bridge.extended_world_identity(){p.fail("foreign configured lifecycle");return;}
    for event in events {
        let ConfiguredVisualEvent::Path{action,stage,..}=*event else{p.fail("configured activation without an eligible actual path");return;};
        if p.selected!=Some(action.tool_index)||play.bridge.economy().is_none_or(|e|e.selected().id!=HEAT_TOOL||e.selected_index()!=action.tool_index){p.fail("unexpected actual selected tool lifecycle");return;}
        match stage{
            ConfiguredVisualStage::Started=>{
                if p.phase!=HeatPhase::Aim||p.launched.is_some()||p.target.is_none()||p.offers==0{p.fail("unexpected/repeated real configured launch");return;}
                p.launched=Some(action.serial);p.set(HeatPhase::Impact);
                println!("HEAT_PROOF launch shot={} serial={} tool={HEAT_TOOL} actual_origin={:?} actual_end={:?} owner_s={} due_s={}",p.impacts.len()+1,action.serial,action.origin_body,action.end_body,action.launched_owner_s,action.due_owner_s);
            },
            ConfiguredVisualStage::Ground{point_body,changed:true,..}=>{
                if p.phase!=HeatPhase::Impact||p.launched!=Some(action.serial)||p.impacts.len()>=2{p.fail("unmatched configured Ground completion");return;}
                let SessionFrameAuthority::Solo(runtime)=&tick.session.authority else{p.fail("missing actual Solo receipt authority");return;};
                let matching:Vec<_>=runtime.heat.receipts.iter().filter(|r|r.contact.point.distance(point_body)<1e-5&&r.delta.newly_thawed_m2>0.).collect();
                if matching.len()!=1{p.fail("configured Ground completion lacks unique positive canonical receipt");return;}
                let receipt=matching[0];let Some(now)=heat_baseline(play,chunk)else{p.fail("missing actual post-receipt canonical read");return;};let Some(before)=p.shot_base else{p.fail("missing pre-shot canonical read");return;};
                if stream.state().grid().cell_for(receipt.contact.direction)!=Some(chunk)||now.source<=before.source||now.area<=before.area||!receipt.delta.newly_thawed_m2.is_finite(){p.fail("actual receipt did not positively thaw selected canonical chunk");return;}
                let impact=HeatImpact{serial:action.serial,point:receipt.contact.point,area:now.area,source:now.source,delta:receipt.delta.newly_thawed_m2};
                if p.impacts.last().is_some_and(|x|x.serial==impact.serial||x.source>=impact.source||x.point.distance(impact.point)<5.){p.fail("repeated receipt/target or stale sequence");return;}
                p.impacts.push(impact);p.set(HeatPhase::Recover);
                println!("HEAT_PROOF receipt shot={} serial={} tool={HEAT_TOOL} chunk={chunk:?} source={} area_m2={} actual_delta_m2={} contact={:?} frontier_before={}",p.impacts.len(),impact.serial,impact.source,impact.area,impact.delta,impact.point,before.frontier);
            },
            other=>{p.fail(format!("actual configured shot failed: {other:?}"));return;}
        }
    }
}

// Separate all-catalog sustained-input mode. This uses exactly the same real
// UI purchase, control queue, authoritative hit receipts and scene as the
// legacy two-shot proof. A sought target is only an aim hint, never a receipt.
fn burst_ground(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,forward:DVec3,foot:ChunkId,remote:bool)->Option<(ChunkId,global_heat::GroundContact)>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let economy=play.bridge.economy()?;
    if economy.selected().id!=id||!economy.is_owned(economy.selected_index())||!economy.selected().supported{return None;}
    let (pulse,_)=if matches!(&economy.selected().effect,preview_economy::ForestHeatEffect::Direct){
        economy.server_pulse_profile(economy.selected_index())?
    }else{economy.server_configured_profile(economy.selected_index())?};
    let pilot=world.get_resource::<Pilot>()?;
    let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let snow=world.get_resource::<GlobeSnow>()?;
    let camera=play.bridge.runtime().camera();
    let frost=play.bridge.surface()?;
    // Short reach cases explicitly crouch before surveying (no invented
    // standing envelope). For other tools this is the exact nominal resolver.
    let aim=BodyHeatAim{frame:pilot.frame,origin:camera.origin_body,forward:forward.try_normalize()?,eye_height_m:0.};
    let target=global_object_heat::resolve_heat_target_with_radius(world,scene,&view.terrain,frost,economy.selected(),aim,play.bridge.runtime().snow_depth_m(),pulse.radius_m).ok()?;
    let HeatTarget::Ground(hit)=target else{return None;};
    let chunk=stream.state().grid().cell_for(hit.direction)?;
    let row=snow.resident.get(&chunk)?;
    if remote==(chunk==foot)||stream.active_request(chunk)!=Some(row.request)
        ||stream.active_entities(chunk).is_none_or(|(e,_)|e!=row.parent){return None;}
    Some((chunk,hit))
}
/// Actual first visible object frost receiver through the same native contact
/// resolver and selected catalog. A sight-only survey never credits a mark.
fn burst_object(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,forward:DVec3,tree_only:bool)->Option<ObjectFrostContact>{
    let play=world.get_resource::<NativeSessionPlay>()?;let e=play.bridge.economy()?;
    if e.selected().id!=id||!e.is_owned(e.selected_index())||!e.selected().supported{return None;}
    let (pulse,_)=e.server_pulse_profile(e.selected_index())?;
    let view=world.get_resource::<WorldView>()?;let pilot=world.get_resource::<Pilot>()?;
    let aim=BodyHeatAim{frame:pilot.frame,origin:play.bridge.runtime().camera().origin_body,forward:forward.try_normalize()?,eye_height_m:0.};
    match global_object_heat::resolve_heat_target_with_radius(world,scene,&view.terrain,play.bridge.surface()?,e.selected(),aim,play.bridge.runtime().snow_depth_m(),pulse.radius_m).ok()?{
        HeatTarget::Object(hit) if !tree_only||hit.site.surface==global_object_frost::ObjectSurface::VegetationSnow=>Some(hit),_=>None,
    }
}
fn fresh_object_point(point:DVec3,recent:&std::collections::VecDeque<DVec3>)->bool{
    point.is_finite()&&recent.iter().all(|p|point.distance(*p)>=0.28)
}
fn burst_object_survey(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,seed:Option<DVec3>,tree_only:bool,
    recent:&std::collections::VecDeque<DVec3>,round:u64)->Option<DVec3>{
    let play=world.get_resource::<NativeSessionPlay>()?;let pilot=world.get_resource::<Pilot>()?;
    let eye=play.bridge.runtime().camera();let d=pilot.dir.try_normalize()?;
    let forward=pilot.heading.try_normalize()?;let right=forward.cross(d).try_normalize()?;
    // Preserve the actual receiver as long as it is still the first visible
    // contact. Survey a deterministic finite fan around the real player,
    // never teleport, spawn geometry or use a synthetic target.
    if let Some(hit)=seed.and_then(|p|burst_object(world,scene,id,p-eye.origin_body,tree_only)).filter(|h|fresh_object_point(h.live_body_point,recent)){return Some(hit.live_body_point);}
    if let Some(hit)=burst_object(world,scene,id,eye.forward,tree_only).filter(|h|fresh_object_point(h.live_body_point,recent)){return Some(hit.live_body_point);}
    // Each frame sees a different bounded ray bank. Include small angular
    // offsets so a real roof/vegetation cap can be swept after its first
    // local mark clears. Only actual fresh first-contact rays qualify.
    let pitches=[0.0f64,0.10,-0.10,0.22,-0.22,0.45,-0.45,0.65];
    let angles=[0.0f64,0.04,-0.04,0.12,-0.12,0.35,-0.35,0.75,-0.75,1.3,-1.3,1.9,-1.9,2.55,-2.55,std::f64::consts::PI];
    let n=pitches.len()*angles.len();
    for i in 0..16{
        let idx=((round as usize).wrapping_mul(16)+i)%n;
        let pitch=pitches[idx/angles.len()];let angle=angles[idx%angles.len()];
        let f=(forward*angle.cos()+right*angle.sin())*pitch.cos()+d*pitch.sin();
        if let Some(hit)=burst_object(world,scene,id,f,tree_only).filter(|h|fresh_object_point(h.live_body_point,recent)){return Some(hit.live_body_point);}
    }
    None
}
/// Deterministic near-centre actual contact hints for the matched dry route.
/// Keep the 800m² configured cap away from the chunk edge; each hint must
/// resolve through the existing first-hit geometry. This runs before timing.
fn bench_sweep_acquire(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,foot:ChunkId)->Result<(Vec<u16>,Vec<DVec3>),String>{
    let stream=world.get_resource::<GlobalStreamRender>().ok_or("missing actual route stream")?;let center=stream.state().grid().center(foot).ok_or("missing actual route center")?;
    let view=world.get_resource::<WorldView>().ok_or("missing actual route terrain")?;let radius=view.terrain.radius_m();
    let camera=world.get_resource::<NativeSessionPlay>().ok_or("missing actual route camera")?.bridge.runtime().camera();
    let tangent=center.cross(DVec3::Y).try_normalize().ok_or("invalid dry route tangent")?;let second=center.cross(tangent).try_normalize().ok_or("invalid dry route tangent")?;
    let mut anchors=Vec::with_capacity(BENCH_SWEEP_TARGETS);let mut ids=Vec::with_capacity(BENCH_SWEEP_TARGETS);
    // Same finite candidate order and identifiers on every renderer, selected
    // before measured input. Each sector has precisely these 5 predeclared
    // nearby variants. No timed target acquisition or after-the-fact edits.
    const VARIANTS:[(f64,f64);5]=[(8.,0.),(10.,0.),(6.5,0.),(8.,0.12),(8.,-0.12)];
    for i in 0..BENCH_SWEEP_TARGETS{
        let angle=i as f64*std::f64::consts::TAU/BENCH_SWEEP_TARGETS as f64;
        for (variant,(distance,offset)) in VARIANTS.into_iter().enumerate(){
            let candidate_id=(i*VARIANTS.len()+variant) as u16;
            let theta=angle+offset;let a=distance/radius;let d=tangent*theta.cos()+second*theta.sin();let ray=(center*a.cos()+d*a.sin()).normalize();
            let Some(sample)=view.terrain.sample(ray)else{println!("HEIGHTFIELD_ROUTE_BENCH sweep_reject id={candidate_id} reason=missing_terrain");continue;};
            if sample.water_surface_radius_m.is_some()||sample.slope_radians()>35f64.to_radians()||view.support.walkable_ground(&view.terrain,ray).is_none(){println!("HEIGHTFIELD_ROUTE_BENCH sweep_reject id={candidate_id} reason=not_dry_walkable");continue;}
            let target=sample.ground_position();let Some(aim)=(target-camera.origin_body).try_normalize()else{println!("HEIGHTFIELD_ROUTE_BENCH sweep_reject id={candidate_id} reason=invalid_aim");continue;};
            let Some((_,hit))=burst_ground(world,scene,id,aim,foot,false)else{println!("HEIGHTFIELD_ROUTE_BENCH sweep_reject id={candidate_id} reason=actual_first_hit_obstructed");continue;};
            let radial=hit.direction.distance(center)*radius;let error=hit.point.distance(target);
            let separation=anchors.iter().map(|a:&DVec3|a.distance(hit.point)).fold(f64::INFINITY,f64::min);
            if radial>12.||error>1.||separation<3.{println!("HEIGHTFIELD_ROUTE_BENCH sweep_reject id={candidate_id} reason=actual_geometry radial_m={radial} aim_error_m={error} separation_m={separation} actual_hit={:?} intended_ground={target:?}",hit.point);continue;}
            ids.push(candidate_id);anchors.push(hit.point);break;
        }
    }
    if anchors.len()<BENCH_SWEEP_MIN_TARGETS{return Err(format!("actual matched sweep only {} dry separated anchors among predeclared candidates; required {BENCH_SWEEP_MIN_TARGETS}; IDs={ids:?}",anchors.len()));}
    Ok((ids,anchors))
}
fn bench_acquire(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,foot:ChunkId,prior:Option<DVec3>)->Option<DVec3>{
    let stream=world.get_resource::<GlobalStreamRender>()?;let center=stream.state().grid().center(foot)?;
    let view=world.get_resource::<WorldView>()?;let radius=view.terrain.radius_m();
    let camera=world.get_resource::<NativeSessionPlay>()?.bridge.runtime().camera();
    let actual=|target:DVec3|{let aim=(target-camera.origin_body).try_normalize()?;let (_,hit)=burst_ground(world,scene,id,aim,foot,false)?;
        (hit.direction.distance(center)*radius<6.&&hit.point.distance(target)<1.).then_some(hit.point)};
    if let Some(hit)=prior.and_then(|target|actual(target)){return Some(hit);}
    let tangent=center.cross(DVec3::Y).try_normalize()?;let second=center.cross(tangent).try_normalize()?;
    for i in 0..8{let angle=i as f64*std::f64::consts::TAU/8.;let d=tangent*angle.cos()+second*angle.sin();let a=3./radius;
        let ray=(center*a.cos()+d*a.sin()).normalize();let Some(target)=view.terrain.ground_position(ray)else{continue;};
        if let Some(hit)=actual(target){return Some(hit);}
    }
    None
}
fn burst_survey(world:&World,scene:&SceneContactQuery<'_,'_>,id:&str,foot:ChunkId,remote:bool)->Option<DVec3>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let economy=play.bridge.economy()?;
    let reach=f64::from(economy.selected().reach_m);
    let view=world.get_resource::<WorldView>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let frost=play.bridge.surface()?;
    let camera=play.bridge.runtime().camera();
    let d=pilot.dir.try_normalize()?;
    let forward=pilot.heading.try_normalize()?;
    let right=forward.cross(d).try_normalize()?;
    let depth=play.bridge.runtime().snow_depth_m();
    // Try fractions of the actual selected reach. The near inclinations
    // avoid the vertical pitch clamp for a valid crouched short-range hit.
    // Survey never moves the body or changes the surface/canonical records.
    let fractions=if remote{[0.92,0.78,0.64,0.5,0.35,0.2,0.12]}else{[0.55,0.72,0.35,0.22,0.12,0.85,0.94]};
    for fraction in fractions{
        let metres=reach*fraction;
        if metres<0.08{continue;}
        for angle in [0.,0.65,-0.65,1.3,-1.3,2.1,-2.1,std::f64::consts::PI]{
            let tangent=forward*angle.cos()+right*angle.sin();
            let a=metres/view.terrain.radius_m();
            let direction=(d*a.cos()+tangent*a.sin()).normalize();
            if view.terrain.sample(direction).is_none_or(|x|x.water_surface_radius_m.is_some()){continue;}
            if frost.frost_at(direction).is_none_or(|v|v==0){continue;}
            let Some(r)=view.terrain.frost_support_radius_m(direction)else{continue;};
            let Ok(Some(candidate))=global_heat::first_ground_contact_checked(&view.terrain,frost,depth,
                direction*(r+depth+0.03),-direction,depth+0.06,None)else{continue;};
            let Some(aim)=(candidate.point-camera.origin_body).try_normalize()else{continue;};
            if let Some((_,hit))=burst_ground(world,scene,id,aim,foot,remote){
                if hit.point.distance(candidate.point)<0.6{return Some(hit.point);}
            }
        }
    }
    None
}
fn burst_steer(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>)->Result<(),String>{
    world.resource_scope(|world,mut p:Mut<HeatProof>|{
        let phase=p.phase;
        // An actual released queue remains untouched. Already-launched
        // configured effects are observed separately until their true outcome.
        if phase==HeatPhase::Drain{
            // Recovery-only test: after genuine release, exercise ordinary
            // local movement/look on the actual current bounded fallback.
            // No canonical grants, synthetic heat, or teleport.
            let needed=p.live_heightfield.as_ref().and_then(|l|l.capacity.as_ref()).is_some_and(|r|r.latest.is_some()&&(r.release_walk<0.10||r.release_look<0.01));
            if needed&&let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){
                if !frame.simulation_paused&&frame.local.controls_enabled&&!frame.local.heat_held&&!frame.local.shop_open&&frame.local.shop.is_none(){frame.local.movement.right=0.15;frame.local.movement.yaw_rad=0.004;}
            }
            return Ok(());
        }
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return Ok(());};
        let Some((queued,dt))=play.queued.as_ref()else{return Ok(());};
        let dt=*dt;
        if !dt.is_finite()||dt<=0.||!queued.local.controls_enabled||queued.local.shop_open||queued.local.shop.is_some(){return Ok(());}
        let paused=queued.simulation_paused;
        let heat_held=queued.local.heat_held;
        if let Some(b)=p.burst.as_mut().filter(|b|matches!(b.mode,BurstMode::Stress|BurstMode::Control)){
            b.timing.offered=heat_held;b.timing.queue_dt=dt;
            if b.mode==BurstMode::Control&&phase==HeatPhase::Burst{b.timing.start.get_or_insert_with(Instant::now);}
        }
        let pilot=world.resource::<Pilot>();
        if !pilot.captured{return Ok(());}
        let stream=world.resource::<GlobalStreamRender>();
        let Some(foot)=stream.state().grid().cell_for(pilot.dir)else{return Ok(());};
        let runtime=play.bridge.runtime();
        let body=runtime.movement().foot_body();
        let camera=runtime.camera();
        let dir=pilot.dir;
        let heading=pilot.heading;
        let pitch=pilot.pitch;
        let selected=play.bridge.economy().ok_or("missing actual tool owner")?;
        if selected.selected().id!=p.tool||!selected.is_owned(selected.selected_index()){return Err("selected burst catalog tool changed".into());}
        let b=p.burst.as_ref().ok_or("missing burst witness")?;
        let road_mode=p.road_regression.is_some();
        let road_pending_motion=p.road_regression.as_ref().is_some_and(|r|r.dirty_walk_m<0.25)&&ROAD_REGRESSION_PAIR.iter().any(|id|play.pending.contains(id));
        let remote=b.remote;let crouch=b.crouch;let route_benchmark=p.live_heightfield.as_ref().is_some_and(|l|l.bench.is_some());let object_mode=b.visual.object_mode();let tree_only=b.visual.target==Some(VisualReceiver::Vegetation);
        let mut offer=MovementInput{crouch,..default()};
        if paused{
            // The input remains physically held in this diagnostic, but a
            // genuinely paused queue must not be forced to process heat.
            // Only offer the ordinary movement/look inputs when that queue
            // was actually enabled; the production gate decides acceptance.
            if phase!=HeatPhase::Burst{return Ok(());}
            let before=heat_baseline(play,foot).zip(play.bridge.confirmed_world_time());
            let b=p.burst.as_mut().unwrap();
            if b.held_button{b.offers_while_pending+=1;}
            if !route_benchmark&&(b.moved_m<0.25||road_mode&&b.pending_moved_m<0.25){offer.right=0.15;offer.yaw_rad=0.004;}
            b.motion_before=Some((body,camera.forward,false));
            if let Some((before,clock))=before{b.pending_before=Some(PendingMotionWitness{before,clock,body,look:camera.forward});}
            if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){
                frame.local.movement=offer;
                // Do not write a heat grant, clear simulation_paused, or
                // mutate any authority/collision/presentation readiness.
            }
            return Ok(());
        }
        if phase==HeatPhase::Seek&&road_mode{
            let b=p.burst.as_mut().unwrap();
            let (approach,seam)=road_regression_plan(stream.state().grid(),&b.route).ok_or("actual Homebase road does not cross required 18241/18242 pair")?;
            while b.at<=approach&&b.route.get(b.at).is_some_and(|target|target.normalize().distance(dir)*body.length()<0.65){b.at+=1;}
            let next=b.route.get(b.at).copied();let reached=b.at>approach;
            let r=p.road_regression.as_mut().unwrap();r.start_body.get_or_insert(body);
            if let Some(last)=r.last_body.replace(body){let step=body.distance(last);if !step.is_finite()||step>2.{return Err("nonordinary road regression route step".into());}r.walk_m+=step;}
            r.approach=Some(approach);r.seam=Some(seam);
            if !reached{
                if let Some(target)=next&&let Some(to)=(target-dir*target.dot(dir)).try_normalize(){let off=heading.cross(to).dot(-dir).atan2(heading.dot(to));offer.forward=if off.abs()<0.22{0.65}else{0.};offer.yaw_rad=off.clamp(-1.5*dt,1.5*dt);}
                if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){frame.local.movement=offer;}
                return Ok(());
            }
            if !ROAD_REGRESSION_PAIR.contains(&foot)||r.walk_m<5.{return Err("actual road route failed to reach required pair normally".into());}
            let caps=ROAD_REGRESSION_PAIR.map(|id|forest_snow_heightfield_pilot::qa_road_route_candidate(world,id));
            if !caps.into_iter().all(|v|v){return Ok(());}
            r.road_cap_seen=caps;
        }
        if phase==HeatPhase::Seek&&p.live_heightfield.is_some(){
            // First follow the real Homebase access corridor. Then aim for a
            // nearby resident dry interior candidate; no teleport or forced
            // availability. Production support/collision remains the owner.
            let b=p.burst.as_mut().unwrap();
            while b.route.get(b.at).is_some_and(|target|target.normalize().distance(dir)*body.length()<0.65){b.at+=1;}
            let access_clear=!b.route.is_empty()&&b.at>=b.route.len();
            let access_target=b.route.get(b.at).copied();let route_at=b.at;let route_len=b.route.len();
            let live=p.live_heightfield.as_mut().unwrap();
            let start=*live.start_body.get_or_insert(body);
            if let Some(last)=live.last_seek_body.replace(body){let step=body.distance(last);if !step.is_finite()||step>2.{return Err("nonordinary live route body step".into());}live.seek_moved+=step;}
            if access_clear&&live.candidate.is_none(){
                if let Some((id,d))=live_candidate(world,foot,dir,start,&live.rejected,live.bench.as_ref().map(|_|BENCH_DRY_CHUNK)){
                    live.candidate=Some(id);live.target=Some(d);live.last_seek_probe=None;
                    println!("HEIGHTFIELD_LIVE_PROOF route_candidate={id:?} current_foot={foot:?} target_dir={d:?} actual_body={body:?}");
                }
            }
            let target=live.target.or(access_target);
            let at_center=live.candidate==Some(foot)&&live.target.is_some_and(|d|d.distance(dir)*body.length()<3.0);
            let remaining=target.map_or(f64::INFINITY,|t|t.normalize().distance(dir)*body.length());
            if live.last_seek_probe.is_none_or(|(at,_,_)|at.elapsed()>=Duration::from_secs(3)){
                let progress=live.last_seek_probe.map_or(0.,|(_,old,_)|body.distance(old));
                let approach=live.last_seek_probe.map_or(0.,|(_,_,previous)|previous-remaining);
                println!("HEIGHTFIELD_LIVE_PROOF seek body={body:?} foot={foot:?} route_at={}/{} candidate={:?} remaining_m={remaining} step_last_3s_m={progress} approach_last_3s_m={approach} seek_walk_m={} at_center={at_center}",route_at,route_len,live.candidate,live.seek_moved);
                if !at_center&&live.candidate.is_some()&&remaining>3.&&live.last_seek_probe.is_some()&&progress<0.10&&approach<0.10 {
                    let blocked=live.candidate.take().unwrap();live.rejected.insert(blocked);live.target=None;live.last_seek_probe=None;
                    println!("HEIGHTFIELD_LIVE_PROOF candidate_blocked={blocked:?} real_collision_or_no_motion=true");
                    return Ok(());
                }
                live.last_seek_probe=Some((Instant::now(),body,remaining));
            }
            if !at_center {
                if let Some(target)=target&&let Some(to)=(target-dir*target.dot(dir)).try_normalize(){
                    let off=heading.cross(to).dot(-dir).atan2(heading.dot(to));
                    offer.forward=if off.abs()<0.25{0.8}else{0.};offer.yaw_rad=off.clamp(-1.5*dt,1.5*dt);
                    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){frame.local.movement=offer;}
                }
                return Ok(());
            }
            // The real render owner must confirm fallback-suppressed coupled
            // page+wall and actual active GPU ack before ordinary heat begins.
            if !live.old_bench()&&live_top_snapshot(world,live.lease).is_none_or(|q|q.chunk!=foot||q.simple_edge!=live.simple_bench()||q.gpu_ack!=q.token||q.token==0||!q.fallback_suppressed){return Ok(());}
        }
        let mut candidate=None;
        let mut aligned=false;
        let large_road_plasma=p.tool=="plasmawerfer";
        let road_aim=if phase==HeatPhase::Burst{p.road_regression.as_mut().and_then(|r|{
            let dwell=if large_road_plasma{4_000}else{9_600/r.anchors.len().max(1)};let index=r.press.map_or(0,|t|((t.elapsed().as_millis() as usize)/dwell).min(r.anchors.len().saturating_sub(1)));
            let target=r.anchors.get(index).copied()?;
            if let Some(press)=r.press{if r.offered_mask&(1u16<<index)==0{println!("ROAD_PAIR_REGRESSION anchor_offer index={index} target={target:?} elapsed_ms={}",press.elapsed().as_millis());}r.offered_mask|=1u16<<index;}
            Some(target)
        })}else{None};
        let fixed_bench_aim=if road_aim.is_some(){road_aim}else if phase==HeatPhase::Burst{
            p.live_heightfield.as_mut().and_then(|l|l.bench.as_mut()).and_then(|bench|{
                if let Some(sweep)=bench.sweep.as_mut(){
                    let slot=sweep.slot();let point=*sweep.anchors.get(slot)?;
                    if sweep.press.is_some(){
                        sweep.offered_mask|=1u16<<slot;
                        if sweep.last_slot!=Some(slot){println!("HEIGHTFIELD_ROUTE_BENCH sweep_slot={} target={point:?} elapsed_ms={}",slot,sweep.press.unwrap().elapsed().as_millis());sweep.last_slot=Some(slot);}
                    }
                    Some(point)
                }else{bench.aim}
            })
        }else{None};
        if let Some(target)=fixed_bench_aim{
            // Fixed genuine acquired target from Seek, ordinary camera steering;
            // real gameplay independently resolves every current ray. No survey
            // or duplicate QA contact queries occur in this measured branch.
            let aim=(target-camera.origin_body).try_normalize().ok_or("invalid fixed benchmark target")?;
            let flat=(aim-dir*aim.dot(dir)).try_normalize().ok_or("vertical fixed benchmark target")?;
            let yaw=heading.cross(flat).dot(-dir).atan2(heading.dot(flat));let down=aim.dot(dir).clamp(-1.,1.).asin()-pitch;
            offer.yaw_rad=yaw.clamp(-2.*dt,2.*dt);offer.pitch_rad=down.clamp(-1.5*dt,1.5*dt);candidate=Some(target);
        }else if !crouch||runtime.movement().crouched(){
            if phase==HeatPhase::Burst&&p.live_heightfield.as_ref().is_some_and(|l|l.bench.is_some()){
                p.live_heightfield.as_mut().unwrap().bench.as_mut().unwrap().survey_queries+=1;
                return Err("benchmark would require target survey inside measured burst".into());
            }
            if let Ok(scene)=contacts.get(world){
                // If the previous target is already cleared, acquire a new
                // authentic first contact; otherwise maintain held aim.
                candidate=if object_mode{
                    let recent=&p.burst.as_ref().unwrap().visual.object_points;
                    // A spent actual mark cannot remain the indefinite aim
                    // hint. Reacquire a distinct nearby real receiver; no
                    // stale target is accepted when the current ray blocks.
                    burst_object_survey(world,&scene,&p.tool,p.target,tree_only,recent,p.frames)
                }else if road_mode{
                    if p.road_regression.as_ref().unwrap().anchors.is_empty(){let seam=p.road_regression.as_ref().unwrap().seam.ok_or("actual road seam missing")?;let anchors=road_regression_anchors(world,&scene,&p.tool,foot,seam)?;p.road_regression.as_mut().unwrap().anchors=anchors;}
                    p.road_regression.as_ref().unwrap().anchors.first().copied()
                }else if route_benchmark{
                    if p.live_heightfield.as_ref().and_then(|l|l.bench.as_ref()).is_some_and(|b|b.sweep.is_some()){
                        if p.live_heightfield.as_ref().and_then(|l|l.bench.as_ref()).and_then(|b|b.sweep.as_ref()).is_some_and(|s|s.anchors.is_empty()){
                            let (ids,anchors)=bench_sweep_acquire(world,&scene,&p.tool,foot)?;
                            let sweep=p.live_heightfield.as_mut().unwrap().bench.as_mut().unwrap().sweep.as_mut().unwrap();
                            sweep.anchor_ids=ids;sweep.anchors=anchors;
                            println!("HEIGHTFIELD_ROUTE_BENCH sweep_preacquired anchor_ids={:?} actual_anchors={:?} dwell_ms={} matched_list_required=true",sweep.anchor_ids,sweep.anchors,sweep.dwell_ms());
                        }
                        p.live_heightfield.as_ref().unwrap().bench.as_ref().unwrap().sweep.as_ref().unwrap().anchors.first().copied()
                    }else{bench_acquire(world,&scene,&p.tool,foot,p.target)}
                }else{p.target.and_then(|target|{
                    let aim=(target-camera.origin_body).try_normalize()?;
                    burst_ground(world,&scene,&p.tool,aim,foot,remote).map(|(_,hit)|hit.point)
                }).or_else(||burst_survey(world,&scene,&p.tool,foot,remote))};
                if let Some(target)=candidate{
                    let aim=(target-camera.origin_body).try_normalize().ok_or("invalid actual target direction")?;
                    let flat=(aim-dir*aim.dot(dir)).try_normalize().ok_or("actual target direction is vertical")?;
                    let yaw=heading.cross(flat).dot(-dir).atan2(heading.dot(flat));
                    let down=aim.dot(dir).clamp(-1.,1.).asin()-pitch;
                    offer.yaw_rad=yaw.clamp(-2.*dt,2.*dt);
                    offer.pitch_rad=down.clamp(-1.5*dt,1.5*dt);
                    aligned=aim.angle_between(camera.forward)<0.025&&yaw.abs()<0.03&&down.abs()<0.03
                        &&if object_mode{burst_object(world,&scene,&p.tool,camera.forward,tree_only).is_some()}
                            else if road_mode{road_regression_ground(world,&scene,&p.tool,camera.forward,foot).is_some_and(|h|h.point.distance(target)<0.6)}
                            else if route_benchmark{burst_ground(world,&scene,&p.tool,camera.forward,foot,false).is_some_and(|(_,h)|h.point.distance(target)<0.6)}
                            else{burst_ground(world,&scene,&p.tool,camera.forward,foot,remote).is_some()};
                }
            }
        }
        let mut begin=false;
        if phase==HeatPhase::Seek&&candidate.is_some()&&aligned{
            let snow=world.resource::<GlobeSnow>();
            // Genuine row/request/parent snapshot before any accepted heat.
            let rows=snow.resident.iter().filter_map(|(&id,row)|{
                (stream.active_request(id)==Some(row.request)&&stream.active_entities(id).is_some_and(|(e,_)|e==row.parent)
                    &&!play.pending.contains(&id))
                    .then_some((id,(row.built_tick,play.pending.frontier(id))))
            }).collect::<std::collections::BTreeMap<_,_>>();
            let before=heat_baseline(play,foot).ok_or("missing actual pre-burst canonical read")?;
            if !rows.contains_key(&foot){return Ok(());}
            if road_mode&&ROAD_REGRESSION_PAIR.iter().any(|id|!rows.contains_key(id)){return Ok(());}
            if road_mode{println!("ROAD_PAIR_REGRESSION actual_before foot={foot:?} pair={ROAD_REGRESSION_PAIR:?} source={} area={} rows={:?}",before.source,before.area,ROAD_REGRESSION_PAIR.map(|id|rows.get(&id).copied()));}
            if let Some(live)=p.live_heightfield.as_mut(){
                if let Some(bench)=live.bench.as_mut(){
                    if foot!=BENCH_DRY_CHUNK{return Err("benchmark reached different actual dry chunk".into());}
                    bench.aim=candidate;bench.origin=Some(body);bench.look=Some(camera.forward);bench.warmup_ready=true;
                    println!("HEIGHTFIELD_ROUTE_BENCH preflight mode={} chunk={foot:?} body={body:?} camera={:?} fixed_actual_target={candidate:?} source={} area={}",bench.mode.key(),camera.forward,before.source,before.area);
                }
                if !live.old_bench(){
                let Some(snapshot)=live_top_snapshot(world,live.lease).filter(|q|q.chunk==foot&&q.simple_edge==live.simple_bench()&&q.source==before.source&&q.frontier==before.frontier&&q.gpu_ack==q.token&&q.token!=0&&q.fallback_suppressed)else{return Ok(());};
                let Some(digest)=live_mesh_digest(world,snapshot)else{return Err("actual active heightfield top mesh attributes unavailable".into());};
                let walked=live.seek_moved;
                if walked<0.5 {return Err("live pilot route lacked genuine body movement".into());}
                if live.lease{
                    let Some(cpu)=live_cpu_snapshot(snow).filter(|c|c.chunk==snapshot.chunk&&c.source==snapshot.source&&c.frontier==snapshot.frontier&&c.active&&!c.owed)else{return Ok(());};
                    if !snow.resident.get(&cpu.chunk).is_some_and(|r|r.request==cpu.request&&r.parent==cpu.parent&&r.built_tick==cpu.baseline_built_tick){return Err("lease initial CPU fallback identity mismatch".into());}
                    live.cpu_before=Some(cpu);println!("HEIGHTFIELD_LEASE_PROOF cpu_before={cpu:?}");
                }
                if live.simple_bench(){
                    let wall_mesh=snapshot.wall_slots[0].ok_or("actual simple edge wall mesh/slots absent")?.0;
                    live.wall_digest_before=Some(live_asset_mesh_digest(world,wall_mesh).ok_or("actual fixed simple wall mesh attributes unavailable")?);
                    println!("HEIGHTFIELD_SIMPLE_EDGE_PROOF armed actual_mode={} wall_slots={:?} fixed_wall_digest={:016x}",snapshot.simple_edge,snapshot.wall_slots,live.wall_digest_before.unwrap());
                }
                live.before=Some((snapshot,digest));live.lease_ack_slots=1u8<<snapshot.active_slot;
                println!("HEIGHTFIELD_LIVE_PROOF before={snapshot:?} mesh_digest={digest:016x} actual_walk_m={walked} target={candidate:?}");
                }else if live.seek_moved<0.5{return Err("benchmark route lacked genuine body movement".into());}
            }
            let b=p.burst.as_mut().unwrap();b.rows=rows;b.last_source=Some(before.source);b.last_area=Some(before.area);
            p.shot_base=Some(before);p.chunk=Some(foot);p.set(HeatPhase::Burst);
            println!("ALL_TOOL_PROOF burst_start tool={} actual_foot={foot:?} target={candidate:?} source={} area={} remote_required={remote}",p.tool,before.source,before.area);
            begin=true;
        }else if phase==HeatPhase::Burst&&object_mode&&candidate.is_none(){
            // Sweep within the same real held foot/camera envelope when no
            // eligible object has been reacquired. Blocked/miss remain
            // honest samples; the survey rotates and tries another bank.
            offer.yaw_rad=0.45*dt;
        }else if phase==HeatPhase::Seek&&candidate.is_none(){
            // Real normal Homebase access corridor. No synthetic placement
            // or teleport is permitted to reach a short-tool frozen patch.
            let b=p.burst.as_mut().unwrap();
            while b.route.get(b.at).is_some_and(|target|target.normalize().distance(dir)*body.length()<0.65){b.at+=1;}
            if let Some(target)=b.route.get(b.at){
                if let Some(to)=(*target-dir*target.dot(dir)).try_normalize(){
                    let off=heading.cross(to).dot(-dir).atan2(heading.dot(to));
                    offer.forward=if off.abs()<0.22{0.65}else{0.};
                    offer.yaw_rad=off.clamp(-1.5*dt,1.5*dt);
                }
            }
        }
        // Scope is a real one-foot-chunk burst: movement is small, ordinary,
        // and pre-existing active row witnesses must persist. For the remote
        // case the heated chunk is a different resident from the foot.
        if phase==HeatPhase::Burst||begin{
            let elapsed_ms=p.start.elapsed().as_millis();let b=p.burst.as_mut().unwrap();
            let motion_exercise=heat_held||b.mode==BurstMode::Control;
            if motion_exercise{
                if heat_held&&b.mode==BurstMode::Trace&&!b.trace_armed{
                    let native_frame=world.get_resource::<FrameCount>().ok_or("missing actual native trace arm FrameCount")?.0;
                    b.trace_armed=true;
                    // Strict native input queue is already admitted here;
                    // perf owner opens its window, never grants gameplay.
                    println!("ALL_TOOL_TRACE first_admitted_hold native_frame={native_frame} elapsed_ms={elapsed_ms}");
                    crate::forest_perf_probe::arm_hd_heat_capture(native_frame);
                }
                if !route_benchmark&&(b.moved_m<0.3||road_pending_motion){offer.right=0.16;}
                // Real small turn under held trigger; the canonical hit
                // query may reject the actual ray and that is not credit.
                if !route_benchmark&&offer.yaw_rad.abs()<0.004&&(b.look_rad<0.018||road_pending_motion){offer.yaw_rad=0.004;}
                if heat_held{b.offered=b.offered.saturating_add(1);b.held_s+=dt.min(0.20);}
            }
            b.motion_before=Some((body,camera.forward,motion_exercise));
        }
        p.target=candidate;
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>()&&let Some((frame,_))=play.queued.as_mut(){
            // The heat bit is solely from the real persistent input button
            // and existing native input gate. Never overwrite it here.
            frame.local.movement=offer;
        }
        Ok(())
    })
}
fn burst_tick(p:&mut HeatProof,play:&NativeSessionPlay,tick:&ControlsTick,stream:&GlobalStreamRender)->Result<(),String>{
    use global_coop_adapter::{ConfiguredVisualEvent,ConfiguredVisualStage};
    let SessionFrameAuthority::Solo(runtime)=&tick.session.authority else{return Err("burst proof lost actual Solo authority".into());};
    let batch=&tick.session.configured_visual;
    let receipts=tick.session.confirmed_direct_receipts()?;
    let active=matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain);
    if p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Control)&&(!receipts.is_empty()||!batch.events.is_empty()){
        return Err("no-heat comparator received canonical heat/lifecycle".into());
    }
    if !active{
        if !receipts.is_empty()||!batch.events.is_empty(){return Err("receipt or configured lifecycle before actual burst".into());}
        return Ok(());
    }
    let b=p.burst.as_mut().ok_or("missing burst witness")?;
    let index=p.selected.ok_or("no actual selected burst tool")?;
    if play.bridge.economy().is_none_or(|e|e.selected_index()!=index||e.selected().id!=p.tool){return Err("actual burst runtime selected different catalog tool".into());}
    if (!batch.events.is_empty()&&batch.world!=play.bridge.extended_world_identity())||(!b.configured&&!batch.events.is_empty()){
        return Err("unexpected actual configured lifecycle owner/tool class".into());
    }
    if batch.reset&&!b.inflight.is_empty(){
        b.cancelled+=b.inflight.len() as u32;b.inflight.clear();
    }
    let mut ground_events=Vec::new();
    for event in &batch.events{
        match *event{
            ConfiguredVisualEvent::Path{action,stage,..}=>{
                if action.tool_index!=index{return Err("foreign actual configured lifecycle tool".into());}
                match stage{
                    ConfiguredVisualStage::Started=>{
                        if p.phase!=HeatPhase::Burst||!b.inflight.insert(action.serial){return Err("new or duplicate configured launch after release".into());}
                        b.launches+=1;
                    },
                    ConfiguredVisualStage::Ground{point_body,changed:true,..}=>{
                        if !b.inflight.remove(&action.serial){return Err("unmatched actual configured ground completion".into());}
                        b.completed+=1;ground_events.push(point_body);
                    },
                    _=>{
                        if b.inflight.remove(&action.serial){b.cancelled+=1;}
                    }
                }
            },
            ConfiguredVisualEvent::ActivationOnly{tool_index,..}=>{
                if tool_index!=index||p.phase!=HeatPhase::Burst{return Err("activation-only after release or foreign tool".into());}
            }
        }
    }
    let mut accepted=0usize;
    let foot=p.chunk.ok_or("no actual foot chunk pinned")?;
    let now=heat_baseline(play,foot).ok_or("missing actual post-burst canonical state")?;
    if b.visual.target.is_some(){
        let mut object_changes=0;
        if let Some(scene)=tick.solo_scene.as_ref(){
            if let Some(global_session_bridge::SessionHeatTarget::Object(hit))=scene.target{
                b.visual.last_object_target=Some(hit);
                for result in &scene.object_outcomes{
                    if result.changed&&(b.visual.target!=Some(VisualReceiver::Vegetation)||hit.site.surface==global_object_frost::ObjectSurface::VegetationSnow)&&matches!(result.outcome,ObjectContactOutcome::Object(g) if g.geometry==hit.geometry&&g.site.id==hit.site.id&&g.site.surface==hit.site.surface&&g.live_body_point.distance(hit.live_body_point)<0.05){object_changes+=1;}
                }
            }
        }
        if object_changes>0{
            if p.phase!=HeatPhase::Burst||!b.held_button{return Err("actual object change after trigger release".into());}
            b.visual.positive_object_ticks+=1;b.visual.positive_objects+=object_changes;
            if let Some(hit)=b.visual.last_object_target{
                if b.visual.object_points.len()>=24{b.visual.object_points.pop_front();}
                b.visual.object_points.push_back(hit.live_body_point);
            }
            println!("HEAT_VISUAL_PROOF object_receipt actual_changes={object_changes} source={} area={} contact={:?}",now.source,now.area,b.visual.last_object_target);
        }
    }
    for (row,receipt) in receipts.iter().zip(&runtime.heat.receipts){
        if row.tool_index!=Some(index)||receipt.tool_index!=index||row.player!=0{
            return Err("foreign authoritative tool receipt".into());
        }
        if receipt.delta.newly_thawed_m2<=0.{continue;}
        if !receipt.delta.newly_thawed_m2.is_finite()||receipt.delta.changed_cells==0
            ||row.sequence<=b.last_source.unwrap_or(0)||row.sequence>now.source{
            return Err("actual accepted ground receipt did not advance canonical frontier".into());
        }
        if !b.configured&&p.phase==HeatPhase::Drain{return Err("direct receipt after actual trigger release".into());}
        let chunk=stream.state().grid().cell_for(receipt.contact.direction).ok_or("no canonical receipt center chunk")?;
        if p.live_heightfield.is_some()&&chunk!=foot{return Err("live pilot receipt center left active candidate".into());}
        if let Some(road)=p.road_regression.as_mut(){
            if !ROAD_REGRESSION_PAIR.contains(&chunk){return Err("actual road regression receipt center outside exact pair".into());}
            let changed=global_frost_render::DirtyFrostTiles::from_delta(&receipt.delta)?;
            let actual_dirty=dirty_snow_chunks(&changed,stream.state().grid(),&ROAD_REGRESSION_PAIR)?;
            if actual_dirty.len()==2{road.pair_receipts+=1;}
            let elapsed=road.press.ok_or("actual road receipt without genuine raw press")?.elapsed().as_millis() as u64;
            road.first_receipt_ms.get_or_insert(elapsed);road.last_receipt_ms=Some(elapsed);road.receipt_bins[(elapsed/1000).min(9) as usize]+=1;
            road.dirty_ids.extend(actual_dirty.iter().copied());b.hits.extend(actual_dirty.iter().copied());
            println!("ROAD_PAIR_REGRESSION authoritative_receipt source={} area_delta={} actual_contact={:?} dirty_pair={actual_dirty:?}",row.sequence,receipt.delta.newly_thawed_m2,receipt.contact.point);
        }
        if !b.rows.contains_key(&chunk)||(b.remote&&chunk==foot){return Err("receipt center outside witnessed active rows/remote scope".into());}
        if b.configured{
            let pos=ground_events.iter().position(|point|point.distance(receipt.contact.point)<1e-5).ok_or("configured positive receipt lacks matching actual ground lifecycle")?;
            ground_events.remove(pos);
        }
        if p.impacts.len()>=4096{return Err("bounded burst receipt evidence capacity exceeded".into());}
        b.last_source=Some(row.sequence);b.hits.insert(chunk);accepted+=1;
        p.impacts.push(HeatImpact{serial:row.sequence,point:receipt.contact.point,area:now.area,source:row.sequence,delta:receipt.delta.newly_thawed_m2});
        if let Some(sweep)=p.live_heightfield.as_mut().and_then(|l|l.bench.as_mut()).and_then(|b|b.sweep.as_mut()){
            sweep.actual_receipt(receipt.contact.point,receipt.delta.newly_thawed_m2)?;
        }
        println!("ALL_TOOL_PROOF receipt tool={} phase={:?} sequence={} chunk={chunk:?} foot={foot:?} area={} delta_m2={} actual_contact={:?}",
            p.tool,p.phase,row.sequence,now.area,receipt.delta.newly_thawed_m2,receipt.contact.point);
    }
    if !ground_events.is_empty(){return Err("unmatched positive configured ground completion".into());}
    if accepted>0{
        if now.area<=b.last_area.unwrap_or(f64::INFINITY){return Err("accepted positive receipts did not grow actual canonical area".into());}
        b.receipt_ticks+=1;b.last_area=Some(now.area);b.last_source=Some(now.source);
    }else if b.visual.object_mode(){
        // Object marks have their own authoritative result and may not alter
        // ground area or ground receipt sequence. Track actual current values
        // for the existing release/drain stability check, never credit ground.
        b.last_area=Some(now.area);b.last_source=Some(now.source);
    }
    Ok(())
}
fn heat_shot(world:&mut World,p:&mut HeatProof,kind:&str)->Option<CaptureReceipt>{
    if p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Trace){return None;}
    if let Some(b)=p.burst.as_mut().filter(|b|b.mode!=BurstMode::Quick){
        if !matches!(kind,"burst-blank"|"hud-blank"|"visual-blank"|"final"|"heightfield-active-before"|"heightfield-active-after"|"road-pair-before"|"road-pair-after"){return None;}
        b.timing.screenshot=true;
    }
    let native=world.get_resource::<FrameCount>()?.0;
    let path=p.out.join(format!("heat-{:06}-{kind}.png",p.frames));
    let can=p.captures.requested<HEAT_MAX_SHOTS&&p.pending.load(Ordering::Acquire)<2&&absent(&path);
    let (r,new)=p.captures.admit(native,p.frames,path,can)?;
    if new {
        let pending=p.pending.clone();let complete=p.complete.clone();let file=r.path.clone();
        pending.fetch_add(1,Ordering::AcqRel);println!("HEAT_PROOF screenshot_requested native_frame={native} kind={kind}");
        world.spawn(Screenshot::primary_window()).observe(move|event:On<ScreenshotCaptured>|{
            let(w,h)=(event.image.width(),event.image.height());if absent(&file){save_to_disk(file.clone())(event);}
            if std::fs::metadata(&file).is_ok_and(|m|m.is_file()&&m.len()>0){complete.fetch_add(1,Ordering::AcqRel);println!("HEAT_PROOF screenshot_complete native_frame={native} width={w} height={h} path={file:?}");}
            pending.fetch_sub(1,Ordering::AcqRel);
        });
    }Some(r)
}
/// Actual local paint after the existing draw/late-object gate and native
/// camera visibility; accepted receipt, raw held and drawable geometry are
/// independent observations. A blocked or missed ray is not a missing hit.
fn exact_neutral_prefix(start:Vec3,end:Vec3,receiver:Vec3,width:f32,authored_width:f32)->bool{
    // Only a genuinely visible shorter segment on the current receiver ray
    // may count. No stale point, through-wall extension or expanded width.
    let full=receiver-start;let len=full.length();let Some(dir)=full.try_normalize()else{return false;};
    let prefix=end-start;let along=prefix.dot(dir);let side=(prefix-dir*along).length();
    start.is_finite()&&end.is_finite()&&receiver.is_finite()&&len.is_finite()&&width.is_finite()&&authored_width.is_finite()
        &&along>0.015&&along<len-0.002&&side<=0.015&&width>0.&&width<=authored_width+1e-4
}
fn visual_continuity(world:&mut World,p:&mut HeatProof,eligible:bool,native:u32,actual:HeatBaseline){
    let Some(b)=p.burst.as_mut().filter(|b|b.visual.target.is_some())else{return;};
    let v=&mut b.visual;
    if p.phase!=HeatPhase::Burst||!b.held_button||!eligible{v.last_mount=None;return;}
    let raw=world.get_resource::<ButtonInput<MouseButton>>().is_some_and(|m|m.pressed(MouseButton::Left));
    if !raw{v.last_mount=None;return;}
    let read=native_visuals::direct_visual_read(world);
    if !v.started{
        // The actual first mouse press edge is not a held sample. Start
        // only after the ordinary queue offered held input or published a
        // real held visual. No later missing held frame is exempted.
        v.started=b.offered>0||read.as_ref().is_some_and(|r|r.held);
        if !v.started{return;}
    }
    v.held_samples+=1;
    let tick=v.tick_target.filter(|(frame,_)|*frame==native).map(|(_,target)|target);
    let contact=read.as_ref().map(|r|r.contact);
    let transition_target=read.as_ref().and_then(|r|r.neutral_transition_target);
    let blocked_or_miss=matches!(contact,Some(ToolContact::Blocked{..}|ToolContact::Miss));
    let earlier_object=matches!(tick,Some(global_session_bridge::SessionHeatTarget::Object(_)));
    // A real late re-resolve may change an earlier object into a blocker,
    // free aim or actual ground (including exposed ground). Only the explicit
    // current target certifies a short neutral transition, never old contact.
    let transition=transition_target.is_some_and(|p|p.is_finite()&&match contact{
        Some(ToolContact::Ground{contact,..})=>p.distance(contact.point)<=0.02,
        Some(ToolContact::Blocked{..}|ToolContact::Miss)=>true,
        _=>false,
    });
    let uncertified=transition_target.is_some()&&!transition
        ||blocked_or_miss&&earlier_object&&transition_target.is_none();
    if uncertified{v.transition_uncertified+=1;}
    let expected=match contact{
        Some(ToolContact::Ground{contact,..})=>Some((transition_target.filter(|_|transition).unwrap_or(contact.point),false,transition)),
        Some(ToolContact::Object{point,..})=>Some((point,true,false)),
        Some(ToolContact::Blocked{..})=>{v.blocked+=1;transition_target.filter(|_|transition).map(|p|(p,false,true))},
        Some(ToolContact::Miss)=>{v.miss+=1;transition_target.filter(|_|transition).map(|p|(p,false,true))},
        _=>{v.unavailable+=1;None},
    };
    let read_current=read.as_ref().is_some_and(|r|r.native_frame==native&&r.source==actual.source&&Some(r.selected)==p.selected&&r.held);
    if !read_current{v.invalid_read+=1;}
    let neutral_event_ok=!transition||read.as_ref().is_some_and(|r|!r.trigger&&!r.fresh_pulse);
    let mut fail=matches!(contact,None|Some(ToolContact::Unavailable))||!read_current||uncertified||!neutral_event_ok;
    let mut endpoint_ok=false;let mut mount_ok=false;let mut jump=false;let mut draw=false;
    let mut local_count=0;let mut end_error=None;let mut mount_scale=None;let mut neutral=false;
    if let Some((point,object,transition))=expected{
        v.expected+=1;if transition{v.transition_expected+=1;}else if object{v.object+=1;}else{v.ground+=1;}
        let strokes=global_tool_presentation::native_visible_local_strokes(world);
        let mounted=world.get_resource::<global_tool_presentation::MountedToolRead>().copied();
        let root=global_tool_presentation::actual_mounted_root(world,&p.tool);
        let eye=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<Pilot>()).map(|(play,pilot)|{
            let camera=play.bridge.runtime().camera();
            Transform::from_translation(pilot.frame.body_to_local(camera.origin_body).as_vec3())
                .looking_to(pilot.frame.vector_to_local(camera.forward).as_vec3(),pilot.frame.vector_to_local(camera.up).as_vec3())
        });
        if let (Some(mounted),Some(root),Some(eye),Some(r))=(mounted,root,eye,read.as_ref()){
            if let Some(t)=world.get::<Transform>(root){
                let offset=eye.rotation.inverse()*(t.translation-eye.translation);let scale=t.scale;
                mount_scale=Some(scale);
                mount_ok=mounted.id==Some(p.tool.as_str())&&mounted.frame==Some(r.frame)&&mounted.outlet_local.is_some_and(|outlet|outlet.is_finite())
                    &&offset.is_finite()&&scale.is_finite()&&scale.min_element()>0.;
                if mount_ok{
                    // A nearby real receiver may intentionally shrink the
                    // rig for clipping safety. Only a stable body-space
                    // receiver makes a discontinuous scale/eye-space jump a
                    // fault, never ordinary camera motion or target change.
                    if let Some((old_native,old_offset,old_scale,old_point,old_object))=v.last_mount{
                        let target_delta=old_point.distance(point);let offset_delta=offset.distance(old_offset);let scale_delta=scale.distance(old_scale);
                        if old_object==object&&target_delta<0.10{
                            jump=offset_delta>0.08||scale_delta>0.12;
                            if jump{println!("HEAT_VISUAL_PROOF mount_jump native_frame={native} previous_native_frame={old_native} receiver_object={object} old_point={old_point:?} current_point={point:?} target_delta={target_delta} old_offset={old_offset:?} current_offset={offset:?} offset_delta={offset_delta} old_scale={old_scale:?} current_scale={scale:?} scale_delta={scale_delta}");}
                        }
                    }
                    v.last_mount=Some((native,offset,scale,point,object));
                }
            }
        }
        let visible_slots=world.try_query_filtered::<(&Camera,Option<&RenderLayers>,&VisibleEntities),With<GlobalCamera>>()
            .and_then(|mut q|q.single(world).ok().filter(|(c,l,_)|c.is_active&&l.is_none_or(|v|v.intersects(&RenderLayers::layer(0))))
                .map(|(_,_,v)|std::array::from_fn::<bool,2,_>(|i|strokes[i].as_ref().is_some_and(|s|v.entities.values().any(|ids|ids.contains(&s.entity)))))).unwrap_or([false;2]);
        if let Some(read)=read.as_ref(){
            let local_point=read.frame.body_to_local(point).as_vec3();
            let planned=global_tool_presentation::native_object_strokes(world);
            for (i,stroke) in strokes.into_iter().enumerate(){let Some(stroke)=stroke else{continue;};
                // Only real successfully uploaded local paint slots are in
                // this read. Remote/projectile extras cannot count as beam.
                let visible=visible_slots[i];
                let actual_mesh=world.get::<Mesh3d>(stroke.entity).is_some_and(|m|m.0.id()==stroke.mesh)
                    &&world.get_resource::<Assets<Mesh>>().and_then(|a|a.get(stroke.mesh)).is_some_and(|m|m.count_vertices()>2&&m.indices().is_some_and(|i|i.len()>2));
                if !visible||!actual_mesh||stroke.native_frame!=native||stroke.id!=p.tool||world.get::<Visibility>(stroke.entity)!=Some(&Visibility::Inherited)
                    ||!world.get::<InheritedVisibility>(stroke.entity).is_some_and(|v|v.get()){continue;}
                local_count+=1;draw=true;
                let error=stroke.end.distance(local_point);end_error=Some(error);
                let outlet=mounted.and_then(|m|m.outlet_local);
                let start_ok=stroke.object_receiver==object&&stroke.width.is_finite()&&stroke.width>0.
                    &&stroke.start.is_finite()&&stroke.end.is_finite()&&outlet.is_some_and(|out|stroke.outlet.distance(out)<0.01&&stroke.start.distance(out)<0.03);
                let full=start_ok&&!transition&&!stroke.neutral_transition&&error<=0.05;
                let short=start_ok&&object&&!transition&&!stroke.neutral_transition&&!stroke.impact_receiver&&planned[i].is_some_and(|j|
                    j.tip.distance(stroke.outlet)<0.01&&j.start.distance(stroke.start)<0.03&&exact_neutral_prefix(stroke.start,stroke.end,local_point,stroke.width,j.width));
                let current_muzzle=start_ok&&transition&&stroke.neutral_transition&&!stroke.object_receiver&&!stroke.impact_receiver&&neutral_event_ok
                    &&planned[i].is_some_and(|j|j.tip.distance(stroke.outlet)<0.01&&j.start.distance(stroke.start)<0.03
                        &&exact_neutral_prefix(stroke.start,stroke.end,local_point,stroke.width,j.width.min(0.08)));
                // Full path still requires actual exact current endpoint.
                // A proven neutral prefix can only be shorter, collinear,
                // no impact, same outlet/slot and original width bound.
                endpoint_ok|=full||short||current_muzzle;neutral|=short&&!full||current_muzzle;
            }
        }
        if draw{v.drawn+=1;}else{v.missing+=1;}if neutral{v.neutral_prefix+=1;}
        if transition{if draw&&endpoint_ok&&mount_ok&&!jump&&read_current{v.transition_drawn+=1;}else{v.transition_missing+=1;}}
        if !endpoint_ok{v.bad_endpoint+=1;}if !mount_ok{v.bad_mount+=1;}if jump{v.mount_jump+=1;}
        fail|=!draw||!endpoint_ok||!mount_ok||jump;
    }else{v.last_mount=None;}
    if v.target.is_some()&&(!v.last_ok.is_some_and(|ok|ok==!fail)||fail&&!v.first_failure){
        println!("HEAT_VISUAL_PROOF transition native_frame={native} source={} held=true observed_held={} tick_target={tick:?} current_contact={contact:?} expected={expected:?} drawn={draw} local_slots={local_count} endpoint_ok={endpoint_ok} endpoint_error={end_error:?} mount_ok={mount_ok} mount_scale={mount_scale:?} jump={jump} neutral_prefix={neutral} transition_target={transition_target:?} transition_uncertified={uncertified} okay={}",actual.source,read.as_ref().is_some_and(|r|r.held),!fail);
        v.last_ok=Some(!fail);
    }
    let first=fail&&!v.first_failure;if first{v.first_failure=true;}
    if first&&p.captures.requested<HEAT_MAX_SHOTS-1{let shot=heat_shot(world,p,"visual-blank").is_some();if let Some(b)=p.burst.as_mut(){b.visual.first_screenshot=shot;}}
}
fn heat_finish(world:&mut World,p:&mut HeatProof,ok:bool,reason:&str){
    if p.finishing.is_some(){return;}
    if p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Trace){
        // Bounded perf owner is the only success/exit owner in this mode.
        p.fail(reason);p.finished=true;
        println!("ALL_TOOL_TRACE early_failure reason={reason:?}");return;
    }
    let mut ok=ok;let mut timing_error=None;
    if let Some(road)=p.road_regression.as_ref(){
        let sustained=if p.tool=="lava_gun"{road.offered_mask.count_ones()>=road.anchors.len().min(4) as u32&&road.receipt_bins.iter().filter(|&&n|n>0).count()>=3&&road.first_receipt_ms.zip(road.last_receipt_ms).is_some_and(|(first,last)|last.saturating_sub(first)>=3000)}else{true};
        let pass=ok&&sustained&&road.recovered&&road.road_cap_seen.into_iter().all(|v|v)&&road.pair_receipts>0&&ROAD_REGRESSION_PAIR.iter().all(|id|road.dirty_ids.contains(id))&&road.both_pending_frames>0&&road.dirty_walk_m>0.005&&road.dirty_look_rad>0.001&&road.max_gap_ms<1500.&&road.peak_vertices<=98_304&&road.peak_indices<=98_304&&live_capture_saved(&road.pre_capture)&&live_capture_saved(&road.post_capture)&&p.blank==0;
        println!("ROAD_PAIR_REGRESSION RESULT pass={pass} pair={ROAD_REGRESSION_PAIR:?} actual_receipts={} actual_pair_receipts={} sustained_receipt_gate={sustained} offered_anchor_mask={} actual_receipt_time_bins={:?} first_positive_ms={:?} last_positive_ms={:?} actual_dirty_ids={:?} pending_frames={} both_pending_frames={} dirty_walk_m={} dirty_look_rad={} actual_max_gap_ms={} gaps_over100={} actual_route_walk_m={} recovered_bounded_rows_exact_false={:?} actual_road_cap_pair={:?} actual_gpu_road_ack={:?} peak_published_vertices={} peak_published_indices={} blank_frames={} pre_capture={:?} post_capture={:?} pixels_review_required=true",p.impacts.len(),road.pair_receipts,road.offered_mask,road.receipt_bins,road.first_receipt_ms,road.last_receipt_ms,road.dirty_ids,road.pending_frames,road.both_pending_frames,road.dirty_walk_m,road.dirty_look_rad,road.max_gap_ms,road.gaps_over100,road.walk_m,road.final_rows,road.road_cap_seen,road.gpu_road_ack,road.peak_vertices,road.peak_indices,p.blank,road.pre_capture,road.post_capture);
        ok&=pass;
    }
    if let Some(live)=p.live_heightfield.as_ref(){
        if let Some(cap)=live.capacity.as_ref(){
            let continued=cap.revoked.map_or(0,|r|p.impacts.iter().filter(|i|i.source>r.source).count());
            let sweep_ok=live.bench.as_ref().and_then(|b|b.sweep.as_ref()).is_some_and(BenchSweep::passed);
            let pass=ok&&live.before.is_some_and(|(pre,_)|pre.simple_edge&&pre.fallback_suppressed&&pre.gpu_ack==pre.token)&&live.cpu_before.is_some()&&cap.revoked.is_some()&&cap.first_cpu_recovery.is_some()&&cap.latest.is_some()&&continued>0&&sweep_ok&&cap.release_walk>=0.10&&cap.release_look>=0.01&&cap.max_gap_ms<1500.&&live_capture_saved(&live.pre_capture)&&live_capture_saved(&live.post_capture)&&p.blank==0;
            println!("HEIGHTFIELD_CAPACITY_RECOVERY RESULT pass={pass} actual_pre_lease={:?} actual_revoked={:?} actual_cpu_recovered={:?} actual_latest_bounded_fallback={:?} actual_receipts={} continued_receipts_after_revoke={continued} actual_area_delta_m2={} sweep_ok={sweep_ok} released_walk_m={} released_look_rad={} actual_max_gap_ms={} gaps_over100={} blank_frames={} before_capture={:?} after_capture={:?} revoke_reason_not_in_snapshot=true gpu_lease_pass=false pixels_review_required=true",live.before,cap.revoked,cap.first_cpu_recovery,cap.latest,p.impacts.len(),p.shot_base.zip(p.impacts.last()).map_or(0.,|(base,last)|last.area-base.area),cap.release_walk,cap.release_look,cap.max_gap_ms,cap.gaps_over100,p.blank,live.pre_capture,live.post_capture);
            println!("HEIGHTFIELD_LEASE_PROOF RESULT pass=false reason=separate_capacity_fallback_recovery");
            println!("HEIGHTFIELD_SIMPLE_EDGE_PROOF RESULT pass=false reason=separate_capacity_fallback_recovery");
            println!("HEIGHTFIELD_ROUTE_BENCH RESULT mode=simple pass=false reason=separate_capacity_fallback_recovery_not_gpu_comparison");
            ok&=pass;
        }else{
        let live_ok=(if live.old_bench(){live.bench.as_ref().is_some_and(|b|b.old_recovered)}else{live.before.is_some()&&live.after.is_some()})&&(!live.lease||live.lease_ack_slots==3)&&live_capture_saved(&live.pre_capture)&&live_capture_saved(&live.post_capture)&&p.impacts.len()>=(if live.bench.is_some()&&p.burst.as_ref().is_some_and(|b|b.configured){1}else{2})&&p.blank==0;
        let lease_ok=if live.lease{
            let pass=live.cpu_before.zip(live.cpu_after).is_some_and(|(pre,now)|live_same_cpu_row(pre,now)&&now.suppressed>pre.suppressed&&now.submitted==pre.submitted&&now.recovered==pre.recovered&&now.owed&&now.active)&&live.lease_ack_slots==3;
            if let Some((pre,now))=live.cpu_before.zip(live.cpu_after){
                println!("HEIGHTFIELD_LEASE_PROOF RESULT pass={} chunk={:?} source_start={} source_end={} frontier_start={} frontier_end={} cpu_suppressed_delta={} cpu_started_delta={} cpu_published_delta={} cpu_discarded_delta={} outstanding_debt={} baseline_built_tick={} active_slot_acks={} actual_receipts={} blank_frames={} paid_area_delta_m2={} fallback_lane_loss_recovery=not_exercised",ok&&live_ok&&pass,now.chunk,pre.source,now.source,pre.frontier,now.frontier,now.suppressed.saturating_sub(pre.suppressed),now.submitted.saturating_sub(pre.submitted),now.recovered.saturating_sub(pre.recovered),now.discarded.saturating_sub(pre.discarded),now.owed,now.baseline_built_tick,live.lease_ack_slots,p.impacts.len(),p.blank,p.shot_base.zip(p.impacts.last()).map_or(0.,|(base,last)|last.area-base.area));
            }else{println!("HEIGHTFIELD_LEASE_PROOF RESULT pass=false reason=missing_actual_cpu_witness before={:?} after={:?} active_slot_acks={}",live.cpu_before,live.cpu_after,live.lease_ack_slots);}
            pass
        }else{true};
        let simple_ok=if live.simple_bench(){
            let pass=ok&&live_ok&&lease_ok&&live.before.zip(live.after).is_some_and(|((pre,_),now)|pre.simple_edge&&now.simple_edge&&live_same_top(pre,now)&&now.wall_records>0&&now.gpu_ack==now.token&&now.fallback_suppressed&&live.wall_digest_before.zip(live.wall_digest_after).is_some_and(|(d,(token,after))|token==now.token&&d==after));
            println!("HEIGHTFIELD_SIMPLE_EDGE_PROOF RESULT pass={pass} actual_mode_from_slots=true before={:?} after={:?} fixed_wall_digest_before={:?} fixed_wall_digest_after={:?} actual_receipts={} blank_frames={} pixels_review_required=true",live.before,live.after,live.wall_digest_before,live.wall_digest_after,p.impacts.len(),p.blank);
            pass
        }else{true};
        let bench_ok=if let Some(bench)=live.bench.as_ref(){
            let interval=bench.first.zip(bench.last).filter(|((a,t),(b,u))|b>a&&u-t>=8000.);
            let sweep_ok=bench.sweep.as_ref().is_none_or(BenchSweep::passed);
            if let Some(sweep)=bench.sweep.as_ref(){
                println!("HEIGHTFIELD_ROUTE_BENCH SWEEP_RESULT pass={sweep_ok} targets={} offered_mask={} receipt_time_bins={:?} area_time_bins_m2={:?} anchor_receipts={:?} between_receipts={} first_positive_ms={:?} last_positive_ms={:?} anchor_ids={:?} actual_anchors={:?} dwell_ms={} matched_list_required=true",sweep.anchors.len(),sweep.offered_mask,sweep.receipt_bins,sweep.area_bins,sweep.anchor_receipts,sweep.between_receipts,sweep.first_receipt_ms,sweep.last_receipt_ms,sweep.anchor_ids,sweep.anchors,sweep.dwell_ms());
            }
            let pass=ok&&live_ok&&lease_ok&&simple_ok&&sweep_ok&&bench.warmup_ready&&bench.window_complete&&bench.survey_queries==0&&interval.is_some()&&p.chunk==Some(BENCH_DRY_CHUNK)&&bench.aim.is_some();
            if let Some(((first,start),(last,end)))=interval{
                let mode=if p.burst.as_ref().is_some_and(|b|b.configured){"configured"}else{"sustained"};
                println!("SNOW_HEIGHTFIELD_BENCH_WINDOW mode={mode} qpc_start_ms={start:.6} qpc_end_ms={end:.6} survey_queries_in_window={} warmup_ready={}",bench.survey_queries,bench.warmup_ready);
                println!("HEIGHTFIELD_ROUTE_BENCH RESULT mode={} pass={pass} chunk={:?} first_native_frame={first} last_native_frame={last} actual_receipts={} source_start={} source_end={} area_start={} area_end={} survey_queries_in_window={} origin={:?} look={:?} fixed_target={:?} blank_frames={} matched_input_route_not_equal_output=true",bench.mode.key(),p.chunk,p.impacts.len(),p.shot_base.map_or(0,|v|v.source),p.impacts.last().map_or(0,|v|v.source),p.shot_base.map_or(0.,|v|v.area),p.impacts.last().map_or(0.,|v|v.area),bench.survey_queries,bench.origin,bench.look,bench.aim,p.blank);
            }else{println!("HEIGHTFIELD_ROUTE_BENCH RESULT mode={} pass=false reason=missing_actual_bounded_qpc_window",bench.mode.key());}
            pass
        }else{true};
        ok&=live_ok&&lease_ok&&simple_ok&&bench_ok;
        println!("HEIGHTFIELD_LIVE_PROOF RESULT pass={} before={:?} after={:?} receipts={} blank_frames={} seek_walk_m={} actual_pre_capture={:?} actual_post_capture={:?} pixels_review_required=true",ok&&live_ok&&lease_ok,live.before,live.after,p.impacts.len(),p.blank,live.seek_moved,live.pre_capture,live.post_capture);
        }
    }
    if let Some(v)=p.burst.as_ref().map(|b|&b.visual).filter(|v|v.target.is_some()){
        let visual_ok=v.passed();ok&=visual_ok;
        println!("HEAT_VISUAL_PROOF RESULT pass={visual_ok} receiver={:?} expected={} ground={} object={} blocked={} miss={} unavailable={} drawn={} missing={} bad_endpoint={} bad_mount={} mount_jump={} invalid_read={} neutral_prefix={} transition_expected={} transition_drawn={} transition_missing={} transition_uncertified={} positive_object_ticks={} positive_objects={} first_screenshot={}",v.target,v.expected,v.ground,v.object,v.blocked,v.miss,v.unavailable,v.drawn,v.missing,v.bad_endpoint,v.bad_mount,v.mount_jump,v.invalid_read,v.neutral_prefix,v.transition_expected,v.transition_drawn,v.transition_missing,v.transition_uncertified,v.positive_object_ticks,v.positive_objects,v.first_screenshot);
    }
    if p.hud.enabled{
        let h=&p.hud;
        // Object-only marks never imply a ground-mesh pending interval.
        // Retain every real HUD visibility/content check, but no invented
        // ground pending witness if the isolated run had no ground receipt.
        let no_ground_pending_required=p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Control||b.visual.object_mode()&&b.hits.is_empty());
        let hud_pass=h.passed(no_ground_pending_required);ok&=hud_pass;
        println!("HEAT_HUD_PROOF RESULT pass={hud_pass} expected={} clean={} pending_expected={} pending_clean={} blank={} all_missing={} snapshot_missing={} layout_missing={} pending_blank={} world_visible_blank={} physical_wait_blank={} longest_blank={} first_screenshot={} no_ground_pending_required={no_ground_pending_required} inspection=ecs_drawable_not_pixel_assertion",h.expected,h.clean,h.pending,h.pending_clean,h.blank,h.all_missing,h.snapshot_missing,h.layout_missing,h.pending_blank,h.world_visible_blank,h.physical_wait_blank,h.longest_blank,h.first_screenshot);
    }
    if let Some(b)=p.burst.as_ref().filter(|b|b.mode!=BurstMode::Quick){
        let path=p.out.join("heat-timing.tsv");
        if let Err(e)=b.timing.flush(&path){ok=false;timing_error=Some(e);}
        println!("ALL_TOOL_TIMING terminal mode={:?} rows={} minimum_wall_s=10 path={path:?} error={timing_error:?}",b.mode,b.timing.samples.len());
    }
    let m=&p.motion;
    let motion_result=if m.checked>0&&m.moved_m>0.005&&m.look_rad>0.001&&m.moved_m<=0.3{"observed"}else{"unavailable"};
    println!("HEAT_PROOF pending_motion result={motion_result} pending_frames={} eligible_frames={} offers={} checked={} missing_clock={} offered_m={} actual_m={} look_rad={} (distinct diagnostic, not second-shot acceptance)",m.pending_frames,m.eligible_frames,m.offers,m.checked,m.missing_clock,m.offered_m,m.moved_m,m.look_rad);
    println!("HEAT_PROOF RESULT reason={reason:?} pass={ok} selected={:?} actual_chunk={:?} original_user_chunk={REPORTED_USER_HEAT_CHUNK:?} exact_original_chunk={} shots={} frames={} gameplay_frames={} blank_frames={} physical_wait_frames={} elapsed_ms={} (visual inspection pending)",p.selected,p.chunk,p.chunk==Some(REPORTED_USER_HEAT_CHUNK),p.impacts.len(),p.frames,p.gameplay_frames,p.blank,p.physical_wait,p.start.elapsed().as_millis());
    if let Some(b)=p.burst.as_ref(){
        println!("ALL_TOOL_PROOF RESULT tool={} pass={ok} remote_required={} configured={} accepted_receipts={} receipt_ticks={} hold_s={} held_offers={} pending_offers={} actual_walk_m={} actual_look_rad={} pending_walk_m={} pending_look_rad={} launch_count={} ground_completions={} cancelled={} inflight={} foot_dirty_frames={} remote_only_dirty_frames={} hit_chunks={:?} blank_frames={} reason={reason:?}",
            p.tool,b.remote,b.configured,p.impacts.len(),b.receipt_ticks,b.held_s,b.offered,b.offers_while_pending,b.moved_m,b.look_rad,b.pending_moved_m,b.pending_look_rad,b.launches,b.completed,b.cancelled,b.inflight.len(),b.foot_dirty,b.remote_dirty,b.hits,p.blank);
    }
    p.final_capture=heat_shot(world,p,"final");p.finishing=Some((Instant::now(),ok));
}
fn heat_observe(world:&mut World){
    world.resource_scope(|world,mut p:Mut<HeatProof>|{
        if p.finished{return;}
        if let Some((at,ok))=p.finishing{
            if p.pending.load(Ordering::Acquire)==0||at.elapsed()>Duration::from_secs(5){
                let complete=p.complete.load(Ordering::Acquire);let missing=p.pending.load(Ordering::Acquire);
                let final_saved=p.final_capture.as_ref().is_some_and(|r|std::fs::metadata(&r.path).is_ok_and(|m|m.is_file()&&m.len()>0));
                println!("HEAT_PROOF EXIT complete={complete} missing={missing} requested={} final_saved={final_saved}",p.captures.requested);
                p.finished=true;world.write_message(if ok&&complete>0&&missing==0&&complete==p.captures.requested&&final_saved{AppExit::Success}else{AppExit::error()});
            }return;
        }
        if let Some(e)=p.error.take(){heat_finish(world,&mut p,false,&e);return;}
        if !absent(&p.slot){heat_finish(world,&mut p,false,"private save unexpectedly created");return;}
        let limit=if p.live_heightfield.is_some(){240}else if p.burst.is_some(){120}else{90};
        if p.start.elapsed()>Duration::from_secs(limit){heat_finish(world,&mut p,false,"total bounded proof deadline");return;}
        if p.phase!=HeatPhase::Release&&p.phase_since.elapsed()>Duration::from_secs(match p.phase{HeatPhase::Recover=>26,HeatPhase::Seek=>if p.live_heightfield.is_some(){140}else{35},HeatPhase::Burst|HeatPhase::Drain=>55,_=>15}){let reason=format!("bounded {:?} deadline",p.phase);heat_finish(world,&mut p,false,&reason);return;}
        if world.get_resource::<NativeSessionPlay>().is_some_and(|v|v.fatal_visual||v.bridge.fault().is_some()){heat_finish(world,&mut p,false,"actual native scene/core fault");return;}
        if !p.asked&&world.get_resource::<ForestBookAccess>().is_some_and(|a|!a.busy&&!a.can_continue&&a.fresh_solo.ready())
            &&world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden())&&!native_loading::input_blocked(world){
            p.asked=true;println!("HEAT_PROOF actual_start_solo_intent=true");world.write_message(FieldIntent::StartSolo);return;
        }
        let (phase,loading_epoch,active_slot)=native_book::autoproof_phase(world);
        let hidden=world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden);let cover=native_loading::input_blocked(world);
        let exact_solo=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<global_extended_owner::ExtendedSessionOwner>()).is_some_and(|(v,o)|v.bridge.role()==SessionRole::Solo&&v.normal_tree_tag.is_some()
            &&v.bridge.profile().selected_size().is_some_and(|s|s.version()==2&&s.size().key()=="medium")&&v.bridge.station_solo_world()==Some(o.world_identity())&&!v.bridge.station_solo_pending());
        if !exact_solo{if p.phase!=HeatPhase::Release{heat_finish(world,&mut p,false,"selected actual Solo owner changed");}return;}
        let (Some(play),Some(stream),Some(pilot),Some(view),Some(decor),Some(road),Some(snow))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<GlobalStreamRender>(),world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalDecorBridge>(),world.get_resource::<NativeDecorRoad>(),world.get_resource::<GlobeSnow>())else{return;};
        let local_chunk=stream.state().grid().cell_for(pilot.dir);
        let selected_chunk=if p.burst.is_some()&&p.phase==HeatPhase::Seek{local_chunk}else{pinned_heat_chunk(p.chunk,local_chunk)};
        let Some(chunk)=selected_chunk else{
            if p.chunk.is_some(){heat_finish(world,&mut p,false,"actual body left pinned local heat chunk");}return;
        };
        if p.burst.is_some()&&p.phase==HeatPhase::Seek{p.chunk=Some(chunk);}
        let Some(actual)=heat_baseline(play,chunk)else{return;};
        if matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain){
            if let Some(live)=p.live_heightfield.as_mut(){
                if let Some(cap)=live.capacity.as_mut(){
                    if let Some((pre,cpu))=live.cpu_before.zip(live_cpu_snapshot(snow)).filter(|(pre,now)|live_same_cpu_row(*pre,*now)&&!now.active&&now.source>pre.source&&now.suppressed>pre.suppressed){
                        if cap.revoked.is_none()&&(cpu.owed||cpu.recovered>pre.recovered){cap.revoked=Some(cpu);println!("HEIGHTFIELD_CAPACITY_RECOVERY actual_lease_revoked={cpu:?} reason_not_available_in_snapshot=true");}
                        if cap.revoked.is_some()&&cpu.recovered>pre.recovered&&!cpu.owed&&cap.first_cpu_recovery.is_none(){cap.first_cpu_recovery=Some(cpu);println!("HEIGHTFIELD_CAPACITY_RECOVERY actual_cpu_recovered={cpu:?}");}
                    }
                    if let Some(pre)=live.cpu_before.filter(|_|cap.first_cpu_recovery.is_some()){
                        // Always current real bounded row and visible layer,
                        // not the old retained exact row or a staged mesh.
                        let current=capacity_visible_fallback(world,pre,actual.source,actual.frontier);
                        if current.is_some()&&current!=cap.latest{println!("HEIGHTFIELD_CAPACITY_RECOVERY actual_visible_fallback={current:?}");}
                        cap.latest=current;
                    }
                }
            }
        }
        // A genuine later active publication with replaced immutable top
        // identity is an immediate failed pilot proof, not another candidate
        // allowed to wait out the Drain deadline. Temporary absent snapshots
        // while actual canonical work is pending are not failures by themselves.
        if matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain){
            if let Some(((pre,digest),now))=p.live_heightfield.as_ref().and_then(|l|l.before.zip(live_top_snapshot(world,l.lease))){
                if now.chunk==pre.chunk&&now.source>pre.source&&(!live_same_top(pre,now)||live_mesh_digest(world,now)!=Some(digest))&&!p.live_heightfield.as_ref().and_then(|l|l.capacity.as_ref()).is_some_and(|r|r.revoked.is_some()){
                    println!("HEIGHTFIELD_LIVE_PROOF replaced_identity before={pre:?} actual_later={now:?}");
                    heat_finish(world,&mut p,false,"live pilot replaced exact immutable top mesh/mask/material identity or attributes");return;
                }
                if now.chunk==pre.chunk&&now.source>pre.source&&now.gpu_ack==now.token&&now.token!=0&&now.fallback_suppressed&&live_same_top(pre,now){
                    p.live_heightfield.as_mut().unwrap().lease_ack_slots|=1u8<<now.active_slot;
                }
            }
        }
        let selected=play.bridge.economy().map(|e|(e.selected_index(),e.selected().id.clone(),e.is_owned(e.selected_index()),e.selected().supported,e.selected().reach_m,e.selected().price));
        let owned_at=play.bridge.economy().and_then(|e|e.tools().iter().enumerate().find(|(_,t)|t.id==p.tool).map(|(i,_)|e.is_owned(i))).unwrap_or(false);
        let pending=play.pending.contains(&chunk);let dirty=play.pending.len();let road_pair_dirty=ROAD_REGRESSION_PAIR.map(|id|play.pending.contains(&id));let source_ready=play.snow_ready;
        let road_pair_geometry=if p.road_regression.is_some(){ROAD_REGRESSION_PAIR.map(|id|snow.resident.get(&id).and_then(|r|{
            if let Some((_,handle))=&r.part{let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle)?;Some((mesh.count_vertices(),mesh.indices().map_or(0,|i|i.len())))}else{Some((0,0))}
        }))}else{[None;2]};
        let road_gpu_ack=if p.road_regression.is_some(){forest_snow_heightfield_pilot::qa_lease_snapshot(world).filter(|q|ROAD_REGRESSION_PAIR.contains(&q.chunk)&&q.road_tint.is_some()&&q.gpu_ack==q.token&&q.token!=0&&q.fallback_suppressed).map(|q|(q.chunk,q.source,q.token))}else{None};let scene_usable=play.scene_snow_usable();
        let ground=native_split::primary_scene_ready(&play.bridge,stream);let center=view.center.is_some();
        // The prototype deliberately retains an owed CPU fallback row. It
        // must never claim CPU snow readiness. In the isolated *lease proof*
        // observe the production's actual pending physical witness instead,
        // and require exact acknowledged GPU presentation separately in Drain.
        let lease_pending_physical=p.live_heightfield.as_ref().is_some_and(|l|l.lease)&&pending&&!source_ready&&dirty==1
            &&native_loading::pending_snow_motion_pair(world,play,pilot,stream)
            &&pending_snow_motion_stamp_current(play,pilot,stream,Some(decor),world.get_resource(),world.get_resource(),world.get_resource());
        let foot=normal_foot_is_current(play,pilot,stream,Some(decor),world.get_resource(),world.get_resource());
        let objects=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp()).is_some_and(|stamp|Some(stamp)==play.object_stamp)&&play.object_scene_frame==Some(pilot.frame)&&play.object_guest_session==play.bridge.guest_session();
        let key=decor.decor().presentation_key();let road_ack=key.is_some()&&key==decor.applied_presentation()&&key==road.applied;
        let pair=snow.resident.get(&chunk).is_some_and(|r|stream.active_request(chunk)==Some(r.request)&&stream.active_entities(chunk).is_some_and(|(e,_)|e==r.parent)&&r.part.as_ref().is_none_or(|(e,m)|world.get::<ChildOf>(*e).is_some_and(|v|v.parent()==r.parent)&&world.get::<Mesh3d>(*e).is_some_and(|v|v.0==*m)&&world.get::<Visibility>(*e)==Some(&Visibility::Inherited)&&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(m).is_some())));
        let geometry=snow.resident.get(&chunk).and_then(|r|{
            let (vertices,indices)=if let Some((_,handle))=&r.part{let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle)?;(mesh.count_vertices(),mesh.indices().map_or(0,|i|i.len()))}else{(0,0)};
            Some((r.built_tick,r.refined,vertices,indices))
        });
        let replacements=p.burst.as_ref().is_some_and(|b|!b.hits.is_empty()&&b.hits.iter().all(|id|{
                    let Some(&(built,frontier))=b.rows.get(id)else{return false;};
                    let Some(row)=snow.resident.get(id)else{return false;};
                    row.built_tick>built&&play.pending.frontier(*id)>frontier&&!play.pending.contains(id)
                        &&stream.active_request(*id)==Some(row.request)
                        &&stream.active_entities(*id).is_some_and(|(e,_)|e==row.parent)
                        &&row.part.as_ref().is_none_or(|(e,m)|world.get::<ChildOf>(*e).is_some_and(|v|v.parent()==row.parent)
                            &&world.get::<Mesh3d>(*e).is_some_and(|v|v.0==*m)&&world.get::<Visibility>(*e)==Some(&Visibility::Inherited)
                            &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(m).is_some()))
        }));

        let staged=snow.staged.len();
        let receipt_dirty=p.burst.as_ref().is_some_and(|b|b.hits.iter().any(|id|play.pending.contains(id)));
        let hud_scene_expected=p.hud.enabled&&p.equipped.is_some()&&active_slot&&!loading_epoch&&hidden&&!cover&&pilot.captured&&play.history_ready&&!play.fatal_visual&&play.bridge.fault().is_none()
            &&matches!(p.phase,HeatPhase::EquipOnly|HeatPhase::Aim|HeatPhase::Impact|HeatPhase::Recover|HeatPhase::Seek|HeatPhase::Burst|HeatPhase::Drain)
            &&world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|!m.blocks_input()&&!m.guest_story_demand())
            &&world.get_resource::<fleet::Fleet>().is_none_or(|f|!f.seated()&&!f.garage_open());
        let motion_clock=play.bridge.confirmed_world_time();
        let motion_body=play.bridge.runtime().movement().foot_body();
        let motion_look=play.bridge.runtime().camera().forward;
        let body=confirmed_body(world);
        let mut cams=world.try_query_filtered::<(&Camera,Option<&RenderLayers>,Option<&VisibleEntities>),With<GlobalCamera>>().expect("actual camera query");
        let camera=cams.iter(world).any(|(c,_,_)|c.is_active);let layer=cams.iter(world).any(|(c,l,_)|c.is_active&&l.is_none_or(|v|v.intersects(&RenderLayers::layer(0))));
        let visible=cams.iter(world).any(|(c,l,v)|c.is_active&&l.is_none_or(|v|v.intersects(&RenderLayers::layer(0)))&&v.is_some_and(|x|x.entities.values().any(|rows|!rows.is_empty())));
        let healthy=hidden&&!cover&&camera&&layer&&center&&ground&&scene_usable&&source_ready&&objects&&foot&&road_ack&&pair&&geometry.is_some()&&!pending&&body.is_some();
        let lease_optical_physical=hidden&&!cover&&camera&&layer&&visible&&center&&ground&&objects&&road_ack&&pair&&geometry.is_some()&&body.is_some()&&lease_pending_physical;
        if p.phase==HeatPhase::Recover&&p.impacts.len()==1&&pending{p.motion.pending_frames+=1;}
        if let Some(witness)=p.motion.before.take(){
            let unchanged=actual.area.to_bits()==witness.before.area.to_bits()&&actual.source==witness.before.source
                &&actual.balance.to_bits()==witness.before.balance.to_bits()
                &&motion_clock==Some(witness.clock);
            let current=motion_body;
            let step=current.distance(witness.body);let look_delta=motion_look.angle_between(witness.look);
            let distance=p.motion.moved_m+step;
            if !unchanged||!camera||!layer||!step.is_finite()||!look_delta.is_finite()||distance>0.3
                ||p.motion.origin.is_none_or(|o|current.distance(o)>0.3){
                heat_finish(world,&mut p,false,"pending motion lost actual optical/authority witness or exceeded small bound");return;
            }
            p.motion.moved_m=distance;p.motion.look_rad+=look_delta;p.motion.checked+=1;
            println!("HEAT_PROOF pending_motion_sample checked={} actual_step_m={step} cumulative_m={distance} look_rad={look_delta} camera={camera} layer={layer} pending={pending} source={} area={} unchanged_world_clock=true",p.motion.checked,actual.source,actual.area);
        }
        p.frames+=1;
        if p.burst.as_ref().is_some_and(|b|b.visual.target.is_some()){
            let native=world.resource::<FrameCount>().0;
            let focused=world.try_query_filtered::<&Window,With<PrimaryWindow>>().is_some_and(|mut q|q.single(world).is_ok_and(|w|w.focused));
            let ordinary=hidden&&!cover&&active_slot&&!loading_epoch&&focused
                &&world.get_resource::<Pilot>().is_some_and(|p|p.captured)
                &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.shop&&!p.fatal_visual&&p.bridge.fault().is_none())
                &&world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|!m.blocks_input()&&!m.guest_story_demand())
                &&world.get_resource::<fleet::Fleet>().is_none_or(|f|!f.seated()&&!f.garage_open());
            visual_continuity(world,&mut p,ordinary,native,actual);
        }
        if p.hud.enabled{
            let window=world.try_query_filtered::<(Entity,&Window),With<PrimaryWindow>>().and_then(|mut q|q.single(world).ok().filter(|(_,w)|w.focused).map(|(e,_)|e));
            if let Some(window)=window.filter(|_|hud_scene_expected){
                let (active,snapshot)=hud_snapshot_mask(world);let drawable=hud_actual_mask(world,&mut p.hud,window);
                const COMPLETE:u8=(1<<6)-1;
                let clean=active&&snapshot==COMPLETE&&drawable==COMPLETE;let wait=!source_ready;
                let mut first=false;let mut transition=false;
                {let h=&mut p.hud;h.expected+=1;if wait{h.pending+=1;}
                    if clean{h.clean+=1;if wait{h.pending_clean+=1;}h.consecutive_blank=0;}
                    else{h.blank+=1;h.all_missing+=u64::from(drawable==0);h.snapshot_missing+=u64::from(!active||snapshot!=COMPLETE);h.layout_missing+=u64::from(drawable!=COMPLETE);
                        h.pending_blank+=u64::from(wait);h.world_visible_blank+=u64::from(camera&&layer&&visible);
                        h.physical_wait_blank+=u64::from(!foot||!scene_usable);h.consecutive_blank+=1;h.longest_blank=h.longest_blank.max(h.consecutive_blank);
                        if !h.first_blank{h.first_blank=true;first=true;}
                    }
                    let state=(active,snapshot,drawable);if h.last!=Some(state){h.last=Some(state);transition=true;}
                }
                if transition{println!("HEAT_HUD_PROOF transition frame={} native_frame={:?} phase={:?} active={active} snapshot_mask={snapshot:#08b} drawable_mask={drawable:#08b} snow_ready={source_ready} foot_dirty={pending} foot_current={foot} scene_usable={scene_usable} world_visible={} actual_source={} area={}",p.frames,world.get_resource::<FrameCount>().map(|v|v.0),p.phase,camera&&layer&&visible,actual.source,actual.area);}
                if first&&p.captures.requested<HEAT_MAX_SHOTS-1{p.hud.first_screenshot=heat_shot(world,&mut p,"hud-blank").is_some();}
            }else{p.hud.last=None;p.hud.consecutive_blank=0;}
        }
        if matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain)&&let Some(road)=p.road_regression.as_mut(){
            let now=Instant::now();let pair_dirty=road_pair_dirty;
            if let Some(q)=road_gpu_ack{road.gpu_road_ack=Some(q);}
            for (verts,indices) in road_pair_geometry.into_iter().flatten(){road.peak_vertices=road.peak_vertices.max(verts);road.peak_indices=road.peak_indices.max(indices);}
            let dirty_now=pair_dirty.into_iter().any(|v|v);
            if let Some((at,old,look,was_dirty))=road.last_sample.replace((now,motion_body,motion_look,dirty_now)){
                let gap=now.duration_since(at).as_secs_f64()*1000.;road.max_gap_ms=road.max_gap_ms.max(gap);if gap>100.{road.gaps_over100+=1;}
                if was_dirty&&dirty_now{road.dirty_walk_m+=motion_body.distance(old);road.dirty_look_rad+=motion_look.angle_between(look);}
            }
            if pair_dirty.into_iter().any(|v|v){road.pending_frames+=1;}if pair_dirty.into_iter().all(|v|v){road.both_pending_frames+=1;}
        }
        if matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain){
            let released=p.phase==HeatPhase::Drain&&p.burst.as_ref().is_some_and(|b|!b.held_button&&b.inflight.is_empty());
            if let Some(cap)=p.live_heightfield.as_mut().and_then(|l|l.capacity.as_mut()){
                let now=Instant::now();if let Some(last)=cap.previous_frame.replace(now){let gap=now.duration_since(last).as_secs_f64()*1000.;cap.max_gap_ms=cap.max_gap_ms.max(gap);if gap>100.{cap.gaps_over100+=1;}}
                if released&&cap.latest.is_some(){
                    if let Some((body,look,source,area))=cap.released_motion.replace((motion_body,motion_look,actual.source,actual.area.to_bits())){
                        if source==actual.source&&area==actual.area.to_bits(){cap.release_walk+=motion_body.distance(body);cap.release_look+=motion_look.angle_between(look);}
                    }
                }else{cap.released_motion=None;}
            }
        }
        let observe_burst=matches!(p.phase,HeatPhase::Seek|HeatPhase::Burst|HeatPhase::Drain);

        let mut burst_blank=false;
        if observe_burst{
            let optical=hidden&&!cover&&camera&&layer&&visible;
            if let Some(b)=p.burst.as_mut(){
                if receipt_dirty{if pending{b.foot_dirty+=1;}else{b.remote_dirty+=1;}}
                if let Some(w)=b.pending_before.take(){
                    let unchanged=actual.source==w.before.source&&actual.area.to_bits()==w.before.area.to_bits()
                        &&actual.balance.to_bits()==w.before.balance.to_bits()&&motion_clock==Some(w.clock);
                    let step=motion_body.distance(w.body);let turn=motion_look.angle_between(w.look);
                    if !unchanged||!step.is_finite()||!turn.is_finite()||step>2.{
                        heat_finish(world,&mut p,false,"pending all-tool motion advanced canonical state/clock or invalid pose");return;
                    }
                    b.pending_moved_m+=step;b.pending_look_rad+=turn;
                }
                if let Some((old_body,old_look,held))=b.motion_before.take(){
                    let step=motion_body.distance(old_body);let turn=motion_look.angle_between(old_look);
                    if !step.is_finite()||!turn.is_finite()||step>2.{heat_finish(world,&mut p,false,"nonordinary actual burst body or look change");return;}
                    if held{b.moved_m+=step;b.look_rad+=turn;}
                }
                if !optical&&!b.first_blank{b.first_blank=true;burst_blank=true;}
            }
            if !optical&&(!hidden||camera&&layer){p.blank+=1;}
            if burst_blank{
                println!("ALL_TOOL_PROOF first_blank tool={} frame={} hidden={hidden} cover={cover} camera={camera} layer={layer} visible={visible} pending={pending} dirty={dirty}",p.tool,p.frames);
                if p.captures.requested<HEAT_MAX_SHOTS-2{heat_shot(world,&mut p,"burst-blank");}
            }
        }
        if matches!(p.phase,HeatPhase::Burst|HeatPhase::Drain){
            let native=world.resource::<FrameCount>().0;
            let window=world.try_query_filtered::<&Window,With<PrimaryWindow>>().and_then(|mut q|q.single(world).ok().map(|w|(w.focused,w.physical_width(),w.physical_height(),w.present_mode)));
            let focused=window.is_some_and(|v|v.0);
            let count=p.impacts.len();let tool=p.tool.clone();let phase=p.phase;
            let measured_burst=p.burst.as_ref().is_some_and(|b|b.timing.start.is_some()&&(phase==HeatPhase::Drain||phase==HeatPhase::Burst&&b.held_button));
            if measured_burst&&let Some(bench)=p.live_heightfield.as_mut().and_then(|l|l.bench.as_mut()).filter(|b|!b.window_complete){
                let Some(qpc)=bench_qpc_ms()else{heat_finish(world,&mut p,false,"actual native QPC unavailable in benchmark sample");return;};
                bench.first.get_or_insert((native,qpc));bench.last=Some((native,qpc));
            }
            if let Some(b)=p.burst.as_mut().filter(|b|matches!(b.mode,BurstMode::Stress|BurstMode::Control)&&b.timing.start.is_some()){
                let timing=&mut b.timing;let now=Instant::now();let elapsed=timing.start.unwrap();
                // The first sample is the zero origin of the observed native
                // stream; the separate raw-press timer governs wall hold.
                let start=timing.previous.map_or(now,|_|elapsed);
                if timing.previous.is_none(){
                    timing.start=Some(start);
                    println!("ALL_TOOL_TIMING start mode={:?} native_frame={native} window={window:?} actual_foot={chunk:?} source={} area={} body={motion_body:?} look={motion_look:?}",b.mode,actual.source,actual.area);
                }
                let (gap,step,turn)=timing.previous.map_or((0,0.,0.),|(prev,_,pos,look)|(now.duration_since(prev).as_nanos(),motion_body.distance(pos),motion_look.angle_between(look)));
                if timing.samples.len()>=TIMING_ROW_LIMIT||timing.previous.is_some_and(|(_,last,..)|native!=last.wrapping_add(1)){
                    heat_finish(world,&mut p,false,"bounded timing stream incomplete/noncontiguous");return;
                }
                let consumed=count.saturating_sub(timing.consumed_count);
                timing.samples.push(format!("{native}\t{}\t{gap}\t{phase:?}\t{tool}\t{}\t{}\t{consumed}\t{}\t{}\t{}\t{step}\t{turn}\t{}\t{focused}\t{camera}\t{layer}\t{visible}\t{}\t{}\t{pending}\t{}\n",
                    now.duration_since(start).as_nanos(),b.held_button,timing.offered,!source_ready,actual.source,actual.area,timing.screenshot,timing.queue_dt,staged,b.mode==BurstMode::Control));
                timing.previous=Some((now,native,motion_body,motion_look));timing.consumed_count=count;
                timing.offered=false;timing.queue_dt=0.;timing.screenshot=false;
            }
        }
        if hidden&&!matches!(p.phase,HeatPhase::Release|HeatPhase::Shop|HeatPhase::Purchase){
            p.gameplay_frames+=1;if !camera||!layer{p.blank+=1;}if !foot||!scene_usable{p.physical_wait+=1;}
            let gate=(camera,layer,center,ground,scene_usable,source_ready,objects,foot,pair);
            if p.last_gate!=Some(gate){
                let first=p.last_gate.is_none();p.last_gate=Some(gate);
                println!("HEAT_PROOF gate frame={} phase={:?} camera={camera} layer={layer} center={center} ground={ground} snow_usable={scene_usable} snow_exact={source_ready} object={objects} foot={foot} pair={pair} road_ack={road_ack} pending={pending} dirty={dirty} local_frontier={} area={} source={} actual_geometry={geometry:?}",p.frames,p.phase,actual.frontier,actual.area,actual.source);
                if !first&&p.captures.requested<HEAT_MAX_SHOTS-3{heat_shot(world,&mut p,"gate");}
            }
        }
        match p.phase{
            HeatPhase::Release=>{
                if phase!="released_slot"||!active_slot||loading_epoch||!healthy{return;}
                if owned_at!=(p.burst.is_some()&&p.tool=="atem"){heat_finish(world,&mut p,false,"fresh actual ownership differs from catalog starter");return;}
                p.chunk=Some(chunk);
                println!("HEAT_PROOF pinned actual_local_chunk={chunk:?} original_user_chunk={REPORTED_USER_HEAT_CHUNK:?} exact_original_chunk={} survey=actual_same_local_chunk_no_teleport",chunk==REPORTED_USER_HEAT_CHUNK);
                p.baseline=Some(actual);heat_shot(world,&mut p,"before");
                if owned_at{
                    if let Some((idx,id,true,true,reach,_))=selected.filter(|(_,id,..)|id==&p.tool)&&reach.is_finite(){
                        p.selected=Some(idx);p.equipped=Some(actual);println!("HEAT_PROOF selected actual_starter id={id} index={idx} owned=true no_second_debit");
                        p.set(HeatPhase::EquipOnly);return;
                    }
                    heat_finish(world,&mut p,false,"actual starter not selected/owned/supported");return;
                }
                if !native_book::pad_modal(world,false,true){heat_finish(world,&mut p,false,"actual workbench action rejected");return;}
                p.set(HeatPhase::Shop);
            },
            HeatPhase::Shop=>{
                if world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==cozy_menu::Page::Shop){
                    println!("HEAT_PROOF purchase_intent id={}",p.tool);world.write_message(FieldIntent::Purchase{id:p.tool.clone()});p.set(HeatPhase::Purchase);
                }
            },
            HeatPhase::Purchase=>{
                let Some((idx,id,owned,supported,reach,price))=selected else{return;};
                if id!=p.tool||!owned{return;}
                let before=p.baseline.unwrap();if !supported||!reach.is_finite()||(before.balance-actual.balance-price).abs()>1e-4||actual.area.to_bits()!=before.area.to_bits()||actual.frontier!=before.frontier{
                    heat_finish(world,&mut p,false,"actual purchase/selection changed unexpected wallet or frost");return;}
                if world.get_resource::<native_book::NativeBookController>().is_none_or(|b|b.any_local_purchase_pending()){return;}
                p.selected=Some(idx);p.equipped=Some(actual);
                println!("HEAT_PROOF selected id={id} index={idx} owned={owned} supported={supported} reach_m={reach} price={price} debited={} area={} source={} frontier={}",before.balance-actual.balance,actual.area,actual.source,actual.frontier);
                // Only return the presentation page to its real Pause menu;
                // Resume is still consumed/validated by the actual book owner.
                world.resource_mut::<FieldState>().present(cozy_menu::Page::Pause,"Heat-Proof: Ausrüstung bestätigt.");
                world.write_message(FieldIntent::Resume);p.set(HeatPhase::Resume);
            },
            HeatPhase::Resume=>{if hidden&&!cover{p.set(HeatPhase::EquipOnly);}},
            HeatPhase::EquipOnly=>{
                let before=p.equipped.unwrap();if actual.area.to_bits()!=before.area.to_bits()||actual.source!=before.source||actual.frontier!=before.frontier{heat_finish(world,&mut p,false,"equip-only interval changed canonical frost/source");return;}
                p.healthy=if healthy{p.healthy+1}else{0};if p.healthy>=60{
                    println!("HEAT_PROOF equip_only_complete stable_frames={} source={} area={} frontier={}",p.healthy,actual.source,actual.area,actual.frontier);
                    heat_shot(world,&mut p,"equipped");p.shot_base=Some(actual);p.row_before=geometry.map(|g|g.0);
                    if p.burst.is_some(){
                        let actual_route=body.and_then(|body|route(world,body).ok()).unwrap_or_default();
                        let b=p.burst.as_mut().unwrap();b.route=actual_route;
                        p.set(HeatPhase::Seek);
                    }else{
                        println!("HEAT_PROOF pre_shot shot=1 actual_geometry={geometry:?} frontier={}",actual.frontier);p.set(HeatPhase::Aim);
                    }
                }
            },
            HeatPhase::Aim|HeatPhase::Impact|HeatPhase::Seek=>{},
            HeatPhase::Burst=>{
                if p.road_regression.as_ref().is_some_and(|r|r.pre_capture.is_none()){
                    if healthy&&p.impacts.is_empty(){if let Some(r)=heat_shot(world,&mut p,"road-pair-before").filter(|r|r.path.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.ends_with("-road-pair-before.png"))){p.road_regression.as_mut().unwrap().pre_capture=Some(r);}}
                    return;
                }
                if p.live_heightfield.as_ref().is_some_and(|live|live.pre_capture.is_none()){
                    // A real native screenshot request on the exact active
                    // pre-heat snapshot in PostUpdate. Raw trigger remains
                    // released until the screenshot has actually been saved.
                    let active=p.live_heightfield.as_ref().and_then(|l|live_top_snapshot(world,l.lease));
                    if healthy&&p.impacts.is_empty()&&p.live_heightfield.as_ref().is_some_and(|l|l.old_bench()||l.before.is_some_and(|(pre,_)|active==Some(pre))){
                        if let Some(r)=heat_shot(world,&mut p,"heightfield-active-before").filter(|r|r.path.file_name().and_then(|x|x.to_str()).is_some_and(|s|s.ends_with("-heightfield-active-before.png"))){p.live_heightfield.as_mut().unwrap().pre_capture=Some(r);}
                    }
                    return;
                }
                if p.impact_captured==0&&!p.impacts.is_empty()&&p.captures.requested<HEAT_MAX_SHOTS-2{
                    if heat_shot(world,&mut p,"burst-first-receipt").is_some(){p.impact_captured=1;}
                }
                if p.burst.as_ref().is_some_and(|b|if b.mode==BurstMode::Trace{false}else if b.mode!=BurstMode::Quick{b.timing.complete_wall()}else{b.enough(p.impacts.len())&&(!b.remote||b.hits.iter().any(|id|*id!=chunk))}){
                    println!("ALL_TOOL_PROOF trigger_release tool={} frame={} receipts={} source={} area={}",p.tool,p.frames,p.impacts.len(),actual.source,actual.area);
                    p.set(HeatPhase::Drain);
                }
            },
            HeatPhase::Drain=>{
                let receipt_count=p.impacts.len();
                // Each witnessed center row must actually publish a newer
                // drawable mesh (or exact all-clear resident without mesh).
                let current_cpu=world.get_resource::<GlobeSnow>().and_then(live_cpu_snapshot);
                let live_ack=if let Some(live)=p.live_heightfield.as_mut(){
                    if let Some(cap)=live.capacity.as_ref(){healthy&&replacements&&cap.latest.is_some_and(|r|r.source==actual.source&&r.frontier==actual.frontier)&&cap.first_cpu_recovery.is_some()&&cap.release_walk>=0.10&&cap.release_look>=0.01}
                    else if live.old_bench(){let recovered=healthy&&replacements;live.bench.as_mut().unwrap().old_recovered=recovered;recovered}else{
                    let current=live_top_snapshot(world,live.lease);
                    let matched=live.before.zip(current).filter(|((pre,digest),now)|now.chunk==pre.chunk&&now.chunk==chunk&&now.source==actual.source&&now.source>pre.source&&now.frontier==actual.frontier&&now.frontier>pre.frontier&&live_same_top(*pre,*now)&&now.gpu_ack==now.token&&now.token!=0&&now.fallback_suppressed&&now.wall_records>0&&now.wall_revision>pre.wall_revision&&live_mesh_digest(world,*now)==Some(*digest));
                    if let Some(((pre,digest),now))=matched{
                        if live.after!=Some(now){println!("HEIGHTFIELD_LIVE_PROOF patch_ack before={pre:?} after={now:?} unchanged_mesh_digest={digest:016x} actual_receipts={} actual_area={}",receipt_count,actual.area);live.after=Some(now);live.post_capture=None;}
                        if live.lease{
                            let suppressed=live.cpu_before.zip(current_cpu).is_some_and(|(pre,cpu)|world.get_resource::<GlobeSnow>().is_some_and(|snow|live_cpu_suppressed(pre,cpu,now,snow)));
                            live.cpu_after=if suppressed{current_cpu}else{None};
                            let wall_ok=if live.simple_bench(){
                                if live.wall_digest_after.is_none_or(|(token,_)|token!=now.token){
                                    live.wall_digest_after=now.wall_slots[0].and_then(|w|live_asset_mesh_digest(world,w.0)).map(|d|(now.token,d));
                                }
                                now.simple_edge&&live.wall_digest_before.zip(live.wall_digest_after).is_some_and(|(pre,(token,d))|token==now.token&&pre==d)
                            }else{true};
                            suppressed&&wall_ok&&live.lease_ack_slots==3
                        }else{true}
                    }else{live.after=None;live.post_capture=None;live.cpu_after=None;false}
                    }
                }else{true};
                let lease_mode=p.live_heightfield.as_ref().is_some_and(|l|l.lease&&l.capacity.is_none());
                let final_scene=if lease_mode{lease_optical_physical}else{healthy};
                let settled=p.burst.as_ref().is_some_and(|b|!b.held_button&&b.inflight.is_empty()&&b.last_source==Some(actual.source)&&b.last_area==Some(actual.area));
                if live_ack&&final_scene&&settled&&let Some(bench)=p.live_heightfield.as_mut().and_then(|l|l.bench.as_mut()).filter(|b|!b.window_complete){
                    // End the measured window at actual fully recovered draw,
                    // before the post-ack screenshot/readback and stability
                    // observation; the timing TSV retains later diagnostic rows.
                    bench.window_complete=true;
                    println!("HEIGHTFIELD_ROUTE_BENCH visible_completion mode={} native_qpc={:?} source={} area={}",bench.mode.key(),bench.last,actual.source,actual.area);
                }
                if live_ack&&final_scene&&settled&&p.live_heightfield.as_ref().is_some_and(|l|l.post_capture.is_none()){
                    if let Some(r)=heat_shot(world,&mut p,"heightfield-active-after").filter(|r|r.path.file_name().and_then(|x|x.to_str()).is_some_and(|s|s.ends_with("-heightfield-active-after.png"))){p.live_heightfield.as_mut().unwrap().post_capture=Some(r);}
                }
                let live_capture_ready=p.live_heightfield.as_ref().is_none_or(|l|live_capture_saved(&l.post_capture));
                let road_ready=if p.road_regression.is_some(){
                    let candidate_rows=ROAD_REGRESSION_PAIR.map(|id|world.get_resource::<GlobeSnow>().and_then(|s|s.resident.get(&id)).and_then(|r|{
                        let (vertices,indices)=if let Some((_,handle))=&r.part{let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle)?;(mesh.count_vertices(),mesh.indices().map_or(0,|i|i.len()))}else{(0,0)};
                        Some((r.built_tick,world.get_resource::<NativeSessionPlay>()?.pending.frontier(id),vertices,indices,r.simple_visual))
                    }));
                    let actual_rows=candidate_rows[0].zip(candidate_rows[1]).map(|(a,b)|[a,b]);
                    let recovered=healthy&&replacements&&settled&&world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.snow_exact_ready)&&actual_rows.is_some_and(|rows|rows.into_iter().all(|(_,_,verts,indices,simple)|simple&&verts<=98_304&&indices<=98_304));
                    if recovered{let road=p.road_regression.as_mut().unwrap();road.recovered=true;road.final_rows=actual_rows;
                        if road.post_capture.is_none(){if let Some(r)=heat_shot(world,&mut p,"road-pair-after").filter(|r|r.path.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.ends_with("-road-pair-after.png"))){p.road_regression.as_mut().unwrap().post_capture=Some(r);}}
                    }
                    recovered&&p.road_regression.as_ref().is_some_and(|r|live_capture_saved(&r.post_capture))
                }else{true};
                let b=p.burst.as_ref().unwrap();
                let quiet=road_ready&&live_ack&&live_capture_ready&&final_scene&&(lease_mode||replacements||b.mode==BurstMode::Control||b.visual.object_mode()&&b.hits.is_empty())&&!b.held_button&&b.inflight.is_empty()&&b.last_source==Some(actual.source)&&b.last_area==Some(actual.area);
                let current=(actual.source,actual.area.to_bits());
                let same=p.burst.as_ref().is_some_and(|b|b.last_release==Some(current));
                p.healthy=if quiet&&same{p.healthy+1}else{0};
                p.burst.as_mut().unwrap().last_release=Some(current);
                if p.healthy>=30{
                    let route_bench=p.live_heightfield.as_ref().is_some_and(|l|l.bench.is_some());
                    let ok=p.blank==0&&p.burst.as_ref().is_some_and(|b|if route_bench{b.timing.complete_wall()&&if b.configured{p.impacts.len()>=1&&b.completed>=1}else{p.impacts.len()>=2&&b.receipt_ticks>=2}}else{b.enough(p.impacts.len())&&(!b.remote||b.remote_dirty>0)});
                    heat_finish(world,&mut p,ok,if ok{"actual sustained tool receipts/motion or no-heat comparator; drawable scene recovered; released trigger stable"}else{"all-tool burst failed optical continuity or required remote-only dirty witness"});
                }
            },
            HeatPhase::Recover=>{
                if let Some(last)=p.impacts.last(){if actual.source<last.source||actual.area+1e-8<last.area{heat_finish(world,&mut p,false,"confirmed receipt disappeared");return;}}
                if p.impact_captured<p.impacts.len()&&p.captures.requested<HEAT_MAX_SHOTS-1{
                    if heat_shot(world,&mut p,"impact").is_some(){p.impact_captured=p.impacts.len();}
                }
                let exact_replaced=geometry.zip(p.row_before).is_some_and(|(g,b)|g.0>b)&&p.shot_base.is_some_and(|b|actual.frontier>b.frontier);
                p.healthy=if healthy&&exact_replaced{p.healthy+1}else{0};
                if p.healthy>=30 {
                    println!("HEAT_PROOF recovered shot={} stable_frames={} pending={pending} actual_pair={pair} source={} area={} frontier={} actual_geometry={geometry:?}",p.impacts.len(),p.healthy,actual.source,actual.area,actual.frontier);
                    if p.impacts.len()==2{let ok=p.blank==0;heat_finish(world,&mut p,ok,if ok{"two confirmed configured receipts and exact recovered resident; no white frame observed"}else{"two receipts but actual world layer lost"});}
                    else{p.target=None;p.launched=None;p.offers=0;p.shot_base=Some(actual);p.row_before=geometry.map(|g|g.0);println!("HEAT_PROOF pre_shot shot=2 actual_geometry={geometry:?} frontier={}",actual.frontier);p.set(HeatPhase::Aim);}
                }
            },
        }
    });
}

fn confirmed_pose(world: &World) -> Option<transport::BodyPose> {
    let play = world.get_resource::<NativeSessionPlay>()?;
    play.controls.hud(&play.bridge).ok()?.confirmed_local_pose
}
fn confirmed_body(world: &World) -> Option<DVec3> {
    confirmed_pose(world).map(|p| DVec3::from_array(p.foot_body))
}
fn route(world: &World, body: DVec3) -> Result<Vec<DVec3>, String> {
    let p = world.resource::<NativeSessionPlay>();
    let plan =
        native_homebase::ready_plan(world, &p.bridge).ok_or("actual Homebase plan missing")?;
    let view = world.resource::<WorldView>();
    let points = plan.access_ground();
    let nearest = points
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(body)
                .total_cmp(&b.distance_squared(body))
        })
        .map(|(i, _)| i)
        .ok_or("actual Homebase access missing")?;
    if points[nearest].distance(body) > 6. {
        return Err("actual body too far from verified access route".into());
    }
    let mut route = points[nearest..].to_vec();
    let entry = route.last().ok_or("actual access empty")?.normalize();
    let road = view
        .layout
        .roads()
        .iter()
        .find(|r| r.id == plan.access_road())
        .ok_or("actual access road missing")?;
    let end = if entry.distance(road.start.normalize()) >= entry.distance(road.end.normalize()) {
        road.start.normalize()
    } else {
        road.end.normalize()
    };
    let angle = entry.dot(end).clamp(-1., 1.).acos();
    let distance = angle * view.terrain.radius_m();
    if !distance.is_finite() || distance < 12. {
        return Err("actual access road too short for proof".into());
    }
    let tangent = (end - entry * entry.dot(end))
        .try_normalize()
        .ok_or("invalid actual road tangent")?;
    let length = distance.min(40.);
    for i in 1..=(length / 2.).floor() as usize {
        let theta = (2. * i as f64) / view.terrain.radius_m();
        let d = entry * theta.cos() + tangent * theta.sin();
        let s = view.terrain.sample(d).ok_or("missing actual road ground")?;
        let proximity = view
            .layout
            .road_proximity(road.id, d)
            .ok_or("missing actual road corridor")?;
        if s.water_surface_radius_m.is_some()
            || s.slope_radians() > 35f64.to_radians()
            || proximity.centerline_distance_m > proximity.half_width_m
        {
            return Err("actual selected road corridor is unsafe".into());
        }
        route.push(s.ground_position());
    }
    println!(
        "ROAD_WALK actual_route road={:?} access_points={} route_points={} road_length_m={length:.2}",
        road.id,
        points.len(),
        route.len()
    );
    Ok(route)
}

// One normal capture click is injected into the existing physical ButtonInput
// path only after the actual ready modal has released. It is not a heat hold,
// never changes Window.focused, Pilot.captured, controls_enabled or authority.
fn capture_input(world: &mut World) {
    let Some(proof) = world.get_resource::<WalkProof>() else {
        return;
    };
    if proof.walk_start.is_none() || proof.finishing.is_some() || proof.manual_interaction {
        return;
    }
    if world.get_resource::<Pilot>().is_none_or(|p| p.captured) {
        return;
    }
    let focused = world
        .try_query_filtered::<&Window, With<PrimaryWindow>>()
        .is_some_and(|mut q| q.single(world).is_ok_and(|w| w.focused));
    if !focused
        || native_loading::input_blocked(world)
        || !world
            .get_resource::<FieldState>()
            .is_some_and(FieldState::is_hidden)
    {
        return;
    }
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    if mouse.pressed(MouseButton::Left) {
        return;
    }
    mouse.press(MouseButton::Left);
    world.resource_mut::<WalkProof>().capture_press = true;
}
fn steer(world: &mut World) {
    let Some(proof) = world.get_resource::<WalkProof>() else {
        return;
    };
    let was_press = proof.capture_press;
    let observed = proof.observed_start.is_some() && proof.finishing.is_none();
    let raw_keys = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| {
            [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]
                .into_iter()
                .any(|key| k.pressed(key))
        });
    let raw_motion = world
        .get_resource::<AccumulatedMouseMotion>()
        .map_or(Vec2::ZERO, |m| m.delta);
    let raw_heat = !was_press
        && world
            .get_resource::<ButtonInput<MouseButton>>()
            .is_some_and(|m| m.pressed(MouseButton::Left));
    if was_press {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
    }
    let body = confirmed_body(world);
    let pilot = world
        .get_resource::<Pilot>()
        .map(|p| (p.dir, p.heading, p.captured));
    world.resource_scope(|world, mut proof: Mut<WalkProof>| {
        proof.capture_press = false;
        proof.offered_this = false;
        proof.enabled_this = false;
        proof.paused_this = true;
        proof.queued_this = false;
        proof.queued_dt_s = None;
        proof.script_this = false;
        proof.physical_this = None;
        proof.raw_this = (raw_keys, raw_motion, raw_heat);
        let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>() else {
            return;
        };
        let Some((frame, dt)) = play.queued.as_mut() else {
            if observed && (raw_keys || raw_heat) {
                proof.manual_interaction = true;
                proof.manual_frames += 1;
            }
            if observed {
                proof.counts.blocked += 1;
            }
            return;
        };
        proof.queued_this = true;
        proof.queued_dt_s = Some(*dt);
        proof.enabled_this = frame.local.controls_enabled;
        proof.paused_this = frame.simulation_paused;
        let physical = PhysicalOffer::from_input(&frame.local);
        proof.physical_this = Some(physical);
        if !observed {
            return;
        }
        // A real queued physical offer or raw held key/heat indicates user
        // interaction. Raw mouse alone may be OS capture-settle motion; keep
        // it in the evidence and never claim that it proves human input.
        if physical.interactive() || raw_keys || raw_heat {
            proof.manual_interaction = true;
            proof.manual_frames += 1;
        }
        let allowed = frame.local.controls_enabled
            && !frame.simulation_paused
            && !frame.local.shop_open
            && frame.local.shop.is_none();
        if !allowed {
            proof.counts.blocked += 1;
            return;
        }
        if proof.manual_interaction {
            proof.offered_this = physical.walk();
            if proof.offered_this {
                proof.counts.offered += 1;
            }
            return;
        }
        if proof.walk_start.is_none()
            || proof.trace_route_complete
            || (!was_press && raw_motion.length_squared() > 0. && pilot.is_some_and(|p| p.2))
        {
            return;
        }
        let (Some(body), Some((dir, ahead, _))) = (body, pilot) else {
            return;
        };
        while proof
            .route
            .get(proof.at)
            .is_some_and(|target| target.normalize().distance(dir) * body.length() < 0.65)
        {
            proof.at += 1;
        }
        let Some(target) = proof.route.get(proof.at).copied() else {
            return;
        };
        let Some(to) = (target - dir * target.dot(dir)).try_normalize() else {
            return;
        };
        let off = ahead.cross(to).dot(-dir).atan2(ahead.dot(to));
        frame.local.movement = MovementInput {
            forward: if off.abs() < 0.22 { 0.65 } else { 0. },
            yaw_rad: off.clamp(-1.5 * *dt, 1.5 * *dt),
            ..default()
        };
        frame.local.heat_held = false;
        proof.script_this = true;
        proof.offered_this = frame.local.movement.forward > 0.;
        if proof.offered_this {
            proof.counts.offered += 1;
            if proof.mode == WalkProofMode::Trace && !proof.trace_armed {
                proof.trace_armed = true;
                println!(
                    "ROAD_WALK_TRACE first_admitted_forward native_frame={:?} elapsed_ms={}",
                    world.get_resource::<FrameCount>().map(|f| f.0),
                    proof.start.elapsed().as_millis()
                );
                // The perf owner records its exact CSV frame index on Last;
                // Bevy FrameCount itself is not that CSV index.
                crate::forest_perf_probe::arm_hd_walk_capture();
            }
        }
    });
}
fn capture(world: &mut World, proof: &mut WalkProof, kind: &str) -> Option<CaptureReceipt> {
    if proof.mode != WalkProofMode::Visual {
        return None;
    }
    let Some(native_frame) = world.get_resource::<FrameCount>().map(|f| f.0) else {
        eprintln!("ROAD_WALK screenshot_unavailable reason=missing_actual_frame_count kind={kind}");
        return None;
    };
    let path = proof
        .out
        .join(format!("walk-{:06}-{kind}.png", proof.counts.frames));
    // Keep one of the bounded in-flight slots for a genuinely distinct final
    // frame. The same-frame case reuses even when all slots are occupied.
    let limit = if kind == "final" { 3 } else { 2 };
    let can_request = proof.pending.load(Ordering::Acquire) < limit && absent(&path);
    let (receipt, new) =
        proof
            .captures
            .admit(native_frame, proof.counts.frames, path, can_request)?;
    if !new {
        println!(
            "ROAD_WALK screenshot_reused native_frame={} frame={} kind={kind} existing_frame={} path={:?}",
            native_frame, proof.counts.frames, receipt.proof_frame, receipt.path
        );
        return Some(receipt);
    }
    let file = receipt.path.clone();
    let pending = proof.pending.clone();
    let complete = proof.complete.clone();
    let frame = receipt.proof_frame;
    pending.fetch_add(1, Ordering::AcqRel);
    println!(
        "ROAD_WALK screenshot_requested frame={frame} kind={kind} native_frame={native_frame}"
    );
    world.spawn(Screenshot::primary_window()).observe(move |event:On<ScreenshotCaptured>|{
        let(w,h)=(event.image.width(),event.image.height());
        let path_was_absent=absent(&file);
        if path_was_absent{save_to_disk(file.clone())(event);}
        if path_was_absent&&std::fs::metadata(&file).is_ok_and(|m|m.is_file()&&m.len()>0){
            complete.fetch_add(1,Ordering::AcqRel);
            println!("ROAD_WALK screenshot_complete frame={frame} width={w} height={h} path={file:?} native_frame={native_frame}");
        }else{eprintln!("ROAD_WALK screenshot_failed frame={frame} native_frame={native_frame} path={file:?}");}
        pending.fetch_sub(1,Ordering::AcqRel);
    });
    Some(receipt)
}
/// Only the real bounded perf owner calls this on its actual Last cutoff.
/// A timing capture is not a complete release/recovery or visual acceptance.
pub(super) fn hd_heat_trace_failed(proof:Option<&HeatProof>)->bool{
    proof.is_some_and(|p|p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Trace)&&(p.finished||p.error.is_some()))
}
pub(super) fn hd_heat_trace_summary(proof:Option<&HeatProof>,reason:&str)->bool{
    let Some(p)=proof.filter(|p|p.burst.as_ref().is_some_and(|b|b.mode==BurstMode::Trace))else{return false;};
    let b=p.burst.as_ref().unwrap();
    let valid=p.phase==HeatPhase::Burst&&b.trace_armed&&b.held_button&&p.error.is_none()&&!p.finished
        &&p.impacts.len()>=2&&b.receipt_ticks>=2&&b.moved_m>0.015&&b.look_rad>0.001&&p.blank==0;
    println!("ALL_TOOL_TRACE RESULT reason={reason:?} valid_burst={valid} tool={} armed={} held={} accepted_receipts={} receipt_ticks={} hold_s={} offered={} pending_offers={} actual_walk_m={} actual_look_rad={} blank_frames={} physical_wait_frames={} error={:?} visual_proof=false",p.tool,b.trace_armed,b.held_button,p.impacts.len(),b.receipt_ticks,b.held_s,b.offered,b.offers_while_pending,b.moved_m,b.look_rad,p.blank,p.physical_wait,p.error);
    valid
}
/// Called only by the actual bounded perf owner at its normal trace cutoff;
/// counters describe the actual scripted movement prefix, not visual PASS.
pub(super) fn hd_walk_trace_summary(proof: Option<&WalkProof>, reason: &str) -> bool {
    let Some(p) = proof.filter(|p| p.mode == WalkProofMode::Trace) else {
        return false;
    };
    let c = &p.counts;
    let valid_route = p.observed_start.is_some()
        && p.trace_armed
        && !p.manual_interaction
        && !p.finished
        && c.offered > 0
        && c.distance > 0.1;
    println!(
        "ROAD_WALK_TRACE RESULT reason={reason:?} observed={} armed={} route_complete={} frames={} distance_m={:.3} net_m={:.3} offers={} blocked={} gate_changes={} inactive_world_frames={} road_key_changes={} manual={} elapsed_ms={} valid_route={valid_route} visual_proof=false",
        p.observed_start.is_some(),
        p.trace_armed,
        p.trace_route_complete,
        c.frames,
        c.distance,
        c.net,
        c.offered,
        c.blocked,
        c.transitions,
        c.inactive,
        c.road_revisions,
        p.manual_interaction,
        p.start.elapsed().as_millis()
    );
    valid_route
}
fn finish(world: &mut World, proof: &mut WalkProof, ok: bool, reason: &str) {
    if proof.mode == WalkProofMode::Trace {
        // Genuine early fault/manual/source change/timeout only. A successful
        // route never exits ahead of the actual bounded trace owner cutoff.
        proof.finished = true;
        let _ = hd_walk_trace_summary(Some(proof), reason);
        world.write_message(AppExit::error());
        return;
    }
    if proof.finishing.is_some() {
        return;
    }
    let c = &proof.counts;
    println!(
        "ROAD_WALK RESULT sufficient={ok} reason={reason:?} frames={} distance_m={:.3} net_m={:.3} input_offered={} blocked={} gate_changes={} inactive_world_frames={} road_key_changes={} screenshot_completed={} manual_frames={} manual_interaction={} (visual inspection pending)",
        c.frames,
        c.distance,
        c.net,
        c.offered,
        c.blocked,
        c.transitions,
        c.inactive,
        c.road_revisions,
        proof.complete.load(Ordering::Acquire),
        proof.manual_frames,
        proof.manual_interaction
    );
    if let Some(log) = proof.log.as_mut() {
        let _ = log.flush();
    }
    proof.finishing = Some((Instant::now(), ok));
    proof.final_capture = capture(world, proof, "final");
}
fn observe(world: &mut World) {
    world.resource_scope(|world,mut proof:Mut<WalkProof>|{
        if proof.finished{return;}
        if let Some((at,ok))=proof.finishing {
            if proof.pending.load(Ordering::Acquire)==0||at.elapsed()>Duration::from_secs(8){
                let captures=proof.complete.load(Ordering::Acquire);let pending=proof.pending.load(Ordering::Acquire);
                let requested=proof.captures.requested;
                let final_saved=proof.final_capture.as_ref().is_some_and(|r|std::fs::metadata(&r.path).is_ok_and(|m|m.is_file()&&m.len()>0));
                println!("ROAD_WALK EXIT complete={captures} missing={pending} requested={requested} final_saved={final_saved}");proof.finished=true;
                world.write_message(if ok&&captures>0&&pending==0&&captures==requested&&final_saved{AppExit::Success}else{AppExit::error()});
            }return;
        }
        if !absent(&proof.slot){finish(world,&mut proof,false,"private save unexpectedly created");return;}
        if proof.start.elapsed()>Duration::from_secs(600){finish(world,&mut proof,false,"total proof deadline");return;}
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.fatal_visual||p.bridge.fault().is_some()){
            finish(world,&mut proof,false,"actual native fault");return;
        }
        if !proof.asked&&world.get_resource::<ForestBookAccess>().is_some_and(|a|!a.busy&&!a.can_continue&&a.fresh_solo.ready())
            &&world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden())&&!native_loading::input_blocked(world){
            proof.asked=true;println!("ROAD_WALK actual_start_solo_intent=true");world.write_message(FieldIntent::StartSolo);return;
        }
        let (phase,loading_epoch,active_slot)=native_book::autoproof_phase(world);
        let play=world.get_resource::<NativeSessionPlay>();
        let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>();
        let body=confirmed_body(world);
        let hidden=world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden);
        let cover=native_loading::input_blocked(world);
        let exact_solo=play.zip(owner).is_some_and(|(p,o)|p.bridge.role()==SessionRole::Solo&&p.normal_tree_tag.is_some()
            &&p.bridge.profile().selected_size().is_some_and(|s|s.version()==2&&s.size().key()==proof.size.as_str())
            &&p.bridge.station_solo_world()==Some(o.world_identity())&&!p.bridge.station_solo_pending());
        let released=phase=="released_slot"&&active_slot&&!loading_epoch&&exact_solo&&hidden&&!cover&&body.is_some();
        if proof.last_ready_report.elapsed()>Duration::from_secs(2)&&(proof.mode==WalkProofMode::Visual||proof.observed_start.is_none()){
            let save_ready=if proof.mode==WalkProofMode::Visual{if native_book::autoproof_current(world,&proof.slot,&proof.size){"true"}else{"false"}}else{"not_checked"};
            println!("ROAD_WALK readiness phase={phase} active_slot={active_slot} loading_epoch={loading_epoch} cover={cover} hidden={hidden} exact_solo={exact_solo} body={} save_ready={save_ready} observed={} scripted_route={} manual={} elapsed_ms={}",body.is_some(),proof.observed_start.is_some(),proof.walk_start.is_some(),proof.manual_interaction,proof.start.elapsed().as_millis());
            proof.last_ready_report=Instant::now();
        }
        if proof.observed_start.is_none(){
            if !released{return;}
            proof.observed_start=Some(Instant::now());
            if proof.physical_this.is_some_and(PhysicalOffer::interactive)||proof.raw_this.0||proof.raw_this.2{
                proof.manual_interaction=true;proof.manual_frames+=1;
            }
            println!("ROAD_WALK passive_frame_observation_begin");let _=capture(world,&mut proof,"before");
        }
        // Diagnostic observation continues through the very gates under test.
        if !exact_solo {finish(world,&mut proof,false,"selected Solo owner changed");return;}
        if proof.walk_start.is_none()&&!proof.manual_interaction&&released {
            if let Some(body)=body&&native_homebase::ready_plan(world,&world.resource::<NativeSessionPlay>().bridge).is_some(){
                match route(world,body){Ok(r)=>{proof.route=r;proof.walk_start=Some(Instant::now());
                    if proof.mode==WalkProofMode::Trace{println!("ROAD_WALK_TRACE route_start native_frame={:?} elapsed_ms={}",world.get_resource::<FrameCount>().map(|f|f.0),proof.start.elapsed().as_millis());}
                    else{println!("ROAD_WALK verified_route_auto_offer_begin");}},Err(e)=>{if proof.counts.frames%120==0{println!("ROAD_WALK route_wait reason={e:?}");}}}
            }
        }
        let (Some(play),Some(stream),Some(pilot),Some(view),Some(decor),Some(road))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<GlobalStreamRender>(),world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalDecorBridge>(),world.get_resource::<NativeDecorRoad>())else{finish(world,&mut proof,false,"walking owner removed");return;};
        let pose=confirmed_pose(world);let body=pose.map(|p|DVec3::from_array(p.foot_body));
        let heading=pose.map(|p|p.heading);let camera_forward=pose.map(|p|p.camera_forward);
        let real_dt=world.get_resource::<Time<bevy::time::Real>>().map(|t|t.delta_secs_f64());
        let queued_dt=proof.queued_dt_s;
        let mut cams=world.try_query::<(Entity,&Camera,Option<&RenderLayers>,Option<&RenderTarget>,Option<&Name>,Option<&VisibleEntities>,Option<&Transform>,Has<GlobalCamera>)>().expect("camera query");
        let mut world_active=false;let mut world_layer=false;let mut active=Vec::new();
        for (e,c,l,t,n,v,tr,is_world) in cams.iter(world){
            if is_world {world_active|=c.is_active;world_layer|=c.is_active&&l.is_none_or(|l|l.intersects(&RenderLayers::layer(0)));}
            if proof.mode==WalkProofMode::Visual&&(c.is_active||is_world){active.push(format!("{e:?}:{:?}:active={}:order={}:clear={:?}:target={t:?}:layers={l:?}:viewport={:?}:visible_count={:?}:camera_pose={:?}",n.map(Name::as_str),c.is_active,c.order,c.clear_color,c.physical_viewport_size(),v.map(|v|v.entities.values().map(Vec::len).sum::<usize>()),tr.map(|t|(t.translation,t.rotation))));}
        }
        let key=decor.decor().presentation_key();let applied=decor.applied_presentation();
        let gates=Gates{camera:world_active,layer:world_layer,center:view.center.is_some(),ground:native_split::primary_scene_ready(&play.bridge,stream),snow:play.scene_snow_usable(),
            objects:play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp()).is_some_and(|stamp|Some(stamp)==play.object_stamp)&&play.object_scene_frame==Some(pilot.frame)&&play.object_guest_session==play.bridge.guest_session(),
            foot:normal_foot_is_current(play,pilot,stream,Some(decor),world.get_resource(),world.get_resource()),road_ack:key.is_some()&&key==applied&&key==road.applied};
        let changed=match proof.counts.frame(body,gates.clone(),key){Ok(v)=>v,Err(e)=>{finish(world,&mut proof,false,&e);return;}};
        if proof.mode==WalkProofMode::Trace{
            if proof.manual_interaction{finish(world,&mut proof,false,"manual/mixed input in controlled trace");return;}
            if !hidden||cover{finish(world,&mut proof,false,"actual trace route left local play mode");return;}
            if proof.counts.distance>=WALK_LIMIT||(proof.walk_start.is_some()&&proof.at>=proof.route.len()){
                proof.trace_route_complete=true;
            }
            // No TSV/debug-string construction, screenshots or early normal
            // exit. Real FrameTrace records its distinct lower-overhead CSV.
            return;
        }
        let c=&proof.counts;let (frame,distance,net)=(c.frames,c.distance,c.net);let elapsed=proof.observed_start.unwrap().elapsed().as_millis();
        let (enabled,paused,offered)=(proof.enabled_this,proof.paused_this,proof.offered_this);
        let (queued,physical,raw,manual,scripted)=(proof.queued_this,proof.physical_this,proof.raw_this,proof.manual_interaction,proof.script_this);
        let write=writeln!(proof.log.as_mut().expect("visual evidence log"),"{frame}\t{elapsed}\t{real_dt:?}\t{queued_dt:?}\t{body:?}\t{heading:?}\t{camera_forward:?}\t{distance:.4}\t{net:.4}\t{enabled}\t{paused}\t{offered}\t{queued}\t{physical:?}\t{raw:?}\t{manual}\t{scripted}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{key:?}\t{applied:?}\t{:?}\t{:?}\t{:?}",gates.camera,gates.layer,gates.center,gates.ground,gates.snow,gates.objects,gates.foot,gates.road_ack,play.snow_ready,play.pending.len(),stream.stats().ticks,stream.stats().active_chunks,stream.stats().desired_chunks,road.async_mesh.busy(),road.applied,active,road.last_error);
        if write.is_err(){finish(world,&mut proof,false,"walk evidence write failed");return;}
        if frame<=10||frame%30==0{if proof.log.as_mut().expect("visual evidence log").flush().is_err(){finish(world,&mut proof,false,"walk evidence flush failed");return;}}
        if changed&&proof.event_shots<MAX_EVENT_SHOTS{proof.event_shots+=1;let _=capture(world,&mut proof,"gate-change");let _=proof.log.as_mut().expect("visual evidence log").flush();}
        else if (frame%12==0||distance-proof.last_sample_distance>=1.5)&&proof.sample_shots<MAX_SAMPLE_SHOTS{
            proof.sample_shots+=1;proof.last_sample_distance=distance;let _=capture(world,&mut proof,"sample");
        }
        let c=&proof.counts;
        if c.distance>=WALK_LIMIT||(!proof.manual_interaction&&proof.walk_start.is_some()&&proof.at>=proof.route.len())||proof.observed_start.unwrap().elapsed()>Duration::from_secs(100){
            let sufficient=c.distance>=MIN_WALK&&c.net>=MIN_WALK&&c.offered>=20&&c.road_revisions>=2;
            finish(world,&mut proof,sufficient,if sufficient&&manual{"actual manual/mixed walk; not scripted A/B"}else if sufficient{"actual scripted walk and multiple road keys observed"}else{"insufficient real walk or road-key crossings"});
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn visual_neutral_prefix_requires_real_shorter_collinear_bounded_geometry(){
        use super::*;
        let start=Vec3::ZERO;let receiver=Vec3::X*4.;
        assert!(exact_neutral_prefix(start,Vec3::X*2.,receiver,0.2,0.3));
        assert!(!exact_neutral_prefix(start,receiver,receiver,0.2,0.3));
        assert!(!exact_neutral_prefix(start,Vec3::X*4.1,receiver,0.2,0.3));
        assert!(!exact_neutral_prefix(start,Vec3::X*2.+Vec3::Y*0.1,receiver,0.2,0.3));
        assert!(!exact_neutral_prefix(start,Vec3::X*2.,receiver,0.4,0.3));
        assert!(!exact_neutral_prefix(start,Vec3::X*0.001,receiver,0.2,0.3));
    }
    #[test]
    fn object_only_hud_still_requires_every_real_expected_frame_and_visual_draw(){
        use super::*;
        let mut h=HudContinuity{enabled:true,expected:20,clean:20,..default()};
        assert!(h.passed(true));assert!(!h.passed(false));h.clean-=1;h.blank+=1;assert!(!h.passed(true));
        let mut v=VisualContinuity{target:Some(VisualReceiver::Object),expected:17,object:17,positive_object_ticks:1,missing:17,..default()};
        assert!(!v.passed());v.expected=20;v.object=20;v.missing=0;v.drawn=20;assert!(v.passed());
        v.transition_expected=1;assert!(!v.passed());v.transition_drawn=1;assert!(v.passed());
        v.transition_uncertified=1;assert!(!v.passed());v.transition_uncertified=0;v.invalid_read=1;assert!(!v.passed());
    }
    #[test]
    fn object_aim_rejects_spent_nearby_mark_but_not_other_actual_regions(){
        use super::*;
        let recent=std::collections::VecDeque::from([DVec3::ZERO]);
        assert!(!fresh_object_point(DVec3::X*0.1,&recent));assert!(fresh_object_point(DVec3::X*0.4,&recent));
        assert!(!fresh_object_point(DVec3::splat(f64::NAN),&recent));
    }
    use super::*;
    fn gates(active: bool) -> Gates {
        Gates {
            camera: active,
            layer: active,
            center: active,
            ground: true,
            snow: true,
            objects: true,
            foot: active,
            road_ack: active,
        }
    }
    #[test]
    fn trace_mode_accepts_both_normal_and_diagnostic_development_builds() {
        use std::ffi::OsStr;
        assert_eq!(
            proof_mode(OsStr::new("1"), false, false, false).unwrap(),
            WalkProofMode::Visual
        );
        for trace_build in [false, true] {
            assert_eq!(
                proof_mode(OsStr::new("trace"), false, false, trace_build).unwrap(),
                WalkProofMode::Trace
            );
        }
        for (product, shipping, trace_build) in [
            (true, false, true),
            (true, false, false),
            (false, true, true),
            (false, true, false),
        ] {
            assert!(proof_mode(OsStr::new("trace"), product, shipping, trace_build).is_err());
        }
        assert!(proof_mode(OsStr::new("0"), false, false, true).is_err());
    }
    #[test]
    fn heat_chunk_is_real_and_remains_pinned(){
        assert_eq!(pinned_heat_chunk(None,Some(ChunkId(18186))),Some(ChunkId(18186)));
        assert_eq!(pinned_heat_chunk(Some(ChunkId(18186)),Some(ChunkId(18186))),Some(ChunkId(18186)));
        assert_eq!(pinned_heat_chunk(Some(ChunkId(18186)),Some(ChunkId(18185))),None);
        assert_eq!(pinned_heat_chunk(Some(ChunkId(18186)),None),None);
        assert_eq!(pinned_heat_chunk(None,None),None);
    }
    #[test]
    fn heat_mode_is_private_normal_development_only(){
        use std::ffi::OsStr;
        assert_eq!(proof_mode(OsStr::new("heat"),false,false,false).unwrap(),WalkProofMode::Heat);
        assert!(proof_mode(OsStr::new("heat"),false,false,true).is_err());
        assert!(proof_mode(OsStr::new("heat"),true,false,false).is_err());
        assert!(proof_mode(OsStr::new("heat"),false,true,false).is_err());
    }
    #[test]
    fn one_actual_screenshot_receipt_per_native_frame_even_when_local_count_changes() {
        let mut book = CaptureLedger::default();
        let (first, new) = book.admit(41, 0, "before.png".into(), true).unwrap();
        assert!(new);
        let (reused, new) = book.admit(41, 1, "sample.png".into(), false).unwrap();
        assert!(!new);
        assert_eq!(reused, first);
        let (final_reuse, new) = book.admit(41, 1, "final.png".into(), true).unwrap();
        assert!(!new);
        assert_eq!(final_reuse, first);
        assert_eq!(book.requested, 1);
        assert!(book.admit(42, 1, "final.png".into(), false).is_none());
        assert_eq!(book.requested, 1);
        let (next, new) = book.admit(42, 2, "final.png".into(), true).unwrap();
        assert!(new);
        assert_ne!(next, first);
        assert_eq!(book.requested, 2);
    }
    #[test]
    fn queued_physical_offer_detects_look_independently_of_walk() {
        let mut i = RuntimeInput::default();
        let neutral = PhysicalOffer::from_input(&i);
        assert!(!neutral.interactive());
        assert!(!neutral.walk());
        i.movement.yaw_rad = 0.1;
        let look = PhysicalOffer::from_input(&i);
        assert!(look.interactive());
        assert!(!look.walk());
        i.movement.right = 0.5;
        assert!(PhysicalOffer::from_input(&i).walk());
    }
    #[test]
    fn only_actual_body_steps_count_distance_and_gate_edges() {
        let mut c = WalkCount::default();
        assert!(!c.frame(Some(DVec3::ZERO), gates(true), None).unwrap());
        assert!(c.frame(Some(DVec3::X), gates(false), None).unwrap());
        assert_eq!(c.inactive, 1);
        assert!(!c.frame(Some(DVec3::X), gates(false), None).unwrap());
        assert_eq!(c.distance, 1.);
        assert!(c.frame(Some(DVec3::X * 2.), gates(true), None).unwrap());
        assert_eq!(c.transitions, 2);
        assert_eq!(c.net, 2.);
        assert!(c.frame(Some(DVec3::X * 10.), gates(true), None).is_err());
    }
}
