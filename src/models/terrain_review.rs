//! Explicit opt-in local E71 visual acceptance, no production path.
//! Real geometric Dev hits complete a sample of fields, then normal Walk/
//! Buy/Enter/Drive actions exercise a repeated route. No user save is loaded
//! or written, and no new system is registered in ordinary games.
use super::{
    Formation, LOD_END, LOD_START, Motif, RockBand, RockGroup, clear_of_infrastructure,
    deterministic_formation,
};
use crate::{
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    models::registry::ModelReady,
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::controller::LocalBody,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch, TickHits,
        types::*,
    },
    supply::{gas::GasNetwork, placement::Buildings},
    vehicles::fleet::{Fleet, VehicleKind},
    world_origin::MainCamera,
};
use bevy::{
    camera::visibility::{VisibilityRange, VisibilitySystems},
    math::DVec3,
    prelude::*,
};

#[derive(Resource, Default)]
struct RouteReview {
    formation: Option<Formation>,
    requested: Option<Motif>,
    start: DVec3,
    heading: DVec3,
    hits: Vec<SurfaceHit>,
    stage: u8,
    frames: u32,
    time: f64,
    approach_m: f64,
    enter_requested: bool,
    max_altitude: f64,
    max_speed: f64,
}

pub(super) fn install(app: &mut App) {
    let args: Vec<_> = std::env::args().collect();
    let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
    let requested = match case.as_str() {
        "terrain:route" | "terrain:lod" => None,
        "terrain:lod-twin" => Some(Motif::Twin),
        "terrain:lod-ridge" => Some(Motif::Ridge),
        "terrain:lod-crescent" => Some(Motif::Crescent),
        _ => return,
    };
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
        || !args.iter().any(|a| a == "--solo")
        || args
            .iter()
            .any(|a| a == "--load-save" || a == "--save-and-exit")
    {
        return;
    }
    app.insert_resource(RouteReview {
        approach_m: if case.starts_with("terrain:lod") {
            155.0
        } else {
            43.0
        },
        requested,
        ..default()
    })
    .add_systems(FixedUpdate, seed_hits.in_set(SimSet::Tools))
    .add_systems(PostUpdate, route)
    // Read the actual imported mesh nodes/ranges after visibility evaluation.
    // Review shots alone cannot prove which near/far GLB instances existed.
    .add_systems(
        PostUpdate,
        log_lod.after(VisibilitySystems::CheckVisibility),
    );
}

fn seed_hits(role: Res<Role>, mut fixture: ResMut<RouteReview>, mut hits: ResMut<TickHits>) {
    if *role == Role::Solo {
        hits.0.append(&mut fixture.hits);
    }
}

