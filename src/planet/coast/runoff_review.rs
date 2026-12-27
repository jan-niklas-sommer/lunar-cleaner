//! Opt-in E108 runoff proof using real generated bed, actual prepared island,
//! one clearly labelled accelerated hot hit via ordinary Tools→Thaw→receipt,
//! and actual E110 confirmation/CoastEffect. No fake particle, mass, receipt
//! or raw depth state. This is not a normal tool output/cadence test.
use super::{CoastSpec, WaterTraversal, water_sample, water_traversal};
use crate::{
    audio::ice_layers::{ConfirmedLayerEvents, LayerSet},
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, support_radius},
        volume_round::VolumeRound,
    },
    player::jetpack::Jetpacks,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, TickHits, TickVolume,
        types::*,
    },
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::travel,
    },
};
use bevy::{math::DVec3, prelude::*};

const EDGE_R: f64 = 0.50;
const EDGE_OFFSET: f64 = 0.56;
const HOT_R: f64 = 0.16;

#[derive(Clone, Copy, Debug)]
struct Target {
    dir: DVec3,
    down: DVec3,
    side: DVec3,
}
fn dry_target(
    grid: &PlanetGrid,
    v: &VolumeRound,
    shore: super::review::Shore,
) -> Result<Target, String> {
    let spec =
        CoastSpec::from_profile(&v.profile, v.relief.start_direction()).ok_or("coast spec")?;
    for i in 1..=48 {
        let d = travel(
            shore.center,
            shore.downhill,
            -0.05 * i as f64,
            grid.radius(),
        );
        let Some(relief) = v.relief.sample(d) else {
            continue;
        };
        let dry_height = relief.ground_radius_m - spec.sea_radius_m;
        // The entire future contact's short downhill strip stays above sea.
        // Leave headroom under the existing +0.55 m dry coast FX band.
        if !(0.30..=0.45).contains(&dry_height) || spec.protected(d) {
            continue;
        }
        let Some(down) = relief.normal.reject_from_normalized(d).try_normalize() else {
            continue;
        };
        let Some(side) = down.cross(d).try_normalize() else {
            continue;
        };
        let mut valid = true;
        for radius in [0.12, 0.28, 0.50] {
            for k in 0..16 {
                let angle = std::f64::consts::TAU * k as f64 / 16.;
                let heading = down * angle.cos() + side * angle.sin();
                let p = travel(d, heading, radius, grid.radius());
                if spec.protected(p)
                    || v.relief
                        .ground_radius(p)
                        .is_none_or(|bed| bed <= spec.sea_radius_m + 0.015)
                {
                    valid = false;
                    break;
                }
            }
            if !valid {
                break;
            }
        }
        let end = travel(d, down, 0.32, grid.radius());
        if valid
            && v.relief
                .ground_radius(end)
                .is_some_and(|bed| bed < relief.ground_radius_m - 0.01)
        {
            return Ok(Target { dir: d, down, side });
        }
    }
    Err("seed has no suitable actual dry coastal slope for runoff test".into())
}

