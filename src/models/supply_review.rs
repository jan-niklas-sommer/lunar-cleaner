//! Opt-in E74 live review. Only a fresh explicit --solo capture can use it.
//! Production state, economy, receipts, placement, robots, fleet and flow
//! systems remain authoritative. No fake buildings, gas/solar or ice.
use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::Balancing,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, LocalPlayer, Outbox, Players, Role, SnapshotEpoch, types::*},
    shop::PurchaseFeedback,
    supply::{
        gas::{GasFlow, GasNetwork},
        placement::Buildings,
        solar::{PowerNetwork, SolarFlow},
    },
    vehicles::fleet::{Fleet, VehicleKind},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*, transform::TransformSystems};

#[derive(Clone, Copy)]
struct Layout {
    field: GasFieldId,
    up: DVec3,
    right: DVec3,
    forward: DVec3,
    radius: f64,
}
impl Layout {
    fn point(self, x: f64, z: f64, height: f64) -> DVec3 {
        (self.up * self.radius + self.right * x + self.forward * z).normalize()
            * (self.radius + height)
    }
    fn heading(self, pos: DVec3) -> DVec3 {
        (-self.forward)
            .reject_from_normalized(pos.normalize())
            .normalize_or(self.right)
    }
}

#[derive(Resource, Default)]
struct Review {
    frame: u32,
    layout: Option<Layout>,
    refused: bool,
    capture_frames: u32,
    view: String,
    helper_ordered: bool,
}

fn safe_args(args: &[String]) -> bool {
    // Refuse to operate on an existing save, host, guest, demo or auto-save.
    args.len() == 1 && args[0] == "--solo"
}
#[path = "supply_live_review.rs"]
mod live;

