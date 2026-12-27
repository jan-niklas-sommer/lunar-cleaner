//! Opt-in E108 actual game review. Never installed/called by normal play.
/// A generated shore is exposed through the real checked excavation and
/// ledger transaction using a deliberately accelerated late-game pulse.
/// Only the demonstration starting position/light is set by the fixture;
// movement, purchase, flight, tool and coast FX use ordinary host actions.
use super::{WaterTraversal, water_sample, water_traversal};
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, segment_cast, support_radius},
        volume_round::VolumeRound,
    },
    player::{controller::LocalBody, jetpack::Jetpacks},
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SnapshotEpoch, TickVolume,
        types::*,
    },
    tools::{
        thermal::ThermalHit,
        use_tool::{ground_target_world, travel},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};
use std::time::Instant;

const CLEAR_R: f64 = 6.2;

#[derive(Clone, Copy, Debug)]
pub(super) struct Shore {
    pub(super) center: DVec3,
    pub(super) downhill: DVec3,
    pub(super) dry: DVec3,
    pub(super) wade: DVec3,
    pub(super) deep: DVec3,
    pub(super) rim: DVec3,
}
/// Choose the crossing from the real seed/profile, not a pre-painted shore.
/// The whole walk is a moderately inclined, monotonically cleared route.
pub(super) fn find_shore(grid: &PlanetGrid, v: &VolumeRound, eyes: f64) -> Result<Shore, String> {
    let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
    let start = v.relief.start_direction();
    let protected = v.profile.strata.relief.start_korridor_radius_m
        + v.profile.strata.relief.start_uebergang_m
        + CLEAR_R
        + 12.;
    let bed = |d| v.relief.ground_radius(d);
    let at = |d, h, m| travel(d, h, m, grid.radius());
    for hex in grid.ids() {
        for x in [-22., 0., 22.] {
            for y in [-22., 0., 22.] {
                let d = grid.from_local(hex, DVec2::new(x, y));
                if start.distance(d) * grid.radius() < protected {
                    continue;
                }
                let Some(z) = bed(d) else { continue };
                if (z - sea).abs() > 3. {
                    continue;
                }
                let Some(sample) = v.relief.sample(d) else {
                    continue;
                };
                let Some(down) = sample.normal.reject_from_normalized(d).try_normalize() else {
                    continue;
                };
                let mut a = -6.0;
                let mut b = 6.0;
                if bed(at(d, down, a)).is_none_or(|z| z <= sea)
                    || bed(at(d, down, b)).is_none_or(|z| z >= sea)
                {
                    continue;
                }
                // Locate a genuine sea-level crossing to subcentimetre error.
                for _ in 0..14 {
                    let mid = (a + b) * 0.5;
                    if bed(at(d, down, mid)).is_some_and(|z| z > sea) {
                        a = mid
                    } else {
                        b = mid
                    }
                }
                let center = at(d, down, (a + b) * 0.5);
                let Some(s) = v.relief.sample(center) else {
                    continue;
                };
                let Some(downhill) = s.normal.reject_from_normalized(center).try_normalize() else {
                    continue;
                };
                let dry = at(center, downhill, -4.0);
                let wade = at(center, downhill, 0.9);
                let deep = at(center, downhill, 5.0);
                let rim = at(center, downhill, CLEAR_R + 0.5);
                // Keep the walk and the shot in one physical local field when
                // possible, avoiding unrelated field-completion fixtures.
                if [dry, wade, deep, rim]
                    .into_iter()
                    .any(|d| grid.hex_at(d) != grid.hex_at(center))
                {
                    continue;
                }
                if bed(dry).is_none_or(|z| z < sea + 0.13)
                    || bed(wade).is_none_or(|z| z >= sea - 0.045 || z <= sea - eyes + 0.2)
                    || bed(deep).is_none_or(|z| z >= sea - eyes - 0.18)
                {
                    continue;
                }
                let Some(mut old) = bed(dry) else { continue };
                let mut valid = true;
                for i in 1..=36 {
                    let p = at(center, downhill, -4. + i as f64 * 0.25);
                    let Some(z) = bed(p) else {
                        valid = false;
                        break;
                    };
                    // Shallow slope between samples, allowing gentle change
                    // in grade, but not a cliff or an inward-facing barrier.
                    if z - old > 0.035 || old - z > 0.23 {
                        valid = false;
                        break;
                    }
                    old = z;
                }
                if valid {
                    return Ok(Shore {
                        center,
                        downhill,
                        dry,
                        wade,
                        deep,
                        rim,
                    });
                }
            }
        }
    }
    Err("No generated traversable deep-to-shallow shore for this review seed".into())
}

