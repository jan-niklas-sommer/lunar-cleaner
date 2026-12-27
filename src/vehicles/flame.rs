//! Unimog und Hovercraft: Fahrverhalten, Tanken, Frontbrenner und Blockout.
//!
//! Die Brennerlinie liegt `front_m` vor dem Referenzpunkt. Aus ihrer Bewegung
//! entsteht die Spur, an derselben Stelle steht der sichtbare Feuerstreifen.

use super::{
    drive::{VehicleVisual, begin_vehicle_tick, drive_road_upgraded, drive_surface},
    fleet::{Driver, Fleet, Vehicle, VehicleKind},
    gearbox::RoadGearboxes,
};
use crate::{
    balancing::Balancing,
    input::HudLines,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, LocalPlayer, RoundSetup, SimSet, SnapshotEpoch, TickHits, types::*},
    supply::{
        gas::GasNetwork,
        placement::{Building, Buildings},
    },
    tools::{thermal, use_tool::arc_m},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::BTreeMap;

/// Vorläufig, gewünscht als `versorgung.tanktempo_max_m_pro_s`.
const TANKTEMPO_MAX_M_PRO_S: f64 = 2.0;
/// Vorläufig, gewünscht als `fahrzeuge.hovercraft.rutschen_s`:
/// Zeit, in der seitliches Rutschen auf etwa ein Drittel abklingt.
const RUTSCHEN_S: f64 = 0.6;
/// Vorläufig, gewünscht als `fahrzeuge.hovercraft.schwebehoehe_m`.
const SCHWEBEHOEHE_M: f64 = 0.5;

/// Kürzere Wege sammeln, bevor ein Treffer entsteht.
const MIN_LANE_M: f64 = 0.1;
/// Ab diesem Anteil erscheint der Hinweis auf einen fast leeren Tank.
const TANK_LOW: f64 = 0.2;
const HUD_KEY: &str = "fahrzeug_tank";

/// Abstand der Brennerlinie vor dem Referenzpunkt. `None` ohne Flammenwerfer.
fn front_m(kind: VehicleKind) -> Option<f64> {
    match kind {
        VehicleKind::Unimog => Some(3.4),
        VehicleKind::Hovercraft => Some(5.0),
        _ => None,
    }
}

fn altitude_m(kind: VehicleKind) -> f64 {
    if kind == VehicleKind::Hovercraft {
        SCHWEBEHOEHE_M
    } else {
        0.0
    }
}

pub struct FlameVehiclesPlugin;

impl Plugin for FlameVehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Trails>()
            .init_resource::<Drift>()
            .add_systems(RoundSetup, reset)
            .add_systems(Startup, create_assets)
            .add_systems(
                FixedUpdate,
                (
                    drive.in_set(SimSet::Movement).after(begin_vehicle_tick),
                    refuel.in_set(SimSet::Systems),
                    burn.in_set(SimSet::Tools),
                ),
            )
            .add_systems(
                Update,
                (update_models, animate, tank_hint).run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), clear_hint);
    }
}

/// Angefangene Spuren je Fahrzeug. Nur beim Host.
#[derive(Resource, Default)]
struct Trails(BTreeMap<VehicleId, Trail>);

/// Tatsächliche Geschwindigkeit der rutschenden Hovercrafts. Nur beim Host.
#[derive(Resource, Default)]
struct Drift(BTreeMap<VehicleId, DVec3>);

fn reset(mut trails: ResMut<Trails>, mut drift: ResMut<Drift>) {
    trails.0.clear();
    drift.0.clear();
}

// ---------------------------------------------------------------- Bewegung

fn drive(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    mut fleet: ResMut<Fleet>,
    mut drift: ResMut<Drift>,
    mut gearboxes: ResMut<RoadGearboxes>,
    ice: Option<Res<IceWorld>>,
    home: Option<Res<crate::game::home_base::HomeBase>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
) {
    use super::terrain_contact::{VolumeContact, constrain_ground_station};
    let dt = time.delta_secs_f64();
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    if dt <= 0.0 {
        return;
    }
    let mut changed = false;
    let mut gearbox_changed = false;
    for vehicle in fleet.bypass_change_detection().all.values_mut() {
        if front_m(vehicle.kind).is_none() {
            continue;
        }
        let altitude = altitude_m(vehicle.kind);
        let slide = drift.0.get(&vehicle.id).copied().unwrap_or_default();
        let parked = vehicle.speed.abs() < 1e-3
            && vehicle.intent.throttle == 0.0
            && vehicle.intent.steer == 0.0
            && slide == DVec3::ZERO
            && (vehicle.pos.length() - grid.radius() - altitude).abs() < 1e-3;
        if parked && vehicle.kind != VehicleKind::Unimog && terrain.is_none() {
            continue;
        }
        let before = vehicle.clone();
        let Ok(max_speed)=vehicle.max_speed_upgraded(&values,powertrain.as_deref())else{continue;};
        if vehicle.kind == VehicleKind::Unimog {
            let Ok(change)=drive_road_upgraded(vehicle,grid.radius(),&values,gearboxes.bypass_change_detection(),powertrain.as_deref(),dt)else{continue;};
            gearbox_changed|=change;
        } else {
            drive_surface(vehicle, grid.radius(), max_speed, altitude, dt);
        }
        if vehicle.kind == VehicleKind::Hovercraft {
            let slide = glide(vehicle, &before, slide, max_speed, dt);
            if slide == DVec3::ZERO {
                drift.0.remove(&vehicle.id);
            } else {
                drift.0.insert(vehicle.id, slide);
            }
        }
        if let Some(contact) = &terrain {
            let result = constrain_ground_station(contact,home.as_deref(),&before,vehicle,dt);
            if result.blocked.is_some() || !result.supported {
                drift.0.remove(&vehicle.id);
            }
            if vehicle.kind == VehicleKind::Unimog {
                gearbox_changed |= gearboxes
                    .bypass_change_detection()
                    .contact_speed_upgraded(vehicle,&values,powertrain.as_deref()).unwrap_or(false);
            }
        }
        changed |= *vehicle != before;
    }
    if changed {
        fleet.set_changed();
    }
    if gearbox_changed {
        gearboxes.set_changed();
    }
}

/// Ersetzt die spurtreue Bewegung durch eine rutschende: der Schwung quer zur
/// neuen Fahrtrichtung klingt erst allmählich ab. Liefert die neue
/// Geschwindigkeit, sie wirkt beim nächsten Lenken als Schwung weiter.
fn glide(vehicle: &mut Vehicle, before: &Vehicle, old: DVec3, max_speed: f64, dt: f64) -> DVec3 {
    let up = before.pos.normalize();
    let tangent = |v: DVec3, up: DVec3| v - up * v.dot(up);
    let forward = tangent(vehicle.forward, up).normalize_or_zero();
    let old = tangent(old, up);
    let side = (old - forward * old.dot(forward)) * (-dt / RUTSCHEN_S).exp();
    let velocity = (forward * vehicle.speed + side).clamp_length_max(max_speed);
    if velocity.length() < 0.02 {
        return DVec3::ZERO;
    }
    let height = vehicle.pos.length();
    vehicle.pos = (before.pos + velocity * dt).normalize() * height;
    let up = vehicle.pos.normalize();
    vehicle.forward = tangent(vehicle.forward, up).normalize_or(vehicle.forward);
    tangent(velocity, up)
}

// ------------------------------------------------------------------ Tanken

/// Transient host-only ordering shared by the two existing immediate
/// refuelling callers. No persistent state, extra budget or network schema.
/// Start after the last *first successful* consumer, not after an invalid,
/// merely attempted or out-of-range request. A stable group sharing one
/// scarce source therefore rotates its first real opportunity across ticks.
#[derive(Default)]
pub(super) struct SupplyTurn {
    epoch: Option<u64>,
    first_served: Option<VehicleId>,
}

#[derive(Clone, Copy)]
pub(super) struct SupplyDemand {
    pub(super) id: VehicleId,
    pub(super) pos: DVec3,
    pub(super) capacity: f64,
    pub(super) wanted: f64,
}

