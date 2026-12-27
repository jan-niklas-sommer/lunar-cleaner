//! E134 targeted native evidence. Only a fresh E234 offline Review process.
//! Initial placement and one budget grant are explicit fixture setup; all actual
//! purchases, seating, camera, drive, gear/flight and exit use production paths.
use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    menu::widgets::WidgetKey,
    models::{
        registry::{ModelReady, ModelSlot, anchor},
        transport::{VehicleModel,InstrumentSamples},
    },
    net::sync::NetStatus,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, outer_radius_world, support_radius},
    },
    player::{controller::LocalBody, locomotion::WalkInputs},
    session::{GameState, LocalPlayer, Outbox, Players, Role, SnapshotEpoch, types::*},
    shop::{PurchaseFeedback, PurchaseKind},
    test_world::{self, Mode},
    tools::use_tool::travel,
    vehicles::{
        cockpit::{self, CockpitSample},
        drive::CockpitView,
        fleet::{Driver, Fleet, Vehicle, VehicleKind, tangent},
        terrain_contact::{VolumeContact, vehicle_parking_pose},
    },
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    app::AppExit,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::MouseMotion,
    },
    input_focus::{FocusCause, InputFocus},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::{ComputedNode, InteractionDisabled},
    window::PrimaryWindow,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};
