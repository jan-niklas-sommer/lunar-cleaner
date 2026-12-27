//! E130: real team-owned next station stage and ID-only parking disposition.
//! No fleet/robot creation, duplicate stock, teleport, fuel, new movement
//! controller, fake prefab or mutable second wallet. The native integration
//! consumes the measured bay/door/route contract and existing E109 movement.
use crate::{
    automation::robots::Robots,
    balancing::{
        Balancing,
        campaign::{CampaignSettings, StationSettings},
    },
    economy::ledger::{BuyError, Ledger},
    game::home_base::HomeBase,
    models::base_workshop::{LayoutIdentity, LocalBounds, StationStage, WorkshopState},
    planet::{grid::PlanetGrid, volume_round::VolumeRound},
    session::{
        Players, Role, TICK_HZ,
        types::{BuildKind, BuildingId, OrderId, PlayerId, RobotId, VehicleId},
    },
    supply::{gas::GasNetwork, placement::Buildings, solar::PowerNetwork},
    vehicles::{
        fleet::{Driver, Fleet, VehicleKind},
        terrain_contact::{ContactSpec, VolumeContact, parking_pose, vehicle_parking_pose},
    },
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SNAPSHOT_VERSION: u32 = 1;
pub const LAYOUT_VERSION: u32 = 1;
// Existing approved native models, transformed GLB primitive bounds in
// metres (rounded outward to mm), not invented footprint/balancing values.
pub const CESSNA: &str = "models/e226/buschflugzeug_lod0.glb";
pub const SMALL_ROBOT: &str = "models/bots/kleiner_roboter.glb";
pub const LARGE_ROBOT: &str = "models/bots/grosser_roboter.glb";
pub const STORE: &str = "models/supply/speicher.glb";
pub const CESSNA_HALF_X: f64 = 5.495;
pub const CESSNA_TAIL: f64 = 4.950;
pub const CESSNA_NOSE: f64 = 3.530;
pub const CESSNA_HEIGHT: f64 = 3.066;
pub const CESSNA_PROP_SWEEP_RADIUS: f64 = 1.310; // actual Joint_Propeller descendants, full rotation
pub const CESSNA_PROP_PIVOT: DVec3 = DVec3::new(0., 1.44, -3.16);
pub const SMALL_ROBOT_BOUNDS: DVec3 = DVec3::new(0.537, 0.608, 0.850);
pub const LARGE_ROBOT_BOUNDS: DVec3 = DVec3::new(1.611, 1.823, 2.550);
pub const STORE_BOUNDS: DVec3 = DVec3::new(1.528, 2.015, 1.090);
// Local bay geometry requires straight taxi while passing the posts. Not a
// replacement for flight controls or a new movement/flight physics setting.
const ALIGNMENT_ANGLE: f64 = 5.0;
const ANCHOR_TOLERANCE: f64 = 0.02;
const ARRIVAL_MARGIN_M: f64 = 0.25;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BerthId {
    Aircraft,
    RobotLeft,
    RobotRight,
    StoreLeft,
    StoreRight,
}
impl BerthId {
    pub fn mobile(self) -> bool {
        matches!(self, Self::Aircraft | Self::RobotLeft | Self::RobotRight)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ExistingUnit {
    Aircraft(VehicleId),
    Robot(RobotId),
    Store(BuildingId),
}
impl ExistingUnit {
    fn accepts(self, slot: BerthId) -> bool {
        matches!(
            (self, slot),
            (Self::Aircraft(_), BerthId::Aircraft)
                | (Self::Robot(_), BerthId::RobotLeft | BerthId::RobotRight)
                | (Self::Store(_), BerthId::StoreLeft | BerthId::StoreRight)
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BerthPhase {
    Reserved,
    Parked,
    Departing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub unit: ExistingUnit,
    pub phase: BerthPhase,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bay {
    pub id: BerthId,
    /// Body-space plan relative to HomeBase, y sampled from E109 at use.
    pub site: DVec3,
    pub exit: DVec3,
    /// Actual measured unoccupied lane with safety envelope incl. doorway.
    pub corridor: LocalBounds,
    pub berth: LocalBounds,
    pub door_sweep: Option<LocalBounds>,
    pub half_width_m: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HangarIdentity {
    pub version: u32,
    pub workshop: LayoutIdentity,
    pub rear_site: bool,
    pub robot_widths: [f64; 2],
    pub aircraft_contact: ContactSpec,
    pub robot_contact: [ContactSpec; 2],
    pub store_contact: ContactSpec,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HangarPlan {
    identity: HangarIdentity,
    pub bays: BTreeMap<BerthId, Bay>,
    pub roof: LocalBounds,
    /// Measured bed foundation and roof coordinates, not render-only plates.
    pub posts: Vec<(DVec3, DVec3)>,
    pub anchors: BTreeMap<String, DVec3>,
}
fn bounds(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> LocalBounds {
    LocalBounds {
        min: DVec3::new(x0.min(x1), y0, z0),
        max: DVec3::new(x0.max(x1), y1, z1),
    }
}
fn planar(b: LocalBounds, p: DVec3, c: f64) -> bool {
    p.x >= b.min.x - c && p.x <= b.max.x + c && p.z >= b.min.z - c && p.z <= b.max.z + c
}
fn overlaps(a: LocalBounds, b: LocalBounds, c: f64) -> bool {
    a.min.x - c <= b.max.x
        && a.max.x + c >= b.min.x
        && a.min.z - c <= b.max.z
        && a.max.z + c >= b.min.z
}
fn radius(b: DVec3) -> f64 {
    b.x.hypot(b.z)
}
fn swept(b: LocalBounds, a: DVec3, z: DVec3, r: f64, h: f64) -> bool {
    swept_axes(b, a, z, DVec3::new(r, h + r, r))
}
fn swept_axes(b: LocalBounds, a: DVec3, z: DVec3, ext: DVec3) -> bool {
    if !(a.is_finite() && z.is_finite() && ext.is_finite() && ext.min_element() >= 0.) {
        return true;
    }
    let min = b.min - ext;
    let max = b.max + ext;
    let d = z - a;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for i in 0..3 {
        if d[i].abs() < 1e-12 {
            if a[i] < min[i] || a[i] > max[i] {
                return false;
            }
        } else {
            let t = (min[i] - a[i]) / d[i];
            let u = (max[i] - a[i]) / d[i];
            lo = lo.max(t.min(u));
            hi = hi.min(t.max(u));
            if lo > hi {
                return false;
            }
        }
    }
    true
}
impl HangarPlan {
    pub fn identity(&self) -> &HangarIdentity {
        &self.identity
    }
    fn survey(
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        values: &Balancing,
        workshop: &WorkshopState,
        gas: &GasNetwork,
    ) -> Result<Self, String> {
        home.validate(grid, &values.homebase)?;
        let old = workshop.plan();
        let w = old.identity();
        if !home.enabled
            || w.anchor != home.anchor
            || w.forward != home.forward
            || w.radius_m != grid.radius()
            || w.seed != volume.profile.seed
            || w.spec != home.spec
            || w.side.abs() != 1
        {
            return Err("E130 E129-Plan passt nicht zum bestaetigten Weltanker".into());
        }
        let specs = &volume.profile.strata.fahrwerk;
        let widths = [
            values.automatisierung.kleiner_roboter.breite_m,
            values.automatisierung.grosser_roboter.breite_m,
        ];
        let robot_contact = [
            specs
                .robot("kleiner_roboter", widths[0])
                .ok_or("E130 kleiner Roboter fehlt")?,
            specs
                .robot("grosser_roboter", widths[1])
                .ok_or("E130 grosser Roboter fehlt")?,
        ];
        let aircraft_contact = specs.vehicle(VehicleKind::Cessna).clone();
        let store_contact = specs
            .fundamente
            .get("speicher")
            .ok_or("E130 echtes Speicherfundament fehlt")?
            .clone();
        let robot_half = (radius(SMALL_ROBOT_BOUNDS) * widths[0])
            .max(radius(LARGE_ROBOT_BOUNDS) * widths[1] / 3.)
            .max(robot_contact[0].half_extent())
            .max(robot_contact[1].half_extent());
        let c = home.spec.collision_radius_m;
        let plane_half = CESSNA_HALF_X + CESSNA_TAIL * ALIGNMENT_ANGLE.to_radians().sin() + c;
        let robot_half = robot_half + c;
        let store_half = radius(STORE_BOUNDS).max(store_contact.half_extent()) + c;
        let side = -(w.side as f64);
        let half_z = (CESSNA_TAIL + CESSNA_NOSE) * 0.5 + c * 3. + 1.;
        let clearance = CESSNA_HEIGHT
            .max((LARGE_ROBOT_BOUNDS.y * widths[1] / 3.).max(SMALL_ROBOT_BOUNDS.y * widths[0]))
            .max(STORE_BOUNDS.y)
            + c;
        let rim = home.spec.post_width_m + c;
        let r = grid.radius();
        let bed = r - volume.relief.starter_depth_mm() as f64 / 1000.;
        // Shelter supports must remain in the actual immutable flat starter bed;
        // a real E109 route still checks thaw/water on every actual move.
        for rear_site in [false, true] {
            let x0 = if rear_site {
                c * 2.
            } else {
                home.deck_half_width() + c * 2.
            };
            let z = if rear_site {
                home.deck_half_length() + half_z + c * 2.
            } else {
                0.
            };
            let z0 = z - half_z;
            let z1 = z + half_z;
            let ac = x0 + rim + plane_half;
            let rc0 = ac + plane_half + rim + robot_half;
            let rc1 = rc0 + robot_half + rim + robot_half;
            let x1 = rc1 + robot_half + rim;
            let bottom = bed - r - (x1 * x1 + (z1 + half_z).powi(2)) / (r + bed); // conservative low y of the terrain patch
            let roof_y = clearance;
            let roof = bounds(
                side * x0,
                side * x1,
                bottom,
                roof_y + home.spec.roof_thickness_m,
                z0,
                z1,
            );
            let mut bays = BTreeMap::new();
            let mk = |id, x, half, depth, exit_z, site_z| Bay {
                id,
                site: DVec3::new(side * x, 0., site_z),
                exit: DVec3::new(side * x, 0., exit_z),
                corridor: bounds(
                    side * (x - half),
                    side * (x + half),
                    bottom,
                    roof_y,
                    site_z - depth,
                    exit_z + depth,
                ),
                berth: bounds(
                    side * (x - half),
                    side * (x + half),
                    bottom,
                    roof_y,
                    site_z - depth,
                    site_z + depth,
                ),
                door_sweep: Some(bounds(
                    side * (x - half),
                    side * (x + half),
                    bottom,
                    roof_y,
                    z1 - home.spec.post_width_m,
                    z1 + home.spec.post_width_m,
                )),
                half_width_m: half,
            };
            bays.insert(
                BerthId::Aircraft,
                mk(
                    BerthId::Aircraft,
                    ac,
                    plane_half,
                    CESSNA_TAIL + c,
                    z1 + CESSNA_HALF_X.hypot(CESSNA_TAIL) + c,
                    z,
                ),
            );
            bays.insert(
                BerthId::RobotLeft,
                mk(
                    BerthId::RobotLeft,
                    rc0,
                    robot_half,
                    robot_half,
                    z1 + robot_half + c,
                    z,
                ),
            );
            bays.insert(
                BerthId::RobotRight,
                mk(
                    BerthId::RobotRight,
                    rc1,
                    robot_half,
                    robot_half,
                    z1 + robot_half + c,
                    z,
                ),
            );
            // Fixed storage pads behind the robot lanes, not in robot/plane
            // route, and never an automatically created storage inventory.
            let sz = z0 - store_half - c;
            for (id, x) in [(BerthId::StoreLeft, rc0), (BerthId::StoreRight, rc1)] {
                let a = bounds(
                    side * (x - store_half),
                    side * (x + store_half),
                    bottom,
                    roof_y,
                    sz - store_half,
                    sz + store_half,
                );
                bays.insert(
                    id,
                    Bay {
                        id,
                        site: DVec3::new(side * x, 0., sz),
                        exit: DVec3::new(side * x, 0., sz),
                        corridor: a,
                        berth: a,
                        door_sweep: None,
                        half_width_m: store_half,
                    },
                );
            }
            // No old workshop/ramp, base foundation or known/unrevealed gas
            // field may be occupied by the new module. Optional second site
            // sits behind the original station on the opposite side.
            let old_base = bounds(
                -home.deck_half_width(),
                home.deck_half_width(),
                bottom,
                roof_y,
                home.ramp_front_z(),
                home.deck_half_length(),
            );
            let zones = std::iter::once(roof).chain(bays.values().map(|b| b.corridor));
            if zones.clone().any(|a| {
                overlaps(a, old.deck, c) || overlaps(a, old.ramp, c) || overlaps(a, old_base, c)
            }) {
                continue;
            }
            if gas.fields.iter().any(|g| {
                let p = home.local(g.pos.normalize() * r);
                zones
                    .clone()
                    .any(|a| planar(a, p, values.versorgung.bauabstand_m))
            }) {
                continue;
            }
            if bays.values().any(|b| {
                b.id.mobile()
                    && bays
                        .values()
                        .any(|other| other.id != b.id && overlaps(b.corridor, other.corridor, 0.))
            }) {
                continue;
            }
            let support_x = [
                x0 + home.spec.post_width_m * 0.5,
                ac + plane_half + rim * 0.5,
                rc0 + robot_half + rim * 0.5,
                x1 - home.spec.post_width_m * 0.5,
            ];
            let mut posts = Vec::new();
            let mut anchors = BTreeMap::new();
            let mut valid = true;
            for x in support_x {
                for z in [
                    z0 + home.spec.post_width_m * 0.5,
                    z1 - home.spec.post_width_m * 0.5,
                ] {
                    let x = side * x;
                    let y = (bed * bed - x * x - z * z).sqrt() - r;
                    let p = DVec3::new(x, y, z);
                    let absolute = home.point(p);
                    let dir = absolute.normalize();
                    if !y.is_finite()
                        || (dir - home.anchor).length() * r + c > volume.relief.start_radius_m()
                        || volume
                            .relief
                            .ground_radius(dir)
                            .is_none_or(|a| (a - absolute.length()).abs() > 0.005)
                    {
                        valid = false;
                        break;
                    }
                    posts.push((p, DVec3::new(x, roof_y, z)));
                }
            }
            if !valid || posts.len() != 8 {
                continue;
            }
            anchors.insert("HangarRoot".into(), DVec3::ZERO);
            for (i, (a, b)) in posts.iter().enumerate() {
                anchors.insert(format!("Post_Foot_{i}"), *a);
                anchors.insert(format!("Post_Top_{i}"), *b);
            }
            for (id, b) in &bays {
                let k = format!("{id:?}");
                anchors.insert(format!("Berth_{k}"), b.site);
                anchors.insert(format!("Exit_{k}"), b.exit);
                if id.mobile() {
                    anchors.insert(format!("Door_Lower_{k}"), DVec3::new(b.site.x, 0., z1));
                    anchors.insert(format!("Door_Upper_{k}"), DVec3::new(b.site.x, roof_y, z1));
                }
            }
            let plan = Self {
                identity: HangarIdentity {
                    version: LAYOUT_VERSION,
                    workshop: w.clone(),
                    rear_site,
                    robot_widths: widths,
                    aircraft_contact: aircraft_contact.clone(),
                    robot_contact: robot_contact.clone(),
                    store_contact: store_contact.clone(),
                },
                bays,
                roof,
                posts,
                anchors,
            };
            // Site identity must not change after thaw. Actual current E109
            // support is checked at purchase and every disposition; a trench
            // later may temporarily close a lane, not relocate the hangar.
            return Ok(plan);
        }
        Err("E130 keine freie nachweislich tragfaehige getrennte Stationserweiterung; Bestand bleibt unveraendert".into())
    }
    pub fn reserves_surface(&self, home: &HomeBase, at: DVec3, c: f64) -> bool {
        let Some(dir) = at.try_normalize() else {
            return false;
        };
        if dir.dot(home.anchor) < 0.7 || !c.is_finite() || c < 0. {
            return false;
        }
        let p = home.local(dir * home.radius_m);
        planar(self.roof, p, c) || self.bays.values().any(|b| planar(b.corridor, p, c))
    }
    /// Existing contact solver chooses the actual root on the changing terrain.
    /// Returned direction is a marker/route goal, never a set-position command.
    pub fn target(
        &self,
        home: &HomeBase,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        id: BerthId,
        depart: bool,
    ) -> Option<(DVec3, DVec3)> {
        let b = self.bays.get(&id)?;
        let local = if depart { b.exit } else { b.site };
        let direction = home.point(local).normalize();
        let forward = home.back().reject_from_normalized(direction).normalize();
        let contact = VolumeContact { grid, volume };
        let pos = if id == BerthId::Aircraft {
            vehicle_parking_pose(&contact, VehicleKind::Cessna, direction, forward)?
        } else {
            let spec = if id.mobile() {
                &self.identity.robot_contact[1]
            } else {
                &self.identity.store_contact
            };
            parking_pose(&contact, spec, direction, forward)?
        };
        Some((pos, forward))
    }
}

/// Supplied only by actual loaded native building/door/collider adapter.
/// No such hangar model currently exists, so no production debit is possible.
#[derive(Clone, Debug)]
pub struct HangarMeasurement {
    pub asset: String,
    pub anchors: BTreeMap<String, DVec3>,
    pub bays: BTreeMap<BerthId, Bay>,
    pub roof: LocalBounds,
}
#[derive(Clone, Debug)]
pub struct ReadyHangar {
    plan: HangarPlan,
}
impl ReadyHangar {
    pub fn verify(plan: &HangarPlan, m: &HangarMeasurement) -> Result<Self, String> {
        if !m.asset.starts_with("models/") || !m.asset.ends_with(".glb") || m.asset.contains("..") {
            return Err("E130 kein konkretes integriertes Hangarmodell".into());
        }
        if m.bays != plan.bays || m.roof != plan.roof {
            return Err("E130 gemessene Door/Route/Kollisionshuellen ungleich Layout".into());
        }
        for (k, p) in &plan.anchors {
            if m.anchors
                .get(k)
                .is_none_or(|a| !a.is_finite() || a.distance(*p) > ANCHOR_TOLERANCE)
            {
                return Err(format!("E130 Modellanker {k} fehlt oder weicht ab"));
            }
        }
        Ok(Self { plan: plan.clone() })
    }
}

pub struct HangarContext<'a> {
    pub workshop: &'a WorkshopState,
    pub home: &'a HomeBase,
    pub grid: &'a PlanetGrid,
    pub volume: &'a VolumeRound,
    pub values: &'a Balancing,
    pub players: &'a Players,
    pub fleet: &'a Fleet,
    pub robots: &'a Robots,
    pub buildings: &'a Buildings,
    pub gas: &'a GasNetwork,
    pub power: &'a PowerNetwork,
    /// Real native doors physically open and cleared; not a button request.
    pub open_doors: &'a BTreeSet<BerthId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HangarStatus {
    Ready,
    Purchased,
    AlreadyOwned,
    WorkshopRequired,
    LayoutMismatch,
    AwaitingAssets,
    Occupied,
    UnsafeSupport,
    InsufficientFunds,
    InvalidPrice,
    LedgerDuplicate,
    Unauthorized,
    InvalidSequence,
    StaleOrder,
    UnknownUnit,
    WrongSlot,
    DuplicateSlot,
    DuplicateUnit,
    UnitBusy,
    AwaitDoor,
    NotParked,
    NotReserved,
    Reserved,
    Departing,
    Released,
}
impl HangarContext<'_> {
    fn unit_position(&self, id: ExistingUnit) -> Option<DVec3> {
        match id {
            ExistingUnit::Aircraft(id) => self
                .fleet
                .all
                .get(&id)
                .filter(|v| v.kind == VehicleKind::Cessna)
                .map(|v| v.pos),
            ExistingUnit::Robot(id) => self
                .robots
                .all
                .get(&id)
                .filter(|r| matches!(r.key.as_str(), "kleiner_roboter" | "grosser_roboter"))
                .map(|r| r.pos),
            ExistingUnit::Store(id) => self
                .buildings
                .all
                .get(&id)
                .filter(|b| b.kind == BuildKind::Speicher)
                .map(|b| b.pos),
        }
    }
    fn busy(&self, unit: ExistingUnit, player: PlayerId) -> bool {
        match unit {
            ExistingUnit::Aircraft(id) => {
                self.fleet.all.get(&id).is_none_or(|v| {
                    v.driver.is_some_and(|d| d != Driver::Player(player)) || v.flying
                })
            }
            ExistingUnit::Robot(id) => self
                .robots
                .all
                .get(&id)
                .is_none_or(|r| r.hex.is_some() || r.working),
            ExistingUnit::Store(id) => !self.power.stored_kwh.contains_key(&id),
        }
    }
    fn occupied(&self, bounds: LocalBounds, ignore: Option<ExistingUnit>) -> bool {
        let c = self.home.spec.collision_radius_m;
        let test = |a, z, r, h| swept(bounds, self.home.local(a), self.home.local(z), r, h);
        for p in self.players.0.iter().filter(|p| p.connected) {
            if matches!(ignore,Some(ExistingUnit::Aircraft(id)) if p.vehicle==Some(id)) {
                continue;
            }
            if test(
                p.pose.pos,
                p.pose.pos + p.motion.velocity / TICK_HZ,
                c,
                self.values.bewegung.augenhoehe_m + c,
            ) {
                return true;
            }
        }
        for (id, v) in &self.fleet.all {
            if ignore == Some(ExistingUnit::Aircraft(*id)) {
                continue;
            }
            if v.kind == VehicleKind::Cessna {
                let a = self.home.local(v.last_pos);
                let z = self.home.local(v.pos + (v.pos - v.last_pos));
                let f = self.home.local(v.pos + v.forward) - self.home.local(v.pos);
                let horizontal = f.x.hypot(f.z);
                if !horizontal.is_finite() || horizontal < 1e-8 {
                    return true;
                }
                let (x, zf) = (f.x.abs() / horizontal, f.z.abs() / horizontal);
                let ext = DVec3::new(
                    CESSNA_HALF_X * zf + CESSNA_TAIL * x + ANCHOR_TOLERANCE,
                    CESSNA_HEIGHT + ANCHOR_TOLERANCE,
                    CESSNA_HALF_X * x + CESSNA_TAIL * zf + ANCHOR_TOLERANCE,
                );
                if swept_axes(bounds, a, z, ext) {
                    return true;
                }
            } else {
                let rad = v.kind.hull_radius_m().max(v.width_m(self.values) * 0.5);
                if test(v.last_pos, v.pos + (v.pos - v.last_pos), rad, 2. * rad) {
                    return true;
                }
            }
        }
        for (id, r) in &self.robots.all {
            if ignore == Some(ExistingUnit::Robot(*id)) {
                continue;
            }
            let width = if r.key == "grosser_roboter" {
                radius(LARGE_ROBOT_BOUNDS) * self.values.automatisierung.grosser_roboter.breite_m
                    / 3.
            } else {
                radius(SMALL_ROBOT_BOUNDS) * self.values.automatisierung.kleiner_roboter.breite_m
            };
            if test(r.pos, r.pos, width, width * 2.) {
                return true;
            }
        }
        for (id, b) in &self.buildings.all {
            if ignore == Some(ExistingUnit::Store(*id)) {
                continue;
            }
            let clearance = if b.kind == BuildKind::Speicher {
                radius(STORE_BOUNDS)
            } else {
                self.values.versorgung.bauabstand_m
            };
            if test(b.pos, b.pos, clearance, 2. * clearance) {
                return true;
            }
            // Existing actual connections may cross an otherwise empty bay.
            let source = match b.kind {
                BuildKind::Pipeline { from } => Some(from),
                BuildKind::Solarzelle { speicher } => Some(speicher),
                _ => None,
            };
            if let Some(from) = source.and_then(|id| self.buildings.all.get(&id)) {
                // Bounded near-base arc sampling, same geometric source path
                // convention as the existing placement module.
                let a = from.pos.normalize();
                let z = b.pos.normalize();
                let r = self.grid.radius();
                let len = a.angle_between(z) * r;
                if len > 0.01 {
                    let Some(axis) = a.cross(z).try_normalize() else {
                        return true;
                    };
                    let nearest =
                        (self.home.anchor - axis * self.home.anchor.dot(axis)).normalize_or(a);
                    let s = axis.dot(a.cross(nearest)).atan2(a.dot(nearest)) * r;
                    let half = self.volume.relief.start_radius_m() + 20.;
                    let lo = (s - half).clamp(0., len);
                    let hi = (s + half).clamp(0., len);
                    let n = ((hi - lo) / 0.5).ceil().max(1.) as usize;
                    for i in 0..=n {
                        let p = crate::supply::placement::great_circle(
                            a,
                            z,
                            (lo + (hi - lo) * i as f64 / n as f64) / len,
                        ) * r;
                        if planar(bounds, self.home.local(p), 0.5) {
                            return true;
                        }
                    }
                }
            } else if source.is_some() {
                return true;
            }
        }
        false
    }
    fn goal(
        &self,
        plan: &HangarPlan,
        slot: BerthId,
        unit: ExistingUnit,
        depart: bool,
    ) -> Option<(DVec3, DVec3)> {
        let ExistingUnit::Robot(id) = unit else {
            return plan.target(self.home, self.grid, self.volume, slot, depart);
        };
        let bot = self.robots.all.get(&id)?;
        let ix = match bot.key.as_str() {
            "kleiner_roboter" => 0,
            "grosser_roboter" => 1,
            _ => return None,
        };
        let bay = plan.bays.get(&slot)?;
        let local = if depart { bay.exit } else { bay.site };
        let dir = self.home.point(local).normalize();
        let forward = self.home.back().reject_from_normalized(dir).normalize();
        let contact = VolumeContact {
            grid: self.grid,
            volume: self.volume,
        };
        parking_pose(&contact, &plan.identity.robot_contact[ix], dir, forward).map(|p| (p, forward))
    }
    fn departed(&self, plan: &HangarPlan, slot: BerthId, unit: ExistingUnit, pos: DVec3) -> bool {
        let local = self.home.local(pos);
        let extent = match unit {
            ExistingUnit::Aircraft(_) => CESSNA_HALF_X.hypot(CESSNA_TAIL),
            ExistingUnit::Robot(id) => {
                self.robots
                    .all
                    .get(&id)
                    .map_or(plan.bays[&slot].half_width_m, |b| {
                        if b.key == "grosser_roboter" {
                            radius(LARGE_ROBOT_BOUNDS) * plan.identity.robot_widths[1] / 3.
                        } else {
                            radius(SMALL_ROBOT_BOUNDS) * plan.identity.robot_widths[0]
                        }
                    })
            }
            ExistingUnit::Store(_) => return false,
        };
        local.z >= plan.roof.max.z + extent || !planar(plan.bays[&slot].corridor, local, extent)
    }
    fn parked(&self, plan: &HangarPlan, slot: BerthId, unit: ExistingUnit) -> bool {
        let Some(p) = self.unit_position(unit) else {
            return false;
        };
        let Some((target, forward)) = self.goal(plan, slot, unit, false) else {
            return false;
        };
        if p.distance(target) > ARRIVAL_MARGIN_M {
            return false;
        }
        match unit {
            ExistingUnit::Aircraft(id) => self.fleet.all.get(&id).is_some_and(|v| {
                !v.flying
                    && v.speed.abs() <= 0.1
                    && v.forward.dot(forward) >= ALIGNMENT_ANGLE.to_radians().cos()
            }),
            ExistingUnit::Robot(id) => self
                .robots
                .all
                .get(&id)
                .is_some_and(|r| r.hex.is_none() && !r.working),
            ExistingUnit::Store(id) => self
                .power
                .stored_kwh
                .get(&id)
                .is_some_and(|v| v.is_finite() && *v >= 0.),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HangarCommand {
    Buy,
    Reserve { slot: BerthId, unit: ExistingUnit },
    Depart { slot: BerthId, unit: ExistingUnit },
    Release { slot: BerthId, unit: ExistingUnit },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HangarRequest {
    pub order: OrderId,
    pub command: HangarCommand,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HangarReceipt {
    pub request: HangarRequest,
    pub status: HangarStatus,
    pub charged: f64,
    pub stage: StationStage,
    pub replayed: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HangarSnapshot {
    pub schema_version: u32,
    pub profile_id: String,
    pub rules: StationSettings,
    pub layout: HangarIdentity,
    pub owned: bool,
    pub assignments: BTreeMap<BerthId, Assignment>,
}
#[derive(Resource, Clone, Debug)]
pub struct HangarState {
    profile_id: String,
    rules: StationSettings,
    plan: HangarPlan,
    owned: bool,
    assignments: BTreeMap<BerthId, Assignment>,
    last: BTreeMap<PlayerId, HangarReceipt>,
}
impl HangarState {
    pub fn from_frozen(config: &CampaignSettings, ctx: &HangarContext) -> Result<Self, String> {
        config.validate()?;
        let w = ctx.workshop.snapshot();
        if w.profile_id != config.profil_id || w.rules != config.station {
            return Err("E130 E129 Profil-/Preisvertrag ungleich".into());
        }
        Ok(Self {
            profile_id: config.profil_id.clone(),
            rules: config.station.clone(),
            plan: HangarPlan::survey(
                ctx.home,
                ctx.grid,
                ctx.volume,
                ctx.values,
                ctx.workshop,
                ctx.gas,
            )?,
            owned: false,
            assignments: BTreeMap::new(),
            last: BTreeMap::new(),
        })
    }
    pub fn plan(&self) -> &HangarPlan {
        &self.plan
    }
    pub fn stage(&self, workshop: &WorkshopState) -> StationStage {
        if self.owned {
            StationStage::Hangar
        } else {
            workshop.stage()
        }
    }
    pub fn price(&self) -> f64 {
        self.rules.hangar_preis
    }
    pub fn roster(&self) -> &BTreeMap<BerthId, Assignment> {
        &self.assignments
    }
    pub fn snapshot(&self) -> HangarSnapshot {
        HangarSnapshot {
            schema_version: SNAPSHOT_VERSION,
            profile_id: self.profile_id.clone(),
            rules: self.rules.clone(),
            layout: self.plan.identity.clone(),
            owned: self.owned,
            assignments: self.assignments.clone(),
        }
    }
    pub fn restore(
        config: &CampaignSettings,
        ctx: &HangarContext,
        snapshot: HangarSnapshot,
    ) -> Result<Self, String> {
        let mut s = Self::from_frozen(config, ctx)?;
        if snapshot.schema_version != SNAPSHOT_VERSION
            || snapshot.profile_id != s.profile_id
            || snapshot.rules != s.rules
            || snapshot.layout != s.plan.identity
            || (!snapshot.owned && !snapshot.assignments.is_empty())
            || (snapshot.owned && ctx.workshop.stage() != StationStage::Workshop)
        {
            return Err("E130 Snapshot ungleich bestaetigter vollstaendiger Station".into());
        }
        let mut used = BTreeSet::new();
        for (slot, a) in &snapshot.assignments {
            if !a.unit.accepts(*slot)
                || !used.insert(a.unit)
                || ctx.unit_position(a.unit).is_none()
                || matches!(a.unit, ExistingUnit::Store(_))
                    && (a.phase != BerthPhase::Parked || !ctx.parked(&s.plan, *slot, a.unit))
            {
                return Err("E130 widerspruechlicher Stellplatz/echte Bestands-ID".into());
            }
        }
        s.owned = snapshot.owned;
        s.assignments = snapshot.assignments;
        Ok(s)
    }
    pub fn forget_player_orders(&mut self, player: PlayerId) {
        self.last.remove(&player);
    }
    fn verified(&self, ctx: &HangarContext, ready: Option<&ReadyHangar>) -> HangarStatus {
        let w = ctx.workshop.snapshot();
        if w.profile_id != self.profile_id
            || w.rules != self.rules
            || w.layout != self.plan.identity.workshop
            || ctx.volume.profile.seed != w.layout.seed
            || ctx.home.anchor != w.layout.anchor
            || ctx.home.spec != w.layout.spec
            || ctx.home.forward != w.layout.forward
            || ctx.grid.radius() != w.layout.radius_m
            || [
                ctx.values.automatisierung.kleiner_roboter.breite_m,
                ctx.values.automatisierung.grosser_roboter.breite_m,
            ] != self.plan.identity.robot_widths
            || ctx
                .volume
                .profile
                .strata
                .fahrwerk
                .vehicle(VehicleKind::Cessna)
                != &self.plan.identity.aircraft_contact
        {
            return HangarStatus::LayoutMismatch;
        }
        if ctx.workshop.stage() != StationStage::Workshop {
            return HangarStatus::WorkshopRequired;
        }
        if ready.is_none_or(|r| r.plan != self.plan) {
            return HangarStatus::AwaitingAssets;
        }
        HangarStatus::Ready
    }
    pub fn quote(
        &self,
        ctx: &HangarContext,
        ledger: &Ledger,
        ready: Option<&ReadyHangar>,
    ) -> HangarStatus {
        if self.owned {
            return HangarStatus::AlreadyOwned;
        }
        let v = self.verified(ctx, ready);
        if v != HangarStatus::Ready {
            return v;
        }
        if ctx.occupied(self.plan.roof, None)
            || self
                .plan
                .bays
                .values()
                .any(|b| ctx.occupied(b.corridor, None))
        {
            return HangarStatus::Occupied;
        }
        if self.plan.bays.values().any(|b| {
            self.plan
                .target(ctx.home, ctx.grid, ctx.volume, b.id, false)
                .is_none()
                || (b.id.mobile()
                    && self
                        .plan
                        .target(ctx.home, ctx.grid, ctx.volume, b.id, true)
                        .is_none())
        }) {
            return HangarStatus::UnsafeSupport;
        }
        if !self.price().is_finite() || self.price() <= 0. {
            return HangarStatus::InvalidPrice;
        }
        if ledger.affordability(self.price()).is_err() {
            return HangarStatus::InsufficientFunds;
        }
        HangarStatus::Ready
    }
    pub fn execute(
        &mut self,
        ctx: &HangarContext,
        ledger: &mut Ledger,
        role: Role,
        request: HangarRequest,
        ready: Option<&ReadyHangar>,
    ) -> HangarReceipt {
        let player = request.order.player;
        let stage = |s: &Self| s.stage(ctx.workshop);
        let receipt = |status, charged, stage, replayed| HangarReceipt {
            request,
            status,
            charged,
            stage,
            replayed,
        };
        if role == Role::Guest
            || !matches!(player, PlayerId::HOST | PlayerId::GUEST)
            || (role == Role::Solo && player != PlayerId::HOST)
            || !ctx.players.get(player).is_some_and(|p| p.connected)
        {
            return receipt(HangarStatus::Unauthorized, 0., stage(self), false);
        }
        if request.order.seq == 0 {
            return receipt(HangarStatus::InvalidSequence, 0., stage(self), false);
        }
        if let Some(last) = self.last.get(&player) {
            if last.request == request {
                return receipt(last.status, 0., stage(self), true);
            }
            if request.order.seq <= last.request.order.seq {
                return receipt(HangarStatus::StaleOrder, 0., stage(self), false);
            }
        }
        let (status, charged) = match request.command {
            HangarCommand::Buy => {
                let q = self.quote(ctx, ledger, ready);
                if q == HangarStatus::Ready {
                    let price = self.price();
                    match ledger.buy(request.order, price) {
                        Ok(()) => {
                            self.owned = true;
                            (HangarStatus::Purchased, price)
                        }
                        Err(BuyError::Duplicate) => (HangarStatus::LedgerDuplicate, 0.),
                        Err(BuyError::NotEnoughMoney) => (HangarStatus::InsufficientFunds, 0.),
                        Err(BuyError::InvalidPrice) => (HangarStatus::InvalidPrice, 0.),
                    }
                } else {
                    (q, 0.)
                }
            }
            command => {
                let verified = self.verified(ctx, ready);
                let status = if !self.owned {
                    HangarStatus::WorkshopRequired
                } else if verified != HangarStatus::Ready {
                    verified
                } else {
                    self.disposition(ctx, player, command)
                };
                (status, 0.)
            }
        };
        let r = receipt(status, charged, stage(self), false);
        self.last.insert(player, r);
        r
    }
    fn disposition(
        &mut self,
        ctx: &HangarContext,
        player: PlayerId,
        command: HangarCommand,
    ) -> HangarStatus {
        let (slot, unit) = match command {
            HangarCommand::Reserve { slot, unit }
            | HangarCommand::Depart { slot, unit }
            | HangarCommand::Release { slot, unit } => (slot, unit),
            HangarCommand::Buy => return HangarStatus::AlreadyOwned,
        };
        if !unit.accepts(slot) {
            return HangarStatus::WrongSlot;
        }
        if ctx.unit_position(unit).is_none() {
            return HangarStatus::UnknownUnit;
        }
        let bay = self.plan.bays[&slot];
        match command {
            HangarCommand::Reserve { .. } => {
                if self.assignments.contains_key(&slot) {
                    return HangarStatus::DuplicateSlot;
                }
                if self.assignments.values().any(|a| a.unit == unit) {
                    return HangarStatus::DuplicateUnit;
                }
                if ctx.busy(unit, player) {
                    return HangarStatus::UnitBusy;
                }
                if ctx.occupied(bay.corridor, Some(unit)) {
                    return HangarStatus::Occupied;
                }
                if ctx.goal(&self.plan, slot, unit, false).is_none() {
                    return HangarStatus::UnsafeSupport;
                }
                let parked = ctx.parked(&self.plan, slot, unit);
                if !slot.mobile() && !parked {
                    return HangarStatus::NotParked;
                }
                self.assignments.insert(
                    slot,
                    Assignment {
                        unit,
                        phase: if parked {
                            BerthPhase::Parked
                        } else {
                            BerthPhase::Reserved
                        },
                    },
                );
                HangarStatus::Reserved
            }
            HangarCommand::Depart { .. } => {
                if !slot.mobile() {
                    return HangarStatus::WrongSlot;
                }
                if self.assignments.get(&slot)
                    != Some(&Assignment {
                        unit,
                        phase: BerthPhase::Parked,
                    })
                    || !ctx.parked(&self.plan, slot, unit)
                {
                    return HangarStatus::NotParked;
                }
                if ctx.busy(unit, player) {
                    return HangarStatus::UnitBusy;
                }
                if !ctx.open_doors.contains(&slot) {
                    return HangarStatus::AwaitDoor;
                }
                if ctx.occupied(bay.corridor, Some(unit)) {
                    return HangarStatus::Occupied;
                }
                if ctx.goal(&self.plan, slot, unit, true).is_none() {
                    return HangarStatus::UnsafeSupport;
                }
                self.assignments.get_mut(&slot).unwrap().phase = BerthPhase::Departing;
                HangarStatus::Departing
            }
            HangarCommand::Release { .. } => {
                if self.assignments.get(&slot).is_none_or(|a| a.unit != unit) {
                    return HangarStatus::NotReserved;
                }
                // A mobile in its berth cannot be assigned twice/declared
                // free while still physically there. Existing stationary
                // storage may unbind bookkeeping; its body still blocks use.
                if slot.mobile()
                    && ctx
                        .unit_position(unit)
                        .is_some_and(|p| planar(bay.corridor, ctx.home.local(p), bay.half_width_m))
                {
                    return HangarStatus::Occupied;
                }
                self.assignments.remove(&slot);
                HangarStatus::Released
            }
            HangarCommand::Buy => HangarStatus::AlreadyOwned,
        }
    }
    /// Called only after actual authoritative movement; never moves a machine.
    /// Reservation promotes only on genuine contact/pose. A departing unit
    /// frees its berth only after all of its measured hull is outside the lane.
    pub fn observe(&mut self, ctx: &HangarContext, role: Role) {
        if role == Role::Guest || !self.owned {
            return;
        }
        let plan = &self.plan;
        self.assignments.retain(|slot, a| {
            let Some(pos) = ctx.unit_position(a.unit) else {
                return false;
            };
            if a.phase == BerthPhase::Reserved && ctx.parked(plan, *slot, a.unit) {
                a.phase = BerthPhase::Parked;
            }
            if a.phase == BerthPhase::Departing && ctx.departed(plan, *slot, a.unit, pos) {
                return false;
            }
            if slot.mobile() && a.phase == BerthPhase::Parked && !ctx.parked(plan, *slot, a.unit) {
                if ctx.departed(plan, *slot, a.unit, pos) {
                    return false;
                }
                a.phase = BerthPhase::Reserved;
            }
            true
        });
    }
    /// Native door controller must test its *actual* measured sweep before
    /// every change. A pilot, robot or visitor in the moving leaf blocks it;
    /// a parked machine away from the aperture does not block its own door.
    pub fn door_motion_clear(
        &self,
        ctx: &HangarContext,
        slot: BerthId,
        ready: Option<&ReadyHangar>,
    ) -> bool {
        self.owned
            && self.verified(ctx, ready) == HangarStatus::Ready
            && self
                .plan
                .bays
                .get(&slot)
                .and_then(|b| b.door_sweep)
                .is_some_and(|sweep| !ctx.occupied(sweep, None))
    }
    /// Real existing control adapter consumes goal, checks the open door and
    /// normal E109 contact each tick. Cessna is manually driven; no autopilot.
    /// Robot adapter routes only when no existing field job is active. No
    /// field order, movement, fuel or electricity is mutated here.
    pub fn motion_goal(
        &self,
        ctx: &HangarContext,
        slot: BerthId,
        ready: Option<&ReadyHangar>,
    ) -> Option<(ExistingUnit, DVec3, DVec3)> {
        if !self.owned
            || self.verified(ctx, ready) != HangarStatus::Ready
            || !slot.mobile()
            || !ctx.open_doors.contains(&slot)
        {
            return None;
        }
        let a = self.assignments.get(&slot)?;
        if a.phase == BerthPhase::Parked
            || ctx.occupied(self.plan.bays[&slot].corridor, Some(a.unit))
        {
            return None;
        }
        if let ExistingUnit::Robot(id) = a.unit {
            if ctx
                .robots
                .all
                .get(&id)
                .is_none_or(|r| r.hex.is_some() || r.working)
            {
                return None;
            }
        }
        let (p, f) = ctx.goal(&self.plan, slot, a.unit, a.phase == BerthPhase::Departing)?;
        Some((a.unit, p, f))
    }
    /// Display only actual power network values keyed by the original owned
    /// storage ID. No copied balance, fill grant or unassigned free supply.
    pub fn stored_kwh(&self, ctx: &HangarContext, slot: BerthId) -> Option<(BuildingId, f64)> {
        let a = self.assignments.get(&slot)?;
        let ExistingUnit::Store(id) = a.unit else {
            return None;
        };
        if !ctx.parked(&self.plan, slot, a.unit) {
            return None;
        }
        let value = *ctx.power.stored_kwh.get(&id)?;
        (value.is_finite() && value >= 0.).then_some((id, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        automation::robots::Robot,
        balancing::strata::WorldSeed,
        economy::{
            ledger::LedgerPlugin,
            research::{
                PurchaseStatus, ResearchNode, ResearchRequest, ResearchState, ResearchTrack,
            },
        },
        planet::ice::IceWorld,
        session::{self, RoundSetup, SessionPlugin, types::PlayerPose},
        supply::placement::Building,
        vehicles::fleet::Vehicle,
    };
    use bevy::{prelude::*, state::app::StatesPlugin};
    struct Fixture {
        cfg: CampaignSettings,
        values: Balancing,
        home: HomeBase,
        grid: PlanetGrid,
        ice: IceWorld,
        workshop: WorkshopState,
        players: Players,
        fleet: Fleet,
        robots: Robots,
        buildings: Buildings,
        gas: GasNetwork,
        power: PowerNetwork,
        doors: BTreeSet<BerthId>,
        ledger: Ledger,
    }
    impl Fixture {
        fn new(seed: u64) -> Self {
            let cfg = CampaignSettings::parse_fragment(include_str!(
                "../../assets/campaign-profiles/standard.toml"
            ))
            .unwrap();
            let (mut values, strata) =
                Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
            values.wirtschaft.startgeld = 20_000. + values.werkzeuge["atem"].preis;
            let profile = strata
                .unwrap()
                .freeze(WorldSeed(seed), &values.welt)
                .unwrap();
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, LedgerPlugin))
                .init_resource::<GasNetwork>()
                .add_systems(
                    RoundSetup,
                    crate::supply::gas::place_fields.after(crate::game::home_base::setup_base),
                );
            let world = app.world_mut();
            session::begin_campaign_volume_session(
                world,
                Role::Host,
                PlayerId::HOST,
                values,
                profile,
                cfg.clone(),
            )
            .unwrap();
            for id in [PlayerId::HOST, PlayerId::GUEST] {
                let pose = crate::game::home_base::spawn_for(world, id);
                world.resource_mut::<Players>().join(id, pose);
            }
            let values = world.remove_resource::<Balancing>().unwrap();
            let home = world.remove_resource::<HomeBase>().unwrap();
            let grid = world.remove_resource::<PlanetGrid>().unwrap();
            let ice = world.remove_resource::<IceWorld>().unwrap();
            let players = world.remove_resource::<Players>().unwrap();
            let gas = world.remove_resource::<GasNetwork>().unwrap();
            let mut ledger = world.remove_resource::<Ledger>().unwrap();
            let mut research = ResearchState::from_frozen(&cfg).unwrap();
            assert_eq!(
                research
                    .purchase(
                        &mut ledger,
                        Role::Host,
                        &players,
                        ResearchRequest {
                            order: OrderId {
                                player: PlayerId::HOST,
                                seq: 1
                            },
                            target: ResearchNode::new(ResearchTrack::Engineering, 1)
                        }
                    )
                    .status,
                PurchaseStatus::Purchased
            );
            // Explicit previous-stage paid snapshot fixture, not a claim that
            // the missing E129 visual model has been accepted. E129 has its
            // own authority-purchase regressions; its real DTO is validated.
            let previous = WorkshopState::from_frozen(
                &cfg,
                &home,
                &grid,
                ice.volume().unwrap(),
                &gas,
                &values,
            )
            .unwrap();
            let mut snapshot = previous.snapshot();
            assert_eq!(
                ledger.buy(
                    OrderId {
                        player: PlayerId::HOST,
                        seq: 2
                    },
                    cfg.station.werkstatt_preis
                ),
                Ok(())
            );
            snapshot.stage = StationStage::Workshop;
            let workshop = WorkshopState::restore(
                &cfg,
                &home,
                &grid,
                ice.volume().unwrap(),
                &gas,
                &values,
                &research,
                snapshot,
            )
            .unwrap();
            Self {
                cfg,
                values,
                home,
                grid,
                ice,
                workshop,
                players,
                fleet: Fleet::default(),
                robots: Robots::default(),
                buildings: Buildings::default(),
                gas,
                power: PowerNetwork::default(),
                doors: BTreeSet::new(),
                ledger,
            }
        }
        fn context(&self) -> HangarContext<'_> {
            HangarContext {
                workshop: &self.workshop,
                home: &self.home,
                grid: &self.grid,
                volume: self.ice.volume().unwrap(),
                values: &self.values,
                players: &self.players,
                fleet: &self.fleet,
                robots: &self.robots,
                buildings: &self.buildings,
                gas: &self.gas,
                power: &self.power,
                open_doors: &self.doors,
            }
        }
        fn state(&self) -> HangarState {
            HangarState::from_frozen(&self.cfg, &self.context()).unwrap()
        }
        fn execute(
            &mut self,
            state: &mut HangarState,
            request: HangarRequest,
            ready: Option<&ReadyHangar>,
        ) -> HangarReceipt {
            let ctx = HangarContext {
                workshop: &self.workshop,
                home: &self.home,
                grid: &self.grid,
                volume: self.ice.volume().unwrap(),
                values: &self.values,
                players: &self.players,
                fleet: &self.fleet,
                robots: &self.robots,
                buildings: &self.buildings,
                gas: &self.gas,
                power: &self.power,
                open_doors: &self.doors,
            };
            state.execute(&ctx, &mut self.ledger, Role::Host, request, ready)
        }
    }
    fn req(player: PlayerId, seq: u32, command: HangarCommand) -> HangarRequest {
        HangarRequest {
            order: OrderId { player, seq },
            command,
        }
    }
    // CPU-only contract witness. No synthetic loaded model/door sold as
    // native acceptance; actual production verify remains unavailable.
    fn logic_only(plan: &HangarPlan) -> ReadyHangar {
        ReadyHangar { plan: plan.clone() }
    }
    fn plane(id: VehicleId, pos: DVec3, forward: DVec3) -> Vehicle {
        Vehicle {
            id,
            kind: VehicleKind::Cessna,
            pos,
            last_pos: pos,
            forward,
            speed: 0.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: None,
            intent: Default::default(),
            energy: 3.,
            working: false,
            flying: false,
        }
    }
    #[test]
    fn e130_actual_seed_paid_upgrade_blocks_players_vehicle_and_native_absence() {
        let mut f = Fixture::new(42);
        let mut state = f.state();
        let plan = state.plan().clone();
        let same = Fixture::new(42);
        assert_eq!(&plan, same.state().plan());
        let ready = logic_only(&plan);
        let before = f.ledger.money;
        assert_eq!(
            state.quote(&f.context(), &f.ledger, None),
            HangarStatus::AwaitingAssets
        );
        assert!(plan.bays.values().filter(|b| b.id.mobile()).all(|b| {
            plan.target(&f.home, &f.grid, f.ice.volume().unwrap(), b.id, false)
                .is_some()
                && plan
                    .target(&f.home, &f.grid, f.ice.volume().unwrap(), b.id, true)
                    .is_some()
        }));
        assert!(!overlaps(
            plan.roof,
            f.workshop.plan().deck,
            f.home.spec.collision_radius_m
        ));
        assert!(!overlaps(
            plan.roof,
            f.workshop.plan().ramp,
            f.home.spec.collision_radius_m
        ));
        for (foot, _) in &plan.posts {
            let p = f.home.point(*foot);
            assert!(
                (f.ice.volume().unwrap().relief.ground_radius(p).unwrap() - p.length()).abs()
                    < 0.005
            );
        }
        let poses = [
            f.players.get(PlayerId::HOST).unwrap().pose,
            f.players.get(PlayerId::GUEST).unwrap().pose,
        ];
        for (id, slot) in [
            (PlayerId::HOST, BerthId::Aircraft),
            (PlayerId::GUEST, BerthId::RobotLeft),
        ] {
            let pos = plan
                .target(&f.home, &f.grid, f.ice.volume().unwrap(), slot, false)
                .unwrap()
                .0;
            f.players.get_mut(id).unwrap().pose = PlayerPose {
                pos,
                look: f.home.forward,
            };
        }
        let a = f.execute(
            &mut state,
            req(PlayerId::HOST, 3, HangarCommand::Buy),
            Some(&ready),
        );
        assert_eq!(a.status, HangarStatus::Occupied);
        assert_eq!(f.ledger.money, before);
        for (i, id) in [PlayerId::HOST, PlayerId::GUEST].into_iter().enumerate() {
            f.players.get_mut(id).unwrap().pose = poses[i];
        }
        let (pos, forward) = plan
            .target(
                &f.home,
                &f.grid,
                f.ice.volume().unwrap(),
                BerthId::Aircraft,
                false,
            )
            .unwrap();
        let id = VehicleId(7);
        f.fleet.all.insert(id, plane(id, pos, forward));
        let b = f.execute(
            &mut state,
            req(PlayerId::GUEST, 1, HangarCommand::Buy),
            Some(&ready),
        );
        assert_eq!(b.status, HangarStatus::Occupied);
        assert_eq!(f.ledger.money, before);
        assert_eq!(f.fleet.all[&id].pos, pos);
        f.fleet.all.clear();
        let a = f.execute(
            &mut state,
            req(PlayerId::HOST, 4, HangarCommand::Buy),
            Some(&ready),
        );
        let b = f.execute(
            &mut state,
            req(PlayerId::GUEST, 2, HangarCommand::Buy),
            Some(&ready),
        );
        assert_eq!(a.status, HangarStatus::Purchased);
        assert_eq!(b.status, HangarStatus::AlreadyOwned);
        assert_eq!(a.charged, f.cfg.station.hangar_preis);
        assert_eq!(b.charged, 0.);
        assert_eq!(f.ledger.money, before - f.cfg.station.hangar_preis);
        assert_eq!(state.stage(&f.workshop), StationStage::Hangar);
        println!(
            "E130 seed42 rear={} actual measured Cessna width={:.3}m, bay half-width={:.3}, stage debit={:.2}",
            plan.identity.rear_site,
            2. * CESSNA_HALF_X,
            plan.bays[&BerthId::Aircraft].half_width_m,
            a.charged
        );
    }
    #[test]
    fn e130_real_owned_ids_independent_departures_restore_dto_stock_never_copied() {
        let mut f = Fixture::new(42);
        let mut s = f.state();
        let plan = s.plan().clone();
        let ready = logic_only(&plan);
        assert_eq!(
            f.execute(
                &mut s,
                req(PlayerId::HOST, 3, HangarCommand::Buy),
                Some(&ready)
            )
            .status,
            HangarStatus::Purchased
        );
        let money = f.ledger.money;
        let pid = VehicleId(7);
        let rid = RobotId(9);
        let sid = BuildingId(11);
        let (p, forward) = plan
            .target(
                &f.home,
                &f.grid,
                f.ice.volume().unwrap(),
                BerthId::Aircraft,
                false,
            )
            .unwrap();
        f.fleet.all.insert(pid, plane(pid, p, forward));
        let (p, fwd) = plan
            .target(
                &f.home,
                &f.grid,
                f.ice.volume().unwrap(),
                BerthId::RobotLeft,
                false,
            )
            .unwrap();
        f.robots.all.insert(
            rid,
            Robot {
                id: rid,
                key: "grosser_roboter".into(),
                pos: p,
                forward: fwd,
                hex: None,
                working: false,
            },
        );
        let (p, fwd) = plan
            .target(
                &f.home,
                &f.grid,
                f.ice.volume().unwrap(),
                BerthId::StoreRight,
                false,
            )
            .unwrap();
        f.buildings.all.insert(
            sid,
            Building {
                id: sid,
                kind: BuildKind::Speicher,
                pos: p,
                heading: fwd,
            },
        );
        f.power.stored_kwh.insert(sid, 3.);
        let a = ExistingUnit::Aircraft(pid);
        let b = ExistingUnit::Robot(rid);
        let st = ExistingUnit::Store(sid);
        for (id, seq, slot, unit) in [
            (PlayerId::HOST, 4, BerthId::Aircraft, a),
            (PlayerId::GUEST, 1, BerthId::RobotLeft, b),
            (PlayerId::HOST, 5, BerthId::StoreRight, st),
        ] {
            assert_eq!(
                f.execute(
                    &mut s,
                    req(id, seq, HangarCommand::Reserve { slot, unit }),
                    Some(&ready)
                )
                .status,
                HangarStatus::Reserved
            );
            assert_eq!(s.roster()[&slot].phase, BerthPhase::Parked);
        }
        assert_eq!(
            f.execute(
                &mut s,
                req(
                    PlayerId::GUEST,
                    2,
                    HangarCommand::Reserve {
                        slot: BerthId::RobotRight,
                        unit: b
                    }
                ),
                Some(&ready)
            )
            .status,
            HangarStatus::DuplicateUnit
        );
        assert_eq!(
            s.stored_kwh(&f.context(), BerthId::StoreRight),
            Some((sid, 3.))
        );
        // Supply system remains authority; the view follows its actual new amount.
        f.power.stored_kwh.insert(sid, 1.25);
        assert_eq!(
            s.stored_kwh(&f.context(), BerthId::StoreRight),
            Some((sid, 1.25))
        );
        assert_eq!(
            f.execute(
                &mut s,
                req(
                    PlayerId::HOST,
                    6,
                    HangarCommand::Depart {
                        slot: BerthId::Aircraft,
                        unit: a
                    }
                ),
                Some(&ready)
            )
            .status,
            HangarStatus::AwaitDoor
        );
        assert!(s.door_motion_clear(&f.context(), BerthId::Aircraft, Some(&ready)));
        assert!(s.door_motion_clear(&f.context(), BerthId::RobotLeft, Some(&ready)));
        f.doors.insert(BerthId::Aircraft);
        f.doors.insert(BerthId::RobotLeft);
        assert_eq!(
            f.execute(
                &mut s,
                req(
                    PlayerId::HOST,
                    7,
                    HangarCommand::Depart {
                        slot: BerthId::Aircraft,
                        unit: a
                    }
                ),
                Some(&ready)
            )
            .status,
            HangarStatus::Departing
        );
        assert_eq!(
            f.execute(
                &mut s,
                req(
                    PlayerId::GUEST,
                    3,
                    HangarCommand::Depart {
                        slot: BerthId::RobotLeft,
                        unit: b
                    }
                ),
                Some(&ready)
            )
            .status,
            HangarStatus::Departing
        );
        let bytes = postcard::to_stdvec(&s.snapshot()).unwrap();
        let decoded = postcard::from_bytes(&bytes).unwrap();
        let mut joined = HangarState::restore(&f.cfg, &f.context(), decoded).unwrap();
        assert_eq!(joined.snapshot(), s.snapshot());
        let (_, ap, af) = joined
            .motion_goal(&f.context(), BerthId::Aircraft, Some(&ready))
            .unwrap();
        let (_, bp, bf) = joined
            .motion_goal(&f.context(), BerthId::RobotLeft, Some(&ready))
            .unwrap();
        assert_ne!(ap, bp);
        assert_eq!(f.fleet.all[&pid].energy, 3.);
        assert_eq!(f.robots.all[&rid].hex, None);
        // Real movement owner publishes positions only after E109 accepts
        // them. This CPU fixture drives that boundary using its genuine
        // measured supported targets; native motion/door scene remains open.
        let v = f.fleet.all.get_mut(&pid).unwrap();
        v.last_pos = v.pos;
        v.pos = ap;
        v.forward = af;
        let bot = f.robots.all.get_mut(&rid).unwrap();
        bot.pos = bp;
        bot.forward = bf;
        joined.observe(&f.context(), Role::Guest);
        assert_eq!(joined.roster().len(), 3);
        joined.observe(&f.context(), Role::Host);
        assert_eq!(joined.roster().len(), 1);
        assert!(joined.roster().contains_key(&BerthId::StoreRight));
        assert_eq!(f.fleet.all.len(), 1);
        assert_eq!(f.robots.all.len(), 1);
        assert_eq!(f.buildings.all.len(), 1);
        assert_eq!(f.power.stored_kwh.len(), 1);
        assert_eq!(f.power.stored_kwh[&sid], 1.25);
        assert_eq!(f.ledger.money, money);
        assert_eq!(f.fleet.all[&pid].energy, 3.);
        let mut invalid = s.snapshot();
        invalid.assignments.insert(
            BerthId::RobotRight,
            Assignment {
                unit: b,
                phase: BerthPhase::Reserved,
            },
        );
        assert!(HangarState::restore(&f.cfg, &f.context(), invalid).is_err());
        println!(
            "E130 preserved real IDs and stored kWh; departure/rejoin DTO {} bytes",
            bytes.len()
        );
    }
    #[test]
    fn e130_model_contract_missing_or_wrong_door_never_accepted() {
        let f = Fixture::new(42);
        let s = f.state();
        let plan = s.plan();
        let mut m = HangarMeasurement {
            asset: String::new(),
            anchors: plan.anchors.clone(),
            bays: plan.bays.clone(),
            roof: plan.roof,
        };
        assert!(ReadyHangar::verify(plan, &m).is_err());
        m.asset = "models/hangar.glb".into();
        *m.anchors.get_mut("Door_Upper_Aircraft").unwrap() -= DVec3::Y * 0.1;
        assert!(ReadyHangar::verify(plan, &m).is_err());
        assert!(plan.bays[&BerthId::Aircraft].half_width_m > CESSNA_HALF_X);
    }
}