impl SupplyTurn {
    pub(super) fn order(&mut self, epoch: Option<u64>, eligible: &mut [SupplyDemand]) {
        if self.epoch != epoch {
            self.epoch = epoch;
            self.first_served = None;
        }
        eligible.sort_by_key(|d| d.id);
        if let Some(after) = self.first_served {
            let start = eligible.partition_point(|d| d.id <= after);
            if start < eligible.len() {
                eligible.rotate_left(start);
            }
            // If every current eligible ID precedes the previous winner,
            // wrap to the lowest. Removed/moving/full IDs do not get slots.
        }
    }

    pub(super) fn finish(&mut self, first_positive: Option<VehicleId>) {
        if first_positive.is_some() {
            self.first_served = first_positive;
        }
    }
}

/// Shared numeric demand guard. Keep each existing caller's speed limit and
/// minimum demand; geometry/readiness is still authoritative at the caller.
pub(super) fn supply_need(
    vehicle: &Vehicle,
    values: &Balancing,
    max_speed: f64,
    min_wanted: f64,
    research: Option<&crate::economy::research::ResearchState>,
    powertrain:Option<&super::powertrain_parts::PowertrainState>,
) -> Option<(DVec3, f64, f64)> {
    if !vehicle.speed.is_finite()
        || vehicle.speed.abs() > max_speed
        || !vehicle.energy.is_finite()
        || vehicle.energy < 0.0
    {
        return None;
    }
    let direction = vehicle.pos.try_normalize()?;
    let capacity=vehicle.capacity_upgraded(values,research,powertrain).ok()?;
    let wanted = capacity - vehicle.energy;
    (capacity.is_finite() && capacity > 0.0 && wanted.is_finite() && wanted > min_wanted)
        .then_some((direction, capacity, wanted))
}

fn refuel(
    time: Res<Time>,
    values: Res<Balancing>,
    buildings: Res<Buildings>,
    mut gas: ResMut<GasNetwork>,
    mut fleet: ResMut<Fleet>,
    mut transfers: Option<ResMut<crate::fx::machines::MachineSupplyTick>>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    research: Option<Res<crate::economy::research::ResearchState>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
    mut turn: Local<SupplyTurn>,
) {
    let dt = time.delta_secs_f64();
    if !dt.is_finite() || dt <= 0.0 {
        return;
    }
    let contact = grid
        .as_deref()
        .and_then(|g| super::terrain_contact::VolumeContact::new(g, ice.as_deref()));
    // Collect only physically/numerically eligible vehicles. Unoccupied but
    // safely parked machines retained their existing automatic refuel rule.
    let mut eligible = Vec::new();
    for (&id, vehicle) in &fleet.all {
        if id != vehicle.id || front_m(vehicle.kind).is_none() || vehicle.flying {
            continue;
        }
        let Some((direction, capacity, wanted)) = supply_need(
            vehicle,
            &values,
            TANKTEMPO_MAX_M_PRO_S,
            1e-9,
            research.as_deref().filter(|_| contact.is_some()),
            powertrain.as_deref(),
        ) else {
            continue;
        };
        let pos = if let Some(t) = contact.as_ref() {
            if !vehicle.intent.steer.is_finite() || !super::terrain_contact::work_ready(t, vehicle)
            {
                continue;
            }
            let spec = t.profile().strata.fahrwerk.vehicle(vehicle.kind);
            let Some(frame) = super::terrain_contact::vehicle_support_frame(
                t,
                spec,
                vehicle.kind,
                vehicle.pos,
                vehicle.forward,
                f64::from(vehicle.intent.steer),
            ) else {
                continue;
            };
            direction * frame.radius_m
        } else {
            vehicle.pos
        };
        if pos.try_normalize().is_none() {
            continue;
        }
        eligible.push(SupplyDemand {
            id,
            pos,
            capacity,
            wanted,
        });
    }
    turn.order(epoch.as_ref().map(|e| e.0), &mut eligible);
    let mut first_positive = None;
    let mut changed = false;
    for demand in eligible {
        let Some(vehicle) = fleet.bypass_change_detection().all.get_mut(&demand.id) else {
            continue;
        };
        let got = gas
            .bypass_change_detection()
            .request_at(
                &buildings,
                &values,
                demand.pos,
                demand.wanted,
                dt,
                contact.is_some(),
            )
            .min(demand.wanted);
        if got > 0.0 {
            vehicle.energy = (vehicle.energy + got).min(demand.capacity);
            if let Some(tick) = transfers.as_mut() {
                tick.record(vehicle.id, got);
            }
            first_positive.get_or_insert(demand.id);
            changed = true;
        }
    }
    turn.finish(first_positive);
    if changed {
        fleet.set_changed();
    }
}

// ----------------------------------------------------------------- Brenner

/// Brennerlinie zwischen zwei Ticks, Einheitsvektoren zur Oberfläche.
#[derive(Clone, Copy, Debug)]
struct Trail {
    /// Bis hier ist die Spur schon als Treffer gemeldet
    from: DVec3,
    /// Brenner am Ende des letzten Ticks
    last: DVec3,
    /// Richtung des letzten Treffers
    heading: Option<DVec3>,
}

fn burner_dir(pos: DVec3, forward: DVec3, front_m: f64) -> DVec3 {
    (pos + forward * front_m).normalize()
}

impl Trail {
    fn start(at: DVec3) -> Self {
        Self {
            from: at,
            last: at,
            heading: None,
        }
    }

    /// Bewegt den Brenner nach `to`; nur der Anteil `burning` (0..=1) des Weges
    /// brennt. Liefert Anfang und Ende der fälligen Bahn.
    fn advance(
        &mut self,
        to: DVec3,
        burning: f64,
        width_m: f64,
        radius_m: f64,
    ) -> Option<(DVec3, DVec3)> {
        let end = self.last.lerp(to, burning).normalize();
        self.last = to;
        let way = (end - self.from) * radius_m;
        let length = way.length();
        // Beim Erlöschen auch einen kurzen Rest noch melden.
        if length < 1e-6 || (length < MIN_LANE_M && burning >= 1.0) {
            return None;
        }
        let heading = way / length;
        // Bahnen enden gerade. In Kurven bliebe außen ein Keil Eis stehen,
        // deshalb beginnt die nächste Bahn um dessen Tiefe weiter hinten.
        let overlap = match self.heading {
            Some(old) if old.dot(heading) > 0.5 => old.cross(heading).length() * width_m / 2.0,
            _ => 0.0,
        };
        let from = (self.from * radius_m - heading * overlap).normalize();
        self.from = end;
        self.heading = Some(heading);
        Some((from, end))
    }
}

fn burn(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    mut fleet: ResMut<Fleet>,
    ice: Option<Res<IceWorld>>,
    mut trails: ResMut<Trails>,
    mut hits: ResMut<TickHits>,
    research: Option<Res<crate::economy::research::ResearchState>>,
) {
    let dt = time.delta_secs_f64();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let contact = super::terrain_contact::VolumeContact::new(&grid, ice.as_deref());
    let mut changed = false;
    for vehicle in fleet.bypass_change_detection().all.values_mut() {
        let Some(front) = front_m(vehicle.kind) else {
            continue;
        };
        let on = vehicle.intent.work
            && vehicle.driver.is_some()
            && vehicle.energy > 0.0
            && contact
                .as_ref()
                .is_none_or(|c| super::terrain_contact::work_ready(c, vehicle));
        if on != vehicle.working {
            vehicle.working = on;
            changed = true;
        }
        if !on {
            trails.0.remove(&vehicle.id);
            continue;
        }
        let need = vehicle.work_demand_researched(
            vehicle.settings(&values).gas_l_pro_s.unwrap_or(0.0) * dt,
            research.as_deref().filter(|_| volume.is_some()),
        );
        let burning = if need > vehicle.energy {
            vehicle.energy / need
        } else {
            1.0
        };
        if need > 0.0 {
            vehicle.energy = (vehicle.energy - need).max(0.0);
            changed = true;
        }

        let width_m = vehicle.width_m(&values);
        let trail = trails
            .0
            .entry(vehicle.id)
            .or_insert_with(|| Trail::start(burner_dir(vehicle.last_pos, vehicle.forward, front)));
        let to = burner_dir(vehicle.pos, vehicle.forward, front);
        let unexpanded_from = trail.from;
        if let Some((from, to)) = trail.advance(to, burning, width_m, grid.radius()) {
            // Wirklicher Weg der Brennerlinie bis zum anteiligen Endpunkt.
            // Geometrischer Kurvenüberlapp ist keine zusätzliche Leistung.
            let worked_m2 = width_m * arc_m(unexpanded_from, to, grid.radius());
            match volume
                .map(|v| thermal::vehicle_hit(&v.profile, vehicle.kind.key(), worked_m2))
                .transpose()
            {
                Ok(thermal) => hits.0.push(SurfaceHit {
                    cause: Cause::Vehicle(vehicle.id),
                    shape: HitShape::Lane { from, to, width_m },
                    max_area_m2: None,
                    thermal,
                }),
                Err(reason) => error!("Brenner-Wärmeangebot verworfen: {reason}"),
            }
        }
        if burning < 1.0 {
            trails.0.remove(&vehicle.id);
        }
    }
    if changed {
        fleet.set_changed();
    }
}