#[derive(Resource)]
struct CoastReview {
    shore: Shore,
    start: Instant,
    launched: Option<Instant>,
    walk_ready: Option<Instant>,
    steam_ready: Option<Instant>,
    equip_requested: bool,
    state: Option<WaterTraversal>,
    saw_submerged: bool,
    saw_wading: bool,
    saw_dry: bool,
    saw_thrust: bool,
    max_above_bed: f64,
    max_fx: usize,
    max_steam: usize,
    max_runoff: usize,
    max_water_airborne: usize,
    max_water: usize,
    initial_removed_m3: f64,
    last_summary: u32,
}
fn sample_state(
    world: &World,
    id: PlayerId,
) -> Option<(WaterTraversal, f64, f64, PlayerPose, bool)> {
    let p = world.resource::<Players>().get(id)?;
    let v = world.resource::<IceWorld>().volume()?;
    let grid = world.resource::<PlanetGrid>();
    let dir = p.pose.pos.try_normalize()?;
    let sample = v.sample(grid, dir).ok()?;
    let water = water_sample(&v.profile, v.relief.start_direction(), dir, &sample);
    let eyes = world.resource::<Balancing>().bewegung.augenhoehe_m;
    Some((
        water_traversal(water, p.pose.pos.length(), eyes),
        p.pose.pos.length() - grid.radius(),
        p.pose.pos.length() - sample.outer_radius_m,
        p.pose,
        p.motion.grounded,
    ))
}
pub(super) fn snap(world: &mut World, id: PlayerId, pos: DVec3, look: DVec3) {
    let look = look.normalize_or(pos.normalize().any_orthonormal_vector());
    let pose = PlayerPose { pos, look };
    let eye = pos + pos.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        p.pose = pose;
        p.motion = MotionState::default();
        p.using_tool = false;
        p.aim_from = eye;
        p.aim = look;
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(id);
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look,
            enabled: true,
            ..default()
        }));
}
pub(super) fn configure_light(world: &mut World, shore: Shore, low: bool) {
    // Isolated fixture light, same water/ground and camera in both cases.
    let up = shore.center;
    let side = shore
        .downhill
        .cross(up)
        .normalize_or(up.any_orthonormal_vector());
    let elevation: f64 = if low { 12. } else { 46. };
    let az = (side * 0.76 - shore.downhill * 0.65).normalize();
    let sun = (up * elevation.to_radians().sin() + az * elevation.to_radians().cos()).normalize();
    let mut q = world.query::<(&mut Transform, &mut DirectionalLight)>();
    for (mut tr, mut light) in q.iter_mut(world) {
        *tr = Transform::from_translation(sun.as_vec3() * 10.)
            .looking_to(-sun.as_vec3(), up.as_vec3());
        if low {
            light.color = Color::srgb(1.0, 0.78, 0.56);
            light.illuminance = 8_000.;
        }
    }
    info!("REVIEW E108 coast light elevation={elevation}");
}
fn boot(world: &mut World, id: PlayerId, case: &str) -> Result<CoastReview, String> {
    let (shore, energy_uj, eye) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume world required")?;
        let eye = world.resource::<Balancing>().bewegung.augenhoehe_m;
        let shore = find_shore(grid, v, eye)?;
        // Worst-case fully clear budget over the actual configured profile.
        // This is explicitly a synthetic fast-forward, not normal tool power.
        let rate = MaterialId::ALL
            .into_iter()
            .map(|m| {
                let mat = v.profile.material(m);
                mat.waerme_pro_m3 / mat.efficiency(ToolFamily::Plasma)
            })
            .fold(0., f64::max);
        let budget = 2.
            * std::f64::consts::PI
            * (CLEAR_R + 0.1).powi(2)
            * v.profile.strata.verteilung.max_saeule_m
            * rate
            * 1e6;
        if !budget.is_finite() || budget >= u64::MAX as f64 {
            return Err("review heat budget not representable".into());
        }
        (shore, budget.ceil() as u64, eye)
    };
    let heat = ThermalHit {
        family: ToolFamily::Plasma,
        energy_uj,
    };
    let hit = VolumeHit {
        surface: SurfaceHit {
            cause: Cause::Player(id),
            shape: HitShape::Disc {
                center: shore.center,
                radius_m: CLEAR_R,
            },
            max_area_m2: None,
            thermal: Some(heat),
        },
        thermal: heat,
    };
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
        return Err("checked coast setup produced no receipt".into());
    }
    let (pose, wade_depth, deep_depth, remaining_rim, removed) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let column = |d| v.sample(grid, d);
        let deep = column(shore.deep)?;
        let wade = column(shore.wade)?;
        let dry = column(shore.dry)?;
        let rim = column(shore.rim)?;
        if deep.remaining_m != 0.
            || wade.remaining_m != 0.
            || dry.remaining_m != 0.
            || rim.remaining_m <= 0.
        {
            return Err("setup failed actual clear/wet/dry/last-ice assertions".into());
        }
        let water = |d, c| water_sample(&v.profile, v.relief.start_direction(), d, &c);
        let deep_depth = water(shore.deep, deep).ok_or("deep not wet")?.depth_m;
        let wade_depth = water(shore.wade, wade).ok_or("shallows not wet")?.depth_m;
        if water(shore.dry, dry).is_some() || water(shore.rim, rim).is_some() {
            return Err("dry/remaining ice incorrectly wet".into());
        }
        let dir = if case.ends_with(":walk") {
            shore.deep
        } else if case.ends_with(":flight") {
            shore.dry
        } else {
            shore.wade
        };
        let support = support_radius(
            &DepthSurface::new(grid, v),
            dir,
            world.resource::<Balancing>().homebase.collision_radius_m,
        )
        .map_err(|e| format!("review support {e:?}"))?;
        let forward = if case.ends_with(":walk") {
            -shore.downhill
        } else {
            shore.downhill
        };
        let heading = forward
            .reject_from_normalized(dir)
            .normalize_or(dir.any_orthonormal_vector());
        let pitch: f64 = if case.ends_with(":flight") {
            -43.
        } else if case.ends_with(":walk") {
            -5.
        } else {
            -18.
        };
        let mut look = heading * pitch.to_radians().cos() + dir * pitch.to_radians().sin();
        if case.ends_with(":steam") {
            let target = shore.rim * (rim.ground_radius_m + 0.18);
            look = (target - dir * (support + eye)).normalize_or(look);
        }
        (
            PlayerPose {
                pos: dir * support,
                look,
            },
            wade_depth,
            deep_depth,
            rim.remaining_m,
            v.removed_m3(),
        )
    };
    info!(
        "REVIEW E108 coast setup actual receipt=true deltas={} removed={removed:.4}m3 shallow={wade_depth:.3}m deep={deep_depth:.3}m retained_rim={remaining_rim:.3}m center={:?}",
        report.deltas.len(),
        shore.center
    );
    configure_light(world, shore, case.ends_with(":light"));
    snap(world, id, pose.pos, pose.look);
    // Real shop purchase, funded by the isolated checked excavation above.
    if case.ends_with(":steam") || case.ends_with(":flight") {
        let key = if case.ends_with(":steam") {
            "grosser_flammenwerfer"
        } else {
            "feuerstock"
        };
        world.resource_mut::<Outbox>().push(ActionKind::Buy {
            item: ItemKey {
                category: Category::Werkzeug,
                key: key.into(),
            },
            at: pose.pos,
        });
    }
    Ok(CoastReview {
        shore,
        start: Instant::now(),
        launched: None,
        walk_ready: None,
        steam_ready: None,
        equip_requested: false,
        state: None,
        saw_submerged: false,
        saw_wading: false,
        saw_dry: false,
        saw_thrust: false,
        max_above_bed: 0.,
        max_fx: 0,
        max_steam: 0,
        max_runoff: 0,
        max_water_airborne: 0,
        max_water: 0,
        initial_removed_m3: removed,
        last_summary: 0,
    })
}
/// Diagnostic only: true live steam center relative to the actual camera,
/// viewport, and finite authoritative depth ray. Never moves or generates FX.
/// This distinguishes missing render, off-screen contact and ice occlusion.
fn probe_steam_view(world: &mut World, frame: u32) {
    let positions: Vec<_> = world
        .query::<(&super::fx::CoastEffect, &AbsolutePosition)>()
        .iter(world)
        .filter(|(fx, _)| fx.is_steam())
        .map(|(_, p)| p.0)
        .collect();
    let origin = world.resource::<WorldOrigin>().0;
    let camera = world
        .query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>()
        .iter(world)
        .next()
        .map(|(camera, transform)| {
            let eye = origin + transform.translation().as_dvec3();
            let projected: Vec<_> = positions
                .iter()
                .map(|&p| {
                    let viewport = camera
                        .world_to_viewport(transform, (p - origin).as_vec3())
                        .ok();
                    let in_view = viewport.zip(camera.logical_viewport_size()).is_some_and(
                        |(point, size)| {
                            point.x >= 0. && point.y >= 0. && point.x < size.x && point.y < size.y
                        },
                    );
                    (p, viewport, in_view)
                })
                .collect();
            (eye, projected)
        });
    let Some((eye, projected)) = camera else {
        return;
    };
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let surface = DepthSurface::new(grid, v);
    for (position, viewport, in_view) in projected {
        let distance = eye.distance(position);
        let solid_before = segment_cast(&surface, eye, position)
            .ok()
            .flatten()
            .map(|hit| hit.distance_m);
        info!(
            "REVIEW E108 steam view frame={frame} viewport={viewport:?} in_view={in_view} distance_m={distance:.4} solid_before={solid_before:?}"
        );
    }
}

