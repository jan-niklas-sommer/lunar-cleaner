//! Opt-in E98 native game collision review. Only fixture preparation is
//! accelerated: real checked volume excavation underneath an already placed
//! actor, then ordinary host movement, jump, purchase and game tool actions.
//! The observer reads every actual fixed tick, independent of render FPS.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{
            ContactKind, DepthSurface, RadialSurface, SurfaceHit as Contact, raycast, segment_cast,
            support_radius,
        },
        volume_round::VolumeRound,
    },
    player::{controller::LocalBody, jetpack::Jetpacks},
    projectiles::Projectiles,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch, TickHits,
        TickVolume, types::*,
    },
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::{arc_m, ground_target_world, travel},
    },
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Starter,
    StarterJump,
    Fall,
    Wall,
    Projectile,
    Deck,
}
impl Kind {
    fn parse(case: &str) -> Option<Self> {
        match case {
            "volume:surface:starter" => Some(Self::Starter),
            "volume:surface:starter-jump" => Some(Self::StarterJump),
            "volume:surface:fall" => Some(Self::Fall),
            "volume:surface:wall" => Some(Self::Wall),
            "volume:surface:projectile" => Some(Self::Projectile),
            "volume:surface:deck" => Some(Self::Deck),
            _ => None,
        }
    }
}
const START_R: f64 = 1.35;
const DEEP_R: f64 = 3.45;
#[derive(Clone, Copy, Debug)]
struct Plan {
    center: DVec3,
    heading: DVec3,
    clear_r: f64,
    initial_floor: f64,
    bed: f64,
}
/// Find a real natural deep, relatively level bed below reference radius and
/// a tall actual rim in the desired direction. No depth or profile edits.
fn deep_place(
    grid: &PlanetGrid,
    v: &VolumeRound,
    home: &HomeBase,
    footprint: f64,
) -> Result<Plan, String> {
    let cutoff = v.profile.strata.relief.start_korridor_radius_m
        + v.profile.strata.relief.start_uebergang_m
        + DEEP_R
        + 5.;
    let surface = DepthSurface::new(grid, v);
    for prefer_dry in [true, false] {
        for hex in grid.ids() {
            for x in [0., -13., 13.] {
                for y in [0., -13., 13.] {
                    let center = grid.from_local(hex, DVec2::new(x, y));
                    if center.distance(home.anchor) * grid.radius() < cutoff {
                        continue;
                    }
                    let Some(bed) = v.relief.ground_radius(center) else {
                        continue;
                    };
                    if bed > grid.radius() - 0.35
                        || prefer_dry
                            && bed
                                < v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m + 0.25
                    {
                        continue;
                    }
                    let Ok(col) = v.sample(grid, center) else {
                        continue;
                    };
                    if col.remaining_m < 3.6
                        || col.remaining_m > 8.5
                        || col.normal.dot(center) < 0.98
                    {
                        continue;
                    }
                    let Ok(initial_floor) = support_radius(&surface, center, footprint) else {
                        continue;
                    };
                    let (a, b) = grid.basis(hex);
                    for heading in [a, -a, b, -b] {
                        let heading = heading
                            .reject_from_normalized(center)
                            .normalize_or(center.any_orthonormal_vector());
                        let rim = travel(center, heading, DEEP_R + 0.25, grid.radius());
                        if grid.hex_at(rim) != grid.hex_at(center) {
                            continue;
                        }
                        let Some(outer) = surface.outer_radius_m(rim) else {
                            continue;
                        };
                        if outer < bed + 3.1 {
                            continue;
                        }
                        let mut flat = true;
                        for k in 1..=7 {
                            let d = travel(center, heading, 0.5 * k as f64, grid.radius());
                            let Some(r) = v.relief.ground_radius(d) else {
                                flat = false;
                                break;
                            };
                            if (r - bed).abs() > 0.5 {
                                flat = false;
                                break;
                            }
                        }
                        if flat {
                            return Ok(Plan {
                                center,
                                heading,
                                clear_r: DEEP_R,
                                initial_floor,
                                bed,
                            });
                        }
                    }
                }
            }
        }
    }
    Err("No generated negative-bed deep crater candidate for this seed".into())
}
fn make_plan(world: &World, id: PlayerId, kind: Kind) -> Result<Plan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume world missing")?;
    let footprint = world.resource::<Balancing>().homebase.collision_radius_m;
    let surface = DepthSurface::new(grid, v);
    if matches!(kind, Kind::Fall | Kind::Wall | Kind::Projectile) {
        return deep_place(grid, v, home, footprint);
    }
    let center = if kind == Kind::Deck {
        world
            .resource::<Players>()
            .get(id)
            .ok_or("review player missing")?
            .pose
            .pos
            .normalize()
    } else {
        // Beyond real ramp and still within frozen flattened starter area.
        let distance = (home.spec.deck_length_m * 0.5 + home.spec.ramp_length_m + 5.)
            .min(v.profile.strata.relief.start_korridor_radius_m - START_R - 1.);
        if distance <= home.spec.deck_length_m * 0.5 + home.spec.ramp_length_m + START_R + 1. {
            return Err("starter corridor does not contain review crater outside ramp".into());
        }
        travel(home.anchor, home.forward, distance, grid.radius())
    };
    let initial_floor =
        support_radius(&surface, center, footprint).map_err(|e| format!("{e:?}"))?;
    let bed = v.relief.ground_radius(center).ok_or("starter bed")?;
    let heading = home
        .forward
        .reject_from_normalized(center)
        .normalize_or(center.any_orthonormal_vector());
    Ok(Plan {
        center,
        heading,
        clear_r: START_R,
        initial_floor,
        bed,
    })
}
/// Arbitrarily accelerated setup heat, bounded by the actual frozen maximum
/// column and worst effective material cost. NOT a normal tool-power claim.
fn clear_hit(
    v: &VolumeRound,
    center: DVec3,
    radius: f64,
    id: PlayerId,
) -> Result<VolumeHit, String> {
    let max_effective = MaterialId::ALL
        .into_iter()
        .map(|m| {
            let p = v.profile.material(m);
            p.waerme_pro_m3 / p.efficiency(ToolFamily::Plasma)
        })
        .fold(0., f64::max);
    let heat = 2.
        * std::f64::consts::PI
        * (radius + 0.1).powi(2)
        * v.profile.strata.verteilung.max_saeule_m
        * max_effective
        * MICRO_HEAT_PER_UNIT as f64;
    if !heat.is_finite() || heat <= 0. || heat >= u64::MAX as f64 {
        return Err("setup heat not representable".into());
    }
    let thermal = ThermalHit {
        family: ToolFamily::Plasma,
        energy_uj: heat.ceil() as u64,
    };
    Ok(VolumeHit {
        surface: SurfaceHit {
            cause: Cause::Player(id),
            shape: HitShape::Disc {
                center,
                radius_m: radius,
            },
            max_area_m2: None,
            thermal: Some(thermal),
        },
        thermal,
    })
}