// -------------------------------------------------------------- Darstellung

#[derive(Resource)]
struct FlameAssets {
    cube: Handle<Mesh>,
    /// Achse längs Y, Radius und Höhe 1
    cylinder: Handle<Mesh>,
    cone: Handle<Mesh>,
    orange: Handle<StandardMaterial>,
    blue: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    tank: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    strip: Handle<StandardMaterial>,
    flame: Handle<StandardMaterial>,
}

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut paint = |r, g, b, unlit| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            perceptual_roughness: 0.8,
            unlit,
            ..default()
        })
    };
    commands.insert_resource(FlameAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cylinder: meshes.add(Cylinder::new(1.0, 1.0)),
        cone: meshes.add(Cone::new(1.0, 1.0)),
        orange: paint(0xE8, 0x7A, 0x1E, false),
        blue: paint(0x2C, 0x6F, 0xC4, false),
        dark: paint(0x22, 0x24, 0x2A, false),
        glass: paint(0x7F, 0xC4, 0xE0, false),
        tank: paint(0xD8, 0x3A, 0x34, false),
        metal: paint(0x9A, 0xA2, 0xAC, false),
        strip: paint(0xFF, 0x6A, 0x14, true),
        flame: paint(0xFF, 0xC8, 0x3C, true),
    });
}

/// Gebauter Stand an der Wurzel eines Fahrzeugs.
#[derive(Component)]
struct FlameModel {
    kind: VehicleKind,
    body: Entity,
}

/// Sichtbares Feuer, nur bei `working`.
#[derive(Component)]
struct Fire(VehicleId);

/// Breitenabhängige echte Spur und Fallbackbalken; ohne Modell-Neuladen.
#[derive(Component)]
struct WidthMesh(VehicleId);

/// Einzelne züngelnde Flamme mit Grundhöhe und Phase.
#[derive(Component)]
struct Tongue {
    vehicle: VehicleId,
    index: usize,
    count: usize,
    height: f32,
    phase: f32,
}

#[derive(Component)]
struct Propeller(VehicleId);

/// Legt fehlende Modelle an. Ausbaubreite verändert nur die Bauteile.
/// Bewegen und Entfernen der Wurzel übernimmt `vehicles::drive`.
fn update_models(
    mut commands: Commands,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    origin: Res<WorldOrigin>,
    assets: Res<FlameAssets>,
    mut models: Query<(Entity, &VehicleVisual, &mut FlameModel)>,
    visuals: Query<&VehicleVisual>,
) {
    for (root, visual, mut model) in &mut models {
        let Some(vehicle) = fleet.all.get(&visual.0) else {
            continue;
        };
        let width_m = vehicle.width_m(&values);
        // Der ModelSlot bleibt über alle Ausbaustufen erhalten, damit keine
        // Blockout-Überblendung oder ein erneuter Szenenimport ausgelöst wird.
        if front_m(vehicle.kind).is_none() || model.kind == vehicle.kind {
            continue;
        }
        commands.entity(model.body).despawn();
        let body = spawn_body(&mut commands, &assets, vehicle, width_m);
        commands.entity(root).add_child(body);
        *model = FlameModel {
            kind: vehicle.kind,
            body,
        };
    }
    for vehicle in fleet.all.values() {
        if front_m(vehicle.kind).is_none() || visuals.iter().any(|v| v.0 == vehicle.id) {
            continue;
        }
        let width_m = vehicle.width_m(&values);
        let body = spawn_body(&mut commands, &assets, vehicle, width_m);
        commands
            .spawn((
                VehicleVisual(vehicle.id),
                FlameModel {
                    kind: vehicle.kind,
                    body,
                },
                AbsolutePosition(vehicle.pos),
                Transform::from_translation(render_translation(vehicle.pos, origin.0))
                    .looking_to(vehicle.forward.as_vec3(), vehicle.pos.normalize().as_vec3()),
                Visibility::default(),
                DespawnOnExit(GameState::Playing),
            ))
            .add_child(body);
    }
}

