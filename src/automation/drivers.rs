//! Helfer kaufen und auf eine Arbeitsmaschine setzen. Nur der Host erzeugt
//! Fahrwünsche; Bewegung, Versorgung und Auftauen bleiben bei den Fahrzeugen.
use super::{
    robots::{Robots, buy_reason, may_assign},
    routes::{Pilot, SweepRoute, ground_distance, hex_reach_m},
};
use crate::{
    balancing::{Balancing, strata::ToolFamily},
    economy::ledger::Ledger,
    input::{
        InputMode, Toasts,
        gamepad::{ControlAction, ControllerFrame},
    },
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        GameState, LocalPlayer, Outbox, Players, ReplicateAppExt, RoundSetup, SimSet,
        SnapshotEpoch, TickActions, types::*,
    },
    shop::PurchaseFeedback,
    vehicles::{
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        terrain_contact::{VolumeContact, vehicle_detour_station, reverse_escape_station, road_command_blocked_station},
    },
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Helpers {
    pub owned: u32,
    pub assigned: BTreeMap<VehicleId, HexId>,
}
#[derive(Resource, Default)]
struct Plans(BTreeMap<VehicleId, WorkPlan>);
struct WorkPlan {
    speed: f64,
    route: SweepRoute,
    pilot: Pilot,
    leg: u32,
    since: f64,
    reverse_to: Option<DVec3>,
    reverse_still_s: f64,
}
impl WorkPlan {
    fn new(h: HexId, width: f64, speed: f64, turn: f64) -> Self {
        Self {
            speed,
            route: SweepRoute::for_vehicle(h, width, turn, turn.max(width * 0.5).max(2.0)),
            pilot: Pilot::default(),
            leg: 0,
            since: 0.0,
            reverse_to: None,
            reverse_still_s: 0.0,
        }
    }
}
/// Nur freie Teammaschinen oder bereits mit eigenem Helfer belegte Plätze.
fn assignable(v: &Vehicle, h: &Helpers) -> bool {
    v.kind.is_worker()
        && match v.driver {
            None => h.owned as usize > h.assigned.len(),
            Some(Driver::Helper) => h.assigned.contains_key(&v.id),
            _ => false,
        }
}
fn release(id: VehicleId, h: &mut Helpers, fleet: &mut Fleet, plans: &mut Plans) {
    h.assigned.remove(&id);
    plans.0.remove(&id);
    if let Some(v) = fleet
        .all
        .get_mut(&id)
        .filter(|v| v.driver == Some(Driver::Helper))
    {
        v.driver = None;
        v.intent = DriveIntent::default();
        v.working = false;
    }
}
fn orders(
    actions: Res<TickActions>,
    players: Res<Players>,
    b: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    mut ledger: ResMut<Ledger>,
    mut h: ResMut<Helpers>,
    mut fleet: ResMut<Fleet>,
    mut plans: ResMut<Plans>,
    mut feedback: Option<ResMut<PurchaseFeedback>>,
    dispatch: Option<Res<super::dispatch::DispatchAuthorization>>,
) {
    for a in &actions.0 {
        let p = players.get(a.player).filter(|p| p.connected);
        match &a.kind {
            ActionKind::Buy { item, .. } if item.category == Category::Helfer => {
                let result = (|| -> Result<(), &'static str> {
                    p.ok_or("Spieler nicht verbunden")?;
                    if item.key != "fahrzeughelfer" {
                        return Err("Unbekannter Helfer");
                    }
                    let next = h.owned.checked_add(1).ok_or("Helferlimit erreicht")?;
                    ledger
                        .bypass_change_detection()
                        .buy(a.order(), b.automatisierung.fahrzeughelfer.preis)
                        .map_err(buy_reason)?;
                    ledger.set_changed();
                    h.owned = next;
                    Ok(())
                })();
                if let Some(f) = feedback.as_deref_mut() {
                    f.record(a, &result);
                }
            }
            ActionKind::AssignDriver { vehicle, hex } => {
                let id = *vehicle;
                let remote = dispatch.as_deref().is_some_and(|d| {
                    d.permits(a.order(), super::dispatch::DispatchUnit::Vehicle(id), *hex)
                });
                match hex {
                    None if (p.is_some() || remote) && h.assigned.contains_key(&id) => {
                        release(id, &mut h, &mut fleet, &mut plans)
                    }
                    Some(hex)
                        if p.is_some_and(|p| {
                            may_assign(&grid, &ice, p.pose.pos, *hex)
                                || (remote
                                    && (hex.0 as usize) < grid.len()
                                    && !ice.is_complete(*hex))
                        }) && h.assigned.get(&id) != Some(hex)
                            && fleet.all.get(&id).is_some_and(|v| assignable(v, &h)) =>
                    {
                        h.assigned.insert(id, *hex);
                        plans.0.remove(&id);
                        let v = fleet.all.get_mut(&id).unwrap();
                        v.driver = Some(Driver::Helper);
                        v.intent = DriveIntent::default();
                        v.working = false;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Nach Auftauen, Laden und Käufen die Eingabe des nächsten Bewegungsticks
/// vorbereiten. Dadurch werden Feldabschlüsse noch im selben Tick berücksichtigt.
fn drive(
    time: Res<Time>,
    b: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    mut h: ResMut<Helpers>,
    mut fleet: ResMut<Fleet>,
    mut plans: ResMut<Plans>,
    base:Option<Res<crate::game::home_base::HomeBase>>,
    powertrain:Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>,
) {
    let terrain = VolumeContact::new(&grid, Some(&ice));
    let assigned: Vec<_> = h.assigned.iter().map(|(&id, &hex)| (id, hex)).collect();
    for (id, hex) in assigned {
        let Some(v) = fleet
            .all
            .get(&id)
            .filter(|v| v.kind.is_worker() && v.driver == Some(Driver::Helper))
        else {
            release(id, &mut h, &mut fleet, &mut plans);
            continue;
        };
        if ice.is_complete(hex) {
            release(id, &mut h, &mut fleet, &mut plans);
            continue;
        }
        let width = v.width_m(&b);
        let speed=v.max_speed_upgraded(&b,powertrain.as_deref()).unwrap_or(0.);
        let mut intent = DriveIntent::default();
        if width > 0.0 && speed > 0.0 && (v.capacity(&b) <= 0.0 || v.energy > 0.0) {
            // Beim Verlegen darf das Raumschiff fliegen. Vor dem Arbeiten
            // rechtzeitig schweben; E25 entscheidet selbst, wann es tief genug ist.
            let turn = (speed / 1.2).max(5.0).max(speed * speed / 20.0);
            let plan = plans
                .0
                .entry(id)
                .or_insert_with(|| WorkPlan::new(hex, width, speed, turn));
            if plan.route.hex != hex || plan.route.width_m != width || plan.speed != speed {
                *plan = WorkPlan::new(hex, width, speed, turn)
            }
            if let Some(family) = ToolFamily::for_vehicle_key(v.kind.key()) {
                plan.route.set_family(family);
            }
            // A proved reverse maneuver takes priority over an abstract
            // waypoint pilot. If a partner changes the rear ground as well,
            // authoritative contact stops it and we wait/replan, never heat.
            if let Some(goal) = plan.reverse_to {
                let remaining = ground_distance(v.pos, goal, grid.radius());
                let passed = goal.dot(v.forward) >= 0.0;
                if v.speed.abs() < 0.05 && v.last_pos.distance(v.pos) < 0.005 {
                    plan.reverse_still_s += time.delta_secs_f64();
                } else {
                    plan.reverse_still_s = 0.;
                }
                let stalled = plan.reverse_still_s > 2.0;
                let done = remaining <= 0.35 || passed;
                let next = if done || stalled {
                    plan.reverse_to = None;
                    plan.reverse_still_s = 0.;
                    plan.since = 0.;
                    plan.pilot = Pilot::default();
                    if stalled {
                        plan.route.retry_later();
                    } else {
                        plan.route.give_up();
                    }
                    DriveIntent::default()
                } else {
                    DriveIntent {
                        throttle: -0.35,
                        ..default()
                    }
                };
                if v.intent != next {
                    fleet.all.get_mut(&id).unwrap().intent = next;
                }
                continue;
            }
            let Some((mut aim, mut on)) = plan.route.target(&grid, &ice, v.pos) else {
                release(id, &mut h, &mut fleet, &mut plans);
                continue;
            };
            let far = ground_distance(v.pos, grid.center(hex), grid.radius());
            let flight_speed=v.flight_speed_upgraded(&b,powertrain.as_deref()).unwrap_or(None).unwrap_or(speed);
            // Früher abbremsen, bevor die schnelle Flugmaschine ins Arbeitsfeld
            // gelangt. Auf der Anfahrt den tatsächlichen Flug-Wendekreis nutzen.
            let mut fly = v.kind == VehicleKind::Raumschiff
                && far > hex_reach_m(&grid, hex) + 4.0 * turn + 2.0 * width + 2.0 * flight_speed;
            if let Some(contact) = &terrain {
                // Recover a genuinely blocked helper by selecting a physically
                // reachable bypass; no automatic heat while detouring.
                let near = ground_distance(v.pos, aim, grid.radius());
                if near < 0.05 && !on {
                    if v.intent != DriveIntent::default() {
                        fleet.all.get_mut(&id).unwrap().intent = DriveIntent::default();
                    }
                    continue;
                }
                let wait = contact.profile().strata.fahrwerk.umweg_m / speed.max(0.01);
                if !fly
                    && !v.flying
                    && plan.since > wait
                    && v.intent.throttle.abs() > 0.05
                    && v.speed.abs() < 0.05
                    && v.last_pos.distance(v.pos) < 0.02
                    // At rest a real gearbox may still be shifting, without
                    // any geometric obstruction. Never reverse a road helper
                    // solely because the engine has not started moving yet.
                    && (v.kind != VehicleKind::Unimog || road_command_blocked_station(contact,base.as_deref(),v))
                {
                    if v.kind == VehicleKind::Unimog {
                        if let Some(back) = reverse_escape_station(contact,base.as_deref(),v) {
                            plan.route.set_detour(back);
                            plan.reverse_to = Some(back);
                            plan.reverse_still_s = 0.;
                            plan.since = 0.;
                            plan.pilot = Pilot::default();
                            let next = DriveIntent {
                                throttle: -0.35,
                                ..default()
                            };
                            if v.intent != next {
                                fleet.all.get_mut(&id).unwrap().intent = next;
                            }
                            continue;
                        }
                    }
                    if let Some(around) = vehicle_detour_station(contact,base.as_deref(),v,aim) {
                        plan.route.set_detour(around);
                        aim = around;
                        on = false;
                        fly = false;
                    } else {
                        plan.route.retry_later();
                        if v.intent != DriveIntent::default() {
                            fleet.all.get_mut(&id).unwrap().intent = DriveIntent::default();
                        }
                        continue;
                    }
                    plan.pilot = Pilot::default();
                    plan.since = 0.;
                }
            }
            let pilot_speed = if fly { flight_speed } else { speed };
            let pilot_turn = (pilot_speed / 1.2)
                .max(5.0)
                .max(pilot_speed * pilot_speed / 20.0);
            let (throttle, steer) = plan.pilot.steer(
                v.pos,
                v.forward,
                pilot_speed,
                pilot_turn,
                grid.radius(),
                aim,
                plan.route.rest_m(),
            );
            intent = DriveIntent {
                throttle,
                steer,
                fly,
                climb: 0.0,
                work: on && !fly && !v.flying,
            };
            let leg = plan.route.finished_legs();
            if leg != plan.leg {
                plan.leg = leg;
                plan.since = 0.;
            }
            plan.since += time.delta_secs_f64();
            if plan.since > 20. + 3. * plan.route.rest_m().min(1e9).max(0.) / speed {
                plan.route.give_up();
                plan.pilot = Pilot::default();
                plan.since = 0.;
            }
        }
        if v.intent != intent {
            fleet.all.get_mut(&id).unwrap().intent = intent;
        }
    }
}

/// Lokale Abkürzung zum Shop: H weist den nächsten freien Roboter oder das
/// nächste freie Arbeitsfahrzeug dem aktuellen Feld zu; Umschalt+H ruft zurück.
fn shortcut(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    grid: Res<PlanetGrid>,
    robots: Res<Robots>,
    h: Res<Helpers>,
    fleet: Res<Fleet>,
    mut out: ResMut<Outbox>,
    mut notes: ResMut<Toasts>,
    frame: Option<Res<ControllerFrame>>,
    epoch: Option<Res<SnapshotEpoch>>,
) {
    let pad = frame.as_ref().is_some_and(|f| {
        f.play_context()
            && epoch.as_ref().is_some_and(|e| f.current_for(local.0, e.0))
            && f.pressed(ControlAction::AssignHelper)
    });
    if *mode != InputMode::Play || !(keys.just_pressed(KeyCode::KeyH) || pad) {
        return;
    }
    let Some(p) = players.get(local.0) else {
        return;
    };
    let Some(up) = p.pose.pos.try_normalize() else {
        return;
    };
    let recall = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let target = (!recall).then(|| grid.hex_at(up));
    let choices = robots
        .all
        .values()
        .filter(|r| {
            if recall {
                r.hex.is_some()
            } else {
                r.hex.is_none()
            }
        })
        .map(|r| {
            (
                ground_distance(r.pos, up, grid.radius()),
                ActionKind::AssignRobot {
                    robot: r.id,
                    hex: target,
                },
            )
        })
        .chain(
            fleet
                .all
                .values()
                .filter(|v| {
                    if recall {
                        h.assigned.contains_key(&v.id)
                    } else {
                        v.driver.is_none() && assignable(v, &h)
                    }
                })
                .map(|v| {
                    (
                        ground_distance(v.pos, up, grid.radius()),
                        ActionKind::AssignDriver {
                            vehicle: v.id,
                            hex: target,
                        },
                    )
                }),
        );
    if let Some((_, action)) = choices.min_by(|x, y| x.0.total_cmp(&y.0)) {
        out.push(action)
    } else {
        notes.0.push(
            if recall {
                "Kein aktiver Auftrag."
            } else {
                "Kein freier Roboter oder Fahrzeughelfer."
            }
            .into(),
        )
    }
}
pub struct DriversPlugin;
impl Plugin for DriversPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Helpers>("helfer")
            .init_resource::<Plans>()
            .add_systems(RoundSetup, |mut p: ResMut<Plans>| p.0.clear())
            .add_systems(FixedUpdate, orders.in_set(SimSet::Systems))
            .add_systems(FixedUpdate, drive.in_set(SimSet::AfterThaw))
            .add_systems(Update, shortcut.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
mod volume_helper_recovery {
    use super::*;
    use crate::{
        planet::{excavation::VolumeHit, volume_round::VolumeRound},
        tools::thermal,
        vehicles::{
            drive::drive_road,
            fleet::vehicle_supply_tests::vehicle,
            gearbox::RoadGearboxes,
            terrain_contact::{constrain_ground, traverse_vehicle_ground},
        },
    };
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn stuck_helper_replans_actual_partner_trench_and_drives_without_free_thaw() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let radius = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        // Controlled profile only for this regression: reproduce a depth
        // greater than the actual Unimog's step limit inside flat terrain.
        let mut profile = ice.volume().unwrap().profile.clone();
        profile.strata.relief.start_korridor_radius_m = 250.0;
        profile.strata.start[1].dicke_m = 1.2;
        let home = crate::game::home_base::HomeBase::preview(&grid, &values.homebase);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let start = thermal::fixture_work_direction(&ice, &grid, 50.0);
        let forward = start.any_orthonormal_vector();
        let travel = |d: f64| crate::tools::use_tool::travel(start, forward, d, radius);
        let trench = travel(8.0);
        let goal = travel(16.0);
        let mut ledger = Ledger::default();
        let volume = ice.volume_mut().unwrap();
        // Aggregate equivalent ordinary pulses for rapid setup; real guest
        // E97 excavation/receipts, never a hand-written collision hole.
        let thermal = thermal::vehicle_hit(
            &volume.profile,
            "raumschiff",
            std::f64::consts::PI * 16.0 * 20.0,
        )
        .unwrap();
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::GUEST),
                shape: HitShape::Disc {
                    center: trench,
                    radius_m: 4.0,
                },
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        };
        let (report, _) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(!report.deltas.is_empty());
        assert!(volume.sample(&grid, trench).unwrap().remaining_m < 0.001);
        let terrain = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = terrain
            .profile()
            .strata
            .fahrwerk
            .vehicle(VehicleKind::Unimog);
        let blocked = traverse_vehicle_ground(
            &terrain,
            spec,
            VehicleKind::Unimog,
            0.0,
            start * radius,
            forward,
            goal * radius,
            forward,
            1.0,
            2.0,
        );
        assert!(blocked.blocked.is_some() && blocked.fraction < 1.0);
        let mut helper = vehicle(VehicleKind::Unimog, blocked.pos);
        helper.forward = blocked.forward;
        helper.last_pos = helper.pos;
        helper.driver = Some(Driver::Helper);
        helper.energy = helper.capacity(&values);
        helper.speed = 0.;
        helper.intent.throttle = 1.0;
        let id = helper.id;
        let hex = grid.hex_at(start);
        let width = helper.width_m(&values);
        let speed = helper.max_speed(&values);
        let turn = (speed / 1.2).max(5.0).max(speed * speed / 20.0);
        let mut plan = WorkPlan::new(hex, width, speed, turn);
        // An existing relocation leg has just hit the newly excavated trench.
        // Resume its pending destination and confirmed standstill, then let
        // the production driver choose the detour and the real gearbox move.
        plan.route.set_detour(goal);
        plan.since = 10.0;
        let mut plans = Plans::default();
        plans.0.insert(id, plan);
        let mut helpers = Helpers::default();
        helpers.owned = 1;
        helpers.assigned.insert(id, hex);
        let mut fleet = Fleet::default();
        fleet.all.insert(id, helper);
        let initial_money = ledger.money;
        let mut time = Time::<()>::default();
        let dt = 1. / 30.;
        time.advance_by(std::time::Duration::from_secs_f64(dt));
        let mut w = World::new();
        w.insert_resource(grid);
        w.insert_resource(values);
        w.insert_resource(ice);
        w.insert_resource(time);
        w.insert_resource(fleet);
        w.insert_resource(helpers);
        w.insert_resource(plans);
        w.insert_resource(ledger);
        w.init_resource::<RoadGearboxes>();
        w.run_system_once(drive).unwrap();
        let pos = w.resource::<Fleet>().all[&id].pos;
        let chosen = w.resource_scope(|w, mut p: Mut<Plans>| {
            p.0.get_mut(&id)
                .unwrap()
                .route
                .target(w.resource::<PlanetGrid>(), w.resource::<IceWorld>(), pos)
                .unwrap()
        });
        assert!(!chosen.1, "relocation must disable burner");
        assert!(
            chosen.0.distance(goal) > 0.0001,
            "driver must replace the blocked leg"
        );
        assert!(w.resource::<Helpers>().assigned.contains_key(&id));
        assert!(
            w.resource::<Fleet>().all[&id].intent.throttle < 0.0,
            "road recovery needs a realizable backward input, not a forward turn into the wall"
        );
        assert!(!w.resource::<Fleet>().all[&id].intent.work);
        let initial_trench_distance = ground_distance(pos, trench, radius);
        let mut moved = 0.0f64;
        for _ in 0..120 {
            w.resource_scope(|w, mut f: Mut<Fleet>| {
                w.resource_scope(|w, mut gears: Mut<RoadGearboxes>| {
                    let g = w.resource::<PlanetGrid>();
                    let b = w.resource::<Balancing>();
                    let i = w.resource::<IceWorld>();
                    let contact = VolumeContact::new(g, Some(i)).unwrap();
                    let v = f.all.get_mut(&id).unwrap();
                    v.last_pos = v.pos;
                    let before = v.clone();
                    drive_road(v, radius, b, &mut gears, dt);
                    constrain_ground(&contact, &before, v, dt);
                    gears.contact_speed(v, b);
                    moved = moved.max(v.pos.distance(pos));
                });
            });
            w.run_system_once(drive).unwrap();
            if moved > 0.15 {
                break;
            }
        }
        let actual = w.resource::<Fleet>().all[&id].pos;
        assert!(
            moved > 0.15,
            "stuck helper must actually leave the stopped pose; moved={moved:.6}m intent={:?} speed={:.6}",
            w.resource::<Fleet>().all[&id].intent,
            w.resource::<Fleet>().all[&id].speed
        );
        assert!(
            ground_distance(actual, trench, radius) > initial_trench_distance + 0.1,
            "the achieved escape must increase clearance from the guest trench"
        );
        assert_eq!(
            w.resource::<Ledger>().money,
            initial_money,
            "movement/route planning is not excavation"
        );
        assert!(w.resource::<Helpers>().assigned.contains_key(&id));
    }

    #[test]
    fn clear_starter_road_helper_keeps_forward_command_through_gear_start() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let radius = grid.radius();
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let start = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let forward = start.any_orthonormal_vector();
        let goal = crate::tools::use_tool::travel(start, forward, 12., radius);
        let mut v = vehicle(VehicleKind::Unimog, start * radius);
        v.forward = forward;
        v.last_pos = v.pos;
        v.driver = Some(Driver::Helper);
        v.energy = v.capacity(&values);
        v.intent.throttle = 1.0;
        v.speed = 0.;
        let id = v.id;
        let hex = grid.hex_at(start);
        let width = v.width_m(&values);
        let speed = v.max_speed(&values);
        let turn = (speed / 1.2).max(5.).max(speed * speed / 20.);
        let mut plan = WorkPlan::new(hex, width, speed, turn);
        plan.route.set_detour(goal);
        // Previous elapsed-leg timer alone used to trigger false reversing
        // while a road transmission was still selecting its first gear.
        plan.since = 10.;
        let mut plans = Plans::default();
        plans.0.insert(id, plan);
        let mut helpers = Helpers::default();
        helpers.owned = 1;
        helpers.assigned.insert(id, hex);
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let dt = 1. / 30.;
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(dt));
        let mut w = World::new();
        w.insert_resource(values);
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(time);
        w.insert_resource(fleet);
        w.insert_resource(helpers);
        w.insert_resource(plans);
        w.init_resource::<RoadGearboxes>();
        w.run_system_once(drive).unwrap();
        assert!(w.resource::<Fleet>().all[&id].intent.throttle > 0.0);
        assert!(w.resource::<Plans>().0[&id].reverse_to.is_none());
        let mut moved = 0.0f64;
        let mut had_confirmed_shift = false;
        for _ in 0..120 {
            w.resource_scope(|w, mut fleet: Mut<Fleet>| {
                w.resource_scope(|w, mut gears: Mut<RoadGearboxes>| {
                    let g = w.resource::<PlanetGrid>();
                    let b = w.resource::<Balancing>();
                    let i = w.resource::<IceWorld>();
                    let contact = VolumeContact::new(g, Some(i)).unwrap();
                    let v = fleet.all.get_mut(&id).unwrap();
                    v.last_pos = v.pos;
                    let before = v.clone();
                    drive_road(v, radius, b, &mut gears, dt);
                    constrain_ground(&contact, &before, v, dt);
                    gears.contact_speed(v, b);
                    had_confirmed_shift |= gears.get(id).is_some_and(|gear| gear.shift_seq > 0);
                    assert!(
                        v.speed >= 0.,
                        "cleared start must not reverse the actual vehicle"
                    );
                    moved = ground_distance(start, v.pos, radius);
                });
            });
            w.run_system_once(drive).unwrap();
            assert!(w.resource::<Plans>().0[&id].reverse_to.is_none());
            assert!(w.resource::<Fleet>().all[&id].intent.throttle >= 0.0);
            if moved > 1.0 {
                break;
            }
        }
        assert!(
            moved > 1.0,
            "ordinary helper must start moving through actual gearbox on clear ground"
        );
        assert!(
            had_confirmed_shift,
            "real transmission must register a gear selection"
        );
        assert!(ground_distance(w.resource::<Fleet>().all[&id].pos, goal, radius) < 11.0);
    }
}
