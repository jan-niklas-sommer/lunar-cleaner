//! Besitz, Fahrersitz und Ausbau aller Fahrzeuge.
//!
//! Tick: [`begin_vehicle_tick`] merkt `last_pos` und übernimmt die Fahreingaben.
//! Danach bewegen die Fahrzeugmodule ihre Typen (`.after(begin_vehicle_tick)`),
//! in `SimSet::Systems` folgen Käufe, Sitzwechsel und die Pose der Fahrer.

use super::terrain_contact::{ContactSurface, VolumeContact, vehicle_parking_pose};
use crate::{
    balancing::{Balancing, VehicleSettings, catalog},
    economy::ledger::{BuyError, Ledger},
    input::Toasts,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{LocalPlayer, PlayerState, Players, ReplicateAppExt, SimSet, TickActions, types::*},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Freier Rand um Fahrzeuge beim Aufstellen und Aussteigen.
const GAP_M: f64 = 1.0;
/// Suche nach einem freien Stellplatz: Winkel je Ring, Ringe, Ringabstand.
const SPOT_ANGLES: usize = 16;
const SPOT_RINGS: usize = 12;
const SPOT_RING_M: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Driver {
    Player(PlayerId),
    Helper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleKind {
    GKlasse,
    Cessna,
    Unimog,
    Hovercraft,
    Raumschiff,
}

impl VehicleKind {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "g_klasse" => Self::GKlasse,
            "cessna" => Self::Cessna,
            "unimog" => Self::Unimog,
            "hovercraft" => Self::Hovercraft,
            "raumschiff" => Self::Raumschiff,
            _ => return None,
        })
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::GKlasse => "g_klasse",
            Self::Cessna => "cessna",
            Self::Unimog => "unimog",
            Self::Hovercraft => "hovercraft",
            Self::Raumschiff => "raumschiff",
        }
    }
    /// Grober Radius der Karosserie im Blockout, für Abstände beim Einsteigen,
    /// Aussteigen und Aufstellen.
    pub fn hull_radius_m(self) -> f64 {
        match self {
            Self::GKlasse => 2.5,
            Self::Cessna => 5.0,
            Self::Unimog => 3.5,
            Self::Hovercraft => 5.0,
            Self::Raumschiff => 9.0,
        }
    }
    /// Darf ein Helfer damit auftauen?
    pub fn is_worker(self) -> bool {
        matches!(self, Self::Unimog | Self::Hovercraft | Self::Raumschiff)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vehicle {
    pub id: VehicleId,
    pub kind: VehicleKind,
    /// Referenzpunkt unten am Fahrzeug, absolut
    pub pos: DVec3,
    /// Position vor diesem Tick, für lückenlose Spuren
    pub last_pos: DVec3,
    /// Tangentiale Fahrtrichtung, Einheitsvektor
    pub forward: DVec3,
    pub speed: f64,
    pub breite_stufe: u8,
    pub tempo_stufe: u8,
    pub driver: Option<Driver>,
    pub intent: DriveIntent,
    /// Liter Gas oder kWh
    pub energy: f64,
    /// Auftaugerät tatsächlich aktiv (Energie vorhanden, richtiger Modus)
    pub working: bool,
    /// In der Luft: Cessna fliegt, Raumschiff im Flugmodus
    pub flying: bool,
}

impl Vehicle {
    pub fn settings<'a>(&self, values: &'a Balancing) -> &'a VehicleSettings {
        &values.fahrzeuge[self.kind.key()]
    }
    pub fn width_m(&self, values: &Balancing) -> f64 {
        self.settings(values).breite_m[self.breite_stufe.min(3) as usize]
    }
    pub fn max_speed(&self, values: &Balancing) -> f64 {
        self.settings(values).tempo_m_pro_s[self.tempo_stufe.min(3) as usize]
    }
    /// The one actual virtual movement cap with E132 applied to the original
    /// E28 rank, never a modified Balancing resource. Legacy/no campaign paths
    /// return the same old value. Invalid paid state is reported, not clamped.
    pub fn max_speed_upgraded(
        &self,
        values: &Balancing,
        parts: Option<&super::powertrain_parts::PowertrainState>,
    ) -> Result<f64, String> {
        let base = self.max_speed(values);
        let factor = parts.map_or(Ok(1.), |p| p.drive_factor(self))?;
        super::powertrain_parts::finite_scaled(base, factor)
    }
    pub fn flight_speed_upgraded(
        &self,
        values: &Balancing,
        parts: Option<&super::powertrain_parts::PowertrainState>,
    ) -> Result<Option<f64>, String> {
        let factor = parts.map_or(Ok(1.), |p| p.drive_factor(self))?;
        self.settings(values)
            .flugtempo_m_pro_s
            .map(|base| super::powertrain_parts::finite_scaled(base, factor))
            .transpose()
    }
    pub fn road_settings_upgraded<'a>(
        &self,
        values: &'a Balancing,
        parts: Option<&super::powertrain_parts::PowertrainState>,
    ) -> Result<Option<std::borrow::Cow<'a, crate::balancing::RoadSettings>>, String> {
        let Some(base) = values.strassenantrieb.get(self.kind.key()) else {
            return Ok(None);
        };
        let factor = parts.map_or(Ok(1.), |p| p.drive_factor(self))?;
        if factor == 1. {
            return Ok(Some(std::borrow::Cow::Borrowed(base)));
        }
        let mut next = base.clone();
        for n in &mut next.drehmoment_nm {
            *n = super::powertrain_parts::finite_scaled(*n, factor)?;
        }
        Ok(Some(std::borrow::Cow::Owned(next)))
    }
    /// Absolute stored energy is untouched. Only available capacity changes.
    /// The new caller must use this value for genuine supply transfers, not
    /// fill/clamp existing fuel during a part purchase or restore.
    pub fn capacity_upgraded(
        &self,
        values: &Balancing,
        research: Option<&crate::economy::research::ResearchState>,
        parts: Option<&super::powertrain_parts::PowertrainState>,
    ) -> Result<f64, String> {
        match parts {
            Some(parts) if parts.factors(self)?.tank!=1. => Ok(parts
                .preview(
                    self,
                    values,
                    super::upgrade_runtime::machine_factors(research),
                )?
                .storage
                .map_or(0., |s| s.capacity)),
            _ => Ok(self.capacity_researched(values, research)),
        }
    }
    /// Tank oder Akku voll: Liter oder kWh, 0 ohne Energiebedarf
    pub fn capacity(&self, values: &Balancing) -> f64 {
        let s = self.settings(values);
        s.tank_l.or(s.akku_kwh).unwrap_or(0.0)
    }
    /// Effektive Kapazitaet ohne Aenderung der gespeicherten Energiemenge.
    pub fn capacity_researched(
        &self,
        values: &Balancing,
        research: Option<&crate::economy::research::ResearchState>,
    ) -> f64 {
        let effects = crate::economy::research::ResearchEffects::from_state(research);
        crate::economy::research::checked_scale(
            self.capacity(values),
            effects.machine_storage_capacity,
            "Maschinenspeicher",
        )
    }
    /// Existing vehicle work consumption, expressed in the existing tank's
    /// liters/kWh. No new energy source and no movement/weapon change.
    pub(crate) fn work_demand_researched(
        &self,
        base: f64,
        research: Option<&crate::economy::research::ResearchState>,
    ) -> f64 {
        let effects = crate::economy::research::ResearchEffects::from_state(research);
        crate::economy::research::checked_scale(
            base,
            1. / effects.machine_drive_efficiency,
            "Maschinen-Arbeitsverbrauch",
        )
    }
    /// Abstand zum Einstieg: seitlich bis zum Rumpf, vertikal bis zur Fahrzeughoehe.
    pub fn reach_m(&self, pos: DVec3, radius_m: f64) -> f64 {
        let lateral =
            (ground_distance(self.pos, pos, radius_m) - self.kind.hull_radius_m()).max(0.0);
        lateral.hypot(self.pos.length() - pos.length())
    }
}