fn snap(world: &mut World, pos: DVec3, look: DVec3, id: PlayerId) {
    let r = world.resource::<PlanetGrid>().radius();
    let pose = PlayerPose { pos, look };
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        p.pose = pose;
        p.reset_motion(r);
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look,
            enabled: true,
            ..default()
        }));
}
fn route(world: &mut World) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let elapsed = world.resource::<Time<Real>>().elapsed_secs_f64();
    let id = world.resource::<LocalPlayer>().0;
    let stage = world.resource::<RouteReview>().stage;
    let radius = world.resource::<PlanetGrid>().radius();
    if stage == 0 {
        // Wait until initial assets/state are live before fixture.
        world.resource_mut::<RouteReview>().frames += 1;
        if world.resource::<RouteReview>().frames < 25 {
            return;
        }
        let approach = world.resource::<RouteReview>().approach_m;
        let grid = world.resource::<PlanetGrid>();
        let seed = world.resource::<RoundInfo>().seed;
        let home = world.resource::<Players>().get(id).unwrap().pose.pos;
        let gas = world.resource::<GasNetwork>();
        let buildings = world.resource::<Buildings>();
        let base = world.get_resource::<HomeBase>();
        let mut candidates: Vec<_> = grid
            .ids()
            .filter_map(|hex| deterministic_formation(grid, hex, seed))
            .filter(|f| {
                f.pos.distance(home) > approach + 72.0
                    && clear_of_infrastructure(*f, gas, buildings, base)
            })
            .collect();
        candidates.sort_by(|a, b| {
            a.pos
                .distance(home)
                .total_cmp(&b.pos.distance(home))
                .then_with(|| a.hex.cmp(&b.hex))
        });
        let requested = world.resource::<RouteReview>().requested;
        let Some(f) = candidates
            .iter()
            .copied()
            .find(|f| requested.is_none_or(|m| f.motif == m))
        else {
            warn!("REVIEW E71: no formation candidate for {requested:?}");
            return;
        };
        let up = f.pos.normalize();
        let heading = (grid.center(f.hex) - up * grid.center(f.hex).dot(up))
            .normalize_or(up.any_orthonormal_vector());
        let right = heading.cross(up);
        let start = (up - heading * approach / radius + right * 17.0 / radius).normalize();
        let look = (heading - start * heading.dot(start)).normalize_or(heading);
        // Actual large discs through the same SimSet::Tools/Thaw/Ledger
        // pipeline. One primary and two nearby complementary landmarks.
        let mut nearby = candidates
            .iter()
            .copied()
            .filter(|other| other.hex != f.hex && other.pos.distance(f.pos) < 320.0)
            .collect::<Vec<_>>();
        nearby.sort_by(|a, b| a.pos.distance(f.pos).total_cmp(&b.pos.distance(f.pos)));
        let mut chosen = vec![f];
        for other in nearby {
            if !chosen.iter().any(|p| p.motif == other.motif) {
                chosen.push(other);
            }
            if chosen.len() == 3 {
                break;
            }
        }
        let hits: Vec<_> = chosen
            .iter()
            .map(|f| {
                let extent = grid
                    .corners(f.hex)
                    .iter()
                    .map(|&c| grid.to_local(f.hex, c).length())
                    .fold(0.0, f64::max)
                    + 1.0;
                SurfaceHit {
                    cause: Cause::Dev,
                    shape: HitShape::Disc {
                        center: grid.center(f.hex),
                        radius_m: extent,
                    },
                    thermal: None,
                    max_area_m2: None,
                }
            })
            .collect();
        let names = chosen
            .iter()
            .map(|f| format!("{:?}:{}", f.motif, f.hex.0))
            .collect::<Vec<_>>();
        {
            let mut review = world.resource_mut::<RouteReview>();
            review.formation = Some(f);
            review.start = start;
            review.heading = look;
            review.hits = hits;
            review.stage = 1;
            review.time = elapsed;
        }
        snap(world, start * radius, look, id);
        info!(
            "REVIEW E71: real thaw fixture {names:?}; repeated walk/flight route starts {:.2}m from {:?}",
            start.distance(up) * radius,
            f.motif
        );
    } else if stage == 1 {
        let f = world.resource::<RouteReview>().formation.unwrap();
        if !world.resource::<IceWorld>().is_complete(f.hex) {
            return;
        }
        let t = elapsed - world.resource::<RouteReview>().time;
        // Wait for GLB preloading before the foot segment. Use the same
        // authoritative player input handler as the normal keyboard.
        if t < 1.6 {
            return;
        }
        let heading = world.resource::<RouteReview>().heading;
        let up = world
            .resource::<Players>()
            .get(id)
            .unwrap()
            .pose
            .pos
            .normalize();
        let look = (heading - up * heading.dot(up)).normalize_or(heading);
        let route_end = if world.resource::<RouteReview>().approach_m > 100.0 {
            10.5
        } else {
            7.8
        };
        if t < route_end {
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::Walk(WalkIntent {
                    look,
                    forward: 1.0,
                    sprint: true,
                    enabled: true,
                    ..default()
                }));
        } else {
            let pos = world.resource::<Players>().get(id).unwrap().pose.pos;
            let start = world.resource::<RouteReview>().start;
            let heading = world.resource::<RouteReview>().heading;
            info!(
                "REVIEW E71: foot segment actual travel {:.2}m, completed fields {}",
                start.distance(pos.normalize()) * radius,
                world.resource::<IceWorld>().completed_count()
            );
            snap(world, start * radius, heading, id);
            world.resource_mut::<Ledger>().money = 1_000_000_000.;
            world.resource_mut::<Outbox>().push(ActionKind::Buy {
                item: ItemKey {
                    category: Category::Fahrzeug,
                    key: "cessna".into(),
                },
                at: start * radius,
            });
            let mut review = world.resource_mut::<RouteReview>();
            review.stage = 2;
            review.time = elapsed;
        }
    } else if stage == 2 {
        let plane = world
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == VehicleKind::Cessna)
            .map(|v| v.id);
        if let Some(plane) = plane {
            if world.resource::<Players>().get(id).unwrap().vehicle == Some(plane) {
                let mut review = world.resource_mut::<RouteReview>();
                review.stage = 3;
                review.time = elapsed;
                info!("REVIEW E71: actual Cessna driver entered");
            } else if !world.resource::<RouteReview>().enter_requested {
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::EnterVehicle(plane));
                let mut review = world.resource_mut::<RouteReview>();
                review.enter_requested = true;
                review.time = elapsed;
            } else if elapsed - world.resource::<RouteReview>().time > 2.0 {
                warn!("REVIEW E71: actual vehicle entry did not complete");
                world.resource_mut::<RouteReview>().stage = 4;
            }
        }
    } else if stage == 3 {
        let t = elapsed - world.resource::<RouteReview>().time;
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::Drive(DriveIntent {
                throttle: 1.,
                climb: 1.,
                ..default()
            }));
        if let Some(v) = world
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == VehicleKind::Cessna)
        {
            let height = v.pos.length() - radius;
            let speed = v.speed;
            let mut review = world.resource_mut::<RouteReview>();
            review.max_altitude = review.max_altitude.max(height);
            review.max_speed = review.max_speed.max(speed);
            if t > 7.5 {
                info!(
                    "REVIEW E71: flight max altitude {:.2}m speed {:.2}m/s",
                    review.max_altitude, review.max_speed
                );
                review.stage = 4;
            }
        }
    }
}

