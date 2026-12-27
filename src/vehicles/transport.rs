//! G-Klasse und Cessna: reiner Transport, taut nie und verbraucht (vorläufig) nichts.
//! Die Cessna rollt, hebt ab genügend Tempo mit "steigen" ab und landet durch Sinken.

use bevy::{math::DVec3, prelude::*};
use std::f32::consts::FRAC_PI_2;

use super::{
    drive::{self, VehicleVisual},
    fleet::{Fleet, Vehicle, VehicleKind},
    gearbox::RoadGearboxes,
};
use crate::{
    balancing::Balancing,
    input::HudLines,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, LocalPlayer, Players, SimSet, types::*},
    world_origin::AbsolutePosition,
};

// Vorläufige Spielwerte, gehören später nach `assets/balancing.toml`.
/// Abheben ab diesem Anteil des Höchsttempos
const ABHEBE_ANTEIL: f64 = 0.6;
/// Mindesttempo in der Luft als Anteil des Höchsttempos
const MINDEST_ANTEIL: f64 = 0.5;
/// Steigen und Sinken als Anteil des Höchsttempos
const STEIG_ANTEIL: f64 = 0.2;
/// Beschleunigung, Ausrollen und Bremsen: Anteil des Höchsttempos je Sekunde
const BESCHLEUNIGUNG_ANTEIL: f64 = 0.2;
const AUSROLL_ANTEIL: f64 = 0.15;
const BREMS_ANTEIL: f64 = 0.35;
const KURVE_LUFT_RAD_PRO_S: f64 = 0.5;
const KURVE_BODEN_RAD_PRO_S: f64 = 0.8;
const WENDERADIUS_BODEN_M: f64 = 8.0;
const RUECKWAERTS_M_PRO_S: f64 = 3.0;
/// Unterhalb dieser Höhe wird das Sinken zum Aufsetzen abgebremst
const ABFANGHOEHE_M: f64 = 10.0;
const AUFSETZ_M_PRO_S: f64 = 1.5;

const HUD_KEY: &str = "transport";

pub struct TransportPlugin;

impl Plugin for TransportPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, create_assets)
            .add_systems(
                FixedUpdate,
                move_transports
                    .in_set(SimSet::Movement)
                    .after(drive::begin_vehicle_tick),
            )
            .add_systems(
                Update,
                (
                    spawn_models,
                    animate_cessna.in_set(crate::models::transport::VehicleArtSet),
                    show_hint,
                )
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), clear_hint);
    }
}

// ---------- Bewegung (Host) ----------

fn move_transports(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    mut fleet: ResMut<Fleet>,
    mut gearboxes: ResMut<RoadGearboxes>,
    home:Option<Res<crate::game::home_base::HomeBase>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
) {
    use super::terrain_contact::{VolumeContact,constrain_flight_station,constrain_ground_station,station_flight_floor,station_vehicle_frame};
    let dt = time.delta_secs_f64();
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    let mut changed = Vec::new();
    let mut gearbox_changed = false;
    for old in fleet.all.values() {
        let mut new = old.clone();
        let Ok(max_speed)=old.max_speed_upgraded(&values,powertrain.as_deref())else{continue;};
        match old.kind {
            VehicleKind::GKlasse => {
                let Ok(change)=drive::drive_road_upgraded(&mut new,grid.radius(),&values,gearboxes.bypass_change_detection(),powertrain.as_deref(),dt)else{continue;};
                gearbox_changed|=change;
                if let Some(contact) = &terrain {
                    constrain_ground_station(contact,home.as_deref(),old,&mut new,dt);
                    gearbox_changed |= gearboxes
                        .bypass_change_detection()
                        .contact_speed_upgraded(&new,&values,powertrain.as_deref()).unwrap_or(false);
                }
            }
            VehicleKind::Cessna => {
                let ceiling = old.settings(&values).flughoehe_m.unwrap_or(0.0);
                if let Some(contact) = &terrain {
                    let floor=if old.flying{
                        station_flight_floor(contact,home.as_deref(),old)
                    }else{
                        station_vehicle_frame(contact,home.as_deref(),old).map(|p|p.radius_m)
                    };
                    if let Some(floor) = floor {
                        drive_cessna(&mut new, floor, max_speed, ceiling, dt);
                        if old.flying || new.flying {
                            let landing = old.flying
                                && (new.intent.climb < 0.0 || !new.flying || old.driver.is_none());
                            constrain_flight_station(contact,home.as_deref(),old,&mut new,landing);
                        } else {
                            constrain_ground_station(contact,home.as_deref(),old,&mut new,dt);
                        }
                    } else {
                        new.speed = 0.;
                    }
                } else {
                    drive_cessna(&mut new, grid.radius(), max_speed, ceiling, dt);
                }
            }
            _ => continue,
        }
        new.working = false;
        if new != *old {
            changed.push(new);
        }
    }
    for vehicle in changed {
        fleet.all.insert(vehicle.id, vehicle);
    }
    if gearbox_changed {
        gearboxes.set_changed();
    }
}

