//! Kauf, Zuweisung und Darstellung der beiden Auftauroboter.
use super::routes::{SweepRoute, ground_distance};
use crate::{
    balancing::{Balancing, RobotSettings, strata::ToolFamily},
    economy::ledger::{BuyError, Ledger},
    models::{
        bots::{RobotModelId, robot_slot},
        registry::ModelFallback,
    },
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        GameState, Players, ReplicateAppExt, RoundSetup, SimSet, TickActions, TickHits, types::*,
    },
    shop::PurchaseFeedback,
    tools::thermal,
    vehicles::terrain_contact::{
        BlockReason, VolumeContact, detour, parking_pose, support_frame, traverse_ground,
    },
    world_origin::AbsolutePosition,
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Robot {
    pub id: RobotId,
    pub key: String,
    pub pos: DVec3,
    pub forward: DVec3,
    pub hex: Option<HexId>,
    pub working: bool,
}
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Robots {
    pub all: BTreeMap<RobotId, Robot>,
    pub next: u32,
}

/// Nur der Host plant Bahnen; Gäste übernehmen Position und Arbeitszustand.
#[derive(Resource, Default)]
struct Routes(BTreeMap<RobotId, SweepRoute>);

fn settings<'a>(b: &'a Balancing, key: &str) -> Option<&'a RobotSettings> {
    match key {
        "kleiner_roboter" => Some(&b.automatisierung.kleiner_roboter),
        "grosser_roboter" => Some(&b.automatisierung.grosser_roboter),
        _ => None,
    }
}

/// Die Shop-Zuweisung gilt für das Feld unter dem Spieler.
pub(super) fn may_assign(grid: &PlanetGrid, ice: &IceWorld, player: DVec3, hex: HexId) -> bool {
    (hex.0 as usize) < grid.len()
        && player
            .try_normalize()
            .filter(|p| p.is_finite())
            .is_some_and(|p| grid.hex_at(p) == hex)
        && !ice.is_complete(hex)
}

pub(super) fn buy_reason(error: BuyError) -> &'static str {
    match error {
        BuyError::Duplicate => "Kaufauftrag bereits verbucht",
        BuyError::NotEnoughMoney => "Nicht genug Geld",
        BuyError::InvalidPrice => "Ungültiger Preis",
    }
}

fn orders(
    actions: Res<TickActions>,
    players: Res<Players>,
    b: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    mut ledger: ResMut<Ledger>,
    mut robots: ResMut<Robots>,
    mut routes: ResMut<Routes>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    mut feedback: Option<ResMut<PurchaseFeedback>>,
) {
    let terrain = VolumeContact::new(&grid, Some(&ice));
    for a in &actions.0 {
        let p = players.get(a.player).filter(|p| p.connected);
        match &a.kind {
            ActionKind::Buy { item, at } if item.category == Category::Roboter => {
                let result = (|| -> Result<(), &'static str> {
                    let p = p.ok_or("Spieler nicht verbunden")?;
                    let s = settings(&b, &item.key).ok_or("Unbekannter Roboter")?;
                    let up = at
                        .try_normalize()
                        .filter(|v| v.is_finite())
                        .ok_or("Ungültiger Standort")?;
                    let from = p
                        .pose
                        .pos
                        .try_normalize()
                        .filter(|v| v.is_finite())
                        .ok_or("Ungültige Spielerposition")?;
                    if (terrain.is_none()
                        && (at.length() - grid.radius()).abs() > b.bewegung.interaktion_m)
                        || ground_distance(from, up, grid.radius())
                            > b.bewegung.interaktion_m + 1e-6
                    {
                        return Err("Roboter muss in Reichweite aufgestellt werden");
                    }
                    if base.as_ref().is_some_and(|base| {
                        base.reserves_surface(up * grid.radius(), s.breite_m.max(1.0) * 0.5)
                    }) {
                        return Err("Roboter außerhalb der Homebase platzieren");
                    }
                    let id = RobotId(robots.next);
                    let next = robots
                        .next
                        .checked_add(1)
                        .ok_or("Keine Roboternummer frei")?;
                    if robots.all.contains_key(&id) {
                        return Err("Roboternummer bereits vergeben");
                    }
                    let forward = p
                        .pose
                        .look
                        .reject_from_normalized(up)
                        .try_normalize()
                        .unwrap_or_else(|| up.any_orthonormal_vector());
                    let pos = if let Some(contact) = &terrain {
                        let spec = contact
                            .profile()
                            .strata
                            .fahrwerk
                            .robot(&item.key, s.breite_m)
                            .ok_or("Roboter-Aufstandsprofil fehlt")?;
                        parking_pose(contact, &spec, up, forward)
                            .ok_or("Roboter braucht einen tragfähigen Stellplatz")?
                    } else {
                        up * grid.radius()
                    };
                    ledger
                        .bypass_change_detection()
                        .buy(a.order(), s.preis)
                        .map_err(buy_reason)?;
                    ledger.set_changed();
                    robots.all.insert(
                        id,
                        Robot {
                            id,
                            key: item.key.clone(),
                            pos,
                            forward,
                            hex: None,
                            working: false,
                        },
                    );
                    robots.next = next;
                    Ok(())
                })();
                if let Some(f) = feedback.as_deref_mut() {
                    f.record(a, &result);
                }
            }
            ActionKind::AssignRobot { robot, hex } => {
                let Some(p) = p else { continue };
                if hex.is_some_and(|h| !may_assign(&grid, &ice, p.pose.pos, h))
                    || !robots.all.get(robot).is_some_and(|r| r.hex != *hex)
                {
                    continue;
                }
                let r = robots.all.get_mut(robot).unwrap();
                r.hex = *hex;
                r.working = false;
                routes.0.remove(robot);
            }
            _ => {}
        }
    }
}