/// Diagnostic readout for the explicitly requested long routes. This does
/// not change visibility, transforms, distances, asset loading or rendering.
/// Camera distance comes from propagated render-space transforms; ranges
/// are read from the imported Mesh3d entities. Per-view GPU dithering still
/// needs the corresponding recorded render images, not these counts alone.
#[derive(Default)]
struct LodSamples {
    seen: [[bool; 3]; 2],
    verified: [[bool; 3]; 2],
    reported: bool,
}
#[derive(Default, Debug)]
struct BandSample {
    ready: bool,
    meshes: usize,
    ranged: usize,
    eligible: usize,
    view_visible: usize,
}

fn log_lod(
    state: Res<State<GameState>>,
    role: Res<Role>,
    review: Res<RouteReview>,
    time: Res<Time<Real>>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    groups: Query<(Entity, &RockGroup, &GlobalTransform)>,
    bands: Query<(&RockBand, Option<&ModelReady>)>,
    children: Query<&Children>,
    meshes: Query<
        (
            &GlobalTransform,
            Option<&VisibilityRange>,
            Option<&ViewVisibility>,
        ),
        With<Mesh3d>,
    >,
    mut samples: Local<LodSamples>,
) {
    if *state.get() != GameState::Playing || *role != Role::Solo || review.approach_m < 100.0 {
        return;
    }
    let Some(formation) = review.formation else {
        return;
    };
    if review.stage == 4 && !samples.reported {
        info!(
            "REVIEW E71 LOD summary motif={:?} field={} walk_far_overlap_near={:?} flight_far_overlap_near={:?}",
            formation.motif, formation.hex.0, samples.verified[0], samples.verified[1],
        );
        samples.reported = true;
        return;
    }
    let segment = match review.stage {
        1 => 0,
        3 => 1,
        _ => return,
    };
    let Ok(cam) = cameras.single() else {
        return;
    };
    let Some((entity, _, transform)) = groups
        .iter()
        .find(|(_, group, _)| group.0.hex == formation.hex)
    else {
        return;
    };
    let eye = cam.translation();
    let distance = transform.translation().distance(eye);
    // Keep samples away from the interval edges where dither/rounding can
    // cause a one-frame ambiguity. The real motion must cross both thresholds.
    let phase = if distance > LOD_END + 9.0 {
        0
    } else if distance > LOD_START + 7.0 && distance < LOD_END - 7.0 {
        1
    } else if distance < LOD_START - 7.0 && distance > 15.0 {
        2
    } else {
        return;
    };
    if samples.seen[segment][phase] {
        return;
    }

    let Ok(group_children) = children.get(entity) else {
        return;
    };
    let mut near = BandSample::default();
    let mut far = BandSample::default();
    for child in group_children.iter() {
        let Ok((band, ready)) = bands.get(child) else {
            continue;
        };
        let result = if band.far { &mut far } else { &mut near };
        result.ready = ready.is_some();
        for mesh in children.iter_descendants(child) {
            let Ok((transform, range, visible)) = meshes.get(mesh) else {
                continue;
            };
            result.meshes += 1;
            if visible.is_some_and(|v| v.get()) {
                result.view_visible += 1;
            }
            if let Some(range) = range {
                result.ranged += 1;
                // Terrain VisibilityRange explicitly uses the mesh origin
                // (not its AABB). Compare real imported origin vs real camera.
                let d = transform.translation().distance(eye);
                if d >= range.start_margin.start && d <= range.end_margin.end {
                    result.eligible += 1;
                }
            }
        }
    }
    if !near.ready || !far.ready || near.meshes == 0 || far.meshes == 0 {
        return;
    }

    let ranges_ok = near.ranged == near.meshes && far.ranged == far.meshes;
    let eligible_ok = match phase {
        0 => near.eligible == 0 && far.eligible == far.meshes,
        1 => near.eligible == near.meshes && far.eligible == far.meshes,
        2 => near.eligible == near.meshes && far.eligible == 0,
        _ => false,
    };
    let verified = ranges_ok && eligible_ok;
    samples.seen[segment][phase] = true;
    samples.verified[segment][phase] = verified;
    let segment = if segment == 0 { "walk" } else { "flight" };
    let phase = ["far", "overlap", "near"][phase];
    info!(
        "REVIEW E71 LOD motif={:?} field={} segment={segment} phase={phase} camera_distance_m={distance:.2} elapsed_s={:.3} near={near:?} far={far:?} ranges_verified={verified}",
        formation.motif,
        formation.hex.0,
        time.elapsed_secs_f64()
    );
}