/// Bogenlänge am Boden zwischen zwei Positionen.
fn ground_distance(a: DVec3, b: DVec3, radius_m: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius_m
}

/// Tangentialer Einheitsvektor aus `v`, ersatzweise irgendeiner.
pub fn tangent(v: DVec3, up: DVec3) -> DVec3 {
    (v - up * v.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector())
}

/// Bodenpunkt, `distance_m` von `up` entfernt. `angle` dreht um die Normale.
fn ground_point(up: DVec3, heading: DVec3, angle: f64, distance_m: f64, radius_m: f64) -> DVec3 {
    let (sin, cos) = angle.sin_cos();
    let direction = heading * cos + heading.cross(up) * sin;
    let (sin, cos) = (distance_m / radius_m).sin_cos();
    (up * cos + direction * sin).normalize() * radius_m
}

/// Repliziert als "flotte".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fleet {
    pub all: BTreeMap<VehicleId, Vehicle>,
    pub next: u32,
}

impl Fleet {
    /// Kein Fahrzeug außer `except` im Umkreis `clearance_m` um den Bodenpunkt.
    fn is_free(
        &self,
        spot: DVec3,
        clearance_m: f64,
        radius_m: f64,
        except: Option<VehicleId>,
    ) -> bool {
        self.all.values().all(|v| {
            Some(v.id) == except
                || ground_distance(v.pos, spot, radius_m) >= v.kind.hull_radius_m() + clearance_m
        })
    }