fn approach(value: f64, target: f64, step: f64) -> f64 {
    value + (target - value).clamp(-step, step)
}

/// Rollen, Abheben, Fliegen und Landen. `last_pos` setzt `begin_vehicle_tick`.
fn drive_cessna(v: &mut Vehicle, radius: f64, max_speed: f64, ceiling: f64, dt: f64) {
    // Ohne Fahrer: in der Luft langsam und gerade sinken, am Boden ausrollen.
    let (throttle, steer, climb) = match v.driver {
        Some(_) => (
            v.intent.throttle.clamp(-1.0, 1.0) as f64,
            v.intent.steer.clamp(-1.0, 1.0) as f64,
            v.intent.climb.clamp(-1.0, 1.0) as f64,
        ),
        None if v.flying => (-1.0, 0.0, -0.5),
        None => (0.0, 0.0, 0.0),
    };

    if !v.flying {
        let (target, rate) = if throttle > 0.0 {
            (max_speed * throttle, BESCHLEUNIGUNG_ANTEIL)
        } else if throttle < 0.0 && v.speed > 0.0 {
            (0.0, BREMS_ANTEIL)
        } else if throttle < 0.0 {
            (RUECKWAERTS_M_PRO_S * throttle, BESCHLEUNIGUNG_ANTEIL)
        } else {
            (0.0, AUSROLL_ANTEIL)
        };
        v.speed = approach(v.speed, target, rate * max_speed * dt);
        if v.speed == 0.0 {
            return;
        }
        let limit = KURVE_BODEN_RAD_PRO_S;
        let turn = steer * (v.speed / WENDERADIUS_BODEN_M).clamp(-limit, limit);
        if climb > 0.0 && ceiling > 0.0 && v.speed >= max_speed * ABHEBE_ANTEIL {
            v.flying = true;
        } else {
            advance(v, radius, turn * dt, dt);
            return;
        }
    }

    // Loslassen hält Reisetempo, S drosselt bis zum Mindesttempo.
    let share = MINDEST_ANTEIL + (1.0 - MINDEST_ANTEIL) * (throttle + 1.0) / 2.0;
    let step = BESCHLEUNIGUNG_ANTEIL * max_speed * dt;
    v.speed = approach(v.speed, max_speed * share, step).max(max_speed * MINDEST_ANTEIL);

    let height = v.pos.length() - radius;
    let mut rate = climb * STEIG_ANTEIL * max_speed;
    if rate < 0.0 {
        let flare = (height / ABFANGHOEHE_M).clamp(0.0, 1.0);
        rate = rate.max((rate * flare).min(-AUFSETZ_M_PRO_S));
    }
    let height = (height + rate * dt).min(ceiling);
    if height <= 0.0 {
        v.flying = false;
    }
    let turn = steer * KURVE_LUFT_RAD_PRO_S;
    advance(v, radius + height.max(0.0), turn * dt, dt);
}