pub fn install(app: &mut App) {
    // Additional review cases own condition-triggered captures. Existing
    // machines:network behaviour and all normal game starts are untouched.
    let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
    if matches!(case.as_str(), "machines:robots" | "machines:battery") {
        live::install(app, &case);
        return;
    }
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !safe_args(&args)
        || std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("machines:network")
        || std::env::var("EISPLANET_DEMO").as_deref() == Ok("1")
        || std::env::var_os("EISPLANET_REVIEW_PNG")
            .is_none_or(|p| std::path::Path::new(&p).exists())
    {
        return;
    }
    let frames = std::env::var("EISPLANET_REVIEW_FRAMES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(100)
        .clamp(100, 1800);
    app.insert_resource(Review {
        capture_frames: frames,
        view: std::env::var("EISPLANET_MACHINE_VIEW").unwrap_or_else(|_| "network".into()),
        ..default()
    })
    .add_systems(PostUpdate, review.before(TransformSystems::Propagate));
}

/// Choose the layout around a real initially revealed gas deposit, not
/// an invented source or a scene positioned through the saved station.
fn choose_layout(world: &World) -> Option<Layout> {
    let grid = world.resource::<PlanetGrid>();
    let base = world.resource::<HomeBase>();
    let gas = world.resource::<GasNetwork>();
    let clearance = world.resource::<Balancing>().versorgung.bauabstand_m;
    let r = grid.radius();
    let sites = [
        (0., 0.),
        (8., 0.),
        (17., 5.),
        (4., 8.),
        (10., 12.),
        (16., 13.),
        (-3., 8.),
        (-3., -4.),
        (3., -4.),
        (0., -7.),
        (-10., -3.),
        (-10., 4.),
        (24., -4.),
        (24., 3.),
    ];
    for field in gas.fields.iter().filter(|f| f.revealed) {
        let up = field.pos.normalize();
        let outward = (up - base.anchor)
            .reject_from_normalized(up)
            .normalize_or(up.any_orthonormal_vector());
        for i in 0..16 {
            let angle = i as f64 * std::f64::consts::TAU / 16.;
            let f = (outward * angle.cos() + up.cross(outward) * angle.sin()).normalize();
            let layout = Layout {
                field: field.id,
                up,
                right: f.cross(up).normalize(),
                forward: f,
                radius: r,
            };
            if sites.iter().all(|&(x, z)| {
                let p = layout.point(x, z, 0.);
                !base.reserves_surface(p, clearance + 1.)
                    && gas
                        .fields
                        .iter()
                        .filter(|f| f.revealed && f.id != field.id)
                        .all(|f| f.pos.distance(p) > clearance + 1.)
            }) {
                return Some(layout);
            }
        }
    }
    None
}

fn fresh(world: &World) -> bool {
    world.resource::<Buildings>().all.is_empty()
        && world.resource::<Fleet>().all.is_empty()
        && world.resource::<Robots>().all.is_empty()
        && world.resource::<Helpers>().owned == 0
        && world.resource::<IceWorld>().total_thawed_m2() == 0.
}
fn queue(world: &mut World, kind: ActionKind) {
    world.resource_mut::<Outbox>().push(kind);
}
fn put(world: &mut World, l: Layout, kind: BuildKind, x: f64, z: f64) {
    let at = l.point(x, z, 0.);
    queue(
        world,
        ActionKind::Place {
            kind,
            at,
            heading: l.heading(at),
        },
    );
}
fn buy(world: &mut World, l: Layout, category: Category, key: &str, x: f64, z: f64) {
    queue(
        world,
        ActionKind::Buy {
            item: ItemKey {
                category,
                key: key.into(),
            },
            at: l.point(x, z, 0.),
        },
    );
}
fn locate(world: &World, kind: BuildKind) -> Option<BuildingId> {
    world
        .resource::<Buildings>()
        .all
        .values()
        .find(|b| b.kind == kind)
        .map(|b| b.id)
}
fn store_at(world: &World, l: Layout, x: f64, z: f64) -> Option<BuildingId> {
    let target = l.point(x, z, 0.);
    world
        .resource::<Buildings>()
        .all
        .values()
        .find(|b| b.kind == BuildKind::Speicher && b.pos.distance(target) < 1.)
        .map(|b| b.id)
}

/// Staged test teleport of the *local* player alone, for the ordinary
/// 6 m purchase/entry reach. Network, vehicle/robot positions and energy
/// stay real. Identical strategy used by the existing isolated E88 case.
fn stand(world: &mut World, l: Layout, pos: DVec3) {
    let id = world.resource::<LocalPlayer>().0;
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        if p.vehicle.is_some() {
            return;
        }
        p.pose = PlayerPose {
            pos: pos.normalize() * l.radius,
            look: l.heading(pos),
        };
        p.reset_motion(l.radius);
    }
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<SnapshotEpoch>().0 = epoch.wrapping_add(1);
}