    /// Freier Stellplatz möglichst nahe `at`, nie auf einem Spieler.
    fn parking_spot(
        &self,
        kind: VehicleKind,
        buyer: &PlayerState,
        players: &Players,
        at: DVec3,
        reach_m: f64,
        radius_m: f64,
        base: Option<&crate::game::home_base::HomeBase>,
        terrain: Option<&VolumeContact<'_>>,
    ) -> Option<DVec3> {
        let up = buyer.pose.pos.try_normalize()?;
        let hull = kind.hull_radius_m();
        let nearest = hull + GAP_M;
        let (heading, wanted) = match at.try_normalize() {
            Some(dir) if dir.distance(up) > 1e-6 => {
                (tangent(dir, up), ground_distance(dir, up, radius_m))
            }
            _ => (tangent(buyer.pose.look, up), nearest),
        };
        let wanted = wanted.clamp(nearest, hull + reach_m.max(GAP_M));
        (0..SPOT_RINGS)
            .flat_map(|ring| (0..SPOT_ANGLES).map(move |step| (ring, step)))
            .map(|(ring, step)| {
                // Abwechselnd rechts und links vom Wunschort suchen.
                let side = if step % 2 == 0 { 1.0 } else { -1.0 };
                let angle =
                    side * step.div_ceil(2) as f64 * std::f64::consts::TAU / SPOT_ANGLES as f64;
                let distance = wanted + ring as f64 * SPOT_RING_M;
                ground_point(up, heading, angle, distance, radius_m)
            })
            .filter(|spot| {
                base.is_none_or(|b| !b.reserves_surface(*spot, nearest))
                    && self.is_free(*spot, nearest, radius_m, None)
                    && players.0.iter().all(|p| {
                        !p.connected || ground_distance(p.pose.pos, *spot, radius_m) >= hull
                    })
            })
            .find_map(|spot| match terrain {
                Some(c) => {
                    vehicle_parking_pose(c, kind, spot, tangent(buyer.pose.look, spot.normalize()))
                }
                None => Some(spot),
            })
    }

    /// Standplatz neben dem Fahrzeug auf dem Boden, zuerst an der Fahrertür links.
    fn exit_pose(&self, vehicle: &Vehicle, radius_m: f64) -> PlayerPose {
        use std::f64::consts::{FRAC_PI_2, PI};
        let up = vehicle.pos.normalize();
        let forward = tangent(vehicle.forward, up);
        let distance = vehicle.kind.hull_radius_m() + GAP_M;
        let spot = |angle| ground_point(up, forward, angle, distance, radius_m);
        let pos = [-FRAC_PI_2, FRAC_PI_2, PI, 0.0]
            .into_iter()
            .map(spot)
            .find(|pos| self.is_free(*pos, 0.0, radius_m, Some(vehicle.id)))
            .unwrap_or_else(|| spot(-FRAC_PI_2));
        PlayerPose {
            pos,
            look: tangent(forward, pos.normalize()),
        }
    }
    /// Exit to a genuine adjacent support sample. A pilot cannot step from
    /// a hovering craft into a newly melted deep trench by ignoring height.
    fn exit_pose_world(
        &self,
        vehicle: &Vehicle,
        radius_m: f64,
        terrain: Option<&VolumeContact<'_>>,
        max_drop: f64,
    ) -> Option<PlayerPose> {
        let Some(terrain) = terrain else {
            return Some(self.exit_pose(vehicle, radius_m));
        };
        use std::f64::consts::{FRAC_PI_2, PI};
        let up = vehicle.pos.normalize();
        let forward = tangent(vehicle.forward, up);
        let distance = vehicle.kind.hull_radius_m() + GAP_M;
        let mut candidates = Vec::new();
        for angle in [-FRAC_PI_2, FRAC_PI_2, PI, 0.0] {
            let spot = ground_point(up, forward, angle, distance, radius_m);
            if !self.is_free(spot, 0.0, radius_m, Some(vehicle.id)) {
                continue;
            }
            let Some(sample) = terrain.sample(spot.normalize()) else {
                continue;
            };
            if (sample.terrain_radius_m - vehicle.pos.length()).abs() > max_drop {
                continue;
            }
            let water = sample
                .water_radius_m
                .map_or(0.0, |r| r - sample.terrain_radius_m);
            let pos = spot.normalize() * sample.terrain_radius_m;
            candidates.push((
                water,
                PlayerPose {
                    pos,
                    look: tangent(forward, pos.normalize()),
                },
            ));
        }
        candidates
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, pose)| pose)
    }
}