/// Dreht nach rechts und fährt entlang des Großkreises, danach Abstand `r` zum Mittelpunkt.
fn advance(v: &mut Vehicle, r: f64, turn_right: f64, dt: f64) {
    let up = v.pos.normalize();
    let flat = (v.forward - up * v.forward.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let right = flat.cross(up);
    let forward = flat * turn_right.cos() + right * turn_right.sin();
    let (sin, cos) = (v.speed * dt / r).sin_cos();
    let new_up: DVec3 = (up * cos + forward * sin).normalize();
    v.pos = new_up * r;
    v.forward = (forward * cos - up * sin).normalize();
}

// ---------- Modelle ----------

#[derive(Resource)]
struct TransportAssets {
    cube: Handle<Mesh>,
    /// Durchmesser und Höhe 1, Achse Y
    cylinder: Handle<Mesh>,
    green: Handle<StandardMaterial>,
    white: Handle<StandardMaterial>,
    red: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    rubber: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    light: Handle<StandardMaterial>,
}

/// Neigbarer Aufbau unter der von E20 geführten Wurzel.
#[derive(Component)]
struct CessnaBody(VehicleId);

#[derive(Component)]
struct Propeller(VehicleId);

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut paint = |r, g, b| materials.add(Color::srgb_u8(r, g, b));
    commands.insert_resource(TransportAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cylinder: meshes.add(Cylinder::new(0.5, 1.0)),
        green: paint(0x3F, 0x5A, 0x3C),
        white: paint(0xF2, 0xEE, 0xE4),
        red: paint(0xC8, 0x3A, 0x32),
        glass: paint(0x1C, 0x2A, 0x3A),
        rubber: paint(0x18, 0x18, 0x1A),
        metal: paint(0x80, 0x86, 0x8C),
        light: paint(0xFF, 0xF0, 0xB0),
    });
}