fn spawn_body(commands: &mut Commands, a: &FlameAssets, vehicle: &Vehicle, width_m: f64) -> Entity {
    let id = vehicle.id;
    let w = width_m as f32;
    let front = front_m(vehicle.kind).unwrap_or(0.0) as f32;
    let ground = -altitude_m(vehicle.kind) as f32;
    commands
        .spawn((Transform::default(), Visibility::default()))
        .with_children(|body| {
            body.spawn(crate::models::work::slot(vehicle))
                .with_children(|slot| {
                    slot.spawn((
                        crate::models::registry::ModelFallback,
                        Transform::default(),
                        Visibility::Inherited,
                    ))
                    .with_children(|body| {
                        let mut part = |mesh: &Handle<Mesh>,
                                        material: &Handle<StandardMaterial>,
                                        t| {
                            body.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), t));
                        };
                        // Quader: Mitte und Kantenlängen
                        let block = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| {
                            Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz))
                        };
                        // Zylinder längs X oder Z: Mitte, Radius, Länge
                        let along_x = |x: f32, y: f32, z: f32, r: f32, l: f32| {
                            Transform::from_xyz(x, y, z)
                                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                                .with_scale(Vec3::new(r, l, r))
                        };
                        let along_z = |x: f32, y: f32, z: f32, r: f32, l: f32| {
                            Transform::from_xyz(x, y, z)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
                                .with_scale(Vec3::new(r, l, r))
                        };
                        if vehicle.kind == VehicleKind::Unimog {
                            part(&a.cube, &a.dark, block(0.0, 0.95, 0.0, 1.1, 0.3, 5.2));
                            part(&a.cube, &a.orange, block(0.0, 1.9, -1.5, 2.1, 1.7, 1.8));
                            part(&a.cube, &a.glass, block(0.0, 2.25, -2.41, 1.8, 0.7, 0.06));
                            part(&a.cube, &a.glass, block(0.0, 2.25, -1.6, 2.14, 0.6, 0.9));
                            part(&a.cube, &a.metal, block(0.0, 1.2, 1.1, 2.2, 0.2, 3.0));
                            part(&a.cylinder, &a.tank, along_z(0.0, 2.0, 1.1, 0.75, 2.7));
                            for (x, z) in [(-1.0, -1.6), (1.0, -1.6), (-1.0, 1.6), (1.0, 1.6)] {
                                part(&a.cylinder, &a.dark, along_x(x, 0.65, z, 0.65, 0.5));
                                part(&a.cylinder, &a.metal, along_x(x, 0.65, z, 0.28, 0.54));
                            }
                            // Ausleger zum Frontbalken
                            for x in [-0.6, 0.6] {
                                part(&a.cube, &a.metal, block(x, 0.75, -2.95, 0.15, 0.15, 1.0));
                            }
                        } else {
                            part(&a.cube, &a.dark, block(0.0, 0.1, 0.0, 5.4, 0.9, 8.0));
                            part(&a.cube, &a.blue, block(0.0, 0.7, 0.0, 4.8, 0.4, 7.6));
                            part(&a.cube, &a.blue, block(0.0, 1.6, -1.8, 2.6, 1.5, 2.6));
                            part(&a.cube, &a.glass, block(0.0, 1.85, -3.11, 2.3, 0.7, 0.06));
                            for x in [-1.3, 1.3] {
                                part(&a.cylinder, &a.tank, along_z(x, 1.35, 1.2, 0.45, 2.4));
                            }
                            part(&a.cube, &a.metal, block(0.0, 1.5, 3.0, 0.4, 1.5, 0.5));
                            part(&a.cylinder, &a.metal, along_z(0.0, 2.2, 3.2, 0.25, 0.7));
                            for x in [-1.0, 1.0] {
                                part(&a.cube, &a.metal, block(x, 0.75, -4.4, 0.2, 0.2, 1.4));
                            }
                        }
                        // Brennerbalken in echter Auftaubreite
                        body.spawn((
                            WidthMesh(id),
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(a.metal.clone()),
                            block(0.0, ground + 0.75, -front, w, 0.2, 0.25),
                        ));

                        if vehicle.kind == VehicleKind::Hovercraft {
                            body.spawn((
                                Propeller(id),
                                Transform::from_xyz(0.0, 2.2, 3.65),
                                Visibility::default(),
                            ))
                            .with_children(|hub| {
                                for size in [Vec3::new(3.0, 0.25, 0.08), Vec3::new(0.25, 3.0, 0.08)]
                                {
                                    hub.spawn((
                                        Mesh3d(a.cube.clone()),
                                        MeshMaterial3d(a.dark.clone()),
                                        Transform::from_scale(size),
                                    ));
                                }
                            });
                        }
                    });
                });
            body.spawn((
                Fire(id),
                Transform::from_xyz(0.0, ground, -front),
                Visibility::Hidden,
            ))
            .with_children(|fire| {
                fire.spawn((
                    WidthMesh(id),
                    Mesh3d(a.cube.clone()),
                    MeshMaterial3d(a.strip.clone()),
                    Transform::from_xyz(0.0, 0.1, 0.0).with_scale(Vec3::new(w, 0.15, 0.8)),
                ));
                // Flammen füllen die Breite, ohne über sie hinauszuragen.
                let count = 12;
                let step = w / count as f32;
                for i in 0..count {
                    let height = 0.65;
                    fire.spawn((
                        Tongue {
                            vehicle: id,
                            index: i,
                            count,
                            height,
                            phase: i as f32 * 1.7,
                        },
                        Mesh3d(a.cone.clone()),
                        MeshMaterial3d(a.flame.clone()),
                        Transform::from_xyz(
                            (i as f32 + 0.5) * step - w / 2.0,
                            0.15 + height / 2.0,
                            0.0,
                        )
                        .with_scale(Vec3::new(step * 0.45, height, 0.35)),
                    ));
                }
            });
        })
        .id()
}