fn status(world: &World, l: Layout, frame: u32) {
    let buildings = world.resource::<Buildings>();
    let power = world.resource::<PowerNetwork>();
    let gas = world.resource::<GasFlow>();
    let solar = world.resource::<SolarFlow>();
    let robots = world.resource::<Robots>();
    let fleet = world.resource::<Fleet>();
    let storage = store_at(world, l, 4., 8.);
    let empty = store_at(world, l, -3., 8.);
    let fill = storage
        .and_then(|id| power.stored_kwh.get(&id))
        .copied()
        .unwrap_or(-1.);
    let empty_fill = empty
        .and_then(|id| power.stored_kwh.get(&id))
        .copied()
        .unwrap_or(-1.);
    info!(
        "REVIEW machines tick/frame={frame} builds={} gas_flow={:?} solar_flow={:?} storage_kwh={fill:.6} empty_kwh={empty_fill:.6} robots={:?} fleet={:?} helper={:?}",
        buildings.all.len(),
        gas.0,
        solar.0,
        robots
            .all
            .values()
            .map(|r| (&r.key, r.hex, r.working))
            .collect::<Vec<_>>(),
        fleet
            .all
            .values()
            .map(|v| (v.kind.key(), v.driver, v.energy, v.working, v.speed))
            .collect::<Vec<_>>(),
        world.resource::<Helpers>().assigned
    );
}
fn scenery_camera(world: &mut World, l: Layout, view: &str) {
    let (eye, target) = match view {
        "battery" => (l.point(5., 2.8, 2.4), l.point(4., 8., 1.35)),
        "pipes" if crate::review_ui::wear_review::enabled() => (l.point(13.5, -1.7, 1.65), l.point(11.9, 2.15, 0.65)),
        "pipes" => (l.point(12., -5., 2.8), l.point(10., 2.5, 0.65)),
        "helper" => world
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == VehicleKind::Hovercraft)
            .map_or((l.point(-10., -6., 4.), l.point(-10., 4., 1.5)), |v| {
                let up = v.pos.normalize();
                let right = v.forward.cross(up).normalize_or(l.right);
                let eye = v.pos + v.forward * 7. + right * 6. + up * 3.2;
                (eye, v.pos + up * 1.35)
            }),
        // View from open ice, broad enough to see the bent gas run and
        // both sides of the actual storage/cable network together.
        _ => (l.point(10., -26., 12.), l.point(9., 4., 1.1)),
    };
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut camera) = q.single_mut(world) {
        *camera = Transform::from_translation(render_translation(eye, origin))
            .looking_to((target - eye).as_vec3(), eye.normalize().as_vec3());
    }
    world
        .resource_mut::<CameraMode>()
        .set_if_neq(CameraMode::Fly);
}