/// Quader mit Mittelpunkt und Kantenlängen in Metern.
fn block(
    assets: &TransportAssets,
    material: &Handle<StandardMaterial>,
    center: [f32; 3],
    size: [f32; 3],
) -> impl Bundle {
    (
        Mesh3d(assets.cube.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(center.into()).with_scale(size.into()),
    )
}

/// Rad mit Achse quer zur Fahrtrichtung.
fn wheel(assets: &TransportAssets, center: [f32; 3], radius: f32, width: f32) -> impl Bundle {
    (
        Mesh3d(assets.cylinder.clone()),
        MeshMaterial3d(assets.rubber.clone()),
        Transform::from_translation(center.into())
            .with_rotation(Quat::from_rotation_z(FRAC_PI_2))
            .with_scale(Vec3::new(radius * 2.0, width, radius * 2.0)),
    )
}

fn spawn_models(
    mut commands: Commands,
    fleet: Res<Fleet>,
    assets: Res<TransportAssets>,
    existing: Query<&VehicleVisual>,
) {
    for vehicle in fleet.all.values() {
        if !matches!(vehicle.kind, VehicleKind::GKlasse | VehicleKind::Cessna)
            || existing.iter().any(|visual| visual.0 == vehicle.id)
        {
            continue;
        }
        // Lage und Position führt E20 nach.
        let mut root = commands.spawn((
            VehicleVisual(vehicle.id),
            AbsolutePosition(vehicle.pos),
            Transform::default(),
            Visibility::default(),
            DespawnOnExit(GameState::Playing),
        ));
        let id = vehicle.id;
        root.with_children(|parent| {
            let mut slot = parent.spawn(crate::models::transport::slot(vehicle));
            if vehicle.kind == VehicleKind::Cessna {
                slot.insert(CessnaBody(id));
            }
            slot.with_children(|parent| {
                parent
                    .spawn((
                        crate::models::registry::ModelFallback,
                        Transform::default(),
                        Visibility::Inherited,
                    ))
                    .with_children(|body| {
                        if vehicle.kind == VehicleKind::GKlasse {
                            spawn_g_klasse(body, &assets);
                        } else {
                            spawn_cessna(body, &assets, id);
                        }
                    });
            });
        });
    }
}

/// 4,7 × 1,9 × 2 m, Front bei -Z, Boden bei Y = 0.
fn spawn_g_klasse(p: &mut ChildSpawnerCommands, a: &TransportAssets) {
    p.spawn(block(a, &a.green, [0.0, 0.8, 0.0], [1.8, 0.7, 4.5]));
    p.spawn(block(a, &a.glass, [0.0, 1.5, 0.65], [1.66, 0.75, 3.0]));
    p.spawn(block(a, &a.green, [0.0, 1.95, 0.65], [1.76, 0.1, 3.14]));
    for x in [-0.82, 0.82] {
        for z in [-0.85, 0.35, 1.35, 2.15] {
            p.spawn(block(a, &a.green, [x, 1.5, z], [0.1, 0.8, 0.12]));
        }
        for z in [-1.45, 1.4] {
            p.spawn(wheel(a, [x, 0.4, z], 0.4, 0.26));
        }
        p.spawn(block(
            a,
            &a.light,
            [x * 0.8, 0.95, -2.27],
            [0.25, 0.25, 0.06],
        ));
        p.spawn(block(a, &a.red, [x * 0.9, 0.95, 2.27], [0.15, 0.25, 0.06]));
    }
    for z in [-2.28, 2.28] {
        p.spawn(block(a, &a.metal, [0.0, 0.55, z], [1.84, 0.2, 0.14]));
    }
}

/// 8,3 m lang, 11 m Spannweite, 2,7 m hoch, Nase bei -Z.
fn spawn_cessna(p: &mut ChildSpawnerCommands, a: &TransportAssets, id: VehicleId) {
    // Rumpf, Motorhaube, Kabine, Heckausleger
    p.spawn(block(a, &a.white, [0.0, 1.25, -0.6], [1.1, 0.9, 3.4]));
    p.spawn(block(a, &a.red, [0.0, 1.3, -2.75], [0.95, 0.75, 0.9]));
    p.spawn(block(a, &a.glass, [0.0, 1.95, -0.3], [1.04, 0.55, 2.4]));
    p.spawn(block(a, &a.white, [0.0, 1.5, 2.95], [0.55, 0.55, 3.9]));
    // Hochdecker mit Streben
    p.spawn(block(a, &a.white, [0.0, 2.3, -0.4], [11.0, 0.16, 1.5]));
    for side in [-1.0, 1.0] {
        p.spawn(block(
            a,
            &a.red,
            [side * 5.1, 2.3, -0.4],
            [0.82, 0.18, 1.52],
        ));
        let (from, to) = (
            Vec3::new(side * 0.55, 1.0, -0.4),
            Vec3::new(side * 2.8, 2.25, -0.4),
        );
        let along = to - from;
        p.spawn((
            Mesh3d(a.cube.clone()),
            MeshMaterial3d(a.metal.clone()),
            Transform::from_translation((from + to) / 2.0)
                .with_rotation(Quat::from_rotation_arc(Vec3::X, along.normalize()))
                .with_scale(Vec3::new(along.length(), 0.07, 0.14)),
        ));
        // Hauptfahrwerk
        p.spawn(block(
            a,
            &a.metal,
            [side * 0.8, 0.55, 0.3],
            [0.08, 0.75, 0.12],
        ));
        p.spawn(block(
            a,
            &a.metal,
            [side * 0.95, 0.25, 0.3],
            [0.4, 0.06, 0.1],
        ));
        p.spawn(wheel(a, [side * 1.2, 0.24, 0.3], 0.24, 0.16));
    }
    // Bugrad
    p.spawn(block(a, &a.metal, [0.0, 0.65, -2.5], [0.08, 0.7, 0.08]));
    p.spawn(wheel(a, [0.0, 0.2, -2.5], 0.2, 0.14));
    // Leitwerk
    p.spawn(block(a, &a.white, [0.0, 1.7, 4.35], [3.4, 0.09, 1.0]));
    p.spawn(block(a, &a.red, [0.0, 2.1, 4.4], [0.1, 1.2, 1.0]));
    // Propeller
    p.spawn((
        Propeller(id),
        Transform::from_xyz(0.0, 1.3, -3.28),
        Visibility::default(),
    ))
    .with_children(|hub| {
        hub.spawn(block(a, &a.metal, [0.0, 0.0, 0.0], [0.22, 0.22, 0.16]));
        hub.spawn(block(a, &a.rubber, [0.0, 0.0, -0.05], [1.9, 0.14, 0.04]));
    });
}

/// Neigung und Propeller, allein aus dem replizierten Fahrzeugstand.
fn animate_cessna(
    time: Res<Time>,
    fleet: Res<Fleet>,
    mut bodies: Query<(&CessnaBody, &mut Transform)>,
    mut propellers: Query<(&Propeller, &mut Transform), Without<CessnaBody>>,
) {
    let dt = time.delta_secs();
    for (body, mut transform) in &mut bodies {
        let Some(vehicle) = fleet.all.get(&body.0) else {
            continue;
        };
        let target = if vehicle.flying && vehicle.driver.is_some() {
            Quat::from_rotation_x(vehicle.intent.climb.clamp(-1.0, 1.0) * 0.2)
                * Quat::from_rotation_z(-vehicle.intent.steer.clamp(-1.0, 1.0) * 0.45)
        } else {
            Quat::IDENTITY
        };
        if transform.rotation != target {
            transform.rotation = transform.rotation.slerp(target, 1.0 - (-4.0 * dt).exp());
        }
    }
    for (propeller, mut transform) in &mut propellers {
        let Some(vehicle) = fleet.all.get(&propeller.0) else {
            continue;
        };
        if vehicle.flying || vehicle.driver.is_some() {
            let spin = 12.0 + vehicle.speed.abs() as f32 * 0.4;
            transform.rotate_local_z(-spin * dt);
        }
    }
}

// ---------- Hinweis ----------

fn show_hint(
    local: Res<LocalPlayer>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
    mut lines: ResMut<HudLines>,
) {
    let vehicle = players
        .get(local.0)
        .and_then(|player| player.vehicle)
        .and_then(|id| fleet.all.get(&id));
    let text = match vehicle {
        Some(v) if v.kind == VehicleKind::GKlasse => {
            Some("G-Klasse: vorläufiger Transportbetrieb ohne Verbrauch".to_string())
        }
        Some(v) if v.kind == VehicleKind::Cessna => {
            let hint = if v.flying {
                let height = if let Some(contact) =
                    super::terrain_contact::VolumeContact::new(&grid, ice.as_deref())
                {
                    super::terrain_contact::flight_floor(
                        &contact,
                        contact.profile().strata.fahrwerk.vehicle(v.kind),
                        v.pos,
                        v.forward,
                    )
                    .map_or(0.0, |f| (v.pos.length() - f).max(0.0))
                } else {
                    (v.pos.length() - grid.radius()).max(0.0)
                };
                format!("Höhe {height:.0} m, R steigen, F sinken und landen")
            } else {
                let lift = v.max_speed_upgraded(&values,powertrain.as_deref()).unwrap_or(0.) * ABHEBE_ANTEIL;
                format!("Abheben mit R ab {lift:.0} m/s")
            };
            Some(format!(
                "Cessna: vorläufiger Transportbetrieb ohne Verbrauch\n{hint}"
            ))
        }
        _ => None,
    };
    if lines.0.get(HUD_KEY) != text.as_ref() {
        match text {
            Some(text) => lines.set(HUD_KEY, text),
            None => lines.clear(HUD_KEY),
        }
    }
}

fn clear_hint(mut lines: ResMut<HudLines>) {
    lines.clear(HUD_KEY);
}

#[cfg(test)]
mod volume_traversal_tests {
    use super::*;
    use crate::{
        economy::ledger::Ledger,
        planet::excavation::VolumeHit,
        tools::thermal,
        vehicles::fleet::vehicle_supply_tests::{clock, vehicle},
    };
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn real_parked_road_vehicle_resettles_to_confirmed_melted_starter_ground() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let radius = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let heading = up.any_orthonormal_vector();
        let mut car = vehicle(VehicleKind::GKlasse, up * radius);
        car.forward = heading;
        let id = car.id;
        let mut ledger = Ledger::default();
        let volume = ice.volume_mut().unwrap();
        // Opt-in headless exercise of the real E97 path over a footprint,
        // with ordinary thermal equipment profile, not an inserted hole or pose.
        let area = std::f64::consts::PI * 3.0 * 3.0;
        let thermal = thermal::vehicle_hit(&volume.profile, "raumschiff", area).unwrap();
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::GUEST),
                shape: HitShape::Disc {
                    center: up,
                    radius_m: 3.0,
                },
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        };
        volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        let actual = volume.outer_radius(&grid, up).unwrap();
        assert!(actual < radius, "real ice was removed");
        let contact = super::super::terrain_contact::VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = contact
            .profile()
            .strata
            .fahrwerk
            .vehicle(VehicleKind::GKlasse);
        let support =
            super::super::terrain_contact::support_frame(&contact, spec, up, heading).unwrap();
        assert!(
            support.radius_m < radius,
            "entire wheel footprint was lowered"
        );
        let mut fleet = Fleet::default();
        fleet.all.insert(id, car);
        let mut w = World::new();
        w.insert_resource(values);
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(fleet);
        w.insert_resource(clock());
        w.init_resource::<RoadGearboxes>();
        w.run_system_once(move_transports).unwrap();
        let car = &w.resource::<Fleet>().all[&id];
        assert!(car.pos.normalize().distance(up) < 1e-8);
        assert!((car.pos.length() - support.radius_m).abs() < 1e-6);
        assert_eq!(car.speed, 0.0);
        assert!(!car.working);
    }
}