fn heat(v: &VolumeRound, center: DVec3, radius: f64, id: PlayerId) -> Result<VolumeHit, String> {
    let rate = MaterialId::ALL
        .into_iter()
        .map(|m| {
            let p = v.profile.material(m);
            p.waerme_pro_m3 / p.efficiency(ToolFamily::Plasma)
        })
        .fold(0., f64::max);
    let offered = 2.
        * std::f64::consts::PI
        * (radius + 0.1).powi(2)
        * v.profile.strata.verteilung.max_saeule_m
        * rate
        * MICRO_HEAT_PER_UNIT as f64;
    if !offered.is_finite() || offered <= 0. || offered >= u64::MAX as f64 {
        return Err("invalid isolated heat budget".into());
    }
    let thermal = ThermalHit {
        family: ToolFamily::Plasma,
        energy_uj: offered.ceil() as u64,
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
fn prepare(
    v: &VolumeRound,
    grid: &PlanetGrid,
    shore: super::review::Shore,
    d: Target,
    id: PlayerId,
) -> Result<(Vec<VolumeHit>, VolumeHit), String> {
    // One small real wet clearing below the eventual dry run. The two
    // canonical shallow/deep sites remain the same generated shore.
    let wet = travel(shore.center, shore.downhill, 3.0, grid.radius());
    let mut setup = vec![heat(v, wet, 2.60, id)?];
    // Four cardinal discs overlap around a small central retained island.
    // The later hot disc resolves that real island; every representative
    // contact then has a short fully-cleared dry path, not fake runoff.
    for h in [d.down, -d.down, d.side, -d.side] {
        let at = travel(d.dir, h, EDGE_OFFSET, grid.radius());
        setup.push(heat(v, at, EDGE_R, id)?);
    }
    Ok((setup, heat(v, d.dir, HOT_R, id)?))
}

#[derive(Resource)]
struct RunoffReview {
    id: PlayerId,
    target: Target,
    hot: VolumeHit,
    born: u32,
    armed: bool,
    offered: bool,
    setup_removed: f64,
    receipt_seq: Option<u64>,
    confirmed_contacts: usize,
    steam_peak: usize,
    runoff_peak: usize,
    fx_peak: usize,
    water_peak: usize,
    last_summary: u32,
}
#[derive(Resource)]
struct Failed;

pub(super) fn install(app: &mut App) {
    // No additional fixed systems in any ordinary round.
    if std::env::var("EISPLANET_REVIEW_CASE").is_ok_and(|s| s == "volume:coast:runoff")
        && std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
    {
        app.add_systems(
            FixedUpdate,
            offer_once
                .in_set(SimSet::Tools)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            FixedUpdate,
            record_receipt
                .in_set(LayerSet::Feedback)
                .run_if(in_state(GameState::Playing)),
        );
    }
}
fn offer_once(state: Option<ResMut<RunoffReview>>, mut hits: ResMut<TickHits>) {
    let Some(mut q) = state else { return };
    if !q.armed || q.offered {
        return;
    }
    q.offered = true;
    // This is the ordinary host SurfaceHit queue. Thaw, exact depth,
    // economy, authoritative receipt and E110 remain unchanged.
    hits.0.push(q.hot.surface);
    info!(
        "REVIEW E108 runoff single isolated accelerated hot offer through actual TickHits; not normal tool power"
    );
}
fn record_receipt(
    q: Option<ResMut<RunoffReview>>,
    tick: Res<TickVolume>,
    events: Option<Res<ConfirmedLayerEvents>>,
) {
    let Some(mut q) = q else { return };
    if !q.offered {
        return;
    }
    if q.receipt_seq.is_none() {
        if let Some(r) = &tick.receipt {
            if tick.deltas.iter().any(|d| {
                d.cause == Cause::Player(q.id)
                    && MaterialId::ALL.into_iter().any(|m| d.direct_m3(m) > 0.)
            }) {
                q.receipt_seq = Some(r.seq);
                info!(
                    "REVIEW E108 runoff actual checked hot receipt seq={} direct_deltas={}",
                    r.seq,
                    tick.deltas.len()
                );
            }
        }
    }
    if let Some(events) = events {
        if events.seq == q.receipt_seq && q.receipt_seq.is_some() {
            q.confirmed_contacts = q.confirmed_contacts.max(
                events
                    .contacts
                    .iter()
                    .filter(|e| e.cause == Cause::Player(q.id))
                    .count(),
            );
        }
    }
}
fn boot(world: &mut World, id: PlayerId, frame: u32) -> Result<RunoffReview, String> {
    let (shore, target, setup, hot) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?;
        let shore = super::review::find_shore(
            grid,
            v,
            world.resource::<Balancing>().bewegung.augenhoehe_m,
        )?;
        let target = dry_target(grid, v, shore)?;
        let (setup, hot) = prepare(v, grid, shore, target, id)?;
        (shore, target, setup, hot)
    };
    let (report, receipt) = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        world.resource_scope(|world, mut ledger: Mut<Ledger>| {
            ice.volume_mut()
                .ok_or_else(|| "volume missing".to_string())?
                .process(
                    world.resource::<PlanetGrid>(),
                    world.resource::<Balancing>(),
                    &mut ledger,
                    &setup,
                )
        })
    })?;
    if receipt.is_none() {
        return Err("runoff ring setup did not commit actual receipt".into());
    }
    let (pose, removed, shallow, deep, retained_rim, island) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let values = world.resource::<Balancing>();
        let shallow = water_sample(
            &v.profile,
            v.relief.start_direction(),
            shore.wade,
            &v.sample(grid, shore.wade)?,
        )
        .ok_or("actual shallow water missing")?
        .depth_m;
        let deep = water_sample(
            &v.profile,
            v.relief.start_direction(),
            shore.deep,
            &v.sample(grid, shore.deep)?,
        )
        .ok_or("actual deep water missing")?
        .depth_m;
        let retained = v.sample(grid, shore.rim)?.remaining_m;
        let island = v.sample(grid, target.dir)?.remaining_m;
        if retained <= 0. || island <= 0. {
            return Err("actual ring failed to retain central ice/rim".into());
        }
        // Actual actor stands on the upstream prepared disc. Its head
        // looks down across the retained island and short downhill run.
        let pos = travel(target.dir, -target.down, 0.70, grid.radius());
        let floor = support_radius(
            &DepthSurface::new(grid, v),
            pos,
            values.homebase.collision_radius_m,
        )
        .map_err(|e| format!("{e:?}"))?;
        let current = v.sample(grid, pos)?;
        if current.remaining_m != 0. {
            return Err("camera support not cleared".into());
        }
        let eye = pos * (floor + values.bewegung.augenhoehe_m);
        let point = target.dir * (v.relief.ground_radius(target.dir).ok_or("runoff bed")? + 0.03);
        (
            PlayerPose {
                pos: pos * floor,
                look: (point - eye).normalize(),
            },
            v.removed_m3(),
            shallow,
            deep,
            retained,
            island,
        )
    };
    info!(
        "REVIEW E108 coast setup actual receipt=true deltas={} removed={removed:.4}m3 shallow={shallow:.3}m deep={deep:.3}m retained_rim={retained_rim:.3}m center={:?}",
        report.deltas.len(),
        shore.center
    );
    info!(
        "REVIEW E108 runoff real retained island thickness_m={island:.4}; prepared dry ring, no fake mass"
    );
    super::review::configure_light(world, shore, false);
    super::review::snap(world, id, pose.pos, pose.look);
    Ok(RunoffReview {
        id,
        target,
        hot,
        born: frame,
        armed: false,
        offered: false,
        setup_removed: removed,
        receipt_seq: None,
        confirmed_contacts: 0,
        steam_peak: 0,
        runoff_peak: 0,
        fx_peak: 0,
        water_peak: 0,
        last_summary: 0,
    })
}
pub(super) fn step(world: &mut World, frame: u32) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
        || frame < 30
        || world.contains_resource::<Failed>()
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    if !world.contains_resource::<RunoffReview>() {
        if !crate::session::volume_requested() {
            error!("REVIEW E108 runoff requires --solo --volume");
            world.insert_resource(Failed);
            return;
        }
        let seed = std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(42);
        if world.resource::<RoundInfo>().seed != seed {
            if let Err(e) = crate::session::begin_new_solo(world, seed) {
                error!("REVIEW E108 runoff seed failed {e}");
                world.insert_resource(Failed);
                return;
            }
        }
        info!(
            "REVIEW E108 fixed isolated seed={seed}; accelerated setup and separate actual hot FX offer"
        );
        match boot(world, id, frame) {
            Ok(q) => {
                world.insert_resource(q);
            }
            Err(e) => {
                error!("REVIEW E108 runoff setup failed {e}");
                world.insert_resource(Failed);
            }
        }
        return;
    }
    let mut q = world.remove_resource::<RunoffReview>().unwrap();
    let Some(pose) = world.resource::<Players>().get(id).map(|p| p.pose) else {
        world.insert_resource(q);
        return;
    };
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look: pose.look,
            enabled: true,
            ..default()
        }));
    // Enough native frames for first true mesh ownership and E110 epoch
    // baseline. This is one actual hot event, never a loop of fake visuals.
    if frame >= q.born + 60 && !q.offered {
        q.armed = true;
    }
    let (steam_now, runoff_now) =
        world
            .query::<&super::fx::CoastEffect>()
            .iter(world)
            .fold((0usize, 0usize), |(s, r), e| {
                if e.is_steam() { (s + 1, r) } else { (s, r + 1) }
            });
    let water_now = world
        .query_filtered::<Entity, With<super::render::WaterSurface>>()
        .iter(world)
        .count();
    q.steam_peak = q.steam_peak.max(steam_now);
    q.runoff_peak = q.runoff_peak.max(runoff_now);
    q.fx_peak = q.fx_peak.max(steam_now + runoff_now);
    q.water_peak = q.water_peak.max(water_now);
    if frame.saturating_sub(q.last_summary) >= 20 {
        q.last_summary = frame;
        let v = world.resource::<IceWorld>().volume().unwrap();
        let grid = world.resource::<PlanetGrid>();
        let sample = v.sample(grid, q.target.dir).ok();
        let remaining = sample.map(|s| s.remaining_m);
        let grounded = world
            .resource::<Players>()
            .get(id)
            .is_some_and(|p| p.motion.grounded);
        let thrust = world
            .resource::<Jetpacks>()
            .state(id)
            .is_some_and(|p| p.thrust > 0.);
        let col = v.sample(grid, pose.pos.normalize()).ok();
        let state = col
            .map(|s| {
                water_traversal(
                    water_sample(
                        &v.profile,
                        v.relief.start_direction(),
                        pose.pos.normalize(),
                        &s,
                    ),
                    pose.pos.length(),
                    world.resource::<Balancing>().bewegung.augenhoehe_m,
                )
            })
            .unwrap_or(WaterTraversal::Dry);
        info!(
            "REVIEW E108 coast frame={frame} water_mesh_peak={} fx_peak={} steam_peak={} runoff_peak={} water_now={water_now} steam_now={steam_now} runoff_now={runoff_now} grounded_now={grounded} thrust_now={thrust} dry={} new_gameplay_volume={:.6}m3 actual_hot_receipt={:?} confirmed_contacts={} island_remaining_m={remaining:?}",
            q.water_peak,
            q.fx_peak,
            q.steam_peak,
            q.runoff_peak,
            state == WaterTraversal::Dry,
            v.removed_m3() - q.setup_removed,
            q.receipt_seq,
            q.confirmed_contacts
        );
    }
    world.insert_resource(q);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, game::home_base::HomeBase};
    #[test]
    fn actual_checked_ring_hot_contact_has_a_clear_dry_downhill_run() {
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("bundled coast")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let shore =
            super::super::review::find_shore(&grid, &v, values.bewegung.augenhoehe_m).unwrap();
        let target = dry_target(&grid, &v, shore).unwrap();
        let (setup, hot) = prepare(&v, &grid, shore, target, PlayerId::HOST).unwrap();
        let mut ledger = Ledger::default();
        let (_, receipt) = v.process(&grid, &values, &mut ledger, &setup).unwrap();
        assert!(receipt.is_some());
        let old = v.sample(&grid, target.dir).unwrap();
        assert!(old.remaining_m > 0.);
        assert!(super::super::fx::runoff_segment(&grid, &v, target.dir, &old).is_none());
        let (report, receipt) = v.process(&grid, &values, &mut ledger, &[hot]).unwrap();
        assert!(receipt.is_some());
        assert_eq!(v.sample(&grid, target.dir).unwrap().remaining_m, 0.);
        // At least one representative actual directly removed material
        // contact has a proper clear, dry and downhill route. Not a made-up
        // contact location; this is the exact E97/E110 source sample.
        let eligible = report
            .contacts
            .iter()
            .filter_map(|c| {
                let col = v.sample(&grid, c.direction).ok()?;
                super::super::coastal_steam_eligible(
                    &v.profile,
                    v.relief.start_direction(),
                    c.direction,
                    &col,
                    c.patch_direct_m3,
                )
                .then_some((c.direction, col))
            })
            .collect::<Vec<_>>();
        assert!(
            !eligible.is_empty(),
            "no actual accepted hot coastal contacts"
        );
        assert!(
            eligible
                .iter()
                .all(|(dir, col)| super::super::fx::runoff_segment(&grid, &v, *dir, col).is_some()),
            "actual accepted hot patch did not have a safe dry runoff route for every eligible representative"
        );
    }
}