fn animate(
    time: Res<Time>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    mut fires: Query<(&Fire, &mut Visibility), Without<Tongue>>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    mut tongues: Query<
        (
            &Tongue,
            &mut Transform,
            &InheritedVisibility,
            &mut Visibility,
        ),
        (
            Without<Propeller>,
            Without<MainCamera>,
            Without<Fire>,
            Without<WidthMesh>,
        ),
    >,
    mut propellers: Query<
        (&Propeller, &mut Transform),
        (Without<Tongue>, Without<MainCamera>, Without<WidthMesh>),
    >,
    mut widths: Query<
        (&WidthMesh, &mut Transform),
        (Without<Tongue>, Without<Propeller>, Without<MainCamera>),
    >,
) {
    for (fire, mut visibility) in &mut fires {
        let on = fleet.all.get(&fire.0).is_some_and(|v| v.working);
        visibility.set_if_neq(if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let t = time.elapsed_secs_wrapped();
    let eye = camera
        .single()
        .ok()
        .map(|camera| origin.absolute(camera.translation));
    for (width, mut transform) in &mut widths {
        if let Some(v) = fleet.all.get(&width.0) {
            let actual = v.width_m(&values) as f32;
            if transform.scale.x != actual {
                transform.scale.x = actual;
            }
        }
    }
    for (tongue, mut transform, visible, mut visibility) in &mut tongues {
        if let Some(v) = fleet.all.get(&tongue.vehicle) {
            let width = v.width_m(&values) as f32;
            let step = width / tongue.count as f32;
            transform.translation.x = (tongue.index as f32 + 0.5) * step - width * 0.5;
            transform.scale.x = step * 0.45;
        }
        let near = eye.is_none_or(|p| {
            fleet
                .all
                .get(&tongue.vehicle)
                .is_some_and(|v| p.distance(v.pos) < 125.0)
        });
        visibility.set_if_neq(if near || tongue.index % 3 == 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if visible.get() && (near || tongue.index % 3 == 0) {
            let height = tongue.height * (0.8 + 0.3 * (t * 14.0 + tongue.phase).sin());
            transform.scale.y = height;
            transform.translation.y = 0.15 + height / 2.0;
        }
    }
    for (propeller, mut transform) in &mut propellers {
        if fleet
            .all
            .get(&propeller.0)
            .is_some_and(|v| v.driver.is_some())
        {
            transform.rotate_local_z(20.0 * time.delta_secs());
        }
    }
}

/// Tankanzeige für den lokalen Fahrer. Die eingebaute Schrift kennt keine
/// Umlaute und Sonderzeichen, die Texte kommen ohne sie aus.
fn tank_hint(
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    buildings: Res<Buildings>,
    gas: Res<GasNetwork>,
    research: Option<Res<crate::economy::research::ResearchState>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
    mut hud: ResMut<HudLines>,
) {
    let text = fleet
        .all
        .values()
        .find(|v| v.driver == Some(Driver::Player(local.0)) && front_m(v.kind).is_some())
        .map(|v| tank_text(v, &values, &buildings, &gas, research.as_deref(),powertrain.as_deref()));
    if hud.0.get(HUD_KEY) == text.as_ref() {
        return;
    }
    match text {
        Some(text) => hud.set(HUD_KEY, text),
        None => hud.clear(HUD_KEY),
    }
}

fn clear_hint(mut hud: ResMut<HudLines>) {
    hud.clear(HUD_KEY);
}

fn tank_text(
    vehicle: &Vehicle,
    values: &Balancing,
    buildings: &Buildings,
    gas: &GasNetwork,
    research: Option<&crate::economy::research::ResearchState>,
    powertrain:Option<&super::powertrain_parts::PowertrainState>,
) -> String {
    let radius = values.welt.radius_m as f64;
    let nearest = |points: &mut dyn Iterator<Item = DVec3>| {
        points
            .map(|p| p.angle_between(vehicle.pos) * radius)
            .min_by(f64::total_cmp)
    };
    let is_tap = |b: &&Building| {
        matches!(
            b.kind,
            BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. }
        )
    };
    let tap = nearest(&mut buildings.all.values().filter(is_tap).map(|b| b.pos));
    let capacity=vehicle.capacity_upgraded(values,research,powertrain).unwrap_or(0.);
    let share = if capacity > 0.0 {
        vehicle.energy / capacity
    } else {
        0.0
    };

    let level = format!("Tank {:.0} / {capacity:.0} l", vehicle.energy);
    if tap.is_some_and(|m| m <= values.versorgung.versorgungsradius_m) && share < 0.999 {
        return if vehicle.speed.abs() > TANKTEMPO_MAX_M_PRO_S {
            format!("{level} - zum Tanken anhalten")
        } else {
            format!("{level} - an der Zapfstelle")
        };
    }
    if share >= TANK_LOW {
        return level;
    }
    let state = if vehicle.energy > 0.0 {
        level
    } else {
        "Tank leer".into()
    };
    if let Some(m) = tap {
        return format!("{state} - Zapfstelle ansteuern ({m:.0} m)");
    }
    match nearest(&mut gas.fields.iter().filter(|f| f.revealed).map(|f| f.pos)) {
        Some(m) => format!("{state} - Gasanschluss bauen (Gasfeld {m:.0} m)"),
        None => format!("{state} - Zapfstelle ansteuern"),
    }
}

#[cfg(test)]
pub(super) mod supply_fair_tests {
    use super::*;
    use crate::{
        fx::machines::{MachineSupply, MachinesFxPlugin},
        game::home_base::HomeBase,
        planet::volume_round::VolumeRound,
        session::{Players, Role, TickActions, TickThaw, TickVolume, is_authority},
        supply::gas::{GasField, GasFlow, GasPlugin},
        tools::use_tool::travel,
        vehicles::{
            fleet::vehicle_supply_tests::{clock, gas_at, insert_building, values, vehicle},
            terrain_contact::{VolumeContact, vehicle_support_frame, work_ready},
        },
    };
    use std::collections::BTreeSet;

    pub(crate) const FIRST: VehicleId = VehicleId(10);
    pub(crate) const SECOND: VehicleId = VehicleId(20);
    const UNREACHABLE: VehicleId = VehicleId(5);
    const INVALID: VehicleId = VehicleId(3);

    /// Use the real generated starter terrain/support on Volume, with a
    /// wider test-only flat corridor to fit two separated large machines.
    /// Legacy uses its established spherical geometry. Both supply points
    /// are real ground positions, both consumers nearer A but within B.
    pub(crate) fn fixture(
        kinds: [VehicleKind; 2],
        legacy_clearance: [f64; 2],
        volume: bool,
    ) -> (App, [DVec3; 2]) {
        let b = values();
        let r = b.welt.radius_m as f64;
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let mut ice = IceWorld::new(&grid, b.welt.abschluss_prozent);
        let center = if volume {
            ice = thermal::fixture_volume_ice(&b, &grid);
            let mut profile = ice.volume().unwrap().profile.clone();
            profile.strata.relief.start_korridor_radius_m = 100.0;
            let home = HomeBase::preview(&grid, &b.homebase);
            ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
            let start = ice.volume().unwrap().relief.start_direction();
            travel(start, start.any_orthonormal_vector(), 35.0, r)
        } else {
            DVec3::X
        };
        let axis = center.any_orthonormal_vector();
        let side = center.cross(axis).normalize();
        let dirs = [
            travel(center, axis, -12.0, r),
            travel(center, axis, 12.0, r),
        ];
        let source_dirs = [center, travel(center, side, 10.0, r)];
        let ground = |d: DVec3| {
            d * ice
                .volume()
                .map_or(r, |v| v.outer_radius(&grid, d).unwrap())
        };
        let points = source_dirs.map(|d| ground(d));
        for dir in dirs {
            let p = ground(dir);
            assert!(points[0].distance(p) < points[1].distance(p));
            assert!(points[1].distance(p) < b.versorgung.versorgungsradius_m);
        }
        let contact = VolumeContact::new(&grid, Some(&ice));
        let make = |id, kind, dir: DVec3, legacy_clearance| {
            let heading = dir.any_orthonormal_vector();
            let radius = if let Some(c) = contact.as_ref() {
                let spec = c.profile().strata.fahrwerk.vehicle(kind);
                let frame = vehicle_support_frame(c, spec, kind, dir, heading, 0.0).unwrap();
                frame.radius_m + spec.abstand_m
            } else {
                r + legacy_clearance
            };
            let mut v = vehicle(kind, dir * radius);
            v.id = id;
            v.forward = heading;
            v.driver = None;
            if let Some(c) = contact.as_ref() {
                assert!(work_ready(c, &v), "actual support {kind:?}");
            }
            v
        };
        let mut fleet = Fleet::default();
        let mut players = Players::default();
        for (i, (id, player)) in [(FIRST, PlayerId::HOST), (SECOND, PlayerId::GUEST)]
            .into_iter()
            .enumerate()
        {
            let mut v = make(id, kinds[i], dirs[i], legacy_clearance[i]);
            v.driver = Some(Driver::Player(player));
            players.join(
                player,
                PlayerPose {
                    pos: v.pos,
                    look: v.forward,
                },
            );
            players.get_mut(player).unwrap().vehicle = Some(id);
            fleet.all.insert(id, v);
        }
        // A physically safe but out-of-range lower ID cannot consume a fair
        // turn; a nonfinite speed is invalid before the real request.
        let far = travel(center, side, 44.0, r);
        let v = make(UNREACHABLE, kinds[0], far, legacy_clearance[0]);
        assert!(
            points
                .iter()
                .all(|p| p.distance(v.pos) > b.versorgung.versorgungsradius_m)
        );
        fleet.all.insert(UNREACHABLE, v);
        let invalid_dir = travel(center, -side, 40.0, r);
        let mut v = make(INVALID, kinds[0], invalid_dir, legacy_clearance[0]);
        v.speed = f64::NAN;
        fleet.all.insert(INVALID, v);
        fleet.next = SECOND.0;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(Role::Host)
            .insert_resource(SnapshotEpoch(7))
            .insert_resource(clock())
            .insert_resource(b)
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(fleet)
            .insert_resource(players)
            .init_resource::<TickActions>()
            .init_resource::<TickThaw>()
            .init_resource::<TickVolume>()
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Movement,
                    SimSet::Systems,
                    SimSet::AfterThaw,
                    SimSet::Output,
                )
                    .chain()
                    .run_if(is_authority),
            )
            .add_plugins(MachinesFxPlugin)
            .add_systems(FixedUpdate, begin_vehicle_tick.in_set(SimSet::Movement));
        (app, points)
    }

    pub(crate) fn energies(world: &World) -> BTreeMap<VehicleId, f64> {
        world
            .resource::<Fleet>()
            .all
            .iter()
            .map(|(&id, v)| (id, v.energy))
            .collect()
    }

    /// One actual scheduled host tick, including the existing supply reset
    /// and published MachineSupply receipt (not a synthetic transfer event).
    pub(crate) fn tick(app: &mut App, ids: &[VehicleId], budget: f64) -> BTreeMap<VehicleId, f64> {
        let before = energies(app.world());
        app.world_mut().run_schedule(FixedUpdate);
        let w = app.world();
        let actual = w.resource::<MachineSupply>().transferred.clone();
        assert_eq!(
            actual,
            ids.iter()
                .map(|&id| (id, budget))
                .collect::<BTreeMap<_, _>>()
        );
        let after = energies(w);
        for (&id, amount) in &after {
            assert_eq!(
                *amount,
                before[&id] + actual.get(&id).copied().unwrap_or(0.0)
            );
            let vehicle = &w.resource::<Fleet>().all[&id];
            assert!(
                amount.is_finite()
                    && *amount >= 0.0
                    && *amount <= vehicle.capacity(w.resource::<Balancing>())
            );
        }
        assert_eq!(after[&INVALID], 0.0);
        assert_eq!(after[&UNREACHABLE], 0.0);
        actual
    }

    /// Exact sequence of first opportunities, real driver disconnect, no
    /// service during a blocked tick, changing eligible group and epoch.
    /// This does not claim per-tick equal shares or a native network session.
    pub(crate) fn exercise_shared(
        app: &mut App,
        budget: f64,
        verify: impl Fn(&World, &BTreeMap<VehicleId, f64>),
    ) -> Vec<BTreeMap<VehicleId, f64>> {
        let mut sequence = Vec::new();
        let mut step = |app: &mut App, ids: &[VehicleId]| {
            let result = tick(app, ids, budget);
            verify(app.world(), &result);
            sequence.push(result);
        };
        step(app, &[FIRST]);
        // Use the actual Fleet beginning-of-tick cleanup on a disconnected
        // guest. Its parked machine retains the historic automatic supply.
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .connected = false;
        step(app, &[SECOND]);
        assert!(
            app.world().resource::<Fleet>().all[&SECOND]
                .driver
                .is_none()
        );
        assert!(
            app.world()
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .vehicle
                .is_none()
        );
        step(app, &[FIRST]);
        step(app, &[SECOND]);
        assert_eq!(energies(app.world())[&FIRST], 2.0 * budget);
        assert_eq!(energies(app.world())[&SECOND], 2.0 * budget);
        {
            let mut fleet = app.world_mut().resource_mut::<Fleet>();
            for id in [FIRST, SECOND] {
                fleet.all.get_mut(&id).unwrap().speed = 3.0;
            }
        }
        step(app, &[]); // no phantom turn or receipt from a failed transfer
        {
            let mut fleet = app.world_mut().resource_mut::<Fleet>();
            for id in [FIRST, SECOND] {
                fleet.all.get_mut(&id).unwrap().speed = 0.0;
            }
        }
        step(app, &[FIRST]);
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&SECOND)
            .unwrap()
            .speed = 3.0;
        step(app, &[FIRST]); // B temporarily ineligible; A can use the source normally
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&SECOND)
            .unwrap()
            .speed = 0.0;
        step(app, &[SECOND]);
        step(app, &[FIRST]);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        step(app, &[FIRST]); // new round/snapshot does not inherit old B priority
        let before = energies(app.world());
        app.world_mut().insert_resource(Role::Guest);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(energies(app.world()), before);
        app.world_mut().insert_resource(Role::Host);
        step(app, &[SECOND]); // non-authority tick did not consume the next opportunity
        sequence
    }

    #[test]
    fn e128_engineering_gas_capacity_never_refills_without_actual_supply() {
        use crate::economy::research::{ResearchNode, ResearchTrack, fixture_research};
        let kinds = [VehicleKind::Unimog, VehicleKind::Hovercraft];
        let (mut app, points) = fixture(kinds, kinds.map(altitude_m), true);
        app.add_plugins(GasPlugin)
            .add_systems(FixedUpdate, refuel.in_set(SimSet::Systems));
        let (_, buildings) = gas_at(points[0]);
        // Same previously full machine. Rank 1 expands only the capacity,
        // leaving the actual amount unchanged until a real source supplies it.
        let base = app.world().resource::<Fleet>().all[&FIRST]
            .capacity(app.world().resource::<Balancing>());
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&FIRST)
            .unwrap()
            .energy = base;
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&SECOND)
            .unwrap()
            .speed = 3.;
        app.insert_resource(GasNetwork::default())
            .insert_resource(buildings);
        let research = fixture_research(&[ResearchNode::new(ResearchTrack::Engineering, 1)]);
        let cap = app.world().resource::<Fleet>().all[&FIRST]
            .capacity_researched(app.world().resource::<Balancing>(), Some(&research));
        assert!(cap > base);
        app.insert_resource(research);
        assert_eq!(energies(app.world())[&FIRST], base);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(energies(app.world())[&FIRST], base);
        assert!(
            app.world()
                .resource::<MachineSupply>()
                .transferred
                .is_empty()
        );
        let (gas, buildings) = gas_at(points[0]);
        app.insert_resource(gas).insert_resource(buildings);
        app.world_mut().run_schedule(FixedUpdate);
        let w = app.world();
        let actual = w.resource::<MachineSupply>().transferred[&FIRST];
        assert!(actual > 0. && actual <= cap - base);
        assert_eq!(energies(w)[&FIRST], base + actual);
        assert_eq!(w.resource::<GasFlow>().0, BTreeSet::from([BuildingId(1)]));
        println!(
            "E128 true gas transfer: base {base}, capacity {cap}, after no source {base}, real source {actual}"
        );
    }

    #[test]
    fn e231_gas_real_callers_rotate_shared_source_and_use_both_independent_sources() {
        let mut expected_sequence = None;
        for volume in [false, true] {
            let kinds = [VehicleKind::Unimog, VehicleKind::Hovercraft];
            let (mut app, points) = fixture(kinds, kinds.map(altitude_m), volume);
            app.add_plugins(GasPlugin)
                .add_systems(FixedUpdate, refuel.in_set(SimSet::Systems));
            let (gas, buildings) = gas_at(points[0]);
            app.insert_resource(gas).insert_resource(buildings);
            let budget = app.world().resource::<Balancing>().versorgung.gas_l_pro_s;
            let sequence = exercise_shared(&mut app, budget, |w, events| {
                let actual = &w.resource::<GasFlow>().0;
                if events.is_empty() {
                    assert!(actual.is_empty());
                } else {
                    assert_eq!(actual, &BTreeSet::from([BuildingId(1)]));
                }
                assert!(events.values().sum::<f64>() <= budget);
            });
            if let Some(ref expected) = expected_sequence {
                assert_eq!(&sequence, expected);
            } else {
                expected_sequence = Some(sequence);
            }
            // Genuine second revealed connector within both original radii:
            // both actual same-tick consumers receive their full rate.
            app.world_mut()
                .resource_mut::<GasNetwork>()
                .fields
                .push(GasField {
                    id: GasFieldId(1),
                    hex: HexId(1),
                    pos: points[1],
                    revealed: true,
                });
            insert_building(
                &mut app.world_mut().resource_mut::<Buildings>(),
                2,
                BuildKind::Gasanschluss {
                    field: GasFieldId(1),
                },
                points[1],
            );
            assert_eq!(
                tick(&mut app, &[FIRST, SECOND], budget)
                    .values()
                    .sum::<f64>(),
                2.0 * budget
            );
            assert_eq!(
                app.world().resource::<GasFlow>().0,
                BTreeSet::from([BuildingId(1), BuildingId(2)])
            );
        }
    }
}

