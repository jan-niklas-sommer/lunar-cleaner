//! E110 isolated real localhost host/guest material+motor+scanner acceptance.
//! No synthetic partner, direct audio requests, fake receipts or currency.
//! Only the initial host test poses and accelerated checked overburden/funding
//! are fixture setup. Every measured tool/vehicle/purchase action is ordinary
//! Outbox input and crosses the existing guest transport.
use super::{Plan, actual_action, candidate, place, prepare, tool};
use crate::{
    audio::{
        ice_layers::{ConfirmedLayerEvents, LayerSet},
        mixer::AudioMeters,
    },
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{registry::ModelReady, transport::VehicleModel},
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        patch::PATCH_M,
        surface_query::outer_radius_world,
        volume_view::{VolumeFieldVisible, VolumeFineVisible, review_volume_surface_ready},
    },
    session::{GameState, Outbox, Players, Role, SimSet, SnapshotEpoch, types::*},
    shop::Inventory,
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::{tangent, travel},
    },
    ui::{hud::ScannerFrame, ice_scanner as scan},
    vehicles::{
        drive::{CockpitView, SmoothFleet},
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        terrain_contact::{VolumeContact, traverse_vehicle_ground, vehicle_parking_pose},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    audio::{AudioSink, AudioSinkPlayback, SpatialAudioSink},
    camera::visibility::{InheritedVisibility, ViewVisibility},
    math::DVec3,
    mesh::VertexAttributeValues,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use std::{collections::BTreeSet, path::PathBuf, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Host,
    Guest,
    Rejoin,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Setup,
    Ready,
    Active,
    Tail,
    WaitDisconnect,
    WaitRejoin,
    RejoinTail,
    Finish,
}
#[derive(Resource)]
struct Pair {
    kind: Kind,
    material: MaterialId,
    phase: Phase,
    boot: Instant,
    since: f64,
    plan: Option<Plan>,
    path: PathBuf,
    before_m3: f64,
    before_earned: f64,
    initial_seq: Option<u64>,
    saw_remote_active: bool,
    sent_buy: bool,
    sent_enter: bool,
    scanner: bool,
    max_speed: f64,
    overlap_frames: u32,
    events: BTreeSet<u64>,
    duplicate_receipts: u32,
    direct_m3: f64,
    material_break: bool,
    material_loop: bool,
    live_material: bool,
    live_motor: bool,
    live_layer_any: bool,
    audio_entities: BTreeSet<Entity>,
    active_png: bool,
    active_pending: bool,
    active_attempts: u8,
    warmup_png: bool,
    pilot: DrivePilot,
    observed_speed: f64,
    view_gate: GuestViewGate,
    final_png: bool,
    result: bool,
    failed: bool,
}
impl Pair {
    fn transition(&mut self, phase: Phase, now: f64) {
        if phase == Phase::Active {
            // Warmup/idle engine frames or speed are never counted as a
            // measured real tool+moving-vehicle overlap.
            self.max_speed = 0.0;
            self.overlap_frames = 0;
        }
        self.phase = phase;
        self.since = now;
    }
}
fn parse(case: &str) -> Option<(Kind, MaterialId)> {
    let (kind, key) = case.strip_prefix("ice-sound:mix-")?.split_once(':')?;
    let kind = match kind {
        "host" => Kind::Host,
        "guest" => Kind::Guest,
        "rejoin" => Kind::Rejoin,
        _ => return None,
    };
    let material = match key {
        "snow" => MaterialId::Snow,
        "glacier" => MaterialId::Glacier,
        "crystal" => MaterialId::Crystal,
        _ => return None,
    };
    Some((kind, material))
}
fn allowed(kind: Kind) -> bool {
    let a = std::env::args()
        .skip(1)
        .filter(|a| a != "--volume")
        .collect::<Vec<_>>();
    match kind {
        Kind::Host => match std::env::var_os("EISPLANET_ICE_REVIEW_SEED_SAVE") {
            None => a == ["--host", "0"],
            Some(path) => {
                let seed = PathBuf::from(path);
                let root = std::env::var_os("EISPLANET_GROVE_PAIR_ROOT").map(PathBuf::from);
                a.len() == 4
                    && a[0] == "--load-save"
                    && a[2] == "--host"
                    && a[3] == "0"
                    && !crate::session::volume_requested()
                    && seed
                        .canonicalize()
                        .ok()
                        .zip(PathBuf::from(&a[1]).canonicalize().ok())
                        .is_some_and(|(x, y)| x == y)
                    && root.and_then(|r| r.join("seed42-empty.eis").canonicalize().ok())
                        == seed.canonicalize().ok()
                    && seed.is_file()
            }
        },
        _ => {
            a.len() == 3
                && a[0] == "--join"
                && a[1]
                    .strip_prefix("127.0.0.1:")
                    .and_then(|p| p.parse::<u16>().ok())
                    .is_some_and(|p| p != 0)
        }
    }
}
pub(super) fn install(app: &mut App, case: &str) {
    let Some((kind, material)) = parse(case) else {
        return;
    };
    let path = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from);
    if !allowed(kind)
        || path
            .as_ref()
            .is_none_or(|p| p.exists() || !p.parent().is_some_and(|d| d.is_dir()))
        || std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() != Ok("6000")
    {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("ICE_MIX_FAILED unsafe or nonfresh localhost review arguments");
            exit.write(AppExit::error());
        });
        return;
    }
    app.insert_resource(Pair {
        kind,
        material,
        phase: Phase::Setup,
        boot: Instant::now(),
        since: 0.,
        plan: None,
        path: path.unwrap(),
        before_m3: 0.,
        before_earned: 0.,
        initial_seq: None,
        saw_remote_active: false,
        sent_buy: false,
        sent_enter: false,
        scanner: false,
        max_speed: 0.,
        overlap_frames: 0,
        events: BTreeSet::new(),
        duplicate_receipts: 0,
        direct_m3: 0.,
        material_break: false,
        material_loop: false,
        live_material: false,
        live_motor: false,
        live_layer_any: false,
        audio_entities: BTreeSet::new(),
        active_png: false,
        active_pending: false,
        active_attempts: 0,
        warmup_png: false,
        pilot: DrivePilot::default(),
        observed_speed: 0.0,
        view_gate: GuestViewGate::default(),
        final_png: false,
        result: false,
        failed: false,
    })
    .add_systems(
        FixedUpdate,
        track
            .in_set(SimSet::Output)
            .after(LayerSet::Feedback)
            .run_if(in_state(GameState::Playing)),
    );
}
fn track(events: Res<ConfirmedLayerEvents>, mut r: ResMut<Pair>) {
    if r.failed {
        return;
    }
    let Some(seq) = events.seq else { return };
    let direct = events
        .contacts
        .iter()
        .filter(|c| c.cause == Cause::Player(PlayerId::HOST) && c.material == r.material)
        .map(|c| c.direct_m3)
        .sum::<f64>();
    if direct > 0. {
        if !r.events.insert(seq) {
            r.duplicate_receipts += 1;
        } else {
            if r.events.len() == 1 {
                info!(
                    "ICE_MIX_RECEIPT kind={:?} seq={seq} material={} direct_m3={direct:.9}",
                    r.kind,
                    r.material.key()
                );
            }
            r.direct_m3 += direct;
        }
    }
}
fn connected(world: &World) -> bool {
    let p = world.resource::<Players>();
    [PlayerId::HOST, PlayerId::GUEST]
        .into_iter()
        .all(|id| p.get(id).is_some_and(|p| p.connected))
}
fn car(world: &World) -> Option<Vehicle> {
    world
        .resource::<Fleet>()
        .all
        .values()
        .find(|v| v.kind == VehicleKind::GKlasse)
        .cloned()
}
fn buy(world: &mut World, category: Category, key: &str, at: DVec3) {
    world.resource_mut::<Outbox>().push(ActionKind::Buy {
        item: ItemKey {
            category,
            key: key.into(),
        },
        at,
    });
}
/// Use the actual tire-shell traversal, same as the normal moving car. This
/// is a read-only route test, not a velocity/position override. A partial
/// path can be used to select a shorter direction, but is never a full lane.
fn corridor(
    contact: &VolumeContact<'_>,
    pos: DVec3,
    forward: DVec3,
    sign: f64,
    metres: f64,
) -> f64 {
    let cfg = &contact.profile().strata.fahrwerk;
    let spec = cfg.vehicle(VehicleKind::GKlasse);
    let Some(up) = pos.try_normalize() else {
        return 0.;
    };
    let Some(heading) = tangent(up, forward) else {
        return 0.;
    };
    let radius = contact.profile().radius_m;
    let (sin, cos) = (sign * metres / radius).sin_cos();
    let wanted = (up * cos + heading * sin).normalize() * pos.length();
    let ahead = (heading * cos - up * sin).normalize();
    let result = traverse_vehicle_ground(
        contact,
        spec,
        VehicleKind::GKlasse,
        0.0,
        pos,
        heading,
        wanted,
        ahead,
        0.3,
        cfg.absinken_m_pro_s,
    );
    if !result.supported {
        return 0.;
    }
    let distance = up.angle_between(result.pos.normalize()) * radius;
    if result.blocked.is_some() {
        (distance - 0.18).max(0.)
    } else {
        distance
    }
}
/// Pick a genuinely supported straight moving lane, not merely two parking
/// samples. Host-only placement is of the initially connected player; the
/// actual vehicle is still bought/entered/moved by the remote guest.
fn parking(world: &World, p: &Plan) -> Option<PlayerPose> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let c = VolumeContact::new(grid, Some(ice))?;
    let u = p.center.any_orthonormal_vector();
    let w = p.center.cross(u);
    for m in [6., 9., 12.] {
        for i in 0..16 {
            let a = i as f64 * std::f64::consts::TAU / 16.;
            let h = u * a.cos() + w * a.sin();
            let d = travel(p.center, h, m, grid.radius());
            let forward = d.cross(h).normalize_or(d.any_orthonormal_vector());
            let Some(pos) = vehicle_parking_pose(&c, VehicleKind::GKlasse, d, forward) else {
                continue;
            };
            // Full lane is longer than the 4.2s measured 1.6m/s drive and
            // includes room for a supported reversal near the initial pose.
            let forward_m = corridor(&c, pos, forward, 1.0, 10.5);
            if forward_m < 10.4 || corridor(&c, pos, forward, -1.0, 3.8) < 3.7 {
                continue;
            }
            let feet_dir = travel(d, -forward, 3.8, grid.radius());
            if feet_dir.distance(p.center) * grid.radius() < 3. {
                continue;
            }
            let feet = feet_dir * c.volume.outer_radius(grid, feet_dir)?;
            let look = tangent(feet_dir, forward)?;
            info!(
                "ICE_MIX_SUPPORTED_LANE planned_forward_m={forward_m:.3} real_tire_traverse=true angle={i} offset_m={m}"
            );
            return Some(PlayerPose { pos: feet, look });
        }
    }
    None
}
#[derive(Default)]
struct DrivePilot {
    sign: f64,
    since: Option<f64>,
    last_moving: f64,
    last_probe: f64,
    reversals: u8,
}
impl DrivePilot {
    fn command(
        &mut self,
        world: &World,
        car: &Vehicle,
        partner: DVec3,
        now: f64,
    ) -> Result<f32, String> {
        let contact = VolumeContact::new(
            world.resource::<PlanetGrid>(),
            Some(world.resource::<IceWorld>()),
        )
        .ok_or("actual guest terrain unavailable")?;
        let started = self.since.is_some();
        if !started {
            let f = corridor(&contact, car.pos, car.forward, 1.0, 10.0);
            let b = corridor(&contact, car.pos, car.forward, -1.0, 10.0);
            if f.max(b) < 8.0 {
                return Err(format!(
                    "actual purchased car has no supported moving corridor: forward={f:.3} reverse={b:.3}"
                ));
            }
            self.sign = if f >= b { 1. } else { -1. };
            self.since = Some(now);
            self.last_moving = now;
            self.last_probe = now;
            info!(
                "ICE_MIX_ACTUAL_LANE forward_m={f:.3} reverse_m={b:.3} selected={} actual_purchase_pose=true",
                self.sign
            );
        }
        if car.speed.abs() > 0.12 {
            self.last_moving = now;
        }
        let stalled = now - self.last_moving > 0.75;
        let outward = car.pos.distance(partner) > 20.0
            && (car.pos - partner).dot(car.forward) * self.sign > 0.0;
        if (stalled || outward) && now - self.last_probe > 0.40 {
            self.last_probe = now;
            let f = corridor(&contact, car.pos, car.forward, self.sign, 3.0);
            let b = corridor(&contact, car.pos, car.forward, -self.sign, 3.0);
            if b >= 2.0 && (stalled || outward || f < 1.4) {
                if self.reversals >= 4 {
                    return Err("bounded real lane reversal attempts exhausted".into());
                }
                self.sign = -self.sign;
                self.reversals += 1;
                self.last_moving = now;
                info!(
                    "ICE_MIX_ACTUAL_LANE_REVERSE count={} signed_direction={} old_clear_m={f:.3} new_clear_m={b:.3} normal_drive_only=true",
                    self.reversals, self.sign
                );
            } else if f < 0.7 && b < 0.7 {
                return Err("actual road lane blocked in both directions".into());
            }
        }
        if car.pos.distance(partner) >= 23.0 {
            return Ok(0.0);
        }
        // Negative throttle is an actual reverse gear request. Never set speed,
        // transform, collision, gear, or support state from this review.
        Ok(if car.speed * self.sign < 1.6 {
            (0.35 * self.sign) as f32
        } else {
            0.0
        })
    }
}
fn scene(world: &World, material: MaterialId) -> Option<(Plan, PlayerPose)> {
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume()?;
    // Search coarse field centers + seven metre offsets; the selected small
    // disc is the same exact E110 validated uniform-cell fixture.
    for h in grid.ids() {
        let d = grid.center(h);
        if !v
            .strata
            .column_at(&v.relief, d)
            .layers()
            .iter()
            .any(|l| l.material == material as u8)
        {
            continue;
        }
        let u = d.any_orthonormal_vector();
        let w = d.cross(u);
        for (x, y) in [
            (0., 0.),
            (2., 0.),
            (-2., 0.),
            (0., 2.),
            (0., -2.),
            (2., 2.),
            (-2., -2.),
        ] {
            let at = travel(travel(d, u, x, grid.radius()), w, y, grid.radius());
            if let Some(p) = candidate(grid, v, at, material) {
                if let Some(g) = parking(world, &p) {
                    return Some((p, g));
                }
            }
        }
    }
    None
}
fn fund(world: &mut World, p: &Plan, need: f64) -> Result<(), String> {
    // At most three independent actual cleared discs; no wallet overrides.
    let mut used: Vec<DVec3> = vec![p.center];
    for _ in 0..3 {
        if world.resource::<Ledger>().money >= need {
            return Ok(());
        }
        let (dir, heat) = {
            let grid = world.resource::<PlanetGrid>();
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("missing fund volume")?;
            let dir = grid
                .ids()
                .filter_map(|h| {
                    let d = grid.center(h);
                    if used.iter().any(|u| u.distance(d) * grid.radius() < 30.)
                        || d.distance(v.relief.start_direction()) * grid.radius() < 120.
                    {
                        return None;
                    }
                    let c = v.strata.column_at(&v.relief, d);
                    let estimate = c
                        .layers()
                        .iter()
                        .map(|l| {
                            let m = MaterialId::try_from(l.material).expect("generated material");
                            f64::from(l.depth_mm) * v.profile.material(m).erloes_pro_m3
                        })
                        .sum::<f64>();
                    Some((estimate, d))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .ok_or("missing real funding deposit")?
                .1;
            let unit = MaterialId::ALL
                .into_iter()
                .map(|m| {
                    let s = v.profile.material(m);
                    s.waerme_pro_m3 / s.efficiency(ToolFamily::Plasma)
                })
                .fold(0., f64::max);
            let budget = std::f64::consts::PI
                * 5.0_f64.powi(2)
                * v.profile.strata.verteilung.max_saeule_m
                * unit
                * 1.35
                * MICRO_HEAT_PER_UNIT as f64;
            if !budget.is_finite() || budget >= u64::MAX as f64 {
                return Err("fund heat out of bounds".into());
            }
            (
                dir,
                ThermalHit {
                    family: ToolFamily::Plasma,
                    energy_uj: budget.ceil() as u64,
                },
            )
        };
        used.push(dir);
        world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
            let grid=world.resource::<PlanetGrid>();let values=world.resource::<Balancing>();
            let v=ice.volume_mut().ok_or("missing fund volume")?;
            let h=VolumeHit{surface:SurfaceHit{cause:Cause::Dev,shape:HitShape::Disc{center:dir,radius_m:5.},max_area_m2:None,thermal:Some(heat)},thermal:heat};
            let before=ledger.earned;let (report,receipt)=v.process(grid,values,&mut ledger,&[h])?;
            info!("ICE_MIX_FUND accelerated_setup=true deltas={} receipt={:?} earned_delta={:.6} balance={:.6}",report.deltas.len(),receipt.as_ref().map(|r|r.seq),ledger.earned-before,ledger.money);
            if receipt.is_none(){return Err("fund actual receipt missing".to_string())}
            Ok(())
        }))?;
    }
    if world.resource::<Ledger>().money < need {
        return Err("actual funding insufficient".into());
    }
    Ok(())
}
/// A fresh real round has already purchased its starting Atem. The
/// untouched wallet is therefore exactly the amount initialized by
/// LedgerPlugin's setup_ledger, not the pre-purchase balancing.startgeld.
/// Keep all other pristine-world checks and never write money to repair a
/// rejected fixture. The real V4 loader and marked-root guard run separately.
fn check_fixed_seed(world: &World) -> Result<(), String> {
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("fixed E110 seed must be a volume round")?;
    let l = world.resource::<Ledger>();
    let values = world.resource::<Balancing>();
    let starter = values
        .werkzeuge
        .get("atem")
        .ok_or("fixed E110 seed has no configured starter Atem")?;
    let expected_money = (values.wirtschaft.startgeld - starter.preis).max(0.0);
    let starter_only = world.resource::<Inventory>().tools.len() == 1
        && world.resource::<Inventory>().tools.contains("atem");
    let round_seed = world.resource::<crate::session::RoundInfo>().seed;
    let marked_review =
        crate::test_world::for_world(world).mode() == crate::test_world::Mode::Review;
    if !marked_review
        || round_seed != 42
        || v.profile.seed.0 != 42
        || v.accounting.last_seq().is_some()
        || v.removed_m3() != 0.0
        || l.earned != 0.0
        || l.money != expected_money
        || l.completed != 0
        || l.last_bonus.is_some()
        || !starter_only
        || !world.resource::<Fleet>().all.is_empty()
    {
        return Err(format!(
            "fixed E110 seed must be actual unmodified seed42 V4 round: marked_review={marked_review} round_seed={round_seed} profile_seed={} receipt={:?} removed_m3={} earned={} money={} expected_after_starter={} completed={} starter_only={starter_only}",
            v.profile.seed.0,
            v.accounting.last_seq(),
            v.removed_m3(),
            l.earned,
            l.money,
            expected_money,
            l.completed
        ));
    }
    Ok(())
}
fn setup_host(world: &mut World, r: &mut Pair, now: f64) -> Result<(), String> {
    // Guard normal state: only a newly started isolated review Host.
    if !world.resource::<Fleet>().all.is_empty()
        || world
            .resource::<IceWorld>()
            .volume()
            .is_none_or(|v| v.removed_m3() > 0.0)
    {
        return Err("not fresh isolated Host".into());
    }
    if std::env::var_os("EISPLANET_ICE_REVIEW_SEED_SAVE").is_some() {
        check_fixed_seed(world)?;
        info!(
            "ICE_MIX_FIXED_SEED seed=42 loaded_actual_v4=true no_test_money=true actual_start_wallet_after_atem={:.6}",
            world.resource::<Ledger>().money
        );
    }
    let (p, guest) = scene(world, r.material).ok_or("no genuine material/parking pair")?;
    prepare(world, &p)?;
    let needed = {
        let values = world.resource::<Balancing>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        scan::price(v, scan::KEYS[0]).ok_or("missing scanner price")?
            + values.fahrzeuge["g_klasse"].preis
            + values.werkzeuge[tool(r.material)].preis
            + 5.0
    };
    fund(world, &p, needed)?;
    place(world, &p)?;
    // Host-only test placement of the actual connected guest, subsequently
    // replicated through the native transport and corrected by LocalBody.
    let mut players = world.resource_mut::<Players>();
    let g = players.get_mut(PlayerId::GUEST).ok_or("guest vanished")?;
    g.pose = guest;
    g.motion.reset();
    g.vehicle = None;
    g.using_tool = false;
    drop(players);
    let host = world
        .resource::<Players>()
        .get(PlayerId::HOST)
        .ok_or("host vanished")?
        .pose
        .pos;
    buy(world, Category::Ausruestung, scan::KEYS[0], host);
    let k = tool(r.material);
    if k == "atem" {
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::SelectTool(k.into()));
    } else {
        buy(world, Category::Werkzeug, k, host)
    }
    let v = world.resource::<IceWorld>().volume().unwrap();
    info!(
        "ICE_MIX_PREPARED material={} seed={} hex={} host={host:?} guest={:?} real_scanner_and_tool_orders=true",
        r.material.key(),
        v.profile.seed.0,
        p.hex.0,
        guest.pos
    );
    r.plan = Some(p);
    r.transition(Phase::Ready, now);
    Ok(())
}
fn observe(world: &mut World, r: &mut Pair) {
    let mut q = world.query::<(Entity, &Name, Option<&SpatialAudioSink>, Option<&AudioSink>)>();
    let mut has_material = false;
    let mut has_motor = false;
    let mut has_layer = false;
    let bk = format!("break_{}_", r.material.key());
    let lk = format!("contact_{}.", r.material.key());
    for (entity, name, s, f) in q.iter(world) {
        let n = name.as_str();
        let data = s
            .map(|s| (s.volume(), s.position(), s.is_muted() || s.is_paused()))
            .or_else(|| f.map(|s| (s.volume(), s.position(), s.is_muted() || s.is_paused())));
        let Some((gain, pos, paused)) = data else {
            continue;
        };
        if paused || gain.to_linear() <= 0. || pos.as_secs_f64() == 0. {
            continue;
        }
        let layer = n.starts_with("Audio audio/ice_layers/")
            && (n.contains("break_") || n.contains("contact_"));
        let material = layer && (n.contains(&bk) || n.contains(&lk));
        let motor = n.starts_with("Audio audio/engines/road/g_klasse_");
        has_layer |= layer;
        has_material |= material;
        has_motor |= motor;
        if material {
            r.material_break |= n.contains(&bk);
            r.material_loop |= n.contains(&lk);
        }
        if (layer || motor) && r.audio_entities.insert(entity) {
            info!(
                "ICE_MIX_LIVE_SINK kind={:?} {n} gain={:.7} play_position_s={:.5}",
                r.kind,
                gain.to_linear(),
                pos.as_secs_f64()
            );
        }
    }
    r.live_layer_any = has_layer;
    r.live_material = has_material;
    r.live_motor = has_motor;
    r.observed_speed = car(world).map_or(0.0, |v| v.speed.abs());
    if r.phase == Phase::Active {
        r.max_speed = r.max_speed.max(r.observed_speed);
        if has_material && has_motor && r.kind != Kind::Rejoin && r.observed_speed > 0.12 {
            r.overlap_frames += 1;
        }
    }
    if r.kind == Kind::Host && !r.scanner {
        let p = world.resource::<Players>().get(PlayerId::HOST);
        let epoch = world.resource::<SnapshotEpoch>().0;
        let level = scan::level(world.resource::<Inventory>());
        if let Some(read) = p.and_then(|p| {
            world
                .get_resource::<ScannerFrame>()?
                .reading(epoch, &p.tool)
        }) {
            if level >= 2 && read.material == Some(r.material) && read.remaining.is_some() {
                r.scanner = true;
                info!("ICE_MIX_VISIBLE_SCAN level={level} actual_hud_reading={read:?}");
            }
        }
    }
}
// Native review only: a contact receipt and a positive motor speed cannot
// establish that the player actually sees the road, model or valid camera.
// This also catches short real render-startup holes after fixture relocation.
#[derive(Default)]
struct GuestViewGate {
    since: Option<f64>,
    last_log: Option<f64>,
    last_mesh_probe: Option<f64>,
    blocked_frames: u32,
    stable_frames: u8,
    stable_since: Option<f64>,
    last_capture: Option<f64>,
    unready_png: bool,
}
#[derive(Debug)]
#[allow(dead_code)] // epoch/mode/hex diagnostics are emitted through Debug
struct GuestCameraProbe {
    epoch: u64,
    origin: DVec3,
    eye: DVec3,
    local_eye: DVec3,
    vehicle: DVec3,
    shown: DVec3,
    camera_mode: CameraMode,
    speed_m_s: f64,
    distance_m: f64,
    aim_dot: f64,
    physical_clearance_m: Option<f64>,
    camera_hex: HexId,
    vehicle_hex: HexId,
    camera_detail: bool,
    vehicle_detail: bool,
    model_ready: bool,
    visible_mesh: bool,
    projected: bool,
    outside_seat: bool,
}
impl GuestCameraProbe {
    fn ready(&self) -> bool {
        self.scene_ready() && self.speed_m_s.abs() > 0.12
    }
    fn scene_ready(&self) -> bool {
        self.outside_seat
            && self.eye.distance(self.local_eye) < 0.5
            && self.shown.distance(self.vehicle) < 3.0
            && (3.0..=24.0).contains(&self.distance_m)
            && self.aim_dot > 0.8
            && self.physical_clearance_m.is_some_and(|h| h > 0.25)
            && self.camera_detail
            && self.vehicle_detail
            && self.model_ready
            && self.visible_mesh
            && self.projected
    }
}
fn vehicle_mesh_visible(world: &World, root: Entity) -> bool {
    let mut stack = vec![root];
    let mut seen = 0;
    while let Some(entity) = stack.pop() {
        seen += 1;
        if seen > 2048 {
            return false;
        }
        if world.get::<Mesh3d>(entity).is_some()
            && world.get::<ViewVisibility>(entity).is_some_and(|v| v.get())
            && world
                .get::<InheritedVisibility>(entity)
                .is_some_and(|v| v.get())
        {
            return true;
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    false
}
fn guest_camera_probe(world: &mut World) -> Option<GuestCameraProbe> {
    let vehicle = car(world)?;
    let shown = *world.resource::<SmoothFleet>().0.get(&vehicle.id)?;
    let mode = *world.resource::<CameraMode>();
    let origin = world.resource::<WorldOrigin>().0;
    let epoch = world.resource::<SnapshotEpoch>().0;
    let target = shown.pos + shown.pos.normalize() * 1.5;
    let (eye, local_eye, distance_m, aim_dot, projected) = {
        let mut q =
            world.query_filtered::<(&Camera, &Transform, &GlobalTransform), With<MainCamera>>();
        let (camera, local, global) = q.single(world).ok()?;
        let eye = origin + global.translation().as_dvec3();
        let local_eye = origin + local.translation.as_dvec3();
        let offset = target - eye;
        let distance_m = offset.length();
        let aim_dot = (global.rotation().as_dquat() * -DVec3::Z).dot(offset.normalize_or_zero());
        let projected = camera.logical_viewport_size().is_some_and(|size| {
            camera
                .world_to_viewport(global, (target - origin).as_vec3())
                .is_ok_and(|p| {
                    p.is_finite()
                        && p.x >= size.x * 0.03
                        && p.x <= size.x * 0.97
                        && p.y >= size.y * 0.03
                        && p.y <= size.y * 0.97
                })
        });
        (eye, local_eye, distance_m, aim_dot, projected)
    };
    if !eye.is_finite() || eye.length_squared() <= 0.0 || !local_eye.is_finite() {
        return None;
    }
    let (camera_hex, vehicle_hex, physical_clearance_m) = {
        let grid = world.resource::<PlanetGrid>();
        let surface = outer_radius_world(grid, Some(world.resource::<IceWorld>()), eye);
        (
            grid.hex_at(eye),
            grid.hex_at(shown.pos),
            surface.map(|r| eye.length() - r),
        )
    };
    let model = {
        let mut q = world.query_filtered::<(Entity, &VehicleModel, Option<&InheritedVisibility>), With<ModelReady>>();
        q.iter(world)
            .find_map(|(e, m, vis)| (m.0 == vehicle.id && vis.is_none_or(|v| v.get())).then_some(e))
    };
    let visible_mesh = model.is_some_and(|entity| vehicle_mesh_visible(world, entity));
    let outside_seat = vehicle.driver == Some(Driver::Player(PlayerId::GUEST))
        && world
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .is_some_and(|p| p.vehicle == Some(vehicle.id))
        && mode == CameraMode::Vehicle(vehicle.id)
        && !world.resource::<CockpitView>().active;
    Some(GuestCameraProbe {
        epoch,
        origin,
        eye,
        local_eye,
        vehicle: vehicle.pos,
        shown: shown.pos,
        camera_mode: mode,
        speed_m_s: vehicle.speed,
        distance_m,
        aim_dot,
        physical_clearance_m,
        camera_hex,
        vehicle_hex,
        camera_detail: review_volume_surface_ready(world, camera_hex),
        vehicle_detail: review_volume_surface_ready(world, vehicle_hex),
        model_ready: model.is_some(),
        visible_mesh,
        projected,
        outside_seat,
    })
}
/// A radial ray against the actual, visible mesh submitted by E99. Cull back
/// faces like the surface material and use the mesh's propagated transform,
/// not a generated/expected height. Only the field and the exact local patch
/// (plus shared-boundary neighbors) are considered; cap diagnostic work.
fn front_hit_distance(from: DVec3, dir: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det <= 1e-12 {
        return None;
    }
    let off = from - a;
    let u = off.dot(p) / det;
    let q = off.cross(e1);
    let v = dir.dot(q) / det;
    let t = e2.dot(q) / det;
    ((-1e-7..=1.0 + 1e-7).contains(&u)
        && v >= -1e-7
        && u + v <= 1.0 + 1e-7
        && t.is_finite()
        && t > 1e-6
        && t <= 200.0)
        .then_some(t)
}
#[derive(Debug, Default)]
struct PublishedEyeSurface {
    clearance_m: Option<f64>,
    visible_meshes: usize,
    triangles: usize,
    anchor_error_m: f64,
    exhausted: bool,
}
fn published_eye_surface(world: &mut World, probe: &GuestCameraProbe) -> PublishedEyeSurface {
    let up = probe.eye.normalize();
    let local = world
        .resource::<PlanetGrid>()
        .to_local(probe.camera_hex, up)
        / PATCH_M;
    let x = local.x.floor();
    let y = local.y.floor();
    let near = |value: f64, index: f64, coord: i16| {
        let coord = f64::from(coord);
        coord == index
            || (value - index < 1e-4 && coord == index - 1.0)
            || (index + 1.0 - value < 1e-4 && coord == index + 1.0)
    };
    let mut out = PublishedEyeSurface::default();
    let visible = {
        let mut q = world.query::<(
            &Mesh3d,
            &GlobalTransform,
            &Visibility,
            Option<&InheritedVisibility>,
            Option<&VolumeFieldVisible>,
            Option<&VolumeFineVisible>,
            Option<&AbsolutePosition>,
        )>();
        q.iter(world)
            .filter_map(|(mesh, transform, vis, inherited, field, patch, anchor)| {
                let relevant = field.is_some_and(|f| f.hex == probe.camera_hex)
                    || patch.is_some_and(|p| {
                        p.key.hex == probe.camera_hex
                            && near(local.x, x, p.key.x)
                            && near(local.y, y, p.key.y)
                    });
                if !relevant || *vis == Visibility::Hidden || inherited.is_some_and(|v| !v.get()) {
                    return None;
                }
                if let Some(anchor) = anchor {
                    out.anchor_error_m = out.anchor_error_m.max(
                        (probe.origin + transform.translation().as_dvec3() - anchor.0).length(),
                    );
                }
                Some((mesh.0.clone(), *transform))
            })
            .collect::<Vec<_>>()
    };
    out.visible_meshes = visible.len();
    let from = probe.eye - probe.origin + up * 100.0;
    let dir = -up;
    let assets = world.resource::<Assets<Mesh>>();
    let mut first = f64::INFINITY;
    const MAX_TRIANGLES: usize = 250_000;
    for (id, transform) in visible {
        let Some(mesh) = assets.get(&id) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let ids = mesh.indices().map_or_else(
            || (0..positions.len()).collect::<Vec<_>>(),
            |i| i.iter().collect(),
        );
        if out.triangles + ids.len() / 3 > MAX_TRIANGLES {
            out.exhausted = true;
            return out;
        }
        let affine = transform.affine();
        let point = |i: usize| {
            affine
                .transform_point3(Vec3::from_array(positions[i]))
                .as_dvec3()
        };
        for tri in ids.chunks_exact(3) {
            out.triangles += 1;
            if tri.iter().any(|&i| i >= positions.len()) {
                out.exhausted = true;
                return out;
            }
            if let Some(t) =
                front_hit_distance(from, dir, point(tri[0]), point(tri[1]), point(tri[2]))
            {
                first = first.min(t);
            }
        }
    }
    if first.is_finite() {
        out.clearance_m = Some(first - 100.0);
    }
    out
}
fn picture_path(r: &Pair, suffix: &str) -> Result<PathBuf, String> {
    let stem = r
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid review path")?;
    Ok(r.path.with_file_name(format!("{stem}-{suffix}.png")))
}
// Fixture-specific lower side strips deliberately exclude the HUD, toast and
// central vehicle. Previously captured bright snow/crystal AND dark glacier
// terrain have contiguous gray/blue ground; navy/starfield-only views do not.
// This is only a conservative review guard, never a game shader/color rule or
// a substitute for inspecting the accepted actual PNG.
fn ground_pixel_coverage(
    w: u32,
    h: u32,
    mut sample: impl FnMut(u32, u32) -> [u8; 3],
) -> (f64, f64) {
    if w < 320 || h < 180 {
        return (0., 0.);
    }
    let mut total = [0u32; 2];
    let mut ground = [0u32; 2];
    for (i, (a, b)) in [(32, 45), (55, 68)].into_iter().enumerate() {
        for y in (h * 56 / 100..h * 79 / 100).step_by(4) {
            for x in (w * a / 100..w * b / 100).step_by(4) {
                let [r, g, b] = sample(x, y);
                total[i] += 1;
                if r >= 21 && g >= 31 && b.saturating_sub(r) <= 28 && b.saturating_sub(g) <= 21 {
                    ground[i] += 1;
                }
            }
        }
    }
    (
        ground[0] as f64 / total[0].max(1) as f64,
        ground[1] as f64 / total[1].max(1) as f64,
    )
}
fn active_picture(world: &mut World, r: &mut Pair, now: f64, frame: u32) -> Result<(), String> {
    capture_picture(world, r, now, frame, false)
}
fn capture_picture(
    world: &mut World,
    r: &mut Pair,
    now: f64,
    frame: u32,
    warmup: bool,
) -> Result<(), String> {
    if (if warmup { r.warmup_png } else { r.active_png }) || r.active_pending {
        return Ok(());
    }
    if r.kind == Kind::Guest {
        let since = *r.view_gate.since.get_or_insert(now);
        let probe = guest_camera_probe(world);
        let basic = probe
            .as_ref()
            .is_some_and(|p| if warmup { p.scene_ready() } else { p.ready() });
        let report_due = r.view_gate.last_log.is_none_or(|t| now - t >= 0.5);
        // Do not repeatedly walk actual triangles for every unready/audio
        // frame. On first attempt and recovery, use bounded actual mesh data.
        if basic {
            r.view_gate.stable_frames = r.view_gate.stable_frames.saturating_add(1);
            r.view_gate.stable_since.get_or_insert(now);
        } else {
            r.view_gate.stable_frames = 0;
            r.view_gate.stable_since = None;
        }
        let mesh_due = r.view_gate.last_mesh_probe.is_none_or(|t| now - t >= 0.15);
        let inspect_mesh = report_due || (r.view_gate.stable_frames >= 3 && mesh_due);
        let rendered = if inspect_mesh {
            r.view_gate.last_mesh_probe = Some(now);
            probe.as_ref().map(|p| published_eye_surface(world, p))
        } else {
            None
        };
        let visible_surface = rendered.as_ref().is_some_and(|m| {
            !m.exhausted && m.anchor_error_m < 0.05 && m.clearance_m.is_some_and(|h| h > 0.05)
        });
        // CPU visibility/geometry readiness is NOT a submitted GPU frame.
        // An actual 0.1515s-ready run still produced a uniform navy viewport.
        // Require sustained geometry readiness before checking actual world pixels.
        let settled = r.view_gate.stable_frames >= 12
            && r.view_gate
                .stable_since
                .is_some_and(|start| now - start >= 0.8);
        let ready = basic && settled && visible_surface;
        let visual_failure = !basic || (inspect_mesh && !visible_surface);
        if !ready {
            r.view_gate.blocked_frames += 1;
            if visual_failure {
                r.view_gate.stable_frames = 0;
                r.view_gate.stable_since = None;
            }
            if report_due {
                r.view_gate.last_log = Some(now);
                info!(
                    "ICE_MIX_CAMERA_WAIT warmup={warmup} frame={frame} wait_s={:.4} blocked_frames={} stable_frames={} probe={probe:?} published_eye_surface={rendered:?}",
                    now - since,
                    r.view_gate.blocked_frames,
                    r.view_gate.stable_frames
                );
            }
            if visual_failure && !r.view_gate.unready_png {
                let path = picture_path(
                    r,
                    if warmup {
                        "warmup-unready"
                    } else {
                        "active-unready"
                    },
                )?;
                if path.exists() {
                    return Err("unready diagnostic PNG already exists".into());
                }
                world
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
                r.view_gate.unready_png = true;
            }
            return Ok(());
        }
        info!(
            "ICE_MIX_CAMERA_READY warmup={warmup} frame={frame} wait_s={:.4} blocked_frames={} stable_frames={} probe={probe:?} published_eye_surface={rendered:?}",
            now - since,
            r.view_gate.blocked_frames,
            r.view_gate.stable_frames
        );
    }
    if r.kind == Kind::Guest {
        if warmup && r.active_attempts >= 5 {
            return Err(
                "five actual stationary render attempts never showed valid world pixels".into(),
            );
        }
        if r.active_attempts >= 5
            || r.view_gate
                .last_capture
                .is_some_and(|time| now - time < 0.6)
        {
            return Ok(());
        }
        r.active_attempts += 1;
        let attempt = r.active_attempts;
        r.active_pending = true;
        r.view_gate.last_capture = Some(now);
        let label = if warmup { "warmup" } else { "active" };
        let accepted = picture_path(r, label)?;
        let rejected = picture_path(r, &format!("{label}-rejected-{attempt}"))?;
        if accepted.exists() || rejected.exists() {
            return Err("active screenshot path already exists".into());
        }
        // Check the actual renderer result, not a model handle or synthetic
        // image. Each failed screenshot remains as a diagnostic; subsequent
        // attempts use new real frames only while material+motor overlap.
        world.spawn(Screenshot::primary_window()).observe(
            move |shot: On<ScreenshotCaptured>, mut pair: ResMut<Pair>, fleet:Res<Fleet>, mut exit: MessageWriter<AppExit>| {
                pair.active_pending = false;
                let Ok(dynamic) = shot.image.clone().try_into_dynamic() else {
                    error!("ICE_MIX_FAILED cannot decode actual active screenshot");
                    exit.write(AppExit::error());
                    pair.failed = true;
                    return;
                };
                let rgb = dynamic.to_rgb8();
                let (w,h) = rgb.dimensions();
                let (left,right) = ground_pixel_coverage(w,h,|x,y| rgb.get_pixel(x,y).0);
                let visible = left >= 0.35 && right >= 0.35;
                let moving=fleet.all.values().any(|v|v.kind==VehicleKind::GKlasse && v.driver==Some(Driver::Player(PlayerId::GUEST)) && v.speed.abs()>0.12);
                let overlap = pair.phase == Phase::Active && pair.live_material && pair.live_motor && moving;
                let pass = visible && if warmup {pair.phase==Phase::Ready && !moving}else{overlap};
                let path = if pass { &accepted } else { &rejected };
                if path.exists() || rgb.save(path).is_err() {
                    pair.failed = true;
                    error!("ICE_MIX_FAILED actual overlap screenshot could not be written");
                    exit.write(AppExit::error());
                    return;
                }
                info!("ICE_MIX_RENDERED_FRAME kind=Guest warmup={warmup} moving={moving} request_frame={frame} attempt={attempt} left_ground={left:.4} right_ground={right:.4} actual_overlap={overlap} accepted={pass}");
                if warmup && pass {
                    pair.warmup_png=true;
                    pair.active_attempts=0;
                    pair.view_gate=GuestViewGate::default();
                } else if !warmup {pair.active_png=pass;}
            });
        return Ok(());
    }
    let path = picture_path(r, "active")?;
    if path.exists() {
        return Err("active PNG already exists".into());
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
    r.active_png = true;
    Ok(())
}
fn active_picture_written(r: &Pair) -> bool {
    r.active_png
        && picture_path(r, "active")
            .ok()
            .and_then(|p| p.metadata().ok())
            .is_some_and(|m| m.len() > 1024)
}
fn finish(world: &mut World, r: &mut Pair, now: f64) {
    if !r.final_png {
        if r.path.exists() {
            r.failed = true;
            error!("ICE_MIX_FAILED final PNG already exists");
            world.write_message(AppExit::error());
            return;
        }
        world
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(r.path.clone()));
        r.final_png = true;
        r.transition(Phase::Finish, now);
    } else if r.path.metadata().is_ok_and(|m| m.len() > 1024) {
        info!(
            "ICE_MIX_NATIVE_COMPLETE kind={:?} material={} path_bytes={}",
            r.kind,
            r.material.key(),
            r.path.metadata().unwrap().len()
        );
        world.write_message(AppExit::Success);
    } else if now - r.since > 5.0 {
        r.failed = true;
        error!("ICE_MIX_FAILED final PNG timeout");
        world.write_message(AppExit::error());
    }
}
fn host(world: &mut World, r: &mut Pair, now: f64, frame: u32) -> Result<(), String> {
    match r.phase {
        Phase::Setup => {
            if connected(world) {
                setup_host(world, r, now)?;
            }
        }
        Phase::Ready => {
            let p = world
                .resource::<Players>()
                .get(PlayerId::HOST)
                .ok_or("host missing")?;
            let ready = connected(world)
                && p.tool == tool(r.material)
                && scan::level(world.resource::<Inventory>()) >= 2
                && r.scanner
                && car(world).is_some_and(|v| v.driver == Some(Driver::Player(PlayerId::GUEST)))
                && r.live_motor
                && r.observed_speed > 0.45;
            // Guest sends actual driving input only AFTER stationary renderer
            // readiness. Start during CURRENT motion, never historical warmup.
            if ready {
                let v = world.resource::<IceWorld>().volume().unwrap();
                r.before_m3 = v.removed_m3();
                r.before_earned = world.resource::<Ledger>().earned;
                info!(
                    "ICE_REVIEW_ACTUAL_BEGIN frame={frame} time_s={now:.6} tool={} material={} role=Host actual_partner_motor=true actual_current_speed={:.3}",
                    tool(r.material),
                    r.material.key(),
                    r.observed_speed
                );
                actual_action(world, r.plan.as_ref().unwrap(), true)?;
                r.transition(Phase::Active, now);
            }
        }
        Phase::Active => {
            let p = r.plan.as_ref().ok_or("missing plan")?.clone();
            if !r.events.is_empty()
                && r.live_motor
                && r.live_material
                && r.scanner
                && r.observed_speed > 0.12
            {
                active_picture(world, r, now, frame)?;
            }
            if now - r.since < 4.2 {
                actual_action(world, &p, true)?;
            } else {
                actual_action(world, &p, false)?;
                info!("ICE_REVIEW_ACTUAL_END frame={frame} time_s={now:.6} role=Host");
                r.transition(Phase::Tail, now);
            }
        }
        Phase::Tail => {
            if now - r.since >= 1.15 && !r.live_layer_any {
                let v = world.resource::<IceWorld>().volume().unwrap();
                let delta = v.removed_m3() - r.before_m3;
                let income = world.resource::<Ledger>().earned - r.before_earned;
                let good = r.events.len() > 0
                    && r.duplicate_receipts == 0
                    && r.material_break
                    && r.material_loop
                    && r.overlap_frames > 0
                    && r.max_speed > 0.12
                    && active_picture_written(r)
                    && r.scanner
                    && delta > 0.
                    && income > 0.;
                info!(
                    "ICE_REVIEW_RESULT material={} contacts={} break_sink={} contact_sink={} m3_delta={delta:.9} income_delta={income:.9} overlap_frames={} scanner={} guest_speed={:.3} duplicate_receipts={} stopped=true role=Host",
                    r.material.key(),
                    r.events.len(),
                    r.material_break,
                    r.material_loop,
                    r.overlap_frames,
                    r.scanner,
                    r.max_speed,
                    r.duplicate_receipts
                );
                if !good {
                    return Err(
                        "host mix missing actual layer/engine/scan overlap or receipt/stop proof"
                            .into(),
                    );
                }
                r.initial_seq = v.accounting.last_seq();
                r.result = true;
                info!("ICE_MIX_AUDIO_METERS {:?}", world.resource::<AudioMeters>());
                r.transition(Phase::WaitDisconnect, now);
            }
        }
        Phase::WaitDisconnect => {
            if !connected(world) {
                r.transition(Phase::WaitRejoin, now);
                info!("ICE_MIX_DISCONNECT confirmed_host_waiting=true");
            }
        }
        Phase::WaitRejoin => {
            if connected(world) {
                r.transition(Phase::RejoinTail, now);
                info!("ICE_MIX_REJOIN_HOST connected_again=true");
            } else if !r.live_layer_any && !r.live_motor && now - r.since > 0.7 && !r.sent_enter {
                r.sent_enter = true;
                info!(
                    "ICE_MIX_READY_REJOIN no_stale_layer_or_engine_sink=true receipt={:?}",
                    r.initial_seq
                );
            }
        }
        Phase::RejoinTail => {
            let v = world.resource::<IceWorld>().volume().unwrap();
            if v.accounting.last_seq() != r.initial_seq || r.live_layer_any || r.live_motor {
                return Err("unexpected new mass or lingering sink during idle rejoin".into());
            }
            if !connected(world) && now - r.since > 1.0 {
                info!(
                    "ICE_MIX_REJOIN_HOST_RESULT stable_receipt={:?} no_stale_audio=true second_guest_disconnect=true",
                    r.initial_seq
                );
                finish(world, r, now)
            }
        }
        Phase::Finish => finish(world, r, now),
    }
    Ok(())
}
fn guest(world: &mut World, r: &mut Pair, now: f64, frame: u32) -> Result<(), String> {
    if r.phase == Phase::Finish {
        finish(world, r, now);
        return Ok(());
    }
    if !connected(world) {
        return Ok(());
    }
    let me = world
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .ok_or("guest missing")?
        .clone();
    let partner = world
        .resource::<Players>()
        .get(PlayerId::HOST)
        .ok_or("host missing")?
        .clone();
    let grid = world.resource::<PlanetGrid>();
    let staged = me
        .pose
        .pos
        .normalize()
        .distance(world.resource::<HomeBase>().anchor)
        * grid.radius()
        > 100.
        && me.pose.pos.distance(partner.pose.pos) < 45.0;
    if !staged || scan::level(world.resource::<Inventory>()) < 2 {
        return Ok(());
    }
    if r.phase == Phase::Setup {
        r.before_m3 = world.resource::<IceWorld>().volume().unwrap().removed_m3();
        r.before_earned = world.resource::<Ledger>().earned;
        r.transition(Phase::Ready, now);
        info!("ICE_MIX_GUEST_STAGED replicated_pose=true actual_scan_level=2");
    }
    if !r.sent_buy {
        r.sent_buy = true;
        let d = me.pose.pos.normalize();
        let dest = travel(
            d,
            tangent(d, me.pose.look).unwrap_or(d.any_orthonormal_vector()),
            3.8,
            grid.radius(),
        );
        buy(
            world,
            Category::Fahrzeug,
            "g_klasse",
            dest * me.pose.pos.length(),
        );
        info!("ICE_MIX_GUEST_BUY real_network_outbox=true");
    }
    if let Some(v) = car(world) {
        if v.driver.is_none() && !r.sent_enter {
            r.sent_enter = true;
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::EnterVehicle(v.id));
        }
        if v.driver == Some(Driver::Player(PlayerId::GUEST)) {
            if r.phase == Phase::Ready && !r.warmup_png {
                // No drive before an actual rendered stationary 3D frame.
                capture_picture(world, r, now, frame, true)?;
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::Drive(DriveIntent::default()));
                return Ok(());
            }
            if partner.using_tool && !r.saw_remote_active {
                r.saw_remote_active = true;
                r.transition(Phase::Active, now);
                info!(
                    "ICE_REVIEW_ACTUAL_BEGIN frame={frame} time_s={now:.6} role=Guest remote_host_tool=true material={}",
                    r.material.key()
                );
            }
            if r.phase == Phase::Active && !partner.using_tool {
                r.transition(Phase::Tail, now);
                info!("ICE_REVIEW_ACTUAL_END frame={frame} time_s={now:.6} role=Guest");
            }
            // Short real drive request through normal network Outbox. Idle
            // while out of range; no moving vehicle positions are ever edited.
            let throttle = if matches!(r.phase, Phase::Ready | Phase::Active) {
                r.pilot.command(world, &v, partner.pose.pos, now)?
            } else {
                0.0
            };
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::Drive(DriveIntent {
                    throttle,
                    ..default()
                }));
            if r.phase == Phase::Active && !r.events.is_empty() && r.live_material && r.live_motor {
                active_picture(world, r, now, frame)?;
            }
            if r.phase == Phase::Tail && now - r.since >= 1.4 && !r.live_layer_any {
                let good = !r.events.is_empty()
                    && r.duplicate_receipts == 0
                    && r.material_break
                    && r.material_loop
                    && r.overlap_frames > 0
                    && r.max_speed > 0.12
                    && active_picture_written(r);
                info!(
                    "ICE_REVIEW_RESULT material={} contacts={} break_sink={} contact_sink={} overlap_frames={} guest_speed={:.3} duplicate_receipts={} stopped=true role=Guest remote_direct_m3={:.9}",
                    r.material.key(),
                    r.events.len(),
                    r.material_break,
                    r.material_loop,
                    r.overlap_frames,
                    r.max_speed,
                    r.duplicate_receipts,
                    r.direct_m3
                );
                if !good {
                    return Err("guest mix missing real remote contacts, vehicle/mixer overlap, valid moving camera/ground image, or stop proof".into());
                }
                r.result = true;
                info!("ICE_MIX_AUDIO_METERS {:?}", world.resource::<AudioMeters>());
                finish(world, r, now);
            }
        }
    }
    Ok(())
}
fn rejoin(world: &mut World, r: &mut Pair, now: f64) -> Result<(), String> {
    if r.phase == Phase::Finish {
        finish(world, r, now);
        return Ok(());
    }
    if !connected(world) || world.resource::<IceWorld>().volume().is_none() {
        return Ok(());
    }
    let v = world.resource::<IceWorld>().volume().unwrap();
    if r.phase == Phase::Setup {
        r.initial_seq = v.accounting.last_seq();
        r.before_m3 = v.removed_m3();
        if r.initial_seq.is_none() || scan::level(world.resource::<Inventory>()) < 2 {
            return Err("rejoin lacks actual prior material receipt or scanner".into());
        }
        r.transition(Phase::RejoinTail, now);
        info!(
            "ICE_MIX_REJOIN_GUEST_BASELINE receipt={:?} removed_m3={:.9} scanner=2",
            r.initial_seq, r.before_m3
        );
    }
    if !r.events.is_empty()
        || r.live_layer_any
        || r.live_motor
        || v.accounting.last_seq() != r.initial_seq
        || (v.removed_m3() - r.before_m3).abs() > 1e-8
    {
        return Err("rejoin replayed old layer, engine or direct volume receipt".into());
    }
    if now - r.since > 2.0 {
        info!(
            "ICE_MIX_REJOIN_GUEST_RESULT actual_matching_snapshot=true no_stale_layer_or_engine_sink=true no_history_receipt=true receipt={:?}",
            r.initial_seq
        );
        r.result = true;
        info!("ICE_MIX_AUDIO_METERS {:?}", world.resource::<AudioMeters>());
        finish(world, r, now);
    }
    Ok(())
}
pub(super) fn frame(world: &mut World, frame: u32) {
    let Some(r) = world.get_resource::<Pair>() else {
        return;
    };
    if r.failed {
        return;
    }
    world.resource_scope(|world, mut r: Mut<Pair>| {
        if r.boot.elapsed().as_secs_f64() > 85.0 || frame > 5600 {
            r.failed = true;
            error!(
                "ICE_MIX_FAILED bounded timeout kind={:?} phase={:?}",
                r.kind, r.phase
            );
            world.write_message(AppExit::error());
            return;
        }
        let role = *world.resource::<Role>();
        let expected = if r.kind == Kind::Host {
            Role::Host
        } else {
            Role::Guest
        };
        if frame < 20
            || role != expected
            || *world.resource::<State<GameState>>().get() != GameState::Playing
        {
            return;
        }
        if world.resource::<IceWorld>().volume().is_none() {
            r.failed = true;
            error!("ICE_MIX_FAILED volume world required");
            world.write_message(AppExit::error());
            return;
        }
        if !super::capture_ready() {
            return;
        }
        let now = world.resource::<Time<Real>>().elapsed_secs_f64();
        observe(world, &mut r);
        let result = match r.kind {
            Kind::Host => host(world, &mut r, now, frame),
            Kind::Guest => guest(world, &mut r, now, frame),
            Kind::Rejoin => rejoin(world, &mut r, now),
        };
        if let Err(e) = result {
            r.failed = true;
            error!("ICE_MIX_FAILED kind={:?} phase={:?}: {e}", r.kind, r.phase);
            world.write_message(AppExit::error());
        }
    });
}
#[cfg(test)]
mod camera_readiness_tests {
    use super::*;