#[derive(Resource)]
struct Fixture {
    kind: Kind,
    plan: Plan,
    born: u32,
    melted: bool,
    action_start: Option<u32>,
    jump_sent: bool,
    shot_requested: bool,
    shop_sent: bool,
    shot_start: Option<u32>,
    release_sent: bool,
    last_summary: u32,
}
#[derive(Resource)]
struct Probe {
    kind: Kind,
    plan: Plan,
    id: PlayerId,
    active: bool,
    initial_foot: f64,
    initial_jump: u32,
    initial_shots: u32,
    ticks: u32,
    airborne_ticks: u32,
    saw_land: bool,
    saw_jump: bool,
    saw_platform: bool,
    saw_bed_ground: bool,
    exited_starter_on_ice: bool,
    after_jump_land: bool,
    max_down_m_s: f64,
    max_foot_gap: f64,
    min_gap: f64,
    min_center_gap: f64,
    max_distance: f64,
    last_distance: f64,
    last_grounded: Option<bool>,
    jumped_from_tick: Option<u32>,
    landing_tick: Option<u32>,
    projectile_flying_peak: usize,
    impact_count: u32,
    expected: Option<Contact>,
    impact_error_m: Option<f64>,
    impact_receipt: bool,
    thrust: bool,
}
impl Probe {
    fn new(
        kind: Kind,
        plan: Plan,
        id: PlayerId,
        p: &crate::session::PlayerState,
        shots: u32,
    ) -> Self {
        Self {
            kind,
            plan,
            id,
            active: false,
            initial_foot: p.pose.pos.length(),
            initial_jump: p.motion.jump_seq,
            initial_shots: shots,
            ticks: 0,
            airborne_ticks: 0,
            saw_land: false,
            saw_jump: false,
            saw_platform: false,
            saw_bed_ground: false,
            exited_starter_on_ice: false,
            after_jump_land: false,
            max_down_m_s: 0.,
            max_foot_gap: 0.,
            min_gap: f64::INFINITY,
            min_center_gap: f64::INFINITY,
            max_distance: 0.,
            last_distance: 0.,
            last_grounded: None,
            jumped_from_tick: None,
            landing_tick: None,
            projectile_flying_peak: 0,
            impact_count: 0,
            expected: None,
            impact_error_m: None,
            impact_receipt: false,
            thrust: false,
        }
    }
}
fn observe(
    probe: Option<ResMut<Probe>>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    home: Res<HomeBase>,
    values: Res<Balancing>,
    players: Res<Players>,
    packs: Res<Jetpacks>,
    projectiles: Res<Projectiles>,
    hits: Res<TickHits>,
    volume_tick: Res<TickVolume>,
) {
    let Some(mut q) = probe else { return };
    if !q.active {
        return;
    }
    let Some(v) = ice.volume() else { return };
    let Some(p) = players.get(q.id) else { return };
    let dir = p.pose.pos.normalize_or(q.plan.center);
    let surface = DepthSurface::new(&grid, v);
    let Some(center_r) = surface.outer_radius_m(dir) else {
        return;
    };
    let Ok(terrain_support) = support_radius(&surface, dir, values.homebase.collision_radius_m)
    else {
        return;
    };
    let feet = p.pose.pos.length();
    let terrain_center_gap = feet - center_r;
    let floor = grid.radius()
        + home.support_floor_on_terrain(
            dir,
            dir,
            feet - grid.radius(),
            terrain_support - grid.radius(),
            terrain_support - grid.radius(),
        );
    let support_gap = feet - floor;
    // At an existing undercut rim a footprint can overlap an adjacent wall;
    // center-solid penetration is never allowed; retain both separate metrics.
    q.ticks += 1;
    q.min_center_gap = q.min_center_gap.min(terrain_center_gap);
    q.min_gap = q.min_gap.min(support_gap);
    q.max_foot_gap = q.max_foot_gap.max(support_gap);
    q.max_down_m_s = q.max_down_m_s.max(-p.motion.vertical_m_s);
    let distance = arc_m(q.plan.center, dir, grid.radius());
    q.last_distance = distance;
    q.max_distance = q.max_distance.max(distance);
    q.thrust |= packs.state(q.id).is_some_and(|s| s.thrust > 0.);
    if p.motion.jump_seq != q.initial_jump {
        if !q.saw_jump {
            q.jumped_from_tick = Some(q.ticks);
        }
        q.saw_jump = true;
    }
    if !p.motion.grounded {
        q.airborne_ticks += 1;
    }
    if p.motion.grounded && q.airborne_ticks > 0 {
        if !q.saw_land {
            q.landing_tick = Some(q.ticks);
        }
        q.saw_land = true;
        if q.saw_jump && q.jumped_from_tick.is_some_and(|t| q.ticks > t + 2) {
            q.after_jump_land = true;
        }
    }
    if p.motion.grounded && support_gap.abs() < 0.03 {
        if floor - terrain_support > 0.20 {
            q.saw_platform = true;
        } else {
            q.saw_bed_ground = true;
        }
    }
    if matches!(q.kind, Kind::Starter | Kind::StarterJump)
        && !q.exited_starter_on_ice
        && p.motion.grounded
        && distance > q.plan.clear_r + values.homebase.collision_radius_m
        && terrain_center_gap >= -0.001
        && terrain_center_gap <= values.homebase.step_height_m
        && v.sample(&grid, dir).is_ok_and(|s| s.remaining_m > 0.0)
    {
        q.exited_starter_on_ice = true;
        info!(
            "REVIEW E98 confirmed starter exit on untouched ice after real travel={distance:.4}m grounded=true jetpack={}",
            q.thrust
        );
    }
    if q.last_grounded != Some(p.motion.grounded) {
        q.last_grounded = Some(p.motion.grounded);
        info!(
            "REVIEW E98 fixed={} grounded={} signed_feet={:.4}m center={:.4}m support={:.4}m initial_drop={:.4}m v={:.3}m/s",
            q.ticks,
            p.motion.grounded,
            feet - grid.radius(),
            center_r - grid.radius(),
            floor - grid.radius(),
            q.initial_foot - feet,
            p.motion.vertical_m_s
        );
    }
    if q.kind == Kind::Projectile {
        q.projectile_flying_peak = q.projectile_flying_peak.max(
            projectiles
                .flying
                .iter()
                .filter(|x| x.owner == q.id)
                .count(),
        );
        if let Some(expected) = q.expected {
            for hit in &hits.0 {
                if hit.cause != Cause::Player(q.id) {
                    continue;
                }
                if let HitShape::Disc { center, .. } = hit.shape {
                    q.impact_count += 1;
                    q.impact_error_m = Some(arc_m(
                        center.normalize_or(expected.direction),
                        expected.direction,
                        grid.radius(),
                    ));
                    q.impact_receipt |= volume_tick.receipt.is_some();
                    info!(
                        "REVIEW E98 actual game disc impact count={} predicted_wall={:?} impact_direction={:?} arc_error_m={:?} receipt={}",
                        q.impact_count, expected.kind, center, q.impact_error_m, q.impact_receipt
                    );
                }
            }
        }
    }
}
pub(super) fn install(app: &mut App, case: &str) {
    if Kind::parse(case).is_some() {
        app.add_systems(
            FixedUpdate,
            observe
                .in_set(SimSet::Output)
                .run_if(in_state(GameState::Playing)),
        );
    }
}
fn snap(world: &mut World, id: PlayerId, pose: PlayerPose) {
    let eye = pose.pos + pose.pos.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        p.pose = pose;
        p.motion = MotionState::default();
        p.using_tool = false;
        p.aim_from = eye;
        p.aim = pose.look;
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(id);
}
fn boot(world: &mut World, id: PlayerId, kind: Kind, frame: u32) -> Result<(), String> {
    let plan = make_plan(world, id, kind)?;
    if kind != Kind::Deck {
        // Original untouched support, before heat beneath the stationary feet.
        let pitch: f64 = if matches!(kind, Kind::Wall | Kind::Projectile) {
            7.
        } else {
            -18.
        };
        let look = plan.heading * pitch.to_radians().cos() + plan.center * pitch.to_radians().sin();
        snap(
            world,
            id,
            PlayerPose {
                pos: plan.center * plan.initial_floor,
                look,
            },
        );
    }
    let p = world
        .resource::<Players>()
        .get(id)
        .ok_or("review actor missing")?;
    let q = Probe::new(kind, plan, id, p, world.resource::<Projectiles>().next);
    let radius = world.resource::<PlanetGrid>().radius();
    info!(
        "REVIEW E98 pre-melt actual feet={:.4}m initial_terrain={:.4}m bed={:.4}m clear_radius={:.2}m case={kind:?}",
        p.pose.pos.length() - radius,
        plan.initial_floor - radius,
        plan.bed - radius,
        plan.clear_r
    );
    world.insert_resource(q);
    world.insert_resource(Fixture {
        kind,
        plan,
        born: frame,
        melted: false,
        action_start: None,
        jump_sent: false,
        shot_requested: false,
        shop_sent: false,
        shot_start: None,
        release_sent: false,
        last_summary: 0,
    });
    Ok(())
}
fn melt(world: &mut World, id: PlayerId, plan: Plan) -> Result<(), String> {
    let hit = clear_hit(
        world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?,
        plan.center,
        plan.clear_r,
        id,
    )?;
    let (report, receipt) = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        world.resource_scope(|world, mut ledger: Mut<Ledger>| {
            ice.volume_mut()
                .ok_or_else(|| "volume missing".to_string())?
                .process(
                    world.resource::<PlanetGrid>(),
                    world.resource::<Balancing>(),
                    &mut ledger,
                    &[hit],
                )
        })
    })?;
    if receipt.is_none() {
        return Err("checked setup melt did not commit".into());
    }
    let v = world.resource::<IceWorld>().volume().unwrap();
    let grid = world.resource::<PlanetGrid>();
    let col = v.sample(grid, plan.center)?;
    if col.remaining_m != 0. {
        return Err("center not actually fully removed".into());
    }
    info!(
        "REVIEW E98 accelerated setup only receipt=true deltas={} removed_total_m3={:.6} actual_center_drop_m={:.4} signed_bed={:.4}",
        report.deltas.len(),
        v.removed_m3(),
        plan.initial_floor - col.outer_radius_m,
        col.outer_radius_m - grid.radius()
    );
    // Important: absolutely no snap, reset_motion or pose edit after this.
    world.resource_mut::<Probe>().active = true;
    Ok(())
}
fn walk(world: &mut World, look: DVec3, forward: f32) {
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            forward,
            look: look.normalize(),
            enabled: true,
            ..default()
        }));
}
fn aim_wall(
    world: &World,
    pose: PlayerPose,
    plan: Plan,
) -> Result<(DVec3, DVec3, Contact), String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume missing")?;
    let dir = pose.pos.normalize();
    let aim = (plan
        .heading
        .reject_from_normalized(dir)
        .normalize_or(dir.any_orthonormal_vector())
        * 0.992
        + dir * 0.126)
        .normalize();
    let from = pose.pos + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let surface = DepthSurface::new(grid, v);
    // Actual oblique, finite game ray and the same finite segment path.
    let hit = raycast(&surface, from, aim, 8.)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no actual wall ray")?;
    let segment = segment_cast(&surface, from, from + aim * 8.)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no finite wall contact")?;
    if hit.kind != ContactKind::Wall
        || segment.kind != ContactKind::Wall
        || hit.point.distance(segment.point) > 1e-5
    {
        return Err(format!(
            "expected actual consistent wall: ray={hit:?} segment={segment:?}"
        ));
    }
    Ok((from, aim, hit))
}
#[derive(Resource)]
struct Failed;
/// Dispatch only from the opt-in review harness, never from ordinary play.
pub(super) fn step(world: &mut World, frame: u32, case: &str) {
    let Some(kind) = Kind::parse(case) else {
        return;
    };
    if frame < 30
        || *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || world.contains_resource::<Failed>()
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    if !world.contains_resource::<Fixture>() {
        if !crate::session::volume_requested() {
            error!("REVIEW E98 requires --solo --volume");
            world.insert_resource(Failed);
            return;
        }
        let seed = std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(42);
        if world.resource::<RoundInfo>().seed != seed {
            if let Err(e) = crate::session::begin_new_solo(world, seed) {
                error!("REVIEW E98 seed error {e}");
                world.insert_resource(Failed);
                return;
            }
        }
        if let Err(e) = boot(world, id, kind, frame) {
            error!("REVIEW E98 boot error {e}");
            world.insert_resource(Failed);
        }
        return;
    }
    let mut f = world.remove_resource::<Fixture>().unwrap();
    let Some(p) = world.resource::<Players>().get(id) else {
        world.insert_resource(f);
        return;
    };
    let pose = p.pose;
    let heading = f
        .plan
        .heading
        .reject_from_normalized(pose.pos.normalize())
        .normalize_or(f.plan.heading);
    let look = (heading
        + pose.pos.normalize()
            * if f.kind == Kind::Projectile {
                0.126
            } else {
                -0.09
            })
    .normalize();
    walk(world, look, 0.);
    if !f.melted && frame >= f.born + 18 {
        if let Err(e) = melt(world, id, f.plan) {
            error!("REVIEW E98 actual melt error {e}");
            world.insert_resource(Failed);
            return;
        }
        f.melted = true;
    }
    let (ticks, landed, air, expected, count, shots) = {
        let q = world.resource::<Probe>();
        (
            q.ticks,
            q.saw_land,
            q.airborne_ticks,
            q.expected,
            q.impact_count,
            world
                .resource::<Projectiles>()
                .next
                .wrapping_sub(q.initial_shots),
        )
    };
    if f.melted && (landed || f.kind == Kind::Deck && ticks >= 12) {
        if f.action_start.is_none() {
            f.action_start = Some(ticks);
        }
        let age = ticks - f.action_start.unwrap_or(ticks);
        match f.kind {
            Kind::Starter | Kind::StarterJump => {
                if age < 42 {
                    walk(world, look, 1.);
                    if f.kind == Kind::StarterJump && age >= 4 && !f.jump_sent {
                        world.resource_mut::<Outbox>().push(ActionKind::Jump);
                        f.jump_sent = true;
                    }
                }
            }
            Kind::Wall => {
                if age < 80 {
                    walk(world, look, 1.);
                    if age >= 45 && !f.jump_sent {
                        let distance = world.resource::<Probe>().last_distance;
                        let speed = world
                            .resource::<Players>()
                            .get(id)
                            .unwrap()
                            .motion
                            .velocity
                            .length();
                        info!(
                            "REVIEW E98 before jump after actual wall walk distance_m={distance:.4} crater_radius_m={:.4} actual_speed_m_s={speed:.4}",
                            f.plan.clear_r
                        );
                        world.resource_mut::<Outbox>().push(ActionKind::Jump);
                        f.jump_sent = true;
                    }
                }
            }
            Kind::Deck => {
                if age < 205 {
                    walk(world, look, 0.85);
                }
            }
            Kind::Fall => {}
            Kind::Projectile => {
                if !f.shop_sent {
                    let price = world.resource::<Balancing>().werkzeuge["plasmapistole"].preis;
                    let mut ledger = world.resource_mut::<Ledger>();
                    if ledger.money < price {
                        // Isolated collision-check fixture funding only, NEVER
                        // falsely present this as melt income or a price change.
                        let fixture_budget = price - ledger.money;
                        ledger.money += fixture_budget;
                        info!(
                            "REVIEW E98 projectile isolated purchase funding={fixture_budget:.2}; no volume/earned credit"
                        );
                    }
                    world.resource_mut::<Outbox>().push(ActionKind::Buy {
                        item: ItemKey {
                            category: Category::Werkzeug,
                            key: "plasmapistole".into(),
                        },
                        at: pose.pos,
                    });
                    f.shop_sent = true;
                } else if age >= 8 && expected.is_none() {
                    match aim_wall(world, pose, f.plan) {
                        Ok((from, aim, hit)) => {
                            let mut q = world.resource_mut::<Probe>();
                            q.expected = Some(hit);
                            info!(
                                "REVIEW E98 ray=finite segment kind={:?} point={:?} dist={:.6}m signed_radius={:.4}m",
                                hit.kind,
                                hit.point,
                                hit.distance_m,
                                hit.point.length() - world.resource::<PlanetGrid>().radius()
                            );
                            world
                                .resource_mut::<Outbox>()
                                .push(ActionKind::SelectTool("plasmapistole".into()));
                            world.resource_mut::<Outbox>().push(ActionKind::UseTool {
                                active: false,
                                from,
                                aim,
                            });
                        }
                        Err(e) => {
                            error!("REVIEW E98 oblique wall setup failed {e}");
                            world.insert_resource(Failed);
                            return;
                        }
                    }
                } else if let Some(hit) = expected {
                    let from = pose.pos
                        + pose.pos.normalize()
                            * world.resource::<Balancing>().bewegung.augenhoehe_m;
                    // Current authoritative eye stays still; exact contact from
                    // the still intact wall before the first shot.
                    let aim = (hit.point - from).normalize();
                    let selected = world
                        .resource::<Players>()
                        .get(id)
                        .is_some_and(|p| p.tool == "plasmapistole");
                    if selected && !f.shot_requested && age >= 16 {
                        let target = ground_target_world(
                            world.resource::<Players>().get(id).unwrap(),
                            world.resource::<Balancing>(),
                            world.resource::<PlanetGrid>(),
                            world.resource::<IceWorld>(),
                        )
                        .map(|t| (t.contact, t.distance_m, t.hit_point));
                        info!("REVIEW E98 actual gameplay aim before shot={target:?}");
                        f.shot_requested = true;
                        f.shot_start = Some(ticks);
                    }
                    let active = f.shot_requested
                        && count == 0
                        && shots == 0
                        && f.shot_start.is_some_and(|t| ticks - t < 5);
                    world
                        .resource_mut::<Outbox>()
                        .push(ActionKind::UseTool { active, from, aim });
                    if !active && f.shot_requested {
                        f.release_sent = true;
                    }
                }
            }
        }
    }
    if frame.saturating_sub(f.last_summary) >= 20 {
        f.last_summary = frame;
        let q = world.resource::<Probe>();
        let removed = world.resource::<IceWorld>().volume().unwrap().removed_m3();
        info!(
            "REVIEW E98 case={:?} frame={frame} active_ticks={ticks} air_ticks={air} landed={} jump={} jump_land={} platform={} terrain={} starter_exit_ice={} min_center_gap={:.6}m min_footprint_gap={:.6}m max_support_gap={:.4}m max_fall_speed={:.3}m/s max_travel={:.3}m thrust={} shot_peak={} impacts={} receipt={} impact_error_m={:?} removed_total_m3={removed:.5}",
            f.kind,
            q.saw_land,
            q.saw_jump,
            q.after_jump_land,
            q.saw_platform,
            q.saw_bed_ground,
            q.exited_starter_on_ice,
            q.min_center_gap,
            q.min_gap,
            q.max_foot_gap,
            q.max_down_m_s,
            q.max_distance,
            q.thrust,
            q.projectile_flying_peak,
            q.impact_count,
            q.impact_receipt,
            q.impact_error_m
        );
    }
    world.insert_resource(f);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, planet::surface_query::SurfaceHit};
    #[test]
    fn actual_checked_crater_replica_oblique_segment_hits_same_wall_without_any_view() {
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("bundled strata")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut host = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let plan = deep_place(&grid, &host, &home, values.homebase.collision_radius_m).unwrap();
        let hit = clear_hit(&host, plan.center, plan.clear_r, PlayerId::HOST).unwrap();
        let mut ledger = Ledger::default();
        let (_, receipt) = host.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(receipt.is_some());
        assert_eq!(host.sample(&grid, plan.center).unwrap().remaining_m, 0.);
        // Independent grid, profile, relief and baseline; use the actual
        // validated atomic replica update path, including complete ledgers.
        let guest_grid = PlanetGrid::new(profile.radius_m, values.welt.hex_ziel_m2);
        let guest_home = HomeBase::preview(&guest_grid, &values.homebase);
        let mut guest = VolumeRound::new(profile, &guest_grid, &guest_home).unwrap();
        let tiles = host
            .excavation
            .depth()
            .changed_keys()
            .map(|k| (k, host.excavation.depth().snapshot_patch(k)))
            .collect::<Vec<_>>();
        let ledgers = host
            .excavation
            .field_ledgers()
            .map(|(h, l)| (h, l.clone()))
            .collect::<Vec<_>>();
        let baseline = guest.strata.baseline(&guest_grid, &guest.relief);
        guest
            .excavation
            .install_replica_update(&guest_grid, &baseline, &guest.rules, &tiles, &ledgers)
            .unwrap();
        let host_surface = DepthSurface::new(&grid, &host);
        let guest_surface = DepthSurface::new(&guest_grid, &guest);
        let support = support_radius(
            &host_surface,
            plan.center,
            values.homebase.collision_radius_m,
        )
        .unwrap();
        let from = plan.center * (support + values.bewegung.augenhoehe_m);
        let aim = (plan.heading * 0.992 + plan.center * 0.126).normalize();
        let end = from + aim * 8.;
        let a: SurfaceHit = raycast(&host_surface, from, aim, 8.).unwrap().unwrap();
        let b = segment_cast(&guest_surface, from, end).unwrap().unwrap();
        assert_eq!(a.kind, ContactKind::Wall);
        assert_eq!(b.kind, ContactKind::Wall);
        assert!(
            a.point.distance(b.point) < 1e-5,
            "actual accepted replica wall: {a:?} {b:?}"
        );
        assert!(a.distance_m > 0. && a.distance_m < 8.);
        let short = from + aim * (a.distance_m * 0.5);
        assert!(
            segment_cast(&guest_surface, from, short).unwrap().is_none(),
            "finite short ray cannot hit wall beyond end"
        );
    }
}