pub struct FleetPlugin;

impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Fleet>("flotte").add_systems(
            FixedUpdate,
            (
                begin_vehicle_tick.in_set(SimSet::Movement),
                (
                    apply_fleet_actions,
                    super::upgrade_runtime::apply_actions,
                    seat_poses,
                )
                    .chain()
                    .in_set(SimSet::Systems),
            ),
        );
    }
}

/// Erster Fahrzeugschritt in `SimSet::Movement`: merkt `last_pos`, gibt Sitze
/// getrennter Spieler frei und übernimmt die Fahreingaben. Wer Fahrzeuge
/// bewegt, ordnet sich `.after(begin_vehicle_tick)` ein.
pub fn begin_vehicle_tick(
    actions: Res<TickActions>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    mut fleet: ResMut<Fleet>,
    mut players: ResMut<Players>,
) {
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    let stranded: Vec<_> = players
        .0
        .iter()
        .filter_map(|p| {
            let vehicle = fleet.all.get(&p.vehicle?);
            let seated = vehicle.is_some_and(|v| v.driver == Some(Driver::Player(p.id)));
            (!p.connected || !seated).then(|| {
                (
                    p.id,
                    vehicle.and_then(|v| {
                        fleet.exit_pose_world(v, grid.radius(), terrain.as_ref(), f64::INFINITY)
                    }),
                )
            })
        })
        .collect();
    for (id, pose) in stranded {
        let player = players.get_mut(id).unwrap();
        player.vehicle = None;
        if let Some(pose) = pose {
            player.pose = pose;
        }
        let floor = terrain
            .as_ref()
            .and_then(|c| c.sample(player.pose.pos.normalize_or(DVec3::Y)))
            .map_or_else(
                || {
                    if terrain.is_some() {
                        player.pose.pos.length()
                    } else {
                        grid.radius()
                    }
                },
                |s| s.terrain_radius_m,
            );
        player.reset_motion(floor);
    }

    let mut changed = false;
    for vehicle in fleet.bypass_change_detection().all.values_mut() {
        let driver = vehicle.driver.filter(|driver| match driver {
            Driver::Player(id) => players
                .get(*id)
                .is_some_and(|p| p.vehicle == Some(vehicle.id)),
            Driver::Helper => true,
        });
        let intent = match driver {
            None => DriveIntent::default(),
            Some(Driver::Helper) => vehicle.intent,
            Some(Driver::Player(id)) => actions
                .0
                .iter()
                .rev()
                .filter(|a| a.player == id)
                .find_map(|a| match a.kind {
                    ActionKind::Drive(intent) => checked_intent(intent),
                    _ => None,
                })
                .unwrap_or(vehicle.intent),
        };
        if vehicle.last_pos != vehicle.pos || vehicle.driver != driver || vehicle.intent != intent {
            vehicle.last_pos = vehicle.pos;
            vehicle.driver = driver;
            vehicle.intent = intent;
            changed = true;
        }
    }
    if changed {
        fleet.set_changed();
    }
}

fn checked_intent(intent: DriveIntent) -> Option<DriveIntent> {
    let axes = [intent.throttle, intent.steer, intent.climb];
    axes.iter().all(|a| a.is_finite()).then(|| DriveIntent {
        throttle: intent.throttle.clamp(-1.0, 1.0),
        steer: intent.steer.clamp(-1.0, 1.0),
        climb: intent.climb.clamp(-1.0, 1.0),
        ..intent
    })
}