    #[test]
    fn actual_marked_seed42_v4_guard_accepts_paid_start_and_rejects_modified_wallet_progress() {
        use crate::{
            economy::ledger::LedgerPlugin, game::round::RoundPlugin, input::Toasts,
            planet::ice::IcePlugin, session::SessionPlugin, shop::ShopPlugin,
            vehicles::fleet::FleetPlugin,
        };
        use bevy::state::app::StatesPlugin;
        let fixture = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            SessionPlugin,
            LedgerPlugin,
            ShopPlugin,
            RoundPlugin,
            FleetPlugin,
            IcePlugin,
        ))
        .init_resource::<Toasts>()
        .insert_resource(fixture.context());
        a.finish();
        a.cleanup();
        let w = a.world_mut();
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let start = values.wirtschaft.startgeld;
        let starter_price = values.werkzeuge["atem"].preis;
        assert!(starter_price > 0.);
        let profile = strata
            .unwrap()
            .freeze(crate::balancing::strata::WorldSeed(42), &values.welt)
            .unwrap();
        crate::session::begin_volume_session(w, Role::Solo, PlayerId::HOST, values, profile)
            .unwrap();
        w.run_schedule(StateTransition);
        // Real production setup_ledger and ShopPlugin, no seeded fake wallet.
        let actual_start = w.resource::<Ledger>().money;
        assert_eq!(actual_start, (start - starter_price).max(0.));
        assert_ne!(actual_start, start);
        assert_eq!(w.resource::<PlanetGrid>().radius(), 2000.);
        assert_eq!(w.resource::<PlanetGrid>().len(), 4842);
        check_fixed_seed(w).unwrap();
        let path = fixture.root.join("seed42-empty.eis");
        crate::save::save(w, &path).expect("actual fresh marked V4 seed");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], crate::save::depth::TEST_SAVE_MAGIC);
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 4);
        let restored = crate::save::load(w, &path).expect("actual validated marked V4 load");
        restored.install(w, Role::Host);
        assert_eq!(*w.resource::<Role>(), Role::Host);
        assert_eq!(w.resource::<Ledger>().money, actual_start);
        check_fixed_seed(w).expect("ordinary marked fixed host seed accepted");
        // Isolated negative probes deliberately change only the checked state.
        // No real review repairs an invalid save or inserts artificial funds.
        w.resource_mut::<Ledger>().money = start;
        assert!(check_fixed_seed(w).is_err());
        w.resource_mut::<Ledger>().money = actual_start;
        w.resource_mut::<Ledger>().earned = 0.01;
        assert!(check_fixed_seed(w).is_err());
        w.resource_mut::<Ledger>().earned = 0.;
        w.resource_mut::<crate::session::RoundInfo>().seed = 41;
        assert!(check_fixed_seed(w).is_err());
        w.resource_mut::<crate::session::RoundInfo>().seed = 42;
        w.resource_mut::<Inventory>()
            .tools
            .insert("feuerzeug".into());
        assert!(check_fixed_seed(w).is_err());
        w.resource_mut::<Inventory>().tools.remove("feuerzeug");
        check_fixed_seed(w).unwrap();
        println!(
            "E110 actual marked seed42 V4 accepted startgeld={start:.6} starter_price={starter_price:.6} real_wallet={actual_start:.6} actual_save_bytes={} actual_host_reload=true changed_wallet_progress_seed_inventory_rejected=true",
            bytes.len()
        );
    }

    #[test]
    fn actual_scene_pixel_guard_rejects_navy_and_accepts_dark_and_bright_terrain() {
        assert_eq!(
            ground_pixel_coverage(1280, 720, |_, _| [11, 19, 39]),
            (0., 0.)
        );
        assert_eq!(
            ground_pixel_coverage(1280, 720, |_, _| [38, 40, 68]),
            (0., 0.)
        );
        assert_eq!(
            ground_pixel_coverage(1280, 720, |_, _| [35, 46, 61]),
            (1., 1.)
        );
        assert_eq!(
            ground_pixel_coverage(1280, 720, |_, _| [205, 214, 223]),
            (1., 1.)
        );
        assert_eq!(
            ground_pixel_coverage(1280, 720, |x, _| if x < 640 {
                [35, 46, 61]
            } else {
                [11, 19, 39]
            }),
            (1., 0.)
        );
    }
    #[test]
    fn active_picture_gate_rejects_missing_ground_stale_camera_model_or_stationary_car() {
        let pos = DVec3::new(0.0, 2000.0, 0.0);
        let mut sample = GuestCameraProbe {
            epoch: 1,
            origin: pos,
            eye: pos + DVec3::new(0.0, 4.0, 9.0),
            local_eye: pos + DVec3::new(0.0, 4.0, 9.0),
            vehicle: pos,
            shown: pos,
            camera_mode: CameraMode::Vehicle(VehicleId(0)),
            speed_m_s: 1.0,
            distance_m: 9.0,
            aim_dot: 0.99,
            physical_clearance_m: Some(4.0),
            camera_hex: HexId(0),
            vehicle_hex: HexId(0),
            camera_detail: true,
            vehicle_detail: true,
            model_ready: true,
            visible_mesh: true,
            projected: true,
            outside_seat: true,
        };
        assert!(sample.ready());
        sample.camera_detail = false;
        assert!(!sample.ready());
        sample.camera_detail = true;
        sample.local_eye += DVec3::X * 100.0;
        assert!(!sample.ready());
        sample.local_eye = sample.eye;
        sample.physical_clearance_m = Some(-0.02);
        assert!(!sample.ready());
        sample.physical_clearance_m = Some(4.0);
        sample.visible_mesh = false;
        assert!(!sample.ready());
        sample.visible_mesh = true;
        sample.projected = false;
        assert!(!sample.ready());
        sample.projected = true;
        sample.speed_m_s = 0.0;
        assert!(!sample.ready());
    }

    #[test]
    fn mesh_ray_detects_camera_inside_actual_published_shell_and_culls_backface() {
        let a = DVec3::new(-1.0, 0.0, -1.0);
        let b = DVec3::new(-1.0, 0.0, 1.0);
        let c = DVec3::new(1.0, 0.0, -1.0);
        let above = DVec3::new(-0.25, 100.6, -0.25);
        let below = DVec3::new(-0.25, 98.0, -0.25);
        let outward = front_hit_distance(above, -DVec3::Y, a, b, c).unwrap();
        let inside = front_hit_distance(below, -DVec3::Y, a, b, c).unwrap();
        assert!((outward - 100.0 - 0.6).abs() < 1e-10);
        assert!((inside - 100.0 + 2.0).abs() < 1e-10);
        assert!(front_hit_distance(above, -DVec3::Y, a, c, b).is_none());
        assert!(front_hit_distance(above + DVec3::X * 10.0, -DVec3::Y, a, b, c).is_none());
    }
}
