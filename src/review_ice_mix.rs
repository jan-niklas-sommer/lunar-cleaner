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
    planet::{excavation::VolumeHit, grid::PlanetGrid, ice::IceWorld},
    session::{GameState, Outbox, Players, Role, SimSet, SnapshotEpoch, types::*},
    shop::Inventory,
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::{tangent, travel},
    },
    ui::{hud::ScannerFrame, ice_scanner as scan},
    vehicles::{
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        terrain_contact::{VolumeContact, parking_pose},
    },
};
use bevy::{
    audio::{AudioSink, AudioSinkPlayback, SpatialAudioSink},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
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
    final_png: bool,
    result: bool,
    failed: bool,
}
impl Pair {
    fn transition(&mut self, phase: Phase, now: f64) {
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
        Kind::Host => a == ["--host", "0"],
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
/// Choose the actual car park first. Real E109 support-frame eligibility and
/// a nearby supported continuation, not a fictional flat plane in a crater.
fn parking(world: &World, p: &Plan) -> Option<PlayerPose> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let c = VolumeContact::new(grid, Some(ice))?;
    let spec = c.profile().strata.fahrwerk.vehicle(VehicleKind::GKlasse);
    let u = p.center.any_orthonormal_vector();
    let w = p.center.cross(u);
    for m in [6., 9., 12.] {
        for i in 0..16 {
            let a = i as f64 * std::f64::consts::TAU / 16.;
            let h = u * a.cos() + w * a.sin();
            let d = travel(p.center, h, m, grid.radius());
            let forward = d.cross(h).normalize_or(d.any_orthonormal_vector());
            if parking_pose(&c, spec, d, forward).is_none() {
                continue;
            }
            let ahead = travel(d, forward, 1.8, grid.radius());
            if parking_pose(&c, spec, ahead, forward).is_none() {
                continue;
            }
            let feet_dir = travel(d, -forward, 3.8, grid.radius());
            if feet_dir.distance(p.center) * grid.radius() < 3. {
                continue;
            }
            let feet = feet_dir * c.volume.outer_radius(grid, feet_dir)?;
            let look = tangent(feet_dir, forward)?;
            return Some(PlayerPose { pos: feet, look });
        }
    }
    None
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
    if has_material && has_motor && r.kind != Kind::Rejoin {
        r.overlap_frames += 1;
    }
    if let Some(v) = car(world) {
        r.max_speed = r.max_speed.max(v.speed.abs());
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
fn active_picture(world: &mut World, r: &mut Pair) -> Result<(), String> {
    if r.active_png {
        return Ok(());
    }
    let stem = r
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid review path")?;
    let path = r.path.with_file_name(format!("{stem}-active.png"));
    if path.exists() {
        return Err("active PNG already exists".into());
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
    r.active_png = true;
    Ok(())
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
                && r.max_speed > 0.12;
            if ready {
                let v = world.resource::<IceWorld>().volume().unwrap();
                r.before_m3 = v.removed_m3();
                r.before_earned = world.resource::<Ledger>().earned;
                info!(
                    "ICE_REVIEW_ACTUAL_BEGIN frame={frame} time_s={now:.6} tool={} material={} role=Host actual_partner_motor=true",
                    tool(r.material),
                    r.material.key()
                );
                actual_action(world, r.plan.as_ref().unwrap(), true)?;
                r.transition(Phase::Active, now);
            }
        }
        Phase::Active => {
            let p = r.plan.as_ref().ok_or("missing plan")?.clone();
            if !r.events.is_empty() && r.live_motor && r.live_material && r.scanner {
                active_picture(world, r)?;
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
                    && r.active_png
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
            let near = v.pos.distance(partner.pose.pos) < 23.;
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
            let throttle =
                if near && matches!(r.phase, Phase::Ready | Phase::Active) && v.speed.abs() < 2.4 {
                    0.45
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
                active_picture(world, r)?;
            }
            if r.phase == Phase::Tail && now - r.since >= 1.4 && !r.live_layer_any {
                let good = !r.events.is_empty()
                    && r.duplicate_receipts == 0
                    && r.material_break
                    && r.material_loop
                    && r.overlap_frames > 0
                    && r.max_speed > 0.12
                    && r.active_png;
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
                    return Err("guest mix missing real remote contacts, vehicle/mixer overlap, or stop proof".into());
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