fn apply_fleet_actions(
    actions: Res<TickActions>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    local: Res<LocalPlayer>,
    mut fleet: ResMut<Fleet>,
    mut players: ResMut<Players>,
    mut ledger: ResMut<Ledger>,
    mut toasts: ResMut<Toasts>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    mut feedback: Option<ResMut<crate::shop::PurchaseFeedback>>,
) {
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    for action in &actions.0 {
        let result = match &action.kind {
            ActionKind::Buy { item, at } if item.category == Category::Fahrzeug => buy_vehicle(
                action,
                item,
                *at,
                &values,
                grid.radius(),
                &mut fleet,
                &players,
                &mut ledger,
                base.as_deref(),
                terrain.as_ref(),
            ),
            ActionKind::EnterVehicle(id) => enter(
                action.player,
                *id,
                &values,
                grid.radius(),
                &mut fleet,
                &mut players,
            ),
            ActionKind::ExitVehicle => exit(
                action.player,
                grid.radius(),
                &mut fleet,
                &mut players,
                terrain.as_ref(),
                values.bewegung.interaktion_m,
            ),
            ActionKind::Upgrade { vehicle, path } => upgrade(
                action,
                *vehicle,
                *path,
                &values,
                &mut fleet,
                &players,
                &mut ledger,
            ),
            _ => continue,
        };
        if let Some(feedback) = feedback.as_deref_mut() {
            feedback.record(action, &result);
        }
        if let Err(message) = result
            && action.player == local.0
        {
            toasts.0.push(message.into());
        }
    }
}

type Outcome = Result<(), &'static str>;

fn buy_error(error: BuyError) -> &'static str {
    match error {
        BuyError::Duplicate => "Auftrag bereits verbucht",
        BuyError::NotEnoughMoney => "Nicht genug Geld",
        BuyError::InvalidPrice => "Ungültiger Preis",
    }
}

fn connected(players: &Players, id: PlayerId) -> Result<&PlayerState, &'static str> {
    players
        .get(id)
        .filter(|p| p.connected)
        .ok_or("Spieler nicht verbunden")
}

fn buy_vehicle(
    action: &Action,
    item: &ItemKey,
    at: DVec3,
    values: &Balancing,
    radius_m: f64,
    fleet: &mut ResMut<Fleet>,
    players: &Players,
    ledger: &mut ResMut<Ledger>,
    base: Option<&crate::game::home_base::HomeBase>,
    terrain: Option<&VolumeContact<'_>>,
) -> Outcome {
    let buyer = connected(players, action.player)?;
    let kind = VehicleKind::from_key(&item.key).ok_or("Unbekanntes Fahrzeug")?;
    let price = catalog::price(values, item).ok_or("Unbekanntes Fahrzeug")?;
    if !at.is_finite() {
        return Err("Ungültiger Stellplatz");
    }
    let pos = fleet
        .parking_spot(
            kind,
            buyer,
            players,
            at,
            values.bewegung.interaktion_m,
            radius_m,
            base,
            terrain,
        )
        .ok_or("Kein freier Stellplatz")?;
    let id = VehicleId(fleet.next);
    let next = fleet
        .next
        .checked_add(1)
        .ok_or("Keine Fahrzeugnummer frei")?;
    if fleet.all.contains_key(&id) {
        return Err("Fahrzeugnummer bereits vergeben");
    }
    let mut vehicle = Vehicle {
        id,
        kind,
        pos,
        last_pos: pos,
        forward: tangent(buyer.pose.look, pos.normalize()),
        speed: 0.0,
        breite_stufe: 0,
        tempo_stufe: 0,
        driver: None,
        intent: DriveIntent::default(),
        energy: 0.0,
        working: false,
        flying: false,
    };
    // Historische Starthilfe: nur die Basisfuellung, auch nach Forschung.
    // Der zusaetzliche Platz wird allein aus realem Gas/Strom aufgefuellt.
    vehicle.energy = vehicle.capacity(values);
    ledger.buy(action.order(), price).map_err(buy_error)?;
    fleet.next = next;
    fleet.all.insert(id, vehicle);
    Ok(())
}

