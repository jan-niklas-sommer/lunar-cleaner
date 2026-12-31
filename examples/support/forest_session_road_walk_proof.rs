//! Explicit private native V2 HD Solo slow-walk visual regression probe.
//! Uses real FieldIntent and the already admitted ordinary movement queue.
use super::*;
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
#[derive(Resource)]
struct WalkProof {
    start: Instant,
    walk_start: Option<Instant>,
    finished: bool,
    asked: bool,
    slot: PathBuf,
    size: String,
    log: BufWriter<std::fs::File>,
    out: PathBuf,
    route: Vec<DVec3>,
    at: usize,
    counts: WalkCount,
    stable: u8,
    capture_press: bool,
    offered_this: bool,
    enabled_this: bool,
    paused_this: bool,
    sample_shots: usize,
    event_shots: usize,
    pending: Arc<AtomicUsize>,
    complete: Arc<AtomicUsize>,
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
    if cfg!(feature = "shipping") || product || value != "1" {
        return Err("road walk proof is explicit development-only".into());
    }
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
    let mut log = BufWriter::new(
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(out.join("walk-frames.tsv"))
            .map_err(|e| e.to_string())?,
    );
    writeln!(log,"frame\telapsed_ms\tconfirmed_body\tdistance_m\tnet_m\tinput_enabled\tinput_paused\tinput_offered\tworld_camera\tworld_layer\tcenter\tground\tsnow_usable\tobject_current\towner_foot_current\troad_ack_current\tsnow_exact\tsnow_dirty\tstream_tick\tstream_active\tstream_desired\troad_worker_busy\tbridge_key\tbridge_applied\troad_applied\tother_active_cameras\troad_error").map_err(|e|e.to_string())?;
    app.insert_resource(WalkProof {
        start: Instant::now(),
        walk_start: None,
        finished: false,
        asked: false,
        slot,
        size,
        log,
        out,
        route: Vec::new(),
        at: 0,
        counts: default(),
        stable: 0,
        capture_press: false,
        offered_this: false,
        enabled_this: false,
        paused_this: false,
        sample_shots: 0,
        event_shots: 0,
        pending: default(),
        complete: default(),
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

fn confirmed_body(world: &World) -> Option<DVec3> {
    let play = world.get_resource::<NativeSessionPlay>()?;
    let body = play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    Some(DVec3::from_array(body.foot_body))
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
    if proof.walk_start.is_none() || proof.finishing.is_some() {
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
    let active = proof.walk_start.is_some() && proof.finishing.is_none();
    if was_press {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
    }
    let body = confirmed_body(world);
    let pilot = world.get_resource::<Pilot>().map(|p| (p.dir, p.heading));
    world.resource_scope(|world, mut proof: Mut<WalkProof>| {
        proof.capture_press = false;
        proof.offered_this = false;
        proof.enabled_this = false;
        proof.paused_this = true;
        if !active {
            return;
        }
        let (Some(body), Some((dir, ahead))) = (body, pilot) else {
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
        if let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>()
            && let Some((frame, dt)) = play.queued.as_mut()
        {
            proof.enabled_this = frame.local.controls_enabled;
            proof.paused_this = frame.simulation_paused;
            if frame.local.controls_enabled
                && !frame.simulation_paused
                && !frame.local.shop_open
                && frame.local.shop.is_none()
            {
                // No vehicle, teleport, sprint or override of any permission.
                frame.local.movement = MovementInput {
                    forward: if off.abs() < 0.22 { 0.65 } else { 0. },
                    yaw_rad: off.clamp(-1.5 * *dt, 1.5 * *dt),
                    ..default()
                };
                frame.local.heat_held = false;
                proof.offered_this = frame.local.movement.forward > 0.;
                if proof.offered_this {
                    proof.counts.offered += 1;
                }
            } else {
                proof.counts.blocked += 1;
            }
        }
    });
}
fn capture(world: &mut World, proof: &mut WalkProof, kind: &str) {
    if proof.pending.load(Ordering::Acquire) >= 3 {
        return;
    }
    let file = proof
        .out
        .join(format!("walk-{:06}-{kind}.png", proof.counts.frames));
    if !absent(&file) {
        return;
    }
    let pending = proof.pending.clone();
    let complete = proof.complete.clone();
    let frame = proof.counts.frames;
    pending.fetch_add(1, Ordering::AcqRel);
    println!("ROAD_WALK screenshot_requested frame={frame} kind={kind}");
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let (w, h) = (event.image.width(), event.image.height());
            if absent(&file) {
                save_to_disk(file.clone())(event);
            }
            if std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() > 0) {
                complete.fetch_add(1, Ordering::AcqRel);
                println!(
                    "ROAD_WALK screenshot_complete frame={frame} width={w} height={h} path={file:?}"
                );
            }
            pending.fetch_sub(1, Ordering::AcqRel);
        });
}
fn finish(world: &mut World, proof: &mut WalkProof, ok: bool, reason: &str) {
    if proof.finishing.is_some() {
        return;
    }
    let c = &proof.counts;
    println!(
        "ROAD_WALK RESULT sufficient={ok} reason={reason:?} frames={} distance_m={:.3} net_m={:.3} input_offered={} blocked={} gate_changes={} inactive_world_frames={} road_key_changes={} screenshot_completed={} (visual inspection pending)",
        c.frames,
        c.distance,
        c.net,
        c.offered,
        c.blocked,
        c.transitions,
        c.inactive,
        c.road_revisions,
        proof.complete.load(Ordering::Acquire)
    );
    let _ = proof.log.flush();
    proof.finishing = Some((Instant::now(), ok));
    capture(world, proof, "final");
}
fn observe(world: &mut World) {
    world.resource_scope(|world,mut proof:Mut<WalkProof>|{
        if proof.finished{return;}
        if let Some((at,ok))=proof.finishing {
            if proof.pending.load(Ordering::Acquire)==0||at.elapsed()>Duration::from_secs(8){
                let captures=proof.complete.load(Ordering::Acquire);let pending=proof.pending.load(Ordering::Acquire);
                println!("ROAD_WALK EXIT complete={captures} missing={pending}");proof.finished=true;
                world.write_message(if ok&&captures>0&&pending==0{AppExit::Success}else{AppExit::error()});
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
        if proof.walk_start.is_none(){
            let ready=native_book::autoproof_current(world,&proof.slot,&proof.size)&&!native_loading::input_blocked(world)
                &&world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden);
            proof.stable=if ready{proof.stable.saturating_add(1)}else{0};
            if proof.stable<3{return;}
            let Some(body)=confirmed_body(world)else{return;};
            match route(world,body){Ok(r)=>proof.route=r,Err(e)=>{finish(world,&mut proof,false,&e);return;}}
            proof.walk_start=Some(Instant::now());println!("ROAD_WALK real_walk_begin");capture(world,&mut proof,"before");return;
        }
        let (Some(play),Some(stream),Some(pilot),Some(view),Some(decor),Some(road))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<GlobalStreamRender>(),world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalDecorBridge>(),world.get_resource::<NativeDecorRoad>())else{finish(world,&mut proof,false,"walking owner removed");return;};
        let body=confirmed_body(world);
        let mut cams=world.try_query::<(Entity,&Camera,Option<&RenderLayers>,Option<&RenderTarget>,Option<&Name>,Option<&VisibleEntities>,Has<GlobalCamera>)>().expect("camera query");
        let mut world_active=false;let mut world_layer=false;let mut active=Vec::new();
        for (e,c,l,t,n,v,is_world) in cams.iter(world){
            if is_world {world_active|=c.is_active;world_layer|=c.is_active&&l.is_none_or(|l|l.intersects(&RenderLayers::layer(0)));}
            if c.is_active||is_world{active.push(format!("{e:?}:{:?}:active={}:order={}:clear={:?}:target={t:?}:layers={l:?}:viewport={:?}:visible_count={:?}",n.map(Name::as_str),c.is_active,c.order,c.clear_color,c.physical_viewport_size(),v.map(|v|v.entities.values().map(Vec::len).sum::<usize>())));}
        }
        let key=decor.decor().presentation_key();let applied=decor.applied_presentation();
        let gates=Gates{camera:world_active,layer:world_layer,center:view.center.is_some(),ground:native_split::primary_scene_ready(&play.bridge,stream),snow:play.scene_snow_usable(),
            objects:play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp()).is_some_and(|stamp|Some(stamp)==play.object_stamp)&&play.object_scene_frame==Some(pilot.frame)&&play.object_guest_session==play.bridge.guest_session(),
            foot:normal_foot_is_current(play,pilot,stream,Some(decor),world.get_resource(),world.get_resource()),road_ack:key.is_some()&&key==applied&&key==road.applied};
        let changed=match proof.counts.frame(body,gates.clone(),key){Ok(v)=>v,Err(e)=>{finish(world,&mut proof,false,&e);return;}};
        let c=&proof.counts;let (frame,distance,net)=(c.frames,c.distance,c.net);let elapsed=proof.walk_start.unwrap().elapsed().as_millis();
        let (enabled,paused,offered)=(proof.enabled_this,proof.paused_this,proof.offered_this);
        let write=writeln!(proof.log,"{frame}\t{elapsed}\t{body:?}\t{distance:.4}\t{net:.4}\t{enabled}\t{paused}\t{offered}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{key:?}\t{applied:?}\t{:?}\t{:?}\t{:?}",gates.camera,gates.layer,gates.center,gates.ground,gates.snow,gates.objects,gates.foot,gates.road_ack,play.snow_ready,play.pending.len(),stream.stats().ticks,stream.stats().active_chunks,stream.stats().desired_chunks,road.async_mesh.busy(),road.applied,active,road.last_error);
        if write.is_err(){finish(world,&mut proof,false,"walk evidence write failed");return;}
        if changed&&proof.event_shots<MAX_EVENT_SHOTS{proof.event_shots+=1;capture(world,&mut proof,"gate-change");let _=proof.log.flush();}
        else if (frame%12==0||distance-proof.last_sample_distance>=1.5)&&proof.sample_shots<MAX_SAMPLE_SHOTS{
            proof.sample_shots+=1;proof.last_sample_distance=distance;capture(world,&mut proof,"sample");
        }
        let c=&proof.counts;
        if c.distance>=WALK_LIMIT||proof.at>=proof.route.len()||proof.walk_start.unwrap().elapsed()>Duration::from_secs(100){
            let sufficient=c.distance>=MIN_WALK&&c.net>=MIN_WALK&&c.offered>=20&&c.road_revisions>=2;
            finish(world,&mut proof,sufficient,if sufficient{"actual walk and multiple road keys observed"}else{"insufficient real walk or road-key crossings"});
        }
    });
}

#[cfg(test)]
mod tests {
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
