//! Explicit opt-in local E71 visual acceptance, no production path.
//! Real geometric Dev hits complete a sample of fields, then normal Walk/
//! Buy/Enter/Drive actions exercise a repeated route. No user save is loaded
//! or written, and no new system is registered in ordinary games.
use super::{Formation, clear_of_infrastructure, deterministic_formation};
use crate::{
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::controller::LocalBody,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch, TickHits,
        types::*,
    },
    supply::{gas::GasNetwork, placement::Buildings},
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::{math::DVec3, prelude::*};

#[derive(Resource, Default)]
struct RouteReview {
    formation: Option<Formation>,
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
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
        || !matches!(case.as_str(), "terrain:route" | "terrain:lod")
        || !args.iter().any(|a| a == "--solo")
        || args
            .iter()
            .any(|a| a == "--load-save" || a == "--save-and-exit")
    {
        return;
    }
    app.insert_resource(RouteReview {
        approach_m: if case == "terrain:lod" { 155.0 } else { 43.0 },
        ..default()
    })
    .add_systems(FixedUpdate, seed_hits.in_set(SimSet::Tools))
    .add_systems(PostUpdate, route);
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
        let Some(f) = candidates.first().copied() else {
            warn!("REVIEW E71: no formation candidate");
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