fn enter(
    player: PlayerId,
    id: VehicleId,
    values: &Balancing,
    radius_m: f64,
    fleet: &mut ResMut<Fleet>,
    players: &mut ResMut<Players>,
) -> Outcome {
    let state = connected(players, player)?;
    if state.vehicle.is_some() {
        return Err("Du sitzt bereits in einem Fahrzeug");
    }
    if !state.motion.grounded {
        return Err("Erst auf dem Boden einsteigen");
    }
    let vehicle = fleet.all.get(&id).ok_or("Fahrzeug nicht vorhanden")?;
    match vehicle.driver {
        None => {}
        Some(Driver::Helper) => return Err("Ein Helfer fährt dieses Fahrzeug"),
        Some(Driver::Player(_)) => return Err("Der Fahrersitz ist besetzt"),
    }
    if vehicle.flying {
        return Err("Erst landen, dann einsteigen");
    }
    if vehicle.reach_m(state.pose.pos, radius_m) > values.bewegung.interaktion_m {
        return Err("Zu weit vom Fahrzeug entfernt");
    }
    let vehicle = fleet.all.get_mut(&id).unwrap();
    vehicle.driver = Some(Driver::Player(player));
    vehicle.intent = DriveIntent {
        fly: vehicle.kind == VehicleKind::Raumschiff && vehicle.flying,
        ..default()
    };
    let state = players.get_mut(player).unwrap();
    state.vehicle = Some(id);
    state.reset_motion(radius_m);
    Ok(())
}

fn exit(
    player: PlayerId,
    radius_m: f64,
    fleet: &mut ResMut<Fleet>,
    players: &mut ResMut<Players>,
    terrain: Option<&VolumeContact<'_>>,
    max_drop: f64,
) -> Outcome {
    let Some(vehicle) = connected(players, player)?
        .vehicle
        .and_then(|id| fleet.all.get(&id))
        .filter(|v| v.driver == Some(Driver::Player(player)))
    else {
        return Err("Du sitzt in keinem Fahrzeug");
    };
    if vehicle.flying {
        return Err(match vehicle.kind {
            VehicleKind::Raumschiff => "Erst in den Schwebemodus wechseln",
            _ => "Erst landen, dann aussteigen",
        });
    }
    let id = vehicle.id;
    let pose = fleet
        .exit_pose_world(vehicle, radius_m, terrain, max_drop)
        .ok_or("Kein sicherer Ausstieg auf diesem Boden")?;
    let vehicle = fleet.all.get_mut(&id).unwrap();
    vehicle.driver = None;
    vehicle.intent = DriveIntent::default();
    vehicle.working = false;
    let state = players.get_mut(player).unwrap();
    state.vehicle = None;
    state.pose = pose;
    state.reset_motion(if terrain.is_some() {
        pose.pos.length()
    } else {
        radius_m
    });
    Ok(())
}

fn upgrade(
    action: &Action,
    id: VehicleId,
    path: UpgradePath,
    values: &Balancing,
    fleet: &mut ResMut<Fleet>,
    players: &Players,
    ledger: &mut ResMut<Ledger>,
) -> Outcome {
    connected(players, action.player)?;
    let vehicle = fleet.all.get(&id).ok_or("Fahrzeug nicht vorhanden")?;
    let level = match path {
        UpgradePath::Breite => vehicle.breite_stufe,
        UpgradePath::Tempo => vehicle.tempo_stufe,
    };
    let price = catalog::upgrade_price(values, vehicle.kind.key(), path, level)
        .filter(|_| level < 3)
        .ok_or("Kein weiterer Ausbau möglich")?;
    ledger.buy(action.order(), price).map_err(buy_error)?;
    let vehicle = fleet.all.get_mut(&id).unwrap();
    match path {
        UpgradePath::Breite => vehicle.breite_stufe += 1,
        UpgradePath::Tempo => vehicle.tempo_stufe += 1,
    }
    Ok(())
}

/// Fahrer sitzen im Fahrzeug und halten kein Werkzeug in Betrieb.
fn seat_poses(fleet: Res<Fleet>, mut players: ResMut<Players>) {
    let mut changed = false;
    for player in &mut players.bypass_change_detection().0 {
        let Some(vehicle) = player.vehicle.and_then(|id| fleet.all.get(&id)) else {
            continue;
        };
        if player.pose.pos != vehicle.pos || player.using_tool {
            player.pose.pos = vehicle.pos;
            player.using_tool = false;
            changed = true;
        }
    }
    if changed {
        players.set_changed();
    }
}

#[cfg(test)]
pub(crate) mod vehicle_supply_tests {
    use super::*;
    use crate::{
        session::Replication,
        supply::{
            gas::{GasField, GasNetwork},
            placement::{Building, Buildings},
        },
    };
    use bevy::ecs::system::RunSystemOnce;