#[path="review_engine_audio.rs"]
mod engine_audio;
const CASE: &str = "e134:cockpits";
const SEED: u64 = 42;
const MAX_SECONDS: f64 = 480.;
const MAX_PHASE_SECONDS: f64 = 55.;
const ORDER: [VehicleKind; 5] = [
    VehicleKind::GKlasse,
    VehicleKind::Unimog,
    VehicleKind::Hovercraft,
    VehicleKind::Cessna,
    VehicleKind::Raumschiff,
];
pub(super) fn seed() -> Option<u64> {
    (std::env::var("EISPLANET_REVIEW_CASE").is_ok_and(|c|c==CASE||c==engine_audio::CASE)
        && test_world::active().mode() == Mode::Review
        && test_world::active().root().is_some())
    .then_some(SEED)
}
#[derive(Clone, Copy, Debug)]
struct Joint {
    rotation: Quat,
    expected: Quat,
    ratio: f32,
}
#[derive(Clone, Debug)]
struct Cabin {
    entity: Entity,
    distance: f64,
    near: f32,
    fov: f32,
    corner: f32,
    look: Vec3,
    anchor: f64,
    gauges: BTreeMap<String, Joint>,
    sample: CockpitSample,
    model: &'static str,
    visible_gauges: usize,
    covered_gauges:usize,
    hud_panels:usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Menu,
    Start,
    Place,
    Purchase,
    Seat,
    Chase,
    Cabin,
    Look,
    Forward,
    ForwardShot,
    Reverse,
    Fly,
    Land,
    ReturnHover,
    LandShot,
    Coast,
    Outside,
    OutsideShot,
    Exit,
    Complete,
    EngineAudition,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShotStatus {
    Pending,
    Retry,
    Good,
    Bad,
}
#[derive(Resource)]
struct Review {
    profile: PathBuf,
    proof: PathBuf,
    final_png: PathBuf,
    phase: Phase,
    start: Instant,
    since: Instant,
    frame: u32,
    idx: usize,
    held: BTreeSet<KeyCode>,
    release: Option<KeyCode>,
    done: bool,
    armed: Option<Entity>,
    current: Option<VehicleId>,
    desired: Option<DVec3>,
    debit_start: f64,
    price: f64,
    seq: Option<u32>,
    camera: Option<Entity>,
    baseline: Option<Cabin>,
    drive_start: Option<DVec3>,
    forward: Option<Cabin>,
    moved: bool,
    changed_gauge: bool,
    steering: bool,
    mouse_look: bool,
    reverse: bool,
    airborne: bool,
    saw_landed: bool,
    work: bool,
    ship_gate: bool,
    shot: Option<(PathBuf, u8, ShotStatus)>,
    accepted: usize,
    logs: Vec<String>,
    good_since: Option<Instant>,
    engine: Option<engine_audio::Audition>,
}
impl Review {
    fn next(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = Instant::now();
        self.good_since = None;
    }
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
    fn kind(&self) -> VehicleKind {ORDER[self.idx]}
    fn order(&self)->&'static [VehicleKind]{if self.engine.is_some(){&ORDER[..2]}else{&ORDER}}
    fn stable(&mut self, yes: bool, seconds: f64) -> bool {
        if !yes {
            self.good_since = None;
            return false;
        }
        self.good_since
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64()
            >= seconds
    }
    fn record(&mut self, text: String) {
        info!("REVIEW E134 {text}");
        self.logs.push(text);
    }
}
fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && not_reparse(&m))
}
fn regular(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && not_reparse(&m))
}
fn not_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        true
    }
}
fn create_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
fn logical(code: KeyCode) -> Key {
    match code {
        KeyCode::Enter => Key::Enter,
        KeyCode::Space => Key::Space,
        KeyCode::KeyW => Key::Character("w".into()),
        KeyCode::KeyS => Key::Character("s".into()),
        KeyCode::KeyD => Key::Character("d".into()),
        KeyCode::KeyR => Key::Character("r".into()),
        KeyCode::KeyF => Key::Character("f".into()),
        KeyCode::KeyQ => Key::Character("q".into()),
        KeyCode::KeyC => Key::Character("c".into()),
        KeyCode::KeyE => Key::Character("e".into()),
        _ => unreachable!("E134 fixture key"),
    }
}
fn key(world: &mut World, window: Entity, code: KeyCode, state: ButtonState) {
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: logical(code),
        state,
        text: None,
        repeat: false,
        window,
    });
}
fn pulse(world: &mut World, r: &mut Review, window: Entity, code: KeyCode) {
    key(world, window, code, ButtonState::Pressed);
    r.release = Some(code);
}
fn hold(world: &mut World, r: &mut Review, window: Entity, codes: &[KeyCode]) {
    let wanted: BTreeSet<_> = codes.iter().copied().collect();
    for code in r.held.difference(&wanted).copied() {
        key(world, window, code, ButtonState::Released)
    }
    for code in wanted.difference(&r.held).copied() {
        key(world, window, code, ButtonState::Pressed)
    }
    r.held = wanted;
}
fn actor(world: &World) -> Option<(PlayerId, PlayerPose, bool, Option<VehicleId>)> {
    let id = world.resource::<LocalPlayer>().0;
    let p = world.resource::<Players>().get(id)?;
    p.connected
        .then_some((id, p.pose, p.motion.grounded, p.vehicle))
}
fn current(world: &World, r: &Review) -> Option<Vehicle> {
    world.resource::<Fleet>().all.get(&r.current?).cloned()
}
fn item(kind: VehicleKind) -> ItemKey {
    ItemKey {
        category: Category::Fahrzeug,
        key: kind.key().into(),
    }
}
fn dist(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}
/// Find a real virgin parking/runway direction, no mesh or terrain edits. A
/// setup teleport of the unseated player alone precedes each independent take.
fn site(world: &World, kind: VehicleKind, index: usize, audition:bool) -> Option<(PlayerPose, DVec3)> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let c = VolumeContact::new(grid, Some(ice))?;
    let base = world.resource::<HomeBase>();
    let fleet = world.resource::<Fleet>();
    let radius = grid.radius();
    let s = DepthSurface::new(grid, c.volume);
    let values = world.resource::<Balancing>();
    let start = base.anchor.try_normalize()?;
    let forward = tangent(base.forward, start);
    let right = forward.cross(start);
    let hull = kind.hull_radius_m();
    // Alternate sites around actual home-base, not fixed fabricated world coords.
    for ring in [65., 100., 145., 195., 255., 330.] {
        for step in 0..16 {
            let a = ((step + index * 3) % 16) as f64 * std::f64::consts::TAU / 16.;
            let heading = forward * a.cos() + right * a.sin();
            let dir = travel(start, heading, ring, radius);
            let ahead = tangent(heading, dir);
            let wanted = travel(dir, ahead, hull + 1.05, radius);
            let Ok(rad) = support_radius(&s, dir, values.homebase.collision_radius_m) else {
                continue;
            };
            if base.reserves_surface(dir * rad, hull + 12.)
                || base.reserves_surface(wanted * radius, hull + 8.)
                || fleet
                    .all
                    .values()
                    .any(|v| dist(v.pos, wanted, radius) < v.kind.hull_radius_m() + hull + 30.)
            {
                continue;
            }
            let Some(park) = vehicle_parking_pose(&c, kind, wanted, tangent(ahead, wanted)) else {
                continue;
            };
            let here = dir * rad;
            if (dist(park, here, radius) - hull).hypot(park.length() - rad)
                > values.bewegung.interaktion_m
            {
                continue;
            }
            // Short clear route for genuine acceleration, particularly Cessna taxi.
            let lane = if audition {48.} else if kind == VehicleKind::Cessna {
                60.
            } else {
                18.
            };
            let samples=if audition{16}else{6};
            if !(1..=samples).all(|n| {
                let d = travel(wanted, tangent(ahead, wanted), lane * n as f64 / samples as f64, radius);
                !base.reserves_surface(d * radius, hull + 3.)
                    && vehicle_parking_pose(&c, kind, d, tangent(ahead, d)).is_some()
            }) {
                continue;
            }
            return Some((
                PlayerPose {
                    pos: here,
                    look: ahead,
                },
                wanted * radius,
            ));
        }
    }
    None
}
fn place(world: &mut World, r: &mut Review) -> Result<(), String> {
    let (id, _, _, seat) = actor(world).ok_or("local player absent")?;
    if seat.is_some() || *world.resource::<CameraMode>() != CameraMode::Walk {
        return Err("normal exit/Walk not confirmed before setup".into());
    }
    let (pose, wanted) =
        site(world, r.kind(), r.idx, r.engine.is_some()).ok_or("no genuinely supported clear fixture site")?;
    let radius = pose.pos.length();
    {
        let mut players = world.resource_mut::<Players>();
        let p = players.get_mut(id).ok_or("local absent")?;
        p.pose = pose;
        p.reset_motion(radius);
        p.using_tool = false;
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world.resource_mut::<WalkInputs>().remove(id);
    r.desired = Some(wanted);
    r.current = None;
    r.seq = None;
    r.baseline = None;
    r.forward = None;
    r.drive_start = None;
    r.moved = false;
    r.changed_gauge = false;
    r.steering = false;
    r.mouse_look = false;
    r.reverse = false;
    r.airborne = false;
    r.saw_landed = false;
    r.work = false;
    r.ship_gate = false;
    r.record(format!(
        "{} initial-only unseated setup (real support) pos={:?}",
        r.kind().key(),
        pose.pos
    ));
    r.next(Phase::Purchase);
    Ok(())
}
fn camera(world: &mut World) -> Option<(Entity, GlobalTransform, PerspectiveProjection, DVec3)> {
    let mut q = world.query_filtered::<(Entity, &GlobalTransform, &Projection), With<MainCamera>>();
    let (id, g, p) = q.single(world).ok()?;
    let Projection::Perspective(lens) = p else {
        return None;
    };
    let eye = world.resource::<WorldOrigin>().absolute(g.translation());
    (eye.is_finite()
        && lens.fov.is_finite()
        && lens.near.is_finite()
        && lens.aspect_ratio.is_finite())
    .then_some((id, *g, lens.clone(), eye))
}
fn visible(world: &World, e: Entity) -> bool {
    world.get::<InheritedVisibility>(e).is_some_and(|v| v.get())
        && world.get::<Visibility>(e) != Some(&Visibility::Hidden)
}
fn descendants(world: &World, root: Entity) -> Option<Vec<Entity>> {
    let mut all = vec![];
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if all.len() > 20000 {
            return None;
        }
        if !visible(world, e) {
            continue;
        }
        all.push(e);
        if let Some(c) = world.get::<Children>(e) {
            stack.extend(c.iter());
        }
    }
    Some(all)
}
fn model(world: &mut World, id: VehicleId) -> Option<(Entity, &'static str, Vec<Entity>)> {
    let mut q = world.query_filtered::<(Entity, &VehicleModel, &ModelSlot), With<ModelReady>>();
    let mut slots = q.iter(world).filter(|(_, m, _)| m.0 == id);
    let (root, _, spec) = slots.next()?;
    if slots.next().is_some() {
        return None;
    }
    let path = spec.path;
    let nodes = descendants(world, root)?;
    nodes
        .iter()
        .any(|e| world.get::<Mesh3d>(*e).is_some())
        .then_some((root, path, nodes))
}
fn seated(world: &World, r: &Review, v: &Vehicle) -> bool {
    actor(world)
        .is_some_and(|(id, _, _, seat)| seat == Some(v.id) && v.driver == Some(Driver::Player(id)))
        && *world.resource::<CameraMode>() == CameraMode::Vehicle(v.id)
        && r.current == Some(v.id)
}
fn outside(world: &mut World, r: &Review, v: &Vehicle) -> bool {
    if !seated(world, r, v)
        || world.resource::<CockpitView>().active
        || model(world, v.id).is_none()
    {
        return false;
    }
    let Some((entity, _, p, eye)) = camera(world) else {
        return false;
    };
    if r.camera.is_some_and(|want| want != entity) {
        return false;
    };
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let metres = eye.distance(v.pos);
    let floor = outer_radius_world(grid, Some(ice), eye);
    (p.near - cockpit::CHASE_NEAR_M).abs() < 1e-5
        && metres > v.kind.hull_radius_m() + 1.
        && floor.is_some_and(|f| eye.length() >= f + 0.4)
}
fn sample(world: &World, v: &Vehicle) -> Option<CockpitSample> {
    world.get_resource::<InstrumentSamples>()?.get(v.id)
}
fn cabin(world: &mut World, r: &Review, v: &Vehicle) -> Option<Cabin> {
    if !seated(world, r, v) || !world.resource::<CockpitView>().active {
        return None;
    };
    let lens = world.resource::<CockpitView>().lens_for(v.id)?;
    let (entity, tr, p, eye) = camera(world)?;
    if r.camera.is_some_and(|want| want != entity) {
        return None;
    }
    let (_, path, nodes) = model(world, v.id)?;
    let spec = cockpit::spec(v.kind);
    if !path.ends_with(&format!("{}_lod0.glb", spec.model_stem)) {
        return None;
    }
    let named = |name: &str| {
        let mut it = nodes
            .iter()
            .copied()
            .filter(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == name));
        let e = it.next()?;
        it.next().is_none().then_some(e)
    };
    let anchor = named(anchor::CAMERA)?;
    let anchor = world.get::<GlobalTransform>(anchor)?;
    let anchor_distance = tr.translation().distance(anchor.translation()) as f64;
    let actual_corner =
        p.near * (1. + (1. + p.aspect_ratio * p.aspect_ratio) * (p.fov * 0.5).tan().powi(2)).sqrt();
    if anchor_distance > 0.045
        || actual_corner + anchor_distance as f32 + 0.03 > spec.clearance_m + 1e-4
        || (p.near - lens.near_m).abs() > 1e-5
        || (p.fov - lens.fov_rad).abs() > 1e-5
        || p.near < 0.018
        || p.near > 0.0351
        || p.fov.to_degrees() < 49.99
        || p.fov.to_degrees() > spec.max_fov_deg + 0.01
    {
        return None;
    }
    let sample = sample(world, v)?;
    let mut gauges = BTreeMap::new();
    let mut visible_gauges = 0;
    let mut covered_gauges = 0;
    let panels = crate::ui::hud::review_cockpit_panels(world, v.id)?;
    let cam = world.get::<Camera>(entity)?;
    let logical = cam.logical_viewport_rect()?;
    let physical = cam.physical_viewport_rect()?;
    if logical.size().min_element() <= 0. || physical.size().min_element() == 0 {
        return None;
    }
    let mut required: Vec<_> = spec.gauges.iter().map(|g| g.gauge.node()).collect();
    required.push("Joint_Control");
    for name in required {
        let e = named(name)?;
        let t = world.get::<Transform>(e)?;
        let gt = world.get::<GlobalTransform>(e)?;
        let ratio = if name == "Joint_Control" {
            sample.steer
        } else {
            sample.gauge_ratio(name)?
        };
        let expected = if name == "Joint_Control" {
            sample.control_rotation()
        } else {
            sample.gauge_rotation(name)?
        };
        if !t.rotation.is_finite() || (t.rotation.length_squared() - 1.).abs() > 0.02 {
            return None;
        }
        if name != "Joint_Control" {
            if let Ok(p) = cam.world_to_viewport(&tr, gt.translation()) {
                if logical.contains(p) {
                    let pixel = physical.min.as_vec2()
                        + (p - logical.min) / logical.size() * physical.size().as_vec2();
                    visible_gauges += 1;
                    if panels.iter().any(|r| {
                        Rect {
                            min: r.min - Vec2::splat(4.),
                            max: r.max + Vec2::splat(4.),
                        }
                        .contains(pixel)
                    }) {
                        covered_gauges += 1;
                    }
                }
            }
        }
        gauges.insert(
            name.into(),
            Joint {
                rotation: t.rotation,
                expected,
                ratio,
            },
        );
    }
    Some(Cabin {
        entity,
        distance: eye.distance(v.pos),
        near: p.near,
        fov: p.fov,
        corner: actual_corner,
        look: *tr.forward(),
        anchor: anchor_distance,
        gauges,
        sample,
        model: path,
        visible_gauges,
        covered_gauges,
        hud_panels: panels.len(),
    })
}
fn angle(a: Quat, b: Quat) -> f32 {
    2. * a.dot(b).abs().clamp(0., 1.).acos()
}
fn gauge_change(before: &Cabin, after: &Cabin) -> bool {
    after.gauges.iter().any(|(name, j)| {
        name != "Joint_Control"
            && before.gauges.get(name).is_some_and(|b| {
                (j.ratio - b.ratio).abs() > 0.007
                    && angle(j.rotation, b.rotation) > 0.015
                    && angle(j.rotation, j.expected) < 0.40
            })
    })
}
fn neutral(c: &Cabin) -> bool {
    c.gauges
        .values()
        .all(|j| angle(j.rotation, j.expected) < 0.35)
}
fn terrain_ready(world: &World, v: &Vehicle) -> bool {
    let grid = world.resource::<PlanetGrid>();
    crate::planet::volume_view::review_volume_surface_ready(world, grid.hex_at(v.pos))
}
fn shot(world: &mut World, r: &mut Review, name: &str, final_shot: bool) -> bool {
    let path = if final_shot {
        r.final_png.clone()
    } else {
        r.proof.join(name)
    };
    let attempt = match &r.shot {
        Some((p, a, s)) if p == &path => match s {
            ShotStatus::Good => return regular(&path),
            ShotStatus::Pending | ShotStatus::Bad => return false,
            ShotStatus::Retry if *a < 2 => a + 1,
            _ => return false,
        },
        _ => 1,
    };
    if !absent(&path) {
        r.shot = Some((path, attempt, ShotStatus::Bad));
        return false;
    }
    r.shot = Some((path.clone(), attempt, ShotStatus::Pending));
    let size = crate::review_ui::size();
    world.spawn(Screenshot::primary_window()).observe(
        move |evt: On<ScreenshotCaptured>, mut review: ResMut<Review>| {
            let Some((p, a, s)) = review.shot.as_mut() else {
                return;
            };
            if *p != path || *a != attempt || *s != ShotStatus::Pending {
                return;
            }
            let Ok(img) = evt.image.clone().try_into_dynamic() else {
                *s = ShotStatus::Bad;
                return;
            };
            let rgb = img.to_rgb8();
            let (w, h) = (rgb.width(), rgb.height());
            if (w, h) != size {
                *s = ShotStatus::Retry;
                return;
            }
            let mut count = 0u32;
            let (mut light, mut low, mut high) = (0u32, 255u8, 0u8);
            for y in (h / 8..7 * h / 8).step_by(4) {
                for x in (w / 8..7 * w / 8).step_by(4) {
                    let [r, g, b] = rgb.get_pixel(x, y).0;
                    let v = r.max(g).max(b);
                    count += 1;
                    light += u32::from(v > 28);
                    low = low.min(v);
                    high = high.max(v)
                }
            }
            if count == 0 || light * 10 < count || high.saturating_sub(low) < 24 {
                *s = ShotStatus::Retry;
                return;
            }
            if !absent(&path) || rgb.save(&path).is_err() {
                *s = ShotStatus::Bad;
                return;
            }
            *s = ShotStatus::Good;
            review.accepted += 1;
        },
    );
    false
}
fn receipt(c: &Cabin, r: &Review, v: &Vehicle, tag: &str) -> String {
    let g = c
        .gauges
        .iter()
        .map(|(k, j)| {
            format!(
                "{k}:ratio={:.4},error_rad={:.4}",
                j.ratio,
                angle(j.rotation, j.expected)
            )
        })
        .collect::<Vec<_>>()
        .join(";");
    format!(
        "{} {tag} purchase_seq={:?} vehicle={:?} speed_m_s={:.4} road={:?} flight={:?} work={:?} altitude_m={:?} anchor_error_m={:.5} near_m={:.5} fov_deg={:.2} corner_radius_m={:.5} camera_distance_m={:.4} projected_gauges={} covered_by_hud={} actual_hud_panels={} model={} gauges=[{g}]",
        v.kind.key(),
        r.seq,
        v.id,
        v.speed,
        c.sample.road,
        c.sample.flight,
        c.sample.work,
        c.sample.altitude_m,
        c.anchor,
        c.near,
        c.fov.to_degrees(),
        c.corner,
        c.distance,
        c.visible_gauges,
        c.covered_gauges,
        c.hud_panels,
        c.model
    )
}
fn finish(world: &mut World, r: &mut Review, window: Entity, ok: bool, reason: &str) {
    hold(world, r, window, &[]);
    if let Some(code) = r.release.take() {
        key(world, window, code, ButtonState::Released)
    }
    r.done = true;
    if r.engine.is_some(){engine_audio::finish(world,r,ok,reason);return;}
    let body = format!(
        "E134_NATIVE_REVIEW_V1\nstatus={}\nseed={SEED}\nphase={:?}\ncompleted={}\nscreenshots={}\nkeyboard=true\ninitial_fixture_setup_only=true\nreason={reason}\n{}\n",
        if ok { "PASS" } else { "FAIL" },
        r.phase,
        r.idx,
        r.accepted,
        r.logs.join("\n")
    );
    let name = if ok { "e134.ok" } else { "e134.fail" };
    let written = create_new(&r.proof.join(name), body.as_bytes()).is_ok();
    info!(
        "REVIEW E134 {} phase={:?} completed={} shots={} {reason}",
        if ok && written { "PASS" } else { "FAIL" },
        r.phase,
        r.idx,
        r.accepted
    );
    world.write_message(if ok && written {
        AppExit::Success
    } else {
        AppExit::error()
    });
}
fn fail(world: &mut World, r: &mut Review, w: Entity, reason: &str) {
    finish(world, r, w, false, reason)
}
fn step(world: &mut World, r: &mut Review) {
    if r.done {
        return;
    }
    r.frame += 1;
    let mut q = world.query_filtered::<(Entity, &Window), With<PrimaryWindow>>();
    let Ok((w, window)) = q.single(world) else {
        return;
    };
    let focused = window.focused;
    if r.start.elapsed().as_secs_f64() > (if r.engine.is_some(){165.}else{MAX_SECONDS})
        || r.age() > (if r.engine.is_some()&&r.phase==Phase::EngineAudition{72.}else{MAX_PHASE_SECONDS})
        || r.frame > 30000
        || r.shot
            .as_ref()
            .is_some_and(|(_, a, s)| *s == ShotStatus::Bad || (*s == ShotStatus::Retry && *a >= 2))
    {
        fail(
            world,
            r,
            w,
            "bounded condition/screenshot timeout or bad image",
        );
        return;
    }
    let ctx = test_world::for_world(world);
    if ctx.mode() != Mode::Review
        || ctx.data_root() != Some(r.profile.as_path())
        || *world.resource::<Role>() != Role::Solo
        || *world.resource::<NetStatus>() != NetStatus::Offline
    {
        fail(
            world,
            r,
            w,
            "not the original isolated Offline Solo profile",
        );
        return;
    }
    if let Some(code) = r.release.take() {
        key(world, w, code, ButtonState::Released);
        return;
    }
    let game = *world.resource::<State<GameState>>().get();
    let mode = *world.resource::<InputMode>();
    if r.phase != Phase::Menu
        && r.phase != Phase::Start
        && (game != GameState::Playing || mode != InputMode::Play)
    {
        fail(world, r, w, "left real playable world");
        return;
    }
    if !focused {
        if r.engine.is_some()&&r.phase==Phase::EngineAudition{hold(world,r,w,&[]);fail(world,r,w,"native audition lost real window focus");}
        return;
    }
    if r.engine.is_some()&&r.phase==Phase::Menu&&!engine_audio::ready(){return;}
    match r.phase {
        Phase::Menu if game == GameState::Menu && mode == InputMode::Menu => {
            let mut q=world.query_filtered::<(Entity,&WidgetKey,&ComputedNode,&InheritedVisibility),Without<InteractionDisabled>>();
            if let Some((e,_,terminal))=crate::review_ui::next_solo_route(q.iter(world).filter(|(_,_,n,v)|n.size().min_element()>1.&&v.get()).map(|(e,k,_,_)|(e,k))) {
                if r.armed != Some(e) {
                    world
                        .resource_mut::<InputFocus>()
                        .set(e, FocusCause::Navigated);
                    r.armed = Some(e);
                    return;
                }
                pulse(world, r, w, KeyCode::Enter);
                r.next(if terminal{Phase::Start}else{Phase::Menu});
            }
        }
        Phase::Start if game == GameState::Playing && mode == InputMode::Play => {
            let Some(v) = world.resource::<IceWorld>().volume() else {
                return;
            };
            if v.profile.seed.0 != SEED {
                fail(world, r, w, "wrong actual Seed42 world");
                return;
            }
            if !world.resource::<Fleet>().all.is_empty() {
                fail(world, r, w, "not a fresh five-purchase fixture");
                return;
            }
            let Some((e, _, _, _)) = camera(world) else {
                return;
            };
            r.camera = Some(e);
            let funded = world.resource::<Ledger>().money;
            let needed: Option<f64> = r.order()
                .iter()
                .map(|&kind| catalog::price(world.resource::<Balancing>(), &item(kind)))
                .sum();
            let Some(mut cost) = needed else {
                fail(world, r, w, "missing real vehicle catalog price");
                return;
            };
            if r.engine.is_some(){
                let Some(price)=catalog::price(world.resource::<Balancing>(),&engine_audio::helper_item())else{fail(world,r,w,"missing real helper catalogue price");return;};
                if price<=0.||!price.is_finite(){fail(world,r,w,"invalid real helper price");return;}
                cost+=price;
            }
            if !cost.is_finite() || cost <= 0. {
                fail(world, r, w, "invalid actual catalog pricing");
                return;
            }
            // Single recorded synthetic budget in marked Review. Every debit is real.
            let grant = (cost + 100. - funded).max(0.);
            world.resource_mut::<Ledger>().money += grant;
            if r.engine.is_some(){r.record(format!("one Review-only budget grant {:.5}; original balance={funded:.5} actual two vehicles + helper catalogue total={cost:.5}",grant));}
            else{r.record(format!("one Review-only budget grant {:.5}; original balance={funded:.5} actual five catalog prices={cost:.5}",grant));}
            r.next(Phase::Place);
        }
        Phase::Place => {
            if let Err(e) = place(world, r) {
                fail(world, r, w, &e)
            }
        }
        Phase::Purchase => {
            let Some((_, _, true, None)) = actor(world) else {
                return;
            };
            if r.age() < 0.45 {
                return;
            }
            let Some(at) = r.desired.take() else { return };
            let item = item(r.kind());
            let Some(price) = catalog::price(world.resource::<Balancing>(), &item) else {
                fail(world, r, w, "price missing");
                return;
            };
            r.price = price;
            r.debit_start = world.resource::<Ledger>().money;
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::Buy { item, at });
            r.next(Phase::Seat);
        }
        Phase::Seat => {
            let Some((pid, pose, ground, seat)) = actor(world) else {
                return;
            };
            let item = item(r.kind());
            if let Some(seat) = seat {
                if Some(seat) == r.current {
                    r.next(Phase::Chase)
                } else {
                    fail(world, r, w, "wrong native E seat")
                }
                return;
            }
            if r.current.is_some() {
                return;
            }
            let Some(receipt) = world
                .resource::<PurchaseFeedback>()
                .0
                .get(&pid)
                .filter(|b| b.kind == PurchaseKind::Buy(item))
            else {
                return;
            };
            if let Some(reason) = &receipt.reason {
                let reason = format!("buy denied: {reason}");
                fail(world, r, w, &reason);
                return;
            }
            let seq = receipt.seq;
            let mut found = world
                .resource::<Fleet>()
                .all
                .values()
                .filter(|v| v.kind == r.kind());
            let Some(v) = found.next().cloned() else {
                return;
            };
            if found.next().is_some() {
                fail(world, r, w, "duplicate bought vehicle");
                return;
            }
            let debit = r.debit_start - world.resource::<Ledger>().money;
            let grid = world.resource::<PlanetGrid>();
            let reach = v.reach_m(pose.pos, grid.radius());
            let cfg = world.resource::<Balancing>();
            if (debit - r.price).abs() > 1e-4
                || !ground
                || v.driver.is_some()
                || v.flying
                || reach > cfg.bewegung.interaktion_m
            {
                fail(world, r, w, "actual debit/parking/grounded reach invalid");
                return;
            }
            // Ordinary E input chooses nearest free vehicle; verify exactly this ID.
            if !terrain_ready(world, &v) {
                return;
            }
            r.current = Some(v.id);
            r.seq = Some(seq);
            r.record(format!(
                "{} authoritative purchase seq={seq} id={:?} debit={debit:.5} reach_m={reach:.4}",
                v.kind.key(),
                v.id
            ));
            if r.engine.is_some(){engine_audio::before_entry(world,r,&v);}
            pulse(world, r, w, KeyCode::KeyE);
        }
        Phase::Chase => {
            let Some(v) = current(world, r) else { return };
            let yes = outside(world, r, &v) && terrain_ready(world, &v);
            if r.stable(yes, 0.35) {
                if r.engine.is_some(){engine_audio::chase_seated(world,r,&v);}
                pulse(world, r, w, KeyCode::KeyC);
                r.next(Phase::Cabin)
            }
        }
        Phase::Cabin => {
            let Some(v) = current(world, r) else { return };
            let c = cabin(world, r, &v);
            let yes = c.as_ref().is_some_and(|c| neutral(c)) && terrain_ready(world, &v);
            if !r.stable(yes, 0.35) {
                return;
            }
            let c = c.unwrap();
            r.record(receipt(&c, r, &v, "native C entered"));
            r.baseline = Some(c);
            if r.engine.is_some(){engine_audio::begin_cabin(world,r,&v);r.next(Phase::EngineAudition);return;}
            world.write_message(MouseMotion {
                delta: Vec2::new(36., 65.),
            });
            r.next(Phase::Look);
        }
        Phase::Look => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            let Some((old_look, old_entity)) = r.baseline.as_ref().map(|b| (b.look, b.entity))
            else {
                return;
            };
            if c.look.dot(old_look) > 0.9997 || c.entity != old_entity {
                return;
            }
            r.mouse_look = true;
            r.record(format!(
                "{} actual mouse look delta_rad={:.4} gauge_projection_count={}",
                v.kind.key(),
                c.look.dot(old_look).clamp(-1., 1.).acos(),
                c.visible_gauges
            ));
            r.drive_start = Some(v.pos);
            let kind = v.kind;
            match kind {
                VehicleKind::Cessna => hold(world, r, w, &[KeyCode::KeyW, KeyCode::KeyR]),
                VehicleKind::Hovercraft | VehicleKind::Raumschiff => {
                    hold(world, r, w, &[KeyCode::KeyW, KeyCode::KeyD]);
                    pulse(world, r, w, KeyCode::Space)
                }
                _ => hold(world, r, w, &[KeyCode::KeyW, KeyCode::KeyD]),
            };
            r.next(Phase::Forward);
        }
        Phase::Forward => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            let start = r.drive_start.unwrap_or(v.pos);
            let moved = v.pos.distance(start) > 1.0 && v.speed > 0.8;
            r.moved |= moved;
            let changed = r.baseline.as_ref().is_some_and(|b| gauge_change(b, &c));
            r.changed_gauge |= changed;
            if !r.steering
                && let Some(base) = r.baseline.as_ref()
                && let (Some(a), Some(b)) = (
                    base.gauges.get("Joint_Control"),
                    c.gauges.get("Joint_Control"),
                )
                && b.ratio.abs() > 0.5
                && angle(a.rotation, b.rotation) > 0.05
                && angle(b.rotation, b.expected) < 0.70
            {
                r.steering = true;
                r.record(format!(
                    "{} native steering articulation confirmed; turn_rad={:.4}, error_rad={:.4}",
                    v.kind.key(),
                    angle(a.rotation, b.rotation),
                    angle(b.rotation, b.expected)
                ));
            }
            r.work |= v.working && v.intent.work;
            if v.kind == VehicleKind::Cessna {
                r.airborne |= v.flying;
                if !v.flying || c.sample.altitude_m.unwrap_or(0.) < 2.0 {
                    return;
                }
                hold(world, r, w, &[KeyCode::KeyW, KeyCode::KeyD]);
            }
            if v.kind != VehicleKind::Cessna && r.steering && r.age() > 0.35 {
                hold(world, r, w, &[KeyCode::KeyW]);
            }
            if matches!(v.kind, VehicleKind::GKlasse | VehicleKind::Unimog) {
                if !c.sample.road.is_some_and(|road| road.gear > 0) {
                    return;
                }
            }
            if matches!(v.kind, VehicleKind::Hovercraft | VehicleKind::Raumschiff) && !r.work {
                return;
            }
            if !r.moved || !r.changed_gauge || !r.steering || c.visible_gauges == 0 || c.covered_gauges != 0 {
                return;
            }
            r.forward = Some(c.clone());
            r.record(receipt(
                &c,
                r,
                &v,
                "native forward motion and gauge response",
            ));
            r.next(Phase::ForwardShot);
        }
        Phase::ForwardShot => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if c.visible_gauges == 0 || c.covered_gauges != 0 {
                return;
            }
            let name = format!("{}-cockpit.png", v.kind.key());
            if !shot(world, r, &name, false) {
                return;
            }
            match v.kind {
                VehicleKind::GKlasse | VehicleKind::Unimog => {
                    hold(world, r, w, &[KeyCode::KeyS]);
                    r.next(Phase::Reverse)
                }
                VehicleKind::Cessna => {
                    hold(world, r, w, &[KeyCode::KeyS, KeyCode::KeyF]);
                    r.next(Phase::Land)
                }
                VehicleKind::Hovercraft => {
                    hold(world, r, w, &[]);
                    pulse(world, r, w, KeyCode::Space);
                    r.next(Phase::Coast)
                }
                VehicleKind::Raumschiff => {
                    hold(world, r, w, &[]);
                    pulse(world, r, w, KeyCode::Space);
                    r.next(Phase::Fly)
                }
            }
        }
        Phase::Reverse => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if v.speed < -0.5 && c.sample.road.is_some_and(|g| g.gear < 0) && c.visible_gauges > 0 && c.covered_gauges == 0 {
                let name = format!("{}-reverse.png", v.kind.key());
                if !shot(world, r, &name, false) {
                    return;
                }
                r.reverse = true;
                r.record(receipt(&c, r, &v, "actual gearbox reverse"));
                hold(world, r, w, &[]);
                r.next(Phase::Coast)
            }
        }
        Phase::Fly => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if !r.ship_gate {
                if v.intent.work || v.working || v.speed.abs() > 0.3 {
                    return;
                }
                pulse(world, r, w, KeyCode::KeyQ);
                r.ship_gate = true;
                return;
            }
            let rise = c
                .sample
                .altitude_m
                .zip(r.forward.as_ref().and_then(|b| b.sample.altitude_m))
                .is_some_and(|(a, b)| a > b + 1.);
            if v.intent.fly && v.flying && rise {
                r.airborne = true;
                r.record(receipt(&c, r, &v, "actual Q hover-to-flight"));
                r.next(Phase::LandShot)
            }
        }
        Phase::Land => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if !v.flying && r.airborne {
                r.saw_landed = true;
                r.record(receipt(&c, r, &v, "actual pilot landing"));
                hold(world, r, w, &[]);
                r.next(Phase::LandShot)
            }
        }
        Phase::LandShot => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if c.visible_gauges == 0 || c.covered_gauges != 0 {
                return;
            }
            let name = if v.kind == VehicleKind::Cessna {
                "cessna-landed.png"
            } else {
                "raumschiff-flight.png"
            };
            if !shot(world, r, name, false) {
                return;
            }
            if v.kind == VehicleKind::Raumschiff {
                pulse(world, r, w, KeyCode::KeyQ);
                r.next(Phase::ReturnHover)
            } else {
                r.next(Phase::Coast)
            }
        }
        Phase::ReturnHover => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if !v.intent.fly && !v.flying && r.airborne {
                r.saw_landed = true;
                r.record(receipt(&c, r, &v, "actual Q flight-to-hover"));
                r.next(Phase::Coast)
            }
        }
        Phase::Coast => {
            let Some(v) = current(world, r) else { return };
            let Some(c) = cabin(world, r, &v) else { return };
            if !r.stable(
                !v.flying && v.speed.abs() < 0.25 && !v.working && !v.intent.work,
                0.2,
            ) {
                return;
            }
            let special = match v.kind {
                VehicleKind::GKlasse | VehicleKind::Unimog => r.reverse,
                VehicleKind::Hovercraft => r.work,
                VehicleKind::Cessna => r.airborne && r.saw_landed,
                VehicleKind::Raumschiff => r.airborne && r.saw_landed && r.work,
            };
            if !special || !r.mouse_look || !r.changed_gauge || !r.moved || !r.steering {
                fail(
                    world,
                    r,
                    w,
                    "incomplete dynamic real gauge/vehicle action evidence",
                );
                return;
            }
            r.record(receipt(
                &c,
                r,
                &v,
                "verified live cockpit before C exterior return",
            ));
            pulse(world, r, w, KeyCode::KeyC);
            r.next(Phase::Outside);
        }
        Phase::Outside => {
            let Some(v) = current(world, r) else { return };
            let yes = outside(world, r, &v) && terrain_ready(world, &v);
            if r.stable(yes, 0.25) {
                let (_, _, p, eye) = camera(world).unwrap();
                r.record(format!(
                    "{} native exterior restored near_m={:.5} chase_distance_m={:.3}",
                    v.kind.key(),
                    p.near,
                    eye.distance(v.pos)
                ));
                if r.idx + 1 == ORDER.len() {
                    r.next(Phase::OutsideShot)
                } else {
                    pulse(world, r, w, KeyCode::KeyE);
                    r.next(Phase::Exit)
                }
            }
        }
        Phase::OutsideShot => {
            let Some(v) = current(world, r) else { return };
            if outside(world, r, &v) && shot(world, r, "", true) {
                pulse(world, r, w, KeyCode::KeyE);
                r.next(Phase::Exit)
            }
        }
        Phase::Exit => {
            let Some(v) = current(world, r) else { return };
            let Some((_, _, true, None)) = actor(world) else {
                return;
            };
            if v.driver.is_some()
                || *world.resource::<CameraMode>() != CameraMode::Walk
                || world.resource::<CockpitView>().active
            {
                return;
            }
            let Some((entity, _, p, _)) = camera(world) else {
                return;
            };
            if Some(entity) != r.camera || (p.near - cockpit::CHASE_NEAR_M).abs() > 1e-5 {
                return;
            }
            r.record(format!(
                "{} native E exit confirmed same camera and Walk near_m={:.5}",
                v.kind.key(),
                p.near
            ));
            r.idx += 1;
            if r.idx == ORDER.len() {
                r.next(Phase::Complete)
            } else {
                r.next(Phase::Place)
            }
        }
        Phase::EngineAudition=>{engine_audio::step(world,r,w);}
        Phase::Complete if r.engine.is_some()=>{let success=engine_audio::complete(r);finish(world,r,w,success,"actual isolated native game engine audition route; sound quality still requires listening");}
        Phase::Complete => {
            let success = r.idx == ORDER.len() && r.accepted == 10 && regular(&r.final_png);
            finish(
                world,
                r,
                w,
                success,
                "all five actual purchase/seat/camera/motion/return/exit routes; image aesthetics remain for human review",
            )
        }
        _ => {}
    }
}
fn frame(world: &mut World) {
    world.resource_scope(|world, mut r: Mut<Review>| step(world, &mut r));
}
pub(super) fn install(app: &mut App, case: &str, png: &Path) -> bool {
    if case != CASE && case!=engine_audio::CASE {
        return false;
    }
    let ctx = test_world::active();
    let audition=case==engine_audio::CASE;
    let eligible = (!audition||engine_audio::eligible(png))&&cfg!(windows)
        && ctx.mode() == Mode::Review
        && ctx.root().is_some()
        && ctx.data_root().is_some_and(plain_dir)
        && png.parent().is_some_and(plain_dir)
        && absent(png);
    if !eligible {
        eprintln!("E134 requires a fresh marked E234 Windows Review profile and local proof path");
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::error());
        });
        return true;
    }
    let proof = png.parent().unwrap().to_path_buf();
    if fs::read_dir(&proof)
        .ok()
        .is_none_or(|mut d| d.next().is_some())
    {
        eprintln!("E134 refuses existing proof output; use fresh dedicated empty proof directory");
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::error());
        });
        return true;
    }
    app.insert_resource(Review {
        profile: ctx.data_root().unwrap().to_path_buf(),
        proof,
        final_png: png.to_owned(),
        phase: Phase::Menu,
        start: Instant::now(),
        since: Instant::now(),
        frame: 0,
        idx: 0,
        held: BTreeSet::new(),
        release: None,
        done: false,
        armed: None,
        current: None,
        desired: None,
        debit_start: 0.,
        price: 0.,
        seq: None,
        camera: None,
        baseline: None,
        drive_start: None,
        forward: None,
        moved: false,
        changed_gauge: false,
        steering: false,
        mouse_look: false,
        reverse: false,
        airborne: false,
        saw_landed: false,
        work: false,
        ship_gate: false,
        shot: None,
        accepted: 0,
        logs: vec![],
        good_since: None,
        engine: audition.then(engine_audio::Audition::default),
    })
    .add_systems(PreUpdate, frame.before(InputSystems));
    true
}