fn move_robots(
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    b: Res<Balancing>,
    mut robots: ResMut<Robots>,
    mut routes: ResMut<Routes>,
    mut hits: ResMut<TickHits>,
) {
    let terrain = VolumeContact::new(&grid, Some(&ice));
    let dt = time.delta_secs_f64();
    if dt <= 0.0 {
        return;
    }
    let ids: Vec<_> = robots
        .all
        .values()
        .filter(|r| r.hex.is_some() || terrain.is_some())
        .map(|r| r.id)
        .collect();
    for id in ids {
        let current = robots.all[&id].clone();
        let Some(s) = settings(&b, &current.key) else {
            continue;
        };
        let spec = terrain
            .as_ref()
            .and_then(|c| c.profile().strata.fahrwerk.robot(&current.key, s.breite_m));
        let Some(hex) = current.hex else {
            // Parked bots also settle when another player melts their support.
            if let (Some(c), Some(spec)) = (&terrain, &spec) {
                let a = traverse_ground(
                    c,
                    spec,
                    current.pos,
                    current.forward,
                    current.pos,
                    current.forward,
                    dt,
                    c.profile().strata.fahrwerk.absinken_m_pro_s,
                );
                let robot = robots.all.get_mut(&id).unwrap();
                robot.pos = a.pos;
                robot.forward = a.forward;
                robot.working = false;
            }
            continue;
        };
        let route = routes
            .0
            .entry(id)
            .or_insert_with(|| SweepRoute::new(hex, s.breite_m));
        route.set_family(ToolFamily::Robot);
        let Some((aim, work)) = route.target(&grid, &ice, current.pos) else {
            let robot = robots.all.get_mut(&id).unwrap();
            robot.hex = None;
            robot.working = false;
            routes.0.remove(&id);
            continue;
        };
        let up = current.pos.normalize();
        let distance = ground_distance(up, aim, grid.radius());
        let step = (s.tempo_m_pro_s * dt).min(distance);
        if step <= f64::EPSILON {
            if let (Some(c), Some(spec)) = (&terrain, &spec) {
                let a = traverse_ground(
                    c,
                    spec,
                    current.pos,
                    current.forward,
                    current.pos,
                    current.forward,
                    dt,
                    c.profile().strata.fahrwerk.absinken_m_pro_s,
                );
                let robot = robots.all.get_mut(&id).unwrap();
                robot.pos = a.pos;
                robot.forward = a.forward;
                robot.working = false;
            } else if current.working != work {
                robots.all.get_mut(&id).unwrap().working = work;
            }
            continue;
        }
        let forward = aim
            .reject_from_normalized(up)
            .try_normalize()
            .unwrap_or(current.forward);
        let (sin, cos) = (step / grid.radius()).sin_cos();
        let end = (up * cos + forward * sin).normalize();
        let wanted_forward = (forward * cos - up * sin).normalize();
        let mut final_pos = end * grid.radius();
        let mut final_forward = wanted_forward;
        let mut working = work;
        let mut worked_step = step;
        if let Some(c) = &terrain {
            let Some(spec) = &spec else {
                continue;
            };
            let accepted = traverse_ground(
                c,
                spec,
                current.pos,
                current.forward,
                final_pos,
                final_forward,
                dt,
                c.profile().strata.fahrwerk.absinken_m_pro_s,
            );
            final_pos = accepted.pos;
            final_forward = accepted.forward;
            worked_step = ground_distance(up, final_pos, grid.radius());
            working = work && accepted.supported && worked_step > f64::EPSILON;
            if accepted.blocked.is_some_and(|r| r != BlockReason::Settling) {
                if let Some(around) = detour(c, spec, final_pos, final_forward, aim) {
                    route.set_detour(around);
                } else {
                    route.retry_later();
                }
            }
        }
        let robot = robots.all.get_mut(&id).unwrap();
        robot.pos = final_pos;
        robot.forward = final_forward;
        robot.working = working;
        if working {
            let end = final_pos.normalize();
            match ice
                .volume()
                .map(|v| thermal::robot_hit(&v.profile, &robot.key, s.breite_m * worked_step))
                .transpose()
            {
                Ok(thermal) => hits.0.push(SurfaceHit {
                    cause: Cause::Robot(id),
                    shape: HitShape::Lane {
                        from: up,
                        to: end,
                        width_m: s.breite_m,
                    },
                    max_area_m2: None,
                    thermal,
                }),
                Err(reason) => error!("Roboter-Wärmeangebot verworfen: {reason}"),
            }
        }
    }
}