#[cfg(test)]
mod vehicle_supply_tests {
    use super::*;
    use crate::{
        planet::ice::IceWorld,
        vehicles::fleet::vehicle_supply_tests::{clock, gas_at, point, values, vehicle},
    };
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn fast_unimog_same_ice_lane_at_30_and_10_render_fps() {
        use crate::session::{Players, Replication, TICK_HZ, TickActions};
        use bevy::time::TimeUpdateStrategy;
        fn run(ticks_per_frame: u32) -> (DVec3, Vec<SurfaceHit>, f64) {
            let b = values();
            let r = b.welt.radius_m as f64;
            let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
            let mut ice = IceWorld::new(&grid, b.welt.abschluss_prozent);
            let mut v = vehicle(VehicleKind::Unimog, point(r, 0.0));
            v.breite_stufe = 3;
            v.tempo_stufe = 3;
            v.speed = v.max_speed(&b);
            v.energy = v.capacity(&b);
            v.driver = Some(Driver::Helper);
            v.intent = DriveIntent {
                throttle: 1.0,
                work: true,
                ..default()
            };
            let id = v.id;
            let mut fleet = Fleet::default();
            fleet.all.insert(id, v);
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(Time::<Fixed>::from_hz(TICK_HZ))
                .insert_resource(TimeUpdateStrategy::FixedTimesteps(ticks_per_frame))
                .insert_resource(grid)
                .insert_resource(b)
                .insert_resource(fleet)
                .init_resource::<Players>()
                .init_resource::<TickActions>()
                .init_resource::<TickHits>()
                .init_resource::<Trails>()
                .init_resource::<Drift>()
                .add_plugins(crate::vehicles::gearbox::GearboxPlugin)
                .add_systems(FixedUpdate, (begin_vehicle_tick, drive, burn).chain());
            // Bevy's Time<Real> deliberately advances zero on its first update.
            // Warm up without consuming a simulation tick at either render rate.
            app.update();
            assert_eq!(
                app.world().resource::<Time<Fixed>>().elapsed(),
                std::time::Duration::ZERO
            );
            for _ in 0..(30 / ticks_per_frame) {
                app.update();
            }
            let world = app.world();
            let fixed = world.resource::<Time<Fixed>>();
            assert_eq!(fixed.elapsed(), fixed.timestep() * 30);
            let hits = world.resource::<TickHits>().0.clone();
            assert_eq!(hits.len(), 30, "expected one real lane per fixed tick");
            let grid = world.resource::<PlanetGrid>();
            let result = ice.apply(grid, &hits);
            let area: f64 = result.iter().map(|d| d.direct_m2).sum();
            assert!(area > 100.0, "actual thaw area {area}");
            let HitShape::Lane { from, .. } = hits.first().unwrap().shape else {
                panic!("expected lane")
            };
            let HitShape::Lane { to, .. } = hits.last().unwrap().shape else {
                panic!("expected lane")
            };
            let distance = from.angle_between(to) * grid.radius();
            for i in 1..(distance * 4.0) as usize {
                let t = i as f64 / (distance * 4.0);
                assert!(
                    !ice.is_ice(grid, from.lerp(to, t).normalize()),
                    "gap near {t}"
                );
            }
            // The identical host gearbox state is registered for guest snapshots,
            // but is excluded from save files and reconstructed on load.
            let replicated = Replication::encode_all(world);
            assert!(replicated.iter().any(|b| b.key == "strassenantrieb"));
            assert!(
                !Replication::encode_persistent(world)
                    .iter()
                    .any(|b| b.key == "strassenantrieb")
            );
            let state = world.resource::<RoadGearboxes>().get(id).unwrap();
            assert_eq!(state.gear, 6);
            (world.resource::<Fleet>().all[&id].pos, hits, area)
        }
        let fast = run(1);
        let slow = run(3);
        assert!(fast.0.distance(slow.0) < 1e-8);
        assert_eq!(fast.1, slow.1);
        assert_eq!(fast.2, slow.2);
        println!(
            "30/10 FPS: {} gleiche reale Bahnen, {:.2} m²",
            fast.1.len(),
            fast.2
        );
    }