    pub(crate) fn values() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }

    pub(crate) fn point(radius: f64, meters: f64) -> DVec3 {
        let angle = meters / radius;
        DVec3::new(angle.cos(), 0.0, angle.sin()) * radius
    }

    pub(crate) fn vehicle(kind: VehicleKind, pos: DVec3) -> Vehicle {
        Vehicle {
            id: VehicleId(0),
            kind,
            pos,
            last_pos: pos,
            forward: tangent(DVec3::Z, pos.normalize()),
            speed: 0.0,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: Some(Driver::Player(PlayerId::HOST)),
            intent: DriveIntent::default(),
            energy: 0.0,
            working: false,
            flying: false,
        }
    }

    pub(crate) fn insert_building(buildings: &mut Buildings, id: u32, kind: BuildKind, pos: DVec3) {
        let id = BuildingId(id);
        buildings.all.insert(
            id,
            Building {
                id,
                kind,
                pos,
                heading: tangent(DVec3::Z, pos.normalize()),
            },
        );
        buildings.next = buildings.next.max(id.0);
    }

    pub(crate) fn gas_at(pos: DVec3) -> (GasNetwork, Buildings) {
        let mut gas = GasNetwork::default();
        gas.fields.push(GasField {
            id: GasFieldId(0),
            hex: HexId(0),
            pos,
            revealed: true,
        });
        let mut buildings = Buildings::default();
        insert_building(
            &mut buildings,
            1,
            BuildKind::Gasanschluss {
                field: GasFieldId(0),
            },
            pos,
        );
        (gas, buildings)
    }

    pub(crate) fn clock() -> Time {
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs(1));
        time
    }

    fn perform(world: &mut World, actions: Vec<Action>) {
        world.resource_mut::<TickActions>().0 = actions;
        world.run_system_once(apply_fleet_actions).unwrap();
    }
    fn action(player: PlayerId, seq: u32, kind: ActionKind) -> Action {
        Action { player, seq, kind }
    }

    #[test]
    fn purchase_drive_upgrade_and_exclusive_seat() {
        let mut app = App::new();
        app.add_plugins(FleetPlugin);
        let world = app.world_mut();
        let b = values();
        let radius = b.welt.radius_m as f64;
        let pos = point(radius, 0.0);
        let pose = PlayerPose {
            pos,
            look: DVec3::Z,
        };
        let mut players = Players::default();
        players.join(PlayerId::HOST, pose);
        players.join(PlayerId::GUEST, pose);
        let mut ledger = Ledger::default();
        ledger.money = 1_000_000.0;
        world.insert_resource(PlanetGrid::new(radius, b.welt.hex_ziel_m2));
        world.insert_resource(b.clone());
        world.insert_resource(players);
        world.insert_resource(ledger);
        world.init_resource::<LocalPlayer>();
        world.init_resource::<Toasts>();
        world.init_resource::<TickActions>();
        let buy = action(
            PlayerId::HOST,
            1,
            ActionKind::Buy {
                item: ItemKey {
                    category: Category::Fahrzeug,
                    key: "unimog".into(),
                },
                at: point(radius, 5.0),
            },
        );
        perform(world, vec![buy.clone(), buy]);
        let id = VehicleId(0);
        let fleet = world.resource::<Fleet>();
        assert_eq!(fleet.all.len(), 1);
        assert_eq!(fleet.all[&id].energy, b.fahrzeuge["unimog"].tank_l.unwrap());
        assert_eq!(
            world.resource::<Ledger>().money,
            1_000_000.0 - b.fahrzeuge["unimog"].preis
        );
        {
            let mut players = world.resource_mut::<Players>();
            let host = players.get_mut(PlayerId::HOST).unwrap();
            host.motion.grounded = false;
            host.motion.vertical_m_s = 3.0;
        }
        perform(
            world,
            vec![action(PlayerId::HOST, 2, ActionKind::EnterVehicle(id))],
        );
        assert_eq!(world.resource::<Fleet>().all[&id].driver, None);
        {
            let mut players = world.resource_mut::<Players>();
            let host = players.get_mut(PlayerId::HOST).unwrap();
            host.motion.grounded = true;
            host.motion.velocity = DVec3::Z * 4.0;
            host.motion.sprinting = true;
        }
        perform(
            world,
            vec![
                action(PlayerId::HOST, 2, ActionKind::EnterVehicle(id)),
                action(PlayerId::GUEST, 1, ActionKind::EnterVehicle(id)),
            ],
        );
        assert_eq!(
            world.resource::<Fleet>().all[&id].driver,
            Some(Driver::Player(PlayerId::HOST))
        );
        assert_eq!(
            world
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .vehicle,
            None
        );
        let motion = &world
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .motion;
        assert_eq!(motion.velocity, DVec3::ZERO);
        assert_eq!(motion.vertical_m_s, 0.0);
        assert!(!motion.sprinting);
        // Only the seated host's input is accepted; the guest cannot steer.
        world.resource_mut::<TickActions>().0 = vec![
            action(
                PlayerId::HOST,
                3,
                ActionKind::Drive(DriveIntent {
                    throttle: 1.0,
                    ..default()
                }),
            ),
            action(
                PlayerId::GUEST,
                2,
                ActionKind::Drive(DriveIntent {
                    throttle: -1.0,
                    ..default()
                }),
            ),
        ];
        world.run_system_once(begin_vehicle_tick).unwrap();
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            assert_eq!(v.intent.throttle, 1.0);
            let old_pos = v.pos;
            let speed = v.max_speed(&b);
            super::super::drive::drive_surface(v, radius, speed, 0.0, 1.0);
            assert!(v.pos.distance(old_pos) > 0.1);
            assert!((v.pos.length() - radius).abs() < 1e-8);
        }
        world.run_system_once(seat_poses).unwrap();
        assert_eq!(
            world
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .pose
                .pos,
            world.resource::<Fleet>().all[&id].pos
        );
        let funds = world.resource::<Ledger>().money;
        for (i, path) in [UpgradePath::Breite, UpgradePath::Tempo]
            .into_iter()
            .enumerate()
        {
            for level in 0..4 {
                let buy = action(
                    PlayerId::HOST,
                    4 + i as u32 * 4 + level,
                    ActionKind::Upgrade { vehicle: id, path },
                );
                perform(world, vec![buy.clone(), buy]);
            }
        }
        let v = &world.resource::<Fleet>().all[&id];
        assert_eq!((v.breite_stufe, v.tempo_stufe), (3, 3));
        assert_eq!(v.width_m(&b), b.fahrzeuge["unimog"].breite_m[3]);
        assert_eq!(v.max_speed(&b), b.fahrzeuge["unimog"].tempo_m_pro_s[3]);
        let share: f64 = b
            .upgrades
            .breite_preisanteil
            .iter()
            .chain(&b.upgrades.tempo_preisanteil)
            .sum();
        assert!(
            (world.resource::<Ledger>().money - (funds - share * b.fahrzeuge["unimog"].preis))
                .abs()
                < 1e-6
        );
        // Serialize the actual fleet resource using its registered replication hook.
        let replication = world.resource::<Replication>();
        let state = replication
            .0
            .iter()
            .find(|state| state.key == "flotte")
            .unwrap();
        let bytes = (state.encode)(world);
        let restored: Fleet = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(restored.all, world.resource::<Fleet>().all);
        // A stale passenger reference must never dislodge the real driver.
        world
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .vehicle = Some(id);
        perform(
            world,
            vec![action(PlayerId::GUEST, 3, ActionKind::ExitVehicle)],
        );
        assert_eq!(
            world.resource::<Fleet>().all[&id].driver,
            Some(Driver::Player(PlayerId::HOST))
        );
        world
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .connected = false;
        world.run_system_once(begin_vehicle_tick).unwrap();
        assert_eq!(world.resource::<Fleet>().all[&id].driver, None);
        assert_eq!(
            world
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .vehicle,
            None
        );
        // Helpers share the exact same exclusive driver slot.
        world
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .driver = Some(Driver::Helper);
        let pos = world.resource::<Fleet>().all[&id].pos;
        let mut players = world.resource_mut::<Players>();
        let guest = players.get_mut(PlayerId::GUEST).unwrap();
        guest.pose.pos = pos;
        guest.vehicle = None;
        perform(
            world,
            vec![action(PlayerId::GUEST, 4, ActionKind::EnterVehicle(id))],
        );
        assert_eq!(
            world.resource::<Fleet>().all[&id].driver,
            Some(Driver::Helper)
        );
        assert_eq!(
            world
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .vehicle,
            None
        );
    }
}