fn review(world: &mut World) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    if world.resource::<Players>().get(id).is_none() {
        return;
    }
    let frame = {
        let mut r = world.resource_mut::<Review>();
        if r.refused {
            return;
        }
        r.frame += 1;
        r.frame
    };
    if frame == 12 {
        if !fresh(world) {
            warn!("REVIEW machines refused: not a fresh empty solo round");
            world.resource_mut::<Review>().refused = true;
            return;
        }
        let Some(l) = choose_layout(world) else {
            warn!("REVIEW machines refused: no valid nearby revealed gas field outside homebase");
            world.resource_mut::<Review>().refused = true;
            return;
        };
        world.resource_mut::<Review>().layout = Some(l);
        world.resource_mut::<Ledger>().money = 1_000_000_000.;
        stand(world, l, l.point(0., -7., 0.));
        info!(
            "REVIEW machines: fresh isolated budget; real gas field={:?}",
            l.field
        );
    }
    let Some(l) = world.resource::<Review>().layout else {
        return;
    };
    match frame {
        18 => {
            put(world, l, BuildKind::Gasanschluss { field: l.field }, 0., 0.);
            put(world, l, BuildKind::Speicher, 4., 8.);
            put(world, l, BuildKind::Speicher, -3., 8.);
        }
        43 => {
            if let Some(tap) = locate(world, BuildKind::Gasanschluss { field: l.field }) {
                put(world, l, BuildKind::Pipeline { from: tap }, 8., 0.);
            }
            if let Some(store) = store_at(world, l, 4., 8.) {
                put(
                    world,
                    l,
                    BuildKind::Solarzelle { speicher: store },
                    10.,
                    12.,
                );
                put(
                    world,
                    l,
                    BuildKind::Solarzelle { speicher: store },
                    16.,
                    13.,
                );
            }
        }
        70 => {
            if let Some(tap) = locate(world, BuildKind::Gasanschluss { field: l.field })
                && let Some(first) = locate(world, BuildKind::Pipeline { from: tap })
            {
                put(world, l, BuildKind::Pipeline { from: first }, 17., 5.);
            }
        }
        85 => {
            // A disconnected solar cell is intentionally rejected by the
            // real placement guard. A false orphan would corrupt the test.
            put(
                world,
                l,
                BuildKind::Solarzelle {
                    speicher: BuildingId(u32::MAX),
                },
                -8.,
                12.,
            );
        }
        103 => {
            let feedback = world
                .get_resource::<PurchaseFeedback>()
                .and_then(|f| f.0.get(&id))
                .map(|r| r.reason.clone());
            info!(
                "REVIEW machines orphan request receipt={feedback:?} (no orphan state fabricated)"
            );
            stand(world, l, l.point(0., -7., 0.));
            buy(world, l, Category::Roboter, "kleiner_roboter", -3., -4.);
            buy(world, l, Category::Roboter, "grosser_roboter", 3., -4.);
        }
        125 => {
            if let Some(robot) = world
                .resource::<Robots>()
                .all
                .values()
                .find(|r| r.key == "kleiner_roboter")
                .map(|r| r.id)
            {
                let hex = world
                    .resource::<PlanetGrid>()
                    .hex_at(world.resource::<Players>().get(id).unwrap().pose.pos);
                queue(
                    world,
                    ActionKind::AssignRobot {
                        robot,
                        hex: Some(hex),
                    },
                );
            }
            stand(world, l, l.point(-10., -3., 0.));
            buy(world, l, Category::Fahrzeug, "hovercraft", -10., 4.);
            buy(world, l, Category::Helfer, "fahrzeughelfer", -10., -3.);
        }
        150 => {
            stand(world, l, l.point(24., -4., 0.));
            buy(world, l, Category::Fahrzeug, "unimog", 24., 3.);
        }
        175 => {
            if let Some((truck, pos)) = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| v.kind == VehicleKind::Unimog)
                .map(|v| (v.id, v.pos))
            {
                stand(world, l, (pos + l.right * 4.).normalize() * l.radius);
                queue(world, ActionKind::EnterVehicle(truck));
            }
        }
        _ => {}
    }
    if frame >= 195 && !crate::review_ui::wear_review::enabled()
        && world
            .resource::<Players>()
            .get(id)
            .is_some_and(|p| p.vehicle.is_some())
    {
        // Burn a small actual amount while parked by the pipe endpoint;
        // the next refuel tick genuinely transfers gas. No artificial
        // empty tank and no direct writes to GasFlow.
        queue(
            world,
            ActionKind::Drive(DriveIntent {
                work: true,
                ..default()
            }),
        );
    }
    let helper_at = if crate::review_ui::wear_review::enabled() && std::env::var("EISPLANET_WEAR_PERF").as_deref()==Ok("1") { 210 } else { world
        .resource::<Review>()
        .capture_frames
        .saturating_sub(100)
        .max(210) };
    if frame >= helper_at && !world.resource::<Review>().helper_ordered {
        world.resource_mut::<Review>().helper_ordered = true;
        if let Some(hover) = world
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == VehicleKind::Hovercraft)
            .map(|v| v.id)
        {
            let hex = world
                .resource::<PlanetGrid>()
                .hex_at(world.resource::<Players>().get(id).unwrap().pose.pos);
            queue(
                world,
                ActionKind::AssignDriver {
                    vehicle: hover,
                    hex: Some(hex),
                },
            );
        }
    }
    if matches!(frame, 42 | 102 | 174 | 220) || frame % 60 == 0 {
        status(world, l, frame);
    }
    let view = world.resource::<Review>().view.clone();
    scenery_camera(world, l, &view);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_fresh_solo_is_eligible() {
        assert!(safe_args(&["--solo".into()]));
        for a in [
            ["--host", "7777"].as_slice(),
            ["--load-save", "test", "--solo"].as_slice(),
            ["--solo", "--save-and-exit", "test"].as_slice(),
            ["--solo", "--demo"].as_slice(),
        ] {
            assert!(!safe_args(
                &a.iter().map(|s| s.to_string()).collect::<Vec<_>>()
            ));
        }
    }
}