    #[test]
    fn width_upgrade_updates_existing_visual_children() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let mut v = vehicle(VehicleKind::Hovercraft, point(r, 0.0));
        let id = v.id;
        v.breite_stufe = 3;
        let width = v.width_m(&b) as f32;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let mut world = World::new();
        world.insert_resource(b);
        world.insert_resource(fleet);
        world.insert_resource(clock());
        world.init_resource::<WorldOrigin>();
        let strip = world.spawn((WidthMesh(id), Transform::default())).id();
        let tongue = world
            .spawn((
                Tongue {
                    vehicle: id,
                    index: 11,
                    count: 12,
                    height: 0.65,
                    phase: 0.0,
                },
                Transform::default(),
                InheritedVisibility::VISIBLE,
                Visibility::Inherited,
            ))
            .id();
        world.run_system_once(animate).unwrap();
        assert_eq!(world.get::<Transform>(strip).unwrap().scale.x, width);
        let t = world.get::<Transform>(tongue).unwrap();
        assert!(t.translation.x > width * 0.40 && t.translation.x + t.scale.x < width * 0.50);
        world
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .breite_stufe = 1;
        world.run_system_once(animate).unwrap();
        assert_eq!(world.get::<Transform>(strip).unwrap().scale.x, 12.0);
    }

    #[test]
    fn empty_tank_refuel_and_real_ice_lane() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let (gas, buildings) = gas_at(point(r, 0.0));
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let mut ice = IceWorld::new(&grid, b.welt.abschluss_prozent);
        let mut v = vehicle(VehicleKind::Unimog, point(r, 0.0));
        v.intent.work = true;
        let id = v.id;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let mut world = World::new();
        world.insert_resource(b.clone());
        world.insert_resource(grid);
        world.insert_resource(clock());
        world.insert_resource(gas);
        world.insert_resource(buildings);
        world.insert_resource(fleet);
        world.init_resource::<Trails>();
        world.init_resource::<TickHits>();
        // Empty tank: no work even with a request from the driver's seat.
        world.run_system_once(burn).unwrap();
        assert!(!world.resource::<Fleet>().all[&id].working);
        assert!(world.resource::<TickHits>().0.is_empty());
        world.run_system_once(refuel).unwrap();
        let delivered = b.versorgung.gas_l_pro_s;
        assert_eq!(world.resource::<Fleet>().all[&id].energy, delivered);
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            v.pos = point(r, 8.0);
            v.speed = v.max_speed(&b);
            v.forward = (DVec3::Z - v.pos.normalize() * v.pos.normalize().z).normalize();
        }
        world.run_system_once(burn).unwrap();
        let v = &world.resource::<Fleet>().all[&id];
        assert!(v.working);
        assert_eq!(
            v.energy,
            delivered - b.fahrzeuge["unimog"].gas_l_pro_s.unwrap()
        );
        let hits = &world.resource::<TickHits>().0;
        assert_eq!(hits.len(), 1);
        let HitShape::Lane { width_m, .. } = hits[0].shape else {
            panic!("Fahrspur erwartet")
        };
        assert_eq!(width_m, v.width_m(&b));
        let grid = world.resource::<PlanetGrid>();
        let first = ice.apply(grid, hits);
        assert!(first.iter().map(|d| d.direct_m2).sum::<f64>() > 0.0);
        assert_eq!(
            ice.apply(grid, hits)
                .iter()
                .map(|d| d.direct_m2)
                .sum::<f64>(),
            0.0
        );
        // In motion above the refueling speed, no further gas may flow.
        world.run_system_once(refuel).unwrap();
        assert_eq!(
            world.resource::<Fleet>().all[&id].energy,
            delivered - b.fahrzeuge["unimog"].gas_l_pro_s.unwrap()
        );
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{clock, values, vehicle};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn e128_engineering_lowers_only_actual_gas_work_consumption() {
        use crate::economy::research::{ResearchNode, ResearchTrack, fixture_research};
        let run = |research: Option<crate::economy::research::ResearchState>| {
            let b = values();
            let r = f64::from(b.welt.radius_m);
            let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
            let ice = thermal::fixture_volume_ice(&b, &grid);
            let up = thermal::fixture_work_direction(&ice, &grid, 24.);
            let heading = up.any_orthonormal_vector();
            let kind = VehicleKind::Unimog;
            let clearance = ice
                .volume()
                .unwrap()
                .profile
                .strata
                .fahrwerk
                .vehicle(kind)
                .abstand_m;
            let mut v = vehicle(kind, up * (r + clearance));
            v.forward = heading;
            v.last_pos = crate::tools::use_tool::travel(up, heading, -2., r) * (r + clearance);
            v.intent.work = true;
            v.energy = 10.;
            let id = v.id;
            let mut fleet = Fleet::default();
            fleet.all.insert(id, v);
            let mut w = World::new();
            w.insert_resource(b);
            w.insert_resource(grid);
            w.insert_resource(ice);
            w.insert_resource(fleet);
            w.insert_resource(clock());
            w.init_resource::<Trails>();
            w.init_resource::<TickHits>();
            if let Some(state) = research {
                w.insert_resource(state);
            }
            w.run_system_once(burn).unwrap();
            let spent = 10. - w.resource::<Fleet>().all[&id].energy;
            assert_eq!(w.resource::<TickHits>().0.len(), 1);
            let hit = w.resource::<TickHits>().0[0];
            w.resource_mut::<Fleet>()
                .all
                .get_mut(&id)
                .unwrap()
                .intent
                .work = false;
            w.resource_mut::<TickHits>().0.clear();
            w.run_system_once(burn).unwrap();
            assert!(w.resource::<TickHits>().0.is_empty());
            assert_eq!(w.resource::<Fleet>().all[&id].energy, 10. - spent);
            (spent, hit)
        };
        let old = run(None);
        let zero = run(Some(fixture_research(&[])));
        let state = fixture_research(&[ResearchNode::new(ResearchTrack::Engineering, 1)]);
        let factor = state.effects().machine_drive_efficiency;
        let upgraded = run(Some(state));
        assert_eq!(old, zero);
        assert_eq!(upgraded.1, old.1);
        assert!((upgraded.0 - old.0 / factor).abs() < 1e-12);
        assert!(upgraded.0 < old.0);
        println!(
            "E128 real gas work with same accepted game lane: baseline {:.9}, engineering {:.9}",
            old.0, upgraded.0
        );
    }

    #[test]
    fn gas_producer_uses_only_partially_fueled_unexpanded_lane() {
        for kind in [VehicleKind::Unimog, VehicleKind::Hovercraft] {
            let b = values();
            let r = b.welt.radius_m as f64;
            let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
            let ice = thermal::fixture_volume_ice(&b, &grid);
            let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
            let heading = up.any_orthonormal_vector();
            let clearance = ice
                .volume()
                .unwrap()
                .profile
                .strata
                .fahrwerk
                .vehicle(kind)
                .abstand_m;
            let mut v = vehicle(kind, up * (r + clearance));
            v.forward = heading;
            v.last_pos = crate::tools::use_tool::travel(up, heading, -2.0, r) * (r + clearance);
            v.intent.work = true;
            v.energy = 10.0;
            let id = v.id;
            let mut fleet = Fleet::default();
            fleet.all.insert(id, v);
            let mut world = World::new();
            world.insert_resource(b);
            world.insert_resource(grid);
            world.insert_resource(ice);
            world.insert_resource(fleet);
            world.insert_resource(clock());
            world.init_resource::<Trails>();
            world.init_resource::<TickHits>();
            world.run_system_once(burn).unwrap();
            assert_eq!(world.resource::<TickHits>().0.len(), 1);
            let previous = world.resource::<Trails>().0[&id].from;
            let half_need = world.resource::<Balancing>().fahrzeuge[kind.key()]
                .gas_l_pro_s
                .unwrap()
                * 0.5;
            {
                let mut fleet = world.resource_mut::<Fleet>();
                let v = fleet.all.get_mut(&id).unwrap();
                v.last_pos = v.pos;
                let up = v.pos.normalize();
                let heading = (v.forward * 0.94 + up.cross(v.forward) * 0.34).normalize();
                v.pos = crate::tools::use_tool::travel(up, heading, 2.0, r) * (r + clearance);
                v.forward = heading;
                v.energy = half_need;
            }
            world.resource_mut::<TickHits>().0.clear();
            world.run_system_once(burn).unwrap();
            let hits = &world.resource::<TickHits>().0;
            assert_eq!(hits.len(), 1);
            let HitShape::Lane { from, to, width_m } = hits[0].shape else {
                panic!("lane")
            };
            assert!(
                arc_m(from, to, r) > arc_m(previous, to, r),
                "fixture must include curve overlap"
            );
            let v = world.resource::<IceWorld>().volume().unwrap();
            let expected =
                thermal::vehicle_hit(&v.profile, kind.key(), width_m * arc_m(previous, to, r))
                    .unwrap();
            assert_eq!(hits[0].thermal, Some(expected));
            assert_eq!(world.resource::<Fleet>().all[&id].energy, 0.0);
            world.resource_mut::<TickHits>().0.clear();
            world.run_system_once(burn).unwrap();
            assert!(world.resource::<TickHits>().0.is_empty());
        }
    }

    #[test]
    fn full_load_unimog_paid_lane_crosses_two_layers_and_partner_trench() {
        use crate::{
            balancing::strata::MaterialId,
            economy::ledger::Ledger,
            planet::{excavation::VolumeHit, volume_round::VolumeRound},
            session::{Players, TickActions},
        };
        let b = values();
        let r = b.welt.radius_m as f64;
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let mut ice = thermal::fixture_volume_ice(&b, &grid);
        // Controlled wider flat starter for the driving test, normal material,
        // fuel and drivetrain settings otherwise unchanged.
        let mut profile = ice.volume().unwrap().profile.clone();
        profile.strata.relief.start_korridor_radius_m = 100.0;
        let home = crate::game::home_base::HomeBase::preview(&grid, &b.homebase);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let heading = up.any_orthonormal_vector();
        let trench = crate::tools::use_tool::travel(up, heading, 9.0, r);
        let mut ledger = Ledger::default();
        let volume = ice.volume_mut().unwrap();
        let thermal = thermal::vehicle_hit(
            &volume.profile,
            "raumschiff",
            std::f64::consts::PI * 3.2 * 3.2,
        )
        .unwrap();
        let partner = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::GUEST),
                shape: HitShape::Disc {
                    center: trench,
                    radius_m: 3.2,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        volume.process(&grid, &b, &mut ledger, &[partner]).unwrap();
        let before = volume.sample(&grid, trench).unwrap();
        assert_eq!(before.remaining_m, 0.0);
        let initial_money = ledger.money;
        let mut car = vehicle(VehicleKind::Unimog, up * r);
        car.forward = heading;
        car.energy = car.capacity(&b);
        car.intent.throttle = 1.0;
        car.intent.work = true;
        let full_tank = car.energy;
        let consumption = b.fahrzeuge["unimog"].gas_l_pro_s.unwrap();
        let id = car.id;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, car);
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: up * r,
                look: heading,
            },
        );
        players.get_mut(PlayerId::HOST).unwrap().vehicle = Some(id);
        let dt = 1. / 30.;
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(dt));
        let mut world = World::new();
        world.insert_resource(b);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(fleet);
        world.insert_resource(players);
        world.insert_resource(time);
        world.insert_resource(ledger);
        world.init_resource::<TickActions>();
        world.init_resource::<TickHits>();
        world.init_resource::<Drift>();
        world.init_resource::<Trails>();
        world.init_resource::<RoadGearboxes>();
        let mut removed = [0.0f64; 2];
        let mut expected_income = 0.0;
        let mut ground_heat = 0u128;
        let mut ticks = 0;
        for _ in 0..180 {
            ticks += 1;
            world.run_system_once(begin_vehicle_tick).unwrap();
            world.run_system_once(drive).unwrap();
            world.run_system_once(burn).unwrap();
            let hits = std::mem::take(&mut world.resource_mut::<TickHits>().0)
                .into_iter()
                .map(|surface| {
                    let thermal = surface.thermal.expect("confirmed lane heat");
                    VolumeHit { surface, thermal }
                })
                .collect::<Vec<_>>();
            let v = &world.resource::<Fleet>().all[&id];
            let distance = arc_m(up, v.pos, r);
            let report = world.resource_scope(|w, mut i: Mut<IceWorld>| {
                w.resource_scope(|w, mut l: Mut<Ledger>| {
                    i.volume_mut()
                        .unwrap()
                        .process(
                            w.resource::<PlanetGrid>(),
                            w.resource::<Balancing>(),
                            &mut l,
                            &hits,
                        )
                        .unwrap()
                        .0
                })
            });
            for d in &report.deltas {
                assert_eq!(d.cause, Cause::Vehicle(id));
                assert!(!d.completed);
                for (i, mat) in [MaterialId::Snow, MaterialId::Ice].into_iter().enumerate() {
                    let m3 = d.direct_m3(mat);
                    removed[i] += m3;
                    expected_income += m3
                        * world
                            .resource::<IceWorld>()
                            .volume()
                            .unwrap()
                            .profile
                            .material(mat)
                            .erloes_pro_m3;
                }
            }
            ground_heat += report.heat.values().map(|h| h.ground_uj).sum::<u128>();
            if distance > 15.0 {
                break;
            }
        }
        let v = &world.resource::<Fleet>().all[&id];
        assert!(
            arc_m(up, v.pos, r) > 15.0,
            "full load should cross partner trench"
        );
        assert!(
            removed[0] > 0.0 && removed[1] > 0.0,
            "both snow and ice need actual paid excavation"
        );
        assert!(
            ground_heat > 0,
            "heat over exposed ground must not pay again"
        );
        let paid = world.resource::<Ledger>().money - initial_money;
        assert!(
            (paid - expected_income).abs() < 0.00001,
            "only direct newly removed material is paid: {paid} vs {expected_income}"
        );
        assert!(
            full_tank - v.energy > 0.0
                && full_tank - v.energy <= consumption * dt * f64::from(ticks) + 1e-8
        );
        let after = world
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .sample(world.resource::<PlanetGrid>(), trench)
            .unwrap();
        assert_eq!(
            before, after,
            "partner-cleared ground cannot pay or deepen again"
        );
        println!(
            "E109 actual full-load ticks={ticks}, snow={:.4}m3 ice={:.4}m3 paid={paid:.4} fuel={:.5}L ground-heat={ground_heat}",
            removed[0],
            removed[1],
            full_tank - v.energy
        );
    }
}