/// Called only from the opt-in review dispatcher. A failed scene is logged
/// once, never "fixed" by painting water or bypassing the physics.
pub(crate) fn step(world: &mut World, frame: u32, case: &str) {
    if case == "volume:coast:runoff" {
        super::runoff_review::step(world, frame);
        return;
    }
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
        || frame < 30
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    #[derive(Resource)]
    struct Failed;
    if world.contains_resource::<Failed>() {
        return;
    }
    if !world.contains_resource::<CoastReview>() {
        if !crate::session::volume_requested() {
            error!("REVIEW E108 coast requires explicitly --volume --solo");
            world.insert_resource(Failed);
            return;
        }
        let seed = std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(42);
        if world.resource::<RoundInfo>().seed != seed {
            if let Err(e) = crate::session::begin_new_solo(world, seed) {
                error!("REVIEW E108 seed setup failed: {e}");
                world.insert_resource(Failed);
                return;
            }
        }
        info!("REVIEW E108 fixed isolated seed={seed}; accelerated setup only");
        match boot(world, id, case) {
            Ok(s) => {
                world.insert_resource(s);
            }
            Err(e) => {
                error!("REVIEW E108 coast setup failed: {e}");
                world.insert_resource(Failed);
                return;
            }
        }
        return;
    }
    let mut s = world.remove_resource::<CoastReview>().unwrap();
    let Some((state, signed, above_bed, pose, grounded)) = sample_state(world, id) else {
        world.insert_resource(s);
        return;
    };
    if s.state != Some(state) {
        info!(
            "REVIEW E108 coast traversal={state:?} signed_feet={signed:.3}m above_bed={above_bed:.3}m grounded={grounded}"
        );
        s.state = Some(state);
    }
    s.saw_submerged |= state == WaterTraversal::Submerged;
    s.saw_wading |= state == WaterTraversal::Wading;
    s.saw_dry |= state == WaterTraversal::Dry;
    s.max_above_bed = s.max_above_bed.max(above_bed);
    let (steam_now, runoff_now) = world.query::<&super::fx::CoastEffect>().iter(world).fold(
        (0usize, 0usize),
        |(steam, runoff), e| {
            if e.is_steam() {
                (steam + 1, runoff)
            } else {
                (steam, runoff + 1)
            }
        },
    );
    let (water_now, coarse_water_now) = world
        .query::<&super::render::WaterSurface>()
        .iter(world)
        .fold((0usize, 0usize), |(total, coarse), w| {
            (total + 1, coarse + usize::from(w.coarse_fallback))
        });
    let submerged_fog = world
        .query_filtered::<Entity, With<super::render::UnderwaterFog>>()
        .iter(world)
        .next()
        .is_some();
    s.max_fx = s.max_fx.max(steam_now + runoff_now);
    s.max_steam = s.max_steam.max(steam_now);
    s.max_runoff = s.max_runoff.max(runoff_now);
    s.max_water = s.max_water.max(water_now);
    if above_bed > 2.0 && !grounded {
        s.max_water_airborne = s.max_water_airborne.max(water_now);
    }
    let thrust_now = world
        .resource::<Jetpacks>()
        .state(id)
        .is_some_and(|p| p.thrust > 0.0);
    let elapsed = s.start.elapsed().as_secs_f64();
    if !case.ends_with(":walk") {
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::Walk(WalkIntent {
                look: pose.look,
                enabled: true,
                ..default()
            }));
    }
    if case.ends_with(":walk") {
        let dir = pose.pos.normalize();
        let distance = dir.distance(s.shore.dry) * world.resource::<PlanetGrid>().radius();
        let arrive = distance < 0.7;
        let heading = (s.shore.dry - dir * dir.dot(s.shore.dry)).normalize_or(-s.shore.downhill);
        // Wait for some actual water publication and hold the true
        // submerged stance briefly; otherwise the prior native run moved
        // ashore before the asynchronous visual pipeline was ready.
        if s.walk_ready.is_none() && water_now > 0 && frame >= 140 {
            s.walk_ready = Some(Instant::now());
        }
        let walk_elapsed = s.walk_ready.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let wish = if !arrive && walk_elapsed > 0.65 && walk_elapsed < 6.0 {
            1.
        } else {
            0.
        };
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::Walk(WalkIntent {
                forward: wish,
                look: heading * 0.996 - dir * 0.087,
                enabled: true,
                ..default()
            }));
        let from = pose.pos + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
        world.resource_mut::<Outbox>().push(ActionKind::UseTool {
            active: false,
            from,
            aim: (heading * 0.82 - dir * 0.57).normalize(),
        });
    } else if case.ends_with(":flight") {
        if !s.equip_requested && elapsed > 0.5 {
            world.resource_mut::<Outbox>().push(ActionKind::Buy {
                item: ItemKey {
                    category: Category::Ausruestung,
                    key: crate::player::jetpack::KEY.into(),
                },
                at: pose.pos,
            });
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::SelectTool("atem".into()));
            s.equip_requested = true;
        }
        let pack = world.resource::<Jetpacks>().state(id).copied();
        if let Some(pack) = pack {
            s.saw_thrust |= pack.thrust > 0.;
            if s.launched.is_none() && elapsed > 1.0 {
                world.resource_mut::<Outbox>().push(ActionKind::Jump);
                s.launched = Some(Instant::now());
            }
            if let Some(t) = s.launched {
                let held = t.elapsed().as_secs_f64() < 3.4;
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::JetpackHeld(held));
            }
        }
    } else if case.ends_with(":steam") {
        let selected = world
            .resource::<Players>()
            .get(id)
            .is_some_and(|p| p.tool == "grosser_flammenwerfer");
        if !selected && !s.equip_requested && elapsed > 0.3 {
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::SelectTool("grosser_flammenwerfer".into()));
            s.equip_requested = true;
        }
        // The first native attempts confirmed steam before the GLB and
        // actual terrain had rendered. Keep true heat off until the real
        // water exists and enough actual render updates have elapsed.
        if selected && s.steam_ready.is_none() && water_now > 0 && frame >= 150 {
            s.steam_ready = Some(Instant::now());
            info!("REVIEW E108 prepared real steam view frame={frame} water_now={water_now}");
        }
        let held = selected
            && s.steam_ready
                .is_some_and(|t| t.elapsed().as_secs_f64() < 2.4);
        let dir = pose.pos.normalize();
        let from = pose.pos + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let target =
            s.shore.rim * (v.relief.ground_radius(s.shore.rim).unwrap_or(grid.radius()) + 0.02);
        let aim = (target - from).normalize_or(pose.look);
        world.resource_mut::<Outbox>().push(ActionKind::UseTool {
            active: held,
            from,
            aim,
        });
        if steam_now > 0 && frame % 8 == 0 {
            probe_steam_view(world, frame);
        }
    }
    if frame.saturating_sub(s.last_summary) >= 20 {
        s.last_summary = frame;
        let v = world.resource::<IceWorld>().volume().unwrap();
        let p = world.resource::<Players>().get(id).unwrap();
        let target = ground_target_world(
            p,
            world.resource::<Balancing>(),
            world.resource::<PlanetGrid>(),
            world.resource::<IceWorld>(),
        )
        .map(|t| t.distance_m);
        let receipt = world.resource::<TickVolume>().receipt.is_some();
        info!(
            "REVIEW E108 coast frame={frame} elapsed={elapsed:.2}s water_mesh_peak={} fx_peak={} steam_peak={} runoff_peak={} water_airborne_peak={} water_now={water_now} coarse_water_now={coarse_water_now} submerged_fog={submerged_fog} steam_now={steam_now} runoff_now={runoff_now} above_bed_now={above_bed:.3}m grounded_now={grounded} thrust_now={thrust_now} submerged={} wading={} dry={} thrust={} max_above_bed={:.3}m new_gameplay_volume={:.6}m3 tool={} target_dist={target:?} live_receipt={receipt}",
            s.max_water,
            s.max_fx,
            s.max_steam,
            s.max_runoff,
            s.max_water_airborne,
            s.saw_submerged,
            s.saw_wading,
            s.saw_dry,
            s.saw_thrust,
            s.max_above_bed,
            v.removed_m3() - s.initial_removed_m3,
            p.tool
        );
    }
    world.insert_resource(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, game::home_base::HomeBase};
    #[test]
    fn seeded_review_selects_a_real_connected_deep_to_dry_slope() {
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("bundled coast profile")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let v = VolumeRound::new(profile, &grid, &home).unwrap();
        let shore = find_shore(&grid, &v, values.bewegung.augenhoehe_m)
            .expect("actual generated traversable shore at seed 42");
        let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
        let depth = |d| sea - v.relief.ground_radius(d).unwrap();
        assert!(depth(shore.deep) > values.bewegung.augenhoehe_m);
        assert!(depth(shore.wade) > 0.0 && depth(shore.wade) < values.bewegung.augenhoehe_m);
        assert!(depth(shore.dry) < 0.);
        // This is a candidate on untouched terrain, not a water-capable cell.
        assert!(v.sample(&grid, shore.deep).unwrap().remaining_m > 0.);
    }
}