#[derive(Resource)]
struct VisualAssets {
    cube: Handle<Mesh>,
    dark: Handle<StandardMaterial>,
    teal: Handle<StandardMaterial>,
    light: Handle<StandardMaterial>,
}
#[derive(Component)]
struct Visual(RobotId);
#[derive(Component)]
struct HeatBar(RobotId);

/// Nach dem gemeinsamen Auftauen den Auftrag sofort lösen; der abgeschlossene
/// Zustand und die freigegebene Maschine gelangen im selben Delta zum Gast.
fn stop_completed(ice: Res<IceWorld>, mut robots: ResMut<Robots>, mut routes: ResMut<Routes>) {
    let ids: Vec<_> = robots
        .all
        .values()
        .filter(|r| r.hex.is_some_and(|h| ice.is_complete(h)))
        .map(|r| r.id)
        .collect();
    for id in ids {
        let r = robots.all.get_mut(&id).unwrap();
        r.hex = None;
        r.working = false;
        routes.0.remove(&id);
    }
}

fn reset_round(
    mut commands: Commands,
    mut routes: ResMut<Routes>,
    roots: Query<Entity, With<Visual>>,
) {
    routes.0.clear();
    for root in &roots {
        commands.entity(root).try_despawn();
    }
}

fn assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(VisualAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        dark: mats.add(palette::SPACE),
        teal: mats.add(palette::ACCENT_TEAL),
        light: mats.add(Color::srgb(1.0, 0.42, 0.10)),
    });
}
fn t(x: f32, y: f32, z: f32, w: f32, h: f32, l: f32) -> Transform {
    Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, h, l))
}
fn render(
    mut commands: Commands,
    robots: Res<Robots>,
    b: Res<Balancing>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    assets: Res<VisualAssets>,
    mut roots: Query<(Entity, &Visual, &mut AbsolutePosition, &mut Transform)>,
    mut bars: Query<(&HeatBar, &mut Visibility)>,
) {
    if !robots.is_changed() {
        return;
    }
    let mut existing = BTreeSet::new();
    let terrain = grid
        .as_deref()
        .and_then(|g| VolumeContact::new(g, ice.as_deref()));
    let pose = |r: &Robot| {
        let up = terrain
            .as_ref()
            .and_then(|c| {
                let spec = c
                    .profile()
                    .strata
                    .fahrwerk
                    .robot(&r.key, settings(&b, &r.key)?.breite_m)?;
                support_frame(c, &spec, r.pos, r.forward).map(|p| p.normal)
            })
            .unwrap_or_else(|| r.pos.normalize());
        Transform::default().looking_to(
            crate::vehicles::fleet::tangent(r.forward, up).as_vec3(),
            up.as_vec3(),
        )
    };
    for (entity, id, mut pos, mut transform) in &mut roots {
        if let Some(r) = robots.all.get(&id.0) {
            existing.insert(id.0);
            pos.0 = r.pos;
            transform.rotation = pose(r).rotation;
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    for (id, mut visible) in &mut bars {
        *visible = if robots.all.get(&id.0).is_some_and(|r| r.working) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for r in robots.all.values().filter(|r| !existing.contains(&r.id)) {
        let Some(s) = settings(&b, &r.key) else {
            continue;
        };
        let w = s.breite_m as f32;
        let big = r.key == "grosser_roboter";
        commands
            .spawn((
                Name::new(if big {
                    "Großer Auftauroboter"
                } else {
                    "Kleiner Auftauroboter"
                }),
                Visual(r.id),
                RobotModelId(r.id),
                robot_slot(big, w),
                AbsolutePosition(r.pos),
                pose(r),
                Visibility::Inherited,
                DespawnOnExit(GameState::Playing),
            ))
            .with_children(|c| {
                let part = |tr: Transform, m: &Handle<StandardMaterial>| {
                    (
                        ModelFallback,
                        Mesh3d(assets.cube.clone()),
                        MeshMaterial3d(m.clone()),
                        tr,
                    )
                };
                c.spawn(part(
                    t(0., w * 0.24, 0., w * 0.7, w * 0.28, w * 0.91),
                    &assets.teal,
                ));
                for side in [-1., 1.] {
                    c.spawn(part(
                        t(side * w * 0.37, w * 0.13, 0., w * 0.2, w * 0.24, w),
                        &assets.dark,
                    ));
                }
                let nozzles = if big { 2 } else { 1 };
                for i in 0..nozzles {
                    let x = w * ((i as f32 + 0.5) / nozzles as f32 - 0.5);
                    c.spawn(part(
                        t(
                            x,
                            w * 0.22,
                            -w * 0.54,
                            w * 0.43 / nozzles as f32,
                            w * 0.14,
                            w * 0.32,
                        ),
                        &assets.dark,
                    ));
                }
                c.spawn((
                    Mesh3d(assets.cube.clone()),
                    MeshMaterial3d(assets.light.clone()),
                    t(0., w * 0.04, -w * 0.62, w, w * 0.05, w * 0.38),
                    HeatBar(r.id),
                    if r.working {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ));
            });
    }
}
pub struct RobotsPlugin;
impl Plugin for RobotsPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Robots>("roboter")
            .init_resource::<Routes>()
            .add_systems(Startup, assets)
            .add_systems(RoundSetup, reset_round)
            .add_systems(FixedUpdate, orders.in_set(SimSet::Systems))
            .add_systems(FixedUpdate, move_robots.in_set(SimSet::Tools))
            .add_systems(FixedUpdate, stop_completed.in_set(SimSet::AfterThaw))
            .add_systems(Update, render.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn actual_robot_route_only_work_legs_emit_distance_scaled_heat() {
        let b = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let r = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&b, &grid);
        let mut profile = ice.volume().unwrap().profile.clone();
        profile.strata.relief.start_korridor_radius_m = 250.0;
        let home = crate::game::home_base::HomeBase::preview(&grid, &b.homebase);
        ice.install_volume(
            crate::planet::volume_round::VolumeRound::new(profile, &grid, &home).unwrap(),
        );
        let start = grid.hex_at(home.anchor);
        let other = grid.neighbors(start)[0];
        let mut robots = Robots::default();
        for (i, key) in ["kleiner_roboter", "grosser_roboter"]
            .into_iter()
            .enumerate()
        {
            let id = RobotId(i as u32);
            let hex = [start, other][i];
            let up = grid.center(hex);
            robots.all.insert(
                id,
                Robot {
                    id,
                    key: key.into(),
                    pos: up * r,
                    forward: up.any_orthonormal_vector(),
                    hex: Some(hex),
                    working: false,
                },
            );
        }
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs(1));
        let mut w = World::new();
        w.insert_resource(b);
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(robots);
        w.insert_resource(time);
        w.init_resource::<Routes>();
        w.init_resource::<TickHits>();
        let mut seen = BTreeSet::new();
        let mut approach_seen = false;
        for _ in 0..120 {
            w.resource_mut::<TickHits>().0.clear();
            w.run_system_once(move_robots).unwrap();
            let hits = &w.resource::<TickHits>().0;
            let robots = w.resource::<Robots>();
            let volume = w.resource::<IceWorld>().volume().unwrap();
            for robot in robots.all.values() {
                if !robot.working {
                    approach_seen = true;
                    assert!(hits.iter().all(|h| h.cause != Cause::Robot(robot.id)));
                }
            }
            for hit in hits {
                let Cause::Robot(id) = hit.cause else {
                    panic!("robot cause")
                };
                let HitShape::Lane { from, to, width_m } = hit.shape else {
                    panic!("work lane")
                };
                let robot = &robots.all[&id];
                assert!(robot.working);
                let m2 = width_m * crate::tools::use_tool::arc_m(from, to, r);
                let expected = thermal::robot_hit(&volume.profile, &robot.key, m2).unwrap();
                let actual = hit.thermal.unwrap();
                assert_eq!(actual.family, expected.family);
                assert!(actual.energy_uj.abs_diff(expected.energy_uj) <= 1);
                seen.insert(id);
            }
            if seen.len() == 2 {
                break;
            }
        }
        assert!(approach_seen);
        assert_eq!(seen.len(), 2, "both real routes must reach work legs");
    }
}