// ---------- opt-in real local Host/Gast delta / same-ray review ----------

#[derive(Clone, Copy, Debug)]
struct PairRay {
    seed: u64,
    seq: u64,
    center: DVec3,
    from: DVec3,
    aim: DVec3,
}
impl PairRay {
    fn encode(self) -> String {
        // Only the canonical INPUT ray and accepted setup receipt identity.
        // Never put the host's calculated wall hit or an invite in this file.
        format!(
            "{} {}\n{:.17e} {:.17e} {:.17e}\n{:.17e} {:.17e} {:.17e}\n{:.17e} {:.17e} {:.17e}\n",
            self.seed,
            self.seq,
            self.center.x,
            self.center.y,
            self.center.z,
            self.from.x,
            self.from.y,
            self.from.z,
            self.aim.x,
            self.aim.y,
            self.aim.z
        )
    }
    fn decode(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let seed = words.next()?.parse().ok()?;
        let seq = words.next()?.parse().ok()?;
        let mut vector = || {
            Some(DVec3::new(
                words.next()?.parse().ok()?,
                words.next()?.parse().ok()?,
                words.next()?.parse().ok()?,
            ))
        };
        let center = vector()?;
        let from = vector()?;
        let aim = vector()?;
        if words.next().is_some()
            || !center.is_finite()
            || !from.is_finite()
            || !aim.is_finite()
            || (center.length() - 1.).abs() > 1e-8
            || (aim.length() - 1.).abs() > 1e-8
            || from.length() <= 0.
            || seq == 0
        {
            return None;
        }
        Some(Self {
            seed,
            seq,
            center,
            from,
            aim,
        })
    }
}
#[derive(Resource, Default)]
struct PairReview {
    complete: bool,
    failed: bool,
}
fn pair_query(world: &World, spec: PairRay) -> Result<Contact, String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("pair volume missing")?;
    let surface = DepthSurface::new(grid, v);
    let r = raycast(&surface, spec.from, spec.aim, 8.)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no accepted wall ray")?;
    let s = segment_cast(&surface, spec.from, spec.from + spec.aim * 8.)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no accepted finite segment")?;
    if r.kind != ContactKind::Wall
        || s.kind != ContactKind::Wall
        || r.point.distance(s.point) >= 1e-5
    {
        return Err(format!("pair wall disagreement: ray={r:?} segment={s:?}"));
    }
    Ok(s)
}
fn pair_log(world: &World, role: Role, spec: PairRay, hit: Contact) {
    let signed = hit.point.length() - world.resource::<PlanetGrid>().radius();
    info!(
        "REVIEW E98 PAIR role={role:?} seed={} seq={} kind={:?} point={:.17e},{:.17e},{:.17e} direction={:.17e},{:.17e},{:.17e} distance_m={:.12} signed_hit_m={signed:.6}",
        spec.seed,
        spec.seq,
        hit.kind,
        hit.point.x,
        hit.point.y,
        hit.point.z,
        hit.direction.x,
        hit.direction.y,
        hit.direction.z,
        hit.distance_m
    );
}
fn host_pair_start(world: &mut World, path: &std::path::Path) -> Result<(), String> {
    let (plan, hit) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("pair volume missing")?;
        let home = world.resource::<HomeBase>();
        let plan = deep_place(
            grid,
            v,
            home,
            world.resource::<Balancing>().homebase.collision_radius_m,
        )?;
        (
            plan,
            clear_hit(v, plan.center, plan.clear_r, PlayerId::HOST)?,
        )
    };
    // These actual checked state changes and accounting are sent over the
    // normal protocol-5 dirty volume update, not by the test file.
    let (_report, receipt) = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        world.resource_scope(|world, mut ledger: Mut<Ledger>| {
            ice.volume_mut()
                .ok_or_else(|| "pair volume missing".to_string())?
                .process(
                    world.resource::<PlanetGrid>(),
                    world.resource::<Balancing>(),
                    &mut ledger,
                    &[hit],
                )
        })
    })?;
    let receipt = receipt.ok_or("pair setup did not commit actual volume receipt")?;
    let (host_pose, guest_pose, spec) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        if v.sample(grid, plan.center)?.remaining_m != 0. {
            return Err("pair center still iced".into());
        }
        let values = world.resource::<Balancing>();
        let surface = DepthSurface::new(grid, v);
        let side = plan
            .heading
            .cross(plan.center)
            .normalize_or(plan.center.any_orthonormal_vector());
        let guest = travel(plan.center, side, 0.9, grid.radius());
        // Genuine initial isolated test positions on the newly exposed
        // physical support, no position changes after the actual test starts.
        let pose_for = |dir: DVec3| -> Result<PlayerPose, String> {
            let radius = support_radius(&surface, dir, values.homebase.collision_radius_m)
                .map_err(|e| format!("{e:?}"))?;
            let heading = plan
                .heading
                .reject_from_normalized(dir)
                .normalize_or(dir.any_orthonormal_vector());
            Ok(PlayerPose {
                pos: dir * radius,
                look: (heading * 0.992 + dir * 0.126).normalize(),
            })
        };
        let host = pose_for(plan.center)?;
        let guest = pose_for(guest)?;
        let from = host.pos + plan.center * values.bewegung.augenhoehe_m;
        (
            host,
            guest,
            PairRay {
                seed: v.profile.seed.0,
                seq: receipt.seq,
                center: plan.center,
                from,
                aim: host.look,
            },
        )
    };

    let eye = world.resource::<Balancing>().bewegung.augenhoehe_m;
    {
        let mut players = world.resource_mut::<Players>();
        for (id, pose) in [(PlayerId::HOST, host_pose), (PlayerId::GUEST, guest_pose)] {
            let p = players.get_mut(id).ok_or("pair actor missing")?;
            p.pose = pose;
            p.motion = MotionState::default();
            p.using_tool = false;
            p.aim_from = pose.pos + pose.pos.normalize() * eye;
            p.aim = pose.look;
        }
    }
    {
        let mut held = world.resource_mut::<crate::player::locomotion::WalkInputs>();
        held.remove(PlayerId::HOST);
        held.remove(PlayerId::GUEST);
    }
    let epoch = world.resource::<SnapshotEpoch>().0;
    world
        .resource_mut::<LocalBody>()
        .review_snap(host_pose, epoch);
    let actual = world
        .resource::<Players>()
        .get(PlayerId::HOST)
        .ok_or("host actor missing after fixture placement")?;
    let actual_eye = actual.pose.pos + actual.pose.pos.normalize() * eye;
    if actual_eye.distance(spec.from) > 1e-8 || actual.aim.distance(spec.aim) > 1e-8 {
        return Err("canonical ray does not originate from the actual host actor".into());
    }
    let computed = pair_query(world, spec)?;
    // No target result or secret; guest consumes the ray inputs ONLY after
    // independently accepting this actual host receipt over the game protocol.
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(spec.encode().as_bytes())
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    info!(
        "REVIEW E98 PAIR host isolated actual preparation receipt={} two grounded actor placements signed={:.4}/{:.4}m",
        receipt.seq,
        host_pose.pos.length() - world.resource::<PlanetGrid>().radius(),
        guest_pose.pos.length() - world.resource::<PlanetGrid>().radius()
    );
    pair_log(world, Role::Host, spec, computed);
    Ok(())
}
/// Called from existing actual local-pair review only with explicit fresh
/// canonical-ray file. It never writes to the user profile or changes protocol.
pub(super) fn pair(world: &mut World, frame: u32, case: &str) -> bool {
    if !matches!(case, "koop-host" | "koop-guest") {
        return false;
    }
    let Some(path) = std::env::var_os("EISPLANET_E98_PAIR_RAY_FILE").map(std::path::PathBuf::from)
    else {
        return false;
    };
    if *world.resource::<State<GameState>>().get() != GameState::Playing {
        return true;
    }
    let role = *world.resource::<Role>();
    if !matches!(role, Role::Host | Role::Guest) {
        return true;
    }
    if !world.contains_resource::<PairReview>() {
        world.init_resource::<PairReview>();
    }
    let id = world.resource::<LocalPlayer>().0;
    if let Some(pose) = world.resource::<Players>().get(id).map(|p| p.pose) {
        // Stationary actual host movement wishes prevent unrelated scripted
        // keyboard walking during this isolated same-ray comparison.
        walk(world, pose.look, 0.);
    }
    if frame < 60
        || world.resource::<PairReview>().complete
        || world.resource::<PairReview>().failed
    {
        return true;
    }
    if role == Role::Host && case == "koop-host" {
        let connected = world
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .is_some_and(|p| p.connected);
        if !connected {
            return true;
        }
        if path.exists() {
            error!("REVIEW E98 PAIR expected a fresh ray input path");
            world.resource_mut::<PairReview>().failed = true;
            return true;
        }
        match host_pair_start(world, &path) {
            Ok(()) => world.resource_mut::<PairReview>().complete = true,
            Err(e) => {
                error!("REVIEW E98 PAIR host failed {e}");
                world.resource_mut::<PairReview>().failed = true;
            }
        }
        return true;
    }
    if role == Role::Guest && case == "koop-guest" {
        let Ok(text) = std::fs::read_to_string(&path) else {
            return true;
        };
        let Some(spec) = PairRay::decode(&text) else {
            return true;
        };
        let ready = world.resource::<IceWorld>().volume().is_some_and(|v| {
            v.profile.seed.0 == spec.seed
                && v.accounting.last_seq().is_some_and(|seq| seq >= spec.seq)
                && v.sample(world.resource::<PlanetGrid>(), spec.center)
                    .is_ok_and(|s| s.remaining_m == 0.)
        });
        if !ready {
            return true;
        } // no fabricated or copied host wall result
        let Some(pose) = world.resource::<Players>().get(id).map(|p| p.pose) else {
            return true;
        };
        if pose.pos.normalize_or(spec.center).distance(spec.center)
            * world.resource::<PlanetGrid>().radius()
            > 1.8
        {
            return true; // wait for actual authoritative placement delta
        }
        match pair_query(world, spec) {
            Ok(hit) => {
                let grid = world.resource::<PlanetGrid>();
                let v = world.resource::<IceWorld>().volume().unwrap();
                let Ok(floor) = support_radius(
                    &DepthSurface::new(grid, v),
                    pose.pos.normalize(),
                    world.resource::<Balancing>().homebase.collision_radius_m,
                ) else {
                    error!("REVIEW E98 PAIR guest actual support query failed");
                    world.resource_mut::<PairReview>().failed = true;
                    return true;
                };
                info!(
                    "REVIEW E98 PAIR guest actual replicated signed_feet={:.6}m support_gap={:.6}m",
                    pose.pos.length() - grid.radius(),
                    pose.pos.length() - floor
                );
                pair_log(world, Role::Guest, spec, hit);
                let epoch = world.resource::<SnapshotEpoch>().0;
                // Render the actual received actor pose, not a local fake pose.
                world.resource_mut::<LocalBody>().review_snap(pose, epoch);
                world.resource_mut::<PairReview>().complete = true;
            }
            Err(e) => {
                error!("REVIEW E98 PAIR guest failed {e}");
                world.resource_mut::<PairReview>().failed = true;
            }
        }
    }
    true
}

#[cfg(test)]
mod pair_input_tests {
    use super::*;
    #[test]
    fn pair_only_transfers_round_trip_exact_ray_inputs() {
        let ray = PairRay {
            seed: 42,
            seq: 7,
            center: DVec3::Y,
            from: DVec3::new(0.125, 1999.734567890123, 0.),
            aim: DVec3::new(0.99, 0.12, 0.04).normalize(),
        };
        let encoded = ray.encode();
        let same = PairRay::decode(&encoded).unwrap();
        assert_eq!(
            (ray.seed, ray.seq, ray.center, ray.from, ray.aim),
            (same.seed, same.seq, same.center, same.from, same.aim)
        );
        assert!(PairRay::decode(&(encoded + "unexpected output")).is_none());
    }
}
